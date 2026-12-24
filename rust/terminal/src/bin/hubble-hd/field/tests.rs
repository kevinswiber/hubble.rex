use super::*;
use crate::pass::EXIT;
use std::{env, path::PathBuf};

mod focus;
#[cfg(feature = "gpu")]
mod gpu;
mod tones;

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

const PHONE_POSES: [u32; 9] = [0, 24, 43, 50, 94, 136, 168, 220, 239];

fn prepare_at(field: &mut Field, at: f64) {
    advance(field, at);
    while let Some(job) = field.request(at) {
        let (seed, portrait) = job.paint();
        field.install(at, seed, portrait);
    }
}

fn save_upload(path: PathBuf, bytes: &[u8]) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::{fs::File, io::Write};
    let mut file = File::create_new(path).unwrap();
    for chunk in std::str::from_utf8(bytes)
        .unwrap()
        .split_terminator("\x1b\\")
    {
        let encoded = chunk.split_once(';').unwrap().1;
        file.write_all(&STANDARD.decode(encoded).unwrap()).unwrap();
    }
}

fn phone_samples() -> impl Iterator<Item = (u32, Raster<3>, Raster<3>)> {
    use crate::camera::{grid, samples};
    let size = samples(grid([1219, 2205], 1.), 0.25);
    let mut field = Field::new(3, FieldOptions::default());
    (0..240).filter_map(move |quarter| {
        let at = f64::from(quarter) / 4.;
        prepare_at(&mut field, at);
        if !PHONE_POSES.contains(&quarter) {
            return None;
        }
        let original = field.render(size, at);
        let next = at + 1. / 30.;
        advance(&mut field, next);
        Some((quarter, original, field.render(size, next)))
    })
}

/// The palette stays fixed at runtime. Refit it offline on just four poses,
/// leaving the other five and all neighboring frames for evaluation.
#[test]
#[ignore = "offline palette calibration from the phone field"]
fn fit_phone_palette() {
    use std::{fs::File, io::Write};
    let samples = phone_samples()
        .filter(|(q, _, _)| matches!(q, 0 | 50 | 94 | 168))
        .flat_map(|(_, view, _)| view.pixels);
    let colors = crate::palette::fit(samples);
    if let Some(path) = env::var_os("HUBBLE_PALETTE_FILE") {
        File::create_new(path)
            .unwrap()
            .write_all(colors.as_flattened())
            .unwrap();
    } else {
        assert_eq!(colors, crate::palette::Palette::COLORS);
    }
}

/// Compare the same pixels in both encodings. Also compare the change
/// across a 30 Hz step so a small still error cannot conceal a flicker.
#[test]
#[ignore = "manual fixed-pose comparison of inline colors and bytes"]
fn compare_phone_palette() {
    use crate::palette::Palette;
    use kitty_graphics::Encoder;
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let mut palette = Palette::new();
    let mut encoder = Encoder::default();
    let mut full = Vec::new();
    let mut indexed = Vec::new();
    println!("\ncamera_s,png_bytes,png8_bytes,rms_channel,abs_gt_8_pct,rms_change_error");
    for (quarter, view, neighbor) in phone_samples() {
        let [w, h] = view.size;
        let n = f64::from(w * h * 3);
        let at = f64::from(quarter) / 4.;
        let mut quantize = |rgb: &[u8]| {
            let mut indices = rgb.to_vec();
            let ids = palette.indices(&mut indices, w);
            let changes: Vec<_> = ids
                .iter()
                .flat_map(|&i| Palette::COLORS[usize::from(i)])
                .zip(rgb)
                .map(|(a, &b)| i32::from(a) - i32::from(b))
                .collect();
            indices.truncate(rgb.len() / 3);
            (indices, changes)
        };
        let rgb = view.pixels.into_flattened();
        let (ids, first) = quantize(&rgb);
        let (_, second) = quantize(neighbor.pixels.as_flattened());
        full.clear();
        indexed.clear();
        encoder.upload_png(&mut full, 2, w, h, &rgb).unwrap();
        encoder
            .upload_indexed_png(&mut indexed, 2, w, h, &ids, Palette::COLORS)
            .unwrap();
        let squares: f64 = first.iter().map(|v| f64::from(v * v)).sum();
        let over = first.iter().filter(|v| v.abs() > 8).count();
        let diff: f64 = first
            .iter()
            .zip(second)
            .map(|(a, b)| f64::from((a - b).pow(2)))
            .sum();
        println!(
            "{at:.2},{},{},{:.3},{:.3},{:.3}",
            full.len(),
            indexed.len(),
            (squares / n).sqrt(),
            100. * over as f64 / n,
            (diff / n).sqrt()
        );
        if let Some(dir) = &frames {
            for (name, bytes) in [("png", &full), ("png8", &indexed)] {
                save_upload(dir.join(format!("{name}-{at:.2}.png")), bytes);
            }
        }
    }
}

