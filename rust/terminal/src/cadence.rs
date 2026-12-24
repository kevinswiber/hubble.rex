//! Optional producer feedback. Keep sampling the input clock at full rate
//! while reducing the cost of a frame or how often the saver sends one.
use std::time::Duration;

/// A two-rate controller for complete frames. The supplied period is the
/// user's fastest allowed frame period. It cannot observe client presentation.
pub struct Cadence {
    period: Duration,
    last_slot: Option<u128>,
    half: bool,
    relief: Option<Relief>,
    streak: i8,
    window: Window,
}

struct Relief {
    fade: Duration,
    since: Option<Duration>,
    active: bool,
}

/// A change in the requested workload. A lighter frame keeps its deadline.
#[derive(Debug, PartialEq, Eq)]
pub enum Adjustment {
    None,
    Work,
    Rate,
}

#[derive(Default)]
struct Window {
    start: Option<Duration>,
    samples: u32,
    late: u32,
    spare: u32,
}

impl Cadence {
    /// Use the nonzero period of the application's input clock.
    pub fn new(period: Duration) -> Self {
        assert!(!period.is_zero());
        Self {
            period,
            last_slot: None,
            half: false,
            relief: None,
            streak: 0,
            window: Window::default(),
        }
    }

    /// First ask the saver to reduce work per frame. Give the transition
    /// time to finish before collecting evidence for the next decision.
    pub fn with_lighter_frames(mut self, fade: Duration) -> Self {
        assert!(!fade.is_zero());
        self.relief = Some(Relief {
            fade,
            since: None,
            active: false,
        });
        self
    }

    /// Fraction of the optional work to omit, from zero to one. Use the
    /// input clock so the transition is independent of animation speed.
    pub fn reduction(&self, elapsed: Duration) -> f32 {
        let Some(r) = &self.relief else { return 0. };
        let Some(start) = r.since else { return 0. };
        let t = elapsed
            .saturating_sub(start)
            .div_duration_f32(r.fade)
            .min(1.);
        let fade = t * t * (3. - 2. * t);
        if r.active { fade } else { 1. - fade }
    }

    /// Discard pressure samples from the previous base rate. Keep any
    /// existing relief and its fade until feedback supports recovery.
    pub fn set_period(&mut self, period: Duration) {
        assert!(!period.is_zero());
        self.period = period;
        self.reset_samples();
    }

    /// Start fresh after a resize. Permit an immediate paint at the new size
    /// without raising the rate until the machine has demonstrated headroom.
    pub fn reset_samples(&mut self) {
        self.last_slot = None;
        self.streak = 0;
        self.window = Window::default();
    }

    /// Time between frame targets at the current rate. If another constraint
    /// also sets a deadline, use the later of that deadline and the last
    /// target plus this interval. In that case, don't also gate on [Self::due].
    pub fn interval(&self) -> Duration {
        if self.half {
            self.period * 2
        } else {
            self.period
        }
    }

    /// Ask once per tick, using the same elapsed clock as the animation.
    pub fn due(&mut self, elapsed: Duration) -> bool {
        let slot = elapsed.as_nanos() / self.period.as_nanos();
        if self.half && self.last_slot.is_some_and(|last| slot < last + 2) {
            return false;
        }
        self.last_slot = Some(slot);
        true
    }

    /// Report the longer of two overlapping stages or None when a required
    /// frame or reader is late. Omit intentional pacing waits. Returns true
    /// exactly once for each rate change.
    pub fn observe(&mut self, elapsed: Duration, work: Option<Duration>) -> bool {
        self.observe_budgeted(elapsed, work, Duration::ZERO) == Adjustment::Rate
    }

