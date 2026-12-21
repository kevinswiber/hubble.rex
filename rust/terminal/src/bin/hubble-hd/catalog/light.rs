//! A galaxy is painted once in linear light. Dust catches the light from
//! the nucleus, stars and nebulae are added, then a pyramid spreads the glow.
use crate::{
    galaxy::{Random, smooth},
    raster::Raster,
};
use std::{f32::consts::TAU, sync::LazyLock};

pub(super) type Rgb = [f32; 3];
pub(super) const SCATTER: f32 = 0.5;
pub(super) const WARM: [Rgb; 4] = [
    [1., 0.86, 0.62],
    [1., 0.78, 0.50],
    [1., 0.91, 0.74],
    [1., 0.82, 0.62],
];
pub(super) const COOL: [[Rgb; 2]; 5] = [
    [[0.56, 0.78, 1.25], [0.76, 0.87, 1.15]],
    [[0.45, 0.88, 1.20], [0.62, 0.74, 1.30]],
    [[0.60, 0.72, 1.30], [0.84, 0.74, 1.20]],
    [[0.70, 0.86, 1.15], [0.95, 0.90, 1.02]],
    [[0.50, 0.80, 1.30], [0.66, 0.92, 1.10]],
];
pub(super) const GLOW: [Rgb; 4] = [
    [1.20, 0.30, 0.46],
    [1.15, 0.34, 0.70],
    [1.25, 0.40, 0.36],
    [1.05, 0.36, 0.90],
];
pub(super) const DUST: [Rgb; 3] = [[0.50, 0.90, 1.40], [0.42, 0.95, 1.60], [0.62, 0.95, 1.25]];

pub(super) fn pick<T: Copy, const N: usize>(rng: &mut Random, items: &[T; N]) -> T {
    items[(rng.unit() * N as f32) as usize]
}

#[inline]
pub(super) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

#[inline]
pub(super) fn fade(r: f32, from: f32) -> f32 {
    smooth(1., from, r)
}

/// Periodic value noise. The offsets between octaves prevent the small
/// details lining up at the center of the lattice.
pub(super) struct Noise(Box<[f32]>);

impl Noise {
    pub(super) fn new(rng: &mut Random) -> Self {
        Self((0..65536).map(|_| rng.unit()).collect())
    }

    #[inline]
    pub(super) fn at(&self, x: f32, y: f32) -> f32 {
        let (ix, iy) = (x.floor(), y.floor());
        let curve = |v: f32| v * v * (3. - 2. * v);
        let (u, v) = (curve(x - ix), curve(y - iy));
        let (x, y) = ((ix as i32 & 255) as usize, (iy as i32 & 255) as usize);
        let row = |j: usize| {
            let left = self.0[j * 256 + x];
            let right = self.0[j * 256 + ((x + 1) & 255)];
            left + (right - left) * u
        };
        let top = row(y);
        top + (row((y + 1) & 255) - top) * v
    }

    #[inline]
    pub(super) fn clouds(&self, mut x: f32, mut y: f32, octaves: u32) -> f32 {
        let (mut sum, mut amplitude, mut total) = (0., 1., 0.);
        for _ in 0..octaves {
            sum += amplitude * self.at(x, y);
            total += amplitude;
            x = 2.03 * x + 17.1;
            y = 2.03 * y + 9.7;
            amplitude *= 0.55;
        }
        sum / total
    }

