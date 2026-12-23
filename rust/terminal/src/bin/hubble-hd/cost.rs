//! Reproduce the frame comparison without a PTY or a running clock.
//! See docs/rendering-decisions.md for the controls and interpretation.
use crate::scene::Scene;
use kitty_graphics::Encoder;
use std::{hint::black_box, time::Instant};

/// The same camera samples as docs/data/filtered-glow.csv. Keep output and
/// checksums outside the painting interval. No terminal or encoder involved.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "manual release-mode painting profile, no timing assertions"]
fn profile_filtered_paint() {
    use crate::{
        camera::{grid, samples},
        config::SceneKind,
        trace::thread_cpu,
    };
    let mut rows = Vec::with_capacity(384);
    for scale in [0.375, 0.5] {
        let size = samples(grid([2916, 1705], 1.), scale);
        for (name, kind) in [("stars", SceneKind::Stars), ("pass", SceneKind::Pass)] {
            let mut scene = Scene::new(3, kind);
            black_box(scene.filtered(size, 7., 0.));
            for i in 0..96 {
                let at = 0.125 + 0.25 * f64::from(i);
                let start = Instant::now();
                let cpu = thread_cpu(true);
                let image = black_box(scene.filtered(size, at, 0.));
                let cpu_ns = (thread_cpu(true) - cpu).as_nanos();
                let wall_ns = start.elapsed().as_nanos();
                let rgb = image.pixels.as_flattened();
                assert_eq!(rgb.len(), (size[0] * size[1] * 3) as usize);
                rows.push((name, size, at, cpu_ns, wall_ns, libdeflater::crc32(rgb)));
            }
        }
    }
    println!("\nscene,width,height,seed,camera_s,cpu_ns,wall_ns,rgb_crc32");
    for (name, [w, h], at, cpu, wall, checksum) in rows {
        println!("{name},{w},{h},3,{at},{cpu},{wall},{checksum:08x}");
    }
}

