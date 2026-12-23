use crate::camera::Size;

/// Tightly packed, row-major pixels. The texture and the terminal's crop grid
/// are separate resolutions. Only the retained paths repeat samples.
pub struct Raster<const N: usize> {
    pub size: Size,
    pub pixels: Vec<[u8; N]>,
}

/// Images projected by the camera are square. Coordinates stay in the
/// original texture's pixel centers even when sampling a smaller level.
pub trait Texture<const N: usize> {
    fn side(&self) -> u32;
    fn at(&self, x: f32, y: f32) -> [u8; N];
}

impl<const N: usize> Texture<N> for Raster<N> {
    fn side(&self) -> u32 {
        self.size[0]
    }

    #[inline]
    fn at(&self, x: f32, y: f32) -> [u8; N] {
        self.sample(x, y)
    }
}

/// Filter out unresolved stars before shrinking a disk. Blend adjacent
/// levels to avoid a visible jump when the projected size crosses a power of two.
pub struct Mipmaps {
    levels: Vec<Raster<3>>,
    /// The GPU's copy, made on first use or by the portrait worker.
    #[cfg(feature = "gpu")]
    texture: crate::gpu::Slot,
}

impl Mipmaps {
    pub fn new(image: Raster<3>) -> Self {
        let mut levels = vec![image];
        while let Some(last) = levels.last() {
            let side = last.side() as usize;
            if side < 4 || !side.is_multiple_of(2) {
                break;
            }
            let mut next = Raster::new([(side / 2) as u32; 2]);
            for (idx, pixel) in next.pixels.iter_mut().enumerate() {
                let i = (idx / (side / 2)) * 2 * side + 2 * (idx % (side / 2));
                *pixel = std::array::from_fn(|k| {
                    let sum: u16 = [i, i + 1, i + side, i + side + 1]
                        .map(|index| u16::from(last.pixels[index][k]))
                        .iter()
                        .sum();
                    ((sum + 2) / 4) as u8
                });
            }
            levels.push(next);
        }
        Self {
            levels,
            #[cfg(feature = "gpu")]
            texture: Default::default(),
        }
    }

    #[cfg(feature = "gpu")]
    pub fn levels(&self) -> &[Raster<3>] {
        &self.levels
    }

    #[cfg(feature = "gpu")]
    pub fn texture(&self) -> &crate::gpu::Slot {
        &self.texture
    }

    pub fn for_radius(&self, radius: f32) -> impl Texture<3> + '_ {
        let side = self.levels[0].side();
        let level = (side as f32 / (2. * radius))
            .log2()
            .clamp(0., (self.levels.len() - 1) as f32);
        let fine = &self.levels[level as usize];
        let coarse = &self.levels[level.ceil() as usize];
        Filtered {
            side,
            fine,
            coarse,
            scale: fine.side() as f32 / side as f32,
            weight: (level.fract() * 256.).round() as u32,
        }
    }
}

struct Filtered<'a> {
    side: u32,
    fine: &'a Raster<3>,
    coarse: &'a Raster<3>,
    scale: f32,
    weight: u32,
}

