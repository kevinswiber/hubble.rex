//! Small galaxies share portraits. Each population advances at its own
//! rate, with a smooth overlap between the oldest and youngest cohorts.
use super::{Course, light, stream};
use crate::{
    camera::DEEP_SECONDS,
    catalog::{self, Kind},
    config::FieldOptions,
    galaxy::{self, Random, glow, smooth},
    raster::{Mipmaps, Raster},
    scene::{Pose, pixel_filter},
};
use std::f32::consts::{PI, TAU};

pub(super) type Color = [f32; 3];
pub(super) const WHITE: Color = [1.; 3];
pub(super) const GOLD: Color = [1.1, 0.94, 0.72];
pub(super) const BLUE: Color = [0.70, 0.92, 1.3];
pub(super) const ORANGE: Color = [1.2, 0.8, 0.5];
const RED: Color = [1.25, 0.5, 0.3];
const DEEP: [Color; 9] = [WHITE, GOLD, GOLD, ORANGE, ORANGE, RED, RED, BLUE, BLUE];
const MIDDLE: [Color; 9] = [WHITE, WHITE, WHITE, GOLD, GOLD, ORANGE, RED, BLUE, BLUE];

/// Positions at birth stay normalized. Cache the traits for four doublings,
/// never a screen projection, so fractional motion survives a resize.
struct Speck {
    pose: Pose,
    kind: Kind,
    color: Color,
    brightness: f32,
}

struct Cohort {
    id: i64,
    members: Vec<Speck>,
}

impl Cohort {
    fn new(id: i64, seed: u64, count: u32, deep: bool) -> Self {
        let colors = if deep { DEEP } else { MIDDLE };
        let mut rng = Random(stream(seed, id as u64));
        let members = (0..count)
            .map(|_| {
                let center = [rng.unit(), rng.unit()];
                let mass = rng.unit();
                let radius = if deep {
                    (0.52 / (mass + 0.0015).powf(0.64)).min(20.)
                } else {
                    (2.2 / (mass + 0.008).powf(0.62)).min(34.)
                };
                let mut local = Random(stream(rng.0, 0x835));
                let mut color = colors[(local.unit() * 9.) as usize];
                let roll = local.unit();
                let kind = if roll < 0.46 {
                    catalog::ALL[(local.unit() * 7.) as usize]
                } else if roll < 0.66 {
                    color = if roll < 0.56 { GOLD } else { ORANGE };
                    Kind::Giant
                } else if roll < 0.76 {
                    Kind::Edge
                } else if roll < 0.84 {
                    Kind::Irregular
                } else if roll < 0.92 {
                    Kind::Lenticular
                } else if roll < 0.985 {
                    Kind::Pair
                } else {
                    Kind::Ring
                };
                let flat = if matches!(kind, Kind::Pair | Kind::Edge) {
                    1.
                } else {
                    0.25 + 0.75 * local.unit().sqrt()
                };
                let brightness = 0.75 + 0.7 * local.unit();
                let pose = Pose {
                    center,
                    radius,
                    flat,
                    angle: PI * local.unit(),
                    spin: TAU * local.unit(),
                };
                Speck {
                    pose,
                    kind,
                    color,
                    brightness,
                }
            })
            .collect();
        Self { id, members }
    }
}

pub(super) struct Sky {
    small: Vec<Mipmaps>,
    cohorts: [[Option<Cohort>; 8]; 2],
    pub(super) crowd_fade: f32,
    pub ball: Mipmaps,
    pub nova: Mipmaps,
    pub veil: Vec<Raster<4>>,
    /// The GPU's copy of each sheet, made on first use.
    #[cfg(feature = "gpu")]
    pub veil_textures: Vec<crate::gpu::Slot>,
    seed: u64,
}

impl Sky {
    pub fn new(seed: u64, opt: &FieldOptions) -> Self {
        // Also supplies a fallback for a close encounter after a skipped
        // interval, even with both distant galaxies and companions off.
        let small = catalog::ALL
            .iter()
            .enumerate()
            .map(|(i, k)| Mipmaps::new(k.paint(stream(seed, i as u64), 96, opt.relief)))
            .collect();
        let count = if opt.gas > 0. && opt.through > 0. {
            3
        } else {
            0
        };
        Self {
            seed,
            small,
            cohorts: Default::default(),
            crowd_fade: 0.,
            ball: Mipmaps::new(catalog::light::ball(128)),
            nova: Mipmaps::new(catalog::light::nova(128)),
            veil: (0..count)
                .map(|i| galaxy::veil(stream(seed ^ 0x917e, i), 192))
                .collect(),
            #[cfg(feature = "gpu")]
            veil_textures: (0..count).map(|_| Default::default()).collect(),
        }
    }