/// The live runs skipped different ticks. Price both PNG8 uploads at the
/// same camera time with the same portraits and no terminal or network.
#[test]
#[ignore = "manual fixed-pose comparison of phone scales"]
fn compare_phone_scales() {
    use crate::{
        camera::{grid, samples},
        palette::Palette,
    };
    use kitty_graphics::Encoder;
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let sizes = [0.25, 0.21875].map(|scale| samples(grid([1219, 2070], 1.), scale));
    assert_eq!(sizes, [[297, 505], [260, 441]]);
    let mut field = Field::new(3, FieldOptions::default());
    let mut palette = Palette::new();
    let mut encoder = Encoder::default();
    let mut upload = Vec::new();
    println!("\ncamera_s,bytes_0.25,bytes_0.21875");
    for quarter in 0..240 {
        let at = f64::from(quarter) / 4.;
        prepare_at(&mut field, at);
        let [reference, smaller] = sizes.map(|[w, h]| {
            let mut pixels = field.render([w, h], at).pixels.into_flattened();
            let ids = palette.indices(&mut pixels, w);
            upload.clear();
            encoder
                .upload_indexed_png(&mut upload, 2, w, h, ids, Palette::COLORS)
                .unwrap();
            if let Some(dir) = &frames
                && PHONE_POSES.contains(&quarter)
            {
                save_upload(dir.join(format!("{w}-{at:.2}.png")), &upload);
            }
            upload.len()
        });
        println!("{at:.2},{reference},{smaller}");
    }
}

fn indexed_checksum(size: Size, indices: &[u8]) -> u32 {
    palette_checksum(size, indices, crate::palette::Palette::COLORS)
}

fn palette_checksum(size: Size, indices: &[u8], colors: &[[u8; 3]]) -> u32 {
    let mut crc = libdeflater::Crc::new();
    crc.update(&size[0].to_be_bytes());
    crc.update(&size[1].to_be_bytes());
    crc.update(colors.as_flattened());
    crc.update(indices);
    crc.sum()
}

/// Use the same camera clock as the paired 30 Hz renders. Each density
/// needs its own field because the sky caches whole birth cohorts.
#[test]
#[ignore = "manual comparison of fixed background densities at the tablet size"]
fn compare_tablet_density() {
    use crate::{
        camera::{grid, samples},
        palette::Palette,
    };
    use kitty_graphics::Encoder;
    use std::time::Duration;

    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let size @ [w, h] = samples(grid([1600, 2160], 1.), 0.21875);
    assert_eq!(size, [291, 394]);
    let period = Duration::from_secs_f64(1. / 30.);
    let mut palette = Palette::new();
    let mut encoder = Encoder::default();
    let mut upload = Vec::new();
    println!("\ncamera_tick,crowd_pct,png8_crc32,inline_bytes,rgb_white,png8_white,png8_black");
    for percent in [100_u8, 75, 50] {
        let mut field = Field::new(
            3,
            FieldOptions {
                crowd: f32::from(percent) / 100.,
                ..FieldOptions::default()
            },
        );
        for slot in 0..898 {
            let at = (period * slot).as_secs_f64();
            prepare_at(&mut field, at);
            let view = field.render(size, at);
            let white = view.pixels.iter().filter(|&&p| p == [255; 3]).count();
            let mut rgb = view.pixels.into_flattened();
            let ids = palette.indices(&mut rgb, w);
            let count = |color: [u8; 3]| {
                ids.iter()
                    .filter(|&&i| Palette::COLORS[usize::from(i)] == color)
                    .count()
            };
            upload.clear();
            encoder
                .upload_indexed_png(&mut upload, 2, w, h, ids, Palette::COLORS)
                .unwrap();
            println!(
                "{slot},{percent},{},{},{white},{},{}",
                indexed_checksum(size, ids),
                upload.len(),
                count([255; 3]),
                count([0; 3])
            );
            if let Some(dir) = &frames
                && matches!(slot, 74 | 180 | 390 | 490 | 630 | 705 | 771 | 840)
            {
                save_upload(dir.join(format!("sky-{slot}-{percent}.png")), &upload);
            }
        }
    }
}

