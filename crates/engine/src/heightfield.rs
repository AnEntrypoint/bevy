use super::ground_splat::{BLOCKED_BIT, CELL_MILLI, CLIFF_BIT, WATER_TILE};
use super::grid::Grid;
use super::sliced::{at_once, pause};

const DISPLAY_RELAX_MAX_PASSES: usize = 5000;
const DISPLAY_RELAX_TOLERANCE: f64 = 1e-6;
const CELLS_PER_SLICE: usize = 4096;

fn neighbours(x: usize, y: usize, w: usize, h: usize, i: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(4);
    if x > 0 {
        out.push(i - 1);
    }
    if x + 1 < w {
        out.push(i + 1);
    }
    if y > 0 {
        out.push(i - w);
    }
    if y + 1 < h {
        out.push(i + w);
    }
    out
}

fn is_water(grid: &Grid, i: usize) -> bool {
    grid.flags[i] & CLIFF_BIT == 0 && grid.tiles[i] == WATER_TILE
}

fn is_impassable(grid: &Grid, i: usize) -> bool {
    grid.flags[i] & (BLOCKED_BIT | CLIFF_BIT) != 0 || is_water(grid, i)
}

pub fn display_heights(grid: &Grid) -> Vec<f64> {
    at_once(display_heights_sliced(grid))
}

async fn display_heights_sliced(grid: &Grid) -> Vec<f64> {
    let (w, h) = (grid.w, grid.h);
    let step = f64::from(grid.height_step) / CELL_MILLI;
    let mut shown: Vec<f64> = grid.heights.iter().map(|&level| f64::from(level) * step).collect();
    let fixed: Vec<bool> = (0..w * h).map(|i| is_impassable(grid, i)).collect();
    let mut active = Vec::new();
    for i in 0..w * h {
        if i % CELLS_PER_SLICE == 0 {
            pause().await;
        }
        if fixed[i] {
            continue;
        }
        if neighbours(i % w, i / w, w, h, i).iter().any(|&j| (shown[i] - shown[j]).abs() > 1e-9) {
            active.push(i);
        }
    }
    let mut lists: Vec<Vec<usize>> = Vec::with_capacity(active.len());
    for part in active.chunks(CELLS_PER_SLICE) {
        pause().await;
        lists.extend(part.iter().map(|&i| neighbours(i % w, i / w, w, h, i)));
    }
    for _ in 0..DISPLAY_RELAX_MAX_PASSES {
        pause().await;
        let mut change: f64 = 0.0;
        for (k, &i) in active.iter().enumerate() {
            let list = &lists[k];
            let sum: f64 = list.iter().map(|&j| shown[j]).sum();
            let next = sum / list.len() as f64;
            change = change.max((next - shown[i]).abs());
            shown[i] = next;
        }
        if change < DISPLAY_RELAX_TOLERANCE {
            break;
        }
    }
    shown
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heightfield {
    pub w: usize,
    pub h: usize,
    pub corners: Vec<f32>,
}

impl Heightfield {
    pub fn from_grid(grid: &Grid) -> Self {
        at_once(Self::from_grid_sliced(grid))
    }

    pub async fn from_grid_sliced(grid: &Grid) -> Self {
        let (w, h) = (grid.w, grid.h);
        let shown = display_heights_sliced(grid).await;
        let cols = w + 1;
        let mut corners = vec![0.0f32; cols * (h + 1)];
        for cy in 0..=h {
            if cy % 16 == 0 {
                pause().await;
            }
            for cx in 0..=w {
                let mut sum = 0.0f64;
                let mut touching = 0u32;
                for dy in [-1i64, 0] {
                    for dx in [-1i64, 0] {
                        let (x, y) = (cx as i64 + dx, cy as i64 + dy);
                        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                            sum += shown[y as usize * w + x as usize];
                            touching += 1;
                        }
                    }
                }
                corners[cy * cols + cx] = (sum / f64::from(touching.max(1))) as f32;
            }
        }
        Self { w, h, corners }
    }

    pub fn corner(&self, cx: usize, cy: usize) -> f32 {
        self.corners[cy * (self.w + 1) + cx]
    }

    pub fn at(&self, x: f32, z: f32) -> f32 {
        let cx = (x.max(0.0) as usize).min(self.w.saturating_sub(1));
        let cy = (z.max(0.0) as usize).min(self.h.saturating_sub(1));
        let (fx, fz) = ((x - cx as f32).clamp(0.0, 1.0), (z - cy as f32).clamp(0.0, 1.0));
        let top = self.corner(cx, cy) * (1.0 - fx) + self.corner(cx + 1, cy) * fx;
        let bottom = self.corner(cx, cy + 1) * (1.0 - fx) + self.corner(cx + 1, cy + 1) * fx;
        top * (1.0 - fz) + bottom * fz
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_grid_has_flat_corners() {
        let field = Heightfield::from_grid(&Grid::open(4, 3));
        assert!(field.corners.iter().all(|&c| c == 0.0));
        assert_eq!(field.corners.len(), 5 * 4);
    }

    #[test]
    fn a_raised_cell_relaxes_into_its_neighbours_and_stays_below_its_level() {
        let mut grid = Grid::open(5, 5);
        grid.height_step = 1000;
        grid.heights[2 * 5 + 2] = 4;
        let field = Heightfield::from_grid(&grid);
        let peak = field.corner(2, 2).max(field.corner(3, 3));
        assert!(peak > 0.0, "the raised cell lifts its corners");
        assert!(peak < 4.0, "relaxation smooths the peak below its level");
        assert!(field.corner(0, 0) < peak, "the far corner stays lower");
    }

    #[test]
    fn an_impassable_cell_keeps_its_height_while_its_neighbours_relax() {
        let mut grid = Grid::open(5, 5);
        grid.heights[2 * 5 + 2] = 3;
        grid.flags[2 * 5 + 2] = BLOCKED_BIT;
        let shown = display_heights(&grid);
        assert!((shown[2 * 5 + 2] - 3.0).abs() < 1e-12);
        assert!(shown[2 * 5 + 1] > 0.0 && shown[2 * 5 + 1] < 3.0);
    }

    #[test]
    fn the_lookup_is_exact_at_corners_and_averages_between_them() {
        let mut field = Heightfield::from_grid(&Grid::open(2, 2));
        field.corners = vec![0.0, 2.0, 0.0, 2.0, 4.0, 2.0, 0.0, 2.0, 0.0];
        assert_eq!(field.at(1.0, 1.0), 4.0);
        assert_eq!(field.at(0.0, 0.0), 0.0);
        assert!((field.at(0.5, 0.0) - 1.0).abs() < 1e-6);
        assert!((field.at(0.5, 0.5) - 2.0).abs() < 1e-6);
    }
}
