//! Plan each encounter once. Adding gas, companions or a supernova cannot
//! change the course or the kinds of galaxy in a later group.
use super::{
    Course, Sky, light,
    sky::{Color, GOLD, WHITE},
    stream,
};
use crate::{
    camera::{NEAR_SECONDS, Size},
    catalog::{History, Kind},
    config::FieldOptions,
    galaxy::{Random, smooth},
    pass::{self, EXIT},
    raster::{Mipmaps, Raster},
    scene::Pose,
};
use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
};

const LOOKAHEAD: f64 = 30.;
pub(super) const FADE_IN: f64 = 29.;
const NOVA_LIFETIME: f64 = 14.;

pub(super) struct Journey {
    pub groups: VecDeque<Group>,
    next: f64,
    direction: f32,
    history: History,
    rng: Random,
    novae: Random,
    next_nova: f64,
}

pub(super) struct Group {
    pub entry: f64,
    pub members: Vec<Hero>,
}

pub(super) struct Hero {
    pub seed: u64,
    pub kind: Kind,
    offset: [f32; 2],
    pub ratio: f32,
    angle: f32,
    flat: f32,
    phase: f32,
    speed: f32,
    color: Color,
    nova: Option<Nova>,
    pub preview: Option<Mipmaps>,
    pub portrait: Option<Portrait>,
}

pub(super) struct Portrait {
    pub image: Mipmaps,
    pub since: f64,
}

struct Nova {
    birth: f64,
    spot: [f32; 2],
}

impl Journey {
    pub fn new(seed: u64, opt: &FieldOptions) -> Self {
        let mut rng = Random(stream(seed, 0x1594));
        let mut novae = Random(stream(seed, 0xfba1));
        Self {
            groups: VecDeque::new(),
            next: NEAR_SECONDS * (f64::from(opt.enter) / 0.17).log2(),
            direction: rng.unit() * TAU,
            history: History::default(),
            rng,
            next_nova: if opt.novae > 0. {
                (8. + 30. * f64::from(novae.unit())) * opt.speed / opt.novae
            } else {
                f64::INFINITY
            },
            novae,
        }
    }

    pub fn advance(&mut self, now: f64, opt: &FieldOptions) {
        while self.next <= now + LOOKAHEAD {
            let entry = self.next;
            // Process earlier events before another group can become a
            // candidate, including when we skipped several whole encounters.
            self.events(entry - LOOKAHEAD, opt);
            let r = &mut self.rng;
            let count = 1 + (r.unit().min(r.unit()) * opt.group as f32) as usize;
            let distance = opt.pass_near + (opt.pass_far - opt.pass_near) * r.unit().powi(2);
            self.direction = (self.direction + 2. + 0.8 * r.unit()) % TAU;
            let (s, c) = self.direction.sin_cos();
            let center = [c * distance, s * distance];
            let mut members = Vec::with_capacity(count);
            for i in 0..count {
                let (ratio, offset) = if i == 0 {
                    (1., center)
                } else {
                    let (s, c) = (TAU * r.unit()).sin_cos();
                    let d = 2. + 2.5 * r.unit();
                    (
                        0.45 + 0.75 * r.unit(),
                        [center[0] + d * c, center[1] + d * s],
                    )
                };
                let kind = opt.only.pick(r, &mut self.history);
                r.unit();
                members.push(Hero::new(kind, stream(r.0, 0x42), ratio, offset));
            }
            self.next += NEAR_SECONDS
                * 2.1
                * opt.space
                * (0.55 + 0.9 * f64::from(r.unit()))
                * (0.7 + 0.3 * count as f64);
            self.groups.push_back(Group { entry, members });
        }
        self.events(now, opt);
    }

