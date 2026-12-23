//! The same two layers feed every presenter. Replacements are sampled at
//! absolute times, so skipping a deadline never slows the flight.
use crate::{
    camera::{DEEP_SECONDS, FOCUS, NEAR_SECONDS, Size},
    config::{Mode, SceneKind},
    field::Field,
    galaxy::{self, Random, glow, smooth},
    pass::Pass,
    raster::{Raster, Texture},
};

/// Approximate the footprint of a unit pixel by a Gaussian with the same
/// variance (1/12 per axis). glow() uses exp(-d²/r²), whose variance is r²/2.
/// Keep the integral of the spot constant as its peak gets wider and dimmer.
pub fn pixel_filter(radius: f32, light: f32) -> (f32, f32) {
    let area = radius * radius;
    let filtered = area + 1. / 6.;
    (filtered.sqrt(), light * area / filtered)
}

/// Each cohort repeats the same random draws as it grows and moves offscreen.
pub fn stars(size: Size, seed: u64, at: f64, mode: Mode) -> Raster<3> {
    const HALO: f32 = 3.1;
    let mut sky = Raster::new(size);
    let [w, h] = size.map(|n| n as f32);
    let scale = (h / 620.).clamp(0.65, 2.0);
    let epoch = at / DEEP_SECONDS;
    for age in 0..=3 {
        let mut random = Random(seed.wrapping_add((epoch.floor() as i64 - age) as u64));
        let z = epoch.fract() as f32 + age as f32;
        let growth = z.exp2();
        let fade = smooth(0., 0.55, z) * (1. - smooth(2.5, 4., z));
        // At large sizes glow() can reach the pane from farther away than
        // the retained sky's 16-pixel margin. Bound the whole cohort once.
        let margin = if mode == Mode::Filtered {
            (2.5 * HALO * scale * (0.48 + 0.38) * growth.sqrt()).max(16.)
        } else {
            16.
        };
        for _ in 0..7500 {
            let mut projected = |axis: f64, extent: f32| {
                let focus = axis as f32;
                (focus + (random.unit() - focus) * growth) * extent - 0.5
            };
            let (x, y) = (projected(FOCUS[0], w), projected(FOCUS[1], h));
            // Consume the same draws even when a star leaves the viewport.
            let mass = random.unit().powi(7);
            let color = match random.unit() {
                u if u < 0.32 => [1., 0.67, 0.39],
                u if u < 0.58 => [0.63, 0.78, 1.],
                _ => [1., 0.94, 0.83],
            };
            if x < -margin || y < -margin || x >= w + margin || y >= h + margin {
                continue;
            }
            let light = (13. + 180. * mass) * fade * growth.sqrt();
            let radius = (scale * (0.48 + 0.38 * mass) * growth.sqrt()).max(0.53);
            if mass > 0.92 {
                glow(
                    &mut sky,
                    x,
                    y,
                    radius * HALO,
                    color.map(|c| c * light * 0.085),
                );
            }
            let (radius, light) = if mode == Mode::Filtered {
                pixel_filter(radius, light)
            } else {
                (radius, light)
            };
            // Every channel below one truncates to zero in glow().
            if light >= 1. {
                glow(&mut sky, x, y, radius, color.map(|c| c * light));
            }
        }
    }
    sky
}

pub struct Scene {
    seed: u64,
    foreground: Foreground,
}

enum Foreground {
    Empty,
    Spiral(Raster<3>),
    Passage(Box<Pass>),
    Field(Box<Field>),
}

/// All distances are in samples. Incline the spinning face-on texture, then
/// turn its major axis to the requested position angle in the viewport.
#[derive(Clone, Copy)]
pub struct Pose {
    pub center: [f32; 2],
    pub radius: f32,
    pub flat: f32,
    pub angle: f32,
    pub spin: f32,
}

/// Straight-alpha conversion depends on just two bytes. Store the same
/// rounded values as the per-pixel division, once for the rotating disk.
static STRAIGHT: [[u8; 256]; 256] = {
    let mut table = [[0; 256]; 256];
    let mut peak = 1;
    while peak < 256 {
        let alpha = (peak as f32 * 1.6).min(255.);
        let mut channel = 0;
        while channel <= peak {
            table[peak][channel] = (channel as f32 * 255. / alpha).round() as u8;
            channel += 1;
        }
        peak += 1;
    }
    table
};

impl Scene {
    /// Paint the field on a GPU once a device is ready. Only a build with
    /// the `gpu` feature can.
    pub fn use_gpu(&mut self) {
        #[cfg(feature = "gpu")]
        if let Foreground::Field(field) = &mut self.foreground {
            field.use_gpu();
        }
    }

    /// What the GPU painter has done so far. All zero without one.
    pub fn gpu_stats(&self) -> crate::trace::GpuStats {
        match &self.foreground {
            #[cfg(feature = "gpu")]
            Foreground::Field(field) => field.gpu_stats(),
            _ => Default::default(),
        }
    }

