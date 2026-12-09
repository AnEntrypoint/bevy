#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub n: usize,
    pub spacing: f32,
    pub heights: Vec<f32>,
}

impl Chunk {
    pub fn flat(n: usize, spacing: f32) -> Chunk {
        Chunk { n, spacing, heights: vec![0.0; n * n] }
    }

    pub fn height(&self, x: usize, y: usize) -> f32 {
        self.heights[y * self.n + x]
    }

    pub fn brush(&mut self, cx: usize, cy: usize, radius: f32, amount: f32) {
        for y in 0..self.n {
            for x in 0..self.n {
                let d = ((x as f32 - cx as f32).powi(2) + (y as f32 - cy as f32).powi(2)).sqrt();
                if d < radius {
                    self.heights[y * self.n + x] += amount * (1.0 - d / radius);
                }
            }
        }
    }

    fn normal(&self, x: usize, y: usize) -> [f32; 3] {
        let xl = x.saturating_sub(1);
        let xr = (x + 1).min(self.n - 1);
        let yl = y.saturating_sub(1);
        let yr = (y + 1).min(self.n - 1);
        let sx = (xr - xl) as f32 * self.spacing;
        let sz = (yr - yl) as f32 * self.spacing;
        let dx = if sx > 0.0 { (self.height(xr, y) - self.height(xl, y)) / sx } else { 0.0 };
        let dz = if sz > 0.0 { (self.height(x, yr) - self.height(x, yl)) / sz } else { 0.0 };
        let len = (dx * dx + 1.0 + dz * dz).sqrt();
        [-dx / len, 1.0 / len, -dz / len]
    }

    pub fn mesh(&self) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>) {
        let mut positions = Vec::with_capacity(self.n * self.n);
        let mut normals = Vec::with_capacity(self.n * self.n);
        for y in 0..self.n {
            for x in 0..self.n {
                positions.push([x as f32 * self.spacing, self.height(x, y), y as f32 * self.spacing]);
                normals.push(self.normal(x, y));
            }
        }
        let mut indices = Vec::with_capacity(6 * (self.n - 1) * (self.n - 1));
        for y in 0..self.n - 1 {
            for x in 0..self.n - 1 {
                let a = (y * self.n + x) as u32;
                let b = a + 1;
                let c = a + self.n as u32;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        (positions, normals, indices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chunk_meshes_every_cell_into_two_triangles() {
        let chunk = Chunk::flat(5, 1.0);
        let (positions, normals, indices) = chunk.mesh();
        assert_eq!(positions.len(), 25);
        assert_eq!(normals.len(), 25);
        assert_eq!(indices.len(), 6 * 4 * 4);
        assert!(normals.iter().all(|n| n[0] == 0.0 && n[1] == 1.0 && n[2] == 0.0));
    }

    #[test]
    fn a_brush_raises_the_centre_and_tilts_the_normals_around_it() {
        let mut chunk = Chunk::flat(9, 1.0);
        chunk.brush(4, 4, 3.0, 2.0);
        assert_eq!(chunk.height(4, 4), 2.0);
        assert_eq!(chunk.height(0, 0), 0.0, "cells outside the radius are unchanged");
        let (_, normals, _) = chunk.mesh();
        let east = normals[4 * 9 + 5];
        assert!(east[0] < 0.0 || east[1] < 1.0, "the slope on the east side tilts");
        assert!(east[1] < 1.0);
    }
}
