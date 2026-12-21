use crate::camera::Size;

/// Tightly packed, row-major pixels. The texture and the terminal's crop grid
/// are separate resolutions. Only the retained paths repeat samples.
pub struct Raster<const N: usize> {
    pub size: Size,
    pub pixels: Vec<[u8; N]>,
}

/// Adjacent source samples and the fixed-point weight of the second.
#[derive(Clone, Copy)]
struct Axis {
    lo: usize,
    hi: usize,
    weight: u32,
}

impl Axis {
    #[inline]
    fn at(x: f32, size: u32) -> Self {
        let x = x.clamp(0., (size - 1) as f32);
        let lo = x as usize;
        Self {
            lo,
            hi: (lo + 1).min(size as usize - 1),
            weight: ((x - lo as f32) * 256.) as u32,
        }
    }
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
        let y = Axis::at(y, h);
        Self::blend(
            &self.pixels[y.lo * w as usize..],
            &self.pixels[y.hi * w as usize..],
            Axis::at(x, w),
            y.weight,
        )
    }

    #[inline]
    fn blend(top: &[[u8; N]], bottom: &[[u8; N]], x: Axis, fy: u32) -> [u8; N] {
        let lerp = |row: &[[u8; N]], k: usize| {
            u32::from(row[x.lo][k]) * (256 - x.weight) + u32::from(row[x.hi][k]) * x.weight
        };
        std::array::from_fn(|k| {
            ((lerp(top, k) * (256 - fy) + lerp(bottom, k) * fy + 32768) >> 16) as u8
        })
    }

    /// On an axis-aligned zoom each column and row has one pair of weights.
    /// Reuse them across the view, rounding only after both interpolations.
    pub fn zoom(&self, x0: f32, y0: f32, step: f32) -> Self {
        let [w, h] = self.size;
        let columns: Vec<_> = (0..w).map(|i| Axis::at(x0 + i as f32 * step, w)).collect();
        let mut view = Self::new(self.size);
        for (j, row) in view.pixels.chunks_exact_mut(w as usize).enumerate() {
            let y = Axis::at(y0 + j as f32 * step, h);
            let top = &self.pixels[y.lo * w as usize..];
            let bottom = &self.pixels[y.hi * w as usize..];
            for (pixel, &x) in row.iter_mut().zip(&columns) {
                *pixel = Self::blend(top, bottom, x, y.weight);
            }
        }
        view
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
    fn cached_axes_match_point_sampling() {
        for size @ [w, h] in [[1, 5], [15, 1], [121, 57]] {
            let mut image = Raster::<3>::new(size);
            for (i, rgb) in image.pixels.iter_mut().enumerate() {
                *rgb = [i as u8, (i * 67) as u8, (i / 13) as u8];
            }
            for (x0, y0, step) in [(0., 0., 1.), (1.573, 2.034, 0.943), (-0.5, 0.51, 1.05)] {
                let dst = image.zoom(x0, y0, step);
                for j in 0..h {
                    for i in 0..w {
                        assert_eq!(
                            dst.pixels[(j * w + i) as usize],
                            image.sample(x0 + i as f32 * step, y0 + j as f32 * step)
                        );
                    }
                }
            }
        }
    }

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