/// Recreate the 898 poses in an uninterrupted tablet flight. Add one
/// independently painted midpoint between poses in the two playback clips.
/// A separate 60 Hz clock would shift even poses by a nanosecond per slot.
#[test]
#[ignore = "manual indexed replay at the iPad handoff size"]
fn replay_tablet_motion() {
    use crate::{
        camera::{grid, samples},
        palette::Palette,
    };
    use kitty_graphics::Encoder;
    use std::time::Duration;

    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let size @ [w, h] = samples(grid([1600, 2160], 1.), 0.25);
    assert_eq!(size, [333, 450]);
    let mut field = Field::new(3, FieldOptions::default());
    let mut palette = Palette::new();
    let mut encoder = Encoder::default();
    let mut upload = Vec::new();
    let period = Duration::from_secs_f64(1. / 30.);
    println!("\nframe,scheduled_ns,png8_crc32,inline_bytes");
    for slot in 0..898 {
        let clip = (60..240).contains(&slot) || (360..540).contains(&slot);
        for half in 0..=u32::from(clip) {
            let frame = slot * 2 + half;
            let time = period * frame / 2;
            let at = time.as_secs_f64();
            prepare_at(&mut field, at);
            let mut pixels = field.render(size, at).pixels.into_flattened();
            let ids = palette.indices(&mut pixels, w);
            upload.clear();
            encoder
                .upload_indexed_png(&mut upload, 2, w, h, ids, Palette::COLORS)
                .unwrap();
            println!(
                "{frame},{},{},{}",
                time.as_nanos(),
                indexed_checksum(size, ids),
                upload.len()
            );
            if let Some(dir) = &frames {
                save_upload(dir.join(format!("tablet-{frame:04}.png")), &upload);
            }
        }
    }
}

/// Isolate sampling time from portrait readiness. Use the same prepared
/// field for all three views before advancing the camera to the next slot.
#[test]
#[ignore = "manual PNG8 replay of the 30 Hz phone handoff"]
fn compare_phone_clocks() {
    use crate::{
        camera::{grid, samples},
        palette::Palette,
    };
    use std::time::Duration;

    let size = samples(grid([1219, 2070], 1.), 0.25);
    let mut field = Field::new(3, FieldOptions::default());
    let mut palette = Palette::new();
    let period = Duration::from_secs_f64(1. / 30.);
    println!(
        "\nslot,scheduled_ns,pose_us,scheduled_crc32,trace_crc32,ideal_crc32,trace_pixels,ideal_pixels"
    );
    for slot in 0..779 {
        let scheduled = period * slot;
        let at = scheduled.as_secs_f64();
        let pose_us = (at * 1e6).round() as u64;
        prepare_at(&mut field, at);
        let mut rgb = field.render(size, at).pixels.into_flattened();
        let reference = palette.indices(&mut rgb, size[0]);
        let mut sample = |t| {
            let mut pixels = field.render(size, t).pixels.into_flattened();
            let indices = palette.indices(&mut pixels, size[0]);
            let changed = indices
                .iter()
                .zip(reference)
                .filter(|(a, b)| a != b)
                .count();
            (indexed_checksum(size, indices), changed)
        };
        let (trace, trace_pixels) = sample(Duration::from_micros(pose_us).as_secs_f64());
        let (ideal, ideal_pixels) = sample(f64::from(slot) / 30.);
        println!(
            "{slot},{},{pose_us},{},{trace},{ideal},{trace_pixels},{ideal_pixels}",
            scheduled.as_nanos(),
            indexed_checksum(size, reference)
        );
    }
}

/// Compare both the image and the signed change to the next image.
/// A dimmer star and a star that flickers have different effects here.
fn scale_errors(pane: Size, now: &[Raster<3>; 2], next: &[Raster<3>; 2]) -> [f64; 5] {
    use crate::quality::pane_sample;
    let [w, h] = pane;
    let mut squares = [0_u64; 4];
    let mut over = 0_u64;
    for y in 0..h {
        for x in 0..w {
            let pixel = |view: &Raster<3>| pane_sample(view, pane, x, y).map(i32::from);
            let [a, b] = now.each_ref().map(pixel);
            let [c, d] = next.each_ref().map(pixel);
            for i in 0..3 {
                let error = a[i] - b[i];
                let left = c[i] - a[i];
                let right = d[i] - b[i];
                over += u64::from(error.abs() > 8);
                for (sum, value) in squares.iter_mut().zip([error, left, right, left - right]) {
                    *sum += u64::from(value.unsigned_abs()).pow(2);
                }
            }
        }
    }
    let n = f64::from(w) * f64::from(h) * 3.;
    let [image, left, right, motion] = squares.map(|sum| (sum as f64 / n).sqrt());
    [image, 100. * over as f64 / n, left, right, motion]
}

#[test]
fn scale_errors_distinguish_fixed_offsets_from_opposite_motion() {
    let flat = |w, level| Raster {
        size: [w, 2],
        pixels: vec![[level; 3]; w as usize * 2],
    };
    let a = [flat(3, 10), flat(2, 18)];
    let b = [flat(3, 14), flat(2, 22)];
    let c = [flat(3, 10), flat(2, 26)];
    assert_eq!(scale_errors([8, 5], &a, &b), [8., 0., 4., 4., 0.]);
    assert_eq!(scale_errors([8, 5], &c, &b), [16., 100., 4., 4., 8.]);
}

