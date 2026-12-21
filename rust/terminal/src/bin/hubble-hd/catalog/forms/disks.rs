//! Dust lanes and bright old stellar populations. The edge-on disks and
//! the Sombrero already include inclination in the portrait.
use super::{
    COOL, DUST, Field, GLOW, PI, Random, Raster, Rgb, SCATTER, TAU, WARM, fade, gaussian, integer,
    mix, norm, pick, picture, sample, scaled, sign, smooth,
};

pub(super) fn edge(f: &Field, rng: &mut Random) -> Raster<3> {
    let roll = rng.unit();
    let spindle = roll < 0.24;
    let burst = (0.24..0.38).contains(&roll);
    let warm = pick(rng, &WARM);
    let cool = pick(rng, &COOL);
    let glow = pick(rng, &GLOW);
    let veil = pick(rng, &DUST);
    let (plump, dusty, tip) = if spindle {
        (
            1.3 + 0.7 * rng.unit(),
            2.4 + 1.4 * rng.unit(),
            0.006 * rng.unit(),
        )
    } else {
        (
            0.6 + 0.9 * rng.unit(),
            1.2 + 0.8 * rng.unit(),
            0.012 + 0.02 * rng.unit(),
        )
    };
    let bend = if !spindle && rng.unit() < 0.4 {
        sign(rng) * (0.25 + 0.5 * rng.unit())
    } else {
        0.
    };
    let warp = |u: f32| bend * u.signum() * (u.abs() - 0.3).max(0.).powi(2);
    picture(
        f.size,
        |u, v, r| {
            let out = u.abs();
            let w = v - warp(u);
            let patches = f.patches(u * 16., w * 44.);
            let threads = f.tufts(u * 34., w * 60., f.octaves);
            let ragged = f.noise.clouds(u * 7. + f.ox, w * 12. + f.oy + 60., 3) - 0.5;
            let edge = fade(r, 0.3);
            let thick = 0.05 * (1.15 - 0.7 * out) * if spindle { 0.6 } else { 1. };
            let disk = (-(w / (thick * 1.7)).abs().powf(1.3) - 2.4 * u * u).exp();
            let (bulge, band) = if spindle {
                let bulge = 1.5 * (-(u * u / 0.03 + v * v / 0.013).sqrt()).exp()
                    + 0.22 * (-u * u / 0.4 - v * v / 0.05).exp();
                let band =
                    gaussian((w + 0.3 * tip + 0.004 * ragged) / (0.004 + 0.0045 * (1. - out)))
                        * (1. - smooth(0.5, 0.8, out));
                (bulge, band)
            } else {
                let bulge = 1.6 * (-(u * u / 0.022 + v * v / 0.011).powf(0.58)).exp();
                let band =
                    gaussian((w + 0.3 * tip + 0.022 * ragged) / (0.012 + 0.014 * (1. - out)));
                (bulge, band)
            };
            let wisps = gaussian(w / (thick * 0.95))
                * (threads - 0.5).max(0.)
                * if spindle { 0.5 } else { 5. };
            let mut dust =
                dusty * ((1. - r) * 2.5).min(1.) * (band * (0.7 + 1.9 * patches) + wisps);
            let mut young = if spindle {
                0.
            } else {
                let thin = gaussian((w - tip * 0.5) / (thick * 0.75)) * (-1.6 * u * u).exp();
                thin * edge * (0.15 + 2.6 * patches * patches) * (out * 2.4 + 0.15).min(1.)
            };
            // The starburst blows glowing red filaments out above and below the disk.
            let plume = if burst {
                let up = v.abs();
                let middle = (-u * u / 0.06 - w * w / 0.004).exp();
                young *= 1. + 2.5 * middle;
                dust += 10.4 * middle * (threads - 0.38).max(0.);
                let strand = f
                    .noise
                    .vein(u * 13. + f.ox + 31., v * 4.5 + f.oy + 17., 4)
                    .powi(9);
                1.1 * gaussian(u / (0.06 + 0.5 * up))
                    * smooth(0.012, 0.08, up)
                    * (-up / 0.22).exp()
                    * edge
                    * (0.1 + 3. * strand + 0.35 * patches)
            } else {
                0.
            };
            let old = (disk * 0.62 + plump * bulge) * edge;
            let yellow = mix(warm, [0.85, 0.8, 0.86], (out * 1.5).min(1.));
            let blue = mix(cool[0], cool[1], (0.5 + 2.2 * ragged).clamp(0., 1.));
            let rgb = std::array::from_fn(|k| {
                (old * yellow[k] + young * blue[k]) * (-dust * veil[k]).exp()
                    + plume * [1.25, 0.3, 0.25][k]
            });
            sample(rgb, 0., 0.)
        },
        |light, _, _| {
            if spindle {
                return;
            }
            let half = f.size as f32 / 2.;
            let count = if f.size > 300 { 420 } else { 40 };
            for _ in 0..count {
                let u = (rng.unit() + rng.unit() - 1.) * if burst { 0.6 } else { 0.86 };
                let hue = rng.unit();
                let cloud = rng.unit() < if burst { 0.6 } else { 0.45 };
                let bright = (0.2 + 0.7 * rng.unit().powi(3)) * (1. - u.abs());
                let color = if cloud {
                    glow
                } else {
                    cool[usize::from(hue >= 0.5)]
                };
                let v =
                    (rng.unit() + rng.unit() - 1.) * 0.035 * (1.1 - u.abs()) + tip * 0.5 + warp(u);
                let wide = (if cloud { 0.003 } else { 0.0016 }) + 0.005 * rng.unit().powi(2);
                light.dab(
                    (u + 1.) * half,
                    (v + 1.) * half,
                    (wide * half).max(0.6),
                    scaled(color, bright),
                );
            }
        },
        SCATTER,
        None,
    )
}

