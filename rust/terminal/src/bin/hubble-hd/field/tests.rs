use super::*;
use crate::pass::EXIT;

/// Keep these projections independent of the time a worker needs for a
/// portrait. They exercise the same path a slow worker takes at startup.
fn advance(field: &mut Field, at: f64) {
    field.course.advance(at, &field.options);
    field.journey.advance(at, &field.options);
    field.previews(at);
}

fn change(a: &Raster<3>, b: &Raster<3>) -> u64 {
    a.pixels
        .as_flattened()
        .iter()
        .zip(b.pixels.as_flattened())
        .map(|(x, &y)| u64::from(x.abs_diff(y)))
        .sum()
}

#[test]
fn start_portraits_on_wall_time_and_blend_on_camera_time() {
    for (speed, horizon) in [(0.05, 6.3), (1., 12.), (4., 16.)] {
        let mut field = Field::new(
            3,
            FieldOptions {
                speed,
                ..FieldOptions::default()
            },
        );
        field.journey.advance(0., &field.options);
        field.journey.groups.truncate(1);
        field.journey.groups[0].entry = 24.;
        let start = 24. - horizon;
        assert!(field.request(start - 0.01).is_none());
        let job = field.request(start).unwrap();
        let image = || Mipmaps::new(Raster::new([8, 8]));
        field.install(start + 0.1, job.seed, image());
        let hero = &field.journey.groups[0].members[0];
        assert_eq!(hero.portrait.as_ref().unwrap().since, 18.);

        // A slower worker must still start the blend at zero opacity.
        field.install(20., job.seed, image());
        let hero = &field.journey.groups[0].members[0];
        assert_eq!(hero.portrait.as_ref().unwrap().since, 20.);
    }
}

#[test]
fn the_first_frame_and_a_sparse_clock_always_have_hosts() {
    let mut field = Field::new(3, FieldOptions::default());
    advance(&mut field, 0.);
    let first = field.render([192, 99], 0.);
    assert!(field.journey.groups[0].members.len() > 1);
    advance(&mut field, 0.);
    assert_eq!(change(&first, &field.render([192, 99], 0.)), 0);

    let options = FieldOptions {
        group: 1,
        space: 0.05,
        speed: 4.,
        through: 0.,
        enter: 0.8,
        crowd: 0.,
        stars: 0,
        companions: 0.,
        novae: 0.,
        ..FieldOptions::default()
    };
    let mut field = Field::new(3, options);
    // Simulate one delivered frame a second with the camera at 4x.
    for tick in 1..=16 {
        let t = tick as f64 * options.speed;
        advance(&mut field, t);
        let image = field.render([96, 54], t);
        assert!(
            image.pixels.iter().filter(|&&p| p != [0; 3]).count() > 100,
            "{t}"
        );
    }
}

#[test]
fn turns_cohort_changes_and_close_passes_are_continuous_across_resizes() {
    let mut field = Field::new(
        3,
        FieldOptions {
            hold: 1.,
            swing: 1.,
            ..FieldOptions::default()
        },
    );
    let size = [172, 101];
    advance(&mut field, 0.);
    let entry = field.journey.groups[0].entry;
    let mut last = field.render(size, 0.);
    // Include the first group, a turn, both background cohort boundaries,
    // passage exit, and the old controlled flight's loop boundary.
    for t in [1., 2., 5.5, entry, entry + 1., 13., entry + EXIT, 24., 131.] {
        advance(&mut field, t - 1e-6);
        let before = field.render(size, t - 1e-6);
        assert!(change(&before, &last) > 1000, "{t}");
        advance(&mut field, t + 1e-6);
        let after = field.render(size, t + 1e-6);
        let delta = change(&before, &after);
        assert!(delta < 500, "{t} {delta}");
        let _resized = field.render([67, 91], t + 1e-6);
        assert_eq!(change(&after, &field.render(size, t + 1e-6)), 0);
        last = after;
    }
}

/// Sample the same field at the same poses regardless of CPU speed. Finish
/// each portrait before advancing the clock and account for it separately.
/// A real run prepares these on another thread and may show a preview longer.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "manual release-mode field profile, no timing assertions"]
fn profile_field() {
    use crate::{
        camera::{grid, samples},
        trace::thread_cpu,
    };
    use std::{env, fs::File, io::Write, path::PathBuf, time::Duration};
    let size = samples(grid([2916, 1705], 1.), 0.375);
    let detail = env::var("HUBBLE_PROFILE_DETAIL").unwrap_or_else(|_| "2".into());
    let detail = detail.parse().expect("choose detail 0, 1 or 2");
    assert!(detail <= 2);
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let mut field = Field::new(
        3,
        FieldOptions {
            detail,
            ..FieldOptions::default()
        },
    );
    let clock = || thread_cpu(true);
    let ns = |d: Duration| d.as_nanos();
    println!(
        "\ncamera_s,plan_ns,portrait_ns,portraits,sky_ns,galaxies_ns,passage_ns,stars_ns,rgb_crc32,detail"
    );
    for i in 0..180 {
        let at = f64::from(i) * 0.25;
        let start = clock();
        advance(&mut field, at);
        let planned = clock();
        let mut jobs = 0;
        while let Some(job) = field.request(at) {
            let (seed, portrait) = job.paint();
            field.install(at, seed, portrait);
            jobs += 1;
        }
        let ready = clock();
        let mut view = Raster::new(size);
        let mut ends = [Duration::ZERO; 3];
        let mut marks = ends.iter_mut();
        let paint = clock();
        field.layers(&mut view, at, || *marks.next().unwrap() = clock());
        let end = clock();
        let [sky, groups, pass] = ends;
        let crc = libdeflater::crc32(view.pixels.as_flattened());
        println!(
            "{at:.2},{},{},{jobs},{},{},{},{},{crc:08x},{detail}",
            ns(planned - start),
            ns(ready - planned),
            ns(sky - paint),
            ns(groups - sky),
            ns(pass - groups),
            ns(end - pass)
        );
        // Optional lossless stills from the same poses. Leave any
        // pre-existing output alone and keep file I/O outside timing.
        if let Some(dir) = &frames
            && matches!(i, 24 | 43 | 94 | 136 | 168)
        {
            let mut file =
                File::create_new(dir.join(format!("field-{at:.2}-{detail}.ppm"))).unwrap();
            writeln!(file, "P6\n{} {}\n255", size[0], size[1]).unwrap();
            file.write_all(view.pixels.as_flattened()).unwrap();
        }
    }
}
