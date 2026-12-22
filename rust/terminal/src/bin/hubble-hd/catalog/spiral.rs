//! Seven spiral populations share a disk model. Pairs and stripped disks
//! sample it in their own distorted coordinates before scattering the stars.
use super::{
    Kind,
    light::{
        COOL, Cloud, DUST, Density, GLOW, Lamp, Light, Noise, Rgb, SCATTER, Sample, WARM, fade,
        mix, pick, picture_with_clouds,
    },
};
use crate::{
    galaxy::{Random, smooth},
    raster::Raster,
};
use std::f32::consts::TAU;

pub(super) struct Spiral {
    pub(super) bulge: f32,
    pub(super) core: f32,
    pub(super) warm: Rgb,
    cool: [Rgb; 2],
    glow: Rgb,
    veil: Rgb,
    scale: f32,
    arms: f32,
    tight: f32,
    rough: f32,
    width: f32,
    flock: f32,
    bar: f32,
    ring: Option<[f32; 2]>,
    inner: f32,
    reference: f32,
    offset: f32,
    young: f32,
    dusty: f32,
    glowing: f32,
    lopsided: [f32; 2],
    origin: [f32; 2],
    octaves: u32,
}

#[inline]
fn gaussian(x: f32) -> f32 {
    (-x * x).exp()
}

impl Spiral {
    pub(super) fn new(kind: Kind, rng: &mut Random, size: u32, share: f32) -> Self {
        // Arm count, arm geometry and the relative strengths of each component.
        // Flock controls the share of young stars in short, broken arcs.
        let ([min, max], [wind, rough, width, flock], [core, young, glow, dust]) = match kind {
            Kind::Grand => ([2, 2], [2.9, 0.50, 0.13, 0.12], [1.00, 1.10, 1.20, 1.20]),
            Kind::Pinwheel => ([3, 5], [2.3, 1.20, 0.17, 0.40], [0.50, 1.25, 1.50, 1.00]),
            Kind::Barred => ([2, 2], [4.4, 0.35, 0.12, 0.10], [0.85, 1.10, 1.10, 1.10]),
            Kind::Woolly => ([3, 5], [3.6, 1.30, 0.20, 0.62], [1.10, 0.90, 0.80, 1.50]),
            Kind::Golden => ([2, 2], [4.3, 0.40, 0.10, 0.20], [1.60, 0.70, 0.60, 1.30]),
            Kind::Ringed => ([2, 3], [3.6, 0.70, 0.14, 0.30], [0.90, 0.80, 1.10, 0.80]),
            Kind::Pale => ([2, 3], [3.3, 0.50, 0.20, 0.15], [1.25, 0.36, 0.15, 0.90]),
            _ => unreachable!("a spiral disk requires a spiral kind"),
        };
        let arms = min as f32 + (rng.unit() * (max - min + 1) as f32).floor();
        let tight = wind * (0.85 + 0.3 * rng.unit());
        let rough = rough * (0.75 + 0.5 * rng.unit());
        let width = width * (0.85 + 0.3 * rng.unit());
        let bar = if matches!(kind, Kind::Barred) {
            0.32 + 0.1 * rng.unit()
        } else {
            0.
        };
        let band = [0.5 + 0.14 * rng.unit(), 0.04 + 0.03 * rng.unit()];
        let bulge = (0.045 + 0.03 * rng.unit()) * (0.7 + 0.5 * core);
        let (inner, reference, offset) = if bar > 0. {
            (0.9 * bar, bar.ln(), 0.)
        } else {
            (1.5 * bulge, 0., rng.unit() * TAU)
        };
        let young = young * (0.85 + 0.3 * rng.unit());
        let dusty = dust * (0.8 + 0.5 * rng.unit());
        let glowing = glow * (0.75 + 0.5 * rng.unit());
        let skew = if matches!(kind, Kind::Pinwheel) {
            0.3
        } else {
            0.08
        } * rng.unit();
        let (s, c) = (rng.unit() * TAU).sin_cos();
        Self {
            bulge,
            core,
            warm: pick(rng, &WARM),
            cool: pick(rng, &COOL),
            glow: pick(rng, &GLOW),
            veil: pick(rng, &DUST),
            scale: size as f32 / 1024. * share,
            arms,
            tight,
            rough,
            width,
            flock,
            bar,
            ring: matches!(kind, Kind::Ringed).then_some(band),
            inner,
            reference,
            offset,
            young,
            dusty,
            glowing,
            lopsided: [skew * c, skew * s],
            origin: [200. * rng.unit(), 200. * rng.unit()],
            octaves: match size {
                0..=300 => 3,
                301..=1100 => 5,
                _ => 6,
            },
        }
    }

