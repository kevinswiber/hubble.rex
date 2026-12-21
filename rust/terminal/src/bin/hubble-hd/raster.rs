use crate::camera::Size;

/// Tightly packed, row-major pixels. The texture and the terminal's crop grid
/// are separate resolutions. Only the retained paths repeat samples.
pub struct Raster<const N: usize> {
    pub size: Size,
    pub pixels: Vec<[u8; N]>,
}

impl<const N: usize> Raster<N> {
    pub fn new(size: Size) -> Self {
        Self {
            size,
            pixels: vec![[0; N]; size[0] as usize * size[1] as usize],
        }
    }

    /// Bilinear sample in pixel centers. Off-image coordinates clamp to the edge.
    #[inline]
    pub fn sample(&self, x: f32, y: f32) -> [u8; N] {
        let [w, h] = self.size;
        let x = x.clamp(0.0, (w - 1) as f32);
        let y = y.clamp(0.0, (h - 1) as f32);
        let (i, j) = (x as u32, y as u32);
        let (fx, fy) = (
            ((x - i as f32) * 256.) as u32,
            ((y - j as f32) * 256.) as u32,
        );
        let a = (j * w + i) as usize;
        let b = a + usize::from(i + 1 < w);
        let dy = if j + 1 < h { w as usize } else { 0 };
        let lerp = |start: usize, end: usize, k: usize| {
            u32::from(self.pixels[start][k]) * (256 - fx) + u32::from(self.pixels[end][k]) * fx
        };
        std::array::from_fn(|k| {
            ((lerp(a, b, k) * (256 - fy) + lerp(a + dy, b + dy, k) * fy + 32768) >> 16) as u8
        })
    }

    /// Expand the samples for Kitty without changing the painting budget.
    pub fn expand(&self, size: Size) -> Self {
        let mut out = Self::new(size);
        let [w, h] = size.map(|v| v as usize);
        let [sw, sh] = self.size.map(|v| v as usize);
        let xs: Vec<_> = (0..w).map(|x| (2 * x + 1) * sw / (2 * w)).collect();
        let mut previous = usize::MAX;
        for y in 0..h {
            let src_y = (2 * y + 1) * sh / (2 * h);
            if src_y == previous {
                out.pixels.copy_within((y - 1) * w..y * w, y * w);
            } else {
                let row = &self.pixels[src_y * sw..(src_y + 1) * sw];
                for (p, &x) in out.pixels[y * w..(y + 1) * w].iter_mut().zip(&xs) {
                    *p = row[x];
                }
                previous = src_y;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interpolate_between_pixel_centers() {
        let mut image = Raster::new([2, 2]);
        image.pixels.copy_from_slice(&[[0], [200], [40], [160]]);
        assert_eq!(image.sample(-1.0, 0.0), [0]);
        assert_eq!(image.sample(0.25, 0.0), [50]);
        assert_eq!(image.sample(0.5, 0.5), [100]);
        assert_eq!(image.sample(1.0, 9.0), [160]);
        assert_eq!(
            image.expand([4, 4]).pixels,
            [
                [0],
                [0],
                [200],
                [200],
                [0],
                [0],
                [200],
                [200],
                [40],
                [40],
                [160],
                [160],
                [40],
                [40],
                [160],
                [160]
            ]
        );
    }
}
