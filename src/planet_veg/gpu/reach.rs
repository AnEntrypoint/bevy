use super::buffers::{TREE_SLOTS_PER_GEO, VegBounds, VegGpuConfig, VegKind};
use super::cull::{CullView, GrassCullSettings, RockCullSettings, TreeCullSettings, VegCullSettings};
use super::store::{ChunkReach, KindReach, VegExtent};
use bevy::prelude::*;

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
        let distance = extent.centre.distance(eye);
        let margin = REACH_MARGIN_M + REACH_MARGIN_PER_M * (distance + extent.radius);
        Self { near: (distance - extent.radius - margin).max(0.0), far: distance + extent.radius + margin }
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
    classes: usize,
}

impl ChunkGate {
    fn new(bounds: &[[f32; 4]]) -> Self {
        Self { largest_bound: bounds.iter().map(bound_reach).fold(0.0, f32::max), classes: bounds.len() }
    }

    fn may_hold(&self, view: &CullView, chunk: &ChunkReach) -> bool {
        chunk.classes.iter().any(|extent| extent.class as usize >= self.classes) || sphere_reach_visible(view, &chunk.bound, chunk.bound.radius + self.largest_bound * chunk.bound.max_scale)
    }
}

fn resident(reach: &KindReach) -> impl Iterator<Item = &ChunkReach> {
    reach.iter().flatten().map(|chunk| chunk.as_ref())
}

pub fn tree_tier_bands(settings: &TreeCullSettings) -> [(f32, f32); 3] {
    let h = settings.hysteresis;
    let far = settings.mesh_far_m;
    [(0.0, (settings.d1_m * (1.0 + h)).min(far)), (settings.d1_m * (1.0 - h), (settings.d2_m * (1.0 + h)).min(far)), (settings.d2_m * (1.0 - h), far)]
}

fn reach_trees(config: &VegGpuConfig, settings: &TreeCullSettings, view: &CullView, bounds: &[[f32; 4]], chunks: &KindReach) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Tree) as usize];
    let bands = tree_tier_bands(settings);
    let gate = ChunkGate::new(bounds);
    let impostor = config.impostor_slot() as usize;
    for chunk in resident(chunks) {
        let reach = Interval::of(&chunk.bound, view.eye);
        if reach.near > settings.ring_drop_m {
            continue;
        }
        let tiers: Vec<usize> = bands.iter().enumerate().filter(|(_, (from, to))| reach.meets(*from, *to)).map(|(tier, _)| tier).collect();
        let impostor_open = reach.far >= settings.impostor_start_m && !slots[impostor];
        let settled = !impostor_open
            && chunk.classes.iter().all(|extent| {
                let base = (extent.class * TREE_SLOTS_PER_GEO) as usize;
                tiers.iter().all(|tier| slots.get(base + tier).copied().unwrap_or(false))
            });
        if settled || !gate.may_hold(view, chunk) {
            continue;
        }
        for extent in &chunk.classes {
            let interval = Interval::of(extent, view.eye);
            if interval.near > settings.ring_drop_m || !frustum_may_hold(view, bounds.get(extent.class as usize), extent) {
                continue;
            }
            for (tier, (from, to)) in bands.iter().enumerate() {
                if interval.meets(*from, *to) {
                    slots[(extent.class * TREE_SLOTS_PER_GEO) as usize + tier] = true;
                }
            }
            if interval.far >= settings.impostor_start_m {
                slots[config.impostor_slot() as usize] = true;
            }
        }
    }
    slots
}

fn reach_rocks(config: &VegGpuConfig, settings: &RockCullSettings, view: &CullView, bounds: &[[f32; 4]], chunks: &KindReach) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Rock) as usize];
    let gate = ChunkGate::new(bounds);
    for chunk in resident(chunks) {
        if chunk.classes.iter().all(|extent| slots.get(extent.class as usize).copied().unwrap_or(false)) {
            continue;
        }
        if Interval::of(&chunk.bound, view.eye).near > settings.ring_drop_m || !gate.may_hold(view, chunk) {
            continue;
        }
        for extent in &chunk.classes {
            if Interval::of(extent, view.eye).near <= settings.ring_drop_m && frustum_may_hold(view, bounds.get(extent.class as usize), extent) {
                if let Some(slot) = slots.get_mut(extent.class as usize) {
                    *slot = true;
                }
            }
        }
    }
    slots
}

fn reach_grass(config: &VegGpuConfig, settings: &GrassCullSettings, view: &CullView, chunks: &KindReach) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Grass) as usize];
    for chunk in resident(chunks) {
        if slots.iter().all(|slot| *slot) {
            break;
        }
        if Interval::of(&chunk.bound, view.eye).near >= settings.edge_cap_m {
            continue;
        }
        for extent in &chunk.classes {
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

pub fn reach_slots(config: &VegGpuConfig, settings: &VegCullSettings, view: &CullView, bounds: &VegBounds, extents: &[KindReach; 3]) -> [Vec<bool>; 3] {
    [
        reach_trees(config, &settings.tree, view, &bounds.tree_geometry, &extents[VegKind::Tree.index()]),
        reach_rocks(config, &settings.rock, view, &bounds.rock_kind, &extents[VegKind::Rock.index()]),
        reach_grass(config, &settings.grass, view, &extents[VegKind::Grass.index()]),
    ]
}