    fn layers<'a>(&self, noise: &'a Noise) -> [Cloud<'a>; 4] {
        let [ox, oy] = self.origin;
        [
            noise.layer(2.3, [ox, oy], 3),
            noise.layer(13., [oy, ox], self.octaves),
            noise.layer(31., [ox, oy], 3).shift(20., 60.),
            noise.layer(2.6, [ox, oy], 2).shift(50., 0.),
        ]
    }

    pub(super) fn sample(&self, noise: &Noise, u: f32, v: f32, r: f32) -> Sample {
        // Tidal distortions break the regular sampling grid.
        self.shade(noise, u, v, r, self.layers(noise).map(|c| c.at(u, v)))
    }

    fn shade(
        &self,
        noise: &Noise,
        u: f32,
        v: f32,
        r: f32,
        [wave, patches, tufts, hue]: [f32; 4],
    ) -> Sample {
        let [ox, oy] = self.origin;
        let angle = v.atan2(u);
        let rr = r + self.lopsided[0] * u + self.lopsided[1] * v;
        let winding = self.tight * ((rr + 0.07).ln() - self.reference);
        let wave = wave - 0.5;
        let phase = -(self.arms * (angle - winding)
            + self.rough * 6. * wave * (rr * 2.5).min(1.)
            + self.offset)
            / TAU;

        // Distance to the next arm. Its inner edge rises abruptly from a
        // dust lane, then the light trails off across a much wider arc.
        let x = phase - phase.floor();
        let rise = x / self.width;
        let arm = (rise * (1. - rise).exp()).powi(2);
        let before = if x > 0.5 { x - 1. } else { x };
        let lane = gaussian((before - 0.012) / 0.045);
        let beside = gaussian(before / 0.2);
        let after = gaussian((x - 0.16) / 0.2);

        // Unwind the disk by different amounts for filaments and spurs.
        // Sampling the same lattice this way makes them follow the arms.
        let (s, c) = (angle - 0.6 * winding).sin_cos();
        let (su, sv) = (rr * c, rr * s);
        let fu = su + 0.07 * (noise.clouds(su * 6. + oy, sv * 6. + ox, 2) - 0.5);
        let fv = sv + 0.07 * (noise.clouds(su * 6. + ox + 40., sv * 6. + oy + 40., 2) - 0.5);
        let beads = noise.clouds(su * 6.5 + ox, sv * 6.5 + oy, 3).powi(2);
        let flake = noise.clouds(fu * 11. + ox + 90., fv * 11. + oy, 4);
        let scrap = smooth(0.4, 0.78, flake);
        let rim = gaussian((flake - 0.45) / 0.03);
        let thread = noise
            .vein(fu * 12. + ox + 7., fv * 12. + oy + 3., 4)
            .powi(12);
        let (s, c) = (angle - 0.25 * winding).sin_cos();
        let spur = noise
            .vein(rr * c * 17. + oy + 11., rr * s * 17. + ox + 5., 3)
            .powi(9);
        let lace = noise
            .vein(fu * 31. + oy + 70., fv * 31. + ox + 23., 3)
            .powi(6);

        let outer = fade(r, 0.4);
        let begun = smooth(self.inner * 0.8, self.inner * 0.8 + 0.12, rr);
        let disk = (-rr / 0.3).exp() * outer;
        let flock = self.flock;
        let long = 1. - flock;
        let mut dust = self.dusty
            * 2.4
            * smooth(0.015, 0.09, rr)
            * ((1. - r) * 3.).min(1.)
            * (-rr / 0.5).exp()
            * (long * lane * (0.2 + 1.2 * beads + 2.2 * thread) * 1.5
                + flock * rim * (0.5 + 1.5 * thread)
                + thread * 1.7 * (0.06 + beside * long + 0.45 * flock)
                + spur * 1.1 * (0.04 + after * long + 0.3 * flock)
                + lace * 0.5 * (0.25 + beside) * smooth(0.45, 0.6, patches));

        let clumps = patches * patches * (0.4 + 2.4 * tufts * tufts);
        let mut young = self.young
            * disk
            * begun
            * 2.3
            * (0.2 + 4.6 * clumps)
            * (long * arm * (0.25 + 2.8 * beads)
                + flock * (0.12 + scrap * scrap * (0.5 + arm) * 0.8)
                + 0.035);
        let spark = (x - 0.6 * self.width) / (0.5 * self.width);
        let mut births = (-rr / 0.4).exp()
            * outer
            * begun
            * (long * gaussian(spark) * beads * 4. + flock * rim)
            * patches;
        if let Some([at, wide]) = self.ring {
            // A broad faint skirt and gaps along the circumference keep
            // the luminous ring from looking like a solid line.
            let d = (rr - at) / wide;
            let stretch = noise.clouds(
                u / (r + 0.001) * 2.6 + ox + 31.,
                v / (r + 0.001) * 2.6 + oy + 17.,
                3,
            );
            let band = (0.7 * gaussian(d) + 0.3 * (-0.8 * d.abs()).exp())
                * (0.3 + 3. * patches * patches)
                * (0.1 + 3.2 * stretch * stretch);
            young = young * 0.8 + band * 0.34;
            births = births * 0.7 + band * 0.4;
        }

        let mut old =
            0.34 * (-rr / 0.22).exp() * outer * (1. + 0.6 * arm * begun) * (0.86 + 0.28 * tufts);
        let bar = self.bar;
        let halo = if bar > 0. { 0.1 } else { 0.4 };
        let mut core = self.core
            * (1.5 * (-(r / self.bulge).powf(0.9)).exp()
                + halo * (-(r / (self.bulge * 2.8)).powf(1.4)).exp());
        if bar > 0. {
            let along = u.abs() / bar;
            let across = v / (bar * (0.17 + 0.05 * wave));
            let lens = 1. - 0.78 * (1. - smooth(bar * 0.8, bar * 1.08, r));
            old *= lens;
            young *= lens;
            dust *= 0.4 + 0.6 * lens;
            core += 1.25 * (-across * across - along.powi(4)).exp() * (0.8 + 0.4 * patches);
            // Bent lanes along opposing sides of the bar lead to a small
            // hoop of star formation around the nucleus.
            let bend = bar * (0.03 + 0.07 * along * along + 0.1 * smooth(0.75, 1.1, along))
                + 0.05 * (noise.clouds(u * 9. + ox, v * 9. + oy + 15., 3) - 0.5);
            let side = ((if u > 0. { -v } else { v }) - bend) / (bar * (0.022 + 0.03 * thread));
            dust += self.dusty
                * 2.2
                * gaussian(side)
                * smooth(0.06, 0.25, along)
                * (1.12 - along).max(0.)
                * (0.35 + 1.3 * patches);
            let hoop = (r - bar * 0.13) / (bar * 0.035);
            young += 0.5 * gaussian(hoop) * (0.4 + 2. * patches * patches);
        }

        // A fraction of the young stars are in front of the dust. The old
        // population shines through it and loses blue light fastest.
        let aged = mix(self.warm, [0.84, 0.8, 0.9], (rr * 1.7).min(1.));
        let hue = smooth(0.35, 0.7, hue);
        let fresh = mix(self.cool[0], self.cool[1], hue);
        let rgb = std::array::from_fn(|k| {
            let through = (-dust * self.veil[k]).exp();
            (core * self.warm[k] + old * aged[k]) * through
                + young * fresh[k] * (0.3 + 0.7 * through)
        });
        Sample {
            rgb,
            stars: young,
            births,
            dust,
        }
    }

    pub(super) fn scatter(
        &self,
        rng: &mut Random,
        light: &mut Light,
        stars: &Density,
        births: &Density,
    ) {
        light.newborn(
            rng,
            self.scale,
            stars,
            births,
            self.cool,
            self.glow,
            [210. * self.glowing, 1400., 70000.],
        );
    }
}

