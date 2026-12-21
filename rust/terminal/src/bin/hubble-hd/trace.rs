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

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub ticks: u64,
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
    pub skipped_ticks: u64,
    /// Simulation time of the most recently placed Filtered composite.
    pub pose_us: u64,
    pub paint: Duration,
    pub encode: Duration,
    pub write: Duration,
    pub max_write: Duration,
    pub paint_cpu: Duration,
    pub encode_cpu: Duration,
    pub write_cpu: Duration,
}

/// One aggregate for the entire --stats run, independent of the trace limit.
/// Completion means the synchronized update was flushed to the terminal.
pub struct Summary {
    pub initial_pixels: [u32; 2],
    pub resizes: u64,
    pub limit_reached: bool,
    start: Instant,
    cpu_start: Duration,
    first_tick: u64,
    first: Duration,
    last: Duration,
    max_gap: Duration,
    gaps_gt25: u64,
}

impl Summary {
    pub fn start() -> Self {
        Self {
            initial_pixels: [0, 0],
            resizes: 0,
            limit_reached: false,
            start: Instant::now(),
            cpu_start: cpu_time(false),
            first_tick: 0,
            first: Duration::ZERO,
            last: Duration::ZERO,
            max_gap: Duration::ZERO,
            gaps_gt25: 0,
        }
    }

    pub fn sent(&mut self, tick: u64) {
        self.record(tick, self.start.elapsed());
    }

    fn record(&mut self, tick: u64, now: Duration) {
        if self.first_tick == 0 {
            self.first_tick = tick;
            self.first = now;
        } else {
            let gap = now - self.last;
            self.max_gap = self.max_gap.max(gap);
            self.gaps_gt25 += u64::from(gap > Duration::from_millis(25));
        }
        self.last = now;
    }

    fn sender_hz(&self, batches: u64) -> f64 {
        let span = self.last - self.first;
        if batches < 2 || span.is_zero() {
            return 0.;
        }
        (batches - 1) as f64 / span.as_secs_f64()
    }
}

impl Stats {
    pub fn report(&self, format: crate::config::Format, summary: &Summary, seed: u64) {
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
        eprintln!(
            concat!(
                "ticks={} batches={} uploads={} upload_bytes={} edits={} ",
                "skies={} spirals={} shared_bytes={} paint_waits={} paint_arrivals={} ",
                "rate_changes={} skipped_ticks={} paint_ms={:.1} encode_ms={:.1} ",
                "write_ms={:.1} max_write_ms={:.1} elapsed_ms={:.1}{} ",
                "first_batch_tick={} first_batch_ms={:.1} sender_hz={:.2} ",
                "sender_max_ms={:.3} sender_gt25={} ",
                "pane_px={}x{} resizes={} limit_reached={} seed={} format={}"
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
            ms(self.paint),
            ms(self.encode),
            ms(self.write),
            ms(self.max_write),
            ms(elapsed),
            cpu_field,
            summary.first_tick,
            ms(summary.first),
            summary.sender_hz(self.batches),
            ms(summary.max_gap),
            summary.gaps_gt25,
            summary.initial_pixels[0],
            summary.initial_pixels[1],
            summary.resizes,
            u8::from(summary.limit_reached),
            seed,
            format.name()
        );
    }
}

const LIMIT: usize = 3600;

#[derive(Default)]
pub struct Trace(Vec<(Duration, Screen, Stats, Duration)>);

impl Trace {
    pub fn record(&mut self, elapsed: Duration, screen: Screen, stats: Stats) {
        if self.0.len() < LIMIT {
            self.0.push((elapsed, screen, stats, cpu_time(false)));
        }
    }

    pub fn write(&self, out: impl Write) -> io::Result<()> {
        let mut out = io::BufWriter::new(out);
        writeln!(
            out,
            "elapsed_us,width,height,ticks,batches,skies,spirals,uploads,upload_bytes,edits,paint_us,encode_us,write_us,paint_cpu_us,encode_cpu_us,write_cpu_us,process_cpu_us,shared_bytes,paint_waits,paint_arrivals,rate_changes,skipped_ticks,pose_us"
        )?;
        for (elapsed, screen, s, process_cpu) in &self.0 {
            let [w, h] = screen.pixels;
            writeln!(
                out,
                "{},{w},{h},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                elapsed.as_micros(),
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
                s.pose_us
            )?;
        }
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sender_rate_excludes_startup_and_counts_only_completed_intervals() {
        let mut summary = Summary::start();
        assert_eq!(summary.sender_hz(0), 0.);
        summary.record(6, Duration::from_millis(100));
        assert_eq!(summary.first_tick, 6);
        assert_eq!(summary.sender_hz(1), 0.);
        assert!(summary.max_gap.is_zero());
        summary.record(8, Duration::from_millis(125));
        summary.record(10, Duration::from_millis(165));
        summary.record(12, Duration::from_millis(175));
        assert_eq!(summary.sender_hz(4), 40.);
        assert_eq!(summary.gaps_gt25, 1);
        assert_eq!(summary.max_gap, Duration::from_millis(40));
    }

    #[test]
    fn summary_continues_after_the_trace_limit() {
        let mut summary = Summary::start();
        for i in 1..=LIMIT as u64 {
            summary.record(i, Duration::from_millis(16 * i));
        }
        summary.record(
            LIMIT as u64 + 1,
            Duration::from_millis(16 * LIMIT as u64 + 45),
        );
        assert_eq!(summary.gaps_gt25, 1);
        assert_eq!(summary.max_gap, Duration::from_millis(45));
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
            let stats = Stats {
                ticks: i,
                batches: i / 2,
                bytes: 7 * i,
                paint: Duration::from_micros(i * 3),
                paint_cpu: Duration::from_micros(i),
                pose_us: 100 * i,
                ..Stats::default()
            };
            trace.record(Duration::from_millis(i * 16), screen, stats);
        }
        let mut buf = Vec::new();
        trace.write(&mut buf).unwrap();
        let csv = String::from_utf8(buf).unwrap();
        let mut rows = csv.lines();
        assert_eq!(rows.next().unwrap().split(',').count(), 23);
        let row = rows.nth(1).unwrap().strip_suffix(",0,0,0,0,0,200").unwrap();
        let (data, cpu) = row.rsplit_once(',').unwrap();
        assert!(cpu.parse::<u64>().is_ok());
        assert_eq!(data, "32000,640,384,2,1,0,0,0,14,0,6,0,0,2,0,0");
        assert_eq!(rows.count(), LIMIT - 2);
    }
}
