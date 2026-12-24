//! Record producer work in memory. No per-frame I/O or client timing claims.
use saver_terminal::Screen;
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

pub fn thread_cpu(enabled: bool) -> Duration {
    if enabled {
        cpu_time(true)
    } else {
        Duration::ZERO
    }
}

/// The whole process, including threads a GPU driver starts.
#[cfg(all(test, feature = "gpu"))]
pub fn process_cpu() -> Duration {
    cpu_time(false)
}

fn cpu_time(thread: bool) -> Duration {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use rustix::time::{ClockId, clock_gettime};
        let t = clock_gettime(if thread {
            ClockId::ThreadCPUTime
        } else {
            ClockId::ProcessCPUTime
        });
        Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = thread;
        Duration::ZERO
    }
}

/// What the trial GPU painter has done so far. All zero without `gpu=1`.
#[derive(Clone, Copy, Default)]
pub struct GpuStats {
    /// Composites painted on the GPU. The CPU painted the rest.
    pub frames: u64,
    /// From the painter's start until its device could paint. The first
    /// GPU frame is the next one the saver asks for.
    pub ready: Duration,
    /// How long the painter waited for the GPU to finish those frames. A
    /// waiting thread uses no CPU, so no CPU figure shows this.
    pub wait: Duration,
    /// Textures made inside a frame, and the time that took.
    pub loads: u32,
    pub load_time: Duration,
    /// Why the CPU painter took over: 1 for no usable device, 2 for a
    /// device that failed. Zero while the GPU paints or is on its way.
    pub failed: u8,
}

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub ticks: u64,
    pub resizes: u64,
    pub limit_reached: bool,
    pub batches: u64,
    pub skies: u64,
    pub spirals: u64,
    pub uploads: u64,
    pub edits: u64,
    pub bytes: u64,
    pub shared_bytes: u64,
    pub paint_waits: u64,
    pub paint_arrivals: u64,
    pub rate_changes: u64,
    pub crowd_changes: u64,
    /// Portion of the optional half faded out, in thousandths, at last placement.
    pub crowd_fade: u16,
    // Exit diagnostics for complete composites, after startup. The two
    // stages can overlap and the same frame can exceed several thresholds.
    pub worker_misses: u64,
    /// Latest due poll that found no frame, and end of encoding for the
    /// latest placed composite. Both use the trace clock and start at zero.
    pub worker_miss_at: Duration,
    pub encoded_at: Duration,
    pub worker_over: u64,
    pub write_over: u64,
    pub budget_over: u64,
    pub skipped_ticks: u64,
    pub battery_changes: u64,
    pub effective_fps: u32,
    /// Simulation time of the most recently placed Filtered composite.
    pub pose_us: u64,
    /// Follows the same placement as pose_us, including on a resize.
    pub png8_crc32: Option<u32>,
    // Only --trace records the start and nominal deadline of each tick.
    scheduled_us: u64,
    wake_us: u64,
    expired_ticks: u64,
    pub shm_waits: u64,
    pub paint: Duration,
    pub encode: Duration,
    pub write: Duration,
    pub max_write: Duration,
    /// Intentional time held after transfer, before opening a synchronized update.
    pub place_wait: Duration,
    pub paint_cpu: Duration,
    pub encode_cpu: Duration,
    pub write_cpu: Duration,
    pub gpu: GpuStats,
}

/// Counters sampled at the end of a synchronized terminal update.
#[derive(Clone, Copy, Default)]
struct Completion {
    at: Duration,
    tick: u64,
    // Elapsed on this tick through the placement flush. The image
    // transfer is a subset and can be zero for a placement alone.
    work: Duration,
    write: Duration,
    resizes: u64,
    shm_waits: u64,
    expired: u64,
}

#[derive(Default)]
struct Intervals {
    first: Completion,
    last: Completion,
    longest: [Completion; 2],
    following: Option<Duration>,
    gt25: u64,
    resize_gt25: u64,
    late: u64,
    resize_late: u64,
}

impl Intervals {
    fn record(&mut self, end: Completion, target_fps: u32) {
        if self.last.tick == 0 {
            self.first = end;
        } else {
            let gap = end.at - self.last.at;
            if self.longest[1].tick == 0 || gap > self.max_gap() {
                self.longest = [self.last, end];
                self.following = None;
            } else if self.last.tick == self.longest[1].tick {
                self.following = Some(gap);
            }
            let resized = u64::from(self.last.resizes != end.resizes);
            if gap > Duration::from_millis(25) {
                self.gt25 += 1;
                self.resize_gt25 += resized;
            }
            // More than 1.5 requested periods. Compare before rounding so
            // 60 Hz agrees exactly with gt25 and 30 Hz counts gaps over 50 ms.
            if gap.as_nanos() * u128::from(target_fps) > 1_500_000_000 {
                self.late += 1;
                self.resize_late += resized;
            }
        }
        self.last = end;
    }

