use super::bed::BedFill;
use super::chart::{Anchor, HALF_M, SHIFT_CELLS, SPAN_M};
use crate::planet_lod::atlas::sphere_in_frustum;
use crate::planet_veg::gpu::cull::frustum_planes;
use bevy::math::{DVec2, DVec3, IVec2};
use bevy::prelude::*;

pub const BLOCKS: i32 = 16;
pub const RUN_UP_M: f64 = 3.0;
pub const SPRAY_REACH_M: f64 = 6.0;
pub const LEAD_M: f64 = 4.0;

pub type Planes = [Vec4; 6];

pub fn planes_of(camera: &Transform, projection: &Projection) -> Planes {
    frustum_planes(projection.get_clip_from_view() * camera.to_matrix().inverse())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sight {
    pub drawn: bool,
    pub near: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub frame: Anchor,
    pub centre: DVec3,
}

pub struct LowestBed {
    side: i32,
    chunks: Vec<f32>,
}

impl LowestBed {
    pub fn new(cells: i32) -> LowestBed {
        let side = cells / SHIFT_CELLS;
        LowestBed { side, chunks: vec![f32::NEG_INFINITY; (side * side) as usize] }
    }

    fn slot(&self, chunk: IVec2) -> usize {
        (chunk.y.rem_euclid(self.side) * self.side + chunk.x.rem_euclid(self.side)) as usize
    }

    pub fn note(&mut self, fill: &BedFill) {
        let (low, high, width) = (fill.rect.low, fill.rect.high, fill.rect.width());
        if fill.rect.is_empty() {
            return;
        }
        let edge = IVec2::splat(SHIFT_CELLS);
        let (first, last) = (low.div_euclid(edge), (high - 1).div_euclid(edge));
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let chunk = IVec2::new(x, y);
                let (from, until) = ((chunk * SHIFT_CELLS).max(low), ((chunk + 1) * SHIFT_CELLS).min(high));
                let mut lowest = f32::INFINITY;
                for row in from.y..until.y {
                    let start = ((row - low.y) * width + from.x - low.x) as usize;
                    for [solid, broad, sand, _] in &fill.texels[start..start + (until.x - from.x) as usize] {
                        lowest = lowest.min(*solid).min(*broad).min(*sand);
                    }
                }
                let slot = self.slot(chunk);
                let whole = until - from == edge;
                self.chunks[slot] = if whole { lowest } else { self.chunks[slot].min(lowest) };
            }
        }
    }

    fn is_wettable(&self, origin: IVec2, block: IVec2, tide_m: f64) -> bool {
        let across = self.side / BLOCKS;
        let first = origin.div_euclid(IVec2::splat(SHIFT_CELLS)) + block * across;
        (0..across * across).any(|n| f64::from(self.chunks[self.slot(first + IVec2::new(n % across, n / across))]) <= tide_m + RUN_UP_M)
    }

    pub fn sight(&self, planes: &Planes, origin: IVec2, placed: &Placed, eye_origin: DVec3, tide_m: f64) -> Sight {
        let block_m = SPAN_M / f64::from(BLOCKS);
        let radius = (block_m * block_m * 0.5 + RUN_UP_M * RUN_UP_M).sqrt() + SPRAY_REACH_M;
        let middle = placed.centre + placed.frame.up * tide_m - eye_origin;
        let mut sight = Sight::default();
        for n in 0..BLOCKS * BLOCKS {
            let block = IVec2::new(n % BLOCKS, n / BLOCKS);
            let at = (block.as_dvec2() + 0.5) * block_m - DVec2::splat(HALF_M);
            let centre = (middle + placed.frame.east * at.x + placed.frame.north * at.y).as_vec3();
            if !sphere_in_frustum(planes, centre, (radius + LEAD_M) as f32) || !self.is_wettable(origin, block, tide_m) {
                continue;
            }
            sight.near = true;
            if sphere_in_frustum(planes, centre, radius as f32) {
                sight.drawn = true;
                return sight;
            }
        }
        sight
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_shore::chart::CellRect;

    const RADIUS: f64 = 63_600.0;
    const CELLS: i32 = 256;
    const SEA_FROM_M: f64 = 20.0;

    fn bed(rect: CellRect, height: impl Fn(IVec2) -> f32) -> BedFill {
        BedFill { rect, texels: rect.cells().map(|cell| [height(cell), height(cell), height(cell), 0.0]).collect() }
    }

    fn cell_x_m(cell: IVec2) -> f64 {
        (f64::from(cell.x) + 0.5) * SPAN_M / f64::from(CELLS)
    }

    #[test]
    fn water_on_the_screen_is_never_taken_for_out_of_view() {
        let origin = IVec2::splat(-CELLS / 2);
        let rect = CellRect::window(origin, CELLS);
        let mut lowest = LowestBed::new(CELLS);
        lowest.note(&bed(rect, |cell| if cell_x_m(cell) > SEA_FROM_M { -4.0 } else { 9.0 }));
        let frame = Anchor::at(DVec3::new(0.3, 0.5, 0.8));
        let placed = Placed { frame, centre: frame.up * RADIUS };
        let projection = Projection::Perspective(PerspectiveProjection { fov: 1.2, aspect_ratio: 16.0 / 9.0, ..default() });
        let water: Vec<DVec3> = rect
            .cells()
            .filter(|cell| cell.x % 6 == 0 && cell.y % 6 == 0 && cell_x_m(*cell) > SEA_FROM_M)
            .flat_map(|cell| [-1.0, 0.0, 2.0].map(|lift| placed.centre + frame.east * cell_x_m(cell) + frame.north * (f64::from(cell.y) * SPAN_M / f64::from(CELLS)) + frame.up * lift))
            .collect();
        let (mut away, mut seen) = (0, 0);
        for turn in 0..48 {
            for (tilt, height) in [(-1.2, 15.0), (-0.98, 19.0), (-0.3, 2.0), (0.0, 2.0), (0.6, 5.0)] {
                let yaw = f64::from(turn) * std::f64::consts::TAU / 48.0;
                let eye = placed.centre + frame.up * height + frame.north * f64::from(turn % 7);
                let ahead = (frame.east * yaw.cos() + frame.north * yaw.sin()) * f64::cos(tilt) + frame.up * f64::sin(tilt);
                let camera = Transform::IDENTITY.looking_to(ahead.as_vec3(), frame.up.as_vec3());
                let clip_from_world = projection.get_clip_from_view() * camera.to_matrix().inverse();
                let shows = water.iter().any(|point| {
                    let clip = clip_from_world * (*point - eye).as_vec3().extend(1.0);
                    clip.w > 0.1 && clip.x.abs() <= clip.w && clip.y.abs() <= clip.w
                });
                let sight = lowest.sight(&planes_of(&camera, &projection), origin, &placed, eye, 0.0);
                assert!(sight.drawn || !shows, "water is on the screen at yaw {yaw}, tilt {tilt}");
                assert!(sight.near || !sight.drawn);
                seen += u32::from(shows);
                away += u32::from(!sight.near);
            }
        }
        assert!(seen > 40 && away > 20, "{seen} views show water and {away} are idle");
    }

    #[test]
    fn a_dry_window_is_never_in_view_and_a_dug_channel_brings_it_back() {
        let rect = CellRect::window(IVec2::ZERO, CELLS);
        let mut lowest = LowestBed::new(CELLS);
        let is_wet = |lowest: &LowestBed| (0..BLOCKS * BLOCKS).any(|n| lowest.is_wettable(IVec2::ZERO, IVec2::new(n % BLOCKS, n / BLOCKS), 0.0));
        assert!(is_wet(&lowest), "a bed nobody has read counts as wet");
        lowest.note(&bed(rect, |_| 9.0));
        assert!(!is_wet(&lowest));
        let channel = CellRect { low: IVec2::new(33, 41), high: IVec2::new(36, 43) };
        lowest.note(&bed(channel, |_| -1.0));
        assert!(is_wet(&lowest));
        lowest.note(&bed(channel, |_| 9.0));
        assert!(is_wet(&lowest), "a part of a chunk says nothing about the rest of it");
        lowest.note(&bed(CellRect { low: IVec2::new(32, 40), high: IVec2::new(40, 48) }, |_| 9.0));
        assert!(!is_wet(&lowest));
    }
}
