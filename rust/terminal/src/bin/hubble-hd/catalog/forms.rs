//! Galaxy portraits with no single spiral disk. Work in linear light and
//! place the resolved stars and gas before the telescope's diffusion pass.
mod disks;
mod tides;

use super::{
    Kind,
    light::{
        COOL, DUST, GLOW, Light, Noise, Rgb, SCATTER, Sample, WARM, fade, mix, pick, picture,
        picture_with_clouds,
    },
};
use crate::{
    galaxy::{Random, smooth},
    raster::Raster,
};
use std::f32::consts::{PI, TAU};

pub(super) fn paint(kind: Kind, seed: u64, size: u32, _relief: f32) -> Raster<3> {
    // The Lua lamp lights the dust in standalone spirals only. Tidal groups
    // instead attenuate the light of one member through the dust of the next.
    let mut rng = Random(seed);
    if matches!(kind, Kind::Cluster) {
        return cluster(size, &mut rng);
    }
    let field = Field::new(size, &mut rng);
    match kind {
        Kind::Edge => disks::edge(&field, &mut rng),
        Kind::Sombrero => disks::sombrero(&field, &mut rng),
        Kind::Lenticular => disks::lenticular(&field, &mut rng),
        Kind::Giant => disks::giant(&field, &mut rng),
        Kind::Irregular => irregular(&field, &mut rng),
        Kind::Dwarf => dwarf(&field, &mut rng),
        Kind::Ring => ring(&field, &mut rng),
        Kind::Pair => tides::pair(&field, &mut rng),
        Kind::Stripped => tides::stripped(&field, &mut rng),
        _ => unreachable!("standalone spirals use the spiral painter"),
    }
}

struct Field {
    size: u32,
    scale: f32,
    noise: Noise,
    ox: f32,
    oy: f32,
    octaves: u32,
}

impl Field {
    fn new(size: u32, rng: &mut Random) -> Self {
        Self {
            size,
            scale: size as f32 / 1024.,
            noise: Noise::new(rng),
            ox: 200. * rng.unit(),
            oy: 200. * rng.unit(),
            octaves: match size {
                0..=300 => 3,
                301..=1100 => 5,
                _ => 6,
            },
        }
    }

    fn patches(&self, x: f32, y: f32) -> f32 {
        self.noise.clouds(x + self.ox, y + self.oy, self.octaves)
    }

    // Swapping the offsets keeps the fine tufts independent of the main clouds.
    fn tufts(&self, x: f32, y: f32, n: u32) -> f32 {
        self.noise.clouds(x + self.oy, y + self.ox, n)
    }

    fn hue(&self, u: f32, v: f32) -> f32 {
        smooth(
            0.35,
            0.7,
            self.noise
                .clouds(u * 2.6 + self.ox + 50., v * 2.6 + self.oy, 2),
        )
    }

    fn count(&self, n: f32) -> u32 {
        (n * self.scale * self.scale) as u32
    }
}

fn integer(rng: &mut Random, first: u32, last: u32) -> u32 {
    first + (rng.unit() * (last - first + 1) as f32) as u32
}

fn sign(rng: &mut Random) -> f32 {
    if rng.unit() < 0.5 { 1. } else { -1. }
}

