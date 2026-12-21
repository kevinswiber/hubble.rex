//! The same two layers feed every presenter. Replacements are sampled at
//! absolute times, so skipping a deadline never slows the flight.
use crate::{
    camera::{self, DEEP_SECONDS, FOCUS, NEAR_SECONDS, Size},
    galaxy::{self, Random, glow, smooth},
    raster::Raster,
};

/// A new cohort fades in while older stars move past the edges. At a sheet
/// boundary identical seeds reproduce the same sky at its new magnification.
pub fn stars(size: Size, seed: u64, at: f64) -> Raster<3> {
    let mut sky = Raster::new(size);
    let [w, h] = size.map(|n| n as f32);
    let scale = (h / 620.).clamp(0.65, 2.0);
    let epoch = at / DEEP_SECONDS;
    for age in 0..=3 {
        let mut random = Random(seed.wrapping_add((epoch.floor() as i64 - age) as u64));
        let z = epoch.fract() as f32 + age as f32;
        let growth = z.exp2();
        let fade = smooth(0., 0.55, z) * (1. - smooth(2.5, 4., z));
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
            if x < -16. || y < -16. || x >= w + 16. || y >= h + 16. {
                continue;
            }
            let light = (13. + 180. * mass) * fade * growth.sqrt();
            let radius = (scale * (0.48 + 0.38 * mass) * growth.sqrt()).max(0.53);
            if mass > 0.92 {
                glow(
                    &mut sky,
                    x,
                    y,
                    radius * 3.1,
                    color.map(|c| c * light * 0.085),
                );
            }
            glow(&mut sky, x, y, radius, color.map(|c| c * light));
        }
    }
    sky
}

pub struct Scene {
    seed: u64,
    disk: Option<Raster<3>>,
    // Reuse the unexpanded star field between filtered frames.
    sky: Option<(f64, Raster<3>)>,
}

impl Scene {
    pub fn new(seed: u64, stars_only: bool) -> Self {
        Self {
            seed,
            disk: (!stars_only).then(|| galaxy::spiral(seed, 1024)),
            sky: None,
        }
    }

    /// Sample the same star texture as the retained modes, but map pixel
    /// centers through the unrounded camera. Draw the spiral at this tick's
    /// rotation and magnification before handing one RGB image to the terminal.
    pub fn filtered(&mut self, size: Size, at: f64) -> Raster<3> {
        let base = sky_time(at);
        if self
            .sky
            .as_ref()
            .is_none_or(|(start, sky)| *start != base || sky.size != size)
        {
            self.sky = Some((base, stars(size, self.seed, base)));
        }
        let sky = &self.sky.as_ref().unwrap().1;
        let mut view = Raster::new(size);
        let span = camera::span(at - base, DEEP_SECONDS) as f32;
        let [w, h] = size;
        let [dx, dy] = [w, h].map(|n| n as f32);
        let x0 = (1. - span) * (FOCUS[0] as f32 * dx - 0.5);
        let y0 = (1. - span) * (FOCUS[1] as f32 * dy - 0.5);
        for (j, row) in view.pixels.chunks_exact_mut(w as usize).enumerate() {
            for (i, pixel) in row.iter_mut().enumerate() {
                *pixel = sky.sample(x0 + i as f32 * span, y0 + j as f32 * span);
            }
        }
        self.project(size, at, |idx, rgb, alpha| {
            let background = &mut view.pixels[idx];
            for k in 0..3 {
                background[k] = ((u32::from(rgb[k]) * u32::from(alpha)
                    + u32::from(background[k]) * (255 - u32::from(alpha))
                    + 127)
                    / 255) as u8;
            }
        });
        view
    }

    /// Transparent pane-sized layer. Kitty composites this over the sky.
    pub fn foreground(&self, size: Size, at: f64) -> Raster<4> {
        let mut image = Raster::new(size);
        self.project(size, at, |idx, [r, g, b], a| {
            image.pixels[idx] = [r, g, b, a]
        });
        image
    }

    fn project(&self, [w, h]: Size, at: f64, mut put: impl FnMut(usize, [u8; 3], u8)) {
        let Some(disk) = &self.disk else { return };
        let age = (at + 4.) % 24.;
        let gain = (age / NEAR_SECONDS).exp2() as f32;
        let opacity = smooth(0., 3., age as f32) * (1. - smooth(19., 24., age as f32));
        let radius = 0.24 * h as f32 * gain;
        let cx = FOCUS[0] as f32 * w as f32 - 0.051 * h as f32 * gain - 0.5;
        let cy = FOCUS[1] as f32 * h as f32 - 0.018 * h as f32 * gain - 0.5;
        let half = 0.5 * disk.size[0] as f32;
        // Invert the inclined disk's fixed position angle, then its spin.
        let (s, c) = (-0.43_f32).sin_cos();
        let (sn, cs) = (0.043 * age as f32).sin_cos();
        let transform = |x: f32, y: f32| {
            let u = (x * c + y * s) * half / radius;
            let v = (y * c - x * s) * half / (radius * 0.68);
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
                let light = disk.sample(half + u, half + v);
                // Convert the emissive texture to straight alpha only after
                // interpolation. Faint outer arms let the background through.
                let intensity = light[0].max(light[1]).max(light[2]);
                if intensity == 0 {
                    continue;
                }
                let a = (intensity as f32 * 1.6).min(255.);
                let rgb = light.map(|c| (c as f32 * 255. / a).round() as u8);
                put((y * w + x) as usize, rgb, (a * opacity).round() as u8);
            }
        }
    }
}

pub fn sky_time(at: f64) -> f64 {
    let period = camera::deep_period();
    (at / period).floor() * period
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stars_are_stable_and_time_addressable() {
        let mut scene = Scene::new(3, true);
        let size = [176, 100];
        let first = scene.filtered(size, 0.);
        assert_eq!(first.pixels, stars(size, 3, 0.).pixels);
        let next = scene.filtered(size, 1. / 60.);
        assert_ne!(next.pixels, first.pixels);
        scene.filtered(size, 5.);
        assert_eq!(next.pixels, scene.filtered(size, 1. / 60.).pixels);
    }
}
