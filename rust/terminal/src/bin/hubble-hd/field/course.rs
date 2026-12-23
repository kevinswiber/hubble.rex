//! The camera follows a succession of headings. Objects are anchored at
//! known times, so projecting them never depends on how many ticks we drew.
use crate::{camera::Size, config::FieldOptions, galaxy::Random};
use std::{collections::VecDeque, f64::consts::TAU};

struct Leg {
    start: f64,
    arrives: f64,
    end: f64,
    from: [f64; 2],
    to: [f64; 2],
}

pub(super) struct Course {
    legs: VecDeque<Leg>,
    rng: Random,
}

impl Course {
    pub fn new(seed: u64, opt: &FieldOptions) -> Self {
        let mut rng = Random(seed ^ 0x8d79_e472_c8a6_256d);
        let to = heading(&mut rng, opt.wander * 0.6);
        let end = opt.hold * (0.6 + 0.8 * f64::from(rng.unit()));
        let first = Leg {
            start: 0.,
            arrives: 0.,
            end,
            from: to,
            to,
        };
        Self {
            legs: VecDeque::from([first]),
            rng,
        }
    }

    pub fn advance(&mut self, now: f64, opt: &FieldOptions) {
        // The oldest specks grow for four 26 s doublings. Aim approaching
        // groups at the future heading they will cross, up to 30 s ahead.
        while self.legs.back().unwrap().end < now + 31. {
            let last = self.legs.back().unwrap();
            let from = last.to;
            let start = last.end;
            let mut to = heading(&mut self.rng, opt.wander);
            for _ in 1..8 {
                if opt.wander == 0. || (to[0] - from[0]).hypot(to[1] - from[1]) > 0.3 * opt.wander {
                    break;
                }
                to = heading(&mut self.rng, opt.wander);
            }
            let arrives = start + opt.swing * (0.8 + 0.4 * f64::from(self.rng.unit()));
            let end = arrives + opt.hold * (0.6 + 0.8 * f64::from(self.rng.unit()));
            self.legs.push_back(Leg {
                start,
                arrives,
                end,
                from,
                to,
            });
            self.trim(now);
        }
        self.trim(now);
    }

    fn trim(&mut self, now: f64) {
        while self.legs.len() > 1 && self.legs[0].end < now - 110. {
            self.legs.pop_front();
        }
    }

    pub fn at(&self, t: f64) -> [f64; 2] {
        let i = self.legs.partition_point(|leg| leg.end < t);
        let leg = &self.legs[i.min(self.legs.len() - 1)];
        if t >= leg.arrives {
            return leg.to;
        }
        if t <= leg.start {
            return leg.from;
        }
        let p = (t - leg.start) / (leg.arrives - leg.start);
        let p = p * p * p * (p * (p * 6. - 15.) + 10.);
        std::array::from_fn(|i| leg.from[i] + p * (leg.to[i] - leg.from[i]))
    }

    /// Integrate zoom around the heading halfway through each interval.
    /// Use a fixed step from the anchor and a short last step, so every
    /// existing interval stays put when the clock advances. The exact zoom
    /// ratio also works backwards from a planned close approach.
    pub fn motion(&self, from: f64, to: f64, gain: impl Fn(f64) -> f64) -> Motion {
        let mut offset = [0.; 2];
        let step = (to - from).signum() * 0.125;
        let first = gain(from);
        let mut previous = first;
        let mut t = from;
        for i in 1..=((to - from).abs() * 8.).ceil() as usize {
            let next = from + (to - from).signum() * (step.abs() * i as f64).min((to - from).abs());
            let scale = gain(next);
            let focus = self.at((t + next) * 0.5);
            for axis in 0..2 {
                offset[axis] += (offset[axis] - focus[axis]) * (scale / previous - 1.);
            }
            previous = scale;
            t = next;
        }
        Motion {
            offset: offset.map(|p| p as f32),
            zoom: (previous / first) as f32,
        }
    }

    pub fn layer(&self, from: f64, to: f64, doubling: f64) -> Motion {
        self.motion(from, to, |t| ((t - from) / doubling).exp2())
    }
}

fn heading(rng: &mut Random, wander: f64) -> [f64; 2] {
    let radius = 0.5 * wander * f64::from(rng.unit()).sqrt();
    let (s, c) = (TAU * f64::from(rng.unit())).sin_cos();
    [0.5 + radius * c, 0.5 + radius * s]
}

pub(super) struct Motion {
    offset: [f32; 2],
    pub zoom: f32,
}

impl Motion {
    /// Normalized image coordinates in, pixel centers out.
    pub fn project(&self, p: [f32; 2], size: Size) -> [f32; 2] {
        std::array::from_fn(|i| (p[i] * self.zoom + self.offset[i]) * size[i] as f32 - 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_zoom_and_aiming_backwards() {
        let opts = FieldOptions {
            wander: 0.,
            ..FieldOptions::default()
        };
        let mut c = Course::new(4, &opts);
        c.advance(95., &opts);
        assert_eq!(c.at(92.), [0.5, 0.5]);
        let front = c.layer(3., 9., 6.);
        let back = c.layer(9., 3., 6.);
        assert_eq!(front.project([0.25, 0.625], [200, 100]), [-0.5, 74.5]);
        assert_eq!(back.project([0., 0.75], [200, 100]), [49.5, 62.]);
    }

    #[test]
    fn skipping_ticks_does_not_change_the_course_or_keep_old_legs() {
        let opts = FieldOptions {
            hold: 1.,
            swing: 1.,
            ..FieldOptions::default()
        };
        let mut a = Course::new(3, &opts);
        let mut b = Course::new(3, &opts);
        for i in 0..=1000 {
            a.advance(i as f64, &opts)
        }
        b.advance(1000., &opts);
        assert!(a.legs.len() < 110);
        for leg in &b.legs {
            for t in [leg.start, leg.arrives, leg.end] {
                assert_eq!(a.at(t), b.at(t));
                let left = a.at(t - 1e-4);
                let right = a.at(t + 1e-4);
                for i in 0..2 {
                    assert!((left[i] - right[i]).abs() < 1e-8);
                }
            }
        }
        assert_ne!(a.at(1000.), a.at(1003.));
        let m = a.layer(983., 1000., 11.);
        let back = a.layer(1000., 983., 11.);
        let [x, y] = m.project([0.55, 0.78], [1000, 600]);
        let [x, y] = back.project([(x + 0.5) / 1000., (y + 0.5) / 600.], [1000, 600]);
        assert!((x - 549.5).abs() < 0.005 && (y - 467.5).abs() < 0.005);
    }
}
