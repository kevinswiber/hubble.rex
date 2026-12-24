//! A terminal and a clock for command screensavers. The application owns the
//! scene and all image IDs. Only the foreground thread writes to the terminal.
mod cadence;
mod power;
pub use power::on_battery;
#[cfg(windows)]
mod console;
pub use cadence::{Adjustment, Cadence};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, MouseEventKind},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub cells: [u16; 2],
    pub pixels: [u32; 2],
}

impl Screen {
    fn current() -> io::Result<Self> {
        let (cols, rows) = terminal::size()?;
        let cells = [cols.max(1), rows.max(1)];
        // Some PTYs report only rows and columns. Windows also needs this fallback.
        let pixels = match terminal::window_size() {
            Ok(s) if s.width > 0 && s.height > 0 => [s.width.into(), s.height.into()],
            _ => [u32::from(cells[0]) * 8, u32::from(cells[1]) * 16],
        };
        Ok(Self { cells, pixels })
    }
}

/// A device attributes reply delimits the response even on a text terminal.
/// Complete one exchange before issuing a second query with the same ID.
#[cfg(unix)]
fn ask(out: &mut impl Write, command: &[u8], replies: &[&[u8]]) -> io::Result<bool> {
    use rustix::event::{PollFd, PollFlags, poll};
    use std::io::Read;

    let mut input = io::stdin().lock();
    out.write_all(command)?;
    out.write_all(b"\x1b[c")?;
    out.flush()?;
    let deadline = Instant::now() + Duration::from_millis(750);
    let mut data = [0; 1024];
    let mut n = 0;
    while n < data.len() && Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        let timeout = rustix::event::Timespec::try_from(left).unwrap();
        let mut fds = [PollFd::new(&input, PollFlags::IN)];
        if poll(&mut fds, Some(&timeout))? == 0 {
            break;
        }
        let read = input.read(&mut data[n..])?;
        if read == 0 {
            break;
        }
        n += read;
        if data[..n].windows(3).any(|v| v == b"\x1b[?") && data[n - 1] == b'c' {
            break;
        }
    }
    Ok(replies
        .iter()
        .any(|r| data[..n].windows(r.len()).any(|s| s == *r)))
}

/// Probe edits on an unplaced, one-pixel image before reading input events.
/// Some terminals support placement but ignore edits. Fail back to whole
/// images unless the edit itself received a positive response.
#[cfg(unix)]
pub fn frame_edits(out: &mut impl Write) -> io::Result<bool> {
    let ok = b"\x1b_Gi=1;OK\x1b\\";
    let stored = ask(out, b"\x1b_Ga=t,i=1,s=1,v=1,f=32;AAAAAA==\x1b\\", &[ok])?;
    let result = if stored {
        ask(
            out,
            b"\x1b_Ga=f,i=1,r=1,X=1,s=1,v=1,f=32;AAAA/w==\x1b\\",
            &[ok, b"\x1b_Gi=1,r=1;OK\x1b\\"],
        )
    } else {
        Ok(false)
    };
    out.write_all(b"\x1b_Ga=d,d=I,i=1,q=2\x1b\\")?;
    out.flush()?;
    result
}

#[cfg(not(unix))]
pub fn frame_edits(_out: &mut impl Write) -> io::Result<bool> {
    Ok(false)
}

/// Ask about PNG separately from the initial raw RGB check. A query
/// carries a complete one-pixel PNG without installing an image.
#[cfg(unix)]
pub fn png_supported(out: &mut impl Write) -> io::Result<bool> {
    let query = concat!(
        "\x1b_Gi=32,a=q,t=d,f=100;",
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNkYGAAAAAIAAI76MGHAAAAAElFTkSuQmCC",
        "\x1b\\"
    );
    ask(out, query.as_bytes(), &[b"\x1b_Gi=32;OK\x1b\\"])
}

#[cfg(not(unix))]
pub fn png_supported(_out: &mut impl Write) -> io::Result<bool> {
    Ok(false)
}

/// Ask about an 8-bit indexed PNG with a one-entry black palette. A
/// truecolor PNG query can succeed even with a more limited decoder.
#[cfg(unix)]
pub fn indexed_png_supported(out: &mut impl Write) -> io::Result<bool> {
    let query = concat!(
        "\x1b_Gi=32,a=q,t=d,f=100;",
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAMAAAAoyzS7AAAAA1BMVEUAAACnej3a",
        "AAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==",
        "\x1b\\"
    );
    ask(out, query.as_bytes(), &[b"\x1b_Gi=32;OK\x1b\\"])
}

#[cfg(not(unix))]
pub fn indexed_png_supported(_out: &mut impl Write) -> io::Result<bool> {
    Ok(false)
}