    /// Charge is the upload time at a user-supplied byte rate. It may
    /// justify lighter frames, but the pacer already limits those uploads.
    /// Never halve the rate on a voluntary byte charge alone.
    pub fn observe_budgeted(
        &mut self,
        elapsed: Duration,
        work: Option<Duration>,
        charge: Duration,
    ) -> Adjustment {
        if let Some(r) = &self.relief
            && r.since.is_some_and(|t| elapsed.saturating_sub(t) < r.fade)
        {
            return Adjustment::None;
        }
        let can_lighten = self.relief.as_ref().is_some_and(|r| !r.active);
        let can_restore = self.relief.as_ref().is_some_and(|r| r.active) && !self.half;
        let w = &mut self.window;
        let start = *w.start.get_or_insert(elapsed);
        w.samples += 1;
        w.late += u32::from(
            work.is_none_or(|d| d >= self.period) || (can_lighten && charge > self.period),
        );
        // Restoring detail makes each frame more expensive. Require extra
        // headroom in both stages to avoid cycling around the byte limit.
        let spare = if can_restore {
            self.period * 3 / 5
        } else {
            self.period * 3 / 4
        };
        w.spare += u32::from(work.is_some_and(|d| d <= spare) && (!can_restore || charge <= spare));
        if w.samples < 3 || elapsed.saturating_sub(start) < Duration::from_millis(500) {
            return Adjustment::None;
        }
        // Drop after two windows with at least 25% missed deadlines.
        // Recover after eight with at least 90% of samples comfortably in budget.
        self.streak = if !self.half && w.late * 4 >= w.samples {
            self.streak.max(0) + 1
        } else if (self.half || can_restore) && w.spare * 10 >= w.samples * 9 {
            self.streak.min(0) - 1
        } else {
            0
        };
        self.window = Window::default();
        let reduce = self.streak == 2;
        if !reduce && self.streak != -8 {
            return Adjustment::None;
        }
        self.streak = 0;
        if let Some(r) = &mut self.relief
            && (can_lighten && reduce || can_restore && !reduce)
        {
            r.active = reduce;
            r.since = Some(elapsed);
            return Adjustment::Work;
        }
        self.half = reduce;
        Adjustment::Rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(16);
    const FAST: Option<Duration> = Some(Duration::from_millis(9));

    #[test]
    fn a_new_base_rate_preserves_relief_without_reusing_old_slots() {
        let mut c = Cadence::new(TICK).with_lighter_frames(Duration::from_secs(1));
        c.half = true;
        let relief = c.relief.as_mut().unwrap();
        relief.active = true;
        relief.since = Some(Duration::ZERO);
        let now = Duration::from_millis(500);
        assert!(c.due(now));
        let fade = c.reduction(now);
        c.set_period(TICK * 2);
        assert_eq!(c.reduction(now), fade);
        assert_eq!(c.interval(), TICK * 4);
        assert!(c.due(now + TICK * 2));
        assert!(!c.due(now + TICK * 4));
        assert!(c.due(now + TICK * 6));
    }

    fn window(
        c: &mut Cadence,
        start_ms: u64,
        work: Option<Duration>,
        charge_ms: u64,
    ) -> Adjustment {
        let sample = |c: &mut Cadence, offset| {
            c.observe_budgeted(
                Duration::from_millis(start_ms + offset),
                work,
                Duration::from_millis(charge_ms),
            )
        };
        assert_eq!(sample(c, 0), Adjustment::None);
        assert_eq!(sample(c, 250), Adjustment::None);
        sample(c, 500)
    }

    #[test]
    fn reduce_work_then_rate_and_restore_in_reverse_order() {
        let mut c = Cadence::new(TICK).with_lighter_frames(Duration::from_secs(1));
        let ms = Duration::from_millis;
        assert_eq!(window(&mut c, 0, None, 0), Adjustment::None);
        c.reset_samples();
        assert_eq!(window(&mut c, 600, None, 0), Adjustment::None);
        assert_eq!(window(&mut c, 1200, None, 0), Adjustment::Work);
        assert_eq!(c.interval(), TICK);
        assert_eq!(c.reduction(ms(1700)), 0.);
        assert_eq!(c.reduction(ms(2200)), 0.5);
        assert_eq!(c.reduction(ms(2700)), 1.);
        assert_eq!(window(&mut c, 1800, None, 0), Adjustment::None);
        assert_eq!(window(&mut c, 2700, Some(TICK), 0), Adjustment::None);
        assert_eq!(window(&mut c, 3300, Some(TICK), 0), Adjustment::Rate);
        assert_eq!(c.interval(), TICK * 2);
        c.reset_samples();
        assert_eq!(c.reduction(ms(3950)), 1.);
        for i in 0..16 {
            let expected = match i {
                7 => Adjustment::Rate,
                15 => Adjustment::Work,
                _ => Adjustment::None,
            };
            assert_eq!(window(&mut c, 4000 + 600 * i, FAST, 0), expected);
            assert_eq!(c.interval(), if i < 7 { TICK * 2 } else { TICK });
        }
        assert_eq!(c.reduction(ms(13500)), 1.);
        assert_eq!(c.reduction(ms(14000)), 0.5);
        assert_eq!(c.reduction(ms(14500)), 0.);
    }

    #[test]
    fn costly_uploads_justify_lighter_frames_without_reducing_rate_twice() {
        let mut c = Cadence::new(TICK).with_lighter_frames(Duration::from_secs(1));
        let mut rate_only = Cadence::new(TICK);
        for i in 0..32 {
            // A charge of 11 ms fits, but leaves too little room to
            // restore the original density. Only the last eight qualify.
            let charge = match i {
                0..16 => 30,
                16..24 => 11,
                _ => 9,
            };
            let change = window(&mut c, i * 600, FAST, charge);
            assert_eq!(
                change,
                if i == 1 || i == 31 {
                    Adjustment::Work
                } else {
                    Adjustment::None
                }
            );
            assert_eq!(
                window(&mut rate_only, i * 600, FAST, charge),
                Adjustment::None
            );
            assert_eq!(c.interval(), TICK);
        }
    }

    #[test]
    fn drop_after_persistent_pressure_and_recover_more_slowly() {
        let mut cadence = Cadence::new(TICK);
        let mut changes = Vec::new();
        let mut sent = Vec::new();
        assert_eq!(cadence.interval(), TICK);
        for i in 0..600 {
            let now = TICK * i;
            if !cadence.due(now) {
                continue;
            }
            sent.push(i);
            let cost = if i < 120 { Some(TICK * 2) } else { FAST };
            if cadence.observe(now, cost) {
                changes.push(i);
                assert_eq!(cadence.interval(), if i < 120 { TICK * 2 } else { TICK });
            }
        }
        assert_eq!(changes.len(), 2);
        assert!((63..=70).contains(&changes[0]));
        assert!(changes[1] >= 120 + 250);
        assert!(sent.windows(2).all(|p| {
            let half = (changes[0]..changes[1]).contains(&p[0]);
            p[1] - p[0] == if half { 2 } else { 1 }
        }));
    }

    #[test]
    fn ignore_isolated_stalls_and_clear_evidence_on_resize() {
        let mut cadence = Cadence::new(TICK);
        for i in 0..200 {
            let now = TICK * i;
            assert!(cadence.due(now));
            assert!(!cadence.observe(now, if i % 10 == 0 { None } else { FAST }));
        }
        for i in 200..238 {
            assert!(!cadence.observe(TICK * i, None));
        }
        cadence.reset_samples();
        for i in 238..276 {
            assert!(!cadence.observe(TICK * i, None));
        }
        for i in 276..320 {
            cadence.observe(TICK * i, None);
        }
        assert!(cadence.half);
        cadence.reset_samples();
        assert!(cadence.due(TICK * 320));
        assert!(!cadence.due(TICK * 321));
        assert!(cadence.due(TICK * 800));
        assert!(!cadence.due(TICK * 801));
    }

    #[test]
    fn a_window_without_headroom_restarts_recovery() {
        let tick = Duration::from_secs_f64(1. / 60.);
        let mut cadence = Cadence::new(tick);
        cadence.half = true;
        // At 30 Hz, 16 samples span half a second. One 13 ms sample leaves
        // 15/16 comfortably in budget. Two leave 14/16, below the 90% rule.
        for window in 0..16 {
            for sample in 0..16 {
                let elapsed = tick * (2 * (window * 16 + sample));
                assert!(cadence.due(elapsed));
                let work = if sample == 0 || (window == 7 && sample == 1) {
                    Some(Duration::from_millis(13))
                } else {
                    FAST
                };
                assert_eq!(cadence.observe(elapsed, work), window == 15 && sample == 15);
            }
        }
        assert!(!cadence.half);
    }
}
