//! Exploration only. Paint the field on the CPU and by replaying the same
//! draw list on a GPU, and compare what each costs and draws.
use super::{Field, FieldOptions, Raster, advance, save_upload};
use crate::{
    camera::{grid, samples},
    gpu::{Cost, Prim, Renderer, tap},
    trace::{process_cpu, thread_cpu},
};
use std::{
    env,
    hint::black_box,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

/// `HUBBLE_GPU_PANE` and `HUBBLE_GPU_SCALE` set the frame size, 2916x1705
/// and 0.375 by default.
fn frame_size() -> [u32; 2] {
    let scale = env::var("HUBBLE_GPU_SCALE").map_or(0.375, |s| s.parse().unwrap());
    let pane = env::var("HUBBLE_GPU_PANE").map_or([2916, 1705], |s| {
        let (w, h) = s.split_once('x').expect("a pane like 2916x1705");
        [w.parse().unwrap(), h.parse().unwrap()]
    });
    samples(grid(pane, 1.), scale)
}

fn renderer(size: [u32; 2]) -> Option<Renderer> {
    let start = Instant::now();
    match Renderer::new() {
        Ok(gpu) => {
            println!(
                "\nadapter: {}, ready after {:.1} ms, {} x {}",
                gpu.adapter,
                start.elapsed().as_secs_f64() * 1e3,
                size[0],
                size[1]
            );
            Some(gpu)
        }
        Err(why) => {
            println!("\nno GPU: {why}");
            None
        }
    }
}

/// Finish every portrait the field asks for. Neither painter's clock runs.
fn prepare(field: &mut Field, at: f64) {
    advance(field, at);
    while let Some(job) = field.request(at) {
        let (seed, portrait) = job.paint();
        field.install(at, seed, portrait);
    }
}

fn png(path: PathBuf, image: &Raster<3>) {
    let mut bytes = Vec::new();
    let [w, h] = image.size;
    kitty_graphics::Encoder::default()
        .upload_png(&mut bytes, 2, w, h, image.pixels.as_flattened())
        .unwrap();
    save_upload(path, &bytes);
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

/// The camera times of `profile_field`, back to back. Each painter has its
/// own field, so each builds its own sky. The CPU columns read zero on a
/// platform without thread and process clocks. With
/// `HUBBLE_PROFILE_FRAMES`, save both paintings of five poses and their
/// difference, amplified 64 times.
#[test]
#[ignore = "manual comparison, needs a GPU"]
fn profile_gpu_field() {
    let size = frame_size();
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let Some(mut gpu) = renderer(size) else {
        return;
    };
    let mut painted = Field::new(3, FieldOptions::default());
    let mut walked = Field::new(3, FieldOptions::default());
    let ns = |d: Duration| d.as_nanos();
    println!(
        "camera_s,prims,draws,cpu_paint_ns,cpu_tick_ns,walk_ns,upload_ns,gpu_first_ns,gpu_path_ns,gpu_tick_ns,gpu_wall_ns,gpu_thread_ns,gpu_process_ns,build_ns,submit_ns,wait_ns,copy_ns,differ_pct,over_2_pct,max_diff,cpu_crc32,gpu_crc32"
    );
    // The hooks draw nothing, so the walk never writes here.
    let mut unused = Raster::new(size);
    let mut tape = Vec::new();
    for i in 0..180 {
        let at = f64::from(i) * 0.25;
        prepare(&mut painted, at);
        prepare(&mut walked, at);

        // The CPU painter, as the saver calls it.
        let (tick, clock) = (process_cpu(), thread_cpu(true));
        let view = painted.render(size, at);
        let paint = thread_cpu(true) - clock;
        let cpu_tick = process_cpu() - tick;

        // The GPU path: the same traversal without drawing, any new
        // textures and one replay.
        let (tick, path) = (process_cpu(), Instant::now());
        tap::start(std::mem::take(&mut tape));
        let clock = thread_cpu(true);
        walked.layers(&mut unused, at, || {});
        let walk = thread_cpu(true) - clock;
        let tap::Tape { prims, sources } = tap::finish();
        let clock = Instant::now();
        for (key, source) in &sources {
            gpu.upload(*key, source);
        }
        let upload = clock.elapsed();
        let first = replay(&mut gpu, size, &prims);
        let (first_wall, path) = (first.wall, path.elapsed());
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

/// One frame's row, still open until the next tick closes its CPU count.
struct Flown {
    frame: u32,
    from: Duration,
    thread: Duration,
    elapsed: Duration,
    upload: Duration,
    prims: usize,
}

/// Fly 45 seconds of camera time with one painter and nothing else. Each
/// frame waits for a tick, finishes its portraits with no clock running,
/// then paints. A tick that passes meanwhile is skipped, so the flight
/// takes a little longer than 45 seconds. The process clock runs from the
/// start of the painting to the next tick, so it counts a driver's threads
/// and work that finishes after the call. `elapsed_ns` times the painting
/// alone and doesn't say whether the frame met its tick.
fn fly(painter: &str, size: [u32; 2], hz: f64, mut gpu: Option<&mut Renderer>) {
    let period = Duration::from_secs_f64(1. / hz);
    let mut field = Field::new(3, FieldOptions::default());
    let mut unused = Raster::new(size);
    let mut tape = Vec::new();
    let mut open: Option<Flown> = None;
    let mut next = Instant::now();
    let close = |row: Flown| {
        println!(
            "{painter},{},{},{},{},{},{}",
            row.frame,
            (process_cpu() - row.from).as_nanos(),
            row.thread.as_nanos(),
            row.elapsed.as_nanos(),
            row.upload.as_nanos(),
            row.prims
        );
    };
    for frame in 0..(45. * hz) as u32 {
        let now = Instant::now();
        while next <= now {
            next += period;
        }
        thread::sleep(next - now);
        if let Some(row) = open.take() {
            close(row);
        }
        let at = f64::from(frame) / hz;
        prepare(&mut field, at);

        let (from, clock, wall) = (process_cpu(), thread_cpu(true), Instant::now());
        let (mut upload, mut prims) = (Duration::ZERO, 0);
        if let Some(gpu) = gpu.as_deref_mut() {
            tap::start(std::mem::take(&mut tape));
            field.layers(&mut unused, at, || {});
            let tap::Tape {
                prims: list,
                sources,
            } = tap::finish();
            let handover = Instant::now();
            for (key, source) in &sources {
                gpu.upload(*key, source);
            }
            upload = handover.elapsed();
            black_box(gpu.render(size, &list));
            prims = list.len();
            tape = list;
        } else {
            black_box(field.render(size, at));
        }
        open = Some(Flown {
            frame,
            from,
            thread: thread_cpu(true) - clock,
            elapsed: wall.elapsed(),
            upload,
            prims,
        });
    }
    thread::sleep(next + period - Instant::now());
    close(open.unwrap());
}

/// `HUBBLE_GPU_HZ` sets the frame rate, 60 by default. `HUBBLE_GPU_FIRST`
/// names the painter that flies first, `cpu` by default.
#[test]
#[ignore = "manual comparison, needs a GPU"]
fn fly_gpu_field() {
    let size = frame_size();
    let hz = env::var("HUBBLE_GPU_HZ").map_or(60., |s| s.parse::<f64>().unwrap());
    let gpu_first = env::var("HUBBLE_GPU_FIRST").is_ok_and(|s| s == "gpu");
    let Some(mut gpu) = renderer(size) else {
        return;
    };
    println!("painter,frame,tick_ns,thread_ns,elapsed_ns,upload_ns,prims");
    if gpu_first {
        fly("gpu", size, hz, Some(&mut gpu));
    }
    fly("cpu", size, hz, None);
    if !gpu_first {
        fly("gpu", size, hz, Some(&mut gpu));
    }
}