    #[inline]
    pub(super) fn vein(&self, x: f32, y: f32, octaves: u32) -> f32 {
        1. - (2. * self.clouds(x, y, octaves) - 1.).abs()
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sample {
    pub(super) rgb: Rgb,
    pub(super) stars: f32,
    pub(super) births: f32,
    pub(super) dust: f32,
}

pub(super) struct Lamp {
    pub(super) bulge: f32,
    pub(super) tint: Rgb,
    pub(super) bright: f32,
    pub(super) strength: f32,
}

/// Densities are sampled at the same pixel centers as the light. The mean
/// includes the empty sky so a narrow arm can host many more knots.
pub(super) struct Density {
    size: u32,
    map: Vec<f32>,
    pub(super) mean: f32,
}

impl Density {
    fn new(size: u32) -> Self {
        Self {
            size,
            map: vec![0.; (size * size) as usize],
            mean: 0.,
        }
    }

    pub(super) fn sprinkle(
        &self,
        rng: &mut Random,
        mut count: u32,
        most: f32,
        mut place: impl FnMut(&mut Random, f32, f32, f32),
    ) {
        if self.mean <= 0. {
            return;
        }
        let side = self.size as f32;
        // Stop looking on the sparse outskirts after a bounded number of trials.
        for _ in 0..count * 60 {
            let (x, y) = (rng.unit() * side, rng.unit() * side);
            let here = self.map[(y as u32 * self.size + x as u32) as usize];
            if here > rng.unit() * most {
                place(rng, x, y, here);
                count -= 1;
                if count == 0 {
                    break;
                }
            }
        }
    }
}

pub(super) struct Light {
    pub(super) size: u32,
    pub(super) pixels: Vec<Rgb>,
}

impl Light {
    fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![[0.; 3]; (size * size) as usize],
        }
    }

    /// A spot narrower than half a pixel is widened at constant total flux.
    /// Keep fractional light here, especially for unresolved star clusters.
    pub(super) fn dab(&mut self, x: f32, y: f32, wide: f32, color: Rgb) {
        let width = wide.max(0.55);
        let color = color.map(|v| v * (wide / width).powi(2));
        let reach = 2.4 * width + 0.5;
        let sharp = -1. / (width * width);
        let bounds = |center: f32| {
            let lo = ((center - reach) as usize).min(self.size as usize);
            let hi = ((center + reach + 1.) as usize).min(self.size as usize);
            lo..hi
        };
        let columns = bounds(x);
        for j in bounds(y) {
            let row = j * self.size as usize;
            let dy2 = (j as f32 + 0.5 - y).powi(2);
            for i in columns.clone() {
                let d2 = (i as f32 + 0.5 - x).powi(2) + dy2;
                let weight = (d2 * sharp).exp();
                for (channel, add) in self.pixels[row + i].iter_mut().zip(color) {
                    *channel += add * weight;
                }
            }
        }
    }

    pub(super) fn nebula(
        &mut self,
        rng: &mut Random,
        x: f32,
        y: f32,
        wide: f32,
        bright: f32,
        glow: Rgb,
    ) {
        let color = glow.map(|v| 0.55 * bright * v);
        let puffs = if wide > 1.6 { 2 + wide as u32 } else { 1 };
        for _ in 0..puffs {
            let off = if wide > 1.6 {
                wide * 0.9 * rng.unit().sqrt()
            } else {
                0.
            };
            let (s, c) = (TAU * rng.unit()).sin_cos();
            self.dab(
                x + off * c,
                y + off * s,
                wide * (0.35 + 0.4 * rng.unit()),
                color,
            );
        }
        // The hot stars sit slightly off-center in their cloud.
        for _ in 0..if wide > 3. { 3 } else { 1 } {
            let off = wide * 0.5 * rng.unit();
            let (s, c) = (TAU * rng.unit()).sin_cos();
            self.dab(
                x + off * c,
                y + off * s,
                (wide * 0.22).max(0.6),
                [0.8 * bright, 0.7 * bright, 0.8 * bright],
            );
        }
    }