    fn max_gap(&self) -> Duration {
        self.longest[1].at - self.longest[0].at
    }

    fn hz(&self, count: u64) -> f64 {
        let span = self.last.at - self.first.at;
        if count < 2 || span.is_zero() {
            return 0.;
        }
        (count - 1) as f64 / span.as_secs_f64()
    }
}

/// Constant space for the entire --stats run, independent of the trace limit.
pub struct Summary {
    pub initial_pixels: [u32; 2],
    pub shm_waits: u64,
    expired: u64,
    target_fps: u32,
    start: Instant,
    tick_start: Duration,
    cpu_start: Duration,
    sender: Intervals,
    fresh: Option<Intervals>,
}

impl Summary {
    pub fn start(filtered: bool, target_fps: u32) -> Self {
        Self {
            initial_pixels: [0, 0],
            shm_waits: 0,
            expired: 0,
            target_fps,
            start: Instant::now(),
            tick_start: Duration::ZERO,
            cpu_start: cpu_time(false),
            sender: Intervals::default(),
            fresh: filtered.then(Intervals::default),
        }
    }

    pub fn tick(&mut self, expired: u64, target_fps: u32) {
        self.tick_start = self.start.elapsed();
        self.target_fps = target_fps;
        self.expired = expired;
    }

    pub fn sent(&mut self, tick: u64, resizes: u64, replacement: bool, write: Duration) {
        self.sent_at(tick, resizes, replacement, self.start.elapsed(), write);
    }

    fn sent_at(
        &mut self,
        tick: u64,
        resizes: u64,
        replacement: bool,
        at: Duration,
        write: Duration,
    ) {
        let end = Completion {
            at,
            tick,
            work: at - self.tick_start,
            write,
            resizes,
            shm_waits: self.shm_waits,
            expired: self.expired,
        };
        self.sender.record(end, self.target_fps);
        // A resize can place the previous image at a new cell size
        // without a new composite. Do not end a fresh interval there.
        if replacement && let Some(fresh) = &mut self.fresh {
            fresh.record(end, self.target_fps);
        }
    }
}

impl Stats {
    /// Reserve the endpoints for exact, reproducible population settings.
    pub fn placed_fade(&mut self, fade: f32) {
        self.crowd_fade = if fade == 0. {
            0
        } else if fade == 1. {
            1000
        } else {
            ((fade * 1000.).round() as u16).clamp(1, 999)
        };
    }

    pub fn trace_tick(&mut self, wake: Duration, slot: Duration, expired: u64) {
        self.wake_us = wake.as_micros() as u64;
        self.scheduled_us = slot.as_micros() as u64;
        self.expired_ticks = expired;
    }