    pub fn new(seed: u64, kind: SceneKind) -> Self {
        Self {
            seed,
            foreground: match kind {
                SceneKind::Stars => Foreground::Empty,
                SceneKind::Flight => Foreground::Spiral(galaxy::spiral(seed, 1024)),
                SceneKind::Pass => Foreground::Passage(Box::new(Pass::new(seed))),
                SceneKind::Field(opt) => Foreground::Field(Box::new(Field::new(seed, opt))),
            },
        }
    }

    /// Project each star at the requested time. Zooming a cached sky
    /// changes its sampling grid every 10% of growth, making the stars
    /// snap back to sharp points together on the replacement frame.
    pub fn filtered(&mut self, size: Size, at: f64, crowd_fade: f32) -> Raster<3> {
        let sky = || stars(size, self.seed, at, Mode::Filtered);
        match &mut self.foreground {
            Foreground::Field(field) => field.draw(size, at, crowd_fade),
            Foreground::Empty => sky(),
            Foreground::Spiral(disk) => {
                let mut view = sky();
                let (pose, opacity) = Pose::flight(size, at);
                pose.draw(&mut view, disk, opacity);
                view
            }
            Foreground::Passage(pass) => {
                let mut view = sky();
                pass.draw(&mut view, at);
                view
            }
        }
    }

    /// Transparent pane-sized layer. Kitty composites this over the sky.
    pub fn foreground(&self, size: Size, at: f64) -> Raster<4> {
        let mut image = Raster::new(size);
        if let Foreground::Spiral(disk) = &self.foreground {
            let (pose, opacity) = Pose::flight(size, at);
            pose.project(disk, size, opacity, |idx, [r, g, b], a| {
                image.pixels[idx] = [r, g, b, a]
            });
        }
        image
    }
}

impl Pose {
    /// Project a fixed place in the face-on disk. This is the forward
    /// transform corresponding to sample(), including the mirrored cases.
    pub fn point(self, [u, v]: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.angle.sin_cos();
        let (sn, cs) = self.spin.sin_cos();
        let x = self.radius * (u * cs - v * sn);
        let y = self.radius * self.flat * (v * cs + u * sn);
        [
            self.center[0] + c * x - s * y,
            self.center[1] + s * x + c * y,
        ]
    }

    fn flight([w, h]: Size, at: f64) -> (Self, f32) {
        let age = (at + 4.) % 24.;
        let gain = (age / NEAR_SECONDS).exp2() as f32;
        let opacity = smooth(0., 3., age as f32) * (1. - smooth(19., 24., age as f32));
        let radius = 0.24 * h as f32 * gain;
        let cx = FOCUS[0] as f32 * w as f32 - 0.051 * h as f32 * gain - 0.5;
        let cy = FOCUS[1] as f32 * h as f32 - 0.018 * h as f32 * gain - 0.5;
        (
            Self {
                center: [cx, cy],
                radius,
                flat: 0.68,
                angle: -0.43,
                spin: 0.043 * age as f32,
            },
            opacity,
        )
    }

    pub fn draw(self, view: &mut Raster<3>, disk: &impl Texture<3>, opacity: f32) {
        self.project(disk, view.size, opacity, |idx, rgb, alpha| {
            let background = &mut view.pixels[idx];
            for k in 0..3 {
                background[k] = ((u32::from(rgb[k]) * u32::from(alpha)
                    + u32::from(background[k]) * (255 - u32::from(alpha))
                    + 127)
                    / 255) as u8;
            }
        });
    }

    fn project(
        self,
        disk: &impl Texture<3>,
        size: Size,
        opacity: f32,
        mut put: impl FnMut(usize, [u8; 3], u8),
    ) {
        let alpha: [u8; 256] =
            std::array::from_fn(|i| ((i as f32 * 1.6).min(255.) * opacity).round() as u8);
        self.sample(disk, size, |idx, light| {
            // Convert the emissive texture to straight alpha only after
            // interpolation. Faint outer arms let the background through.
            let intensity = light[0].max(light[1]).max(light[2]);
            if intensity != 0 {
                let colors = &STRAIGHT[intensity as usize];
                put(
                    idx,
                    light.map(|c| colors[c as usize]),
                    alpha[intensity as usize],
                );
            }
        });
    }

    pub fn sample<const N: usize>(
        self,
        disk: &impl Texture<N>,
        [w, h]: Size,
        mut put: impl FnMut(usize, [u8; N]),
    ) {
        let Self {
            center: [cx, cy],
            radius,
            flat,
            angle,
            spin,
        } = self;
        let half = 0.5 * disk.side() as f32;
        // Invert the inclined disk's fixed position angle, then its spin.
        let (s, c) = angle.sin_cos();
        let (sn, cs) = spin.sin_cos();
        let transform = |x: f32, y: f32| {
            let u = (x * c + y * s) * half / radius;
            let v = (y * c - x * s) * half / (radius * flat);
            (u * cs + v * sn, v * cs - u * sn)
        };
        let (ux, vx) = transform(1., 0.);
        let (uy, vy) = transform(0., 1.);
        for y in (cy - radius).max(0.) as u32..((cy + radius).ceil() as u32).min(h) {
            for x in (cx - radius).max(0.) as u32..((cx + radius).ceil() as u32).min(w) {
                let u = ux * (x as f32 - cx) + uy * (y as f32 - cy);
                let v = vx * (x as f32 - cx) + vy * (y as f32 - cy);
                if u * u + v * v >= half * half {
                    continue;
                }
                put((y * w + x) as usize, disk.at(half + u, half + v));
            }
        }
    }
}

