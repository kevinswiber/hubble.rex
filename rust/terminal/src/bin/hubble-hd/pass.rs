//! An off-center passage through a group of galaxies. Derive every pose
//! from elapsed time so a missed tick or a resize never reseeds the scene.
use crate::{
    camera::{FOCUS, NEAR_SECONDS},
    galaxy::{self, Random, glow, smooth},
    raster::{Mipmaps, Raster},
    scene::Pose,
};
use std::f32::consts::TAU;

const PERIOD: f64 = 24.;
const ENTRY: f64 = 11.;
const RATE: f64 = std::f64::consts::LN_2 / NEAR_SECONDS;
pub(crate) const EXIT: f64 = 0.9 / RATE;

/// Integrate Field:rate from hubble-hd.lua. Each layer starts at its own
/// doubling rate. When the accelerating disk overtakes it, integrate a
/// multiple of RATE / (1 - RATE * t) up to the tenfold zoom at exit.
pub(crate) fn growth(t: f64, doubling: f64, multiple: f64) -> f32 {
    let rate = std::f64::consts::LN_2 / doubling;
    let turn = (1. - multiple * RATE / rate) / RATE;
    let before = t.min(turn);
    let after = (1. - RATE * before) / (1. - RATE * t.min(EXIT));
    ((before * rate).exp() * after.powf(multiple)) as f32
}

pub struct Pass {
    seed: u64,
    spiral: Mipmaps,
    companion: Mipmaps,
    veil: Raster<4>,
}

impl Pass {
    pub fn new(seed: u64) -> Self {
        let mut companion = galaxy::spiral(seed ^ 0x48c1, 384);
        for [_, green, blue] in &mut companion.pixels {
            *green = (*green as f32 * 0.91) as u8;
            *blue = (*blue as f32 * 0.67) as u8;
        }
        Self {
            seed,
            spiral: Mipmaps::new(galaxy::spiral(seed, 1024)),
            companion: Mipmaps::new(companion),
            veil: galaxy::veil(seed ^ 0x917e, 256),
        }
    }

    pub fn draw(&self, view: &mut Raster<3>, at: f64) {
        let [w, h] = view.size.map(|v| v as f32);
        let focus = [FOCUS[0] as f32 * w - 0.5, FOCUS[1] as f32 * h - 0.5];
        let epoch = (at / PERIOD).floor() as u64;
        let t = at.rem_euclid(PERIOD) - ENTRY;
        // The next group is already visible through the thinning disk. At
        // the 24 s boundary it becomes the near group at the identical pose.
        self.group(view, focus, t - PERIOD, epoch.wrapping_add(1));
        self.group(view, focus, t, epoch);
        if t > 0. && t < EXIT {
            self.passage(view, focus, t, epoch);
        }
    }

    fn group(&self, view: &mut Raster<3>, [x, y]: [f32; 2], t: f64, epoch: u64) {
        if !(-30.0..EXIT).contains(&t) {
            return;
        }
        let gain = growth(t, NEAR_SECONDS, 1.);
        let radius = 0.42 * view.size[1] as f32 * gain;
        let alpha = smooth(-30., -19., t as f32) * smooth(0.1, 0.5, 1. / gain);
        let side = if epoch.is_multiple_of(2) { 1. } else { -1. };
        let mut rng = Random(self.seed.wrapping_add(epoch));
        // Faint, differently inclined neighbors leave the pane before entry.
        for _ in 0..26 {
            let direction = TAU * rng.unit();
            let distance = (2.6 + 5.5 * rng.unit()) * radius;
            let pose = Pose {
                center: [
                    x + distance * direction.cos(),
                    y + distance * direction.sin(),
                ],
                radius: (0.05 + 0.19 * rng.unit().powi(3)) * radius,
                flat: 0.19 + 0.74 * rng.unit(),
                angle: TAU * rng.unit(),
                spin: direction,
            };
            pose.draw(view, &self.companion.for_radius(pose.radius), alpha * 0.55);
        }
        // Ease the apparent spin to a stop as the disk fills the pane.
        let before = (-t as f32).max(0.);
        let spin = (epoch % 19) as f32 * 1.9 - 0.045 * before * before / (before + 2.);
        let central = Pose {
            center: [x - side * 0.48 * radius, y + 0.19 * radius],
            radius,
            flat: 0.74,
            angle: -side * 0.43,
            spin,
        };
        for (dx, dy, ratio, flat, angle) in [
            (1.74, -0.83, 0.69, 0.81, 0.57),
            (-2.68, -1.32, 0.78, 0.28, -0.26),
            (0.87, 1.69, 0.43, 0.63, 0.92),
        ] {
            let neighbor = Pose {
                center: [x + side * dx * radius, y + dy * radius],
                radius: ratio * radius,
                flat,
                angle: angle * side,
                spin: -spin + dx,
            };
            neighbor.draw(
                view,
                &self.companion.for_radius(neighbor.radius),
                alpha * 0.86,
            );
        }
        central.draw(view, &self.spiral.for_radius(radius), alpha);
    }

