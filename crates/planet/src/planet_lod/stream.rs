use super::dug::DugGround;
use super::atlas::{LOD_MORPH, AtlasEnabled, HeightAtlas, InstanceTable, NO_LAYER};
#[cfg(feature = "physics")]
use super::collider::ColliderStreamPlugin;
use super::guard::{mark_main_thread, note_build};
use super::origin::{FloatingOrigin, OriginRelative, PinnedOrigin, StreamHold, rebase_system};
use super::patch::{PatchMesh, PatchRow, PATCH_INDICES, PATCH_VERTICES, build_patch_sliced, mesh_from_row};
use super::quadtree::{FarFaceCache, NodeKey, QuadtreeConfig, point_key, select_coded_leaves};
use super::uploaded::{UploadedMeshes, UploadedMeshesPlugin};
use super::yield_slice::{set_first_view, sliced, timed_bake};
use crate::height::Planet;
use crate::height::climate::HpfFaces;
use crate::planet_material::terrain::TerrainMaterialHandle;
use bevy::asset::RenderAssetUsages;
use bevy::camera::CameraUpdateSystems;
use bevy::math::DVec3;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use bevy::platform::hash::FixedHasher;
use std::collections::{HashMap, HashSet};

mod cover;

pub type KeySet = HashSet<NodeKey, FixedHasher>;
pub type KeyMap<V> = HashMap<NodeKey, V, FixedHasher>;
use std::sync::Arc;

pub const PATCH_SPAWNS_PER_FRAME: usize = 2;
pub const ATLAS_PATCH_FINISHES_PER_FRAME: usize = 8;
pub static ATLAS_FINISHES_PER_FRAME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(ATLAS_PATCH_FINISHES_PER_FRAME);
pub static TASKS_IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(MAX_TASKS_IN_FLIGHT);
#[cfg(target_arch = "wasm32")]
pub const MAX_TASKS_IN_FLIGHT: usize = 24;
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_TASKS_IN_FLIGHT: usize = 64;
const CLIMATE_BAKE_RES: usize = 128;
const CLIMATE_BAKE_MAX_LEVEL: u32 = 7;
const LEVEL_SLOTS: usize = 32;
const STAGE_COARSENING: [u8; 3] = [6, 3, 0];
const FINAL_STAGE: usize = STAGE_COARSENING.len() - 1;
const STAGE_MOVE_LIMIT_M: f64 = 25.0;
const STAGE_FRAME_LIMIT: u32 = 600;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstViewStages(pub bool);
const RELIEF_FRACTION: f64 = 0.02;
const MAX_RELIEF_M: f64 = 9_000.0;

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PatchKey(pub NodeKey);

#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct LeafSelection;

#[derive(Resource, Default)]
pub struct SelectedLeaves {
    pub keys: KeySet,
    pub camera: DVec3,
    pub generation: u64,
    pub staged: bool,
}

pub fn relief_bound_m(radius: f64) -> f64 {
    (RELIEF_FRACTION * radius).min(MAX_RELIEF_M)
}

pub fn horizon_m(radius: f64, altitude: f64) -> f64 {
    let altitude = altitude.max(0.0);
    (2.0 * radius * altitude + altitude * altitude).sqrt()
}

pub fn ancestor_at(key: NodeKey, level: u8) -> NodeKey {
    let shift = key.level.saturating_sub(level);
    NodeKey { level: key.level - shift, x: key.x >> shift, y: key.y >> shift, ..key }
}

#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct PlanetLodStats {
    pub live_patches: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub tasks_in_flight: usize,
    pub waiting_on_climate: usize,
    pub spawned_this_frame: usize,
    pub max_spawned_in_frame: usize,
    pub highest_level: u8,
    pub min_elevation: f32,
    pub max_elevation: f32,
    pub selections: usize,
    pub bookkeeping_passes: usize,
    pub stage: u8,
    pub atlas_peak: usize,
    pub atlas_refused: usize,
    pub selected: usize,
    pub unready: usize,
    pub extras: usize,
    pub covering: usize,
    pub retired: usize,
    pub built: usize,
    pub retired_unseen: usize,
    pub first_view_done: bool,
    pub visible_leaves: usize,
    pub holes: usize,
    pub overlaps: usize,
    pub drawn_patches: usize,
    pub near_deficit: u32,
    pub near_expected: u8,
    pub near_drawn: u8,
    pub near_stalled: usize,
    pub near_ahead: usize,
    pub far_faces_reused: u64,
    pub far_faces_recorded: u64,
    pub far_faces_walked: u64,
    pub faces_too_fast: u64,
    pub camera_face_reused: u64,
}

#[derive(Resource)]
struct Source {
    planet: Arc<Planet>,
    config: QuadtreeConfig,
    centre: DVec3,
}

#[derive(Resource, Default)]
pub struct ClimateBake {
    baking: Option<Task<Arc<HpfFaces>>>,
    ready: Option<Arc<HpfFaces>>,
}

impl ClimateBake {
    pub fn ready(&self) -> Option<&Arc<HpfFaces>> {
        self.ready.as_ref()
    }

    pub fn is_baking(&self) -> bool {
        self.baking.is_some()
    }
}

pub fn shipped_climate(seed: i32) -> Option<HpfFaces> {
    HpfFaces::shipped(i64::from(seed), CLIMATE_BAKE_RES, CLIMATE_BAKE_MAX_LEVEL)
}

async fn bake_climate(seed: i32) -> Arc<HpfFaces> {
    #[cfg(target_arch = "wasm32")]
    if let Some(baked) = super::offload::bake_climate(seed, CLIMATE_BAKE_RES, CLIMATE_BAKE_MAX_LEVEL).await {
        return Arc::new(baked);
    }
    note_build();
    Arc::new(HpfFaces::bake_sliced(i64::from(seed), CLIMATE_BAKE_RES, CLIMATE_BAKE_MAX_LEVEL).await)
}

struct LivePatch {
    drawn: Option<(Entity, AssetId<Mesh>)>,
    row: Option<Box<PatchRow>>,
    min_elevation: f32,
    max_elevation: f32,
    shown: bool,
    seen: bool,
}

pub static DRAW_CUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

#[derive(Resource, Clone, Copy)]
pub struct DrawCut(pub bool);

const NOT_SELECTED: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct LiveItem {
    order: u64,
    key: NodeKey,
    leaf: u32,
    leaves_before: u32,
    meshed: bool,
    ready: bool,
    shown: bool,
    covers: bool,
    held: bool,
}

impl LiveItem {
    fn is_drawable(&self) -> bool {
        self.ready && !self.held
    }

    fn contains_order(&self, order: u64) -> bool {
        order_contains(self.order, order)
    }
}

fn order_contains(outer: u64, inner: u64) -> bool {
    (outer ^ inner) >> (ORDER_LEVEL_BITS + area_bits((outer & ORDER_LEVEL_MASK) as u8)) == 0
}

fn area_bits(level: u8) -> u32 {
    2 * (CUT_LEVEL_LIMIT - u32::from(level))
}

fn patch_area(level: u8) -> u64 {
    1 << area_bits(level)
}

struct OpenPatch {
    index: usize,
    covered: u64,
}

#[derive(Default)]
struct CutWork {
    drawn: Vec<bool>,
    replaced: Vec<bool>,
    ends: Vec<usize>,
    open: Vec<OpenPatch>,
    ancestors: Vec<usize>,
}

const CUT_LEVEL_LIMIT: u32 = 28;

fn draw_cut(items: &[LiveItem], work: &mut CutWork) {
    let CutWork { drawn, replaced, ends, open, .. } = work;
    drawn.clear();
    drawn.resize(items.len(), false);
    replaced.clear();
    replaced.resize(items.len(), false);
    ends.clear();
    ends.resize(items.len(), items.len());
    let mut close = |patch: OpenPatch, end: usize| {
        let item = &items[patch.index];
        replaced[patch.index] = item.leaf == NOT_SELECTED && patch.covered == patch_area(item.key.level);
        ends[patch.index] = end;
    };
    for (index, item) in items.iter().enumerate().filter(|(_, item)| item.is_drawable()) {
        while let Some(done) = open.pop_if(|top| !items[top.index].contains_order(item.order)) {
            close(done, index);
        }
        if let Some(top) = open.last_mut() {
            top.covered += patch_area(item.key.level);
        }
        open.push(OpenPatch { index, covered: 0 });
    }
    while let Some(done) = open.pop() {
        close(done, items.len());
    }
    let mut index = 0;
    while index < items.len() {
        if items[index].is_drawable() && !replaced[index] {
            drawn[index] = true;
            index = ends[index];
        } else {
            index += 1;
        }
    }
}

fn hold_undressed(items: &mut [LiveItem], work: &mut CutWork, dug: Option<&DugGround>) -> bool {
    let mut held = false;
    for item in items.iter_mut() {
        item.held = item.ready && !item.shown && dug.is_some_and(|dug| dug.holds(&item.key));
        held |= item.held;
    }
    if !held {
        return false;
    }
    draw_cut(items, work);
    let drawn: Vec<(u64, NodeKey)> = items.iter().zip(&work.drawn).filter(|(_, drawn)| **drawn).map(|(item, _)| (item.order, item.key)).collect();
    for item in items.iter_mut().filter(|item| item.held) {
        let before = drawn.partition_point(|(order, _)| *order < item.order).checked_sub(1);
        item.held = before.is_some_and(|before| order_contains(drawn[before].0, item.order)) || region_covered(&drawn, item.key);
    }
    true
}

fn match_leaves(items: &mut [LiveItem], leaf_orders: &[u64]) {
    let mut at = 0;
    for item in items {
        while at < leaf_orders.len() && leaf_orders[at] < item.order {
            at += 1;
        }
        item.covers = false;
        item.leaves_before = at as u32;
        item.leaf = if leaf_orders.get(at) == Some(&item.order) { at as u32 } else { NOT_SELECTED };
    }
}

fn mark_covers(items: &mut [LiveItem], leaf_orders: &[u64], leaf_flags: &[u8], open: &mut Vec<usize>) -> usize {
    open.clear();
    let (mut at, mut marked) = (0, 0);
    for (order, _) in leaf_orders.iter().zip(leaf_flags).filter(|(_, flags)| **flags & READY == 0) {
        while at < items.len() && items[at].order < *order {
            if items[at].leaf == NOT_SELECTED {
                while open.pop_if(|top| !items[*top].contains_order(items[at].order)).is_some() {}
                open.push(at);
            }
            at += 1;
        }
        while open.pop_if(|top| !items[*top].contains_order(*order)).is_some() {}
        for index in open.iter().rev() {
            let item = &mut items[*index];
            if item.covers {
                break;
            }
            item.covers = true;
            marked += 1;
            if item.ready {
                break;
            }
        }
    }
    marked
}

fn is_shielded(item: &LiveItem, leaf_orders: &[u64], leaf_flags: &[u8], under_pressure: bool) -> bool {
    let Some(at) = (item.leaves_before as usize).checked_sub(1) else { return false };
    let flags = leaf_flags[at];
    flags & READY == 0 && !(under_pressure && flags & HIDDEN != 0) && order_contains(leaf_orders[at], item.order)
}

const NEAR_VIEW_SHARES: [f64; 2] = [0.95, 0.5];
const DEFAULT_FOV_Y_RAD: f64 = std::f64::consts::FRAC_PI_4;

fn ancestor_in(set: &KeySet, point: NodeKey, coarsest: bool) -> Option<NodeKey> {
    let mut found = None;
    for level in 0..=point.level {
        let shift = point.level - level;
        let key = NodeKey { face: point.face, level, x: (u64::from(point.x) >> shift) as u32, y: (u64::from(point.y) >> shift) as u32 };
        if set.contains(&key) {
            found = Some(key);
            if coarsest {
                break;
            }
        }
    }
    found
}

pub struct NearGround {
    pub deficit: u32,
    pub expected: u8,
    pub drawn: u8,
    pub points: [Option<u32>; 2],
    pub short: Vec<ShortGround>,
}

#[derive(Clone, Copy, Debug)]
pub struct ShortGround {
    leaf: NodeKey,
    drawn: Option<NodeKey>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct NearWait {
    stalled: usize,
    ahead: usize,
}

fn regions_short_of(ground: &ShortGround, ready: &[(u64, NodeKey)]) -> Vec<NodeKey> {
    let unbuilt = |region: &NodeKey| !region_covered(ready, *region);
    let Some(stand_in) = ground.drawn else {
        return vec![ground.leaf];
    };
    let chain = std::iter::successors(Some(ground.leaf), |key| parent(*key)).take_while(|key| key.level > stand_in.level);
    let beside = chain.filter_map(|key| parent(key).map(|up| (key, up))).flat_map(|(key, up)| {
        [(0u32, 0u32), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| NodeKey { face: up.face, level: key.level, x: 2 * up.x + dx, y: 2 * up.y + dy }).into_iter().filter(move |sibling| *sibling != key)
    });
    std::iter::once(ground.leaf).chain(beside).filter(unbuilt).collect()
}

fn near_wait(short: &[ShortGround], drawn: &KeySet, ready: &[(u64, NodeKey)], pending: &[NodeKey], queue: &[MissingLeaf]) -> NearWait {
    let mut wait = NearWait::default();
    for ground in short {
        let regions = regions_short_of(ground, ready);
        let inside = |region: &NodeKey, key: &NodeKey| key.level >= region.level && overlaps(*region, *key);
        let ahead: Option<usize> = regions
            .iter()
            .map(|region| {
                if pending.iter().any(|key| inside(region, key)) {
                    return Some(0);
                }
                let next = queue.iter().filter(|leaf| inside(region, &leaf.2)).map(nearest_order).max()?;
                Some(queue.iter().filter(|leaf| nearest_order(leaf) > next).count())
            })
            .try_fold(0, |most, ahead| ahead.map(|ahead: usize| most.max(ahead)));
        match ahead {
            Some(ahead) if !regions.is_empty() && !drawn.contains(&ground.leaf) => wait.ahead = wait.ahead.max(ahead),
            _ => wait.stalled += 1,
        }
    }
    wait
}

pub struct NearView {
    pub position: DVec3,
    pub forward: DVec3,
    pub up: DVec3,
    pub half_fov: f64,
    pub ground_radius: f64,
}

fn ground_hit(origin: DVec3, direction: DVec3, radius: f64) -> Option<DVec3> {
    let b = origin.dot(direction);
    let disc = b * b - (origin.length_squared() - radius * radius);
    if !(disc >= 0.0) {
        return None;
    }
    let t = -b - disc.sqrt();
    (t > 0.0).then(|| origin + direction * t)
}

fn near_ground(view: &NearView, radius: f64, selected: &KeySet, drawn: &KeySet) -> NearGround {
    let mut near = NearGround { deficit: 0, expected: 0, drawn: 0, points: [None; 2], short: Vec::new() };
    for (index, share) in NEAR_VIEW_SHARES.iter().enumerate() {
        let angle = view.half_fov * share;
        let direction = (view.forward * angle.cos() - view.up * angle.sin()).normalize_or_zero();
        let Some(hit) = ground_hit(view.position, direction, view.ground_radius) else { continue };
        let point = point_key(hit.normalize_or_zero() * radius, radius);
        let Some(expected) = ancestor_in(selected, point, false) else { continue };
        let stand_in = ancestor_in(drawn, point, true);
        let drawn_level = stand_in.map(|key| key.level);
        let deficit = drawn_level.map_or(u32::from(expected.level) + 1, |level| u32::from(expected.level.saturating_sub(level)));
        near.deficit = near.deficit.max(deficit);
        if deficit > 0 {
            near.short.push(ShortGround { leaf: expected, drawn: stand_in });
        }
        near.points[index] = Some(deficit);
        if index == 0 {
            near.expected = expected.level;
            near.drawn = drawn_level.unwrap_or(0);
        }
    }
    near
}

fn region_covered(sorted: &[(u64, NodeKey)], node: NodeKey) -> bool {
    let (_, code, _) = traversal_order(&node);
    let start = sorted.partition_point(|(order, _)| *order < traversal_key(&node));
    covered_below(sorted, start, node, code)
}

fn covered_below(sorted: &[(u64, NodeKey)], at: usize, node: NodeKey, code: u64) -> bool {
    if sorted.get(at).is_some_and(|(_, key)| *key == node) {
        return true;
    }
    if u32::from(node.level) >= CUT_LEVEL_LIMIT {
        return false;
    }
    let bit = 2 * (31 - u32::from(node.level));
    let mut from = at;
    for (dx, dy, quarter) in [(0u32, 0u32, 0u64), (1, 0, 1), (0, 1, 2), (1, 1, 3)] {
        let child = NodeKey { face: node.face, level: node.level + 1, x: 2 * node.x + dx, y: 2 * node.y + dy };
        let child_code = code | quarter << bit;
        let child_start = from + sorted[from..].partition_point(|(order, _)| *order < traversal_key(&child));
        let end_order = packed_order(node.face, child_code, 0) + (1 << (bit - ORDER_CODE_DROP + ORDER_LEVEL_BITS));
        if sorted.get(child_start).is_none_or(|(order, _)| *order >= end_order) || !covered_below(sorted, child_start, child, child_code) {
            return false;
        }
        from = child_start;
    }
    true
}

const REHOMES_PER_FRAME: usize = 32;

#[derive(Default)]
struct LiveSet {
    patches: KeyMap<LivePatch>,
    per_level: [u32; LEVEL_SLOTS],
    ordered: Vec<LiveItem>,
    merged: Vec<LiveItem>,
    touched: Vec<(u64, NodeKey)>,
    meshed: usize,
    holding: bool,
}

impl LiveSet {
    fn insert(&mut self, key: NodeKey, patch: LivePatch) -> Option<LivePatch> {
        self.touched.push((traversal_key(&key), key));
        let old = self.patches.insert(key, patch);
        if old.is_none() {
            self.per_level[key.level as usize % LEVEL_SLOTS] += 1;
        }
        old
    }

