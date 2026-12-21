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
}

pub struct Upload {
    pub request: Request,
    pub size: Size,
    pub image: Image,
    pub bytes: Vec<u8>,
    pub shared: Option<shared::Prepared>,
    // Exclusive ends of independent transfers, including the base image.
    pub ends: VecDeque<usize>,
    pub sent: usize,
    pub paint: Duration,
    pub encode: Duration,
    pub paint_cpu: Duration,
    pub encode_cpu: Duration,
}

pub struct Painter {
    scene: Scene,
    config: Config,
    encoder: Encoder,
    palette: Option<Box<Palette>>,
    band_limit: Option<usize>,
}

impl Painter {
    pub fn new(config: Config, band_limit: Option<usize>) -> Self {
        Self {
            scene: Scene::new(config.seed, config.scene),
            config,
            encoder: Encoder::default(),
            palette: (config.format == Format::Png8).then(|| Box::new(Palette::new())),
            band_limit,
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
        let mut encode = |mut pixels: Vec<u8>| -> io::Result<_> {
            let paint = start.elapsed();
            let cpu = thread_cpu(self.config.trace);
            if self.config.format == Format::Shm {
                let (image, frame) =
                    shared::Prepared::upload(&mut bytes, id, size[0], size[1], pixels)?;
                shared = Some(frame);
                ends.push_back(bytes.len());
                return Ok((image, paint, cpu));
            }
            if let Some(palette) = &mut self.palette {
                let indices = palette.indices(&mut pixels);
                let image = self.encoder.upload_indexed_png(
                    &mut bytes,
                    id,
                    size[0],
                    size[1],
                    indices,
                    &palette.colors,
                )?;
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
            Layer::Composite => encode(self.scene.filtered(source, at).pixels.into_flattened())?,
        };
        Ok(Upload {
            request,
            size,
            image,
            bytes,
            shared,
            ends,
            sent: 0,
            paint,
            encode: start.elapsed() - paint,
            paint_cpu: cpu.saturating_sub(cpu_start),
            encode_cpu: thread_cpu(self.config.trace).saturating_sub(cpu),
        })
    }
}
