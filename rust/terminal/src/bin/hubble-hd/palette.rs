//! A fixed palette for Hubble's warm and cool light. Avoid rebuilding it
//! from each frame, which would let a passing galaxy recolor distant stars.

// RGB triples in PNG palette order. Rebuild offline with fit_phone_palette.
const RGB: &[u8; 768] = include_bytes!("palette.rgb");

pub struct Palette {
    nearest: Vec<u16>,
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

    pub fn new() -> Self {
        // Six bits per channel. Fill only visited bins. 256 marks a miss.
        Self {
            nearest: vec![256; 1 << 18],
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
        }
        *entry as u8
    }

    /// Reuse the RGB buffer. Each output byte lands behind unread pixels.
    pub fn indices<'a>(&mut self, rgb: &'a mut [u8]) -> &'a [u8] {
        debug_assert!(rgb.len().is_multiple_of(3));
        let count = rgb.len() / 3;
        for i in 0..count {
            let pos = 3 * i;
            rgb[i] = self.index([rgb[pos], rgb[pos + 1], rgb[pos + 2]]);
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
        let indices = forward.indices(rgb.as_flattened_mut()).to_vec();
        assert_eq!(indices.len(), pixels.len());
        assert_eq!(Palette::COLORS[indices[0] as usize], [0; 3]);
        assert_eq!(Palette::COLORS[indices[1] as usize], [255; 3]);
        for (pixel, &index) in pixels.iter().zip(&indices).rev() {
            assert_eq!(reverse.index(*pixel), index);
            assert_eq!(forward.index(*pixel), index);
        }
    }
}