pub(super) fn paint(kind: Kind, seed: u64, size: u32, relief: f32) -> Raster<3> {
    let mut rng = Random(seed);
    let noise = Noise::new(&mut rng);
    let disk = Spiral::new(kind, &mut rng, size, 1.);
    let lamp = Lamp {
        bulge: disk.bulge,
        tint: disk.warm,
        bright: disk.core,
        strength: relief,
    };
    picture_with_clouds(
        size,
        disk.layers(&noise),
        |u, v, r, clouds| disk.shade(&noise, u, v, r, clouds),
        |light, stars, births| disk.scatter(&mut rng, light, stars, births),
        SCATTER,
        Some(lamp),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seven_distinct_textures_have_a_bright_center_and_dark_corners() {
        let mut textures = Vec::new();
        for kind in [
            Kind::Grand,
            Kind::Pinwheel,
            Kind::Barred,
            Kind::Woolly,
            Kind::Golden,
            Kind::Ringed,
            Kind::Pale,
        ] {
            let disk = paint(kind, 31, 96, 1.);
            assert_eq!(disk.size, [96; 2]);
            assert_eq!(disk.pixels[0], [0; 3]);
            assert!(disk.pixels[48 * 96 + 48][0] > 80);
            assert!(disk.pixels.iter().any(|p| p[2] > p[0]));
            assert!(!textures.contains(&disk.pixels));
            textures.push(disk.pixels);
        }
    }

    #[test]
    fn changing_relief_keeps_the_same_galaxy_and_scatter_pattern() {
        let flat = paint(Kind::Grand, 17, 128, 0.);
        let lit = paint(Kind::Grand, 17, 128, 1.);
        let repeat = paint(Kind::Grand, 17, 128, 1.);
        let other = paint(Kind::Grand, 18, 128, 1.);
        assert!(lit.pixels == repeat.pixels);
        let difference = |image: &Raster<3>| -> u64 {
            image
                .pixels
                .iter()
                .flatten()
                .zip(lit.pixels.iter().flatten())
                .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                .sum()
        };
        assert!(difference(&flat) > 0);
        assert!(difference(&flat) < difference(&other));
    }
}