    fn remove(&mut self, key: &NodeKey) -> Option<LivePatch> {
        self.touched.push((traversal_key(key), *key));
        let old = self.patches.remove(key);
        if old.is_some() {
            self.per_level[key.level as usize % LEVEL_SLOTS] -= 1;
        }
        old
    }

    fn sync_order(&mut self, uploaded: &UploadedMeshes) {
        let LiveSet { patches, ordered, merged, touched, meshed, .. } = self;
        if !touched.is_empty() {
            touched.sort_unstable_by_key(|(order, _)| *order);
            touched.dedup_by_key(|(order, _)| *order);
            merged.clear();
            let mut kept = ordered.iter().peekable();
            for (order, key) in touched.drain(..) {
                while let Some(item) = kept.next_if(|item| item.order < order) {
                    merged.push(*item);
                }
                kept.next_if(|item| item.order == order);
                if let Some(patch) = patches.get(&key) {
                    *meshed += usize::from(patch.drawn.is_some());
                    merged.push(LiveItem { order, key, leaf: NOT_SELECTED, leaves_before: 0, covers: false, meshed: patch.drawn.is_some(), ready: patch.drawn.is_none(), shown: patch.shown, held: false });
                }
            }
            merged.extend(kept);
            std::mem::swap(ordered, merged);
        }
        *meshed = if *meshed > 0 { ordered.iter().filter(|item| item.meshed).count() } else { 0 };
        for item in ordered.iter_mut().filter(|item| *meshed > 0 && item.meshed) {
            let mesh = patches.get(&item.key).and_then(|patch| patch.drawn).map(|(_, mesh)| mesh);
            item.meshed = mesh.is_some();
            item.ready = mesh.is_none_or(|mesh| uploaded.is_uploaded(mesh));
        }
        #[cfg(test)]
        {
            assert!(ordered.windows(2).all(|pair| pair[0].order < pair[1].order), "the kept live order is not sorted");
            assert_eq!(ordered.iter().map(|item| item.key).collect::<KeySet>(), patches.keys().copied().collect::<KeySet>(), "the kept live order drifted from the live patches");
            for item in ordered.iter() {
                let patch = &patches[&item.key];
                assert_eq!((item.order, item.shown, item.ready), (traversal_key(&item.key), patch.shown, patch.drawn.is_none_or(|(_, mesh)| uploaded.is_uploaded(mesh))), "the kept state of {:?} drifted", item.key);
            }
        }
    }

    fn highest_level(&self) -> u8 {
        self.per_level.iter().rposition(|&count| count > 0).unwrap_or(0) as u8
    }
}

#[derive(Resource, Default)]
struct Streamer {
    live: LiveSet,
    pending: Vec<(NodeKey, Task<PatchRow>)>,
    nearest_last: NearestQueue,
    leaf_centres: Vec<DVec3>,
    leaf_orders: Vec<u64>,
    leaf_flags: Vec<u8>,
    far_faces: FarFaceCache,
    cut: Vec<(u64, NodeKey)>,
    cut_work: CutWork,
    cut_version: u64,
    cut_due: bool,
    covers: KeySet,
    planned_forward: Option<DVec3>,
    camera: Option<DVec3>,
    seen: Option<DVec3>,
    ground: f64,
    leaves: Vec<NodeKey>,
    bookkeeping_due: bool,
    stage: usize,
    stage_frames: u32,
    stage_anchor: Option<DVec3>,
    visible: Vec<u32>,
    first_view_done: bool,
    rehome_due: bool,
    retirement: Retirement,
}

#[derive(Default)]
struct Retirement {
    generation: Option<u64>,
    full_due: bool,
}

impl Streamer {
    fn leaf_index(&self, key: &NodeKey) -> Option<usize> {
        self.leaf_orders.binary_search(&traversal_key(key)).ok()
    }

    fn near_wait(&self, short: &[ShortGround], drawn: &KeySet) -> NearWait {
        let (ready, uploading): (Vec<&LiveItem>, Vec<&LiveItem>) = self.live.ordered.iter().partition(|item| item.ready);
        let ready: Vec<(u64, NodeKey)> = ready.iter().map(|item| (item.order, item.key)).collect();
        let pending: Vec<NodeKey> = self.pending.iter().map(|(key, _)| *key).chain(uploading.iter().map(|item| item.key)).collect();
        near_wait(short, drawn, &ready, &pending, &self.nearest_last.leaves)
    }

    fn advance_stage(&mut self, to: usize) {
        if to > self.stage {
            self.stage = to;
            self.stage_frames = 0;
            self.camera = None;
        }
    }

    fn end_first_view(&mut self) {
        if !self.first_view_done {
            self.first_view_done = true;
            set_first_view(false);
        }
    }
}

fn overlaps(a: NodeKey, b: NodeKey) -> bool {
    let (coarse, fine) = if a.level <= b.level { (a, b) } else { (b, a) };
    let shift = fine.level - coarse.level;
    a.face == b.face && fine.x >> shift == coarse.x && fine.y >> shift == coarse.y
}

fn parent(key: NodeKey) -> Option<NodeKey> {
    (key.level > 0).then(|| NodeKey { face: key.face, level: key.level - 1, x: key.x >> 1, y: key.y >> 1 })
}

fn patch_mesh(patch: PatchMesh) -> Mesh {
    let heights: Vec<[f32; 2]> = patch.height.iter().map(|&height| [height, NO_LAYER]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, patch.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, patch.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, patch.climate)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, heights)
        .with_inserted_indices(Indices::U32(patch.indices))
}

struct Priority {
    radius: f64,
    camera: DVec3,
    forward: DVec3,
    relief: f64,
    horizon: f64,
}

impl Priority {
    fn new(radius: f64, camera: DVec3, forward: DVec3) -> Self {
        let relief = relief_bound_m(radius);
        let horizon = horizon_m(radius, camera.length() - radius) + horizon_m(radius, relief);
        Self { radius, camera, forward, relief, horizon }
    }

    #[cfg(test)]
    fn class_and_distance_squared(&self, key: NodeKey) -> (u8, f64) {
        self.class_and_distance_squared_from(key, key.centre_dir())
    }

    fn class_and_distance_squared_from(&self, key: NodeKey, centre_dir: DVec3) -> (u8, f64) {
        let reach = key.size_m(self.radius) * 0.75 + self.relief;
        let offset = centre_dir * self.radius - self.camera;
        let ahead = offset.dot(self.forward) > -reach;
        let distance_squared = offset.length_squared();
        let within = distance_squared.sqrt() <= self.horizon + reach;
        (u8::from(!(ahead && within)), distance_squared)
    }
}

#[cfg(test)]
fn priority_class(key: NodeKey, radius: f64, camera: DVec3, forward: DVec3) -> u8 {
    Priority::new(radius, camera, forward).class_and_distance_squared(key).0
}

const VIEW_RELIEF_M: f64 = 50.0;
const DEFAULT_VIEW_FOV_RAD: f64 = std::f64::consts::FRAC_PI_4;
const DEFAULT_VIEW_ASPECT: f64 = 16.0 / 9.0;

struct ViewCone {
    camera: DVec3,
    forward: DVec3,
    ground_radius: f64,
    half_angle: f64,
}

impl ViewCone {
    fn new(projection: Option<&Projection>, camera: DVec3, forward: DVec3, ground_radius: f64) -> Self {
        let (fov, aspect) = match projection {
            Some(Projection::Perspective(perspective)) => (f64::from(perspective.fov), f64::from(perspective.aspect_ratio)),
            _ => (DEFAULT_VIEW_FOV_RAD, DEFAULT_VIEW_ASPECT),
        };
        let half_angle = ((fov * 0.5).tan() * (1.0 + aspect * aspect).sqrt()).atan();
        Self { camera, forward, ground_radius, half_angle }
    }

    fn contains(&self, key: NodeKey, centre_dir: DVec3, radius: f64) -> bool {
        let offset = centre_dir * self.ground_radius - self.camera;
        let distance = offset.length();
        let reach = key.size_m(radius) * 0.75 + VIEW_RELIEF_M;
        if distance <= reach {
            return true;
        }
        let angle = (offset.dot(self.forward) / distance).clamp(-1.0, 1.0).acos();
        angle - (reach / distance).min(1.0).asin() <= self.half_angle
    }
}

fn staged_leaves(leaves: Vec<NodeKey>, coarsening: u8) -> Vec<NodeKey> {
    if coarsening == 0 {
        return leaves;
    }
    let finest = leaves.iter().map(|key| key.level).max().unwrap_or(0);
    let level = finest.saturating_sub(coarsening);
    let mut staged: Vec<NodeKey> = leaves.iter().map(|key| ancestor_at(*key, level)).collect();
    staged.dedup();
    staged
}

const NEAREST_BATCH: usize = 32;
const COVER_LEVELS: u8 = 3;
const REPLAN_TURN_COS: f64 = 0.984_807_753;
const HIDDEN_SHIELD_LIMIT: usize = super::atlas::ATLAS_LAYERS * 3 / 4;

fn cover_for(key: NodeKey, live: &KeyMap<LivePatch>) -> Option<NodeKey> {
    if key.level < COVER_LEVELS {
        return None;
    }
    let mut ancestor = key;
    for _ in 0..COVER_LEVELS {
        ancestor = parent(ancestor)?;
        if live.contains_key(&ancestor) {
            return None;
        }
    }
    Some(ancestor)
}

type MissingLeaf = (u8, f64, NodeKey, u32);

fn nearest_order(leaf: &MissingLeaf) -> (std::cmp::Reverse<u8>, std::cmp::Reverse<u64>, u32) {
    (std::cmp::Reverse(leaf.0), std::cmp::Reverse(leaf.1.to_bits()), leaf.3)
}

#[derive(Default)]
struct NearestQueue {
    leaves: Vec<MissingLeaf>,
    sorted: usize,
}

impl NearestQueue {
    fn replace(&mut self, leaves: Vec<MissingLeaf>) {
        self.leaves = leaves;
        self.sorted = 0;
    }

    fn take(&mut self) -> Vec<MissingLeaf> {
        self.sorted = 0;
        let mut leaves = std::mem::take(&mut self.leaves);
        leaves.clear();
        leaves
    }

    fn len(&self) -> usize {
        self.leaves.len()
    }

    fn pop(&mut self) -> Option<NodeKey> {
        let count = self.leaves.len();
        if count == 0 {
            return None;
        }
        if self.sorted == 0 {
            let batch = NEAREST_BATCH.min(count);
            if batch < count {
                self.leaves.select_nth_unstable_by_key(count - batch, nearest_order);
            }
            self.leaves[count - batch..].sort_unstable_by_key(nearest_order);
            self.sorted = batch;
        }
        self.sorted -= 1;
        self.leaves.pop().map(|leaf| leaf.2)
    }
}

fn spread_bits(value: u64) -> u64 {
    let mut bits = value & 0xffff_ffff;
    bits = (bits | (bits << 16)) & 0x0000_ffff_0000_ffff;
    bits = (bits | (bits << 8)) & 0x00ff_00ff_00ff_00ff;
    bits = (bits | (bits << 4)) & 0x0f0f_0f0f_0f0f_0f0f;
    bits = (bits | (bits << 2)) & 0x3333_3333_3333_3333;
    (bits | (bits << 1)) & 0x5555_5555_5555_5555
}

fn traversal_order(key: &NodeKey) -> (u8, u64, u8) {
    let shift = 32 - u32::from(key.level);
    (key.face, spread_bits(u64::from(key.x) << shift) | (spread_bits(u64::from(key.y) << shift) << 1), key.level)
}

const LIVE: u8 = 1;
const READY: u8 = 2;
const HIDDEN: u8 = 4;
const SHOWN: u8 = 8;
const FILL_LEVEL_STEP: f64 = 1e-3;

fn readiness(live: bool, ready: bool) -> u8 {
    (if live { LIVE } else { 0 }) | if ready { READY } else { 0 }
}

const ORDER_LEVEL_BITS: u32 = 5;
const ORDER_LEVEL_MASK: u64 = (1 << ORDER_LEVEL_BITS) - 1;
const ORDER_CODE_DROP: u32 = 64 - 2 * CUT_LEVEL_LIMIT;

fn packed_order(face: u8, code: u64, level: u8) -> u64 {
    debug_assert!(u32::from(level) <= CUT_LEVEL_LIMIT, "level {level} does not fit a packed order");
    (u64::from(face) << (ORDER_LEVEL_BITS + 2 * CUT_LEVEL_LIMIT)) | ((code >> ORDER_CODE_DROP) << ORDER_LEVEL_BITS) | u64::from(level)
}

fn traversal_key(key: &NodeKey) -> u64 {
    let (face, code, level) = traversal_order(key);
    packed_order(face, code, level)
}

struct SelectionDiff {
    added: Vec<NodeKey>,
    removed: Vec<NodeKey>,
    centres: Vec<DVec3>,
    flags: Vec<u8>,
}

struct Cut<'a> {
    keys: &'a [NodeKey],
    orders: &'a [u64],
}

fn selection_diff(old: Cut, old_centres: &[DVec3], old_flags: &[u8], new: Cut, flags_of: impl Fn(&NodeKey) -> u8) -> SelectionDiff {
    let reusable = old_centres.len() == old.keys.len() && old_flags.len() == old.keys.len();
    let mut diff = SelectionDiff { added: Vec::new(), removed: Vec::new(), centres: Vec::with_capacity(new.keys.len()), flags: Vec::with_capacity(new.keys.len()) };
    let (mut at_old, mut at_new) = (0, 0);
    while at_old < old.keys.len() && at_new < new.keys.len() {
        match old.orders[at_old].cmp(&new.orders[at_new]) {
            std::cmp::Ordering::Equal => {
                let key = &new.keys[at_new];
                diff.centres.push(if reusable { old_centres[at_old] } else { key.centre_dir() });
                diff.flags.push(if reusable { old_flags[at_old] } else { flags_of(key) });
                at_old += 1;
                at_new += 1;
            }
            std::cmp::Ordering::Less => {
                diff.removed.push(old.keys[at_old]);
                at_old += 1;
            }
            std::cmp::Ordering::Greater => {
                let key = &new.keys[at_new];
                diff.added.push(*key);
                diff.centres.push(key.centre_dir());
                diff.flags.push(flags_of(key));
                at_new += 1;
            }
        }
    }
    diff.removed.extend_from_slice(&old.keys[at_old..]);
    for key in &new.keys[at_new..] {
        diff.added.push(*key);
        diff.centres.push(key.centre_dir());
        diff.flags.push(flags_of(key));
    }
    diff
}