    /// Counts are per 1024-square disk. Smaller disks have proportionally
    /// fewer star-forming regions, clusters and individually resolved stars.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn newborn(
        &mut self,
        rng: &mut Random,
        scale: f32,
        stars: &Density,
        births: &Density,
        cool: [Rgb; 2],
        glow: Rgb,
        counts: [f32; 3],
    ) {
        let [clouds, clusters, singles] = counts.map(|n| (n * scale * scale) as u32);
        births.sprinkle(rng, clouds, births.mean * 4., |rng, x, y, _| {
            let most = 0.8 + 6. * rng.unit().powi(4);
            for i in 0..1 + (rng.unit() * 6.) as u32 {
                let wide = if i == 0 {
                    most
                } else {
                    0.7 + most * 0.6 * rng.unit()
                };
                let bright = 0.3 + 0.6 * rng.unit();
                let away = if i == 0 {
                    0.
                } else {
                    most * (1. + 3. * rng.unit()) * scale
                };
                let (s, c) = (TAU * rng.unit()).sin_cos();
                self.nebula(rng, x + away * c, y + away * s, wide * scale, bright, glow);
            }
        });
        stars.sprinkle(rng, clusters, stars.mean * 4., |rng, x, y, _| {
            let wide = (0.7 + 1.5 * rng.unit().powi(2)) * scale;
            let bright = 0.1 + 0.8 * rng.unit().powi(3);
            let color = mix(cool[0], cool[1], rng.unit());
            self.dab(x, y, wide, color.map(|v| v * bright));
        });
        if self.size > 300 {
            stars.sprinkle(rng, singles, stars.mean * 3., |rng, x, y, _| {
                let bright = 0.04 + 0.55 * rng.unit().powi(7);
                let color = if rng.unit() < 0.1 {
                    [1.2, 0.75, 0.45]
                } else {
                    [0.75, 0.88, 1.15]
                };
                self.dab(x, y, 0.6, color.map(|v| v * bright));
            });
        }
    }

    pub(super) fn swarm(&mut self, rng: &mut Random, scale: f32, balls: &Density, count: f32) {
        let n = (count * scale * scale) as u32;
        balls.sprinkle(rng, n, balls.mean * 6., |rng, x, y, _| {
            let bright = 0.1 + 0.45 * rng.unit().powi(3);
            self.dab(
                x,
                y,
                (0.7 + 0.5 * rng.unit()) * scale,
                [bright, bright * 0.9, bright * 0.7],
            );
        });
    }

    /// Sample the radial slope across each dust lane. A slope facing the
    /// nucleus catches warm light. The far side falls into shadow.
    fn relief(&mut self, thick: &[f32], lamp: &Lamp) {
        let side = self.size as usize;
        let half = self.size as f32 * 0.5;
        let step = (self.size as f32 / 340.).max(1.5);
        let reach = 0.12 + 2. * lamp.bulge;
        let edge = step.ceil() as usize + 1;
        let at = |x: f32, y: f32| {
            let index = y as usize * side + x as usize;
            let (fx, fy) = (x.fract(), y.fract());
            let row = |i: usize| thick[i] + (thick[i + 1] - thick[i]) * fx;
            let top = row(index);
            top + (row(index + side) - top) * fy
        };
        for j in edge..side - edge {
            let v = (j as f32 + 0.5) / half - 1.;
            for i in edge..side - edge {
                let u = (i as f32 + 0.5) / half - 1.;
                let r = (u * u + v * v).sqrt();
                if r <= 0.004 || r >= 0.97 {
                    continue;
                }
                let (dx, dy) = (u / r * step, v / r * step);
                let slope = at(i as f32 + dx, j as f32 + dy) - at(i as f32 - dx, j as f32 - dy);
                let near =
                    lamp.strength * lamp.bright * smooth(0.5 * lamp.bulge, 2. * lamp.bulge, r)
                        / (1. + (r / reach).powi(2));
                let index = j * side + i;
                let pixel = &mut self.pixels[index];
                if slope > 0. {
                    let lit = 0.36 * near * slope / (1. + slope) * (-0.8 * thick[index]).exp();
                    for (channel, tint) in pixel.iter_mut().zip(lamp.tint) {
                        *channel += lit * tint;
                    }
                } else {
                    let shade = 1. / (1. - 1.5 * near * slope / (1. - slope));
                    *pixel = pixel.map(|v| v * shade);
                }
            }
        }
    }

    fn halve(&self) -> Self {
        let size = self.size / 2;
        let stride = self.size as usize;
        let mut out = Self::new(size);
        for (y, row) in out.pixels.chunks_exact_mut(size as usize).enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                let i = 2 * (y * stride + x);
                let light = &self.pixels;
                *pixel = std::array::from_fn(|c| {
                    0.25 * (light[i][c]
                        + light[i + 1][c]
                        + light[i + stride][c]
                        + light[i + stride + 1][c])
                });
            }
        }
        out
    }

    fn spread(&mut self, smaller: &Self, keep: f32, amount: f32) {
        let side = smaller.size as usize;
        let ratio = smaller.size as f32 / self.size as f32;
        let axis: Vec<_> = (0..self.size)
            .map(|i| {
                let v = ((i as f32 + 0.5) * ratio - 0.5).clamp(0., smaller.size as f32 - 1.001);
                (v as usize, v.fract())
            })
            .collect();
        for (row, &(y, fy)) in self.pixels.chunks_exact_mut(self.size as usize).zip(&axis) {
            let top = &smaller.pixels[y * side..];
            let bottom = &top[side..];
            for (pixel, &(x, fx)) in row.iter_mut().zip(&axis) {
                let a = mix(top[x], top[x + 1], fx);
                let b = mix(bottom[x], bottom[x + 1], fx);
                for (channel, haze) in pixel.iter_mut().zip(mix(a, b, fy)) {
                    *channel = *channel * keep + amount * haze;
                }
            }
        }
    }

    fn diffuse(&mut self, scatter: f32) {
        // First soften the sharpest details with the telescope's half-size
        // image. The diffuse light starts two octaves down from that result.
        if self.size >= 256 {
            self.spread(&self.halve(), 0.62, 0.38);
        }
        if scatter <= 0. {
            return;
        }
        let mut glow = self.halve().halve();
        let mut levels = Vec::new();
        while glow.size > 8 {
            let next = glow.halve();
            levels.push(glow);
            glow = next;
        }
        while let Some(mut larger) = levels.pop() {
            larger.spread(&glow, 0.42, 0.62);
            glow = larger;
        }
        let step = 2. / glow.size as f32;
        for (j, row) in glow.pixels.chunks_exact_mut(glow.size as usize).enumerate() {
            let v = (j as f32 + 0.5) * step - 1.;
            for (i, pixel) in row.iter_mut().enumerate() {
                let u = (i as f32 + 0.5) * step - 1.;
                let edge = fade((u * u + v * v).sqrt(), 0.6);
                *pixel = pixel.map(|v| v * edge);
            }
        }
        self.spread(&glow, 1. - 0.45 * scatter, scatter);
    }

    fn expose(self) -> Raster<3> {
        // Pose and Mipmaps take RGB bytes. Apply the Lua exposure curve once
        // to the finished texture, after all linear-light additions.
        const STEPS: usize = 4096;
        const TOP: f32 = 5.;
        static CURVE: LazyLock<[u8; STEPS + 1]> = LazyLock::new(|| {
            std::array::from_fn(|i| {
                let raw = i as f32 * TOP / STEPS as f32;
                (262. * (1. - (-1.45 * raw).exp()).powf(0.92) + 0.5) as u8
            })
        });
        let curve = &*CURVE;
        let pixels = self
            .pixels
            .into_iter()
            .map(|p| p.map(|v| curve[((v * (STEPS as f32 / TOP)) as usize).min(STEPS)]))
            .collect();
        Raster {
            size: [self.size; 2],
            pixels,
        }
    }
}