impl Texture<3> for Filtered<'_> {
    fn side(&self) -> u32 {
        self.side
    }

    #[inline]
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        let (x, y) = ((x + 0.5) * self.scale, (y + 0.5) * self.scale);
        let a = self.fine.sample(x - 0.5, y - 0.5);
        if self.weight == 0 {
            return a;
        }
        let b = self.coarse.sample(0.5 * x - 0.5, 0.5 * y - 0.5);
        std::array::from_fn(|k| {
            ((u32::from(a[k]) * (256 - self.weight) + u32::from(b[k]) * self.weight + 128) >> 8)
                as u8
        })
    }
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
    fn fixed(x: f32) -> u64 {
        // A power of two preserves the binary fraction. Convert once for
        // both the pixel and its weight. The unsigned cast clips at zero.
        (x * 256.) as u64
    }

    #[inline]
    fn clamped(fixed: u64, size: u32) -> Self {
        let fixed = fixed.min(u64::from(size - 1) << 8);
        let lo = (fixed >> 8) as usize;
        Self {
            lo,
            hi: (lo + 1).min(size as usize - 1),
            weight: (fixed & 255) as u32,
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
        let fx = Axis::fixed(x);
        let fy = Axis::fixed(y);
        // Most samples use a whole 2x2 cell. Check the span once, then
        // index both rows relative to its top left pixel.
        if fx < u64::from(w - 1) << 8 && fy < u64::from(h - 1) << 8 {
            let stride = w as usize;
            let i = (fy >> 8) as usize * stride + (fx >> 8) as usize;
            let rows = &self.pixels[i..i + stride + 2];
            return Self::blend(
                [&rows[0], &rows[1], &rows[stride], &rows[stride + 1]],
                (fx & 255) as u32,
                (fy & 255) as u32,
            );
        }
        // On the last row or column, repeat the edge pixel.
        let x = Axis::clamped(fx, w);
        let y = Axis::clamped(fy, h);
        let top = &self.pixels[y.lo * w as usize..];
        let bottom = &self.pixels[y.hi * w as usize..];
        Self::blend(
            [&top[x.lo], &top[x.hi], &bottom[x.lo], &bottom[x.hi]],
            x.weight,
            y.weight,
        )
    }

    // Keep the four reads in the caller so it can use the single span check.
    #[inline(always)]
    fn blend([a, b, c, d]: [&[u8; N]; 4], fx: u32, fy: u32) -> [u8; N] {
        let mut out = [0; N];
        for k in 0..N {
            let top = u32::from(a[k]) * (256 - fx) + u32::from(b[k]) * fx;
            let bottom = u32::from(c[k]) * (256 - fx) + u32::from(d[k]) * fx;
            out[k] = ((top * (256 - fy) + bottom * fy + 32768) >> 16) as u8;
        }
        out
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
    fn fixed_coordinates_keep_every_weight_and_clamp_at_both_edges() {
        for size in [1, 2, 3, 96, 1536] {
            for pixel in [-1., 0., 1., 18., size as f32 - 2., size as f32 - 1.] {
                for sub in 0..=256 {
                    let boundary = pixel + sub as f32 / 256.;
                    for x in [boundary.next_down(), boundary, boundary.next_up()] {
                        let axis = Axis::clamped(Axis::fixed(x), size);
                        let clamped = x.clamp(0., (size - 1) as f32);
                        let lo = clamped as usize;
                        assert_eq!(axis.lo, lo);
                        assert_eq!(axis.hi, (lo + 1).min(size as usize - 1));
                        assert_eq!(axis.weight, (clamped.fract() * 256.) as u32);
                    }
                }
            }
        }
    }

    #[test]
    fn sample_matches_clamped_neighbors_across_cell_and_image_edges() {
        fn check<const N: usize>([w, h]: Size) {
            let mut image = Raster::<N>::new([w, h]);
            for (i, byte) in image.pixels.as_flattened_mut().iter_mut().enumerate() {
                *byte = (i * 97 + 41) as u8;
            }
            let positions = |n: u32| {
                let last = (n - 1) as f32;
                [
                    -3.,
                    0.,
                    0.75,
                    1.,
                    1.125,
                    last.next_down(),
                    last,
                    last.next_up(),
                    f32::INFINITY,
                ]
            };
            for y in positions(h) {
                for x in positions(w) {
                    let col = Axis::clamped(Axis::fixed(x), w);
                    let row = Axis::clamped(Axis::fixed(y), h);
                    let expected = std::array::from_fn(|k| {
                        let mut sum = 0;
                        for (j, dy) in [(row.lo, 256 - row.weight), (row.hi, row.weight)] {
                            for (i, dx) in [(col.lo, 256 - col.weight), (col.hi, col.weight)] {
                                sum += u32::from(image.pixels[j * w as usize + i][k]) * dx * dy;
                            }
                        }
                        ((sum + 32768) >> 16) as u8
                    });
                    assert_eq!(image.sample(x, y), expected, "{w}x{h} at ({x}, {y})");
                }
            }
        }
        for size in [[1, 1], [1, 5], [7, 1], [2, 2], [6, 4], [3, 9]] {
            check::<3>(size);
            check::<4>(size);
        }
    }

    #[test]
    fn distant_checks_average_without_a_level_jump() {
        let mut image = Raster::new([64, 64]);
        for (idx, pixel) in image.pixels.iter_mut().enumerate() {
            *pixel = [
                if (idx + idx / 64) % 2 == 0 { 255 } else { 0 },
                idx as u8,
                40,
            ];
        }
        let maps = Mipmaps::new(image);
        for i in 0..64 {
            let x = i as f32 + 0.25;
            let a = maps.for_radius(8.0001).at(x, 25.15);
            let b = maps.for_radius(7.9999).at(x, 25.15);
            assert_eq!(a, b);
            assert_eq!(a[0], 128);
            assert_eq!(a[2], 40);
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