#[cfg(test)]
fn leaves_at(source: &Source, position: DVec3) -> Vec<NodeKey> {
    coded_leaves_at(source, position).0
}

const SELECTION_LAG_SHARE: f64 = 0.04;
const SELECTION_LAG_FLOOR_M: f64 = 0.5;

fn selection_lag_m(position: DVec3, radius: f64, ground: f64) -> f64 {
    ((position.length() - radius - ground) * SELECTION_LAG_SHARE).max(SELECTION_LAG_FLOOR_M)
}

fn cached_leaves_at(source: &Source, far_faces: &mut FarFaceCache, position: DVec3, ground: f64) -> (Vec<NodeKey>, Vec<u64>) {
    let radius = source.config.radius;
    far_faces.select(&source.config.at(position, ground), position, position.length() - radius)
}

fn coded_leaves_at(source: &Source, position: DVec3) -> (Vec<NodeKey>, Vec<u64>) {
    let radius = source.config.radius;
    let ground = source.planet.height(position.normalize().to_array(), radius);
    select_coded_leaves(&source.config.at(position, ground), position, position.length() - radius)
}

fn ordered_stage(leaves: (Vec<NodeKey>, Vec<u64>), coarsening: u8) -> (Vec<NodeKey>, Vec<u64>) {
    let (keys, codes) = leaves;
    if coarsening == 0 {
        let orders = keys.iter().zip(&codes).map(|(key, code)| packed_order(key.face, *code, key.level)).collect();
        return (keys, orders);
    }
    let staged = staged_leaves(keys, coarsening);
    let orders = staged.iter().map(traversal_key).collect();
    (staged, orders)
}

fn plan_leaves(
    source: Res<Source>,
    origin: Res<FloatingOrigin>,
    camera: Query<(&Transform, Option<&Projection>), With<Camera3d>>,
    uploaded: Res<UploadedMeshes>,
    mut streamer: ResMut<Streamer>,
    mut selected: ResMut<SelectedLeaves>,
    mut stats: ResMut<PlanetLodStats>,
    stages: Option<Res<FirstViewStages>>,
) {
    crate::frame_clock::timed(0, || {
    let Ok((transform, projection)) = camera.single() else { return };
    let position = origin.to_world(transform.translation) - source.centre;
    let forward = transform.forward().as_vec3().as_dvec3();
    let turned = streamer.planned_forward.is_none_or(|planned| planned.dot(forward) < REPLAN_TURN_COS);
    let moving = streamer.seen.replace(position) != Some(position);
    if streamer.camera != Some(position) {
        let anchor = *streamer.stage_anchor.get_or_insert(position);
        if anchor.distance(position) > STAGE_MOVE_LIMIT_M || stages.is_some_and(|stages| !stages.0) {
            streamer.advance_stage(FINAL_STAGE);
            streamer.end_first_view();
        }
    }
    let radius = source.config.radius;
    let select = match streamer.camera {
        Some(last) => last != position && !(moving && last.distance(position) < selection_lag_m(position, radius, streamer.ground)),
        None => true,
    };
    if !select && !turned {
        return;
    }
    let streamer = &mut *streamer;
    let selected = &mut *selected;
    let mut changed = false;
    if select {
        streamer.camera = Some(position);
        streamer.ground = source.planet.height(position.normalize().to_array(), radius);
        stats.selections += 1;
        let (leaves, orders) = ordered_stage(cached_leaves_at(&source, &mut streamer.far_faces, position, streamer.ground), STAGE_COARSENING[streamer.stage]);
        stats.far_faces_reused = streamer.far_faces.reused;
        stats.far_faces_recorded = streamer.far_faces.recorded;
        stats.far_faces_walked = streamer.far_faces.walked;
        stats.faces_too_fast = streamer.far_faces.too_fast;
        stats.camera_face_reused = streamer.far_faces.camera_face_reused;
        let same_cut = orders.len() == streamer.leaf_orders.len() && orders.iter().zip(&streamer.leaf_orders).all(|(new, old)| new == old);
        if !same_cut || selected.generation == 0 {
            let live = &streamer.live.patches;
            let flags_of = |key: &NodeKey| match live.get(key) {
                Some(patch) => readiness(true, patch.drawn.is_none_or(|(_, mesh)| uploaded.is_uploaded(mesh))),
                None => 0,
            };
            let SelectionDiff { added, removed, centres, flags } = selection_diff(
                Cut { keys: &streamer.leaves, orders: &streamer.leaf_orders },
                &streamer.leaf_centres,
                &streamer.leaf_flags,
                Cut { keys: &leaves, orders: &orders },
                flags_of,
            );
            streamer.leaves = leaves;
            streamer.leaf_orders = orders;
            streamer.leaf_centres = centres;
            streamer.leaf_flags = flags;
            if !added.is_empty() || !removed.is_empty() || selected.generation == 0 {
                changed = true;
                streamer.cut_due |= added.iter().any(|key| streamer.live.patches.contains_key(key));
                stats.bookkeeping_passes += 1;
                for key in &removed {
                    selected.keys.remove(key);
                }
                selected.keys.extend(added.iter().copied());
                streamer.retirement.generation = Some(selected.generation + 1);
            }
        }
    }
    if !changed && !turned {
        return;
    }
    let priority = Priority::new(source.config.radius, position, forward);
    let view = ViewCone::new(projection, position, forward, radius + streamer.ground);
    let staging = !streamer.first_view_done;
    let Streamer { leaves, leaf_centres, leaf_flags, leaf_orders, cut, live, pending, nearest_last, visible, covers, planned_forward, bookkeeping_due, .. } = streamer;
    let stand_in_over = |index: usize, key: &NodeKey| {
        let at = cut.partition_point(|(order, _)| *order <= leaf_orders[index]);
        at.checked_sub(1).is_some_and(|at| cut[at].1.level < key.level && overlaps(cut[at].1, *key))
    };
    let pending_keys: KeySet = pending.iter().map(|(key, _)| *key).collect();
    let mut fills: KeyMap<(u8, f64)> = KeyMap::default();
    if !staging {
        let mut hidden_leaves: Vec<(u8, f64, usize)> = Vec::new();
        for (index, (key, centre)) in leaves.iter().zip(leaf_centres.iter()).enumerate() {
            if leaf_flags[index] & SHOWN != 0 {
                continue;
            }
            let (class, distance_squared) = priority.class_and_distance_squared_from(*key, *centre);
            if class == 0 {
                hidden_leaves.push((u8::from(!view.contains(*key, *centre, source.config.radius)), distance_squared, index));
            }
        }
        hidden_leaves.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut walked = KeySet::default();
        let absent = |key: &NodeKey| !live.patches.contains_key(key) && !pending_keys.contains(key);
        for (out_of_view, distance_squared, index) in hidden_leaves {
            let key = leaves[index];
            let at = cut.partition_point(|(order, _)| *order <= leaf_orders[index]);
            let Some(stand_in) = at.checked_sub(1).map(|at| cut[at].1).filter(|stand_in| stand_in.level < key.level && overlaps(*stand_in, key)) else { continue };
            let chain_order = |level: u8| (1 + 2 * out_of_view, distance_squared + f64::from(level) * FILL_LEVEL_STEP);
            if absent(&key) {
                fills.entry(key).or_insert(chain_order(key.level));
            }
            let mut node = key;
            while let Some(up) = parent(node) {
                for (dx, dy) in [(0u32, 0u32), (1, 0), (0, 1), (1, 1)] {
                    let sibling = NodeKey { face: up.face, level: node.level, x: 2 * up.x + dx, y: 2 * up.y + dy };
                    if sibling != node && absent(&sibling) {
                        fills.entry(sibling).or_insert(chain_order(sibling.level));
                    }
                }
                if up == stand_in || !walked.insert(up) {
                    break;
                }
                node = up;
            }
        }
    }
    let cover_on = !staging && !live.patches.is_empty();
    let is_pending = |key: &NodeKey| pending_keys.contains(key);
    visible.clear();
    covers.clear();
    let mut missing = nearest_last.take();
    for (index, ((key, centre), flags)) in leaves.iter().zip(leaf_centres.iter()).zip(leaf_flags.iter_mut()).enumerate() {
        let is_live = *flags & LIVE != 0;
        let mut hidden = false;
        if staging || !is_live {
            let wanted = !is_live && !is_pending(key);
            if staging || wanted {
                let (class, distance_squared) = priority.class_and_distance_squared_from(*key, *centre);
                if staging && class == 0 {
                    visible.push(index as u32);
                }
                if wanted {
                    if let Some((queue_class, order)) = fills.remove(key) {
                        missing.push((queue_class, order, *key, index as u32));
                    } else if class == 0 {
                        missing.push((2 + 2 * u8::from(!view.contains(*key, *centre, source.config.radius)), distance_squared, *key, index as u32));
                    } else {
                        missing.push((6, distance_squared, *key, index as u32));
                    }
                    if cover_on {
                        if class != 0 {
                            hidden = true;
                        } else if let Some(cover) = cover_for(*key, &live.patches).filter(|_| !stand_in_over(index, key)) {
                            if covers.insert(cover) && !is_pending(&cover) {
                                let (_, cover_distance) = priority.class_and_distance_squared_from(cover, cover.centre_dir());
                                missing.push((0, cover_distance, cover, index as u32));
                            }
                        }
                    }
                }
            }
        }
        *flags = if hidden { *flags | HIDDEN } else { *flags & !HIDDEN };
    }
    for (fill, (queue_class, order)) in &fills {
        if !covers.contains(fill) && leaf_orders.binary_search(&traversal_key(fill)).is_err() {
            missing.push((*queue_class, *order, *fill, u32::MAX));
        }
    }
    *planned_forward = Some(forward);
    nearest_last.replace(missing);
    *bookkeeping_due = true;
    if changed {
        selected.camera = position;
        selected.generation += 1;
        selected.staged = streamer.stage < FINAL_STAGE;
    }
});
}

#[derive(Resource)]
struct ClimateSeed(i32);

fn spawn_climate(mut bake: ResMut<ClimateBake>, seed: Res<ClimateSeed>) {
    if bake.baking.is_some() || bake.ready.is_some() {
        return;
    }
    let seed = seed.0;
    if let Some(shipped) = shipped_climate(seed) {
        bake.ready = Some(Arc::new(shipped));
        return;
    }
    bake.baking = Some(AsyncComputeTaskPool::get().spawn(timed_bake("climate", bake_climate(seed))));
}

fn poll_climate(mut bake: ResMut<ClimateBake>) {
    let Some(task) = bake.baking.as_mut() else { return };
    if let Some(baked) = check_ready(task) {
        bake.baking = None;
        bake.ready = Some(baked);
    }
}

fn start_tasks(source: Res<Source>, climate: Res<ClimateBake>, mut streamer: ResMut<Streamer>, mut stats: ResMut<PlanetLodStats>) {
    crate::frame_clock::timed(1, || {
    let Some(baked) = climate.ready().cloned() else {
        stats.waiting_on_climate = streamer.nearest_last.len();
        return;
    };
    stats.waiting_on_climate = 0;
    let time_budget = crate::frame_clock::budget_start();
    let mut started = 0usize;
    let in_flight = TASKS_IN_FLIGHT.load(std::sync::atomic::Ordering::Relaxed);
    while streamer.pending.len() < in_flight {
        if started > 0 && !crate::frame_clock::within_budget(time_budget) {
            break;
        }
        let Some(key) = streamer.nearest_last.pop() else { break };
        let (planet, config, baked) = (source.planet.clone(), source.config.clone(), baked.clone());
        #[cfg(target_arch = "wasm32")]
        let task = if super::offload::available() {
            AsyncComputeTaskPool::get().spawn(async move {
                match super::offload::build_patch(key).await {
                    Some(patch) => patch,
                    None => sliced(build_patch_sliced(&planet, &baked, &config, key)).await,
                }
            })
        } else {
            AsyncComputeTaskPool::get().spawn(sliced(async move { build_patch_sliced(&planet, &baked, &config, key).await }))
        };
        #[cfg(not(target_arch = "wasm32"))]
        let task = AsyncComputeTaskPool::get().spawn(sliced(async move { build_patch_sliced(&planet, &baked, &config, key).await }));
        streamer.pending.push((key, task));
        started += 1;
    }
});
}

fn finish_tasks(
    mut commands: Commands,
    budget: Option<Res<crate::planet_veg::stream::StreamBudget>>,
    source: Res<Source>,
    origin: Res<FloatingOrigin>,
    material: Res<TerrainMaterialHandle>,
    mut meshes: ResMut<Assets<Mesh>>,
    uploaded: Res<UploadedMeshes>,
    mut streamer: ResMut<Streamer>,
    mut stats: ResMut<PlanetLodStats>,
    atlas_enabled: Option<Res<AtlasEnabled>>,
    mut atlas: Option<ResMut<HeightAtlas>>,
    mut instances: Option<ResMut<InstanceTable>>,
    mut dug: Option<ResMut<DugGround>>,
) {
    crate::frame_clock::timed(2, || {
    let atlas_on = atlas_enabled.as_deref().is_some_and(|flag| flag.0);
    let finishes = if atlas_on { ATLAS_FINISHES_PER_FRAME.load(std::sync::atomic::Ordering::Relaxed) } else { PATCH_SPAWNS_PER_FRAME };
    let spawn_limit = finishes * budget.as_ref().map_or(1, |budget| budget.scale);
    let mut finished = Vec::new();
    let mut index = 0;
    while index < streamer.pending.len() && finished.len() < spawn_limit {
        match check_ready(&mut streamer.pending[index].1) {
            Some(patch) => finished.push((streamer.pending.remove(index).0, patch)),
            None => index += 1,
        }
    }
    stats.spawned_this_frame = finished.len();
    stats.built += finished.len();
    stats.max_spawned_in_frame = stats.max_spawned_in_frame.max(finished.len());
    streamer.bookkeeping_due |= !finished.is_empty();
    if uploaded.take_news() {
        streamer.bookkeeping_due = true;
        streamer.retirement.full_due = true;
    }
    if let Some(atlas) = atlas.as_deref_mut().filter(|_| atlas_on) {
        atlas.layers.aim_at_run(finished.len());
    }
    for (key, patch) in finished {
        if let Some(dug) = dug.as_deref_mut().filter(|dug| dug.wants(&key)) {
            dug.keep(key, &patch);
        }
        let local = origin.to_local(patch.origin + source.centre);
        let (min_elevation, max_elevation) = (patch.min_elevation, patch.max_elevation);
        let (patch, placed) = match (atlas_on, atlas.as_deref_mut(), instances.as_deref_mut()) {
            (true, Some(atlas), Some(instances)) => match atlas.layers.allocate(key) {
                Some(layer) => {
                    atlas.stage_row(layer, patch.row);
                    instances.insert_drawn(key, local.to_array(), layer, false);
                    (None, true)
                }
                None => (Some(patch), false),
            },
            _ => (Some(patch), false),
        };
        let (drawn, row) = match patch.filter(|_| !placed) {
            Some(patch) => {
                let mesh = meshes.add(patch_mesh(mesh_from_row(&patch)));
                let mesh_id = mesh.id();
                uploaded.watch(mesh_id);
                let entity = commands.spawn((Mesh3d(mesh), MeshMaterial3d(material.0.clone()), Transform::from_translation(local), OriginRelative, PatchKey(key), Visibility::Hidden)).id();
                (Some((entity, mesh_id)), atlas_on.then(|| Box::new(patch)))
            }
            None => (None, None),
        };
        if let Some(index) = streamer.leaf_index(&key) {
            let flags = &mut streamer.leaf_flags[index];
            *flags = (*flags & HIDDEN) | readiness(true, drawn.is_none_or(|(_, mesh)| uploaded.is_uploaded(mesh)));
        }
        streamer.cut_due = true;
        if let Some(old) = streamer.live.insert(key, LivePatch { drawn, row, min_elevation, max_elevation, shown: false, seen: false }) {
            if let Some((entity, mesh)) = old.drawn {
                uploaded.forget(mesh);
                commands.entity(entity).despawn();
            }
        }
    }
});
}

