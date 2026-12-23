//! A fixed palette for Hubble's warm and cool light. Avoid rebuilding it
//! from each frame, which would let a passing galaxy recolor distant stars.

// RGB triples in PNG palette order. Rebuild offline with fit_phone_palette.
const RGB: &[u8; 768] = include_bytes!("palette.rgb");
// tests/tablet_palette.py writes 256 original-to-compact indices followed
// by the 120 RGB triples. Training never happens during playback.
const COMPACT: &[u8; 256 + 120 * 3] = include_bytes!("palette-compact.bin");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteKind {
    Standard,
    Compact,
    Gradient,
}

pub struct Palette {
    nearest: Vec<u16>,
    kind: PaletteKind,
    light: Vec<i16>,
}

// The compact indices stay put. Each of its 66 nonblack, non-highlight
// entries gets a darker and lighter neighbor, always in the same slots.
struct Shades {
    colors: [[u8; 3]; 252],
    darker: [u8; 120],
}

const SHADES: Shades = {
    let mut table = Shades {
        colors: [[0; 3]; 252],
        darker: [0; 120],
    };
    let mut index = 0;
    let mut next = 120;
    while index < 120 {
        let offset = 256 + index * 3;
        let rgb = [COMPACT[offset], COMPACT[offset + 1], COMPACT[offset + 2]];
        table.colors[index] = rgb;
        let sum = rgb[0] as u16 + rgb[1] as u16 + rgb[2] as u16;
        if sum > 0 && sum < 576 {
            table.darker[index] = next as u8;
            let mut k = 0;
            while k < 3 {
                table.colors[next][k] = rgb[k].saturating_sub(4);
                table.colors[next + 1][k] = rgb[k].saturating_add(4);
                k += 1;
            }
            next += 2;
        }
        index += 1;
    }
    assert!(next == table.colors.len());
    table
};

// Keep quarter levels until the last comparison.
fn light([r, g, b]: [u8; 3]) -> i16 {
    i16::from(r) + 2 * i16::from(g) + i16::from(b)
}

fn shade(indices: &mut [u8], source: &[i16], width: usize) {
    if width < 5 || source.len() / width < 5 {
        return;
    }
    // Only the original RGB brightness determines whether a region is
    // smooth. Changing a pixel must never affect its neighbor or next frame.
    for y in (2 * width..source.len() - 2 * width).step_by(width) {
        for x in 2..width - 2 {
            let i = y + x;
            let old = usize::from(indices[i]);
            let darker = SHADES.darker[old];
            let center = source[i];
            if darker == 0 || center < 12 * 4 {
                continue;
            }
            let error = center - light(SHADES.colors[old]);
            if error.abs() < 3 * 4 {
                continue;
            }
            // A gentle ramp can have a slope. Require both sides to be
            // within five levels and their mean within one level of center.
            if [1, width, 2, 2 * width].into_iter().all(|d| {
                let a = source[i - d] - center;
                let b = source[i + d] - center;
                a.abs().max(b.abs()) <= 5 * 4 && (a + b).abs() <= 2 * 4
            }) {
                indices[i] = darker + u8::from(error > 0);
            }
        }
    }
}

fn bin_key(pixel: [u8; 3]) -> usize {
    let [r, g, b] = pixel.map(|c| usize::from(c >> 2));
    (r << 12) | (g << 6) | b
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(y)).pow(2))
        .sum()
}

impl Palette {
    pub const COLORS: &'static [[u8; 3]] = RGB.as_chunks::<3>().0;

    #[cfg(test)]
    pub fn new() -> Self {
        Self::with_kind(PaletteKind::Standard)
    }

    pub fn with_kind(kind: PaletteKind) -> Self {
        // Six bits per channel. Fill only visited bins. 256 marks a miss.
        Self {
            nearest: vec![256; 1 << 18],
            kind,
            light: Vec::new(),
        }
    }

