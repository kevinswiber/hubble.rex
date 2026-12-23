//! Star and gas populations move faster than the galaxy they came from.
//! Decide where they form at birth, so a passing edge cannot blink them out.
use super::{
    Course, Group, Sky,
    sky::{BLUE, GOLD, ORANGE, WHITE},
    stream,
};
use crate::{
    config::FieldOptions,
    galaxy::{Random, glow, smooth},
    pass::growth,
    raster::Raster,
    scene::{Pose, pixel_filter},
};
use std::f32::consts::TAU;
const RATE: f32 = std::f32::consts::LN_2 / 6.;

impl Group {
    pub fn passage(
        &self,
        sky: &Sky,
        view: &mut Raster<3>,
        course: &Course,
        now: f64,
        opt: &FieldOptions,
    ) {
        let t = now - self.entry;
        if t <= 0. || opt.through <= 0. {
            return;
        }
        let h = view.size[1] as f32;
        let depth = RATE * t as f32;
        let focus = |at: f64| course.at(at).map(|p| p as f32);
        // Gas arrives in real seconds. Let old curtains disperse even
        // during a very slow pass so they cannot accumulate indefinitely.
        let rate = 1.3 * f64::from(opt.gas) / opt.speed;
        let first = ((t - 7. * opt.speed) * rate).floor() as u64;
        for i in first..(t * rate).ceil() as u64 {
            let age = (i as f64 + 0.5) / rate;
            if age >= t {
                break;
            }
            let born = self.entry + age;
            let motion = course.motion(born, now, |p| f64::from(growth(p - self.entry, 3.5, 1.15)));
            let seconds = ((t - age) / opt.speed) as f32;
            let fade = smooth(0., 1., seconds)
                * (1. - smooth(5., 7., seconds))
                * (1. - smooth(0.67, 0.9, depth))
                * (1. - smooth(2., 4., motion.zoom));
            if fade <= 0. {
                continue;
            }
            let center = motion.project(focus(born), view.size);
            let (origin, radius) = self.position(course, view.size, born, opt);
            for host in &self.members {
                let mut rng = Random(stream(host.seed ^ 0xe61a, i));
                let way = TAU * rng.unit();
                let (s, c) = way.sin_cos();
                let distance = (0.07 + 0.37 * rng.unit()) * h;
                let point = [distance * c, distance * s];
                let disk = host.pose(origin, radius, age, opt);
                let out = distance_from_core(disk, focus(born), point, view.size);
                if out > 0.68 {
                    continue;
                }
                let pose = Pose {
                    center: [
                        center[0] + point[0] * motion.zoom,
                        center[1] + point[1] * motion.zoom,
                    ],
                    radius: h * (0.1 + 0.16 * rng.unit()) * motion.zoom,
                    flat: 0.4 + 0.3 * rng.unit(),
                    angle: way + 0.7 * (rng.unit() - 0.5),
                    spin: 0.,
                };
                let tint = if host.kind.old() {
                    [0.72, 0.48, 0.31]
                } else {
                    [1., 1., 1.]
                };
                let lit = fade * (0.65 + 0.85 * (-out * 3.).exp());
                let index = (rng.unit() * sky.veil.len() as f32) as usize;
                let sheet = &sky.veil[index];
                #[cfg(feature = "gpu")]
                if crate::gpu::tap::veil(
                    pose,
                    sheet,
                    &sky.veil_textures[index],
                    fade,
                    tint.map(|c| c * lit),
                ) {
                    continue;
                }
                pose.sample(sheet, view.size, |idx, rgba| {
                    let transmission = 1. - fade * rgba[3] as f32 / 255.;
                    for (k, dst) in view.pixels[idx].iter_mut().enumerate() {
                        *dst = (transmission * f32::from(*dst)
                            + lit * tint[k] * f32::from(rgba[k])
                            + 0.5) as u8;
                    }
                });
            }
        }

        // Each cohort is born at a fixed simulation time. The number grows
        // with the zoom rate, independently of the number of images sent.
        for i in 0..=(t / 0.4) as u64 {
            let age = i as f64 * 0.4;
            let born = self.entry + age;
            let motion = course.motion(born, now, |p| f64::from(growth(p - self.entry, 2.4, 1.3)));
            let fade = smooth(0.08, 0.4, age as f32 * RATE)
                * smooth(0., 0.9, (t - age) as f32)
                * (1. - smooth(0.77, 0.9, depth));
            if fade <= 0. {
                continue;
            }
            let center = motion.project(focus(born), view.size);
            let (origin, radius) = self.position(course, view.size, born, opt);
            let rate = (1.3 * RATE / (1. - RATE * age as f32)).max(std::f32::consts::LN_2 / 2.4);
            let count = (2. * rate * 0.4 * 80. * opt.through).round() as u32;
            for host in &self.members {
                let disk = host.pose(origin, radius, age, opt);
                let mut rng = Random(stream(host.seed ^ 0x5eaf, i));
                for _ in 0..count {
                    let (s, c) = (TAU * rng.unit()).sin_cos();
                    let distance = (0.01 + 0.52 * rng.unit().powf(1.6)) * h;
                    let point = [distance * c, distance * s];
                    let mass = rng.unit().powi(3);
                    let hue = rng.unit();
                    let pick = rng.unit();
                    let out = distance_from_core(disk, focus(born), point, view.size);
                    if out > 0.85 || pick < 0.6 * out {
                        continue;
                    }
                    let x = center[0] + point[0] * motion.zoom;
                    let y = center[1] + point[1] * motion.zoom;
                    let color = match (host.kind.old(), hue) {
                        (false, h) if h < 0.6 => BLUE,
                        (true, h) if h < 0.6 => GOLD,
                        (_, h) if h < 0.82 => WHITE,
                        _ => ORANGE,
                    };
                    let size =
                        (h / 500.).clamp(0.65, 2.) * (0.6 + 0.82 * mass) * motion.zoom.powf(0.25);
                    let (r, peak) =
                        pixel_filter(size, (60. + 255. * mass) * fade * motion.zoom.sqrt());
                    glow(view, x, y, r * 3.8, color.map(|v| v * 0.1 * peak));
                    glow(view, x, y, r, color.map(|v| v * peak));
                }
            }
        }
    }
}

/// Distance measured in the inclined disk's own radii.
fn distance_from_core(pose: Pose, focus: [f32; 2], delta: [f32; 2], size: [u32; 2]) -> f32 {
    let [x, y]: [f32; 2] = std::array::from_fn(|axis| {
        focus[axis] * size[axis] as f32 - 0.5 + delta[axis] - pose.center[axis]
    });
    let (s, c) = pose.angle.sin_cos();
    ((x * c + y * s).powi(2) + ((y * c - x * s) / pose.flat).powi(2)).sqrt() / pose.radius
}
