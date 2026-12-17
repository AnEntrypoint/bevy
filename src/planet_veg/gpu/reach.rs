use super::buffers::{TREE_SLOTS_PER_GEO, VegBounds, VegGpuConfig, VegKind};
use super::cull::{CullView, GrassCullSettings, RockCullSettings, TreeCullSettings, VegCullSettings};
use super::store::VegExtent;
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

fn instance_reach(bounds: Option<&[f32; 4]>, extent: &VegExtent) -> Option<f32> {
    bounds.map(|bounds| extent.radius + (Vec3::new(bounds[0], bounds[1], bounds[2]).length() + bounds[3].abs()) * extent.max_scale)
}

fn frustum_may_hold(view: &CullView, bounds: Option<&[f32; 4]>, extent: &VegExtent) -> bool {
    instance_reach(bounds, extent).is_none_or(|radius| {
        let margin = REACH_MARGIN_M + REACH_MARGIN_PER_M * (extent.centre.distance(view.eye) + radius);
        sphere_may_be_visible(view, extent.centre, radius + margin)
    })
}

pub fn tree_tier_bands(settings: &TreeCullSettings) -> [(f32, f32); 3] {
    let h = settings.hysteresis;
    let far = settings.mesh_far_m;
    [(0.0, (settings.d1_m * (1.0 + h)).min(far)), (settings.d1_m * (1.0 - h), (settings.d2_m * (1.0 + h)).min(far)), (settings.d2_m * (1.0 - h), far)]
}

fn reach_trees(config: &VegGpuConfig, settings: &TreeCullSettings, view: &CullView, bounds: &[[f32; 4]], extents: &[VegExtent]) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Tree) as usize];
    let bands = tree_tier_bands(settings);
    for extent in extents {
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
    slots
}

fn reach_rocks(config: &VegGpuConfig, settings: &RockCullSettings, view: &CullView, bounds: &[[f32; 4]], extents: &[VegExtent]) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Rock) as usize];
    for extent in extents {
        if Interval::of(extent, view.eye).near <= settings.ring_drop_m && frustum_may_hold(view, bounds.get(extent.class as usize), extent) {
            if let Some(slot) = slots.get_mut(extent.class as usize) {
                *slot = true;
            }
        }
    }
    slots
}

fn reach_grass(config: &VegGpuConfig, settings: &GrassCullSettings, view: &CullView, extents: &[VegExtent]) -> Vec<bool> {
    let mut slots = vec![false; config.slot_count(VegKind::Grass) as usize];
    for extent in extents {
        let interval = Interval::of(extent, view.eye);
        if interval.near >= settings.edge_cap_m {
            continue;
        }
        slots[0] |= interval.near <= settings.near_m;
        slots[1] |= interval.far > settings.near_m;
    }
    slots
}

pub fn reach_slots(config: &VegGpuConfig, settings: &VegCullSettings, view: &CullView, bounds: &VegBounds, extents: &[Vec<VegExtent>; 3]) -> [Vec<bool>; 3] {
    [
        reach_trees(config, &settings.tree, view, &bounds.tree_geometry, &extents[VegKind::Tree.index()]),
        reach_rocks(config, &settings.rock, view, &bounds.rock_kind, &extents[VegKind::Rock.index()]),
        reach_grass(config, &settings.grass, view, &extents[VegKind::Grass.index()]),
    ]
}
