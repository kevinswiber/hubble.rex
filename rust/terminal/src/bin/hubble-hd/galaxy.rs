//! A grand-design spiral and foreground gas. Bake the disk
//! face-on so the camera can move, tilt and rotate it without repainting dust.
use crate::raster::Raster;
use std::f32::consts::{PI, TAU};

pub struct Random(pub u64);
impl Random {
    pub fn unit(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / 16777216.0
    }
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

struct Noise(Vec<f32>);
impl Noise {
    fn at(&self, x: f32, y: f32) -> f32 {
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let (u, v) = (smooth(0., 1., x - i as f32), smooth(0., 1., y - j as f32));
        let get = |a: i32, b: i32| self.0[((a & 255) + 256 * (b & 255)) as usize];
        let row = |b| get(i, b) * (1. - u) + get(i + 1, b) * u;
        row(j) * (1. - v) + row(j + 1) * v
    }
    fn clouds(&self, mut x: f32, mut y: f32) -> f32 {
        let mut sum = 0.;
        for amp in [0.46, 0.27, 0.16, 0.11] {
            sum += amp * self.at(x, y);
            (x, y) = (1.71 * x - 1.11 * y, 1.11 * x + 1.71 * y);
        }
        sum
    }
}

/// Precompute emission and absorption separately. The dense folds are dark
/// against a bright galaxy, while the edges glow against the black sky.
pub fn veil(seed: u64, size: u32) -> Raster<4> {
    let mut rng = Random(seed);
    let noise = Noise((0..65536).map(|_| rng.unit()).collect());
    let mut sheet = Raster::new([size, size]);
    let half = size as f32 * 0.5;
    for (idx, pixel) in sheet.pixels.iter_mut().enumerate() {
        let u = (idx as u32 % size) as f32 / half - 1.;
        let v = (idx as u32 / size) as f32 / half - 1.;
        let edge = (1. - u * u - v * v).max(0.).powi(2);
        let bend = noise.clouds(u * 2.8, v * 2.1) - 0.5;
        let y = v + bend * 0.7;
        let cloud = smooth(0.24, 0.76, noise.clouds(u * 3. + 40., y * 5.2 + 3.));
        let folds = noise.clouds(u * 5. + 10., y * 19. + 30.);
        let hue = smooth(0.33, 0.68, noise.clouds(u * 2. + 7., v * 3. + 28.));
        let light = edge * cloud * (0.12 + 1.7 * folds.powi(3));
        let dust = edge * cloud * (1. - smooth(0.28, 0.56, folds));
        *pixel = [
            (light * (51. + 91. * hue)) as u8,
            (light * (110. - 66. * hue)) as u8,
            (light * (159. - 66. * hue)) as u8,
            (dust * 198.) as u8,
        ];
    }
    sheet
}

/// Grow a bright knot over its neighboring samples, including sub-pixel stars.
pub fn glow(image: &mut Raster<3>, x: f32, y: f32, radius: f32, color: [f32; 3]) {
    let [w, h] = image.size;
    let peak = color[0].max(color[1]).max(color[2]);
    if peak < 1. {
        return;
    }
    #[cfg(all(test, feature = "gpu"))]
    if crate::gpu::tap::glow([x, y], radius, color, peak) {
        return;
    }
    // Each channel truncates to a byte before addition. Beyond this
    // distance even peak * exp(-d) is below exp(-0.01), leaving a margin
    // for rounding. Keep the original footprint for very bright sources.
    let reach = radius * (peak.ln() + 0.01).sqrt();
    let original = 2.5 * radius;
    let bounds = |center: f32, size: u32| {
        let (lo, hi) = if reach < original {
            ((center - reach).ceil(), center + reach)
        } else {
            (center - original, center + original)
        };
        (lo as u32)..=(hi as u32).min(size - 1)
    };
    let columns = bounds(x, w);
    for j in bounds(y, h) {
        for i in columns.clone() {
            let d = ((i as f32 - x).powi(2) + (j as f32 - y).powi(2)) / (radius * radius);
            let weight = (-d).exp();
            let p = &mut image.pixels[(j * w + i) as usize];
            for k in 0..3 {
                p[k] = p[k].saturating_add((weight * color[k]) as u8);
            }
        }
    }
}

pub fn spiral(seed: u64, size: u32) -> Raster<3> {
    let mut rng = Random(seed);
    let noise = Noise((0..65536).map(|_| rng.unit()).collect());
    let mut galaxy = Raster::new([size, size]);
    let half = size as f32 * 0.5;
    let wind = 2.8;
    let angle = TAU * rng.unit();
    let arm_phase = |u: f32, v: f32, r: f32| {
        angle
            + wind * (r + 0.075).ln()
            + 0.85 * (noise.clouds(2.9 * u, 2.9 * v) - 0.5) * smooth(0., 0.32, r)
    };
    for (idx, pixel) in galaxy.pixels.iter_mut().enumerate() {
        let u = (idx as u32 % size) as f32 / half - 1.;
        let v = (idx as u32 / size) as f32 / half - 1.;
        let r = (u * u + v * v).sqrt();
        if r >= 1. {
            continue;
        }
        let theta = v.atan2(u);
        let phase = (theta - arm_phase(u, v, r)) / PI;
        let x = phase - phase.round();
        let arm = (-((x - 0.055) / 0.16).powi(2)).exp();
        let gate = smooth(0.045, 0.23, r);
        let disk = (1. - smooth(0.62, 1., r)) * (-2.25 * r).exp();
        // Stretch small clouds along the spiral and cut a narrow, ragged
        // absorption lane into the leading edge of each arm.
        let (s, c) = (theta - 1.8 * (r + 0.075).ln()).sin_cos();
        let (p, q) = (r * c, r * s);
        let wisps = noise.clouds(p * 18., q * 18.);
        let knots = noise.clouds(u * 47., v * 47.);
        let dust = (x + 0.09 + 0.26 * (wisps - 0.5)) / 0.054;
        let lane = gate * ((-dust * dust).exp() * 0.87 + 0.50 * (knots - 0.3).max(0.));
        let hot = gate * arm * disk * (0.12 + 8.5 * wisps.powi(3)) * (0.18 + 2.7 * knots * knots);
        let old = disk * (0.25 + 0.3 * wisps) * (1. - 0.58 * gate + 0.68 * arm);
        let bulge = 2.4 * (-15. * r).exp() + 1.8 * (-62. * r).exp();
        let birth = hot * smooth(0.57, 0.82, noise.at(40. * u, 40. * v)) * 0.7;
        let light = [
            1.38 * bulge + old + 0.42 * hot + birth,
            0.89 * bulge + 0.85 * old + 0.81 * hot + 0.19 * birth,
            0.53 * bulge + 0.84 * old + 1.38 * hot + 0.48 * birth,
        ];
        for k in 0..3 {
            let l = light[k] * (1. - lane * [0.76, 0.93, 1.0][k]).max(0.04);
            pixel[k] = (255. * (1. - (-1.32 * l).exp())) as u8;
        }
    }
    // Sprinkle luminous blue associations and pink clouds along both arms.
    for _ in 0..19_000 {
        let r = 0.07 + 0.86 * rng.unit();
        let side = if rng.unit() < 0.5 { PI } else { 0. };
        let t = angle + wind * (r + 0.075).ln() + side;
        let a = arm_phase(r * t.cos(), r * t.sin(), r)
            + side
            + 0.17
            + (rng.unit() + rng.unit() - 1.) * 0.9;
        let (x, y) = ((1. + r * a.cos()) * half, (1. + r * a.sin()) * half);
        let bright = rng.unit().powi(5) * (1. - smooth(0.58, 0.96, r)) * smooth(0.08, 0.25, r);
        let nebula = rng.unit() < 0.066;
        let color = if nebula {
            [255., 77., 116.]
        } else {
            [155., 210., 255.]
        };
        let radius = if nebula {
            1.4 + rng.unit() * 2.9
        } else {
            0.57 + rng.unit() * 0.63
        };
        glow(
            &mut galaxy,
            x,
            y,
            radius * half / 512.,
            color.map(|c| c * bright),
        );
    }
    galaxy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tighter_glow_bounds_match_the_full_footprint() {
        let mut rng = Random(77);
        let mut image = Raster::new([41, 37]);
        for peak in [0.999, 1., 1.001, 2., 13., 47., 255., 512., 518., 1024.] {
            for radius in [0.21, 0.53, 1.1, 2.7, 7.0] {
                for sample in 0..32 {
                    let [x, y] = match sample {
                        0 => [16., 18.],
                        1 => [0.5, -0.5],
                        2 => [40., 36.],
                        _ => [rng.unit() * 61. - 10., rng.unit() * 57. - 10.],
                    };
                    let mut color = [peak, 0.31 * peak, 0.66 * peak];
                    color.rotate_left(sample % 3);
                    image.pixels.fill([0; 3]);
                    glow(&mut image, x, y, radius, color);

                    // Reference the original asymmetric integer bounds, even
                    // when the center is outside the pane or the peak exceeds 255.
                    let mut reference = Raster::new(image.size);
                    let r = 2.5 * radius;
                    for j in ((y - r) as u32)..=((y + r) as u32).min(36) {
                        for i in ((x - r) as u32)..=((x + r) as u32).min(40) {
                            let d = (i as f32 - x).powi(2) + (j as f32 - y).powi(2);
                            let weight = (-d / (radius * radius)).exp();
                            reference.pixels[(j * 41 + i) as usize] =
                                color.map(|k| (weight * k) as u8);
                        }
                    }
                    assert!(image.pixels == reference.pixels, "{peak} {radius} {x} {y}");
                }
            }
        }
    }
}
