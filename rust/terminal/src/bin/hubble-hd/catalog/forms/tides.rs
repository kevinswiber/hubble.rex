//! Composite the disks in a common sky plane. The same star density maps
//! drive the two disks and the region of compressed gas where they meet.
use super::super::spiral::Spiral;
use super::{
    COOL, DUST, Field, GLOW, Kind, Light, Noise, PI, Random, Raster, Rgb, SCATTER, Sample, TAU,
    gaussian, integer, mix, norm, pick, picture, scaled, sign, smooth,
};

struct Member {
    disk: Spiral,
    center: [f32; 2],
    axis: [f32; 2],
    share: f32,
    pull: f32,
    lean: f32,
    orientation: (f32, f32),
    flat: f32,
    mirror: f32,
}

// Light and knots in a tail or a bridge. Distances are fractions of the
// picture's half-width. Widen each trail and fade its ends as it travels.
struct Trail {
    start: [f32; 2],
    heading: f32,
    sense: f32,
    length: f32,
    width: f32,
    light: f32,
    wobble: f32,
    knots: u32,
    flares: f32,
}

impl Trail {
    fn draw(
        &self,
        canvas: &mut Light,
        rng: &mut Random,
        center: [f32; 2],
        cool: [Rgb; 2],
        glow: Rgb,
    ) {
        let half = canvas.size as f32 * 0.5;
        let scale = canvas.size as f32 / 1024.;
        let pitch = 0.5 + 0.4 * rng.unit();
        let mut heading = self.heading;
        let [mut x, mut y] = self.start;
        let mut gone = 0.;
        while gone < self.length {
            let out = norm(x, y);
            if out > 0.93 {
                break;
            }
            let t = gone / self.length;
            let width = self.width * (0.8 + 1.5 * t);
            let edge = ((0.93 - out) / 0.12).min(1.);
            let left = self.light * (1. - t).powf(1.2) * edge * (0.7 + 0.6 * rng.unit());
            let (px, py) = ((x + 1.) * half, (y + 1.) * half);
            let across = width * half;
            let jx = (rng.unit() - 0.5) * across * 0.6;
            let jy = (rng.unit() - 0.5) * across * 0.6;
            canvas.dab(px + jx, py + jy, across, scaled([0.2, 0.22, 0.25], left));
            canvas.dab(
                px - jx,
                py - jy,
                across * 0.45,
                scaled([0.2, 0.22, 0.26], left),
            );
            let fade = (1. - t).powf(0.8) * edge;
            for _ in 0..self.knots {
                let kx = px + (rng.unit() + rng.unit() - 1.) * across;
                let ky = py + (rng.unit() + rng.unit() - 1.) * across;
                let shine = fade * (0.03 + 0.5 * rng.unit().powi(4));
                let tint = mix(cool[0], cool[1], rng.unit());
                let radius = ((0.6 + 1.3 * rng.unit().powi(2)) * scale).max(0.6);
                canvas.dab(kx, ky, radius, scaled(tint, shine));
                if rng.unit() < self.flares {
                    let wide = (0.8 + 2.4 * rng.unit()) * scale;
                    let bright = (0.3 + 0.4 * rng.unit()) * edge;
                    canvas.nebula(rng, kx, ky, wide, bright, glow);
                }
            }
            let step = width * 0.45;
            let far = norm(x - center[0], y - center[1]).max(0.02);
            heading += self.sense * (pitch + 0.8 * t).min(1.5).cos() * step / far
                + self.wobble * (rng.unit() - 0.5);
            let (s, c) = heading.sin_cos();
            x += step * c;
            y += step * s;
            gone += step;
        }
    }
}