    pub fn colors(&self) -> &'static [[u8; 3]] {
        match self.kind {
            PaletteKind::Standard => Self::COLORS,
            PaletteKind::Compact => COMPACT[256..].as_chunks::<3>().0,
            PaletteKind::Gradient => &SHADES.colors,
        }
    }

    fn index(&mut self, pixel: [u8; 3]) -> u8 {
        let entry = &mut self.nearest[bin_key(pixel)];
        if *entry == 256 {
            // Use the center of the bin, independent of which pixel we
            // saw first. Keep the two endpoints exact.
            let center = pixel.map(|v| match v {
                0..=3 => 0,
                252..=255 => 255,
                _ => (v & !3) + 2,
            });
            let mut best = u32::MAX;
            for (i, color) in Self::COLORS.iter().enumerate() {
                let error = distance(*color, center);
                if error < best {
                    *entry = i as u16;
                    best = error;
                }
            }
            // Remap once per newly visited bin. Looking up a cached color
            // costs the same in both modes, even during a close approach.
            if self.kind != PaletteKind::Standard {
                *entry = u16::from(COMPACT[usize::from(*entry)]);
            }
        }
        *entry as u8
    }

    /// Reuse the RGB buffer. Each output byte lands behind unread pixels.
    pub fn indices<'a>(&mut self, rgb: &'a mut [u8], width: u32) -> &'a [u8] {
        debug_assert!(rgb.len().is_multiple_of(3));
        let count = rgb.len() / 3;
        debug_assert!(width > 0 && count.is_multiple_of(width as usize));
        if self.kind == PaletteKind::Gradient {
            self.light.clear();
            self.light
                .extend(rgb.as_chunks::<3>().0.iter().copied().map(light));
        }
        for i in 0..count {
            let pos = 3 * i;
            rgb[i] = self.index([rgb[pos], rgb[pos + 1], rgb[pos + 2]]);
        }
        if self.kind == PaletteKind::Gradient {
            shade(&mut rgb[..count], &self.light, width as usize);
        }
        &rgb[..count]
    }
}

