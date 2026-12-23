//! Exploration only. Paint the camera times of `profile_field` on the CPU,
//! then replay the same draw list on a GPU and read the frame back.
use super::{Field, FieldOptions, Raster, advance, save_upload};
use crate::{
    camera::{grid, samples},
    gpu::{Renderer, tap},
    trace::{process_cpu, thread_cpu},
};
use std::{
    env,
    path::PathBuf,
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

/// `HUBBLE_GPU_PANE` and `HUBBLE_GPU_SCALE` set the frame size, 2916x1705
/// and 0.375 by default. The CPU columns read zero on a platform without
/// thread and process clocks. With
/// `HUBBLE_PROFILE_FRAMES`, save both paintings of five poses and their
/// difference, amplified 64 times.
#[test]
#[ignore = "manual comparison, needs a GPU"]
fn profile_gpu_field() {
    let scale = env::var("HUBBLE_GPU_SCALE").map_or(0.375, |s| s.parse().unwrap());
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
        "\nadapter: {}, ready after {:.1} ms, {} x {}",
        gpu.adapter,
        start.elapsed().as_secs_f64() * 1e3,
        size[0],
        size[1]
    );
    let mut field = Field::new(3, FieldOptions::default());
    let ns = |d: Duration| d.as_nanos();
    println!(
        "camera_s,prims,draws,cpu_paint_ns,walk_ns,upload_ns,gpu_first_ns,gpu_wall_ns,gpu_thread_ns,gpu_process_ns,build_ns,submit_ns,wait_ns,copy_ns,differ_pct,over_2_pct,max_diff"
    );
    let mut tape = Vec::new();
    for i in 0..180 {
        let at = f64::from(i) * 0.25;
        advance(&mut field, at);
        while let Some(job) = field.request(at) {
            let (seed, portrait) = job.paint();
            field.install(at, seed, portrait);
        }
        let mut view = Raster::new(size);
        let clock = thread_cpu(true);
        field.layers(&mut view, at, || {});
        let paint = thread_cpu(true) - clock;

        // The same traversal without drawing. A port keeps this cost.
        let mut unused = Raster::new(size);
        tap::start(tap::Mode::Only, std::mem::take(&mut tape));
        let clock = thread_cpu(true);
        field.layers(&mut unused, at, || {});
        let walk = thread_cpu(true) - clock;
        let tap::Tape { prims, sources } = tap::finish();

        let clock = Instant::now();
        for (key, source) in &sources {
            gpu.upload(*key, source);
        }
        let upload = clock.elapsed();

        // The first replay may compile or page something in. Report it
        // and keep the quickest of three for the steady cost.
        let mut first = Duration::ZERO;
        let mut best = None;
        for round in 0..3 {
            let (wall, thread, process) = (Instant::now(), thread_cpu(true), process_cpu());
            let (image, cost) = gpu.render(size, &prims);
            let wall = wall.elapsed();
            let sample = (
                wall,
                thread_cpu(true) - thread,
                process_cpu() - process,
                cost,
                image,
            );
            if round == 0 {
                first = wall;
            }
            if best
                .as_ref()
                .is_none_or(|b: &(Duration, _, _, _, _)| wall < b.0)
            {
                best = Some(sample);
            }
        }
        let (wall, thread, process, cost, image) = best.unwrap();

        let (mut differ, mut over, mut max) = (0_u32, 0_u32, 0);
        let mut delta = Raster::<3>::new(size);
        for ((a, b), d) in view
            .pixels
            .as_flattened()
            .iter()
            .zip(image.pixels.as_flattened())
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
            "{at:.2},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{max}",
            prims.len(),
            cost.draws,
            ns(paint),
            ns(walk),
            ns(upload),
            ns(first),
            ns(wall),
            ns(thread),
            ns(process),
            ns(cost.build),
            ns(cost.submit),
            ns(cost.wait),
            ns(cost.copy),
            100. * f64::from(differ) / channels,
            100. * f64::from(over) / channels,
        );
        if let Some(dir) = &frames
            && matches!(i, 24 | 43 | 94 | 136 | 168)
        {
            png(dir.join(format!("cpu-{at:.2}.png")), &view);
            png(dir.join(format!("gpu-{at:.2}.png")), &image);
            png(dir.join(format!("diff-{at:.2}.png")), &delta);
        }
        tape = prims;
    }
}