fn retire_patches(mut commands: Commands, selected: Res<SelectedLeaves>, uploaded: Res<UploadedMeshes>, cut: Option<Res<DrawCut>>, mut streamer: ResMut<Streamer>, mut stats: ResMut<PlanetLodStats>, mut atlas: Option<ResMut<HeightAtlas>>, mut instances: Option<ResMut<InstanceTable>>, mut dug: Option<ResMut<DugGround>>, time: Option<Res<Time<Real>>>) {
    let morph_at = time.map(|time| time.elapsed_secs()).filter(|_| LOD_MORPH.load(std::sync::atomic::Ordering::Relaxed));
    if let (Some(instances), Some(now)) = (instances.as_deref_mut(), morph_at) {
        instances.advance_morphs(now);
    }
    if dug.as_deref_mut().is_some_and(DugGround::take_news) {
        streamer.bookkeeping_due = true;
        streamer.cut_due = true;
    }
    crate::frame_clock::timed(3, || {
    if !streamer.bookkeeping_due {
        return;
    }
    stats.bookkeeping_passes += 1;
    let streamer = &mut *streamer;
    let full_pass = streamer.retirement.full_due || streamer.retirement.generation != Some(selected.generation);
    let cut_now = std::mem::take(&mut streamer.cut_due) || full_pass;
    streamer.live.sync_order(&uploaded);
    match_leaves(&mut streamer.live.ordered, &streamer.leaf_orders);
    if full_pass {
        for flags in streamer.leaf_flags.iter_mut() {
            *flags &= HIDDEN;
        }
        for item in streamer.live.ordered.iter().filter(|item| item.leaf != NOT_SELECTED) {
            streamer.leaf_flags[item.leaf as usize] |= readiness(true, item.ready);
        }
        streamer.retirement.generation = Some(selected.generation);
        streamer.retirement.full_due = false;
    }
    if cut_now {
        let cut_on = cut.as_ref().map_or_else(|| DRAW_CUT.load(std::sync::atomic::Ordering::Relaxed), |cut| cut.0);
        let LiveSet { ordered, holding, .. } = &mut streamer.live;
        let dug = dug.as_deref().filter(|dug| cut_on && dug.holds_any());
        if dug.is_some() || *holding {
            *holding = hold_undressed(ordered, &mut streamer.cut_work, dug);
        }
        apply_draw_cut(streamer, instances.as_deref_mut(), &mut commands, cut_on, morph_at);
    }
    #[cfg(test)]
    if cut.as_ref().map_or_else(|| DRAW_CUT.load(std::sync::atomic::Ordering::Relaxed), |cut| cut.0) {
        assert_eq!(streamer.cut.iter().map(|(_, key)| *key).collect::<KeySet>(), tests::recursive_cut(&streamer.live.ordered), "the kept cut is stale for this selection");
    }
    let under_pressure = streamer.live.patches.len() > HIDDEN_SHIELD_LIMIT;
    let covering = mark_covers(&mut streamer.live.ordered, &streamer.leaf_orders, &streamer.leaf_flags, &mut streamer.cut_work.ancestors);
    let (flags, orders) = (&streamer.leaf_flags, &streamer.leaf_orders);
    let unready = flags.iter().filter(|flags| **flags & READY == 0).count();
    let visible_ready = streamer.visible.iter().all(|index| flags[*index as usize] & READY != 0);
    let unselected = || streamer.live.ordered.iter().filter(|item| item.leaf == NOT_SELECTED);
    let extras = unselected().count();
    let replaced: Vec<NodeKey> = unselected().filter(|item| !item.shown && !item.covers && !is_shielded(item, orders, flags, under_pressure)).map(|item| item.key).collect();
    #[cfg(test)]
    {
        let live = &streamer.live.patches;
        let leaves = &streamer.leaves;
        let ready = |key: &NodeKey| live.get(key).is_some_and(|patch| patch.drawn.is_none_or(|(_, mesh)| uploaded.is_uploaded(mesh)));
        let shown = |key: &NodeKey| live.get(key).is_some_and(|patch| patch.shown);
        let extra_set: KeySet = live.keys().filter(|key| !selected.keys.contains(*key)).copied().collect();
        assert_eq!(unselected().map(|item| item.key).collect::<KeySet>(), extra_set, "the unselected live patches drifted");
        assert_eq!(extras, extra_set.len());
        assert_eq!(leaves.iter().copied().collect::<KeySet>(), selected.keys, "the ordered leaves drifted from the selection");
        for (key, flags) in leaves.iter().zip(flags) {
            assert_eq!(flags & (LIVE | READY), readiness(live.contains_key(key), ready(key)), "the kept readiness of {key:?} drifted");
        }
        let unready_set: KeySet = selected.keys.iter().filter(|leaf| !ready(leaf)).copied().collect();
        let hidden_set: KeySet = leaves.iter().zip(flags).filter(|(_, flags)| *flags & HIDDEN != 0).map(|(key, _)| *key).collect();
        let mut covering_set = KeySet::default();
        for leaf in &unready_set {
            let mut key = parent(*leaf);
            while let Some(ancestor) = key {
                if live.contains_key(&ancestor) && (!covering_set.insert(ancestor) || ready(&ancestor)) {
                    break;
                }
                key = parent(ancestor);
            }
        }
        let walked = |key: &NodeKey| {
            covering_set.contains(key) || std::iter::successors(parent(*key), |up| parent(*up)).any(|up| unready_set.contains(&up) && !(under_pressure && hidden_set.contains(&up)))
        };
        let expected: KeySet = extra_set.iter().filter(|key| !walked(key) && !shown(key)).copied().collect();
        assert_eq!(covering, covering_set.len());
        assert_eq!(unselected().filter(|item| item.covers).map(|item| item.key).collect::<KeySet>(), covering_set, "the ordered cover walk differs from the per-leaf walk");
        assert_eq!(replaced.iter().copied().collect::<KeySet>(), expected, "the ordered shields differ from the ancestor walk");
        assert_eq!(unready, unready_set.len());
    }
    stats.selected = selected.keys.len();
    stats.unready = unready;
    stats.extras = extras;
    stats.covering = covering;
    stats.retired += replaced.len();
    for key in replaced {
        if let Some(patch) = streamer.live.remove(&key) {
            stats.retired_unseen += usize::from(!patch.seen);
            if let Some(atlas) = atlas.as_mut() {
                streamer.rehome_due |= atlas.release(key).is_some();
            }
            if let Some(instances) = instances.as_mut() {
                instances.remove(key);
            }
            if let Some((entity, mesh)) = patch.drawn {
                uploaded.forget(mesh);
                commands.entity(entity).despawn();
            }
        }
    }
    if visible_ready {
        if streamer.stage < FINAL_STAGE {
            let next = streamer.stage + 1;
            streamer.advance_stage(next);
        } else {
            streamer.end_first_view();
        }
    }
});
}

fn apply_draw_cut(streamer: &mut Streamer, mut instances: Option<&mut InstanceTable>, commands: &mut Commands, cut_on: bool, morph_at: Option<f32>) {
    streamer.cut_version += 1;
    let Streamer { live: LiveSet { patches, ordered, .. }, cut, cut_work, leaf_flags, .. } = streamer;
    if cut_on {
        draw_cut(ordered, cut_work);
    } else {
        cut_work.drawn.clear();
        cut_work.drawn.extend(ordered.iter().map(|item| item.ready));
    }
    for flags in leaf_flags.iter_mut() {
        *flags &= !SHOWN;
    }
    cut.clear();
    let mut drawn_before: Option<u64> = None;
    for (item, wanted) in ordered.iter_mut().zip(cut_work.drawn.iter().copied()) {
        if item.shown {
            drawn_before = Some(item.order);
        }
        if wanted {
            cut.push((item.order, item.key));
            if item.leaf != NOT_SELECTED {
                leaf_flags[item.leaf as usize] |= SHOWN;
            }
        }
        if item.shown == wanted {
            continue;
        }
        let Some(patch) = patches.get_mut(&item.key) else { continue };
        item.shown = wanted;
        patch.shown = wanted;
        patch.seen |= wanted;
        match patch.drawn {
            Some((entity, _)) => {
                commands.entity(entity).insert(if wanted { Visibility::Inherited } else { Visibility::Hidden });
            }
            None => {
                if let Some(instances) = instances.as_deref_mut() {
                    instances.set_drawn(item.key, wanted);
                    let refines = wanted && drawn_before.is_some_and(|before| before != item.order && order_contains(before, item.order));
                    if morph_at.is_some() && refines {
                        instances.begin_morph(item.key);
                    }
                }
            }
        }
    }
    #[cfg(test)]
    if cut_on {
        assert_eq!(cut.iter().map(|(_, key)| *key).collect::<KeySet>(), tests::recursive_cut(ordered), "the linear cut differs from the recursive cut");
        let drawn_set: KeySet = cut.iter().map(|(_, key)| *key).collect();
        for (_, key) in cut.iter() {
            assert!(!std::iter::successors(parent(*key), |up| parent(*up)).any(|up| drawn_set.contains(&up)), "{key:?} is drawn under a drawn ancestor");
        }
    }
}

fn rehome_mesh_patches(mut commands: Commands, source: Res<Source>, origin: Res<FloatingOrigin>, uploaded: Res<UploadedMeshes>, mut streamer: ResMut<Streamer>, mut atlas: Option<ResMut<HeightAtlas>>, mut instances: Option<ResMut<InstanceTable>>) {
    if !std::mem::take(&mut streamer.rehome_due) {
        return;
    }
    let (Some(atlas), Some(instances)) = (atlas.as_deref_mut(), instances.as_deref_mut()) else { return };
    let streamer = &mut *streamer;
    let keys: Vec<NodeKey> = streamer.live.patches.iter().filter(|(_, patch)| patch.row.is_some()).map(|(key, _)| *key).collect();
    atlas.layers.aim_at_run(keys.len().min(REHOMES_PER_FRAME));
    for (moved, key) in keys.into_iter().enumerate() {
        if moved == REHOMES_PER_FRAME {
            streamer.rehome_due = true;
            return;
        }
        let Some(layer) = atlas.layers.allocate(key) else { return };
        let Some(patch) = streamer.live.patches.get_mut(&key) else { continue };
        let Some(row) = patch.row.take() else { continue };
        let row = *row;
        instances.insert_drawn(key, origin.to_local(row.origin + source.centre).to_array(), layer, patch.shown);
        atlas.stage_row(layer, row.row);
        streamer.retirement.full_due = true;
        streamer.bookkeeping_due = true;
        if let Some((entity, mesh)) = patch.drawn.take() {
            uploaded.forget(mesh);
            commands.entity(entity).despawn();
        }
    }
}

fn publish_stats(mut streamer: ResMut<Streamer>, mut stats: ResMut<PlanetLodStats>, atlas: Option<Res<HeightAtlas>>) {
    crate::frame_clock::timed(4, || {
    if let Some(atlas) = atlas.as_deref() {
        stats.atlas_peak = atlas.layers.peak();
        stats.atlas_refused = atlas.layers.refused();
    }
    if !streamer.first_view_done {
        streamer.stage_frames += 1;
        if streamer.stage_frames > STAGE_FRAME_LIMIT {
            if streamer.stage < FINAL_STAGE {
                let next = streamer.stage + 1;
                streamer.advance_stage(next);
            } else {
                streamer.end_first_view();
            }
        }
    }
    stats.tasks_in_flight = streamer.pending.len();
    stats.stage = streamer.stage as u8;
    stats.first_view_done = streamer.first_view_done;
    if !std::mem::take(&mut streamer.bookkeeping_due) {
        return;
    }
    stats.bookkeeping_passes += 1;
    let live = &streamer.live;
    stats.live_patches = live.patches.len();
    stats.vertices = live.patches.len() * PATCH_VERTICES;
    stats.triangles = live.patches.len() * PATCH_INDICES / 3;
    stats.highest_level = live.highest_level();
    let (lowest, highest) = live.patches.values().fold((None, 0.0f32), |(lowest, highest), patch| {
        (Some(lowest.map_or(patch.min_elevation, |low: f32| low.min(patch.min_elevation))), highest.max(patch.max_elevation))
    });
    stats.min_elevation = lowest.unwrap_or(0.0);
    stats.max_elevation = highest;
});
}

const HOLE_CHECK_FRAMES: u32 = 30;

fn count_holes(source: Res<Source>, origin: Res<FloatingOrigin>, camera: Query<(&Transform, Option<&Projection>), With<Camera3d>>, uploaded: Res<UploadedMeshes>, streamer: Res<Streamer>, selected: Res<SelectedLeaves>, instances: Option<Res<InstanceTable>>, patches: Query<(&PatchKey, &Visibility, &Mesh3d)>, mut stats: ResMut<PlanetLodStats>, mut frames: Local<u32>) {
    *frames = frames.wrapping_add(1);
    if *frames % HOLE_CHECK_FRAMES != 0 {
        return;
    }
    let Ok((transform, projection)) = camera.single() else { return };
    let position = origin.to_world(transform.translation) - source.centre;
    let priority = Priority::new(source.config.radius, position, transform.forward().as_vec3().as_dvec3());
    let half_fov = match projection {
        Some(Projection::Perspective(perspective)) => f64::from(perspective.fov) * 0.5,
        _ => DEFAULT_FOV_Y_RAD * 0.5,
    };
    let mut drawn: Vec<NodeKey> = instances.as_deref().map(|table| table.drawn_keys().collect()).unwrap_or_default();
    drawn.extend(patches.iter().filter(|(_, visibility, mesh)| **visibility != Visibility::Hidden && uploaded.is_uploaded(mesh.0.id())).map(|(key, ..)| key.0));
    let drawn_set: KeySet = drawn.iter().copied().collect();
    let above = |key: &NodeKey| std::iter::successors(parent(*key), |up| parent(*up)).any(|up| drawn_set.contains(&up));
    let overlaps = drawn.iter().filter(|key| above(key)).count();
    let mut sorted: Vec<(u64, NodeKey)> = drawn.iter().map(|key| (traversal_key(key), *key)).collect();
    sorted.sort_unstable();
    let (mut visible, mut holes) = (0, 0);
    for (key, centre) in streamer.leaves.iter().zip(&streamer.leaf_centres) {
        if priority.class_and_distance_squared_from(*key, *centre).0 != 0 {
            continue;
        }
        visible += 1;
        let covered = drawn_set.contains(key) || above(key) || region_covered(&sorted, *key);
        holes += usize::from(!covered);
    }
    stats.visible_leaves = visible;
    stats.holes = holes;
    stats.overlaps = overlaps;
    stats.drawn_patches = drawn.len();
    let radius = source.config.radius;
    let ground_radius = radius + source.planet.height(position.normalize_or_zero().to_array(), radius);
    let view = NearView { position, forward: transform.forward().as_vec3().as_dvec3(), up: transform.up().as_vec3().as_dvec3(), half_fov, ground_radius };
    let near = near_ground(&view, radius, &selected.keys, &drawn_set);
    stats.near_deficit = near.deficit;
    stats.near_expected = near.expected;
    stats.near_drawn = near.drawn;
    let wait = if near.short.is_empty() {
        NearWait::default()
    } else {
        streamer.near_wait(&near.short, &drawn_set)
    };
    stats.near_stalled = wait.stalled;
    stats.near_ahead = wait.ahead;
}

pub struct PlanetLodPlugin {
    pub planet: Arc<Planet>,
    pub config: QuadtreeConfig,
    pub centre: DVec3,
    pub seed: i32,
}

