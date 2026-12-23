//! Exploration only. Paint the camera times of `profile_field` on the CPU,
//! then replay the same draw list on a GPU and read the frame back.
use super::{Field, FieldOptions, Raster, advance, save_upload};
use crate::{
    camera::{grid, samples},
    gpu::{Cost, Prim, Renderer, tap},
    trace::{process_cpu, thread_cpu},
};
use std::{
    env,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

fn png(path: PathBuf, image: &Raster<3>) {
    let mut bytes = Vec::new();
    let [w, h] = image.size;
    kitty_graphics::Encoder::default()
        .upload_png(&mut bytes, 2, w, h, image.pixels.as_flattened())
        .unwrap();
    save_upload(path, &bytes);
}

/// Sleep to the next tick, like a saver between frames. No period, no wait.
struct Pace {
    period: Duration,
    next: Instant,
}

impl Pace {
    fn wait(&mut self) {
        if self.period.is_zero() {
            return;
        }
        let now = Instant::now();
        while self.next <= now {
            self.next += self.period;
        }
        thread::sleep(self.next - now);
    }
}

struct Replay {
    wall: Duration,
    thread: Duration,
    process: Duration,
    cost: Cost,
    image: Raster<3>,
}

fn replay(gpu: &mut Renderer, size: [u32; 2], prims: &[Prim]) -> Replay {
    let (wall, thread, process) = (Instant::now(), thread_cpu(true), process_cpu());
    let (image, cost) = gpu.render(size, prims);
    Replay {
        wall: wall.elapsed(),
        thread: thread_cpu(true) - thread,
        process: process_cpu() - process,
        cost,
        image,
    }
}

/// `HUBBLE_GPU_PANE` and `HUBBLE_GPU_SCALE` set the frame size, 2916x1705
/// and 0.375 by default. `HUBBLE_GPU_HZ` gives each painter its own tick
/// at that rate and sleeps between them. Without it they run back to
/// back. The CPU columns read zero on a platform without thread and
/// process clocks. With `HUBBLE_PROFILE_FRAMES`, save both paintings of
/// five poses and their difference, amplified 64 times.
#[test]
#[ignore = "manual comparison, needs a GPU"]
fn profile_gpu_field() {
    let scale = env::var("HUBBLE_GPU_SCALE").map_or(0.375, |s| s.parse().unwrap());
    let hz = env::var("HUBBLE_GPU_HZ").map_or(0., |s| s.parse::<f64>().unwrap());
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let pane = env::var("HUBBLE_GPU_PANE").map_or([2916, 1705], |s| {
        let (w, h) = s.split_once('x').expect("a pane like 2916x1705");
        [w.parse().unwrap(), h.parse().unwrap()]
    });
    let size = samples(grid(pane, 1.), scale);
    let start = Instant::now();
    let mut gpu = match Renderer::new() {
        Ok(gpu) => gpu,
        Err(why) => {
            println!("\nno GPU: {why}");
            return;
        }
    };
    println!(
        "\nadapter: {}, ready after {:.1} ms, {} x {}, {hz} Hz",
        gpu.adapter,
        start.elapsed().as_secs_f64() * 1e3,
        size[0],
        size[1]
    );
    let mut pace = Pace {
        period: if hz > 0. {
            Duration::from_secs_f64(1. / hz)
        } else {
            Duration::ZERO
        },
        next: Instant::now(),
    };
    let mut field = Field::new(3, FieldOptions::default());
    let ns = |d: Duration| d.as_nanos();
    println!(
        "camera_s,prims,draws,cpu_paint_ns,cpu_tick_ns,walk_ns,upload_ns,gpu_first_ns,gpu_path_ns,gpu_tick_ns,gpu_wall_ns,gpu_thread_ns,gpu_process_ns,build_ns,submit_ns,wait_ns,copy_ns,differ_pct,over_2_pct,max_diff,cpu_crc32,gpu_crc32"
    );
    let mut tape = Vec::new();
    for i in 0..180 {
        let at = f64::from(i) * 0.25;
        advance(&mut field, at);
        while let Some(job) = field.request(at) {
            let (seed, portrait) = job.paint();
            field.install(at, seed, portrait);
        }

        // One tick for the CPU painter. The process clock runs to the
        // next tick, so it also counts work that finishes after the call.
        let mut view = Raster::new(size);
        pace.wait();
        let (tick, clock) = (process_cpu(), thread_cpu(true));
        field.layers(&mut view, at, || {});
        let paint = thread_cpu(true) - clock;
        pace.wait();
        let cpu_tick = process_cpu() - tick;

        // One tick for the GPU path: the same traversal without drawing,
        // any new textures and one replay.
        let mut unused = Raster::new(size);
        let (tick, path) = (process_cpu(), Instant::now());
        tap::start(std::mem::take(&mut tape));
        let clock = thread_cpu(true);
        field.layers(&mut unused, at, || {});
        let walk = thread_cpu(true) - clock;
        let tap::Tape { prims, sources } = tap::finish();
        let clock = Instant::now();
        for (key, source) in &sources {
            gpu.upload(*key, source);
        }
        let upload = clock.elapsed();
        let first = replay(&mut gpu, size, &prims);
        let (first_wall, path) = (first.wall, path.elapsed());
        pace.wait();
        let gpu_tick = process_cpu() - tick;

        // Two more with everything warm. Keep the quickest of the three.
        let crc = libdeflater::crc32(first.image.pixels.as_flattened());
        let mut best = first;
        for _ in 0..2 {
            let again = replay(&mut gpu, size, &prims);
            assert_eq!(
                crc,
                libdeflater::crc32(again.image.pixels.as_flattened()),
                "the GPU changed its own frame at {at}"
            );
            if again.wall < best.wall {
                best = again;
            }
        }

        let (mut differ, mut over, mut max) = (0_u32, 0_u32, 0);
        let mut delta = Raster::<3>::new(size);
        for ((a, b), d) in view
            .pixels
            .as_flattened()
            .iter()
            .zip(best.image.pixels.as_flattened())
            .zip(delta.pixels.as_flattened_mut())
        {
            let diff = a.abs_diff(*b);
            differ += u32::from(diff != 0);
            over += u32::from(diff > 2);
            max = max.max(diff);
            *d = diff.saturating_mul(64);
        }
        let channels = f64::from(size[0] * size[1] * 3);
        println!(
            "{at:.2},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{max},{:08x},{crc:08x}",
            prims.len(),
            best.cost.draws,
            ns(paint),
            ns(cpu_tick),
            ns(walk),
            ns(upload),
            ns(first_wall),
            ns(path),
            ns(gpu_tick),
            ns(best.wall),
            ns(best.thread),
            ns(best.process),
            ns(best.cost.build),
            ns(best.cost.submit),
            ns(best.cost.wait),
            ns(best.cost.copy),
            100. * f64::from(differ) / channels,
            100. * f64::from(over) / channels,
            libdeflater::crc32(view.pixels.as_flattened()),
        );
        if let Some(dir) = &frames
            && matches!(i, 24 | 43 | 94 | 136 | 168)
        {
            png(dir.join(format!("cpu-{at:.2}.png")), &view);
            png(dir.join(format!("gpu-{at:.2}.png")), &best.image);
            png(dir.join(format!("diff-{at:.2}.png")), &delta);
        }
        tape = prims;
    }
}