/// Exercise each encoding at identical camera times. Open the
/// advertised name as a receiver would, including the unlink before release.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn shared_images_match_decoded_png() {
    for scene in ["scene=flight", "scene=pass"] {
        compare_pixels(scene);
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn shared_indexed_png_matches_inline_after_reuse_and_resize() {
    use crate::{
        config::{Config, Format},
        paint::{Layer, Painter, Request},
    };
    let mut painters = ["format=png8", "format=shm-png8"].map(|format| {
        let args = ["mode=filtered", "scene=stars", "seed=3", format, "--trace"];
        Painter::new(Config::parse(args.into_iter()).unwrap(), None)
    });
    for (i, viewport) in [[320, 200], [320, 200], [512, 260], [260, 120]]
        .into_iter()
        .enumerate()
    {
        let request = Request {
            at: i as f64,
            id: 2,
            viewport,
            layer: Layer::Composite,
            crowd_fade: 0.,
            initial: i == 0,
        };
        let [direct, local] = painters
            .each_mut()
            .map(|p| p.prepare(request, Vec::new()).unwrap());
        assert_eq!(local.size, direct.size);
        assert!(direct.png8_crc32.is_some());
        assert_eq!(local.png8_crc32, direct.png8_crc32);
        let expected = inline_png(&direct.bytes);
        assert_eq!(&expected[37..41], b"PLTE");
        assert_eq!(read_shared(local, Format::ShmPng8), expected);
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn inline_png(bytes: &[u8]) -> Vec<u8> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    std::str::from_utf8(bytes)
        .unwrap()
        .split_terminator("\x1b\\")
        .flat_map(|cmd| STANDARD.decode(cmd.split_once(';').unwrap().1).unwrap())
        .collect()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn compare_pixels(scene: &str) {
    use crate::{
        config::{Config, Format},
        paint::{Layer, Painter, Request},
    };
    let painter = |format, stored: bool| {
        let args = ["mode=filtered", "scale=0.375", format, scene, "--trace"];
        let options = args.into_iter().chain(stored.then_some("--stored-blocks"));
        Painter::new(Config::parse(options).unwrap(), None)
    };
    let mut painters = [
        painter("format=png", false),
        painter("format=shm", false),
        painter("format=shm-zlib", false),
        painter("format=shm-zlib", true),
    ];
    for at in [0., 3.6, 11.5, 17., 23.95] {
        let job = Request {
            at,
            id: 2,
            viewport: [2916, 1705],
            layer: Layer::Composite,
            crowd_fade: 0.,
            initial: false,
        };
        let [png, raw, compressed, stored] = painters
            .each_mut()
            .map(|p| p.prepare(job, Vec::new()).unwrap());
        assert_eq!(png.size, raw.size);
        assert_eq!(png.size, compressed.size);
        assert_eq!(png.size, stored.size);
        let [width, height] = raw.size.map(|v| v as usize);
        let stride = width * 3;
        let data = inline_png(&png.bytes);
        // This encoder produces a single IDAT just after the 13-byte IHDR.
        assert_eq!(&data[37..41], b"IDAT");
        let end = 41 + u32::from_be_bytes(data[33..37].try_into().unwrap()) as usize;
        let mut rows = vec![0; height * (stride + 1)];
        assert_eq!(
            libdeflater::Decompressor::new()
                .zlib_decompress(&data[41..end], &mut rows)
                .unwrap(),
            rows.len()
        );
        let pixels = read_shared(raw, Format::Shm);
        for (frame, verbatim) in [(compressed, false), (stored, true)] {
            let packed = read_shared(frame, Format::ShmZlib);
            let mut decoded = vec![0; height * stride];
            assert_eq!(
                libdeflater::Decompressor::new()
                    .zlib_decompress(&packed, &mut decoded)
                    .unwrap(),
                decoded.len()
            );
            assert_eq!(decoded, pixels);
            if verbatim {
                // A successful round trip alone wouldn't catch a level 1 encoder.
                // Skip the zlib header and step over each stored block to Adler-32.
                let mut block = &packed[2..];
                loop {
                    assert_eq!(block[0] & 0b110, 0, "expected a stored DEFLATE block");
                    let last = block[0] & 1 != 0;
                    let size = u16::from_le_bytes([block[1], block[2]]) as usize;
                    block = &block[5 + size..];
                    if last {
                        break;
                    }
                }
                assert_eq!(block.len(), 4);
            } else {
                assert!(packed.len() < pixels.len());
            }
        }
        for (row, expected) in rows
            .chunks_exact_mut(stride + 1)
            .zip(pixels.chunks_exact(stride))
        {
            assert_eq!(row[0], 1);
            for i in 4..=stride {
                row[i] = row[i].wrapping_add(row[i - 3]);
            }
            assert_eq!(&row[1..], expected);
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn read_shared(upload: crate::paint::Upload, format: crate::config::Format) -> Vec<u8> {
    use crate::config::Format;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use rustix::{mm, shm};
    let command = std::str::from_utf8(&upload.bytes)
        .unwrap()
        .strip_suffix("\x1b\\")
        .unwrap();
    let (header, encoded) = command.split_once(';').unwrap();
    let name = String::from_utf8(STANDARD.decode(encoded).unwrap()).unwrap();
    let frame = upload.shared.unwrap();
    let len = frame.pixel_bytes();
    if format == Format::ShmPng8 {
        assert!(header.ends_with(&format!(",t=s,S={len},f=100,q=2")));
    } else {
        assert!(header.contains(&format!(",t=s,S={len},f=24,")));
        assert_eq!(header.contains(",o=z,"), format == Format::ShmZlib);
    }
    let mut lease = frame.publish().unwrap();
    assert!(!lease.released().unwrap());
    let fd = shm::open(&name, shm::OFlags::RDONLY, shm::Mode::empty()).unwrap();
    shm::unlink(&name).unwrap();
    assert!(lease.released().unwrap());
    assert!(rustix::fs::fstat(&fd).unwrap().st_size >= len as i64);
    // SAFETY: The test owns the unlinked, fully initialized object. No
    // writer remains, and the slice is copied before unmapping.
    unsafe {
        let src = mm::mmap(
            std::ptr::null_mut(),
            len,
            mm::ProtFlags::READ,
            mm::MapFlags::SHARED,
            &fd,
            0,
        )
        .unwrap();
        let bytes = std::slice::from_raw_parts(src.cast::<u8>(), len).to_vec();
        mm::munmap(src, len).unwrap();
        bytes
    }
}

/// Compare change in light against a slow area reference. A still image
/// would have zero flicker but also lose the true motion of the disk.
#[test]
#[ignore = "manual release-mode comparison against 64 samples per pixel"]
fn compare_minification() {
    use crate::raster::{Mipmaps, Texture};
    const WIDTH: usize = 80;
    const FRAMES: usize = 25;
    let disk = crate::galaxy::spiral(3, 1024);
    let maps = Mipmaps::new(crate::galaxy::spiral(3, 1024));
    let small = maps.for_radius(WIDTH as f32 / 2.);
    let step = disk.side() as f32 / WIDTH as f32;
    let mut squared_error = [0.; 2];
    for i in 0..WIDTH * WIDTH {
        let x = (i % WIDTH) as f32 + 0.5;
        let y = ((i / WIDTH) as f32 + 0.5) * step;
        let mut previous = [[0.; 3]; 2];
        for frame in 0..FRAMES {
            let x = (x + frame as f32 / 12.) * step;
            let mut reference = [0.; 3];
            for j in 0..64 {
                let offset = |k: i32| (k as f32 - 3.5) * step / 8.;
                let sample = disk.sample(x + offset(j % 8), y + offset(j / 8));
                for k in 0..3 {
                    reference[k] += f64::from(sample[k]) / 64.;
                }
            }
            for (method, rgb) in [disk.sample(x, y), small.at(x, y)].into_iter().enumerate() {
                for k in 0..3 {
                    let error = f64::from(rgb[k]) - reference[k];
                    if frame > 0 {
                        squared_error[method] += (error - previous[method][k]).powi(2);
                    }
                    previous[method][k] = error;
                }
            }
        }
    }
    let n = WIDTH * WIDTH * 3 * (FRAMES - 1);
    let [raw, filtered] = squared_error.map(|s| (s / n as f64).sqrt());
    println!("RMS frame-change error per channel: bilinear {raw:.3}, mipmaps {filtered:.3}");
    assert!(filtered < raw);
}

#[test]
#[ignore = "manual release-mode diagnostic, no timing assertions"]
fn compare_frame_costs() {
    const N: usize = 48;
    let size = [1032, 580];
    let mut scene = Scene::new(3, crate::config::SceneKind::Flight);
    let mut encoders = [Encoder::default(), Encoder::default()];
    let mut out = Vec::new();
    let mut painting = [0.; 2];
    let mut encoding = [[0.; 2]; 2];
    let mut bytes = [[0; 2]; 2];

    for i in 0..N {
        let at = 0.25 + 0.5 * i as f64;
        // Paint each input only once. The second is the same spiral as
        // a transparent layer, before adding the cost of the retained sky.
        let start = Instant::now();
        let frame = scene.filtered(size, at, 0.);
        painting[0] += start.elapsed().as_secs_f64();
        let start = Instant::now();
        let overlay = scene.foreground(size, at);
        painting[1] += start.elapsed().as_secs_f64();
        let inputs = [frame.pixels.as_flattened(), overlay.pixels.as_flattened()];

        // Rotate order to spread cache and warmup effects across the four cases.
        for j in 0..4 {
            let case = (i + j) % 4;
            let (layer, format) = (case / 2, case % 2);
            let pixels = inputs[layer];
            out.clear();
            let start = Instant::now();
            if format == 0 {
                encoders[format].upload(&mut out, 1, size[0], size[1], pixels)
            } else {
                encoders[format].upload_png(&mut out, 1, size[0], size[1], pixels)
            }
            .unwrap();
            encoding[layer][format] += start.elapsed().as_secs_f64();
            bytes[layer][format] += black_box(&out).len();
        }
    }

    println!("layer,format,paint_ms,encode_ms,bytes_per_upload,MB_per_s_at_30");
    for (layer, source) in ["filtered_rgb", "spiral_rgba"].iter().enumerate() {
        for (format, codec) in ["zlib", "png"].iter().enumerate() {
            let mean = bytes[layer][format] as f64 / N as f64;
            println!(
                "{source},{codec},{:.3},{:.3},{mean:.0},{:.2}",
                painting[layer] * 1000. / N as f64,
                encoding[layer][format] * 1000. / N as f64,
                mean * 30. / 1e6
            );
        }
    }
}