impl Member {
    fn add(&self, pixel: &mut Sample, noise: &Noise, u: f32, v: f32) {
        let (ex, ey) = (u - self.center[0], v - self.center[1]);
        let distance = norm(ex, ey);
        // Undo the tidal stretch along the force axis before evaluating
        // the face-on disk. The far side is also extended, but less so.
        let [tx, ty] = self.axis;
        let along = ex * tx + ey * ty;
        let across = ey * tx - ex * ty;
        let stretch = 1. + self.pull * distance / self.share * if along > 0. { 1. } else { 0.4 };
        let (dx, dy) = (
            along / stretch * tx - across * ty,
            along / stretch * ty + across * tx,
        );
        let (s, c) = self.orientation;
        let lu = (dx * c + dy * s) / self.share;
        let lv = (dy * c - dx * s) / (self.share * self.flat) * self.mirror;
        let r = norm(lu, lv);
        if r < 1. {
            let part = self.disk.sample(noise, lu, lv, r);
            let thin = stretch.powf(-0.8);
            for (k, channel) in pixel.rgb.iter_mut().enumerate() {
                *channel = *channel * (-0.7 * part.dust * DUST[0][k]).exp() + part.rgb[k] * thin;
            }
            pixel.stars += part.stars * thin;
            pixel.births += part.births * thin;
        }
        // The central ball stays round even at a grazing inclination.
        let heart = self.disk.bulge * self.share;
        let ball = self.disk.core * 1.5 * (1. - self.flat) * (-(distance / heart).powf(0.9)).exp();
        for (ch, tint) in pixel.rgb.iter_mut().zip(self.disk.warm) {
            *ch += ball * tint;
        }
    }

    fn tail(&self, rng: &mut Random, close: f32) -> Trail {
        let away = (-self.axis[1]).atan2(-self.axis[0]) - self.mirror * (0.3 + 0.8 * rng.unit());
        let (s, c) = (away - self.lean).sin_cos();
        let from = self.share * 0.5 / norm(c, s / self.flat);
        let (s, c) = away.sin_cos();
        Trail {
            start: [self.center[0] + from * c, self.center[1] + from * s],
            heading: away + self.mirror * (PI / 2. - 0.6),
            sense: self.mirror,
            length: (0.4 + 0.8 * rng.unit()) * (0.5 + 0.5 * close),
            width: self.share * (0.09 + 0.06 * rng.unit()),
            light: 0.08 + 0.08 * rng.unit(),
            wobble: 0.12,
            knots: 4,
            flares: 0.012,
        }
    }
}