fn norm(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

fn gaussian(x: f32) -> f32 {
    (-x * x).exp()
}

fn scaled(rgb: Rgb, amount: f32) -> Rgb {
    rgb.map(|c| c * amount)
}

fn sample(rgb: Rgb, stars: f32, births: f32) -> Sample {
    Sample {
        rgb,
        stars,
        births,
        dust: 0.,
    }
}

fn cluster(size: u32, rng: &mut Random) -> Raster<3> {
    let scale = size as f32 / 1024.;
    let heart = 0.07 + 0.05 * rng.unit();
    picture(
        size,
        |_, _, r| {
            let density = fade(r, 0.25) / (1. + (r / heart).powi(2)).powf(1.35);
            sample(scaled([1., 0.9, 0.72], 0.8 * density), density, 0.)
        },
        |light, stars, _| {
            stars.sprinkle(rng, (42000. * scale * scale) as u32, 1., |rng, x, y| {
                let bright = 0.06 + 1.1 * rng.unit().powi(6);
                let wide = if size > 300 {
                    0.6 + 0.5 * bright
                } else {
                    0.6 * scale
                };
                let kind = rng.unit();
                let color = if kind < 0.16 {
                    scaled([1.2, 0.72, 0.4], 1.5)
                } else if kind < 0.26 {
                    [0.7, 0.86, 1.2]
                } else {
                    [1., 0.93, 0.76]
                };
                light.dab(x, y, wide, scaled(color, bright));
            });
        },
        0.25,
        None,
    )
}

fn dwarf(f: &Field, rng: &mut Random) -> Raster<3> {
    let (sin, cos) = (rng.unit() * TAU).sin_cos();
    let flat = 0.55 + 0.45 * rng.unit();
    let young = rng.unit() < 0.55;
    let glow = pick(rng, &GLOW);
    let tint = if young {
        [0.75, 0.86, 1.]
    } else {
        [1., 0.9, 0.7]
    };
    picture_with_clouds(
        f.size,
        [
            f.noise.layer(3., [f.ox, f.oy], 3),
            f.noise.layer(6., [f.oy, f.ox], 3),
        ],
        |u, v, r, [lumps, tufts]| {
            let m = norm(u * cos + v * sin, (v * cos - u * sin) / flat);
            let thick = (-(m / 0.42).powf(1.8)).exp() * fade(r, 0.3) * (0.5 + lumps);
            let births = if young {
                thick * smooth(0.55, 0.8, tufts)
            } else {
                0.
            };
            sample(scaled(tint, 0.09 * thick), thick, births)
        },
        |light, stars, births| {
            let (blue, red) = if young { (0.45, 0.58) } else { (0.06, 0.26) };
            stars.sprinkle(rng, f.count(60000.), 1.5, |rng, x, y| {
                let bright = 0.07 + 0.9 * rng.unit().powi(6);
                let kind = rng.unit();
                let color = if kind < blue {
                    [0.75, 0.88, 1.15]
                } else if kind < red {
                    [1.2, 0.76, 0.45]
                } else {
                    [1., 0.94, 0.78]
                };
                light.dab(x, y, 0.6, scaled(color, bright));
            });
            if young {
                let count = integer(rng, 2, 6);
                births.sprinkle(rng, count, births.mean * 5., |rng, x, y| {
                    let wide = (1.5 + 5. * rng.unit()) * f.scale;
                    let bright = 0.4 + 0.4 * rng.unit();
                    light.nebula(rng, x, y, wide, bright, glow);
                });
            }
        },
        0.3,
        None,
    )
}

// Ionized bubbles have a patchy bright rim and some emission throughout.
fn shell(light: &mut Light, rng: &mut Random, x: f32, y: f32, radius: f32, color: Rgb) {
    let width = (radius * (0.14 + 0.1 * rng.unit())).max(0.8);
    let reach = radius + 2.5 * width;
    let lobes = integer(rng, 2, 4) as f32 * 0.5;
    let phase = rng.unit() * TAU;
    let bounds = |p: f32| (p - reach) as u32..=((p + reach) as u32).min(light.size - 1);
    for j in bounds(y) {
        for i in bounds(x) {
            let (dx, dy) = (i as f32 + 0.5 - x, j as f32 + 0.5 - y);
            let distance = norm(dx, dy);
            let arc = (lobes * dy.atan2(dx) + phase).cos().powi(4);
            let amount = gaussian((distance - radius) / width) * (0.12 + 0.88 * arc)
                + 0.3 * (-(distance / radius).powi(4)).exp();
            let pixel = &mut light.pixels[(j * light.size + i) as usize];
            for (c, add) in pixel.iter_mut().zip(color) {
                *c += add * amount;
            }
        }
    }
}

fn irregular(f: &Field, rng: &mut Random) -> Raster<3> {
    let (sin, cos) = (rng.unit() * TAU).sin_cos();
    let span = 0.2 + 0.12 * rng.unit();
    let [wr, wg, wb] = pick(rng, &WARM);
    let warm = [wr, wg + 0.03, wb + 0.12];
    let cool = pick(rng, &COOL);
    let glow = pick(rng, &GLOW);
    let barred = if rng.unit() < 0.6 {
        0.5 + 0.5 * rng.unit()
    } else {
        0.
    };
    let origin = [f.ox, f.oy];
    let reverse = [f.oy, f.ox];
    picture_with_clouds(
        f.size,
        [
            f.noise.layer(1.6, origin, 3),
            f.noise.layer(1.6, [30., 9.], 3).shift(f.oy, f.ox),
            f.noise.layer(5.5, origin, f.octaves),
            f.noise.layer(17., reverse, 4),
            f.noise.layer(11., origin, 4).shift(5., 8.),
            f.noise.layer(3., reverse, 2),
            f.noise.layer(2.6, origin, 2).shift(50., 0.),
        ],
        |u, v, r, [warp_x, warp_y, patches, tufts, vein, cloud, hue]| {
            let wu = u + 0.3 * (warp_x - 0.5);
            let wv = v + 0.3 * (warp_y - 0.5);
            let a = (wu * cos + wv * sin).powi(2) / span;
            let b = (wv * cos - wu * sin).powi(2) / span;
            let edge = fade(r, 0.45);
            let body = (-(a / 0.8 + b / 0.36).powf(0.75)).exp() * edge;
            let bar = barred * (-a / 0.22 - b / 0.022).exp() * edge;
            let old = 0.42 * body + 0.7 * bar;
            let young = body.powf(0.6) * smooth(0.4, 0.72, patches) * (0.15 + 3.2 * tufts * tufts);
            let thread = (1. - (2. * vein - 1.).abs()).powi(6);
            let dust = 1.5 * thread * smooth(0.5, 0.7, cloud) * body;
            let blue = mix(cool[0], cool[1], smooth(0.35, 0.7, hue));
            let rgb = std::array::from_fn(|k| {
                (old * warm[k] + 0.3 * young * blue[k]) * (-dust * DUST[0][k]).exp()
            });
            sample(rgb, young + 0.3 * old, young * young)
        },
        |light, stars, births| {
            let count = integer(rng, 5, 12);
            births.sprinkle(rng, count, births.mean * 5., |rng, x, y| {
                let radius = (6. + 26. * rng.unit().powi(2)) * f.scale;
                let bright = 0.2 + 0.25 * rng.unit();
                if radius > 3. {
                    shell(light, rng, x, y, radius, scaled(glow, bright));
                }
                for _ in 0..integer(rng, 2, 5) {
                    let off = radius * rng.unit();
                    let (s, c) = (TAU * rng.unit()).sin_cos();
                    let bright = 0.5 + 0.4 * rng.unit();
                    light.nebula(
                        rng,
                        x + off * c,
                        y + off * s,
                        (radius * 0.16).max(0.8),
                        bright,
                        glow,
                    );
                }
            });
            births.sprinkle(rng, f.count(90.), births.mean * 4., |rng, x, y| {
                let wide = (0.8 + 4. * rng.unit().powi(3)) * f.scale;
                let bright = 0.3 + 0.6 * rng.unit();
                light.nebula(rng, x, y, wide, bright, glow);
            });
            stars.sprinkle(rng, f.count(600.), stars.mean * 4., |rng, x, y| {
                let bright = 0.1 + 0.7 * rng.unit().powi(3);
                let color = mix(cool[0], cool[1], rng.unit());
                light.dab(
                    x,
                    y,
                    (0.7 + 1.4 * rng.unit().powi(2)) * f.scale,
                    scaled(color, bright),
                );
            });
            if f.size > 300 {
                stars.sprinkle(rng, f.count(170000.), stars.mean * 3., |rng, x, y| {
                    let bright = 0.07 + 0.9 * rng.unit().powi(6);
                    let kind = rng.unit();
                    let color = if kind < 0.14 {
                        [1.2, 0.78, 0.45]
                    } else if kind < 0.3 {
                        [1., 0.95, 0.8]
                    } else {
                        [0.75, 0.88, 1.15]
                    };
                    light.dab(x, y, 0.6, scaled(color, bright));
                });
            }
        },
        0.4,
        None,
    )
}

// An expanding starburst with a sharper outer rim. In the spoked variant
// the nucleus and its inner ring are displaced from the impact center.
fn ring(f: &Field, rng: &mut Random) -> Raster<3> {
    let warm = pick(rng, &WARM);
    let cool = pick(rng, &COOL);
    let glow = pick(rng, &GLOW);
    let at = 0.56 + 0.16 * rng.unit();
    let wide = 0.05 + 0.05 * rng.unit();
    let heart = 0.05 + 0.035 * rng.unit();
    let (spokes, dx, dy) = if rng.unit() < 0.5 {
        let n = integer(rng, 5, 9);
        let (s, c) = (TAU * rng.unit()).sin_cos();
        let offset = 0.04 + 0.1 * rng.unit();
        (n as f32, offset * c, offset * s)
    } else {
        (0., 0., 0.)
    };
    let inner = at * (0.26 + 0.1 * rng.unit());
    let skew = TAU * rng.unit();
    let oval = 0.1 * rng.unit();
    picture(
        f.size,
        |u, v, r| {
            let angle = v.atan2(u);
            let rr = r * (1. + oval * (2. * (angle - skew)).cos());
            let (cu, cv) = (u - dx, v - dy);
            let cr = norm(cu, cv);
            let patches = f.patches(u * 10., v * 10.);
            let tufts = f.tufts(u * 27., v * 27., 3);
            let around = 3.5 / (r + 0.001);
            let beads = f
                .noise
                .clouds(u * around + f.ox + 9., v * around + f.oy + 4., 3);
            let mut off = (rr - at) / (wide * (0.6 + 0.9 * beads));
            if off > 0. {
                off *= 1.3;
            }
            let band = 0.72 * gaussian(off) + 0.28 * (-off.abs() * 0.75).exp();
            let side = 0.75 + 0.45 * (angle - 1.7 * skew).cos();
            let mut young = 0.9
                * band
                * (0.2 + 4. * patches * patches * (0.4 + 2.4 * tufts * tufts))
                * (0.1 + 2.6 * beads * beads)
                * side;
            let mut birth = band * patches * beads;
            let thread = f
                .noise
                .vein(u * 14. + f.ox + 3., v * 14. + f.oy + 6., 4)
                .powi(6);
            let dust = 1.4 * band * thread;
            let mut old = 0.08 * (-rr / 0.4).exp() + 0.12 * band;
            if spokes > 0. {
                let between = smooth(inner, inner + 0.08, cr)
                    * (1. - smooth(at - wide * 2.5, at - wide * 0.5, rr));
                let turned = cv.atan2(cu) - 1.1 * (cr + 0.1).ln();
                let phase = spokes * turned + 9. * (f.tufts(u * 3., v * 3., 3) - 0.5);
                let spoke = phase.cos().max(0.).powi(8)
                    * between
                    * smooth(
                        0.3,
                        0.75,
                        f.noise.clouds(cu * 13. + f.ox, cv * 13. + f.oy, 4),
                    )
                    * 2.2;
                let hoop = gaussian((cr - inner) / 0.04) * (0.15 + 1.5 * beads * tufts);
                young += 0.14 * spoke * (0.3 + 1.6 * patches) + 0.2 * hoop * patches;
                old += 0.05 * spoke + 0.3 * hoop;
                birth += 0.3 * hoop * patches;
            }
            let core = 1.9 * (-(cr / heart).powf(0.9)).exp()
                + 0.2 * (-(cr / (heart * 2.4)).powf(1.6)).exp();
            let blue = mix(cool[0], cool[1], f.hue(u, v));
            let edge = fade(r, 0.5);
            let rgb = std::array::from_fn(|k| {
                let through = (-dust * DUST[0][k]).exp();
                (core + edge * old) * warm[k] * through
                    + edge * young * blue[k] * (0.3 + 0.7 * through)
            });
            sample(rgb, young * edge, birth * edge)
        },
        |light, stars, births| {
            light.newborn(
                rng,
                f.scale,
                stars,
                births,
                cool,
                glow,
                [260., 1500., 60000.],
            );
        },
        0.3,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_replays_its_seed_and_varies_between_galaxies() {
        use Kind::{
            Cluster, Dwarf, Edge, Giant, Irregular, Lenticular, Pair, Ring, Sombrero, Stripped,
        };
        let mut portraits = Vec::new();
        for kind in [
            Edge, Lenticular, Giant, Irregular, Sombrero, Ring, Cluster, Dwarf, Stripped, Pair,
        ] {
            let portrait = paint(kind, 3, 64, 0.);
            assert_eq!(portrait.size, [64, 64]);
            assert!(
                portrait.pixels.as_flattened().iter().any(|&c| c > 20),
                "{kind:?}"
            );
            assert!(portrait.pixels == paint(kind, 3, 64, 0.).pixels, "{kind:?}");
            assert!(portrait.pixels != paint(kind, 4, 64, 0.).pixels, "{kind:?}");
            assert!(!portraits.contains(&portrait.pixels), "duplicate {kind:?}");
            portraits.push(portrait.pixels);
        }
    }

    #[test]
    fn an_edge_on_disk_spreads_light_along_its_plane() {
        let image = paint(Kind::Edge, 3, 96, 0.);
        let (mut along, mut across) = (0., 0.);
        for (i, pixel) in image.pixels.iter().enumerate() {
            let light = pixel.iter().map(|&v| f32::from(v)).sum::<f32>();
            along += light * ((i % 96) as f32 - 47.5).powi(2);
            across += light * ((i / 96) as f32 - 47.5).powi(2);
        }
        assert!(along > 2. * across);
    }

    #[test]
    fn the_outer_collision_ring_is_bluer_than_the_inner_disk() {
        let image = paint(Kind::Ring, 3, 128, 0.);
        let color = |inner: f32, outer: f32| {
            let mut red = 0_u32;
            let mut blue = 0_u32;
            for (i, pixel) in image.pixels.iter().enumerate() {
                let r = norm((i % 128) as f32 - 63.5, (i / 128) as f32 - 63.5) / 64.;
                if (inner..outer).contains(&r) {
                    red += u32::from(pixel[0]);
                    blue += u32::from(pixel[2]);
                }
            }
            blue as f32 / red as f32
        };
        assert!(color(0.48, 0.8) > color(0., 0.2));
    }

    #[test]
    fn gas_shell_has_a_bright_broken_rim_and_a_faint_interior() {
        let mut canvas = Light {
            size: 64,
            pixels: vec![[0.; 3]; 64 * 64],
        };
        shell(&mut canvas, &mut Random(3), 32.5, 32.5, 16., [1., 0.3, 0.5]);
        let center = canvas.pixels[32 * 64 + 32][0];
        let mut brightest = 0_f32;
        let mut faintest = f32::MAX;
        for (i, p) in canvas.pixels.iter().enumerate() {
            if (norm((i % 64) as f32 - 32., (i / 64) as f32 - 32.) - 16.).abs() < 0.5 {
                brightest = brightest.max(p[0]);
                faintest = faintest.min(p[0]);
            }
        }
        assert!(center > 0. && brightest > 2. * center && faintest < 0.5 * brightest);
        assert_eq!(canvas.pixels[0], [0.; 3]);
    }
}
