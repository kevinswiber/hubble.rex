//! A single worker owns the scene and compression scratch space. The writer
//! supplies a camera time and receives one complete, still unplaced image.
use crate::{
    camera::{Size, grid, samples},
    config::{Config, Format, Mode},
    palette::Palette,
    scene::{self, Scene},
    trace::thread_cpu,
};
use kitty_graphics::{Encoder, Image, shared};
use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Sky,
    Spiral,
    Overlay,
    Composite,
}

impl Layer {
    pub fn slot(self) -> usize {
        usize::from(matches!(self, Self::Spiral | Self::Overlay))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub layer: Layer,
    pub at: f64,
    pub viewport: Size,
    pub id: u32,
    pub initial: bool,
    /// Fraction of optional background light to omit for this pose.
    pub crowd_fade: f32,
}

pub struct Upload {
    pub request: Request,
    pub size: Size,
    pub image: Image,
    pub bytes: Vec<u8>,
    pub png8_crc32: Option<u32>,
    pub shared: Option<shared::Prepared>,
    // Exclusive ends of independent transfers, including the base image.
    pub ends: VecDeque<usize>,
    pub sent: usize,
    pub paint: Duration,
    pub encode: Duration,
    pub encoded_at: Instant,
    pub paint_cpu: Duration,
    pub encode_cpu: Duration,
    /// The GPU painter's totals after this image.
    pub gpu: crate::trace::GpuStats,
}

pub struct Painter {
    scene: Scene,
    config: Config,
    encoder: Encoder,
    palette: Option<Palette>,
    band_limit: Option<usize>,
    first_paint: Option<Instant>,
}

impl Painter {
    pub fn new(config: Config, band_limit: Option<usize>) -> Self {
        let mut scene = Scene::new(config.seed, config.scene);
        if config.gpu {
            scene.use_gpu();
        }
        Self {
            scene,
            config,
            encoder: if config.stored_blocks {
                Encoder::with_stored_blocks()
            } else {
                Encoder::default()
            },
            palette: match config.format {
                Format::Png8 | Format::ShmPng8 => Some(Palette::with_kind(config.palette)),
                _ => None,
            },
            band_limit,
            first_paint: None,
        }
    }