    fn events(&mut self, now: f64, opt: &FieldOptions) {
        // A nova lives for 14 wall seconds. At low camera speeds another
        // star can light up in the same disk later in the encounter.
        while self.next_nova <= now {
            let mut choice = None;
            let mut earliest = f64::INFINITY;
            for group in &mut self.groups {
                for member in &mut group.members {
                    let radius = f64::from(opt.enter * member.ratio);
                    let start = group.entry + NEAR_SECONDS * (0.05 / radius).log2();
                    let mut end = group.entry + NEAR_SECONDS * (0.36 / radius).log2();
                    if opt.through > 0. {
                        end = end.min(group.entry);
                    }
                    let mut birth = self.next_nova.max(start);
                    if let Some(last) = &member.nova {
                        birth = birth.max(last.birth + NOVA_LIFETIME * opt.speed);
                    }
                    if birth < end && birth <= now && birth < earliest {
                        earliest = birth;
                        choice = Some(member);
                    }
                }
            }
            let Some(host) = choice else { break };
            let d = 0.22 + 0.4 * self.novae.unit();
            let (s, c) = (self.novae.unit() * TAU).sin_cos();
            host.nova = Some(Nova {
                birth: earliest,
                spot: [d * c, d * s],
            });
            self.next_nova =
                earliest + (35. + 50. * f64::from(self.novae.unit())) * opt.speed / opt.novae;
        }

        // Group members have different radii. Retain their event history,
        // but return each portrait slot as soon as its fade is complete.
        // Even the largest member (0.8 * 1.2) needs more than the two
        // seconds after entry during which request() can start a job.
        if opt.through == 0. {
            for group in &mut self.groups {
                if group.entry >= now {
                    break;
                }
                let radius = opt.enter * ((now - group.entry) / NEAR_SECONDS).exp2() as f32;
                for hero in &mut group.members {
                    if radius * hero.ratio >= FADE_END {
                        hero.portrait = None;
                    }
                }
            }
        }

        // Without passage even the smallest member has faded by 25
        // camera seconds after the earliest permitted entry.
        let lifetime = if opt.through > 0. { EXIT } else { 25. };
        while self
            .groups
            .front()
            .is_some_and(|g| g.entry + lifetime <= now)
        {
            self.groups.pop_front();
        }
    }
}

const FADE_END: f32 = 1.45;

impl Group {
    pub fn position(
        &self,
        course: &Course,
        size: Size,
        now: f64,
        opt: &FieldOptions,
    ) -> ([f32; 2], f32) {
        let motion = course.motion(self.entry, now, |at| {
            let t = at - self.entry;
            if t > 0. && opt.through > 0. {
                f64::from(pass::growth(t, NEAR_SECONDS, 1.))
            } else {
                (t / NEAR_SECONDS).exp2()
            }
        });
        let center = motion.project(course.at(self.entry).map(|c| c as f32), size);
        (center, opt.enter * size[1] as f32 * motion.zoom)
    }

    pub fn draw(
        &self,
        sky: &Sky,
        view: &mut Raster<3>,
        course: &Course,
        now: f64,
        opt: &FieldOptions,
    ) {
        let t = now - self.entry;
        let (center, radius) = self.position(course, view.size, now, opt);
        let h = view.size[1] as f32;
        let born = smooth(-FADE_IN as f32, -24., t as f32);
        if born == 0. {
            return;
        }
        for hero in self.members.iter().rev() {
            let pose = hero.pose(center, radius, t, opt);
            let visible = if opt.through > 0. {
                smooth(0.1, 0.5, (opt.enter * h) / radius)
            } else {
                (1. - ((pose.radius / h - 0.5) / (FADE_END - 0.5)).clamp(0., 1.)).powf(1.6)
            };
            if visible == 0. {
                continue;
            }
            let opacity = born * visible;
            hero.companions(view, sky, pose, opt.companions, opacity);
            hero.draw(view, sky, pose, opacity, now, opt.speed);
        }
    }
}

impl Hero {
    fn new(kind: Kind, seed: u64, ratio: f32, offset: [f32; 2]) -> Self {
        let mut rng = Random(stream(seed, 0x36e));
        let tilt = kind.tilt() + (1. - kind.tilt()) * rng.unit();
        Self {
            seed,
            kind,
            offset,
            ratio,
            angle: rng.unit() * PI,
            flat: if rng.unit() < 0.5 { -tilt } else { tilt },
            phase: if kind.tilt() < 1. {
                rng.unit() * TAU
            } else {
                0.
            },
            speed: (1.2 + rng.unit()).to_radians() * kind.spin(),
            color: if rng.unit() < 0.12 { GOLD } else { WHITE },
            nova: None,
            preview: None,
            portrait: None,
        }
    }

