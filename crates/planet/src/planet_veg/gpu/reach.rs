use super::bands::BAND_FADE_M;
use super::buffers::{TREE_SLOTS_PER_GEO, VegBounds, VegGpuConfig, VegKind};
use super::cull::{CullView, GrassCullSettings, RockCullSettings, TreeCullSettings, VegCullSettings};
use super::store::{ChunkReach, KindReach, ReachRow, UNLISTED_CLASSES, VegExtent};
use bevy::prelude::*;
use std::sync::Arc;

pub const REACH_MARGIN_M: f32 = 1.0;
const REACH_MARGIN_PER_M: f32 = 1.0e-4;

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct VegReach {
    pub slots: Option<[Vec<bool>; 3]>,
}

impl VegReach {
    pub fn may_draw(&self, kind: VegKind, slot: u32) -> bool {
        self.slots.as_ref().is_none_or(|slots| slots[kind.index()].get(slot as usize).copied().unwrap_or(true))
    }
}

#[derive(Clone, Copy, Debug)]
struct Interval {
    near: f32,
    far: f32,
}

impl Interval {
    fn of(extent: &VegExtent, eye: Vec3) -> Self {
        Self::around(extent.centre.distance(eye), extent.radius)
    }

    #[inline]
    fn around(distance: f32, radius: f32) -> Self {
        let margin = REACH_MARGIN_M + REACH_MARGIN_PER_M * (distance + radius);
        Self { near: (distance - radius - margin).max(0.0), far: distance + radius + margin }
    }

    fn meets(self, from: f32, to: f32) -> bool {
        self.near < to && self.far >= from
    }
}

fn sphere_may_be_visible(view: &CullView, centre: Vec3, radius: f32) -> bool {
    let relative = centre - view.eye;
    view.planes.iter().all(|plane| plane.truncate().dot(relative) + plane.w >= -radius)
}

fn bound_reach(bounds: &[f32; 4]) -> f32 {
    Vec3::new(bounds[0], bounds[1], bounds[2]).length() + bounds[3].abs()
}

fn sphere_reach_visible(view: &CullView, extent: &VegExtent, radius: f32) -> bool {
    let margin = REACH_MARGIN_M + REACH_MARGIN_PER_M * (extent.centre.distance(view.eye) + radius);
    sphere_may_be_visible(view, extent.centre, radius + margin)
}

fn frustum_may_hold(view: &CullView, bounds: Option<&[f32; 4]>, extent: &VegExtent) -> bool {
    bounds.is_none_or(|bounds| sphere_reach_visible(view, extent, extent.radius + bound_reach(bounds) * extent.max_scale))
}

struct ChunkGate {
    largest_bound: f32,
    bounded_classes: u64,
}

impl ChunkGate {
    fn new(bounds: &[[f32; 4]]) -> Self {
        Self { largest_bound: bounds.iter().map(bound_reach).fold(0.0, f32::max), bounded_classes: 1u64.checked_shl(bounds.len() as u32).map_or(u64::MAX, |past| past - 1) }
    }

    fn may_hold(&self, view: &CullView, row: &ReachRow, distance: f32) -> bool {
        if row.classes == UNLISTED_CLASSES || row.classes & !self.bounded_classes != 0 {
            return true;
        }
        let radius = row.radius + self.largest_bound * row.max_scale;
        sphere_may_be_visible(view, row.centre, radius + REACH_MARGIN_M + REACH_MARGIN_PER_M * (distance + radius))
    }
}

fn all_listed(classes: u64, set: u64) -> bool {
    classes != UNLISTED_CLASSES && classes & !set == 0
}

fn class_bit(class: u32) -> u64 {
    1u64.checked_shl(class).unwrap_or(0)
}

fn rows_with_chunks(reach: &KindReach) -> impl Iterator<Item = (&ReachRow, &Option<Arc<ChunkReach>>)> {
    reach.rows.iter().zip(&reach.chunks)
}

pub fn tree_tier_bands(settings: &TreeCullSettings) -> [(f32, f32); 3] {
    let h = settings.hysteresis;
    let far = settings.mesh_far_m;
    [(0.0, (settings.d1_m * (1.0 + h)).min(far)), (settings.d1_m * (1.0 - h), (settings.d2_m * (1.0 + h)).min(far)), (settings.d2_m * (1.0 - h), far)]
}

