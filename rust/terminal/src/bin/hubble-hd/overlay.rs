//! Optional legible counterpart to the pose marker. Paint it into the same
//! composite so a delayed image carries its own number and sender clock.
use crate::raster::Raster;
use std::time::Duration;

fn label(slot: u64, elapsed: Duration) -> String {
    format!(
        "P{slot:05} {:02}:{:02}.{:03}",
        elapsed.as_secs() / 60,
        elapsed.as_secs() % 60,
        elapsed.subsec_millis()
    )
}

// Five rows of three bits, enlarged by whole pixels before PNG quantization.
fn glyph(ch: u8) -> [u8; 5] {
    match ch {
        b'0' => [7, 5, 5, 5, 7],
        b'1' => [2, 6, 2, 2, 7],
        b'2' => [7, 1, 7, 4, 7],
        b'3' => [7, 1, 7, 1, 7],
        b'4' => [5, 5, 7, 1, 1],
        b'5' => [7, 4, 7, 1, 7],
        b'6' => [7, 4, 7, 5, 7],
        b'7' => [7, 1, 1, 1, 1],
        b'8' => [7, 5, 7, 5, 7],
        b'9' => [7, 5, 7, 1, 7],
        b'P' => [7, 5, 7, 4, 4],
        b':' => [0, 2, 0, 2, 0],
        b'.' => [0, 0, 0, 0, 2],
        _ => [0; 5],
    }
}

pub fn draw(view: &mut Raster<3>, slot: u64, elapsed: Duration, reserved: usize) {
    let [w, h] = view.size.map(|n| n as usize);
    let text = label(slot, elapsed);
    let width = 4 * text.len() + 3;
    // Leave the machine-readable mark intact even in a very narrow pane.
    let cell = ((w + 96) / 192)
        .max(1)
        .min((w - reserved) / width)
        .min(h / 9);
    if cell == 0 {
        return;
    }
    let left = w - width * cell;
    for row in view.pixels.chunks_exact_mut(w).take(9 * cell) {
        row[left..].fill([0; 3]);
    }
    let mut ink = [255, 191, 108];
    for (i, ch) in text.bytes().enumerate() {
        if ch == b' ' {
            ink = [255; 3];
            continue;
        }
        for (y, bits) in glyph(ch).into_iter().enumerate() {
            for x in 0..3 {
                if bits & (4 >> x) != 0 {
                    let column = left + (2 + 4 * i + x) * cell;
                    for row in (2 + y) * cell..(3 + y) * cell {
                        let start = row * w + column;
                        view.pixels[start..start + cell].fill(ink);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_time_is_independent_of_pose_and_never_wraps_at_an_hour() {
        assert_eq!(
            label(812, Duration::from_millis(27_035)),
            "P00812 00:27.035"
        );
        assert_eq!(
            label(65_536, Duration::from_secs(7_200)),
            "P65536 120:00.000"
        );
    }

    #[test]
    fn clock_stays_clear_of_the_marker_and_skips_tiny_rasters() {
        for (w, h, reserved, fits) in [
            (390, 527, 140, true),
            (123, 9, 56, true),
            (122, 9, 56, false),
            (390, 8, 0, false),
            (2, 2, 0, false),
        ] {
            let mut view = Raster::new([w, h]);
            view.pixels.fill([33; 3]);
            draw(&mut view, 123, Duration::from_millis(456), reserved);
            assert_eq!(view.pixels.contains(&[255; 3]), fits);
            assert_eq!(view.pixels.contains(&[255, 191, 108]), fits);
            for row in view.pixels.chunks_exact(w as usize) {
                let untouched = if fits { reserved } else { w as usize };
                assert!(row[..untouched].iter().all(|p| *p == [33; 3]));
            }
        }
    }
}
