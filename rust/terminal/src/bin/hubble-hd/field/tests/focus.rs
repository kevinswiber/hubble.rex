//! How much of the larger raster's detail can we recover at the tablet size?
//! The trials use the actual PNG encoder without a terminal or clock.
use super::{Field, FieldOptions, Raster, env, palette_checksum, prepare_at, save_upload};
use crate::{
    camera::{Size, grid, samples},
    palette::Palette,
    quality::pane_sample,
};
use kitty_graphics::Encoder;
use std::{collections::HashSet, path::PathBuf, time::Duration};

/// Lift the detail relative to four neighbors by 25%. Limit each correction
/// to 12 levels and a quarter of the remaining headroom. In the second
/// variant leave the peak alone and just narrow the glow around it.
fn sharpen(view: &Raster<3>, lift: bool) -> Vec<[u8; 3]> {
    let [w, h] = view.size.map(|n| n as usize);
    let src = &view.pixels;
    let mut dst = src.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            dst[i] = std::array::from_fn(|k| {
                let v = i16::from(src[i][k]);
                let sum: i16 = [i - w, i + w, i - 1, i + 1]
                    .map(|j| i16::from(src[j][k]))
                    .iter()
                    .sum();
                let up = if lift { ((255 - v) / 4).min(12) } else { 0 };
                let delta = ((4 * v - sum) / 16).clamp((-v / 4).max(-12), up);
                (v + delta) as u8
            });
        }
    }
    dst
}

#[test]
fn flat_areas_and_borders_stay_put_and_highlights_have_headroom() {
    let mut view = Raster {
        size: [5, 5],
        pixels: vec![[32; 3]; 25],
    };
    assert_eq!(sharpen(&view, true), view.pixels);
    view.pixels[12] = [255, 240, 128];
    let lifted = sharpen(&view, true);
    let narrow = sharpen(&view, false);
    assert_eq!(lifted[12], [255, 243, 140]);
    assert_eq!(narrow[12], view.pixels[12]);
    for i in 0..25 {
        if [7, 11, 13, 17].contains(&i) {
            assert_eq!(lifted[i], [24, 24, 26]);
            assert_eq!(narrow[i], lifted[i]);
        } else if i != 12 {
            assert_eq!(lifted[i], view.pixels[i]);
            assert_eq!(narrow[i], view.pixels[i]);
        }
    }
}

// Half the pane dimensions. Match pixel centers across both input sizes.
const GRID: Size = [800, 1080];

fn enlarge(view: &Raster<3>) -> Vec<[u8; 3]> {
    let [w, h] = GRID;
    (0..h)
        .flat_map(|y| (0..w).map(move |x| pane_sample(view, GRID, x, y)))
        .collect()
}

/// Return sums of squared RGB differences. The signed change of a pixel
/// matters here. Two opposite steps should never cancel each other out.
fn errors(
    image: &[[u8; 3]],
    next: &[[u8; 3]],
    reference: &[[u8; 3]],
    reference_next: &[[u8; 3]],
) -> [u64; 3] {
    let w = GRID[0] as usize;
    let mut sums = [0; 3];
    for (i, pixel) in image.iter().enumerate() {
        for (k, &v) in pixel.iter().enumerate() {
            if i >= w {
                sums[0] += u64::from(v.abs_diff(image[i - w][k])).pow(2);
            }
            if !i.is_multiple_of(w) {
                sums[0] += u64::from(v.abs_diff(image[i - 1][k])).pow(2);
            }
            let now = i32::from(v) - i32::from(reference[i][k]);
            let later = i32::from(next[i][k]) - i32::from(reference_next[i][k]);
            sums[1] += u64::from(now.unsigned_abs()).pow(2);
            sums[2] += u64::from((later - now).unsigned_abs()).pow(2);
        }
    }
    sums
}

#[test]
fn the_next_row_is_not_the_next_column_and_opposite_steps_add() {
    let w = GRID[0] as usize;
    let mut start = vec![[0; 3]; 2 * w];
    let end = start.clone();
    start[w - 1][0] = 4;
    // Top right has a left and a lower neighbor. Its step is -4 vs +4.
    assert_eq!(errors(&start, &end, &end, &start), [32, 16, 64]);
}

#[test]
#[ignore = "manual comparison of sharpness, 30 Hz steps and PNG8 size"]
fn compare_tablet_focus() {
    compare(None);
}

/// At 0.25 the 1219 × 2070 phone shows about 4.1 pane pixels per sample.
/// Match that ratio on the tablet while keeping the palette and sky fixed.
#[test]
#[ignore = "manual comparison of three tablet resolutions"]
fn compare_tablet_resolution() {
    compare_resolutions(
        [0.21875, 0.25, 0.2925],
        [[291, 394], [333, 450], [390, 527]],
    );
}