fn reach_trees(config: &VegGpuConfig, settings: &TreeCullSettings, lod: &[[f32; 4]], view: &CullView, bounds: &[[f32; 4]], chunks: &KindReach) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Tree) as usize];
    let geo_count = config.tree_geo_count() as usize;
    let geo_settings: Vec<TreeCullSettings> = (0..geo_count).map(|geo| settings.for_geo(lod, geo)).collect();
    let geo_bands: Vec<[(f32, f32); 3]> = geo_settings.iter().map(tree_tier_bands).collect();
    let settings_of = |class: u32| geo_settings.get(class as usize).copied().unwrap_or(*settings);
    let bands_of = |class: u32| geo_bands.get(class as usize).copied().unwrap_or_else(|| tree_tier_bands(settings));
    let widest = geo_bands.iter().fold(tree_tier_bands(settings), |widest, bands| std::array::from_fn(|tier| (widest[tier].0.min(bands[tier].0), widest[tier].1.max(bands[tier].1))));
    let nearest_impostor = geo_settings.iter().map(|geo| geo.impostor_start_m).fold(settings.impostor_start_m, f32::min);
    let gate = ChunkGate::new(bounds);
    let impostor = config.impostor_slot() as usize;
    let mut set = [0u64; 3];
    for (row, chunk) in rows_with_chunks(chunks) {
        let distance = row.centre.distance(view.eye);
        let reach = Interval::around(distance, row.radius);
        if reach.near > settings.ring_drop_m {
            continue;
        }
        let settled = (slots[impostor] || reach.far < nearest_impostor) && widest.iter().zip(&set).all(|((from, to), set)| !reach.meets(*from, *to) || all_listed(row.classes, *set));
        if settled || !gate.may_hold(view, row, distance) {
            continue;
        }
        for extent in chunk.iter().flat_map(|chunk| &chunk.classes) {
            let interval = Interval::of(extent, view.eye);
            if interval.near > settings.ring_drop_m || !frustum_may_hold(view, bounds.get(extent.class as usize), extent) {
                continue;
            }
            for (tier, (from, to)) in bands_of(extent.class).iter().enumerate() {
                if interval.meets(*from, *to) {
                    slots[(extent.class * TREE_SLOTS_PER_GEO) as usize + tier] = true;
                    set[tier] |= class_bit(extent.class);
                }
            }
            if interval.far >= settings_of(extent.class).impostor_start_m {
                slots[impostor] = true;
            }
        }
    }
    slots
}

fn reach_rocks(config: &VegGpuConfig, settings: &RockCullSettings, view: &CullView, bounds: &[[f32; 4]], chunks: &KindReach) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Rock) as usize];
    let gate = ChunkGate::new(bounds);
    let mut set = 0u64;
    for (row, chunk) in rows_with_chunks(chunks) {
        if all_listed(row.classes, set) {
            continue;
        }
        let distance = row.centre.distance(view.eye);
        if Interval::around(distance, row.radius).near > settings.ring_drop_m || !gate.may_hold(view, row, distance) {
            continue;
        }
        for extent in chunk.iter().flat_map(|chunk| &chunk.classes) {
            let interval = Interval::of(extent, view.eye);
            if interval.near > settings.ring_drop_m || !frustum_may_hold(view, bounds.get(extent.class as usize), extent) {
                continue;
            }
            let band = config.shore_band(extent.class);
            let Some(near) = slots.get_mut(extent.class as usize) else { continue };
            *near |= band.is_none_or(|band| interval.near < band.near_end_m);
            let mut full = *near;
            if let (Some(band), Some(far)) = (band, config.far_slot(extent.class)) {
                slots[far as usize] |= interval.meets(band.near_end_m - BAND_FADE_M, band.far_end_m);
                full &= slots[far as usize];
            }
            if full {
                set |= class_bit(extent.class);
            }
        }
    }
    slots
}

fn reach_grass(config: &VegGpuConfig, settings: &GrassCullSettings, view: &CullView, chunks: &KindReach) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Grass) as usize];
    for (row, chunk) in rows_with_chunks(chunks) {
        if slots.iter().all(|slot| *slot) {
            break;
        }
        if Interval::around(row.centre.distance(view.eye), row.radius).near >= settings.edge_cap_m {
            continue;
        }
        for extent in chunk.iter().flat_map(|chunk| &chunk.classes) {
            let interval = Interval::of(extent, view.eye);
            if interval.near >= settings.edge_cap_m {
                continue;
            }
            slots[0] |= interval.near <= settings.near_m;
            slots[1] |= interval.far > settings.near_m;
        }
    }
    slots
}

pub fn reach_slots(config: &VegGpuConfig, settings: &VegCullSettings, view: &CullView, bounds: &VegBounds, extents: &[KindReach; 3], lod: &[[f32; 4]]) -> [Vec<bool>; 3] {
    let rocks = reach_rocks(config, &settings.rock, view, &bounds.rock_kind, &extents[VegKind::Rock.index()]);
    if !config.inland {
        let none = |kind: VegKind| vec![false; config.slot_count(kind) as usize];
        return [none(VegKind::Tree), rocks, none(VegKind::Grass)];
    }
    [
        reach_trees(config, &settings.tree, lod, view, &bounds.tree_geometry, &extents[VegKind::Tree.index()]),
        rocks,
        reach_grass(config, &settings.grass, view, &extents[VegKind::Grass.index()]),
    ]
}