    fn passage(&self, view: &mut Raster<3>, [x, y]: [f32; 2], t: f64, epoch: u64) {
        let h = view.size[1] as f32;
        let depth = (t * RATE) as f32;
        let gas = growth(t, 3.5, 1.15);
        let stars = growth(t, 2.4, 1.3);
        let mut rng = Random(self.seed.wrapping_add(epoch) ^ 0xe61a);
        // Local sheets of emission and absorbing dust. Each has its own
        // starting depth, with the long folds oriented along the flow.
        for i in 0..9 {
            let born = 0.76 * i as f64;
            if born >= t {
                break;
            }
            let gain = gas / growth(born, 3.5, 1.15);
            let fade = smooth(0., 1., (t - born) as f32)
                * (1. - smooth(0.67, 0.9, depth))
                * (1. - smooth(2., 4., gain));
            let angle = 2.4 * i as f32 + rng.unit();
            let distance = (0.08 + 0.16 * rng.unit()) * h * gain;
            let pose = Pose {
                center: [x + distance * angle.cos(), y + distance * angle.sin()],
                radius: h * (0.13 + 0.11 * rng.unit()) * gain,
                flat: 0.45 + 0.28 * rng.unit(),
                angle,
                spin: 0.,
            };
            if fade > 0. {
                pose.sample(&self.veil, view.size, |idx, rgba| {
                    let transmission = 1. - fade * rgba[3] as f32 / 255.;
                    for (dst, light) in view.pixels[idx].iter_mut().zip(rgba) {
                        *dst = (transmission * *dst as f32 + fade * light as f32 + 0.5) as u8;
                    }
                });
            }
        }

        // Use an independent stream so a new curtain never moves an old star.
        let mut rng = Random(self.seed.wrapping_add(epoch) ^ 0x5eaf);
        let scale = (h / 500.).clamp(0.65, 2.);
        for i in 0..10 {
            let born = 0.7 * i as f64;
            if born >= t {
                break;
            }
            let gain = stars / growth(born, 2.4, 1.3);
            let fade = smooth(0., 0.9, (t - born) as f32) * (1. - smooth(0.77, 0.9, depth));
            for _ in 0..21 {
                let angle = TAU * rng.unit();
                let distance = (0.015 + 0.44 * rng.unit().powf(1.6)) * h * gain;
                let (px, py) = (x + distance * angle.cos(), y + distance * angle.sin());
                let mass = rng.unit().powi(3);
                let color = match rng.unit() {
                    u if u < 0.55 => [0.52, 0.75, 1.],
                    u if u < 0.82 => [1., 0.94, 0.83],
                    _ => [1., 0.63, 0.37],
                };
                let light = (47. + 265. * mass) * fade;
                let r = scale * gain.sqrt() * (0.6 + mass * 0.73);
                glow(view, px, py, 3.8 * r, color.map(|k| k * light * 0.115));
                glow(view, px, py, r, color.map(|k| k * light));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_lua_growth_before_during_and_after_entry() {
        // Field:carry with rush.from=11 at speed=1, starting at second 11.
        // Lua integrates in 50 ms steps. Rust integrates the rates analytically.
        for (time, expected) in [
            (-6., [0.5, 0.3047534, 0.1767767]),
            (0., [1., 1., 1.]),
            (2., [1.3004718, 1.4859943, 1.7817974]),
            (4., [1.8590688, 2.2665412, 3.174802]),
            (6., [3.2588477, 4.322127, 6.590871]),
            (7.5, [7.486361, 11.248257, 19.43173]),
            (EXIT, [9.998628, 15.689361, 28.30616]),
        ] {
            for ((doubling, rate), lua) in [(6., 1.), (3.5, 1.15), (2.4, 1.3)]
                .into_iter()
                .zip(expected)
            {
                let rust = growth(time, doubling, rate);
                assert!(
                    (rust / lua - 1.).abs() < 0.0002,
                    "time {time}: {rust} vs {lua}"
                );
            }
        }
    }

    #[test]
    fn passage_is_continuous_and_repeatable_across_group_changes() {
        let pass = Pass::new(3);
        let pose = |t| {
            let mut view = Raster::new([210, 124]);
            pass.draw(&mut view, t);
            view.pixels
        };
        for at in [ENTRY, ENTRY + EXIT, PERIOD, PERIOD * 2.] {
            let left = pose(at - 1e-7);
            let right = pose(at + 1e-7);
            assert!(left.iter().any(|p| *p != [0; 3]));
            assert!(
                left.iter()
                    .flatten()
                    .zip(right.iter().flatten())
                    .all(|(&l, &r)| l.abs_diff(r) < 2)
            );
        }
        let close = pose(15.);
        assert_ne!(close, pose(15. + 1. / 60.));
        assert_eq!(close, pose(15.));
    }
}