pub(super) fn sombrero(f: &Field, rng: &mut Random) -> Raster<3> {
    let tilt = 0.11 + 0.13 * rng.unit();
    let ring = 0.72 + 0.1 * rng.unit();
    let plump = 0.62 + 0.2 * rng.unit();
    let dusty = 2.2 + 1.2 * rng.unit();
    let [red, green, blue] = pick(rng, &WARM);
    let warm = [red, green + 0.04, blue + 0.1];
    let cool = pick(rng, &COOL);
    let veil = pick(rng, &DUST);
    picture(
        f.size,
        |u, v, r| {
            let edge = fade(r, 0.2);
            let m = norm(u, v / plump);
            let ball = (2.8 / (1. + (m / 0.1).powf(1.6)) + 0.6 * (-m / 0.04).exp()) * edge;
            // Work in the tilted ring's plane. Its finite height widens the
            // apparent dust lane at the near and far sides.
            let pv = v / tilt;
            let rho = norm(u, pv);
            let turned = pv.atan2(u) - 2.2 * (rho + 0.05).ln();
            let (s, c) = turned.sin_cos();
            let (su, sv) = (rho * c, rho * s);
            let patches = f.patches(su * 9., sv * 9.);
            let ragged = f.noise.clouds(u * 5. + f.ox + 40., pv * 5. + f.oy, 3) - 0.5;
            let thread = f.noise.vein(su * 16. + f.oy, sv * 16. + f.ox, 4).powi(6);
            let inside = 1. - smooth(ring - 0.06, ring + 0.05, rho);
            let disk = 0.5 * (-rho / 0.34).exp() * inside * (0.8 + 0.4 * patches) * edge;
            let across = ((u * u + v * v) / (rho * rho + 1e-9)).sqrt();
            let out = (rho - ring - 0.05 * ragged) / (ring * norm(0.12, 0.034 / across));
            let band = gaussian(out) + 0.3 * gaussian((rho - ring * 0.62) / (ring * 0.1));
            let dust = dusty
                * edge
                * (band * (0.25 + 1.9 * patches * patches + 1.6 * thread)
                    + 0.3 * thread * inside * smooth(0.25, 0.5, rho));
            let behind = (0.5 + 0.75 * pv / ring).clamp(0.07, 0.93);
            let through = veil.map(|c| (-dust * c).exp());
            let lit = gaussian((rho - ring * 0.86) / (ring * norm(0.08, 0.02 / across)))
                * (0.2 + 2.6 * patches * patches)
                * edge;
            let rgb = std::array::from_fn(|k| {
                ball * warm[k] * (1. - behind + behind * through[k])
                    + (disk * [0.98, 0.93, 0.86][k] + 0.34 * lit * cool[0][k])
                        * (0.4 + 0.6 * through[k])
            });
            sample(rgb, lit * (0.3 + 0.7 * through[1]), ball.powf(0.6))
        },
        |light, stars, balls| {
            stars.sprinkle(rng, f.count(5000.), stars.mean * 5., |rng, x, y, _| {
                let bright = 0.05 + 0.5 * rng.unit().powi(5);
                light.dab(x, y, 0.6, scaled([0.75, 0.88, 1.15], bright));
            });
            light.swarm(rng, f.scale, balls, 420.);
        },
        0.4,
        None,
    )
}

// A fraction of the spheroid lies in front of the absorbing dust.
fn spheroid(old: f32, warm: Rgb, young: f32, cool: Rgb, behind: f32, dust: f32, veil: Rgb) -> Rgb {
    std::array::from_fn(|k| {
        let through = (-dust * veil[k]).exp();
        old * warm[k] * (1. - behind + behind * through) + young * cool[k]
    })
}

