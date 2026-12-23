//! Paint the field on the CPU and by replaying the same draw list on a GPU,
//! and compare what each costs and draws. The first two tests drive a
//! renderer by hand. The last two take the saver's own path with `gpu=1`.
use super::{Field, FieldOptions, Raster, advance, save_upload};
use crate::{
    camera::{grid, samples},
    config::Config,
    gpu::{Cost, Renderer, Tape, tap},
    paint::{Layer, Painter, Request},
    trace::GpuStats,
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

fn replay(gpu: &mut Renderer, size: [u32; 2], tape: &Tape) -> Replay {
    let (wall, thread, process) = (Instant::now(), thread_cpu(true), process_cpu());
    let (image, cost) = gpu.render(size, tape).expect("a GPU frame");
    Replay {
        wall: wall.elapsed(),
        thread: thread_cpu(true) - thread,
        process: process_cpu() - process,
        cost,
        image,
    }
}

/// The camera times of `profile_field`, back to back. Each painter has its
/// own field, so each builds its own sky. A texture is made during the walk
/// that first meets it, so `walk_ns` includes `upload_ns`. The CPU columns
/// read zero on a platform without thread and process clocks. With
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
    let loader = gpu.loader().clone();
    let mut tape = Tape::default();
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
        tap::start(&loader, std::mem::take(&mut tape));
        let clock = thread_cpu(true);
        walked.layers(&mut unused, at, || {});
        let walk = thread_cpu(true) - clock;
        tape = tap::finish();
        let upload = tape.load_time;
        let first = replay(&mut gpu, size, &tape);
        let (first_wall, path) = (first.wall, path.elapsed());
        let gpu_tick = process_cpu() - tick;

        // Two more with everything warm. Keep the quickest of the three.
        let crc = libdeflater::crc32(first.image.pixels.as_flattened());
        let mut best = first;
        for _ in 0..2 {
            let again = replay(&mut gpu, size, &tape);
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
            tape.prims.len(),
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
    let loader = gpu.as_deref().map(|gpu| gpu.loader().clone());
    let mut tape = Tape::default();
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
            tap::start(loader.as_ref().unwrap(), std::mem::take(&mut tape));
            field.layers(&mut unused, at, || {});
            tape = tap::finish();
            upload = tape.load_time;
            black_box(gpu.render(size, &tape).expect("a GPU frame"));
            prims = tape.prims.len();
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

/// The saver's own path with `gpu=1`, one piece at a time. The CPU paints
/// until the device is ready. The GPU's frames then stay close to the CPU's.
/// Each portrait arrives with its texture made. A failed device hands the
/// same frame back to the CPU, which paints from then on.
#[test]
#[ignore = "needs a GPU"]
fn live_gpu_hands_over_and_back() {
    let size = frame_size();
    let crc = |image: &Raster<3>| libdeflater::crc32(image.pixels.as_flattened());
    let mut reference = Field::new(3, FieldOptions::default());
    let mut live = Field::new(3, FieldOptions::default());
    live.use_gpu();

    // Too early for a device, unless it was very quick.
    advance(&mut reference, 0.);
    advance(&mut live, 0.);
    match live.replay(size, 0.) {
        None => assert_eq!(
            crc(&live.render(size, 0.)),
            crc(&reference.render(size, 0.))
        ),
        Some(_) => println!("the device was ready for the first frame"),
    }
    let gate = live.gpu.as_ref().unwrap().gate();
    gate.loader(Duration::from_secs(10)).expect("a device");

    let (mut worst, mut most) = (0, 0.);
    for i in 0..100 {
        let at = f64::from(i) * 0.25;
        prepare(&mut reference, at);
        prepare(&mut live, at);
        for hero in live.journey.groups.iter().flat_map(|g| &g.members) {
            if let Some(portrait) = &hero.portrait {
                assert!(
                    portrait.image.texture().get().is_some(),
                    "a portrait reached a frame without its texture at {at}"
                );
            }
        }
        let cpu = reference.render(size, at);
        let gpu = live.replay(size, at).expect("a GPU frame");
        let (mut over, mut max) = (0_u32, 0);
        for (a, b) in cpu
            .pixels
            .as_flattened()
            .iter()
            .zip(gpu.pixels.as_flattened())
        {
            let diff = a.abs_diff(*b);
            over += u32::from(diff > 2);
            max = max.max(diff);
        }
        let over = 100. * f64::from(over) / f64::from(size[0] * size[1] * 3);
        assert!(
            max <= 8 && over < 1.,
            "{max} levels, {over:.3}% over 2 at {at}"
        );
        worst = worst.max(max);
        most = f64::max(most, over);
    }
    let GpuStats {
        frames,
        ready,
        wait,
        loads,
        load_time,
        failed,
    } = live.gpu_stats();
    println!(
        "\nready after {:.1} ms, {frames} GPU frames, {loads} textures made in frames in {:.2} ms",
        ready.as_secs_f64() * 1e3,
        load_time.as_secs_f64() * 1e3
    );
    println!(
        "waited {:.2} ms a frame for the GPU, largest difference {worst} of 255, at most {most:.3}% of channels over 2",
        wait.as_secs_f64() * 1e3 / frames as f64
    );
    assert_eq!((frames, failed), (100, 0));

    // The frame that meets the failure has already walked the field once.
    live.gpu.as_ref().unwrap().break_device();
    for i in 100..104 {
        let at = f64::from(i) * 0.25;
        prepare(&mut reference, at);
        prepare(&mut live, at);
        assert!(live.replay(size, at).is_none());
        assert_eq!(
            crc(&live.render(size, at)),
            crc(&reference.render(size, at))
        );
    }
    let after = live.gpu_stats();
    assert_eq!((after.frames, after.failed), (100, 2));
    println!(
        "after the failure: {}",
        live.gpu.as_ref().unwrap().trouble.as_deref().unwrap()
    );
    assert!(gate.loader(Duration::ZERO).is_none());
}

/// One frame's row from the saver's painter, open until the next tick.
struct Painted {
    frame: u32,
    from: Duration,
    thread: Duration,
    elapsed: Duration,
    paint: Duration,
    gpu: GpuStats,
}

/// Fly 45 seconds through the job the saver's worker runs for each frame:
/// `Painter::prepare` paints and encodes, portraits arrive from their own
/// thread, and with `gpu=1` the GPU takes over when its device is ready.
/// Nothing is written to a terminal. The process clock runs from the start
/// of a frame to the next tick, so it counts the portrait thread, the
/// device thread and a driver's threads. The GPU columns are running totals.
/// `gpu_wait_ns` is the time this thread waited for the GPU's frames.
fn fly_painter(painter: &str, pane: [u32; 2], hz: u32, settings: &[String]) {
    let period = Duration::from_secs_f64(1. / f64::from(hz));
    let args = settings.iter().map(String::as_str);
    let mut worker = Painter::new(Config::parse(args).unwrap(), None);
    let mut spare = Vec::new();
    let mut open: Option<Painted> = None;
    let mut next = Instant::now();
    let close = |row: Painted| {
        println!(
            "{painter},{},{},{},{},{},{},{},{},{}",
            row.frame,
            (process_cpu() - row.from).as_nanos(),
            row.thread.as_nanos(),
            row.elapsed.as_nanos(),
            row.paint.as_nanos(),
            row.gpu.frames,
            row.gpu.loads,
            row.gpu.load_time.as_nanos(),
            row.gpu.wait.as_nanos()
        );
    };
    for frame in 0..45 * hz {
        let now = Instant::now();
        while next <= now {
            next += period;
        }
        thread::sleep(next - now);
        if let Some(row) = open.take() {
            close(row);
        }
        let request = Request {
            layer: Layer::Composite,
            at: f64::from(frame) / f64::from(hz),
            viewport: pane,
            id: 2 + (frame & 1),
            initial: frame == 0,
            crowd_fade: 0.,
        };
        let (from, clock, wall) = (process_cpu(), thread_cpu(true), Instant::now());
        let upload = worker.prepare(request, std::mem::take(&mut spare)).unwrap();
        open = Some(Painted {
            frame,
            from,
            thread: thread_cpu(true) - clock,
            elapsed: wall.elapsed(),
            paint: upload.paint,
            gpu: upload.gpu,
        });
        // A shared frame becomes a kernel object only when it is published.
        spare = upload.bytes;
    }
    thread::sleep(next + period - Instant::now());
    close(open.unwrap());
}

/// `HUBBLE_GPU_PANE`, `HUBBLE_GPU_SCALE` and `HUBBLE_GPU_HZ` as above.
/// `HUBBLE_GPU_FORMAT` sets the encoding, `shm` by default, and
/// `HUBBLE_GPU_FIRST` the setting that flies first, `cpu` by default.
#[test]
#[ignore = "manual comparison, needs a GPU"]
fn fly_live_painter() {
    let read = |name: &str, default: &str| env::var(name).unwrap_or_else(|_| default.to_owned());
    let pane = read("HUBBLE_GPU_PANE", "2916x1705");
    let (w, h) = pane.split_once('x').expect("a pane like 2916x1705");
    let pane = [w.parse().unwrap(), h.parse().unwrap()];
    let hz: u32 = read("HUBBLE_GPU_HZ", "60").parse().unwrap();
    let settings = |gpu: u8| {
        vec![
            "scene=field".to_owned(),
            "seed=3".to_owned(),
            format!("scale={}", read("HUBBLE_GPU_SCALE", "0.375")),
            format!("format={}", read("HUBBLE_GPU_FORMAT", "shm")),
            format!("fps={hz}"),
            format!("gpu={gpu}"),
        ]
    };
    println!(
        "\npainter,frame,tick_ns,thread_ns,elapsed_ns,paint_ns,gpu_frames,gpu_loads,gpu_load_ns,gpu_wait_ns"
    );
    let order = if read("HUBBLE_GPU_FIRST", "cpu") == "gpu" {
        [1, 0]
    } else {
        [0, 1]
    };
    for gpu in order {
        fly_painter(["cpu", "gpu"][usize::from(gpu)], pane, hz, &settings(gpu));
    }
}