impl Plugin for PlanetLodPlugin {
    fn build(&self, app: &mut App) {
        mark_main_thread();
        let seed = self.seed;
        app.insert_resource(Source { planet: self.planet.clone(), config: self.config.clone(), centre: self.centre })
            .init_resource::<FloatingOrigin>()
            .insert_resource(ClimateBake { baking: None, ready: None })
            .insert_resource(ClimateSeed(seed))
            .add_systems(Startup, spawn_climate)
            .init_resource::<Streamer>()
            .init_resource::<SelectedLeaves>()
            .init_resource::<PlanetLodStats>()
            .init_resource::<cover::GroundCover>()
            .add_systems(PostUpdate, cover::cover_sky.after(TransformSystems::Propagate).after(CameraUpdateSystems));
        #[cfg(feature = "physics")]
        app.add_plugins(ColliderStreamPlugin);
        app.add_plugins(UploadedMeshesPlugin)
            .add_systems(Update, (rebase_system.run_if(not(resource_exists::<PinnedOrigin>)), (plan_leaves.in_set(LeafSelection), poll_climate, start_tasks, finish_tasks, retire_patches, rehome_mesh_patches, publish_stats, count_holes).chain().run_if(not(resource_exists::<StreamHold>))).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::height::{HashVersion, PlanetConfig};
    use crate::planet_lod::guard::builds_on_main_thread;
    use crate::planet_lod::origin::REBASE_DISTANCE_M;
    use crate::planet_lod::patch::{CORNER_COUNT, GRID_CELLS};
    use crate::planet_lod::quadtree::select_leaves;
    use crate::planet_material::terrain::{TerrainKey, TerrainMaterial, terrain_material};
    use bevy::asset::AssetPlugin;
    use bevy::ecs::schedule::SingleThreadedExecutor;
    use std::time::Duration;

    const TEST_SEED: i32 = 7;
    const PATCH_VERTICES: usize = 144;
    const PATCH_TRIANGLES: usize = 242;
    const FRAME_PAUSE: Duration = Duration::from_millis(5);
    const SETTLE_FRAME_LIMIT: usize = 4000;
    const FRAMES_BEFORE_READY: usize = 30;
    const MOVE_M: f64 = 5000.0;
    const VIEWPORT_HEIGHT: f64 = 1080.0;
    const FOV_Y_RAD: f64 = 1.0;
    const SHORELINE_ALTITUDE_M: f64 = 0.5;
    const GROUND_ALTITUDE_M: f64 = 2.0;
    const STILL_FRAMES: usize = 60;
    const FRAMES_PER_MOVE: usize = 3;
    const NUDGE_M: f32 = 0.001;
    const CRUISE_FRAMES: usize = 300;
    const CRUISE_STEP_M: f64 = 10.0;
    const CRUISE_WARMUP_FRAMES: usize = 120;
    const CRUISE_MIN_COVER: f64 = 0.9;
    const TURN_FRAMES: usize = 360;
    const TURN_WARMUP_FRAMES: usize = 240;
    const TURN_STEP_RAD: f32 = 0.052_359_88;
    const CRUISE_ALTITUDE_M: f64 = 60.0;
    const CRUISE_EASE: f64 = 0.05;
    const CRUISE_FRAME_PAUSE: Duration = Duration::from_millis(4);
    const PASSES_PER_STREAMING_FRAME: usize = 3;

    fn altitudes(radius: f64) -> [(&'static str, f64); 5] {
        [("orbit", radius), ("high", radius * 0.1), ("low", radius * 0.005), ("ground", GROUND_ALTITUDE_M), ("shoreline", SHORELINE_ALTITUDE_M)]
    }

    fn surface_direction() -> DVec3 {
        DVec3::new(0.3, 0.8, 0.5).normalize()
    }

    fn app_at(radius: f64, max_level: u8, camera: DVec3) -> App {
        let planet = Planet::new(&PlanetConfig { seed: TEST_SEED, hpf_res: 128, hash: HashVersion::Integer, relief_scale: None, anchor_dir: [0.0, 1.0, 0.0], radius, carves: Vec::new() });
        let config = QuadtreeConfig { max_level, ..QuadtreeConfig::reference(radius, VIEWPORT_HEIGHT, FOV_Y_RAD) };
        app_with(Arc::new(planet), config, camera)
    }

    fn unstaged(mut app: App) -> App {
        app.insert_resource(FirstViewStages(false));
        app
    }

    #[test]
    fn a_still_camera_starts_on_the_coarse_stage_and_settles_on_the_final_selection() {
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        app.update();
        let expected = expected_leaves(&mut app);
        let ordered: Vec<NodeKey> = expected.iter().copied().collect();
        let coarse: KeySet = staged_leaves(ordered.clone(), STAGE_COARSENING[0]).into_iter().collect();
        assert!(coarse.len() < expected.len());
        let selected = app.world().resource::<SelectedLeaves>();
        assert!(selected.staged);
        assert_eq!(selected.keys, coarse);
        settle(&mut app, &KeySet::default());
        let selected = app.world().resource::<SelectedLeaves>();
        assert!(!selected.staged);
        assert_eq!(selected.keys, expected);
    }

    #[test]
    fn a_camera_that_moves_skips_the_coarse_stages() {
        let radius = 63_600.0;
        let altitude = radius * 0.005;
        let mut app = app_at(radius, 13, surface_direction() * (radius + altitude));
        app.update();
        assert!(app.world().resource::<SelectedLeaves>().staged);
        move_camera_on_surface(&mut app, radius, altitude, MOVE_M);
        app.update();
        let expected = expected_leaves(&mut app);
        let selected = app.world().resource::<SelectedLeaves>();
        assert!(!selected.staged);
        assert_eq!(selected.keys, expected);
    }

    #[test]
    fn the_hole_count_sees_an_unbuilt_view_and_clears_once_it_streams() {
        let radius = 63_600.0;
        let mut app = unstaged(app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M)));
        let never_ready = AsyncComputeTaskPool::get().spawn(std::future::pending());
        app.insert_resource(ClimateBake { baking: Some(never_ready), ready: None });
        run_frames(&mut app, HOLE_CHECK_FRAMES as usize);
        let stats = app.world().resource::<PlanetLodStats>();
        assert!(stats.visible_leaves > 0 && stats.holes == stats.visible_leaves, "nothing is built, so every visible leaf is a hole: {} of {}", stats.holes, stats.visible_leaves);
        let baked = bevy::tasks::block_on(bake_climate(TEST_SEED));
        app.insert_resource(ClimateBake { baking: None, ready: Some(baked) });
        settle(&mut app, &KeySet::default());
        run_frames(&mut app, HOLE_CHECK_FRAMES as usize);
        let stats = app.world().resource::<PlanetLodStats>();
        assert_eq!(stats.holes, 0, "a settled view has no holes ({} visible leaves)", stats.visible_leaves);
    }

    #[test]
    fn a_camera_turning_in_place_keeps_its_view_covered() {
        let _alone = streaming_clock();
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        let up = Dir3::new(surface_direction().as_vec3()).unwrap();
        let mut worst_cover = 1.0f64;
        for frame in 0..TURN_FRAMES {
            app.world_mut().query_filtered::<&mut Transform, With<Camera3d>>().single_mut(app.world_mut()).unwrap().rotate_axis(up, TURN_STEP_RAD);
            std::thread::sleep(CRUISE_FRAME_PAUSE);
            app.update();
            if frame >= TURN_WARMUP_FRAMES {
                worst_cover = worst_cover.min(visible_cover(&mut app));
            }
        }
        assert!(worst_cover >= CRUISE_MIN_COVER, "only {worst_cover:.3} of the visible selected leaves had a live patch or live ancestor while turning");
    }

    #[test]
    fn a_cruising_camera_retires_what_it_leaves_and_settles_on_its_selection() {
        let _alone = streaming_clock();
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        app.update();
        let mut altitude = GROUND_ALTITUDE_M;
        let mut most_live = 0;
        let mut worst_cover = 1.0f64;
        for frame in 0..CRUISE_FRAMES {
            altitude += (CRUISE_ALTITUDE_M - altitude) * CRUISE_EASE;
            move_camera_on_surface(&mut app, radius, altitude, CRUISE_STEP_M);
            std::thread::sleep(CRUISE_FRAME_PAUSE);
            app.update();
            most_live = most_live.max(app.world().resource::<Streamer>().live.patches.len());
            if frame >= CRUISE_WARMUP_FRAMES {
                worst_cover = worst_cover.min(visible_cover(&mut app));
            }
        }
        let selected = app.world().resource::<SelectedLeaves>().keys.len();
        assert!(!app.world().resource::<SelectedLeaves>().staged, "the cruise should have left the staging");
        assert!(worst_cover >= CRUISE_MIN_COVER, "only {worst_cover:.3} of the visible selected leaves had a live patch or live ancestor");
        assert!(most_live <= super::super::atlas::ATLAS_LAYERS, "{most_live} live patches for a selection of {selected} overflow the atlas: retirement stopped");
        settle(&mut app, &KeySet::default());
    }

    #[test]
    fn a_camera_that_drifts_slowly_leaves_the_coarse_stages_once_it_has_moved_the_limit() {
        let radius = 63_600.0;
        let altitude = 60.0;
        let step_m = 1.5;
        let mut app = app_at(radius, 13, surface_direction() * (radius + altitude));
        app.update();
        let start = camera_world(&mut app);
        while camera_world(&mut app).distance(start) + step_m <= STAGE_MOVE_LIMIT_M {
            move_camera_on_surface(&mut app, radius, altitude, step_m);
            app.update();
        }
        assert!(app.world().resource::<SelectedLeaves>().staged, "every move was under the limit, so only patch readiness could have ended the staging this early");
        while camera_world(&mut app).distance(start) <= STAGE_MOVE_LIMIT_M {
            move_camera_on_surface(&mut app, radius, altitude, step_m);
        }
        app.update();
        let expected = expected_leaves(&mut app);
        let selected = app.world().resource::<SelectedLeaves>();
        assert!(!selected.staged);
        assert_eq!(selected.keys, expected);
        assert_eq!(app.world().resource::<PlanetLodStats>().stage as usize, FINAL_STAGE);
    }

    fn insert_terrain_handle(mut commands: Commands, mut materials: ResMut<Assets<TerrainMaterial>>, mut images: ResMut<Assets<Image>>) {
        commands.insert_resource(TerrainMaterialHandle(materials.add(terrain_material(TerrainKey::default(), &mut images))));
    }

    fn app_with(planet: Arc<Planet>, config: QuadtreeConfig, camera: DVec3) -> App {
        let mut app = App::new();
        app.edit_schedule(Update, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<TerrainMaterial>()
            .insert_resource(FloatingOrigin { position: camera })
            .add_systems(Startup, insert_terrain_handle)
            .add_plugins(PlanetLodPlugin { planet, config, centre: DVec3::ZERO, seed: TEST_SEED });
        app.world_mut().spawn((Camera3d::default(), Transform::IDENTITY, OriginRelative));
        app
    }

    fn camera_local(app: &mut App) -> Vec3 {
        app.world_mut().query_filtered::<&Transform, With<Camera3d>>().single(app.world()).unwrap().translation
    }

    fn expected_leaves(app: &mut App) -> KeySet {
        let origin = *app.world().resource::<FloatingOrigin>();
        let position = origin.to_world(camera_local(app)) - app.world().resource::<Source>().centre;
        leaves_at(app.world().resource::<Source>(), position).into_iter().collect()
    }

    fn live_keys(app: &mut App) -> Vec<NodeKey> {
        app.world_mut().query::<&PatchKey>().iter(app.world()).map(|key| key.0).collect()
    }

    fn covers_every(app: &mut App, leaves: &KeySet) -> bool {
        let live = live_keys(app);
        leaves.iter().all(|leaf| live.iter().any(|key| overlaps(*key, *leaf)))
    }

    fn settled(app: &mut App) -> bool {
        let expected = expected_leaves(app);
        let live: KeySet = live_keys(app).into_iter().collect();
        live == expected && app.world().resource::<Streamer>().pending.is_empty()
    }

    fn wait_for_started_patches(app: &App) {
        while app.world().resource::<Streamer>().pending.iter().any(|(_, task)| !task.is_finished()) {
            std::thread::sleep(FRAME_PAUSE);
        }
    }

    fn settle(app: &mut App, old: &KeySet) {
        for _ in 0..SETTLE_FRAME_LIMIT {
            std::thread::sleep(FRAME_PAUSE);
            wait_for_started_patches(app);
            app.update();
            assert!(covers_every(app, old), "a leaf of the previous set lost its cover while streaming");
            if settled(app) {
                return;
            }
        }
        panic!("the patch set never settled");
    }

    fn visible_cover(app: &mut App) -> f64 {
        let origin = *app.world().resource::<FloatingOrigin>();
        let transform = *app.world_mut().query_filtered::<&Transform, With<Camera3d>>().single(app.world()).unwrap();
        let position = origin.to_world(transform.translation) - app.world().resource::<Source>().centre;
        let radius = app.world().resource::<Source>().config.radius;
        let priority = Priority::new(radius, position, transform.forward().as_vec3().as_dvec3());
        let streamer = app.world().resource::<Streamer>();
        let live = &streamer.live.patches;
        let visible: Vec<NodeKey> = app.world().resource::<SelectedLeaves>().keys.iter().copied().filter(|key| priority.class_and_distance_squared(*key).0 == 0).collect();
        let covered = visible.iter().filter(|key| std::iter::successors(Some(**key), |key| parent(*key)).any(|key| live.contains_key(&key))).count();
        covered as f64 / visible.len().max(1) as f64
    }

    fn camera_world(app: &mut App) -> DVec3 {
        let origin = *app.world().resource::<FloatingOrigin>();
        origin.to_world(camera_local(app))
    }

    fn move_camera_on_surface(app: &mut App, radius: f64, altitude: f64, metres: f64) {
        let origin = *app.world().resource::<FloatingOrigin>();
        let here = origin.to_world(camera_local(app));
        let tangent = here.cross(DVec3::Y).normalize();
        let moved = (here + tangent * metres).normalize() * (radius + altitude);
        let mut camera = app.world_mut().query_filtered::<&mut Transform, With<Camera3d>>();
        camera.single_mut(app.world_mut()).unwrap().translation = origin.to_local(moved);
    }

    fn assert_patch_shapes(app: &mut App) {
        let handles: Vec<Handle<Mesh>> = app.world_mut().query::<&Mesh3d>().iter(app.world()).map(|mesh| mesh.0.clone()).collect();
        let meshes = app.world().resource::<Assets<Mesh>>();
        for handle in handles {
            let mesh = meshes.get(&handle).unwrap();
            assert_eq!(mesh.count_vertices(), PATCH_VERTICES);
            for attribute in [Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_UV_1] {
                assert_eq!(mesh.attribute(attribute).unwrap().len(), PATCH_VERTICES);
            }
            assert_eq!(mesh.indices().unwrap().len() / 3, PATCH_TRIANGLES);
        }
    }

    fn witness(radius: f64, max_level: u8) {
        for (name, altitude) in altitudes(radius) {
            let start = surface_direction() * (radius + altitude);
            let mut app = app_at(radius, max_level, start);
            settle(&mut app, &KeySet::default());
            let first = expected_leaves(&mut app);
            let stats = app.world().resource::<PlanetLodStats>().clone();
            assert_eq!(live_keys(&mut app).len(), first.len(), "{name}: one entity per patch");
            assert_eq!(stats.live_patches, first.len(), "{name}");
            assert_eq!(stats.vertices, first.len() * PATCH_VERTICES, "{name}");
            assert_eq!(stats.triangles, first.len() * PATCH_TRIANGLES, "{name}");
            assert_eq!(stats.tasks_in_flight, 0, "{name}");
            assert_eq!(stats.highest_level, first.iter().map(|key| key.level).max().unwrap(), "{name}");
            assert!(stats.max_spawned_in_frame <= PATCH_SPAWNS_PER_FRAME, "{name}: spawned {} in one frame", stats.max_spawned_in_frame);
            if first.len() > PATCH_SPAWNS_PER_FRAME {
                assert_eq!(stats.max_spawned_in_frame, PATCH_SPAWNS_PER_FRAME, "{name}: the budget was never exercised");
            }
            if altitude <= GROUND_ALTITUDE_M {
                assert_eq!(stats.highest_level, max_level, "{name}: the near camera reaches the deepest level");
            }
            assert_patch_shapes(&mut app);
            assert_eq!(builds_on_main_thread(), 0, "{name}");

            let origin_before = app.world().resource::<FloatingOrigin>().position;
            move_camera_on_surface(&mut app, radius, altitude, MOVE_M);
            settle(&mut app, &first);
            let second = expected_leaves(&mut app);
            if altitude <= GROUND_ALTITUDE_M {
                assert_ne!(first, second, "{name}: moving 5 km changes the leaves");
            }
            let live: KeySet = live_keys(&mut app).into_iter().collect();
            assert_eq!(live, second, "{name}: the live set follows the camera");
            assert!(first.difference(&second).all(|old| !live.contains(old)), "{name}: old patches are dropped");
            assert_eq!(app.world().resource::<PlanetLodStats>().live_patches, second.len(), "{name}");
            assert_ne!(app.world().resource::<FloatingOrigin>().position, origin_before, "{name}: the origin was rebased");
            assert!(f64::from(camera_local(&mut app).length()) < REBASE_DISTANCE_M, "{name}");
            assert_patch_shapes(&mut app);
            assert_eq!(builds_on_main_thread(), 0, "{name}");
        }
    }

    #[test]
    fn the_game_near_floor_streams_leaves_finer_than_the_plain_max_level_with_the_camera_on_the_ground() {
        let plain_max_level = 11;
        let globe = crate::globe::GlobeWorld { max_level: plain_max_level, ..Default::default() };
        let config = globe.quadtree_config();
        assert!(config.near_floor.is_some() && config.near_field.is_some());
        let camera = globe.surface_position(0.0, 0.0, GROUND_ALTITUDE_M as f32).as_dvec3();
        let altitude = camera.length() - config.radius;
        let plain = QuadtreeConfig { near_floor: None, near_field: None, ..config.clone() };
        let plain_finest = select_leaves(&plain, camera, altitude).iter().map(|key| key.level).max().unwrap();
        assert_eq!(plain_finest, plain_max_level);
        let per_frame_only = Source { planet: globe.planet.clone(), config: QuadtreeConfig { near_floor: None, ..config.clone() }, centre: DVec3::ZERO };
        let per_frame_finest = leaves_at(&per_frame_only, camera).iter().map(|key| key.level).max().unwrap();
        assert!(per_frame_finest > plain_max_level, "the floor refreshed at the camera streams level {per_frame_finest}");
        let mut app = app_with(globe.planet.clone(), config, camera);
        settle(&mut app, &KeySet::default());
        let finest = live_keys(&mut app).iter().map(|key| key.level).max().unwrap();
        assert!(finest > plain_max_level, "the floor streams level {finest} where the plain tree stops at {plain_max_level}");
        assert_eq!(app.world().resource::<PlanetLodStats>().highest_level, finest);
    }

    #[test]
    fn no_patch_starts_before_the_climate_bake_is_ready() {
        let radius = 63_600.0;
        let mut app = unstaged(app_at(radius, 13, surface_direction() * radius * 2.0));
        let never_ready = AsyncComputeTaskPool::get().spawn(std::future::pending());
        app.insert_resource(ClimateBake { baking: Some(never_ready), ready: None });
        for _ in 0..FRAMES_BEFORE_READY {
            app.update();
        }
        let wanted = expected_leaves(&mut app).len();
        assert!(wanted > 0);
        let covers = app.world().resource::<Streamer>().covers.len();
        assert_eq!(app.world().resource::<PlanetLodStats>().waiting_on_climate, wanted + covers);
        assert_eq!(app.world().resource::<PlanetLodStats>().tasks_in_flight, 0);
        assert!(live_keys(&mut app).is_empty());
        let baked = bevy::tasks::block_on(bake_climate(TEST_SEED));
        app.insert_resource(ClimateBake { baking: None, ready: Some(baked) });
        settle(&mut app, &KeySet::default());
        assert_eq!(app.world().resource::<PlanetLodStats>().waiting_on_climate, 0);
        assert_eq!(live_keys(&mut app).len(), wanted);
    }

    #[test]
    fn the_climate_bake_finishes_off_the_main_thread_and_is_shared() {
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * radius * 2.0);
        settle(&mut app, &KeySet::default());
        assert_eq!(builds_on_main_thread(), 0);
        let shared = app.world().resource::<ClimateBake>().ready().unwrap().clone();
        assert!(Arc::strong_count(&shared) >= 2);
        let reference = HpfFaces::bake(i64::from(TEST_SEED), 128, 7);
        for dir in [surface_direction(), -surface_direction(), DVec3::new(-0.7, 0.1, 0.2).normalize()] {
            assert_eq!(shared.at_dir(dir.to_array()), reference.at_dir(dir.to_array()));
        }
    }

    #[test]
    fn small_planet_streams_exactly_the_selected_leaves_at_every_altitude() {
        witness(63_600.0, 13);
    }

    #[test]
    fn every_patch_shares_the_one_terrain_material() {
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * radius * 2.0);
        settle(&mut app, &KeySet::default());
        let handles: HashSet<AssetId<TerrainMaterial>> = app.world_mut().query::<&MeshMaterial3d<TerrainMaterial>>().iter(app.world()).map(|material| material.0.id()).collect();
        assert_eq!(handles, HashSet::from([app.world().resource::<TerrainMaterialHandle>().0.id()]));
    }