    fn spin(&self, t: f64, opt: &FieldOptions) -> f32 {
        if self.speed == 0. || opt.turn == 0. {
            return self.phase;
        }
        // Integrate the smooth rise and fall in angular speed as the
        // projected radius crosses turn_at and the approach threshold.
        let start = opt.turn_at;
        let stop = if opt.through > 0. { opt.enter } else { 1.2 };
        let entry = opt.enter * self.ratio;
        let from = (NEAR_SECONDS as f32 * (start / entry).log2()).max(-(LOOKAHEAD as f32));
        let end = (NEAR_SECONDS as f32 * (0.92 * stop / entry).log2()).min(t as f32);
        let end = if opt.through > 0. { end.min(0.) } else { end };
        if from >= end {
            return self.phase;
        }
        let dt = (end - from) / 32.;
        let mut elapsed = 0.;
        for i in 0..32 {
            let extent = entry * ((from + dt * (i as f32 + 0.5)) / NEAR_SECONDS as f32).exp2();
            elapsed += dt
                * smooth(start, 3. * start, extent)
                * (1. - smooth(0.6 * stop, 0.92 * stop, extent));
        }
        self.phase + self.speed * opt.turn * elapsed / opt.speed as f32
    }

    pub fn pose(&self, center: [f32; 2], radius: f32, t: f64, opt: &FieldOptions) -> Pose {
        Pose {
            center: std::array::from_fn(|i| center[i] + self.offset[i] * radius),
            radius: radius * self.ratio,
            flat: self.flat,
            angle: self.angle,
            spin: self.spin(t, opt),
        }
    }

    fn companions(&self, view: &mut Raster<3>, sky: &Sky, pose: Pose, setting: f32, opacity: f32) {
        let mut rng = Random(stream(self.seed, 0xadc3));
        for _ in 0..(rng.unit() * 3. * setting).round() as usize {
            let (s, c) = (TAU * rng.unit()).sin_cos();
            let d = pose.radius * (1.15 + 1.7 * rng.unit());
            let (kind, color) = if rng.unit() < 0.55 {
                (Kind::Irregular, WHITE)
            } else {
                (Kind::Giant, GOLD)
            };
            let other = Pose {
                center: [pose.center[0] + c * d, pose.center[1] + s * d],
                radius: pose.radius * (0.035 + 0.065 * rng.unit()),
                flat: 0.6 + 0.4 * rng.unit(),
                angle: rng.unit() * PI,
                spin: rng.unit() * TAU,
            };
            sky.small(
                view,
                other,
                kind,
                color,
                opacity * (0.45 + 0.4 * rng.unit()),
            );
        }
    }