pub(super) fn picture(
    size: u32,
    mut paint: impl FnMut(f32, f32, f32) -> Sample,
    scatter: impl FnOnce(&mut Light, &Density, &Density),
    glow: f32,
    lamp: Option<Lamp>,
) -> Raster<3> {
    let mut light = Light::new(size);
    let mut first = Density::new(size);
    let mut second = Density::new(size);
    let lamp = lamp.filter(|lamp| lamp.strength > 0.);
    let mut thick = lamp.as_ref().map(|_| vec![0.; light.pixels.len()]);
    let step = 2. / size as f32;
    let (mut stars, mut births) = (0_f64, 0_f64);
    for (j, row) in light.pixels.chunks_exact_mut(size as usize).enumerate() {
        let v = (j as f32 + 0.5) * step - 1.;
        for (i, pixel) in row.iter_mut().enumerate() {
            let u = (i as f32 + 0.5) * step - 1.;
            let r = (u * u + v * v).sqrt();
            if r >= 1. {
                continue;
            }
            let sample = paint(u, v, r);
            let index = j * size as usize + i;
            *pixel = sample.rgb;
            first.map[index] = sample.stars;
            second.map[index] = sample.births;
            stars += f64::from(sample.stars);
            births += f64::from(sample.births);
            if let Some(dust) = &mut thick {
                dust[index] = sample.dust;
            }
        }
    }
    if let (Some(thick), Some(lamp)) = (thick, lamp) {
        light.relief(&thick, &lamp);
    }
    let count = light.pixels.len() as f64;
    first.mean = (stars / count) as f32;
    second.mean = (births / count) as f32;
    scatter(&mut light, &first, &second);
    drop((first, second));
    light.diffuse(glow);
    light.expose()
}