    pub fn prepare(&mut self, request: Request, mut bytes: Vec<u8>) -> io::Result<Upload> {
        let start = Instant::now();
        let cpu_start = thread_cpu(self.config.trace);
        let Request {
            layer,
            at,
            viewport,
            id,
            initial,
            crowd_fade,
        } = request;
        let normal = grid(viewport, if layer == Layer::Spiral { 0.85 } else { 1. });
        let source = samples(normal, self.config.scale);
        let size = match layer {
            Layer::Sky if matches!(self.config.mode, Mode::Dense | Mode::Hybrid) => {
                normal.map(|n| n * 2)
            }
            Layer::Composite | Layer::Overlay => source,
            _ => normal,
        };
        bytes.clear();
        let mut ends = VecDeque::new();
        let mut shared = None;
        let mut png8_crc32 = None;
        let mut encode = |mut pixels: Vec<u8>| -> io::Result<_> {
            let paint = start.elapsed();
            let cpu = thread_cpu(self.config.trace);
            if matches!(self.config.format, Format::Shm | Format::ShmZlib) {
                let (image, frame) = if self.config.format == Format::ShmZlib {
                    shared::Prepared::upload_zlib(
                        &mut self.encoder,
                        &mut bytes,
                        id,
                        size[0],
                        size[1],
                        pixels,
                    )?
                } else {
                    shared::Prepared::upload(&mut bytes, id, size[0], size[1], pixels)?
                };
                shared = Some(frame);
                ends.push_back(bytes.len());
                return Ok((image, paint, cpu));
            }
            if let Some(palette) = &mut self.palette {
                let colors = palette.colors();
                let indices = palette.indices(&mut pixels, size[0]);
                if self.config.trace {
                    // Compare what decoders see. Kitty IDs and the compressed
                    // stream may differ even when the image is identical.
                    let mut crc = libdeflater::Crc::new();
                    crc.update(&size[0].to_be_bytes());
                    crc.update(&size[1].to_be_bytes());
                    crc.update(colors.as_flattened());
                    crc.update(indices);
                    png8_crc32 = Some(crc.sum());
                }
                let image = if self.config.format == Format::ShmPng8 {
                    let count = indices.len();
                    pixels.truncate(count);
                    let (image, frame) = shared::Prepared::upload_indexed_png(
                        &mut self.encoder,
                        &mut bytes,
                        id,
                        size[0],
                        size[1],
                        pixels,
                        colors,
                    )?;
                    shared = Some(frame);
                    image
                } else {
                    self.encoder
                        .upload_indexed_png(&mut bytes, id, size[0], size[1], indices, colors)?
                };
                ends.push_back(bytes.len());
                return Ok((image, paint, cpu));
            }
            let pixels = pixels.as_slice();
            let mut image = if self.config.format == Format::Png {
                self.encoder
                    .upload_png(&mut bytes, id, size[0], size[1], pixels)?
            } else {
                self.encoder
                    .upload(&mut bytes, id, size[0], size[1], pixels)?
            };
            let full = bytes.len();
            // Before the first placement there is nothing to keep moving.
            // Show that image as soon as the transfer finishes.
            if !initial
                && let Some(limit) = self.band_limit
                && full > 2 * limit
            {
                // Start with a compressible blank canvas. An edit is atomic
                // even if it spans many APC chunks. Keep the image hidden
                // until the last row arrives, including transparent pixels.
                bytes.clear();
                image = self.encoder.upload(
                    &mut bytes,
                    id,
                    size[0],
                    size[1],
                    &vec![0; pixels.len()],
                )?;
                ends.push_back(bytes.len());
                let height = size[1] as usize;
                let stride = pixels.len() / height;
                let mut rows = (height as f64 * limit as f64 / full as f64).max(1.) as usize;
                let mut y = 0;
                while y < height {
                    rows = rows.min(height - y);
                    let start = bytes.len();
                    self.encoder.edit(
                        &mut bytes,
                        &image,
                        [0, y as u32, size[0], rows as u32],
                        &pixels[y * stride..(y + rows) * stride],
                    )?;
                    let cost = bytes.len() - start;
                    if cost <= limit || rows == 1 {
                        ends.push_back(bytes.len());
                        y += rows;
                    } else {
                        bytes.truncate(start);
                    }
                    // The outer rows are often empty, the center expensive.
                    rows = ((rows as f64 * limit as f64 * 0.9 / cost as f64) as usize)
                        .clamp(1, 2 * rows);
                }
            } else {
                ends.push_back(full);
            }
            Ok((image, paint, cpu))
        };
        let (image, paint, cpu) = match layer {
            Layer::Sky => {
                let sky = scene::stars(source, self.config.seed, at, self.config.mode);
                let sky = if source == size {
                    sky
                } else {
                    sky.expand(size)
                };
                encode(sky.pixels.into_flattened())?
            }
            Layer::Spiral | Layer::Overlay => {
                let galaxy = self.scene.foreground(source, at);
                let galaxy = if source == size {
                    galaxy
                } else {
                    galaxy.expand(size)
                };
                encode(galaxy.pixels.into_flattened())?
            }
            Layer::Composite => {
                let mut view = self.scene.filtered(source, at, crowd_fade);
                if self.config.mark_poses || self.config.overlay {
                    let slot = camera_slot(at, self.config.fps, self.config.speed);
                    let mut reserved = 0;
                    if self.config.mark_poses {
                        reserved = mark_pose(&mut view, slot);
                    }
                    if self.config.overlay {
                        let elapsed = self.first_paint.get_or_insert(start).elapsed();
                        crate::overlay::draw(&mut view, slot, elapsed, reserved);
                    }
                }
                encode(view.pixels.into_flattened())?
            }
        };
        let encoded_at = Instant::now();
        Ok(Upload {
            request,
            size,
            image,
            bytes,
            png8_crc32,
            shared,
            ends,
            sent: 0,
            paint,
            encode: encoded_at.duration_since(start) - paint,
            encoded_at,
            paint_cpu: cpu.saturating_sub(cpu_start),
            encode_cpu: thread_cpu(self.config.trace).saturating_sub(cpu),
            gpu: self.scene.gpu_stats(),
        })
    }
}

/// The unpaced camera advances on the rounded period of the terminal clock.
/// Number that grid, not uploads or alternating Kitty IDs. A resized repaint
/// keeps its number and missed deadlines leave holes. Never wrap a long run.
fn camera_slot(at: f64, fps: u32, speed: f64) -> u64 {
    let period = Duration::from_secs_f64(1. / f64::from(fps));
    (at / (period.as_secs_f64() * speed)).round() as u64
}

/// Return the width to keep clear of the readable clock.
fn mark_pose(view: &mut crate::raster::Raster<3>, slot: u64) -> usize {
    let Ok(number) = u16::try_from(slot) else {
        return 0;
    };
    let [hi, lo] = number.to_be_bytes();
    let check = hi.wrapping_mul(17).wrapping_add(lo.wrapping_mul(37)) ^ 0xa5;
    let bits = u32::from_be_bytes([0, hi, lo, check]);
    let [w, h] = view.size.map(|n| n as usize);
    let cell = w.div_ceil(92).max(2).min(w / 28).min(h / 6);
    if cell < 2 {
        return 0;
    }
    // A black margin, two white locator bars and two complementary data
    // rows. Each pair has constant brightness even as the number changes.
    for y in 0..6 {
        for x in 0..28 {
            let white = match (x, y) {
                (1..=26, 1 | 4) => true,
                (2..=25, 2 | 3) => (bits >> (25 - x)) & 1 == u32::from(y == 2),
                _ => false,
            };
            for row in y * cell..(y + 1) * cell {
                let start = row * w + x * cell;
                view.pixels[start..start + cell].fill([if white { 255 } else { 0 }; 3]);
            }
        }
    }
    28 * cell
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Raster;

    #[test]
    fn mark_uses_the_camera_grid_and_never_wraps() {
        let mut view = Raster {
            size: [184, 60],
            pixels: vec![[33; 3]; 184 * 60],
        };
        let step = Duration::from_secs_f64(1. / 37.).as_secs_f64() * 0.37;
        for n in [0_u32, 1, 259, 3600, 65535] {
            let slot = camera_slot(f64::from(n) * step, 37, 0.37);
            assert_eq!(mark_pose(&mut view, slot), 56);
            let cell = |x: usize, y: usize| view.pixels[y * 2 * 184 + x * 2][0];
            let mut word = 0;
            for x in 2..26 {
                assert_eq!(cell(x, 2), 255 - cell(x, 3));
                word = (word << 1) | u32::from(cell(x, 2) == 255);
            }
            assert_eq!(word >> 8, n);
            assert_eq!(word & 255, ((17 * (n >> 8) + 37 * (n & 255)) & 255) ^ 0xa5);
            assert_eq!(
                (cell(0, 1), cell(26, 4), cell(27, 4), cell(28, 4)),
                (0, 255, 0, 33)
            );
        }
        view.pixels.fill([33; 3]);
        assert_eq!(
            mark_pose(&mut view, camera_slot(65536. * step, 37, 0.37)),
            0
        );
        view.size = [2, 2];
        view.pixels.truncate(4);
        assert_eq!(mark_pose(&mut view, 0), 0);
        assert_eq!(view.pixels, [[33; 3]; 4]);
    }
}