pub(super) fn lenticular(f: &Field, rng: &mut Random) -> Raster<3> {
    let [red, green, blue] = pick(rng, &WARM);
    let warm = [red, green + 0.03, blue + 0.08];
    let cool = pick(rng, &COOL);
    let veil = pick(rng, &DUST);
    let heart = 0.055 + 0.035 * rng.unit();
    let dusty = if rng.unit() < 0.75 {
        0.7 + 1.5 * rng.unit()
    } else {
        0.08
    };
    let reach = 0.14 + 0.3 * rng.unit().powi(2);
    let tight = 9. + 9. * rng.unit();
    let ring_at = 0.5 + 0.2 * rng.unit();
    let ringed = if rng.unit() < 0.5 {
        0.03 + 0.06 * rng.unit()
    } else {
        0.
    };
    let bar = if rng.unit() < 0.3 {
        0.2 + 0.1 * rng.unit()
    } else {
        0.
    };
    let lively = if rng.unit() < 0.3 {
        0.25 + 0.3 * rng.unit()
    } else {
        0.
    };
    picture(
        f.size,
        |u, v, r| {
            let mut old = 2.3 * (-(r / heart).powf(0.8)).exp()
                + 0.55 * (-r / 0.17).exp()
                + 0.12 * (-(r / 0.45).powf(2.4)).exp()
                + ringed * gaussian((r - ring_at) / 0.13);
            if bar > 0. {
                old += 0.45 * (-(u / bar).powi(4) - (v / (bar * 0.3)).powi(2)).exp();
            }
            old *= fade(r, 0.35);
            let balls = old.powf(0.6);
            if r >= reach || r <= 0.012 {
                return sample(scaled(warm, old), 0., balls);
            }
            // Broken, nearly circular lanes of tightly wound dust.
            let angle = v.atan2(u);
            let bent = r * (1. + 0.5 * (f.tufts(u * 4. + 20., v * 4., 3) - 0.5));
            let twist = tight * (bent + 0.03).ln();
            let (s, c) = (angle - 0.9 * twist).sin_cos();
            let (su, sv) = (r * c, r * s);
            let patches = f.patches(su * 5., sv * 5.);
            let wound = (angle - twist) / TAU;
            let lane = gaussian((wound - wound.floor() - 0.5) / (0.07 + 0.2 * patches));
            let thread = f.noise.vein(su * 9. + f.oy, sv * 9. + f.ox, 4).powi(6);
            let gate = smooth(0.012, 0.05, r)
                * (1. - smooth(reach * 0.75, reach, r))
                * (0.1
                    + 0.9
                        * smooth(
                            0.4,
                            0.62,
                            f.noise.clouds(su * 2.2 + f.ox + 70., sv * 2.2 + f.oy, 3),
                        ));
            let dust = dusty
                * gate
                * (lane * (0.3 + 2.4 * patches * patches) + 1.5 * thread * (0.3 + lane));
            let young = lively
                * gate
                * lane
                * patches
                * patches
                * smooth(0.5, 0.8, f.tufts(u * 9., v * 9., 3))
                * 2.2;
            sample(
                spheroid(old, warm, young, cool[0], 0.65, dust, veil),
                young,
                balls,
            )
        },
        |light, stars, balls| {
            if lively > 0. {
                light.newborn(
                    rng,
                    f.scale,
                    stars,
                    stars,
                    cool,
                    GLOW[0],
                    [60., 500., 9000.],
                );
            }
            light.swarm(rng, f.scale, balls, 380.);
        },
        0.4,
        None,
    )
}

