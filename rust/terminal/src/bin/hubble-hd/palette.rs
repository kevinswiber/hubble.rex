//! A fixed palette for Hubble's warm and cool light. Avoid rebuilding it
//! from each frame, which would let a passing galaxy recolor distant stars.

// White, gold through red, pink and violet, then progressively bluer light.
const TINTS: [[u8; 3]; 12] = [
    [255, 255, 255],
    [255, 224, 200],
    [255, 208, 157],
    [255, 177, 122],
    [255, 153, 88],
    [255, 117, 65],
    [255, 80, 47],
    [255, 172, 190],
    [199, 168, 255],
    [208, 223, 255],
    [154, 186, 255],
    [94, 131, 255],
];

pub struct Palette {
    pub colors: [[u8; 3]; 256],
    nearest: Vec<u16>,
}

impl Palette {
    pub fn new() -> Self {
        // Four dark neutrals plus 21 levels of each tint. Spend more
        // levels on the faint stars and the edges of galaxies.
        let mut colors = [[0; 3]; 256];
        colors[..4].copy_from_slice(&[[0; 3], [3; 3], [6; 3], [10; 3]]);
        let (rows, _) = colors[4..].as_chunks_mut::<{ TINTS.len() }>();
        for (i, row) in rows.iter_mut().enumerate() {
            let light = ((i + 1) as f32 / 21.).powf(1.3);
            for (color, tint) in row.iter_mut().zip(TINTS) {
                *color = tint.map(|c| (f32::from(c) * light).round() as u8);
            }
        }
        // Six bits per channel. Fill only visited bins. 256 marks a miss.
        Self {
            colors,
            nearest: vec![256; 1 << 18],
        }
    }

    fn index(&mut self, pixel: [u8; 3]) -> u8 {
        let bin = pixel.map(|c| c >> 2);
        let [r, g, b] = bin.map(usize::from);
        let entry = &mut self.nearest[(r << 12) | (g << 6) | b];
        if *entry == 256 {
            // Use the center of the bin, independent of which pixel we
            // saw first. Keep the darkest bin at zero for a black sky.
            let center = bin.map(|v| if v == 0 { 0 } else { 4 * v + 2 });
            let mut best = u32::MAX;
            for (i, color) in self.colors.iter().enumerate() {
                let error = color
                    .iter()
                    .zip(center)
                    .map(|(&a, b)| u32::from(a.abs_diff(b)).pow(2))
                    .sum();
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
        assert_eq!(forward.colors[indices[0] as usize], [0; 3]);
        assert_eq!(forward.colors[indices[1] as usize], [255; 3]);
        for (pixel, &index) in pixels.iter().zip(&indices).rev() {
            assert_eq!(reverse.index(*pixel), index);
            assert_eq!(forward.index(*pixel), index);
        }
    }
}