/// Replay the two 30 Hz iPad runs and an intermediate scale at the same poses.
#[test]
#[ignore = "manual comparison of upload demand at larger tablet sizes"]
fn compare_larger_tablet_resolution() {
    compare_resolutions([0.2925, 0.333, 0.375], [[390, 527], [444, 599], [500, 675]]);
}

/// Give a row cache every advantage. Even a single pixel-high strip can
/// come from anywhere in the preceding frame or be sent once and repeated.
fn row_hits(before: &[u8], after: &[u8], width: usize) -> (usize, usize) {
    let held: HashSet<_> = before.chunks_exact(width).collect();
    let mut new = HashSet::new();
    let (mut reused, mut duplicate) = (0, 0);
    for row in after.chunks_exact(width) {
        if held.contains(row) {
            reused += 1;
        } else if !new.insert(row) {
            duplicate += 1;
        }
    }
    (reused, duplicate)
}

/// Count unchanged pixels in whole tiles. The right and bottom edges can
/// be much smaller than a full tile, so tile count alone overstates savings.
fn tile_hits(before: &[u8], after: &[u8], width: usize, side: usize) -> (usize, usize) {
    let height = after.len() / width;
    let (mut tiles, mut area) = (0, 0);
    for y in (0..height).step_by(side) {
        let h = side.min(height - y);
        for x in (0..width).step_by(side) {
            let w = side.min(width - x);
            if (y..y + h).all(|j| {
                let i = j * width + x;
                before[i..i + w] == after[i..i + w]
            }) {
                tiles += 1;
                area += w * h;
            }
        }
    }
    (tiles, area)
}

#[test]
fn moved_rows_repeated_rows_and_clipped_tiles() {
    assert_eq!(row_hits(b"abcdefghi", b"ghixyzxyz", 3), (1, 1));
    // Change the top left tile. Two strips and a single corner pixel remain.
    assert_eq!(tile_hits(b"abcdefghi", b"zbcdefghi", 3, 2), (3, 5));
    assert_eq!(tile_hits(b"abcdefghi", b"abcdefghz", 3, 2), (3, 8));
}

#[test]
#[ignore = "manual comparison of row reuse and exact tile updates on iPad PNG8"]
fn compare_tablet_reuse() {
    let size @ [w, h] = samples(grid([1600, 2160], 1.), 0.2925);
    assert_eq!(size, [390, 527]);
    // With one fixed palette of distinct colors, index equality is RGB equality.
    assert_eq!(Palette::COLORS.iter().collect::<HashSet<_>>().len(), 256);
    let mut field = Field::new(
        3,
        FieldOptions {
            crowd: 0.5,
            ..FieldOptions::default()
        },
    );
    let period = Duration::from_secs_f64(1. / 30.);
    let mut palette = Palette::new();
    let mut previous = Vec::new();
    println!(
        "\nslot,png8_crc32,reused_rows,duplicate_rows,tiles_8,area_8,tiles_16,area_16,tiles_32,area_32"
    );
    for slot in 0..898 {
        let at = (period * slot).as_secs_f64();
        prepare_at(&mut field, at);
        let mut rgb = field.render(size, at).pixels.into_flattened();
        let ids = palette.indices(&mut rgb, w);
        assert_eq!(ids.len(), (w * h) as usize);
        let crc = palette_checksum(size, ids, Palette::COLORS);
        print!("{slot},{crc}");
        if !previous.is_empty() {
            let (reused, duplicate) = row_hits(&previous, ids, w as usize);
            print!(",{reused},{duplicate}");
            for side in [8, 16, 32] {
                let (tiles, area) = tile_hits(&previous, ids, w as usize, side);
                print!(",{tiles},{area}");
            }
        } else {
            print!(",,,,,,,,");
        }
        println!();
        previous.clear();
        previous.extend_from_slice(ids);
    }
}

fn compare_resolutions(scales: [f64; 3], expected: [Size; 3]) {
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let grid = grid([1600, 2160], 1.);
    let sizes = scales.map(|s| samples(grid, s));
    assert_eq!(sizes, expected);
    let mut field = Field::new(
        3,
        FieldOptions {
            crowd: 0.5,
            ..FieldOptions::default()
        },
    );
    let period = Duration::from_secs_f64(1. / 30.);
    let mut palette = Palette::new();
    let mut encoder = Encoder::default();
    let mut upload = Vec::new();
    println!("\ncamera_tick,scale,width,height,png8_crc32,inline_bytes");
    for slot in 0..898 {
        let at = (period * slot).as_secs_f64();
        prepare_at(&mut field, at);
        for (scale, size @ [w, h]) in scales.into_iter().zip(sizes) {
            let mut rgb = field.render(size, at).pixels.into_flattened();
            let ids = palette.indices(&mut rgb, w);
            upload.clear();
            encoder
                .upload_indexed_png(&mut upload, 2, w, h, ids, Palette::COLORS)
                .unwrap();
            let crc = palette_checksum(size, ids, Palette::COLORS);
            println!("{slot},{scale},{w},{h},{crc},{}", upload.len());
            if let Some(dir) = &frames
                && matches!(slot, 74 | 180 | 230 | 390 | 490 | 630 | 771 | 840)
            {
                save_upload(dir.join(format!("resolution-{slot}-{w}.png")), &upload);
            }
        }
    }
}