    pub fn preview(&self, kind: Kind) -> &Mipmaps {
        &self.small[kind as usize]
    }

    pub fn draw(&mut self, view: &mut Raster<3>, course: &Course, at: f64, opt: &FieldOptions) {
        if opt.crowd > 0. {
            self.specks(view, course, at, opt.crowd, true);
            self.specks(view, course, at, opt.crowd, false);
        }
    }

    fn specks(&mut self, view: &mut Raster<3>, course: &Course, at: f64, crowd: f32, deep: bool) {
        let [w, h] = view.size.map(|n| n as f32);
        let (period, amount, seed) = if deep {
            (DEEP_SECONDS, 5760., self.seed ^ 0x65f1)
        } else {
            (11., 326., self.seed ^ 0x25ab)
        };
        let population = amount * crowd * std::f32::consts::LN_2;
        let count = population.round() as u32;
        // Birth order is seeded and independent of population size. Keep
        // the same prefix as a fixed half-density flight and fade the rest
        // in place. Never rebuild a cohort or change its random sequence.
        let keep = if self.crowd_fade == 0. {
            count as usize
        } else {
            (population * 0.5).round() as usize
        };
        // Stagger births every half doubling. Choose the same relative
        // positions and angular sizes when the terminal is resized.
        let latest = (at * 2. / period).floor() as i64;
        for id in latest - 7..=latest {
            let born = id as f64 * period * 0.5;
            let age = ((at - born) / period) as f32;
            let fade = smooth(0., if deep { 0.7 } else { 1.2 }, age) * (1. - smooth(3.4, 4., age));
            if fade == 0. {
                continue;
            }
            let motion = course.layer(born, at, period);
            let layer = usize::from(deep);
            let index = id.rem_euclid(8) as usize;
            let slot = &mut self.cohorts[layer][index];
            if slot.as_ref().is_none_or(|c| c.id != id) {
                *slot = Some(Cohort::new(id, seed, count, deep));
            }
            let scale = motion.zoom * h / if deep { 1184. } else { 1058. };
            let (fixed, extra) = self.cohorts[layer][index]
                .as_ref()
                .unwrap()
                .members
                .split_at(keep);
            for (galaxies, gain) in [(fixed, fade), (extra, fade * (1. - self.crowd_fade))] {
                if gain == 0. {
                    continue;
                }
                for galaxy in galaxies {
                    let [x, y] = motion.project(galaxy.pose.center, view.size);
                    let radius = scale * galaxy.pose.radius;
                    if x < -radius - 5.
                        || y < -radius - 5.
                        || x > w + radius + 5.
                        || y > h + radius + 5.
                    {
                        continue;
                    }
                    let pose = Pose {
                        center: [x, y],
                        radius,
                        ..galaxy.pose
                    };
                    self.small(
                        view,
                        pose,
                        galaxy.kind,
                        galaxy.color,
                        gain * galaxy.brightness,
                    );
                }
            }
        }
    }

    pub fn small(
        &self,
        view: &mut Raster<3>,
        pose: Pose,
        kind: Kind,
        color: Color,
        brightness: f32,
    ) {
        // At less than a few pixels a bilinear sample of a tiny disk can
        // alternate between its nucleus and empty space. Integrate its light
        // into a smooth spot until there are enough samples for the arms.
        let blend = smooth(2.5, 6.5, pose.radius);
        if blend < 1. {
            let [x, y] = pose.center;
            let r = 0.33 * pose.radius * pose.flat.abs().sqrt();
            let (r, peak) = pixel_filter(
                (r * r + 0.18).sqrt(),
                brightness * 175. * (1. - blend) * (pose.radius * 1.65).min(1.),
            );
            glow(view, x, y, r, color.map(|c| c * peak));
        }
        if blend > 0. {
            light(view, pose, self.preview(kind), color, brightness * blend);
        }
    }