    fn draw(
        &self,
        view: &mut Raster<3>,
        sky: &Sky,
        pose: Pose,
        opacity: f32,
        now: f64,
        speed: f64,
    ) {
        let preview = self
            .preview
            .as_ref()
            .unwrap_or_else(|| sky.preview(self.kind));
        let mut mix = 0.;
        if let Some(portrait) = &self.portrait {
            mix = smooth(0., 1.2, (now - portrait.since) as f32);
            light(view, pose, &portrait.image, self.color, opacity * mix);
        }
        light(view, pose, preview, self.color, opacity * (1. - mix));
        // A spheroidal bulge stays rounder than the inclined disk.
        if (self.kind.spiral() || self.kind == Kind::Lenticular) && pose.flat.abs() < 0.9 {
            let core = Pose {
                radius: pose.radius * 0.43,
                flat: (0.5 + 0.5 * pose.flat * pose.flat).sqrt(),
                spin: 0.,
                ..pose
            };
            light(
                view,
                core,
                &sky.ball,
                GOLD,
                opacity * 0.6 * (1. - pose.flat.abs()),
            );
        }
        if let Some(nova) = &self.nova {
            let age = ((now - nova.birth) / speed) as f32;
            if (0.0..NOVA_LIFETIME as f32).contains(&age) {
                let brightness = smooth(0., 0.7, age) * (-(age - 0.7).max(0.) / 3.2).exp();
                let flash = Pose {
                    center: pose.point(nova.spot),
                    radius: view.size[1] as f32 * 0.045,
                    angle: 0.21,
                    spin: 0.,
                    flat: 1.,
                };
                light(view, flash, &sky.nova, WHITE, 1.5 * opacity * brightness);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_past_a_group_preserves_the_following_encounters() {
        let opt = FieldOptions::default();
        let mut a = Journey::new(3, &opt);
        let mut b = Journey::new(3, &opt);
        for i in 0..=600 {
            a.advance(i as f64, &opt);
            assert!(a.groups.len() < 9);
        }
        b.advance(600., &opt);
        let keys = |j: &Journey| {
            j.groups
                .iter()
                .flat_map(|g| {
                    g.members
                        .iter()
                        .map(|m| (m.seed, m.kind, m.angle, m.nova.as_ref().map(|n| n.birth)))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&a), keys(&b));
        let changed = FieldOptions {
            novae: 0.,
            companions: 0.,
            through: 0.,
            ..opt
        };
        let mut other = Journey::new(3, &changed);
        other.advance(600., &changed);
        assert!(
            other
                .groups
                .iter()
                .flat_map(|g| &g.members)
                .all(|m| m.nova.is_none())
        );
        assert_eq!(
            other.groups.back().unwrap().members[0].seed,
            b.groups.back().unwrap().members[0].seed
        );
    }

    #[test]
    fn a_slow_close_pass_keeps_a_wall_clock_for_spin_and_novae() {
        let opt = FieldOptions {
            only: crate::catalog::Selection::parse("grand").unwrap(),
            group: 1,
            speed: 0.05,
            space: 10.,
            novae: 600.,
            ..FieldOptions::default()
        };
        let mut j = Journey::new(3, &opt);
        let initial = j.next_nova;
        assert!((0.013..0.064).contains(&(initial / opt.speed)));
        let next = initial + NOVA_LIFETIME * opt.speed;
        j.advance(next - 0.001, &opt);
        let hero = &j.groups[0].members[0];
        assert_eq!(hero.nova.as_ref().unwrap().birth, initial);
        let regular = FieldOptions { speed: 1., ..opt };
        let delta = |opts| hero.spin(-7., opts) - hero.spin(-8., opts);
        assert!(delta(&opt) > 0.);
        assert!((delta(&opt) * opt.speed as f32 - delta(&regular)).abs() < 1e-5);
        j.advance(next + 0.001, &opt);
        assert_eq!(j.groups[0].members[0].nova.as_ref().unwrap().birth, next);
    }

    #[test]
    fn disabling_passage_keeps_the_disk_eligible_beyond_entry() {
        let opt = FieldOptions {
            through: 0.,
            enter: 0.2,
            group: 1,
            space: 10.,
            ..FieldOptions::default()
        };
        let mut j = Journey::new(3, &opt);
        j.next_nova = 4.;
        j.advance(5., &opt);
        assert!(j.groups[0].entry < 4.);
        assert_eq!(j.groups[0].members[0].nova.as_ref().unwrap().birth, 4.);
    }

    #[test]
    fn fixed_pass_distance_and_stopped_spin() {
        let opt = FieldOptions {
            group: 1,
            pass_near: 0.55,
            pass_far: 0.55,
            ..FieldOptions::default()
        };
        let mut j = Journey::new(83, &opt);
        j.advance(0., &opt);
        let hero = &j.groups[0].members[0];
        let pose = hero.pose([120., 55.], 100., 0., &opt);
        assert!((55. - (pose.center[0] - 120.).hypot(pose.center[1] - 55.)).abs() < 0.001);
        assert_eq!(pose.spin, hero.spin(3., &opt));
        let fixed = FieldOptions { turn: 0., ..opt };
        assert_eq!(hero.spin(-4., &fixed), hero.phase);
    }
}
