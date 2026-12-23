//! Find visible steps that the original RGB image didn't have. Compare the
//! same source against each palette and keep the two signs of motion distinct.
use super::{Field, FieldOptions, PathBuf, env, palette_checksum, prepare_at, save_upload};
use crate::{
    camera::{grid, samples},
    palette::{Palette, PaletteKind},
};
use kitty_graphics::Encoder;
use std::time::Duration;

fn brightness([r, g, b]: [u8; 3]) -> i32 {
    i32::from(r) + 2 * i32::from(g) + i32::from(b)
}

#[derive(Default)]
struct Scores {
    rgb_sq: u64,
    edges: usize,
    jumps: usize,
    change_sq: u64,
}

fn measure(
    source: &[[u8; 3]],
    width: usize,
    indices: &[u8],
    colors: &[[u8; 3]],
    previous: &mut Vec<i32>,
) -> Scores {
    let mut scores = Scores::default();
    let color = |i: usize| colors[usize::from(indices[i])];
    let mut errors = Vec::with_capacity(source.len());
    for (i, &rgb) in source.iter().enumerate() {
        let mapped = color(i);
        let y = brightness(rgb);
        let error = y - brightness(mapped);
        errors.push(error);
        if !previous.is_empty() {
            scores.change_sq += u64::from(error.abs_diff(previous[i])).pow(2);
        }
        for (a, b) in rgb.into_iter().zip(mapped) {
            scores.rgb_sq += u64::from(a.abs_diff(b)).pow(2);
        }
        // Count left and upper neighbors in low-contrast midtones. Express
        // brightness in quarter levels to avoid rounding near the cutoffs.
        if i < width || i.is_multiple_of(width) || !(4 * 12..4 * 175).contains(&y) {
            continue;
        }
        for j in [i - width, i - 1] {
            if y.abs_diff(brightness(source[j])) <= 4 * 2
                && rgb
                    .into_iter()
                    .zip(source[j])
                    .all(|(a, b)| a.abs_diff(b) <= 4)
            {
                scores.edges += 1;
                scores.jumps +=
                    usize::from(brightness(mapped).abs_diff(brightness(color(j))) >= 4 * 8);
            }
        }
    }
    *previous = errors;
    scores
}

#[test]
fn measure_skips_row_wrap_and_tracks_sign_across_frames() {
    let source = [[32; 3]; 6];
    let colors = [[28; 3], [36; 3]];
    let mut previous = Vec::new();
    let first = measure(&source, 3, &[1, 0, 0, 1, 0, 0], &colors, &mut previous);
    assert_eq!((first.edges, first.jumps, first.change_sq), (4, 1, 0));
    let next = measure(&source, 3, &[1, 1, 0, 1, 0, 0], &colors, &mut previous);
    assert_eq!((next.edges, next.jumps, next.change_sq), (4, 2, 32 * 32));
}

#[test]
#[ignore = "manual iPad comparison of compact, standard and gradient PNG8"]
fn compare_tones() {
    compare_at([1600, 2160], 0.25, [333, 450]);
}

#[test]
#[ignore = "manual PNG8 comparison at the earlier phone pane size"]
fn compare_phone_tones() {
    compare_at([1219, 2070], 0.25, [297, 505]);
}

#[test]
#[ignore = "manual PNG8 comparison at the phone's sampling density on the tablet"]
fn compare_larger_tablet_tones() {
    compare_at([1600, 2160], 0.2925, [390, 527]);
}

fn compare_at(pane: [u32; 2], scale: f64, expected: [u32; 2]) {
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let size @ [w, h] = samples(grid(pane, 1.), scale);
    assert_eq!(size, expected);
    let period = Duration::from_secs_f64(1. / 30.);
    let mut encoder = Encoder::default();
    let mut upload = Vec::new();
    let mut cases = [
        ("large", PaletteKind::Standard),
        ("compact", PaletteKind::Compact),
        ("gradient", PaletteKind::Gradient),
    ]
    .map(|(name, kind)| (name, Palette::with_kind(kind), Vec::new()));
    println!("\nraster={w}x{h} scale={scale} crowd=0.5");
    println!("seed,tick,variant,crc,bytes,rgb_sq,edges,jumps,change_sq");
    for seed in [3, 391] {
        let mut field = Field::new(
            seed,
            FieldOptions {
                crowd: 0.5,
                ..FieldOptions::default()
            },
        );
        for slot in 0..898 {
            let at = (period * slot).as_secs_f64();
            prepare_at(&mut field, at);
            // Second route uses 11 pairs only. Advance through all intervening
            // times for the same portrait preparation and camera path.
            let starts = [74, 180, 210, 222, 240, 390, 490, 630, 705, 771, 840];
            let first = if seed == 3 {
                slot % 10 == 0
            } else {
                starts.contains(&slot)
            };
            let second = if seed == 3 {
                slot % 10 == 1
            } else {
                slot > 0 && starts.contains(&(slot - 1))
            };
            if seed != 3 && !first && !second {
                continue;
            }
            let source = field.render(size, at).pixels;
            for (name, palette, prev) in &mut cases {
                let mut rgb = source.as_flattened().to_vec();
                let ids = palette.indices(&mut rgb, w);
                let colors = palette.colors();
                upload.clear();
                encoder
                    .upload_indexed_png(&mut upload, 2, w, h, ids, colors)
                    .unwrap();
                if seed == 3
                    && matches!(slot, 74 | 180 | 230 | 390 | 490 | 630 | 771 | 840)
                    && let Some(dir) = &frames
                {
                    save_upload(dir.join(format!("tone-{slot}-{name}.png")), &upload);
                }
                let crc = palette_checksum(size, ids, colors);
                print!("{seed},{slot},{name},{crc},{}", upload.len());
                if first || second {
                    if first {
                        prev.clear();
                    }
                    let s = measure(&source, w as usize, ids, colors, prev);
                    print!(",{},{},{},", s.rgb_sq, s.edges, s.jumps);
                    if second {
                        print!("{}", s.change_sq);
                    }
                    println!();
                } else {
                    println!(",,,,");
                }
            }
        }
    }
}