/// Complete portraits synchronously so both sizes use the same textures.
#[test]
#[ignore = "manual fixed-pose and 60 Hz step comparison of desktop scales"]
fn compare_desktop_scales() {
    use crate::{
        camera::{grid, samples},
        quality::PANE,
    };
    use kitty_graphics::Encoder;
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let sizes = [0.375, 0.333].map(|scale| samples(grid(PANE, 1.), scale));
    assert_eq!(sizes, [[759, 444], [674, 394]]);
    let mut field = Field::new(3, FieldOptions::default());
    let mut encoder = Encoder::default();
    println!(
        "\ncamera_s,rms_channel,abs_gt_8_pct,rms_step_375,rms_step_333,rms_step_difference,crc_375,crc_333"
    );
    for quarter in 0..180 {
        let at = f64::from(quarter) / 4.;
        prepare_at(&mut field, at);
        if !matches!(quarter, 24 | 43 | 72 | 94 | 100 | 104 | 108 | 136 | 168) {
            continue;
        }
        let now = sizes.map(|size| field.render(size, at));
        let after = at + 1. / 60.;
        advance(&mut field, after);
        let next = sizes.map(|size| field.render(size, after));
        let [rms, pct, a, b, diff] = scale_errors(PANE, &now, &next);
        let [left, right] = now
            .each_ref()
            .map(|view| libdeflater::crc32(view.pixels.as_flattened()));
        println!("{at:.2},{rms:.3},{pct:.3},{a:.3},{b:.3},{diff:.3},{left:08x},{right:08x}");
        if let Some(dir) = &frames {
            for view in now {
                let [w, h] = view.size;
                let mut upload = Vec::new();
                encoder
                    .upload_png(&mut upload, 2, w, h, view.pixels.as_flattened())
                    .unwrap();
                save_upload(dir.join(format!("{w}-{at:.2}.png")), &upload);
            }
        }
    }
}

#[test]
fn release_only_fully_faded_portraits_without_passage() {
    let mut field = Field::new(
        3,
        FieldOptions {
            through: 0.,
            enter: 0.5,
            ..FieldOptions::default()
        },
    );
    field.journey.advance(0., &field.options);
    let group = &mut field.journey.groups[0];
    group.entry = 0.;
    group.members[0].ratio = 1.;
    let seed = group.members[0].seed;
    field.install(0., seed, Mipmaps::new(Raster::new([8, 8])));
    // Radius doubles every six camera seconds, passing 1.45 between 9 and 10.
    field.journey.advance(9., &field.options);
    assert!(field.journey.groups[0].members[0].portrait.is_some());
    field.journey.advance(10., &field.options);
    let hero = &field.journey.groups[0].members[0];
    assert_eq!(hero.seed, seed);
    assert!(hero.portrait.is_none());
    assert!(field.request(10.).is_none_or(|job| job.seed != seed));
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
    profile_pane([2916, 1705], 0.375);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "manual field profile at the iPad handoff size"]
fn profile_tablet_field() {
    profile_pane([1600, 2160], 0.25);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn profile_pane(pane: Size, scale: f64) {
    use crate::{
        camera::{grid, samples},
        trace::thread_cpu,
    };
    use std::{env, fs::File, io::Write, path::PathBuf, time::Duration};
    let size = samples(grid(pane, 1.), scale);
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

#[test]
fn fixed_pose_field_colors() {
    // Keep the preview path independent of portrait worker scheduling.
    let mut field = Field::new(3, FieldOptions::default());
    for (at, expected) in [
        (
            0.,
            [
                [89600, 72349, 60529],
                [62032, 45205, 39767],
                [90807, 74802, 67779],
                [56636, 43867, 37191],
            ],
        ),
        (
            25.,
            [
                [342283, 306021, 304106],
                [355401, 317440, 313651],
                [160606, 139588, 141826],
                [101084, 84997, 83843],
            ],
        ),
    ] {
        advance(&mut field, at);
        let image = field.render([192, 100], at);
        let mut sums = [[0u32; 3]; 4];
        for (i, pixel) in image.pixels.iter().enumerate() {
            let quadrant = (i / 192 / 50) * 2 + (i % 192 / 96);
            for (sum, value) in sums[quadrant].iter_mut().zip(pixel) {
                *sum += u32::from(*value);
            }
        }
        // Allow small cross-platform rounding differences in the RGB totals.
        for (actual, reference) in sums
            .into_iter()
            .flatten()
            .zip(expected.into_iter().flatten())
        {
            assert!(
                actual.abs_diff(reference) <= reference / 50,
                "pose {at}: {sums:?}"
            );
        }
    }
}