/// Inclined disks need a rounder core superimposed on their flattened one.
pub(crate) fn ball(size: u32) -> Raster<3> {
    picture(
        size,
        |_, _, r| {
            let light = (1.5 * (-(r / 0.16).powf(0.9)).exp()
                + 0.4 * (-(r / (0.16 * 2.8)).powf(1.4)).exp())
                * fade(r, 0.3);
            Sample {
                rgb: [light; 3],
                ..Sample::default()
            }
        },
        |_, _, _| {},
        0.,
        None,
    )
}

/// The diffraction spikes stay aligned with the telescope.
pub(crate) fn nova(size: u32) -> Raster<3> {
    picture(
        size,
        |u, v, r| {
            let (along, across) = (u.abs(), v.abs());
            let cross =
                (-across / 0.011 - along / 0.28).exp() + (-along / 0.011 - across / 0.28).exp();
            let light =
                (9. * (-(r / 0.035).powf(1.3)).exp() + 0.5 * (-r / 0.11).exp() + 1.2 * cross)
                    * fade(r, 0.3);
            Sample {
                rgb: [0.93 * light, 0.97 * light, 1.1 * light],
                ..Sample::default()
            }
        },
        |_, _, _| {},
        0.,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lattice_wraps_across_negative_coordinates() {
        let noise = Noise::new(&mut Random(3));
        assert_eq!(noise.at(-0.125, -0.75), noise.at(255.875, 255.25));
        for n in 1..=6 {
            assert!((0.0..=1.).contains(&noise.clouds(-1.75, 1.3, n)));
        }
    }

    #[test]
    fn unresolved_spots_keep_their_relative_area() {
        let mut full = Light::new(16);
        let mut small = Light::new(16);
        full.dab(8.5, 6.25, 0.55, [1., 2., 3.]);
        small.dab(8.5, 6.25, 0.275, [1., 2., 3.]);
        assert!(full.pixels[6 * 16 + 8][0] > 0.5);
        for (a, b) in full
            .pixels
            .iter()
            .flatten()
            .zip(small.pixels.iter().flatten())
        {
            assert!((*a - 4. * *b).abs() < 1e-6);
        }
    }

    #[test]
    fn dust_lane_is_lit_on_the_inside_and_shaded_on_the_outside() {
        let mut light = Light::new(64);
        light.pixels.fill([0.3; 3]);
        let mut dust = vec![0.; 64 * 64];
        for row in dust.as_chunks_mut::<64>().0 {
            row[41..45].fill(1.);
        }
        light.relief(
            &dust,
            &Lamp {
                bulge: 0.06,
                bright: 1.,
                tint: [1., 0.8, 0.6],
                strength: 1.,
            },
        );
        let [r, g, b] = light.pixels[32 * 64 + 40];
        assert!(r > g && g > b && b > 0.3);
        assert!(light.pixels[32 * 64 + 45].into_iter().all(|v| v < 0.3));
        assert_eq!(light.pixels[32 * 64 + 50], [0.3; 3]);
    }

    #[test]
    fn only_the_nova_has_long_diffraction_spikes() {
        let ball = ball(128);
        let nova = nova(128);
        let across = 64 * 128 + 89;
        let diagonal = 82 * 128 + 81;
        assert!(nova.pixels[across][1] > nova.pixels[diagonal][1] + 20);
        assert!(ball.pixels[across][1].abs_diff(ball.pixels[diagonal][1]) <= 3);
    }
}