pub(super) fn giant(f: &Field, rng: &mut Random) -> Raster<3> {
    let [red, green, blue] = pick(rng, &WARM);
    let warm = [red, green + 0.02, blue + 0.06];
    let cool = pick(rng, &COOL);
    let glow = pick(rng, &GLOW);
    let (sin, cos) = (rng.unit() * TAU).sin_cos();
    let squash = 0.62 + 0.38 * rng.unit();
    let heart = 0.035 + 0.03 * rng.unit();
    let roll = rng.unit();
    let banded = roll < 0.3;
    let (across_sin, across_cos) = (rng.unit() * TAU).sin_cos();
    let long = 0.3 + 0.2 * rng.unit();
    let thick = 0.028 + 0.02 * rng.unit();
    let warp = (rng.unit() - 0.5) * 0.5;
    let ripples = if rng.unit() < 0.35 {
        0.25 + 0.3 * rng.unit()
    } else {
        0.
    };
    let phase = rng.unit();
    picture(
        f.size,
        |u, v, r| {
            let bu = u * cos + v * sin;
            let m = norm(bu, (v * cos - u * sin) / squash);
            let mut old =
                (3. / (1. + (m / heart).powf(1.18)) + 0.6 * (-m / 0.02).exp()) * fade(r, 0.12);
            if ripples > 0. {
                // Debris shells alternate sides of the major axis.
                let turn = (m + 0.02).ln() * 2.6 + phase + if bu > 0. { 0. } else { 0.5 };
                let arc = gaussian((turn - turn.floor() - 0.5) / 0.12);
                let along = bu * bu / (m * m + 1e-9);
                old *= 1. + ripples * arc * smooth(0.1, 0.25, m) * along * along;
            }
            let balls = old.powf(0.55);
            let lu = u * across_cos + v * across_sin;
            if roll >= 0.55 || (banded && lu.abs() >= long) {
                return sample(scaled(warm, old), 0., balls);
            }
            let thread = f
                .noise
                .vein(u * 10. + f.oy + 5., v * 10. + f.ox + 8., 4)
                .powi(6);
            let (dust, young, behind) = if banded {
                let patches = f.patches(u * 9., v * 9.);
                let lv = v * across_cos - u * across_sin - warp * lu * lu.abs() / long
                    + 0.03 * (f.noise.clouds(lu * 6. + f.ox, f.oy + 3.3, 3) - 0.5);
                let inside = 1. - smooth(long * 0.65, long, lu.abs());
                let off = lv / (thick * (0.7 + 0.6 * patches));
                let dust =
                    3.2 * gaussian(off) * inside * (0.35 + 1.8 * patches * patches + 1.4 * thread);
                let rim = (lv.abs() - thick * 1.25) / (thick * 0.5);
                let young = 0.5 * gaussian(rim) * inside * patches * patches * (0.3 + 3. * thread);
                (dust, young, 0.88)
            } else {
                let dust = 1.9
                    * thread
                    * smooth(0.45, 0.7, f.tufts(u * 2.6, v * 2.6, 3))
                    * (-m / 0.16).exp()
                    * smooth(0.01, 0.04, m);
                (dust, 0., 0.6)
            };
            sample(
                spheroid(old, warm, young, cool[0], behind, dust, [0.5, 0.95, 1.5]),
                young,
                balls,
            )
        },
        |light, stars, balls| {
            if banded {
                light.newborn(
                    rng,
                    f.scale * 0.8,
                    stars,
                    stars,
                    cool,
                    glow,
                    [120., 700., 14000.],
                );
            }
            light.swarm(rng, f.scale, balls, 2600.);
            let half = 0.5 * f.size as f32;
            for _ in 0..integer(rng, 3, 9) {
                let far = 0.2 + 0.68 * rng.unit();
                let (s, c) = (TAU * rng.unit()).sin_cos();
                let wide = (1.5 + 9. * rng.unit().powi(2)) * f.scale;
                let (x, y) = ((1. + far * c) * half, (1. + far * s) * half);
                let bright = 0.5 + 0.7 * rng.unit();
                light.dab(x, y, wide, scaled([0.5, 0.43, 0.3], bright));
                light.dab(x, y, wide * 0.4, scaled([1., 0.86, 0.62], bright));
            }
            // Distant galaxies stretched into arcs by gravitational lensing.
            if rng.unit() < 0.3 {
                for _ in 0..integer(rng, 2, 5) {
                    let far = (0.3 + 0.5 * rng.unit()) * half;
                    let way = rng.unit() * TAU;
                    let steps = ((0.15 + 0.5 * rng.unit()) * far) as u32;
                    let bright = 0.1 + 0.2 * rng.unit();
                    let hue = if rng.unit() < 0.7 { 1.15 } else { 0.6 };
                    for step in 0..=steps {
                        let (s, c) = (way + step as f32 / far).sin_cos();
                        let left = bright * (PI * step as f32 / steps.max(1) as f32).sin().max(0.);
                        light.dab(
                            half + far * c,
                            half + far * s,
                            0.9,
                            scaled([0.7, 0.8, hue], left),
                        );
                    }
                }
            }
            if rng.unit() < 0.15 {
                let (s, c) = (rng.unit() * TAU).sin_cos();
                let length = ((0.16 + 0.16 * rng.unit()) * half) as u32;
                for step in 3..=length {
                    let d = step as f32;
                    let left = (1. - d / length as f32)
                        * (0.12 + 0.5 * f.noise.clouds(d * 0.11 + f.ox, f.oy, 2).powi(2));
                    light.dab(
                        half + d * c,
                        half + d * s,
                        (1.3 * f.scale).max(0.7),
                        scaled([0.8, 0.9, 1.15], left),
                    );
                }
            }
        },
        0.45,
        None,
    )
}