    pub fn stars(&self, view: &mut Raster<3>, course: &Course, at: f64, opt: &FieldOptions) {
        let [w, h] = view.size.map(|n| n as f32);
        for i in 0..opt.stars {
            let seed = stream(self.seed ^ 0x4f61, i as u64);
            let mut rng = Random(seed);
            let life = 18. + 12. * f64::from(rng.unit());
            let epoch = at / life + f64::from(rng.unit());
            let age = epoch.fract() * life;
            let mut rng = Random(stream(seed, epoch.floor() as u64));
            let (s, c) = (TAU * rng.unit()).sin_cos();
            let far = 0.09 + 0.38 * rng.unit();
            let center = course
                .layer(at - age, at, 15.)
                .project([0.5 + far * c, 0.5 + far * s], view.size);
            let seconds = (age / opt.speed) as f32;
            let fade = smooth(0., 2., seconds) * smooth(0., 2., ((life - age) / opt.speed) as f32);
            let reach = (h
                * 0.05
                * ((0.35 + 0.65 * rng.unit().powi(2)) * (seconds / 8.).min(1.)).powf(1.2))
            .max(2.);
            let color = if rng.unit() < 0.7 {
                [0.72, 0.85, 1.]
            } else {
                [1., 0.8, 0.55]
            };
            let [x, y] = center;
            if x >= -reach && y >= -reach && x < w + reach && y < h + reach {
                star(view, center, reach, color, fade);
            }
        }
    }
}

/// The four diffraction spikes share the telescope's angle even as the
/// galaxies rotate. Keep subpixel centers instead of rounding to a sprite.
fn star(view: &mut Raster<3>, [cx, cy]: [f32; 2], reach: f32, color: Color, fade: f32) {
    #[cfg(feature = "gpu")]
    if crate::gpu::tap::star([cx, cy], reach, color, fade) {
        return;
    }
    let [w, h] = view.size;
    let (s, c) = 0.21_f32.sin_cos();
    let core = 0.55 + reach * 0.034;
    let thin = 0.5 + reach * 0.006;
    for y in (cy - reach) as u32..((cy + reach).ceil() as u32).min(h) {
        for x in (cx - reach) as u32..((cx + reach).ceil() as u32).min(w) {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let r = (dx * dx + dy * dy).sqrt();
            let left = (1. - r / reach).max(0.);
            let a = (dx * c + dy * s) / thin;
            let b = (dy * c - dx * s) / thin;
            let intensity = 2.6 * (-(r / core).powi(2)).exp()
                + 0.34 * (-r / (core * 2.1)).exp() * left
                + ((-a * a).exp() + (-b * b).exp()) * 0.9 * left.powi(3);
            let alpha = fade * (1. - (-1.5 * intensity).exp());
            let white = (intensity * 0.55).min(1.);
            let dst = &mut view.pixels[(y * w + x) as usize];
            for (v, tint) in dst.iter_mut().zip(color) {
                let light = 255. * (tint + (1. - tint) * white);
                *v = (f32::from(*v) * (1. - alpha) + alpha * light + 0.5) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_reaches_the_fixed_subset_and_restores_the_same_sky() {
        let options = FieldOptions::default();
        let mut course = Course::new(3, &options);
        let mut full = Sky::new(3, &options);
        let half = FieldOptions {
            crowd: options.crowd / 2.,
            ..options
        };
        let mut sparse = Sky::new(3, &half);
        for (at, size) in [(0., [291, 394]), (26.25, [200, 112]), (96., [291, 394])] {
            course.advance(at, &options);
            let mut reference = Raster::new(size);
            sparse.draw(&mut reference, &course, at, &half);
            let [before, middle, low, after] = [0., 0.5, 1., 0.].map(|reduction| {
                full.crowd_fade = reduction;
                let mut image = Raster::new(size);
                full.draw(&mut image, &course, at, &options);
                image.pixels
            });
            assert!(before == after && low == reference.pixels);
            assert!(before != middle && middle != low);
            for ((hi, mid), lo) in before
                .as_flattened()
                .iter()
                .zip(middle.as_flattened())
                .zip(low.as_flattened())
            {
                assert!(hi >= mid && mid >= lo);
            }
        }
    }

    #[test]
    fn reusing_slots_does_not_change_the_sky_after_resizing_or_skipping() {
        let options = FieldOptions::default();
        let mut course = Course::new(3, &options);
        let mut sky = Sky::new(3, &options);
        let mut render = |at: f64, size| {
            course.advance(at, &options);
            let mut view = Raster::new(size);
            sky.draw(&mut view, &course, at, &options);
            view.pixels
        };
        let _start = render(0., [118, 77]);
        let _resized = render(37., [68, 115]);
        let late = 86400.25;
        let size = [139, 82];
        let warm = render(late, size);
        let population: usize = sky
            .cohorts
            .iter()
            .flatten()
            .flatten()
            .map(|c| c.members.len())
            .sum();
        assert_eq!(population, 8 * (3993 + 226));
        sky.cohorts = Default::default();
        let mut cold = Raster::new(size);
        sky.draw(&mut cold, &course, late, &options);
        assert!(warm == cold.pixels);
    }
}