    pub fn report(
        &self,
        format: crate::config::Format,
        summary: &Summary,
        config: &crate::config::Config,
    ) {
        let elapsed = summary.start.elapsed();
        let cpu = cpu_time(false).saturating_sub(summary.cpu_start);
        let cpu_field = if cfg!(any(target_os = "macos", target_os = "linux")) && !elapsed.is_zero()
        {
            format!(
                " saver_cpu_pct={:.2}",
                100. * cpu.as_secs_f64() / elapsed.as_secs_f64()
            )
        } else {
            String::new()
        };
        let ms = |d: Duration| d.as_secs_f64() * 1000.;
        let gpu_field = if config.gpu {
            format!(
                " gpu_frames={} gpu_ready_ms={:.1} gpu_wait_ms={:.1} gpu_loads={} gpu_load_ms={:.1} gpu_failed={}",
                self.gpu.frames,
                ms(self.gpu.ready),
                ms(self.gpu.wait),
                self.gpu.loads,
                ms(self.gpu.load_time),
                self.gpu.failed
            )
        } else {
            String::new()
        };
        let sender = &summary.sender;
        let [before, after] = sender.longest;
        let following = sender
            .following
            .map_or_else(|| "none".to_owned(), |gap| format!("{:.3}", ms(gap)));
        let fresh = summary.fresh.as_ref().map_or_else(String::new, |f| {
            let [start, end] = f.longest;
            format!(
                concat!(
                    "fresh_hz={:.2} fresh_max_ms={:.3} fresh_gt25={} fresh_resize_gt25={} ",
                    "fresh_late={} fresh_resize_late={} fresh_gap_end_ms={:.3} fresh_gap_resizes={} ",
                ),
                f.hz(self.skies),
                ms(f.max_gap()),
                f.gt25,
                f.resize_gt25,
                f.late,
                f.resize_late,
                ms(end.at),
                end.resizes - start.resizes,
            )
        });
        let _ = writeln!(
            io::stderr(),
            concat!(
                "ticks={} batches={} uploads={} upload_bytes={} edits={} ",
                "skies={} spirals={} shared_bytes={} paint_waits={} paint_arrivals={} ",
                "rate_changes={} skipped_ticks={} crowd_changes={} crowd_fade={} ",
                "worker_misses={} worker_over={} write_over={} budget_over={} ",
                "paint_ms={:.1} encode_ms={:.1} ",
                "write_ms={:.1} max_write_ms={:.1} place_wait_ms={:.1} elapsed_ms={:.1}{}{} ",
                "first_batch_tick={} first_batch_ms={:.1} sender_hz={:.2} ",
                "sender_max_ms={:.3} sender_gt25={} target_fps={} sender_late={} ",
                "gap_end_ms={:.3} gap_empty_ticks={} gap_expired={} ",
                "gap_work_ms={:.3} gap_write_ms={:.3} gap_next_ms={} ",
                "gap_resizes={} gap_shm_waits={} expired_ticks={} shm_waits={} {}",
                "pane_px={}x{} resizes={} limit_reached={} seed={} {}{}format={}"
            ),
            self.ticks,
            self.batches,
            self.uploads,
            self.bytes,
            self.edits,
            self.skies,
            self.spirals,
            self.shared_bytes,
            self.paint_waits,
            self.paint_arrivals,
            self.rate_changes,
            self.skipped_ticks,
            self.crowd_changes,
            self.crowd_fade,
            self.worker_misses,
            self.worker_over,
            self.write_over,
            self.budget_over,
            ms(self.paint),
            ms(self.encode),
            ms(self.write),
            ms(self.max_write),
            ms(self.place_wait),
            ms(elapsed),
            cpu_field,
            gpu_field,
            sender.first.tick,
            ms(sender.first.at),
            sender.hz(self.batches),
            ms(sender.max_gap()),
            sender.gt25,
            config.fps,
            sender.late,
            ms(after.at),
            (after.tick - before.tick).saturating_sub(1),
            after.expired - before.expired,
            ms(after.work),
            ms(after.write),
            following,
            after.resizes - before.resizes,
            after.shm_waits - before.shm_waits,
            summary.expired,
            summary.shm_waits,
            fresh,
            summary.initial_pixels[0],
            summary.initial_pixels[1],
            self.resizes,
            u8::from(self.limit_reached),
            config.seed,
            if config.battery {
                format!(
                    "battery_changes={} effective_fps={} ",
                    self.battery_changes, self.effective_fps
                )
            } else {
                String::new()
            },
            match config.palette {
                crate::palette::PaletteKind::Standard => "",
                crate::palette::PaletteKind::Compact => "palette=compact ",
                crate::palette::PaletteKind::Gradient => "palette=gradient ",
            },
            format.name()
        );
    }
}

const LIMIT: usize = 3600;

#[derive(Default)]
pub struct Trace(Vec<(Duration, Screen, Stats, Duration)>);

impl Trace {
    pub fn record(&mut self, elapsed: Duration, screen: Screen, mut stats: Stats, resizes: u64) {
        if self.0.len() < LIMIT {
            stats.resizes = resizes;
            self.0.push((elapsed, screen, stats, cpu_time(false)));
        }
    }

    // The timer or another resize can arrive between the last sample and
    // exit. A truncated trace must never claim it reached a later timer.
    pub fn finish(&mut self, totals: &Stats) {
        if let Some((_, _, last, _)) = self.0.last_mut()
            && last.ticks == totals.ticks
        {
            last.resizes = totals.resizes;
            last.limit_reached = totals.limit_reached;
        }
    }

