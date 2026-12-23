//! A regular cloud pattern can reuse both horizontal interpolations until
//! it crosses the next lattice row. Distorted coordinates still sample
//! individual points directly.
use super::{Axis, Noise, center};

#[derive(Clone, Copy)]
pub(in crate::catalog) struct Cloud<'a> {
    noise: &'a Noise,
    scale: f32,
    origin: [f32; 2],
    offset: [f32; 2],
    octaves: u32,
}

impl Noise {
    pub(in crate::catalog) fn layer(
        &self,
        scale: f32,
        origin: [f32; 2],
        octaves: u32,
    ) -> Cloud<'_> {
        Cloud {
            noise: self,
            scale,
            origin,
            offset: [0.; 2],
            octaves,
        }
    }
}

impl Cloud<'_> {
    // Keep these additions separate. A change in rounding can move a
    // star to a different cloud and change all subsequent random draws.
    pub(in crate::catalog) fn shift(mut self, x: f32, y: f32) -> Self {
        self.offset = [x, y];
        self
    }

    fn coord(&self, t: f32, axis: usize) -> f32 {
        t * self.scale + self.origin[axis] + self.offset[axis]
    }

    #[inline]
    pub(in crate::catalog) fn at(self, u: f32, v: f32) -> f32 {
        self.noise
            .clouds(self.coord(u, 0), self.coord(v, 1), self.octaves)
    }
}

struct Octave {
    columns: Vec<Axis>,
    cell: Option<u8>,
    top: Vec<f32>,
    bottom: Vec<f32>,
}

impl Octave {
    fn add(&mut self, noise: &Noise, y: Axis, amplitude: f32, sum: &mut [f32]) {
        if self.cell != Some(y.cell) {
            let fill = |out: &mut [f32], cell: u8| {
                let lattice = &noise.0[cell as usize];
                for (v, x) in out.iter_mut().zip(&self.columns) {
                    let [a, da] = lattice[x.cell as usize];
                    *v = a + da * x.weight;
                }
            };
            if self.cell == Some(y.cell.wrapping_sub(1)) {
                std::mem::swap(&mut self.top, &mut self.bottom);
            } else {
                fill(&mut self.top, y.cell);
            }
            fill(&mut self.bottom, y.cell.wrapping_add(1));
            self.cell = Some(y.cell);
        }
        for ((v, &a), &b) in sum.iter_mut().zip(&self.top).zip(&self.bottom) {
            *v += amplitude * (a + (b - a) * y.weight);
        }
    }
}

pub(super) struct Grid<'a> {
    cloud: Cloud<'a>,
    layers: Vec<Octave>,
    row: Vec<f32>,
}

impl<'a> Grid<'a> {
    pub(super) fn new(size: u32, cloud: Cloud<'a>) -> Self {
        let mut x: Vec<_> = (0..size)
            .map(|i| cloud.coord(center(i as usize, size), 0))
            .collect();
        let mut layers = Vec::with_capacity(cloud.octaves as usize);
        for _ in 0..cloud.octaves {
            layers.push(Octave {
                columns: x.iter().copied().map(Axis::new).collect(),
                cell: None,
                top: vec![0.; x.len()],
                bottom: vec![0.; x.len()],
            });
            for value in &mut x {
                *value = 2.03 * *value + 17.1;
            }
        }
        Self {
            cloud,
            layers,
            row: vec![0.; x.len()],
        }
    }

    pub(super) fn row(&mut self, v: f32) -> &[f32] {
        let mut y = self.cloud.coord(v, 1);
        let (mut total, mut amplitude) = (0., 1.);
        self.row.fill(0.);
        for layer in &mut self.layers {
            layer.add(self.cloud.noise, Axis::new(y), amplitude, &mut self.row);
            total += amplitude;
            amplitude *= 0.55;
            y = 2.03 * y + 9.7;
        }
        for sum in &mut self.row {
            *sum /= total;
        }
        &self.row
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::galaxy::Random;

    #[test]
    fn rows_match_direct_noise_including_wraps_and_jumps() {
        let noise = Noise::new(&mut Random(31));
        for (size, count) in [(1, 1), (9, 2), (96, 3), (211, 4), (325, 5), (1536, 6)] {
            let layer = noise.layer(17., [11.1, 233.2], count).shift(1.3, 23.);
            let mut grid = Grid::new(size, layer);
            for j in (0..size.min(127)).chain([size - 1, size / 2, size / 2, 0]) {
                let v = center(j as usize, size);
                for (i, value) in grid.row(v).iter().enumerate() {
                    let u = center(i, size);
                    let expected = noise.clouds(17. * u + 11.1 + 1.3, 17. * v + 233.2 + 23., count);
                    assert_eq!(layer.at(u, v), expected);
                    assert_eq!(*value, expected, "size {size} at ({i}, {j})");
                }
            }
        }
    }
}
