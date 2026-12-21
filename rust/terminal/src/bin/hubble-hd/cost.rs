//! Reproduce the frame comparison without a PTY or a running clock.
//! See docs/rendering-decisions.md for the controls and interpretation.
use crate::scene::Scene;
use kitty_graphics::Encoder;
use std::{hint::black_box, time::Instant};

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