/// Deterministic weighted k-means over occupied cache bins. This is only
/// built for the offline test. Black and white stay exact throughout.
#[cfg(test)]
pub fn fit(samples: impl Iterator<Item = [u8; 3]>) -> [[u8; 3]; 256] {
    let mut bins = vec![([0_u32; 3], 0_u32); 1 << 18];
    let mean = |sum: [u32; 3], count: u32| sum.map(|v| ((v + count / 2) / count) as u8);
    for pixel in samples {
        let (sum, count) = &mut bins[bin_key(pixel)];
        for (s, c) in sum.iter_mut().zip(pixel) {
            *s += u32::from(c);
        }
        *count += 1;
    }
    let points: Vec<_> = bins
        .into_iter()
        .filter(|&(_, count)| count > 0)
        .map(|(sum, count)| (mean(sum, count), count))
        .collect();
    let mut colors = [[0; 3]; 256];
    colors[1] = [255; 3];
    // Seed with distant colors. Square the distance cost before weighting
    // so that small, strongly colored features also get a representative.
    let mut costs = vec![u32::MAX; points.len()];
    for i in 0..255 {
        let mut high = 0;
        let mut next = [0; 3];
        for (&(rgb, count), cost) in points.iter().zip(&mut costs) {
            *cost = (*cost).min(distance(rgb, colors[i]));
            let score = u64::from(*cost).pow(2) * u64::from(count);
            if score > high {
                high = score;
                next = rgb;
            }
        }
        if i > 0 {
            colors[i + 1] = next;
        }
    }
    for _ in 0..12 {
        let mut clusters = [([0; 3], 0); 256];
        for &(rgb, count) in &points {
            let (i, _) = colors
                .iter()
                .enumerate()
                .min_by_key(|&(_, &c)| distance(rgb, c))
                .unwrap();
            let (sum, n) = &mut clusters[i];
            for (s, c) in sum.iter_mut().zip(rgb) {
                *s += u32::from(c) * count;
            }
            *n += count;
        }
        for (color, (sum, count)) in colors.iter_mut().zip(clusters).skip(2) {
            if count > 0 {
                *color = mean(sum, count);
            }
        }
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_only_adjusts_smooth_interiors_with_enough_error() {
        let old = 4;
        let color = SHADES.colors[old];
        let center = light(color);
        let darker = SHADES.darker[old];
        assert_eq!(SHADES.colors[usize::from(darker)], color.map(|v| v - 4));
        assert_eq!(SHADES.colors[usize::from(darker + 1)], color.map(|v| v + 4));
        let adjust = |light: &[i16]| {
            let mut ids = [old as u8; 25];
            shade(&mut ids, light, 5);
            assert!(
                ids.iter()
                    .enumerate()
                    .all(|(i, &id)| i == 12 || id == old as u8)
            );
            ids[12]
        };
        assert_eq!(adjust(&[center - 12; 25]), darker);
        assert_eq!(adjust(&[center + 11; 25]), old as u8);
        let ramp = std::array::from_fn::<_, 25, _>(|i| center + 12 + 8 * ((i % 5) as i16 - 2));
        assert_eq!(adjust(&ramp), darker + 1);
        for d in [1, 2, 5, 10] {
            let mut noisy = [center + 12; 25];
            noisy[12 - d] += 9;
            assert_eq!(adjust(&noisy), old as u8);
            noisy[12 - d] += 12;
            noisy[12 + d] -= 21;
            assert_eq!(adjust(&noisy), old as u8);
        }
    }

    #[test]
    fn gradient_preserves_highlights_and_resets_its_light_samples_on_resize() {
        let mut gradient = Palette::with_kind(PaletteKind::Gradient);
        let mut compact = Palette::with_kind(PaletteKind::Compact);
        assert_eq!(&gradient.colors()[..120], compact.colors());
        for (i, &rgb) in compact.colors().iter().enumerate() {
            let protected = rgb == [0; 3] || rgb.map(u16::from).iter().sum::<u16>() >= 576;
            assert_eq!(SHADES.darker[i] == 0, protected);
        }
        let mut changed = 0;
        for width in [9, 1, 4, 5, 7] {
            let source: Vec<_> = (0..width * 32)
                .map(|i| [10 + (i / width) as u8; 3])
                .collect();
            let mut rgb = source.clone().into_flattened();
            let base = compact.indices(&mut rgb, width);
            let mut pixels = source.into_flattened();
            let ids = gradient.indices(&mut pixels, width);
            assert!(compact.light.is_empty());
            assert_eq!(gradient.light.len(), ids.len());
            for (i, (&current, &old)) in ids.iter().zip(base).enumerate() {
                if current == old {
                    continue;
                }
                let x = i % width as usize;
                assert!(x >= 2 && x + 2 < width as usize);
                assert!((120..252).contains(&current));
                changed += 1;
            }
        }
        assert!(changed > 0);
    }

    #[test]
    fn compact_indices_keep_the_standard_highlights_even_after_cache_hits() {
        let mut standard = Palette::new();
        let mut compact = Palette::with_kind(PaletteKind::Compact);
        assert_eq!(standard.colors(), Palette::COLORS);
        assert_eq!(compact.colors().len(), 120);
        let mut seen = [false; 120];
        for (&index, &old) in COMPACT[..256].iter().zip(Palette::COLORS) {
            let new = compact.colors()[usize::from(index)];
            seen[usize::from(index)] = true;
            if old == [0; 3] || old.map(u16::from).iter().sum::<u16>() >= 576 {
                assert_eq!(new, old);
            }
        }
        assert!(seen.into_iter().all(|used| used));
        for &color in Palette::COLORS {
            let mapped = COMPACT[usize::from(standard.index(color))];
            assert_eq!(compact.index(color), mapped);
            assert_eq!(compact.index(color), mapped);
        }
    }

    #[test]
    fn a_color_stays_the_same_across_frames_and_traversal_orders() {
        let pixels = [
            [0; 3],
            [255; 3],
            [219, 141, 73],
            [216, 140, 72],
            [91, 130, 250],
        ];
        let mut forward = Palette::new();
        let mut reverse = Palette::new();
        let mut rgb = pixels;
        let indices = forward.indices(rgb.as_flattened_mut(), 5).to_vec();
        assert_eq!(indices.len(), pixels.len());
        assert_eq!(Palette::COLORS[indices[0] as usize], [0; 3]);
        assert_eq!(Palette::COLORS[indices[1] as usize], [255; 3]);
        for (pixel, &index) in pixels.iter().zip(&indices).rev() {
            assert_eq!(reverse.index(*pixel), index);
            assert_eq!(forward.index(*pixel), index);
        }
    }
}