    pub fn write(&self, out: impl Write) -> io::Result<()> {
        let mut out = io::BufWriter::new(out);
        writeln!(
            out,
            concat!(
                "elapsed_us,width,height,ticks,batches,skies,spirals,uploads,upload_bytes,edits,",
                "paint_us,encode_us,write_us,paint_cpu_us,encode_cpu_us,write_cpu_us,process_cpu_us,",
                "shared_bytes,paint_waits,paint_arrivals,rate_changes,skipped_ticks,pose_us,",
                "scheduled_us,wake_us,expired_ticks,shm_waits,place_wait_us,crowd_changes,crowd_fade,resizes,limit_reached,png8_crc32,",
                "worker_misses,worker_miss_us,encoded_us,gpu_frames,gpu_loads,gpu_load_us,gpu_wait_us"
            )
        )?;
        for (elapsed, screen, s, process_cpu) in &self.0 {
            let [w, h] = screen.pixels;
            writeln!(
                out,
                concat!(
                    "{},{},{},{},{},{},{},{},{},{},",
                    "{},{},{},{},{},{},{},",
                    "{},{},{},{},{},{},",
                    "{},{},{},{},{},{},{},{},{},{},",
                    "{},{},{},{},{},{},{}"
                ),
                elapsed.as_micros(),
                w,
                h,
                s.ticks,
                s.batches,
                s.skies,
                s.spirals,
                s.uploads,
                s.bytes,
                s.edits,
                s.paint.as_micros(),
                s.encode.as_micros(),
                s.write.as_micros(),
                s.paint_cpu.as_micros(),
                s.encode_cpu.as_micros(),
                s.write_cpu.as_micros(),
                process_cpu.as_micros(),
                s.shared_bytes,
                s.paint_waits,
                s.paint_arrivals,
                s.rate_changes,
                s.skipped_ticks,
                s.pose_us,
                s.scheduled_us,
                s.wake_us,
                s.expired_ticks,
                s.shm_waits,
                s.place_wait.as_micros(),
                s.crowd_changes,
                s.crowd_fade,
                s.resizes,
                u8::from(s.limit_reached),
                s.png8_crc32.map_or(-1, i64::from),
                s.worker_misses,
                s.worker_miss_at.as_micros(),
                s.encoded_at.as_micros(),
                s.gpu.frames,
                s.gpu.loads,
                s.gpu.load_time.as_micros(),
                s.gpu.wait.as_micros()
            )?;
        }
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Summary {
        // Simulate an instantaneous placement for tests of the intervals alone.
        fn record(&mut self, tick: u64, resizes: u64, replacement: bool, at: Duration) {
            self.tick_start = at;
            self.sent_at(tick, resizes, replacement, at, Duration::ZERO);
        }
    }

    #[test]
    fn lateness_tracks_the_rate_of_the_incoming_interval() {
        let mut summary = Summary::start(true, 60);
        for (index, (ms, fps, late)) in [(0, 60, 0), (17, 60, 0), (51, 30, 0), (85, 60, 1)]
            .into_iter()
            .enumerate()
        {
            summary.tick(0, fps);
            summary.record(index as u64 + 1, 0, true, Duration::from_millis(ms));
            assert_eq!(summary.sender.late, late);
            assert_eq!(summary.fresh.as_ref().unwrap().late, late);
        }
    }

    #[test]
    fn sender_rate_excludes_startup_and_counts_only_completed_intervals() {
        let mut summary = Summary::start(false, 60);
        assert!(summary.fresh.is_none());
        assert_eq!(summary.sender.hz(0), 0.);
        summary.record(6, 0, true, Duration::from_millis(100));
        assert_eq!(summary.sender.first.tick, 6);
        assert_eq!(summary.sender.hz(1), 0.);
        assert!(summary.sender.max_gap().is_zero());
        summary.record(8, 0, true, Duration::from_millis(125));
        summary.record(10, 0, false, Duration::from_millis(165));
        summary.record(12, 0, true, Duration::from_millis(175));
        assert_eq!(summary.sender.hz(4), 40.);
        assert_eq!(summary.sender.gt25, 1);
        assert_eq!(summary.sender.late, 1);
        assert_eq!(summary.sender.max_gap(), Duration::from_millis(40));
    }

    #[test]
    fn a_resize_placement_can_hide_a_gap_between_composites() {
        let mut summary = Summary::start(true, 60);
        for (tick, changes, replaced, ms) in [
            (3, 1, true, 40),
            (4, 2, false, 56),
            (5, 3, true, 74),
            (6, 3, true, 90),
            (7, 4, false, 106),
        ] {
            summary.record(tick, changes, replaced, Duration::from_millis(ms));
        }
        assert_eq!(summary.sender.gt25, 0);
        assert_eq!(summary.sender.max_gap(), Duration::from_millis(18));
        let fresh = summary.fresh.unwrap();
        assert_eq!(fresh.hz(3), 40.);
        assert_eq!(fresh.max_gap(), Duration::from_millis(34));
        assert_eq!(fresh.gt25, 1);
        assert_eq!(fresh.resize_gt25, 1); // Two changes in one interval.
        assert_eq!(fresh.resize_late, 1);
    }

    #[test]
    fn at_thirty_hz_only_gaps_longer_than_fifty_ms_are_late() {
        let mut summary = Summary::start(true, 30);
        for (tick, resizes, new, ms) in [
            (1, 0, true, 30),
            (2, 0, true, 63),
            (3, 1, false, 96),
            (4, 1, true, 129),
            (5, 1, true, 179),
        ] {
            summary.record(tick, resizes, new, Duration::from_millis(ms));
        }
        assert_eq!(summary.sender.gt25, 4);
        assert_eq!(summary.sender.late, 0);
        let fresh = summary.fresh.as_ref().unwrap();
        assert_eq!((fresh.gt25, fresh.late, fresh.resize_late), (3, 1, 1));
        assert_eq!(fresh.longest[1].at, Duration::from_millis(129));
        summary.record(7, 1, true, Duration::from_nanos(229_000_001));
        assert_eq!(summary.sender.late, 1);
        let fresh = summary.fresh.unwrap();
        assert_eq!((fresh.late, fresh.resize_late), (2, 1));
    }

    #[test]
    fn longest_interval_uses_only_the_counters_between_its_endpoints() {
        let mut summary = Summary::start(true, 60);
        let period = Duration::from_nanos(16_666_667);
        // One expired slot before the first batch and two more inside
        // the longest interval. Three observed ticks sent no update.
        for (tick, slot, resizes, waits) in
            [(3, 3, 0, 0), (5, 5, 1, 1), (9, 11, 1, 3), (10, 12, 2, 3)]
        {
            summary.tick(u64::from(slot) + 1 - tick, 60);
            summary.shm_waits = waits;
            summary.record(tick, resizes, true, slot * period);
        }
        assert_eq!(summary.expired, 3);
        let [start, end] = summary.sender.longest;
        assert_eq!(end.at, period * 11);
        assert_eq!(end.tick - start.tick - 1, 3);
        assert_eq!(end.expired - start.expired, 2);
        assert_eq!(end.shm_waits - start.shm_waits, 2);
        assert_eq!(end.resizes - start.resizes, 0);
        assert_eq!(summary.sender.gt25, 2);
        assert_eq!(summary.fresh.unwrap().resize_gt25, 1);
    }

    #[test]
    fn longest_gap_tracks_its_own_ending_tick_and_immediate_successor() {
        let mut summary = Summary::start(true, 30);
        let ms = Duration::from_millis;
        let mut send = |tick, start, write, at, replaced| {
            summary.tick_start = ms(start);
            summary.sent_at(tick, 0, replaced, ms(at), ms(write));
            let end = summary.sender.longest[1];
            (end.tick, end.work, end.write, summary.sender.following)
        };
        // A slow first upload is not part of an interval.
        assert_eq!(send(2, 33, 40, 74, true), (0, ms(0), ms(0), None));
        assert_eq!(send(3, 75, 3, 79, true), (3, ms(4), ms(3), None));
        // A long gap ending with a 35 ms upload, then a fast recovery.
        assert_eq!(send(4, 110, 35, 146, true), (4, ms(36), ms(35), None));
        let first = (4, ms(36), ms(35), Some(ms(3)));
        assert_eq!(send(5, 147, 1, 149, true), first);
        assert_eq!(send(6, 200, 8, 216, true), first); // Tie keeps the first.
        // Empty ticks before a placement are outside its own work time.
        assert_eq!(send(9, 300, 0, 301, false), (9, ms(1), ms(0), None));
        assert_eq!(send(11, 365, 1, 367, true), (9, ms(1), ms(0), Some(ms(66))));
        let fresh = summary.fresh.unwrap();
        assert_eq!(fresh.max_gap(), ms(151));
        assert_eq!(fresh.following, None);
    }

    #[test]
    fn summary_continues_after_the_trace_limit() {
        let mut summary = Summary::start(true, 60);
        for i in 1..=LIMIT as u64 {
            summary.record(i, 0, true, Duration::from_millis(16 * i));
        }
        summary.record(
            LIMIT as u64 + 1,
            0,
            true,
            Duration::from_millis(16 * LIMIT as u64 + 45),
        );
        assert_eq!(summary.sender.gt25, 1);
        assert_eq!(summary.sender.max_gap(), Duration::from_millis(45));
        assert_eq!(summary.fresh.unwrap().gt25, 1);
    }

    #[test]
    fn rounded_fades_never_report_a_false_endpoint() {
        let mut s = Stats::default();
        for (fade, expected) in [
            (0., 0),
            (0.00001, 1),
            (0.5, 500),
            (0.99999, 999),
            (1., 1000),
        ] {
            s.placed_fade(fade);
            assert_eq!(s.crowd_fade, expected);
        }
    }

    #[test]
    fn trace_keeps_first_ticks_and_reports_cumulative_work() {
        let mut trace = Trace::default();
        let screen = Screen {
            cells: [80, 24],
            pixels: [640, 384],
        };
        assert_eq!(thread_cpu(false), Duration::ZERO);
        for i in 1..=LIMIT as u64 + 1 {
            let mut stats = Stats {
                ticks: i,
                batches: i / 2,
                bytes: 7 * i,
                paint: Duration::from_micros(i * 3),
                paint_cpu: Duration::from_micros(i),
                place_wait: Duration::from_micros(4 * i),
                pose_us: 100 * i,
                crowd_changes: 1,
                crowd_fade: 125,
                png8_crc32: Some(u32::MAX),
                worker_misses: 1,
                worker_miss_at: Duration::from_micros(10_610),
                encoded_at: Duration::from_micros(11_250),
                gpu: GpuStats {
                    frames: i,
                    loads: 3,
                    load_time: Duration::from_micros(450),
                    wait: Duration::from_micros(700),
                    ..GpuStats::default()
                },
                ..Stats::default()
            };
            let period = Duration::from_millis(10);
            let slot = period * i as u32;
            // The first sample is at slot one, after missing the zero deadline.
            stats.trace_tick(slot + Duration::from_micros(500), slot, 1);
            trace.record(slot + Duration::from_millis(2), screen, stats, i / 2);
        }
        trace.finish(&Stats {
            ticks: LIMIT as u64 + 1,
            resizes: 2000,
            limit_reached: true,
            ..Stats::default()
        });
        let mut buf = Vec::new();
        trace.write(&mut buf).unwrap();
        let csv = String::from_utf8(buf).unwrap();
        let mut rows = csv.lines();
        let header = rows.next().unwrap();
        assert_eq!(header.split(',').count(), 40);
        assert!(header.ends_with(
            "png8_crc32,worker_misses,worker_miss_us,encoded_us,gpu_frames,gpu_loads,gpu_load_us,gpu_wait_us"
        ));
        assert!(
            csv.lines()
                .last()
                .unwrap()
                .ends_with(",1800,0,4294967295,1,10610,11250,3600,3,450,700")
        );
        let row = rows
            .nth(1)
            .unwrap()
            .strip_suffix(
                ",0,0,0,0,0,200,20000,20500,1,0,8,1,125,1,0,4294967295,1,10610,11250,2,3,450,700",
            )
            .unwrap();
        let (data, cpu) = row.rsplit_once(',').unwrap();
        assert!(cpu.parse::<u64>().is_ok());
        assert_eq!(data, "22000,640,384,2,1,0,0,0,14,0,6,0,0,2,0,0");
        assert_eq!(rows.count(), LIMIT - 2);
    }

    #[test]
    fn trace_records_a_timer_and_resize_after_the_last_tick() {
        let mut trace = Trace::default();
        let screen = Screen {
            cells: [80, 24],
            pixels: [640, 384],
        };
        let mut stats = Stats::default();
        for tick in 1..=2 {
            stats.ticks = tick;
            trace.record(Duration::from_millis(tick), screen, stats, 0);
        }
        stats.resizes = 1;
        stats.limit_reached = true;
        trace.finish(&stats);
        let mut buf = Vec::new();
        trace.write(&mut buf).unwrap();
        let csv = String::from_utf8(buf).unwrap();
        let mut rows = csv.lines().skip(1);
        assert!(rows.next().unwrap().ends_with(",0,0,-1,0,0,0,0,0,0,0"));
        assert!(rows.next().unwrap().ends_with(",1,1,-1,0,0,0,0,0,0,0"));
    }
}