/// Check that a reader in this process's shared memory namespace accepts
/// a raw RGB transfer and removes its name before replying. A missing local
/// facility also means unsupported. Terminal I/O failures still propagate.
pub fn shared_supported(out: &mut impl Write) -> io::Result<bool> {
    probe_shared(out, kitty_graphics::shared::Prepared::query)
}

/// Check the exact same handoff with a zlib stream in the shared object.
pub fn shared_zlib_supported(out: &mut impl Write) -> io::Result<bool> {
    probe_shared(out, kitty_graphics::shared::Prepared::query_zlib)
}

/// An inline PNG or a raw shared pixel alone cannot confirm this path.
pub fn shared_indexed_png_supported(out: &mut impl Write) -> io::Result<bool> {
    probe_shared(out, kitty_graphics::shared::Prepared::query_indexed_png)
}

#[cfg(unix)]
fn probe_shared(
    out: &mut impl Write,
    query: fn(&mut Vec<u8>, u32) -> io::Result<kitty_graphics::shared::Prepared>,
) -> io::Result<bool> {
    if !kitty_graphics::shared::AVAILABLE {
        return Ok(false);
    }
    let mut command = Vec::new();
    let Ok(mut lease) = query(&mut command, 33).and_then(|q| q.publish()) else {
        return Ok(false);
    };
    Ok(ask(out, &command, &[b"\x1b_Gi=33;OK\x1b\\"])? && lease.released().unwrap_or(false))
}

#[cfg(not(unix))]
fn probe_shared(
    _out: &mut impl Write,
    _query: fn(&mut Vec<u8>, u32) -> io::Result<kitty_graphics::shared::Prepared>,
) -> io::Result<bool> {
    Ok(false)
}

