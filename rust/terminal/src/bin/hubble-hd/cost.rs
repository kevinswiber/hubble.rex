//! Reproduce the frame comparison without a PTY or a running clock.
//! See docs/rendering-decisions.md for the controls and interpretation.
use crate::scene::Scene;
use kitty_graphics::Encoder;
use std::{hint::black_box, time::Instant};

/// Exercise both complete encodings at identical camera times. Open the
/// advertised name as a receiver would, including the unlink before release.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn shared_images_match_decoded_png() {
    use crate::{
        config::Config,
        paint::{Layer, Painter, Request},
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    use rustix::{mm, shm};
    let mut painters = ["format=png", "format=shm"].map(|format| {
        let config = Config::parse(["mode=filtered", "scale=0.375", format].into_iter()).unwrap();
        Painter::new(config, None)
    });
    for at in [0., 3.6, 11.5, 17., 23.95] {
        let job = Request {
            at,
            id: 2,
            viewport: [2916, 1705],
            layer: Layer::Composite,
            initial: false,
        };
        let [png, mut raw] = painters
            .each_mut()
            .map(|p| p.prepare(job, Vec::new()).unwrap());
        assert_eq!(png.size, raw.size);
        let [width, height] = raw.size.map(|v| v as usize);
        let stride = width * 3;
        let payload = |command: &str| STANDARD.decode(command.split_once(';').unwrap().1).unwrap();
        let data: Vec<u8> = std::str::from_utf8(&png.bytes)
            .unwrap()
            .split_terminator("\x1b\\")
            .flat_map(payload)
            .collect();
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
        let name = String::from_utf8(payload(
            std::str::from_utf8(&raw.bytes)
                .unwrap()
                .strip_suffix("\x1b\\")
                .unwrap(),
        ))
        .unwrap();
        let mut lease = raw.shared.take().unwrap().publish().unwrap();
        assert!(!lease.released().unwrap());
        let fd = shm::open(&name, shm::OFlags::RDONLY, shm::Mode::empty()).unwrap();
        shm::unlink(&name).unwrap();
        assert!(lease.released().unwrap());
        let len = height * stride;
        assert!(rustix::fs::fstat(&fd).unwrap().st_size >= len as i64);
        // SAFETY: The test owns the unlinked, fully initialized object. No
        // writer remains, and the slice is copied before unmapping.
        let pixels = unsafe {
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
        };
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

#[test]
#[ignore = "manual release-mode diagnostic, no timing assertions"]
fn compare_frame_costs() {
    const N: usize = 48;
    let size = [1032, 580];
    let mut scene = Scene::new(3, false);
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
        let frame = scene.filtered(size, at);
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