pub fn sky_time(at: f64) -> f64 {
    let period = crate::camera::deep_period();
    (at / period).floor() * period
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flash_projects_to_the_same_pixel_as_its_inclined_disk() {
        let mut texture = Raster::<3>::new([128, 128]);
        for (i, pixel) in texture.pixels.iter_mut().enumerate() {
            *pixel = [(i % 128) as u8, (i / 128) as u8, 255];
        }
        for flat in [-0.4, 0.75, 1.] {
            let mut pose = Pose {
                center: [0.; 2],
                radius: 72.,
                flat,
                angle: 0.82,
                spin: 1.36,
            };
            let spot = [0.5, -0.25];
            pose.center = pose.point(spot).map(|c| 75. - c);
            let mut rgb = None;
            pose.sample(&texture, [150, 150], |i, p| {
                if i == 75 * 150 + 75 {
                    rgb = Some(p);
                }
            });
            assert_eq!(rgb, Some([96, 48, 255]));
        }
    }

    #[test]
    fn a_small_star_keeps_its_light_and_tracks_the_camera() {
        // Move diagonally across a pixel. Point sampling makes the star
        // brighten at integer coordinates and dim between them.
        let (radius, light) = pixel_filter(0.53, 64.);
        let mut energy = [0.; 64];
        let mut error = 0.;
        for (i, sum) in energy.iter_mut().enumerate() {
            let x = 6. + i as f32 / 64.;
            let mut image = Raster::new([14, 14]);
            glow(&mut image, x, x, radius, [light; 3]);
            let mut moment = 0.;
            for (index, rgb) in image.pixels.iter().enumerate() {
                let value = f32::from(rgb[0]);
                *sum += value;
                moment += (index % 14) as f32 * value;
            }
            error += (moment / *sum - x).powi(2);
        }
        let mean = energy.iter().sum::<f32>() / 64.;
        let variance = energy.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / 64.;
        let variation = variance.sqrt() / mean;
        let drift = (error / 64.).sqrt();
        assert!((50.0..56.).contains(&mean), "average light {mean}");
        assert!(variation < 0.05, "relative light variation {variation}");
        assert!(drift < 0.04, "centroid error {drift} pixels");
    }

    #[test]
    fn a_wide_halo_leaves_the_view_gradually() {
        // At this time a bright seed 3 star crosses 16 samples beyond the
        // right edge. Its halo still reaches row 222 in the last column.
        let mut sky = Scene::new(3, SceneKind::Stars);
        let mut red = |at| sky.filtered([1024, 1240], at, 0.).pixels[222 * 1024 + 1023][0];
        let before = red(11.4315);
        let after = red(11.4325);
        assert!(
            before >= 4 && before.abs_diff(after) <= 1,
            "{before} -> {after}"
        );
    }

    #[test]
    fn alpha_conversion_keeps_the_original_rounding() {
        for (peak, row) in STRAIGHT.iter().enumerate().skip(1) {
            let a = (peak as f32 * 1.6).min(255.);
            for (channel, &color) in row.iter().enumerate().take(peak + 1) {
                assert_eq!(color, (channel as f32 * 255. / a).round() as u8);
            }
        }
    }

    #[test]
    fn successive_hybrid_poses_are_visible_and_match_filtered_composition() {
        let mut flight = Scene::new(3, SceneKind::Flight);
        let mut background = Scene::new(3, SceneKind::Stars);
        let size = [260, 146];
        let mut previous = Vec::new();
        for t in [1., 1.05, 13., 17.5] {
            let disk = flight.foreground(size, t);
            assert!(disk.pixels.iter().any(|px| px[3] != 0));
            assert!(previous != disk.pixels);
            let mut sky = background.filtered(size, t, 0.);
            for (dst, src) in sky.pixels.iter_mut().zip(&disk.pixels) {
                let opacity = u32::from(src[3]);
                for i in 0..3 {
                    dst[i] =
                        ((u32::from(src[i]) * opacity + u32::from(dst[i]) * (255 - opacity) + 127)
                            / 255) as u8;
                }
            }
            assert!(sky.pixels == flight.filtered(size, t, 0.).pixels);
            previous = disk.pixels;
        }
    }

    #[test]
    fn stars_are_stable_and_time_addressable() {
        let mut scene = Scene::new(3, SceneKind::Stars);
        let size = [176, 100];
        let first = scene.filtered(size, 0., 0.);
        assert_eq!(first.pixels, stars(size, 3, 0., Mode::Filtered).pixels);
        let next = scene.filtered(size, 1. / 60., 0.);
        assert_ne!(next.pixels, first.pixels);
        scene.filtered(size, 5., 0.);
        assert_eq!(next.pixels, scene.filtered(size, 1. / 60., 0.).pixels);
    }
}