/// Run with raw keyboard input and mouse clicks. Always try to restore the
/// terminal, including when a write fails or the drawing code unwinds.
pub fn run<T>(
    trust: bool,
    body: impl FnOnce(&mut io::StdoutLock<'_>) -> io::Result<T>,
) -> io::Result<T> {
    let mut out = io::stdout().lock();
    if !out.is_terminal() || !io::stdin().is_terminal() {
        return Err(io::Error::other(
            "needs an interactive Kitty graphics terminal",
        ));
    }
    #[cfg(not(unix))]
    if !trust {
        return Err(io::Error::other(
            "Kitty graphics probe unavailable on this platform (use trust=1 in a compatible terminal)",
        ));
    }
    #[cfg(windows)]
    let modes = console::Modes::save()?;
    let raw = terminal::is_raw_mode_enabled()?;
    if !raw {
        terminal::enable_raw_mode()?;
    }
    let mut guard = Restore {
        #[cfg(not(windows))]
        raw,
        #[cfg(windows)]
        modes,
        entered: false,
        active: true,
    };
    #[cfg(unix)]
    if !trust
        && !ask(
            &mut out,
            b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\",
            &[b"\x1b_Gi=31;OK\x1b\\"],
        )?
    {
        return Err(io::Error::other(
            "no Kitty graphics reply (use trust=1 only in a compatible terminal)",
        ));
    }
    #[cfg(windows)]
    guard.modes.enable_vt()?;
    guard.entered = true;
    execute!(out, EnterAlternateScreen, Hide, EnableMouseCapture)?;
    let result = body(&mut out);
    let restore = guard.restore(&mut out);
    let value = result?;
    restore?;
    Ok(value)
}

struct Restore {
    #[cfg(not(windows))]
    raw: bool,
    #[cfg(windows)]
    modes: console::Modes,
    entered: bool,
    active: bool,
}

impl Restore {
    fn restore(&mut self, out: &mut impl Write) -> io::Result<()> {
        self.active = false;
        let screen = if self.entered {
            execute!(out, DisableMouseCapture, Show, LeaveAlternateScreen)
        } else {
            Ok(())
        };
        #[cfg(windows)]
        let modes = self.modes.restore();
        #[cfg(not(windows))]
        let modes = if !self.raw {
            terminal::disable_raw_mode()
        } else {
            Ok(())
        };
        screen.and(modes)
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        if self.active {
            let _ = self.restore(&mut io::stdout().lock());
        }
    }
}

fn dismisses(event: &Event, elapsed: Duration) -> bool {
    // A Windows key-up can arrive well after the press that started the saver.
    elapsed >= Duration::from_millis(500)
        && matches!(
            event,
            Event::Key(event::KeyEvent {
                kind: event::KeyEventKind::Press | event::KeyEventKind::Repeat,
                ..
            }) | Event::Mouse(event::MouseEvent {
                kind: MouseEventKind::Down(_),
                ..
            })
        )
}

/// Schedule against elapsed time. After a stall, skip expired ticks instead of
/// replaying them. Keyboard and mouse input can wake a saver between ticks.
pub struct Clock {
    opened: Instant,
    start: Instant,
    next: Instant,
    deadlines: u64,
    period: Duration,
    screen: Screen,
    resizes: u64,
}

impl Clock {
    pub fn new(fps: u32) -> io::Result<Self> {
        let period = Self::interval(fps)?;
        let screen = Screen::current()?;
        let start = Instant::now();
        Ok(Self {
            start,
            opened: start,
            next: start,
            deadlines: 0,
            period,
            screen,
            resizes: 0,
        })
    }

    fn interval(fps: u32) -> io::Result<Duration> {
        if !(1..=1000).contains(&fps) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid fps"));
        }
        Ok(Duration::from_secs_f64(1.0 / f64::from(fps)))
    }

    /// Change the spacing after the current tick. Anchor the new grid at the
    /// last scheduled pose, independent of wake jitter and time spent paused.
    pub fn set_fps(&mut self, fps: u32) -> io::Result<()> {
        let period = Self::interval(fps)?;
        if self.deadlines != 0 {
            self.next = self.start + self.scheduled() + period;
        }
        self.period = period;
        Ok(())
    }

    /// Deadlines through the most recent tick, including those missed.
    pub fn deadlines(&self) -> u64 {
        self.deadlines
    }

    fn observe_screen(&mut self, screen: Screen) {
        if screen != self.screen {
            self.resizes += 1;
            self.screen = screen;
        }
    }

    fn input(&mut self, timeout: Duration) -> io::Result<bool> {
        if !event::poll(timeout)? {
            return Ok(false);
        }
        let event = event::read()?;
        if let Event::Resize(..) = event {
            self.observe_screen(Screen::current()?);
        }
        Ok(dismisses(&event, self.opened.elapsed()))
    }

    /// Keep consuming input and resize events without advancing the animation
    /// or accumulating expired ticks. Returns true on dismissal.
    pub fn hold(&mut self, timeout: Duration) -> io::Result<bool> {
        let began = Instant::now();
        let wake = self.input(timeout)?;
        let held = began.elapsed();
        self.start += held;
        self.next += held;
        Ok(wake)
    }

    /// Check input between complete graphics commands on a slow writer.
    pub fn waking(&mut self) -> io::Result<bool> {
        self.input(Duration::ZERO)
    }

    /// Wait for a time on the elapsed clock without advancing the tick.
    /// A key or click returns None. A change in pixel dimensions returns
    /// early so the caller can discard an image prepared for the old size.
    pub fn wait_until(&mut self, deadline: Duration) -> io::Result<Option<Screen>> {
        let pixels = self.screen.pixels;
        while self.screen.pixels == pixels {
            let left = deadline.saturating_sub(self.start.elapsed());
            if left.is_zero() {
                break;
            }
            if self.input(left)? {
                return Ok(None);
            }
        }
        Ok(Some(self.screen))
    }

    /// Recheck time and dimensions after writes that may have blocked.
    pub fn current(&self) -> (Duration, Screen) {
        (self.start.elapsed(), self.screen)
    }

    /// Place a worker's monotonic timestamp on the same timeline as a tick.
    pub fn elapsed_at(&self, instant: Instant) -> Duration {
        instant.saturating_duration_since(self.start)
    }

    /// Observed changes to cell or pixel dimensions, including during writes.
    /// The terminal or OS can coalesce resize notifications.
    pub fn resizes(&self) -> u64 {
        self.resizes
    }

    /// Time remaining before the next scheduled tick, zero if already late.
    pub fn until_next_tick(&self) -> Duration {
        self.next.saturating_duration_since(Instant::now())
    }

    /// Configured interval for scheduling work on this clock.
    pub fn period(&self) -> Duration {
        self.period
    }

    /// Nominal time of the last tick, or zero before the first tick. Use this
    /// for animation poses. Late wake-ups within a period do not move a pose,
    /// and whole periods missed during a stall are still counted.
    pub fn scheduled(&self) -> Duration {
        self.next
            .duration_since(self.start)
            .saturating_sub(self.period)
    }

    fn advance(&mut self, now: Instant) -> Duration {
        let elapsed = now.duration_since(self.start);
        let late = now.duration_since(self.next).as_nanos();
        self.deadlines += 1 + (late / self.period.as_nanos()) as u64;
        let offset = late % self.period.as_nanos();
        self.next = now + self.period - Duration::from_nanos(offset as u64);
        elapsed
    }

    /// Elapsed wall time and the current dimensions, or None on a key or click.
    pub fn tick(&mut self) -> io::Result<Option<(Duration, Screen)>> {
        self.tick_with_resize(|_, _| Ok(()))
    }

    /// Allow a painter to revise work for a pending tick when input changes
    /// the dimensions. The callback gets the time left before the deadline.
    /// It runs on the input thread, so keep the work short. Changes that
    /// arrive at the deadline are reflected directly in the returned screen.
    pub fn tick_with_resize(
        &mut self,
        mut resize: impl FnMut(Screen, Duration) -> io::Result<()>,
    ) -> io::Result<Option<(Duration, Screen)>> {
        loop {
            let left = self.until_next_tick();
            let previous = self.screen;
            if self.input(left)? {
                return Ok(None);
            }
            let now = Instant::now();
            if now >= self.next {
                return Ok(Some((self.advance(now), self.screen)));
            }
            if previous != self.screen {
                resize(self.screen, self.next - now)?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dismissal_ignores_key_releases_even_after_the_startup_grace_period() {
        use event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent};

        let key = |kind| {
            Event::Key(KeyEvent::new_with_kind(
                KeyCode::Enter,
                KeyModifiers::NONE,
                kind,
            ))
        };
        let mouse = |kind| {
            Event::Mouse(MouseEvent {
                kind,
                column: 0,
                row: 0,
                modifiers: KeyModifiers::NONE,
            })
        };
        let ready = Duration::from_millis(500);
        for event in [
            key(KeyEventKind::Press),
            key(KeyEventKind::Repeat),
            mouse(MouseEventKind::Down(MouseButton::Left)),
        ] {
            assert!(!dismisses(&event, Duration::from_millis(499)));
            assert!(dismisses(&event, ready));
        }
        assert!(!dismisses(&key(KeyEventKind::Release), ready));
        assert!(!dismisses(
            &mouse(MouseEventKind::Up(MouseButton::Left)),
            ready
        ));
        assert!(!dismisses(&Event::Resize(103, 37), ready));
    }

    fn test_clock() -> Clock {
        let start = Instant::now();
        Clock {
            start,
            opened: start,
            next: start,
            deadlines: 0,
            period: Duration::from_secs_f64(1. / 60.),
            screen: Screen {
                cells: [80, 24],
                pixels: [640, 384],
            },
            resizes: 0,
        }
    }

    #[test]
    fn worker_timestamps_share_the_tick_origin() {
        let clock = test_clock();
        assert_eq!(clock.elapsed_at(clock.start), Duration::ZERO);
        assert_eq!(clock.elapsed_at(clock.start + clock.period), clock.period);
    }

    #[test]
    fn count_distinct_sizes_even_when_restored_before_a_tick() {
        let mut clock = test_clock();
        let initial = clock.screen;
        clock.observe_screen(initial);
        assert_eq!(clock.resizes(), 0);
        clock.observe_screen(Screen {
            cells: [64, 24],
            ..initial
        });
        clock.observe_screen(initial);
        assert_eq!(clock.resizes(), 2);
        clock.observe_screen(Screen {
            pixels: [800, 384],
            ..initial
        });
        assert_eq!(clock.resizes(), 3);
    }

    #[test]
    fn an_expired_wait_does_not_consume_a_tick() {
        let mut clock = test_clock();
        let next = clock.next;
        assert_eq!(
            clock.wait_until(Duration::ZERO).unwrap(),
            Some(clock.screen)
        );
        assert_eq!(clock.next, next);
    }

    #[test]
    fn rate_changes_do_not_rebase_the_camera_or_count_false_expirations() {
        let mut clock = test_clock();
        let start = clock.start;
        let fast = clock.period();
        clock.advance(start);
        clock.advance(start + fast + Duration::from_millis(2));
        clock.set_fps(30).unwrap();
        let slow = clock.period();
        assert_eq!(clock.scheduled(), fast);
        assert_eq!(clock.next, start + fast + slow);
        clock.advance(start + fast + 2 * slow);
        assert_eq!(clock.deadlines(), 4);
        clock.set_fps(60).unwrap();
        clock.advance(start + 2 * fast + 2 * slow);
        assert_eq!(clock.scheduled(), 2 * fast + 2 * slow);
        assert_eq!(clock.deadlines(), 5);
        assert!(clock.set_fps(0).is_err());
        assert_eq!(clock.period(), fast);
    }

    #[test]
    fn nominal_time_ignores_wake_jitter_but_skips_expired_ticks() {
        let mut clock = test_clock();
        let (start, period) = (clock.start, clock.period());
        assert_eq!(clock.scheduled(), Duration::ZERO);
        for (tick, late_ms) in [(0, 3), (1, 1), (2, 9), (5, 0), (6, 2)] {
            let elapsed = period * tick + Duration::from_millis(late_ms);
            assert_eq!(clock.advance(start + elapsed), elapsed);
            assert_eq!(clock.scheduled(), period * tick);
            assert_eq!(clock.next, start + period * (tick + 1));
        }
    }
}