    fn counts(app: &App) -> (usize, usize) {
        let stats = app.world().resource::<PlanetLodStats>();
        (stats.selections, stats.bookkeeping_passes)
    }

    #[test]
    fn a_still_camera_costs_one_selection_and_no_bookkeeping_once_settled() {
        let radius = 63_600.0;
        let mut app = unstaged(app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M)));
        for _ in 0..SETTLE_FRAME_LIMIT {
            std::thread::sleep(FRAME_PAUSE);
            wait_for_started_patches(&app);
            let (_, passes_before) = counts(&app);
            app.update();
            let (selections, passes) = counts(&app);
            assert_eq!(selections, 1, "the still camera is selected once");
            assert!(passes - passes_before <= PASSES_PER_STREAMING_FRAME, "{} passes in one streaming frame", passes - passes_before);
            if settled(&mut app) {
                break;
            }
        }
        assert!(settled(&mut app));
        let settled_counts = counts(&app);
        for _ in 0..STILL_FRAMES {
            app.update();
        }
        assert_eq!(counts(&app), settled_counts, "a settled still camera does bookkeeping every frame");
    }

    fn nudge_camera(app: &mut App, by: Vec3) {
        let mut camera = app.world_mut().query_filtered::<&mut Transform, With<Camera3d>>();
        camera.single_mut(app.world_mut()).unwrap().translation += by;
    }

    fn run_frames(app: &mut App, frames: usize) {
        for _ in 0..frames {
            app.update();
        }
    }

    #[test]
    fn the_selection_runs_once_per_camera_move_and_its_generation_follows_the_set() {
        let radius = 63_600.0;
        let altitude = radius * 0.005;
        let mut app = unstaged(app_at(radius, 13, surface_direction() * (radius + altitude)));
        run_frames(&mut app, FRAMES_PER_MOVE);
        let generation = |app: &App| app.world().resource::<SelectedLeaves>().generation;
        assert_eq!((counts(&app).0, generation(&app)), (1, 1));
        let first = app.world().resource::<SelectedLeaves>().keys.clone();
        assert_eq!(first, expected_leaves(&mut app));
        nudge_camera(&mut app, Vec3::X * NUDGE_M);
        run_frames(&mut app, FRAMES_PER_MOVE);
        assert_eq!(counts(&app).0, 2, "a nudge is one more selection");
        assert_eq!(generation(&app), 1, "an unchanged set keeps its generation");
        move_camera_on_surface(&mut app, radius, altitude, MOVE_M);
        run_frames(&mut app, FRAMES_PER_MOVE);
        let second = expected_leaves(&mut app);
        assert_ne!(first, second);
        assert_eq!(generation(&app), 2);
        assert_eq!(app.world().resource::<SelectedLeaves>().keys, second);
        assert_eq!(counts(&app).0, 3);
    }

    #[test]
    fn reference_planet_streams_exactly_the_selected_leaves_at_every_altitude() {
        witness(6_360_000.0, 11);
    }

    #[test]
    fn mesh_patches_from_a_full_atlas_move_into_it_once_rows_free_up() {
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius * 1.1));
        app.insert_resource(AtlasEnabled(true)).init_resource::<HeightAtlas>().init_resource::<InstanceTable>();
        let expected = expected_leaves(&mut app);
        let spare = 40;
        let placeholders: Vec<NodeKey> = (0..(crate::planet_lod::atlas::ATLAS_LAYERS - expected.len() + spare) as u32).map(|x| NodeKey { face: 5, level: 20, x, y: 0 }).collect();
        {
            let mut atlas = app.world_mut().resource_mut::<HeightAtlas>();
            placeholders.iter().for_each(|key| assert!(atlas.layers.allocate(*key).is_some()));
        }
        let settle = |app: &mut App| {
            for _ in 0..SETTLE_FRAME_LIMIT {
                std::thread::sleep(FRAME_PAUSE);
                wait_for_started_patches(app);
                app.update();
                let streamer = app.world().resource::<Streamer>();
                if streamer.pending.is_empty() && streamer.live.patches.keys().copied().collect::<KeySet>() == expected {
                    break;
                }
            }
        };
        settle(&mut app);
        let mesh_entities = |app: &mut App| app.world_mut().query::<&Mesh3d>().iter(app.world()).count();
        let fallen_back = mesh_entities(&mut app);
        assert_eq!(fallen_back, spare, "the patches past the atlas's free rows fall back to mesh entities");
        {
            let mut atlas = app.world_mut().resource_mut::<HeightAtlas>();
            placeholders.iter().for_each(|key| assert!(atlas.layers.release(*key).is_some()));
        }
        app.world_mut().resource_mut::<Streamer>().rehome_due = true;
        for _ in 0..fallen_back.div_ceil(REHOMES_PER_FRAME) + 2 {
            app.update();
        }
        assert_eq!(mesh_entities(&mut app), 0, "every mesh patch moved into the freed rows");
        assert_eq!(app.world().resource::<Streamer>().live.patches.len(), expected.len());
        assert!(app.world().resource::<Streamer>().live.patches.values().all(|patch| patch.drawn.is_none() && patch.row.is_none()));
        assert_eq!(app.world().resource::<InstanceTable>().len(), expected.len());
        assert_eq!(app.world().resource::<HeightAtlas>().layers.resident(), expected.len());
    }

    #[test]
    fn with_the_atlas_on_every_live_patch_is_an_instance_record_with_a_staged_row_and_no_mesh_entity() {
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius * 1.1));
        app.insert_resource(AtlasEnabled(true)).init_resource::<HeightAtlas>().init_resource::<InstanceTable>();
        let expected = expected_leaves(&mut app);
        for _ in 0..SETTLE_FRAME_LIMIT {
            std::thread::sleep(FRAME_PAUSE);
            wait_for_started_patches(&app);
            app.update();
            let streamer = app.world().resource::<Streamer>();
            if streamer.pending.is_empty() && streamer.live.patches.keys().copied().collect::<KeySet>() == expected {
                break;
            }
        }
        assert_eq!(app.world().resource::<Streamer>().live.patches.len(), expected.len(), "the atlas patch set settles on the selection");
        assert_eq!(app.world_mut().query::<&Mesh3d>().iter(app.world()).count(), 0, "no per-patch mesh entity");
        let table = app.world().resource::<InstanceTable>();
        assert_eq!(table.len(), expected.len());
        assert_eq!(table.level_counts().map(|(_, count)| count).sum::<usize>(), expected.len());
        let mut atlas = app.world_mut().resource_mut::<HeightAtlas>();
        assert_eq!(atlas.layers.resident(), expected.len());
        let rows = atlas.take_rows();
        assert_eq!(rows.len(), expected.len(), "one staged row per placed patch");
        assert!(rows.iter().all(|(_, row)| row.len() == crate::planet_lod::atlas::ROW_TEXELS));
    }

    #[test]
    fn a_parent_stays_until_every_child_is_uploaded_to_the_gpu() {
        let radius = 63_600.0;
        let altitude = radius * 0.005;
        let mut app = unstaged(app_at(radius, 13, surface_direction() * (radius + altitude)));
        app.world().resource::<UploadedMeshes>().track_by_hand();
        settle(&mut app, &KeySet::default());
        app.world().resource::<UploadedMeshes>().pretend_every_watched_mesh_uploaded();
        let first = expected_leaves(&mut app);
        move_camera_on_surface(&mut app, radius, altitude, MOVE_M);
        let second = expected_leaves(&mut app);
        assert_ne!(first, second);
        for _ in 0..SETTLE_FRAME_LIMIT {
            std::thread::sleep(FRAME_PAUSE);
            wait_for_started_patches(&app);
            app.update();
            let live: KeySet = live_keys(&mut app).into_iter().collect();
            if app.world().resource::<Streamer>().pending.is_empty() && second.is_subset(&live) {
                break;
            }
        }
        let live: KeySet = live_keys(&mut app).into_iter().collect();
        assert!(second.is_subset(&live) && live != second, "the old leaves must still be live while the new ones are not uploaded");
        app.world().resource::<UploadedMeshes>().pretend_every_watched_mesh_uploaded();
        run_frames(&mut app, FRAMES_PER_MOVE);
        assert!(settled(&mut app), "the old leaves must retire once the new ones are uploaded");
    }

    #[derive(Clone, Copy)]
    struct CutItem {
        code: u64,
        key: NodeKey,
        selected: bool,
    }

    fn place_cut(items: &[CutItem], lo: usize, hi: usize, node: NodeKey, code: u64, drawn: &mut [bool]) -> bool {
        if lo == hi {
            return false;
        }
        if items[lo].key == node {
            if items[lo].selected || !children_cut(items, lo + 1, hi, node, code, drawn) {
                drawn[lo + 1..hi].fill(false);
                drawn[lo] = true;
            }
            return true;
        }
        children_cut(items, lo, hi, node, code, drawn)
    }

    fn children_cut(items: &[CutItem], lo: usize, hi: usize, node: NodeKey, code: u64, drawn: &mut [bool]) -> bool {
        if lo == hi || u32::from(node.level) >= CUT_LEVEL_LIMIT {
            return false;
        }
        let bit = 2 * (31 - u32::from(node.level));
        let mut at = lo;
        let mut full = true;
        for (dx, dy, quarter) in [(0u32, 0u32, 0u64), (1, 0, 1), (0, 1, 2), (1, 1, 3)] {
            let child = NodeKey { face: node.face, level: node.level + 1, x: 2 * node.x + dx, y: 2 * node.y + dy };
            let child_code = code | quarter << bit;
            let limit = u128::from(child_code) + (1u128 << bit);
            let end = at + items[at..hi].partition_point(|item| u128::from(item.code) < limit);
            full &= place_cut(items, at, end, child, child_code, drawn);
            at = end;
        }
        full
    }

    fn place_faces(items: &[CutItem]) -> Vec<bool> {
        let mut drawn = vec![false; items.len()];
        let mut at = 0;
        for face in 0..6u8 {
            let end = at + items[at..].partition_point(|item| item.key.face <= face);
            place_cut(items, at, end, NodeKey { face, level: 0, x: 0, y: 0 }, 0, &mut drawn);
            at = end;
        }
        drawn
    }

    pub(super) fn recursive_cut(live: &[LiveItem]) -> KeySet {
        let items: Vec<CutItem> = live.iter().filter(|item| item.is_drawable()).map(|item| CutItem { code: traversal_order(&item.key).1, key: item.key, selected: item.leaf != NOT_SELECTED }).collect();
        items.iter().zip(place_faces(&items)).filter(|(_, drawn)| *drawn).map(|(item, _)| item.key).collect()
    }

    fn cut_of(keys: &[NodeKey]) -> KeySet {
        let mut items: Vec<LiveItem> = keys.iter().map(|key| LiveItem { order: traversal_key(key), key: *key, leaf: NOT_SELECTED, leaves_before: 0, covers: false, meshed: false, ready: true, shown: false, held: false }).collect();
        items.sort_unstable_by_key(|item| item.order);
        let mut work = CutWork::default();
        draw_cut(&items, &mut work);
        let cut: KeySet = items.iter().zip(work.drawn).filter(|(_, drawn)| *drawn).map(|(item, _)| item.key).collect();
        assert_eq!(cut, recursive_cut(&items), "the linear cut differs from the recursive cut");
        cut
    }

    #[test]
    fn a_patch_over_a_hole_waits_for_its_sand_and_one_with_nothing_else_to_draw_does_not() {
        let parent = node(1, 6, 10, 12);
        let children = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| node(1, 7, 20 + dx, 24 + dy));
        let cut = |live: &[(NodeKey, bool, bool)], dug: &DugGround| {
            let mut items: Vec<LiveItem> = live
                .iter()
                .map(|(key, selected, shown)| LiveItem { order: traversal_key(key), key: *key, leaf: if *selected { 0 } else { NOT_SELECTED }, leaves_before: 0, covers: false, meshed: false, ready: true, shown: *shown, held: false })
                .collect();
            items.sort_unstable_by_key(|item| item.order);
            let mut work = CutWork::default();
            hold_undressed(&mut items, &mut work, Some(dug));
            draw_cut(&items, &mut work);
            assert_eq!(items.iter().zip(&work.drawn).filter(|(_, drawn)| **drawn).map(|(item, _)| item.key).collect::<KeySet>(), recursive_cut(&items));
            items.iter().zip(&work.drawn).filter(|(_, drawn)| **drawn).map(|(item, _)| item.key).collect::<KeySet>()
        };
        let finer: KeySet = children.into_iter().collect();
        let coarser: KeySet = [parent].into_iter().collect();
        let mut dug = DugGround::default();
        dug.open([parent, children[2]].into_iter().collect());
        let refining = [(parent, false, true), (children[0], true, false), (children[1], true, false), (children[2], true, false), (children[3], true, false)];
        assert_eq!(cut(&refining, &dug), finer, "nothing is held before the sand can be drawn");
        dug.dress(KeySet::default(), true);
        assert_eq!(cut(&refining, &dug), coarser, "the old ground stays while the finer hole is not ready");
        dug.dress([children[2]].into_iter().collect(), true);
        assert!(dug.take_news() && !dug.take_news());
        assert_eq!(cut(&refining, &dug), finer);
        let coarsening = [(parent, true, false), (children[0], false, true), (children[1], false, true), (children[2], false, true), (children[3], false, true)];
        assert_eq!(cut(&coarsening, &dug), finer, "the finer ground stays while the coarser hole is not ready");
        dug.dress([parent].into_iter().collect(), true);
        assert_eq!(cut(&coarsening, &dug), coarser);
        dug.dress(KeySet::default(), true);
        assert_eq!(cut(&[(parent, true, false)], &dug), coarser, "ground is never missing");
        assert_eq!(cut(&[(parent, true, false), (children[0], false, true)], &dug), coarser);
    }

    #[test]
    fn the_linear_cut_equals_the_recursive_cut_on_random_live_sets() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move |bound: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % bound
        };
        let mut finer = 0;
        for _ in 0..2000 {
            let mut keys = KeySet::default();
            let mut open: Vec<NodeKey> = (0..6).map(|face| NodeKey { face, level: 0, x: 0, y: 0 }).collect();
            while let Some(node) = open.pop() {
                if next(10) < 7 {
                    keys.insert(node);
                }
                if node.level < 5 && next(10) < 6 {
                    open.extend([(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| NodeKey { face: node.face, level: node.level + 1, x: 2 * node.x + dx, y: 2 * node.y + dy }));
                }
            }
            let mut items: Vec<LiveItem> = keys
                .iter()
                .map(|key| LiveItem { order: traversal_key(key), key: *key, leaf: if next(8) == 0 { 0 } else { NOT_SELECTED }, leaves_before: 0, covers: false, meshed: false, ready: next(10) > 0, shown: false, held: next(12) == 0 })
                .collect();
            items.sort_unstable_by_key(|item| item.order);
            let mut work = CutWork::default();
            draw_cut(&items, &mut work);
            let cut: KeySet = items.iter().zip(&work.drawn).filter(|(_, drawn)| **drawn).map(|(item, _)| item.key).collect();
            assert_eq!(cut, recursive_cut(&items));
            finer += work.replaced.iter().filter(|replaced| **replaced).count();
        }
        assert!(finer > 100, "only {finer} patches were replaced by a finer tiling");
    }

    fn node(face: u8, level: u8, x: u32, y: u32) -> NodeKey {
        NodeKey { face, level, x, y }
    }

    #[test]
    fn the_draw_cut_keeps_one_level_over_any_ground_and_prefers_complete_finer_tilings() {
        let parent = node(2, 5, 6, 9);
        let children: Vec<NodeKey> = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(dx, dy)| node(2, 6, 12 + dx, 18 + dy)).collect();
        let all: Vec<NodeKey> = std::iter::once(parent).chain(children.iter().copied()).collect();
        assert_eq!(cut_of(&all), children.iter().copied().collect::<KeySet>(), "complete children replace their parent");
        let three: Vec<NodeKey> = std::iter::once(parent).chain(children[..3].iter().copied()).collect();
        assert_eq!(cut_of(&three), [parent].into_iter().collect::<KeySet>(), "an incomplete set of children stays hidden under its parent");
        let grand: Vec<NodeKey> = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(dx, dy)| node(2, 7, 26 + dx, 38 + dy)).collect();
        let mixed: Vec<NodeKey> = std::iter::once(parent).chain(children[..3].iter().copied()).chain(grand.iter().copied()).collect();
        let expected: KeySet = children[..3].iter().copied().chain(grand.iter().copied()).collect();
        assert_eq!(cut_of(&mixed), expected, "the fourth child's area is tiled by its own children");
        let orphans: Vec<NodeKey> = children[..2].to_vec();
        assert_eq!(cut_of(&orphans), orphans.iter().copied().collect::<KeySet>(), "with no ready ancestor the ready pieces draw and the rest is a hole");
        let roots: Vec<NodeKey> = (0..6).map(|face| node(face, 0, 0, 0)).chain(all.iter().copied()).collect();
        let cut = cut_of(&roots);
        assert!(cut.contains(&node(2, 0, 0, 0)) && !cut.contains(&parent), "a ready root with an incomplete subtree draws alone");
        let mut sorted: Vec<(u64, NodeKey)> = children.iter().map(|key| (traversal_key(key), *key)).collect();
        sorted.sort_unstable();
        assert!(region_covered(&sorted, parent));
        assert!(!region_covered(&sorted[..3], parent));
        assert!(region_covered(&sorted, children[2]));
    }

    const CRUISE_PITCH_RAD: f64 = 0.261_799_39;
    const VIEWER_CRUISE_STEP_M: f64 = 1.5;
    const VIEWER_CRUISE_FRAMES: usize = 900;
    const NEAR_DETAIL_SHARE: f64 = 0.9;
    const NEAR_DEFICIT_ALLOWED: u32 = 1;

    fn aim_along_track(app: &mut App, pitch: f64) {
        let origin = *app.world().resource::<FloatingOrigin>();
        let mut camera = app.world_mut().query_filtered::<&mut Transform, With<Camera3d>>();
        let mut transform = camera.single_mut(app.world_mut()).unwrap();
        let here = origin.to_world(transform.translation);
        let up = here.normalize();
        let track = here.cross(DVec3::Y).normalize();
        let forward = (track * pitch.cos() - up * pitch.sin()).normalize();
        transform.look_to(forward.as_vec3(), up.as_vec3());
    }

    fn test_near_view(app: &mut App) -> NearView {
        let origin = *app.world().resource::<FloatingOrigin>();
        let (transform, projection) = app.world_mut().query_filtered::<(&Transform, Option<&Projection>), With<Camera3d>>().single(app.world()).map(|(transform, projection)| (*transform, projection.cloned())).unwrap();
        let source = app.world().resource::<Source>();
        let position = origin.to_world(transform.translation) - source.centre;
        let radius = source.config.radius;
        let half_fov = match projection {
            Some(Projection::Perspective(perspective)) => f64::from(perspective.fov) * 0.5,
            _ => DEFAULT_FOV_Y_RAD * 0.5,
        };
        NearView { position, forward: transform.forward().as_vec3().as_dvec3(), up: transform.up().as_vec3().as_dvec3(), half_fov, ground_radius: radius + source.planet.height(position.normalize().to_array(), radius) }
    }

    fn drawn_state(app: &mut App) -> (usize, f64, u32) {
        let view = test_near_view(app);
        let origin = *app.world().resource::<FloatingOrigin>();
        let transform = *app.world_mut().query_filtered::<&Transform, With<Camera3d>>().single(app.world()).unwrap();
        let position = origin.to_world(transform.translation) - app.world().resource::<Source>().centre;
        let radius = app.world().resource::<Source>().config.radius;
        let priority = Priority::new(radius, position, transform.forward().as_vec3().as_dvec3());
        let streamer = app.world().resource::<Streamer>();
        let shown: Vec<NodeKey> = streamer.live.patches.iter().filter(|(_, patch)| patch.shown).map(|(key, _)| *key).collect();
        let set: KeySet = shown.iter().copied().collect();
        let above = |key: &NodeKey| std::iter::successors(parent(*key), |up| parent(*up)).any(|up| set.contains(&up));
        let overlaps = shown.iter().filter(|key| above(key)).count();
        let mut sorted: Vec<(u64, NodeKey)> = shown.iter().map(|key| (traversal_key(key), *key)).collect();
        sorted.sort_unstable();
        let visible: Vec<NodeKey> = app.world().resource::<SelectedLeaves>().keys.iter().copied().filter(|key| priority.class_and_distance_squared(*key).0 == 0).collect();
        let covered = visible.iter().filter(|key| set.contains(*key) || above(key) || region_covered(&sorted, **key)).count();
        let selected: KeySet = streamer.leaves.iter().copied().collect();
        let near = near_ground(&view, radius, &selected, &set);
        (overlaps, covered as f64 / visible.len().max(1) as f64, near.deficit)
    }

    const HOP_ALTITUDES_M: [f64; 6] = [GROUND_ALTITUDE_M, 60.0, 140.0, 300.0, 700.0, 1500.0];

    fn streaming_clock() -> std::sync::MutexGuard<'static, ()> {
        static CLOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        CLOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn stalled_and_waiting(cut: bool, pause: Duration) -> (usize, usize, usize) {
        let _alone = streaming_clock();
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        app.insert_resource(DrawCut(cut));
        app.update();
        let mut altitude = GROUND_ALTITUDE_M;
        let (mut stalled, mut waiting, mut counted) = (0, 0, 0);
        for frame in 0..VIEWER_CRUISE_FRAMES {
            altitude += (CRUISE_ALTITUDE_M - altitude) * CRUISE_EASE;
            move_camera_on_surface(&mut app, radius, altitude, VIEWER_CRUISE_STEP_M);
            aim_along_track(&mut app, CRUISE_PITCH_RAD);
            std::thread::sleep(pause);
            app.update();
            if frame >= CRUISE_WARMUP_FRAMES && frame as u32 % HOLE_CHECK_FRAMES == 0 {
                let stats = app.world().resource::<PlanetLodStats>();
                counted += 1;
                stalled += usize::from(stats.near_stalled > 0);
                waiting += usize::from(stats.near_deficit > 0 && stats.near_stalled == 0);
            }
        }
        (stalled, waiting, counted)
    }

    #[test]
    fn near_ground_that_builds_cannot_keep_up_with_waits_and_ground_drawn_under_an_ancestor_is_stalled() {
        let (stalled, waiting, counted) = stalled_and_waiting(true, Duration::ZERO);
        assert!(waiting > 0, "with no time between frames the builds should fall behind in some of {counted} samples");
        assert!(stalled <= counted / 10, "{stalled} of {counted} samples were stalled although the streamer had asked for what they lacked ({waiting} waited)");
        let (stalled, _, counted) = stalled_and_waiting(false, CRUISE_FRAME_PAUSE);
        assert!(stalled * 2 > counted, "drawing every live patch stalled only {stalled} of {counted} samples");
    }

    #[test]
    fn near_ground_is_stalled_only_when_nothing_on_the_way_would_finish_it() {
        let node = |level: u8, x: u32, y: u32| NodeKey { face: 0, level, x, y };
        let stand_in = node(2, 1, 1);
        let leaf = node(4, 5, 6);
        let short = [ShortGround { leaf, drawn: Some(stand_in) }];
        let drawn: KeySet = [stand_in].into_iter().collect();
        let ready = |keys: &[NodeKey]| {
            let mut sorted: Vec<(u64, NodeKey)> = keys.iter().map(|key| (traversal_key(key), *key)).collect();
            sorted.sort_unstable();
            sorted
        };
        let beside: Vec<NodeKey> = [(4, 4, 6), (4, 4, 7), (4, 5, 7), (3, 3, 2), (3, 2, 2), (3, 3, 3)].map(|(level, x, y)| node(level, x, y)).to_vec();
        let queued = |keys: &[NodeKey]| -> Vec<MissingLeaf> { keys.iter().enumerate().map(|(index, key)| (1, index as f64, *key, index as u32)).collect() };
        let everything: Vec<NodeKey> = beside.iter().copied().chain([leaf]).collect();
        assert_eq!(near_wait(&short, &drawn, &ready(&[stand_in]), &everything, &[]), NearWait { stalled: 0, ahead: 0 });
        assert_eq!(near_wait(&short, &drawn, &ready(&[stand_in, leaf]), &[], &queued(&beside)), NearWait { stalled: 0, ahead: beside.len() - 1 });
        assert_eq!(near_wait(&short, &drawn, &ready(&[stand_in, leaf]), &[], &queued(&beside[1..])).stalled, 1, "a sibling nobody asked for keeps the stand-in for ever");
        let built: Vec<NodeKey> = everything.iter().copied().chain([stand_in]).collect();
        assert_eq!(near_wait(&short, &drawn, &ready(&built), &[], &[]).stalled, 1, "everything is built and the stand-in is still drawn");
        let both: KeySet = [stand_in, leaf].into_iter().collect();
        assert_eq!(near_wait(&short, &both, &ready(&[stand_in, leaf]), &beside, &[]).stalled, 1, "the leaf is drawn under a drawn ancestor");
        assert_eq!(near_wait(&[ShortGround { leaf, drawn: None }], &KeySet::default(), &[], &[], &[]).stalled, 1, "a leaf nobody asked for");
    }

    fn cruise_draw_state(cut: bool, step: f64, frames: usize) -> (usize, f64, f64) {
        let _alone = streaming_clock();
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        app.insert_resource(DrawCut(cut));
        app.update();
        let mut altitude = GROUND_ALTITUDE_M;
        let (mut most_overlaps, mut worst_cover, mut full_detail, mut counted) = (0usize, 1.0f64, 0usize, 0usize);
        for frame in 0..frames {
            altitude += (CRUISE_ALTITUDE_M - altitude) * CRUISE_EASE;
            move_camera_on_surface(&mut app, radius, altitude, step);
            aim_along_track(&mut app, CRUISE_PITCH_RAD);
            std::thread::sleep(CRUISE_FRAME_PAUSE);
            app.update();
            let (overlaps, cover, near) = drawn_state(&mut app);
            most_overlaps = most_overlaps.max(overlaps);
            if frame >= CRUISE_WARMUP_FRAMES {
                worst_cover = worst_cover.min(cover);
                counted += 1;
                full_detail += usize::from(near <= NEAR_DEFICIT_ALLOWED);
            }
        }
        (most_overlaps, worst_cover, full_detail as f64 / counted.max(1) as f64)
    }

    #[test]
    fn a_cruising_camera_never_draws_two_levels_over_the_same_ground_and_keeps_its_view_covered() {
        let (overlaps, cover, _) = cruise_draw_state(true, CRUISE_STEP_M, CRUISE_FRAMES);
        assert_eq!(overlaps, 0, "a drawn patch overlapped a drawn ancestor while cruising");
        assert!(cover >= CRUISE_MIN_COVER, "only {cover:.3} of the visible selected leaves were covered by drawn patches");
        let (overlaps, cover, full_detail) = cruise_draw_state(true, VIEWER_CRUISE_STEP_M, VIEWER_CRUISE_FRAMES);
        assert_eq!(overlaps, 0, "a drawn patch overlapped a drawn ancestor at the viewer's cruise speed");
        assert!(cover >= CRUISE_MIN_COVER, "only {cover:.3} of the visible selected leaves were covered at the viewer's cruise speed");
        assert!(full_detail >= NEAR_DETAIL_SHARE, "the visible ground nearest the camera was drawn at its selected level in only {full_detail:.3} of the cruise frames");
        let (old_overlaps, _, _) = cruise_draw_state(false, CRUISE_STEP_M, CRUISE_FRAMES);
        assert!(old_overlaps > 0, "drawing every live patch should overlap while cruising");
    }

    #[test]
    fn a_moving_camera_selects_once_per_lag_and_a_stopped_one_selects_exactly() {
        let radius = 63_600.0;
        let altitude = 60.0;
        let step_m = 0.2;
        let frames = 240;
        let mut app = unstaged(app_at(radius, 13, surface_direction() * (radius + altitude)));
        app.update();
        let before = counts(&app).0;
        for _ in 0..frames {
            move_camera_on_surface(&mut app, radius, altitude, step_m);
            app.update();
            let streamer = app.world().resource::<Streamer>();
            let (last, seen) = (streamer.camera.unwrap(), streamer.seen.unwrap());
            assert!(last.distance(seen) <= selection_lag_m(seen, radius, streamer.ground), "the selection trails the camera by more than its lag");
        }
        let selections = counts(&app).0 - before;
        assert!(selections >= 2 && selections * 2 < frames, "{selections} selections in {frames} frames");
        app.update();
        let expected = expected_leaves(&mut app);
        assert_eq!(app.world().resource::<SelectedLeaves>().keys, expected, "a stopped camera ends on its exact selection");
    }

    #[test]
    fn a_camera_that_hops_between_altitudes_keeps_the_cut_of_its_selection() {
        let _alone = streaming_clock();
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        settle(&mut app, &KeySet::default());
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut hop = 0;
        for _ in 0..240 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            hop = if state % 3 == 0 { (state >> 8) as usize % HOP_ALTITUDES_M.len() } else { hop };
            move_camera_on_surface(&mut app, radius, HOP_ALTITUDES_M[hop], ((state >> 16) % 7) as f64 * 40.0 - 120.0);
            std::thread::sleep(CRUISE_FRAME_PAUSE);
            app.update();
            let (overlaps, _, _) = drawn_state(&mut app);
            assert_eq!(overlaps, 0, "a drawn patch overlapped a drawn ancestor while hopping");
        }
    }

    #[test]
    fn a_settled_camera_draws_the_ground_below_it_at_its_selected_level() {
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        settle(&mut app, &KeySet::default());
        run_frames(&mut app, FRAMES_PER_MOVE);
        let (overlaps, cover, near) = drawn_state(&mut app);
        assert_eq!((overlaps, near), (0, 0), "settled: overlaps and near-ground deficit");
        assert!(cover >= 1.0);
    }

    #[test]
    #[ignore]
    fn cruise_build_waste() {
        let radius = 63_600.0;
        for (in_flight, pause) in [(24usize, CRUISE_FRAME_PAUSE), (8, CRUISE_FRAME_PAUSE)] {
            let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
            TASKS_IN_FLIGHT.store(in_flight, std::sync::atomic::Ordering::Relaxed);
            app.update();
            let mut altitude = GROUND_ALTITUDE_M;
            let mut keys: KeyMap<usize> = KeyMap::default();
            let mut live = KeySet::default();
            let mut start = PlanetLodStats::default();
            let mut levels = [0usize; 32];
            let (mut off_cut, mut arrivals) = (0usize, 0usize);
            for frame in 0..1500 {
                altitude += (CRUISE_ALTITUDE_M - altitude) * CRUISE_EASE;
                move_camera_on_surface(&mut app, radius, altitude, VIEWER_CRUISE_STEP_M);
                aim_along_track(&mut app, CRUISE_PITCH_RAD);
                std::thread::sleep(pause);
                app.update();
                if frame == 600 {
                    start = app.world().resource::<PlanetLodStats>().clone();
                }
                let now: KeySet = app.world().resource::<Streamer>().live.patches.keys().copied().collect();
                let selected = &app.world().resource::<SelectedLeaves>().keys;
                if frame > 600 {
                    for key in now.difference(&live) {
                        *keys.entry(*key).or_insert(0) += 1;
                        levels[key.level as usize] += 1;
                        arrivals += 1;
                        off_cut += usize::from(!selected.contains(key));
                    }
                }
                live = now;
            }
            let end = app.world().resource::<PlanetLodStats>().clone();
            let again: usize = keys.values().map(|count| count - 1).sum();
            println!("in flight {in_flight}: built {} unseen {} retired {} live {} selected {} arrivals {arrivals} off the selection {off_cut} built again {again} per level {levels:?}", end.built - start.built, end.retired_unseen - start.retired_unseen, end.retired - start.retired, end.live_patches, end.selected);
        }
        TASKS_IN_FLIGHT.store(MAX_TASKS_IN_FLIGHT, std::sync::atomic::Ordering::Relaxed);
    }

    const CORNERS: usize = GRID_CELLS + 1;
    const PAGE_PIXELS_PER_RADIAN: f64 = 519.0;
    const PAGE_HALF_EXTENT: [f64; 2] = [0.923, 0.414];

    fn drawn_height(planet: &Planet, radius: f64, key: NodeKey, u: f64, v: f64) -> f64 {
        let cells = GRID_CELLS as f64;
        let (x, y) = ((u * cells).floor().clamp(0.0, cells - 1.0), (v * cells).floor().clamp(0.0, cells - 1.0));
        let (fx, fy) = (u * cells - x, v * cells - y);
        let corner = |dx: f64, dy: f64| planet.height(key.dir((x + dx) / cells, (y + dy) / cells).to_array(), radius);
        let lower = corner(0.0, 0.0) * (1.0 - fx) + corner(1.0, 0.0) * fx;
        let upper = corner(0.0, 1.0) * (1.0 - fx) + corner(1.0, 1.0) * fx;
        lower * (1.0 - fy) + upper * fy
    }

    fn switch_pixels(planet: &Planet, radius: f64, eye: &Transform, eye_world: DVec3, fine: NodeKey, coarse: NodeKey) -> f64 {
        let down = f64::from(1u32 << (fine.level - coarse.level));
        let offset = [f64::from(fine.x) - f64::from(coarse.x) * down, f64::from(fine.y) - f64::from(coarse.y) * down];
        let to_view = eye.rotation.inverse().as_dquat();
        let mut worst: f64 = 0.0;
        for index in 0..CORNER_COUNT {
            let corner = [index % CORNERS, index / CORNERS].map(|at| at as f64 / GRID_CELLS as f64);
            let dir = fine.dir(corner[0], corner[1]);
            let before = drawn_height(planet, radius, coarse, (offset[0] + corner[0]) / down, (offset[1] + corner[1]) / down);
            let after = planet.height(dir.to_array(), radius);
            let screen = [before, after].map(|height| {
                let seen = to_view * (dir * (radius + height) - eye_world);
                (seen.z < -0.5).then(|| [seen.x / -seen.z, seen.y / -seen.z])
            });
            if let [Some(a), Some(b)] = screen {
                if b[0].abs() < PAGE_HALF_EXTENT[0] && b[1].abs() < PAGE_HALF_EXTENT[1] {
                    worst = worst.max((a[0] - b[0]).hypot(a[1] - b[1]) * PAGE_PIXELS_PER_RADIAN);
                }
            }
        }
        worst
    }

    #[test]
    #[ignore]
    fn cruise_switch_sizes_in_pixels() {
        let radius = 63_600.0;
        let mut app = app_at(radius, 13, surface_direction() * (radius + GROUND_ALTITUDE_M));
        app.update();
        let mut altitude = GROUND_ALTITUDE_M;
        let mut drawn = KeySet::default();
        let mut switches: [Vec<(f64, u8)>; 3] = Default::default();
        const FRAMES: usize = 1200;
        const WARMUP: usize = 600;
        for frame in 0..FRAMES {
            altitude += (CRUISE_ALTITUDE_M - altitude) * CRUISE_EASE;
            move_camera_on_surface(&mut app, radius, altitude, VIEWER_CRUISE_STEP_M);
            aim_along_track(&mut app, CRUISE_PITCH_RAD);
            std::thread::sleep(CRUISE_FRAME_PAUSE);
            app.update();
            let now: KeySet = app.world().resource::<Streamer>().cut.iter().map(|(_, key)| *key).collect();
            if frame >= WARMUP {
                let origin = *app.world().resource::<FloatingOrigin>();
                let eye = *app.world_mut().query_filtered::<&Transform, With<Camera3d>>().single(app.world()).unwrap();
                let source = app.world().resource::<Source>();
                let eye_world = origin.to_world(eye.translation) - source.centre;
                for (kind, fine, coarse) in [(0, &now, &drawn), (1, &drawn, &now)] {
                    for key in fine.difference(coarse) {
                        let above = std::iter::successors(key.parent(), |key| key.parent()).find(|above| coarse.contains(above));
                        if let Some(above) = above {
                            switches[kind].push((switch_pixels(&source.planet, radius, &eye, eye_world, *key, above), key.level));
                            if let Some(parent) = key.parent().filter(|parent| kind == 0 && *parent != above) {
                                switches[2].push((switch_pixels(&source.planet, radius, &eye, eye_world, parent, above), key.level));
                            }
                        }
                    }
                }
            }
            drawn = now;
        }
        for (name, mut sizes) in ["finer", "coarser", "finer by several levels, left after the morph"].into_iter().zip(switches) {
            sizes.sort_by(|a, b| b.0.total_cmp(&a.0));
            let over = |limit: f64| sizes.iter().filter(|(pixels, _)| *pixels > limit).count();
            let largest: Vec<(f64, u8)> = sizes.iter().take(12).map(|(pixels, level)| ((pixels * 10.0).round() / 10.0, *level)).collect();
            println!("{name}: {} patches in {} s, in view {}, over 1 px {}, 2 px {}, 4 px {}, 8 px {}, largest (px, level) {largest:?}", sizes.len(), (FRAMES - WARMUP) / 60, over(0.0), over(1.0), over(2.0), over(4.0), over(8.0));
        }
    }

    #[test]
    #[ignore]
    fn walk_counts_per_face() {
        let globe = crate::globe::GlobeWorld::default();
        let config = globe.quadtree_config();
        let radius = config.radius;
        let source = Source { planet: globe.planet.clone(), config: config.clone(), centre: DVec3::ZERO };
        let spawn = globe.lat_lon_to_unit(0.0, 0.0).as_dvec3().normalize();
        let ground = globe.planet.height(spawn.to_array(), radius);
        for altitude in [2.0, 60.0, 300.0] {
            let position = spawn * (radius + ground.max(0.0) + altitude);
            let (keys, _) = coded_leaves_at(&source, position);
            let mut per_face = [0usize; 6];
            for key in &keys {
                per_face[key.face as usize] += 1;
            }
            let deepest: Vec<u8> = (0..6).map(|face| keys.iter().filter(|key| key.face == face).map(|key| key.level).max().unwrap_or(0)).collect();
            let started = std::time::Instant::now();
            for _ in 0..200 {
                std::hint::black_box(coded_leaves_at(&source, position));
            }
            println!("WALK alt {altitude} leaves {} per face {per_face:?} deepest {deepest:?} {:.1} us per walk", keys.len(), started.elapsed().as_secs_f64() * 1e6 / 200.0);
        }
    }

    #[test]
    #[ignore]
    fn staging_counts() {
        let globe = crate::globe::GlobeWorld::default();
        let config = globe.quadtree_config();
        let radius = config.radius;
        let source = Source { planet: globe.planet.clone(), config: config.clone(), centre: DVec3::ZERO };
        let spawn = globe.lat_lon_to_unit(0.0, 0.0).as_dvec3().normalize();
        let ground = globe.planet.height(spawn.to_array(), radius);
        for altitude in [2.0, 300.0, 2000.0, 100_000.0] {
            let position = spawn * (radius + ground.max(0.0) + altitude);
            let east = DVec3::Y.cross(spawn).try_normalize().unwrap_or(DVec3::X);
            let forward = spawn.cross(east).normalize();
            let full = leaves_at(&source, position);
            for coarsening in STAGE_COARSENING {
                let leaves = staged_leaves(full.clone(), coarsening);
                let visible = leaves.iter().filter(|key| priority_class(**key, radius, position, forward) == 0).count();
                println!("STAGE alt {altitude} coarsening {coarsening} leaves {} visible {}", leaves.len(), visible);
            }
        }
    }

    #[test]
    fn every_stage_is_an_ancestor_cut_of_the_final_selection() {
        let globe = crate::globe::GlobeWorld::default();
        let config = globe.quadtree_config();
        let source = Source { planet: globe.planet.clone(), config: config.clone(), centre: DVec3::ZERO };
        let spawn = globe.lat_lon_to_unit(0.0, 0.0).as_dvec3().normalize();
        for altitude in [2.0, 2000.0] {
            let full = leaves_at(&source, spawn * (config.radius + altitude));
            for coarsening in STAGE_COARSENING {
                let staged = staged_leaves(full.clone(), coarsening);
                for leaf in &full {
                    assert_eq!(staged.iter().filter(|cover| overlaps(**cover, *leaf) && cover.level <= leaf.level).count(), 1, "{leaf:?} at coarsening {coarsening}");
                }
            }
            assert_eq!(staged_leaves(full.clone(), 0), full);
        }
    }

    #[test]
    fn the_nearest_queue_pops_in_the_full_sort_order() {
        let leaves: Vec<MissingLeaf> = (0..500u32)
            .map(|index| {
                let class = u8::from(index % 7 == 0);
                let distance = f64::from((index * 7919) % 211) * 1.5;
                (class, distance, NodeKey { face: (index % 6) as u8, level: 9, x: index, y: index / 3 }, index)
            })
            .collect();
        let mut sorted = leaves.clone();
        sorted.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        let expected: Vec<NodeKey> = sorted.iter().rev().map(|leaf| leaf.2).collect();
        let mut queue = NearestQueue::default();
        queue.replace(leaves);
        let popped: Vec<NodeKey> = std::iter::from_fn(|| queue.pop()).collect();
        assert_eq!(popped, expected);
    }

    #[test]
    fn leaves_come_in_traversal_order_and_the_merge_diff_equals_the_set_difference() {
        let globe = crate::globe::GlobeWorld::default();
        let config = globe.quadtree_config();
        let source = Source { planet: globe.planet.clone(), config: config.clone(), centre: DVec3::ZERO };
        let spawn = globe.lat_lon_to_unit(0.0, 0.0).as_dvec3().normalize();
        let aside = (spawn + spawn.any_orthogonal_vector() * 0.004).normalize();
        let mut cuts = Vec::new();
        for (direction, altitude) in [(spawn, 2.0), (spawn, 40.0), (aside, 40.0), (spawn, 2000.0)] {
            let (keys, codes) = coded_leaves_at(&source, direction * (config.radius + altitude));
            assert!(keys.iter().zip(&codes).all(|(key, code)| traversal_order(key).1 == *code), "the walk's codes are the traversal codes");
            let full = leaves_at(&source, direction * (config.radius + altitude));
            assert_eq!(full, keys);
            for coarsening in STAGE_COARSENING {
                cuts.push(staged_leaves(full.clone(), coarsening));
            }
        }
        for cut in &cuts {
            assert!(cut.windows(2).all(|pair| traversal_order(&pair[0]) < traversal_order(&pair[1])), "a cut is not in traversal order");
        }
        for old in &cuts {
            for new in &cuts {
                let old_centres: Vec<DVec3> = old.iter().map(NodeKey::centre_dir).collect();
                let marked = |key: &NodeKey| (key.x % 3) as u8;
                let old_flags: Vec<u8> = old.iter().map(marked).collect();
                let old_orders: Vec<u64> = old.iter().map(traversal_key).collect();
                let new_orders: Vec<u64> = new.iter().map(traversal_key).collect();
                let SelectionDiff { added, removed, centres, flags } = selection_diff(Cut { keys: old, orders: &old_orders }, &old_centres, &old_flags, Cut { keys: new, orders: &new_orders }, marked);
                assert_eq!(centres, new.iter().map(NodeKey::centre_dir).collect::<Vec<_>>());
                assert_eq!(flags, new.iter().map(marked).collect::<Vec<_>>());
                let old_set: KeySet = old.iter().copied().collect();
                let new_set: KeySet = new.iter().copied().collect();
                assert_eq!(added.iter().copied().collect::<KeySet>(), new_set.difference(&old_set).copied().collect::<KeySet>());
                assert_eq!(removed.iter().copied().collect::<KeySet>(), old_set.difference(&new_set).copied().collect::<KeySet>());
                assert_eq!(added.len() + removed.len(), new_set.symmetric_difference(&old_set).count());
            }
        }
    }
}
