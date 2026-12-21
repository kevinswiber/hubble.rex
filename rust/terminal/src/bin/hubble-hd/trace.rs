//! Record producer work in memory. No per-frame I/O or client timing claims.
use saver_terminal::Screen;
use std::{
    io::{self, Write},
    time::Duration,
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

impl Stats {
    pub fn report(&self, format: crate::config::Format) {
        let ms = |d: Duration| d.as_secs_f64() * 1000.;
        eprintln!(
            "ticks={} batches={} uploads={} upload_bytes={} edits={} skies={} spirals={} shared_bytes={} paint_waits={} paint_arrivals={} rate_changes={} skipped_ticks={} paint_ms={:.1} encode_ms={:.1} write_ms={:.1} max_write_ms={:.1} format={}",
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
