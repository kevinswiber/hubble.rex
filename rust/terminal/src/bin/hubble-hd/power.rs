use std::time::{Duration, Instant};

const CAP: u32 = 30;
const CHECK: Duration = Duration::from_secs(2);

pub struct Power {
    configured: u32,
    pub fps: u32,
    next: Option<Instant>,
}

impl Power {
    pub fn new(enabled: bool, configured: u32) -> Self {
        Self {
            configured,
            fps: configured,
            next: (enabled && configured > CAP).then(Instant::now),
        }
    }

    // Sample only on active ticks. Unknown readings retain the last decision.
    pub fn poll(&mut self) -> bool {
        self.update(Instant::now(), saver_terminal::on_battery)
    }

    fn update(&mut self, now: Instant, read: impl FnOnce() -> Option<bool>) -> bool {
        if self.next.is_none_or(|t| now < t) {
            return false;
        }
        self.next = Some(now + CHECK);
        let fps = match read() {
            Some(true) => CAP,
            Some(false) => self.configured,
            None => return false,
        };
        let changed = self.fps != fps;
        self.fps = fps;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_or_low_rates_never_query_the_host() {
        for (enabled, fps) in [(false, 60), (true, 30), (true, 24)] {
            let mut power = Power::new(enabled, fps);
            assert!(!power.update(Instant::now(), || panic!()));
            assert_eq!(power.fps, fps);
        }
    }

    #[test]
    fn transitions_keep_last_known_rate_and_restore_exact_limit() {
        let mut power = Power::new(true, 47);
        let now = Instant::now();
        assert!(power.update(now, || Some(true)));
        assert!(!power.update(now + CHECK / 2, || panic!()));
        assert!(!power.update(now + CHECK, || None));
        assert_eq!(power.fps, 30);
        assert!(!power.update(now + 2 * CHECK, || Some(true)));
        assert!(power.update(now + 3 * CHECK, || Some(false)));
        assert_eq!(power.fps, 47);
    }
}