pub(super) fn pair(f: &Field, rng: &mut Random) -> Raster<3> {
    let close = rng.unit();
    let apart = 0.65 - 0.4 * close;
    let toward = TAU * rng.unit();
    let (ty, tx) = toward.sin_cos();
    let large = 0.5 + 0.1 * rng.unit() + 0.06 * close;
    let small = large * (0.5 + 0.5 * rng.unit());
    // Keep the pair's common center fixed as the mass ratio varies.
    let weight = small * small / (large * large + small * small);
    let members = [(large, -weight, 1.), (small, 1. - weight, -1.)].map(|(share, side, dir)| {
        let disk = Spiral::new(Kind::plain(rng), rng, f.size, share);
        let lean = rng.unit() * PI;
        Member {
            disk,
            center: [tx * apart * side, ty * apart * side],
            axis: [dir * tx, dir * ty],
            share,
            pull: (0.2 + 0.35 * rng.unit()) * (0.6 + 0.4 * close),
            lean,
            orientation: lean.sin_cos(),
            flat: 0.4 + 0.6 * rng.unit(),
            mirror: sign(rng),
        }
    });
    let cool = pick(rng, &COOL);
    let glow = pick(rng, &GLOW);
    let mx = (members[0].center[0] + members[1].center[0]) * 0.5;
    let my = (members[0].center[1] + members[1].center[1]) * 0.5;
    let reach = apart * 0.5 + 0.08;
    let rush = ((close - 0.35) / 0.65).max(0.);
    picture(
        f.size,
        |u, v, _| {
            let mut pixel = Sample::default();
            for member in &members {
                member.add(&mut pixel, &f.noise, u, v);
            }
            if rush > 0. {
                let amount = rush * gaussian(norm(u - mx, v - my) / reach);
                let patches = f.noise.clouds(u * 8. + f.ox, v * 8. + f.oy, 4);
                let tufts = f.tufts(u * 21., v * 21., 3);
                let thread = f
                    .noise
                    .vein(u * 9. + f.ox + 3., v * 9. + f.oy + 7., 4)
                    .powi(6);
                let stars = amount * 2.2 * patches * patches * (0.3 + 2.4 * tufts * tufts);
                let dust =
                    amount * (2.6 * thread + 1.2 * smooth(0.5, 0.75, f.tufts(u * 3.5, v * 3.5, 3)));
                for (k, channel) in pixel.rgb.iter_mut().enumerate() {
                    *channel = *channel * (-dust * DUST[0][k]).exp() + stars * [0.62, 0.8, 1.2][k];
                }
                pixel.stars += stars;
                pixel.births += amount * 1.5 * patches;
            }
            pixel
        },
        |light, stars, births| {
            for member in &members {
                member.disk.scatter(rng, light, stars, births);
                member
                    .tail(rng, close)
                    .draw(light, rng, member.center, cool, glow);
            }
            let gap = apart - (large + small) * 0.5;
            if gap > 0.03 {
                let [x, y] = members[0].center;
                let bridge = Trail {
                    start: [x + tx * large * 0.5, y + ty * large * 0.5],
                    heading: toward + (rng.unit() - 0.5) * 0.4,
                    sense: 0.,
                    length: gap * 1.3,
                    width: 0.03 + 0.02 * rng.unit(),
                    light: 0.07 + 0.06 * rng.unit(),
                    wobble: 0.1,
                    knots: 3,
                    flares: 0.012,
                };
                bridge.draw(light, rng, members[1].center, cool, glow);
            }
        },
        SCATTER,
        None,
    )
}

pub(super) fn stripped(f: &Field, rng: &mut Random) -> Raster<3> {
    let wind = TAU * rng.unit();
    let (s, c) = wind.sin_cos();
    let share = 0.6 + 0.1 * rng.unit();
    let disk = Spiral::new(Kind::plain(rng), rng, f.size, share);
    let lean = PI * rng.unit();
    let member = Member {
        disk,
        center: [-0.36 * c, -0.36 * s],
        axis: [c, s],
        share,
        pull: 0.12,
        lean,
        orientation: lean.sin_cos(),
        flat: 0.45 + 0.5 * rng.unit(),
        mirror: sign(rng),
    };
    let cool = [[0.5, 0.75, 1.3], [0.62, 0.82, 1.25]];
    let glow = pick(rng, &GLOW);
    picture(
        f.size,
        |u, v, _| {
            let mut pixel = Sample::default();
            member.add(&mut pixel, &f.noise, u, v);
            pixel
        },
        |light, stars, births| {
            member.disk.scatter(rng, light, stars, births);
            for _ in 0..integer(rng, 4, 8) {
                let side = (rng.unit() - 0.5) * 2.2;
                let from = share * (0.3 + 0.3 * rng.unit());
                let (s, c) = (wind + side).sin_cos();
                let trail = Trail {
                    start: [
                        member.center[0] + from * c,
                        member.center[1] + from * s * member.flat,
                    ],
                    heading: wind + (rng.unit() - 0.5) * 0.7,
                    sense: 0.,
                    length: 0.35 + 0.6 * rng.unit(),
                    width: share * (0.03 + 0.05 * rng.unit().powi(2)),
                    light: 0.14 + 0.12 * rng.unit(),
                    wobble: 0.22,
                    knots: integer(rng, 8, 16),
                    flares: 0.04,
                };
                trail.draw(light, rng, member.center, cool, glow);
            }
        },
        SCATTER,
        None,
    )
}