#[test]
#[ignore = "manual comparison with a fixed map from tests/tablet_palette.py"]
fn compare_tablet_palette() {
    let path = env::var_os("HUBBLE_PROFILE_PALETTE").expect("set HUBBLE_PROFILE_PALETTE");
    let bytes = std::fs::read(path).unwrap();
    let (map, rgb) = bytes.split_first_chunk::<256>().unwrap();
    let (colors, rest) = rgb.as_chunks::<3>();
    assert!(rest.is_empty() && (2..=256).contains(&colors.len()));
    for (&i, &old) in map.iter().zip(Palette::COLORS) {
        let new = colors[usize::from(i)];
        if old == [0; 3] || old.map(u16::from).iter().sum::<u16>() >= 576 {
            assert_eq!(old, new);
        }
    }
    compare(Some((map, colors)));
}

type Remap<'a> = (&'a [u8; 256], &'a [[u8; 3]]);

fn compare(compact: Option<Remap<'_>>) {
    let frames = env::var_os("HUBBLE_PROFILE_FRAMES").map(PathBuf::from);
    let [small, large] = [0.21875, 0.25].map(|s| samples(grid([1600, 2160], 1.), s));
    assert_eq!([small, large], [[291, 394], [333, 450]]);
    let mut field = Field::new(
        3,
        FieldOptions {
            crowd: 0.5,
            ..FieldOptions::default()
        },
    );
    let period = Duration::from_secs_f64(1. / 30.);
    let mut palette = Palette::new();
    let mut encoder = Encoder::default();
    let mut upload = Vec::new();
    let mut previous: Vec<Vec<[u8; 3]>> = Vec::new();
    println!("\ncamera_tick,variant,png8_crc32,inline_bytes,white,edge_sq,image_sq,step_sq");
    for slot in 0..898 {
        let at = (period * slot).as_secs_f64();
        prepare_at(&mut field, at);
        let mut index = |pixels: Vec<[u8; 3]>, width| {
            let mut rgb = pixels.into_flattened();
            let len = palette.indices(&mut rgb, width).len();
            rgb.truncate(len);
            rgb
        };
        let original = Palette::COLORS;
        let reference = index(field.render(large, at).pixels, large[0]);
        let mut cases = vec![("large", large, reference, original)];
        if let Some((map, colors)) = compact {
            let reduced = cases[0].2.iter().map(|&i| map[usize::from(i)]).collect();
            cases.push(("compact", large, reduced, colors));
        } else {
            let view = field.render(small, at);
            cases.extend([
                (
                    "lift",
                    small,
                    index(sharpen(&view, true), small[0]),
                    original,
                ),
                (
                    "narrow",
                    small,
                    index(sharpen(&view, false), small[0]),
                    original,
                ),
                ("base", small, index(view.pixels, small[0]), original),
            ]);
        }
        let mut current = Vec::new();
        // Sample adjacent pairs across the entire course. Measure bytes at
        // every tick so the busiest rolling second can move between variants.
        for (name, size, ids, colors) in cases {
            let [w, h] = size;
            let color = |&i: &u8| colors[usize::from(i)];
            let white = ids.iter().map(color).filter(|c| *c == [255; 3]).count();
            upload.clear();
            encoder
                .upload_indexed_png(&mut upload, 2, w, h, &ids, colors)
                .unwrap();
            if let Some(dir) = &frames
                && matches!(slot, 74 | 180 | 390 | 490 | 630 | 705 | 771 | 840)
            {
                save_upload(dir.join(format!("focus-{slot}-{name}.png")), &upload);
            }
            let crc = palette_checksum(size, &ids, colors);
            print!("{slot},{name},{crc},{},{white},", upload.len());
            if slot % 10 <= 1 {
                current.push(enlarge(&Raster {
                    size,
                    pixels: ids.iter().map(color).collect(),
                }));
            }
            if slot % 10 == 1 {
                let i = current.len() - 1;
                let [edge, image, step] =
                    errors(&previous[i], &current[i], &previous[0], &current[0]);
                println!("{edge},{image},{step}");
            } else {
                println!(",,");
            }
        }
        previous = current;
    }
}
