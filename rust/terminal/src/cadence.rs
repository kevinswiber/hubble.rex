//! Optional producer feedback. Keep sampling the input clock at full rate
//! while reducing the number of frames a saver paints and sends.
use std::time::Duration;

/// A two-rate controller for complete frames. The supplied period is the
/// user's fastest allowed frame period. It cannot observe client presentation.
pub struct Cadence {
    period: Duration,
    last_slot: Option<u128>,
    half: bool,
    streak: u8,
    window: Window,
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
            streak: 0,
            window: Window::default(),
        }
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
        let w = &mut self.window;
        let start = *w.start.get_or_insert(elapsed);
        w.samples += 1;
        w.late += u32::from(work.is_none_or(|d| d >= self.period));
        w.spare += u32::from(work.is_some_and(|d| d <= self.period * 3 / 4));
        if w.samples < 3 || elapsed.saturating_sub(start) < Duration::from_millis(500) {
            return false;
        }
        // Drop after two windows with at least 25% missed deadlines.
        // Recover after eight with at least 90% of samples comfortably in budget.
        let (qualifies, required) = if self.half {
            (w.spare * 10 >= w.samples * 9, 8)
        } else {
            (w.late * 4 >= w.samples, 2)
        };
        self.window = Window::default();
        self.streak = if qualifies { self.streak + 1 } else { 0 };
        if self.streak < required {
            return false;
        }
        self.half = !self.half;
        self.streak = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(16);
    const FAST: Option<Duration> = Some(Duration::from_millis(9));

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
