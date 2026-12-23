use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::math::{DVec3, Vec3, Vec4};
use bevy::platform::hash::FixedHasher;
use bevy::prelude::Resource;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bytemuck::{Pod, Zeroable};

use super::patch::{corner_index, patch_indices, CORNER_COUNT, SIDE};
use super::quadtree::NodeKey;

pub const ATLAS_LEVEL: u8 = 11;
pub const PLANET_RADIUS_M: f32 = 63_600.0;
pub const RELIEF_MARGIN_M: f32 = 2_000.0;
pub const ATLAS_LAYERS: usize = 4096;
pub const TEXELS_PER_CORNER: usize = 4;
pub const ROW_TEXELS: usize = CORNER_COUNT * TEXELS_PER_CORNER;
pub const NO_LAYER: f32 = -1.0;
pub const MORPH_SECONDS: f32 = 0.5;
pub const NEVER_MORPHED: f32 = -1.0e9;
const MORPH_CLOCK_START: f32 = 1.0;
pub const MORPH_STEP_MAX_SECONDS: f32 = 1.0 / 30.0;
pub static LOD_MORPH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub const INSTANCE_BYTES: usize = 32;
pub const EPOCHS: usize = 64;
pub const EPOCH_WORDS: usize = EPOCHS * 4;
pub const RECORD_WORDS: usize = INSTANCE_BYTES / 4;
pub const VISIBLE_BASE_WORDS: usize = EPOCH_WORDS + ATLAS_LAYERS * RECORD_WORDS;

pub type Row = Vec<[f32; 4]>;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EpochShifts(pub [[f32; 4]; EPOCHS]);

impl Default for EpochShifts {
    fn default() -> Self {
        Self([[0.0; 4]; EPOCHS])
    }
}

#[derive(Resource, Clone, Copy, Default)]
pub struct AtlasEnabled(pub bool);

#[derive(Resource)]
pub struct HeightAtlas {
    pub layers: LayerAllocator,
    staged: Vec<(u32, Row)>,
}

impl Default for HeightAtlas {
    fn default() -> Self {
        Self { layers: LayerAllocator::new(ATLAS_LAYERS), staged: Vec::new() }
    }
}

impl HeightAtlas {
    pub fn stage_row(&mut self, layer: u32, row: Row) {
        match self.staged.iter_mut().find(|(staged, _)| *staged == layer) {
            Some(entry) => entry.1 = row,
            None => self.staged.push((layer, row)),
        }
    }

    pub fn take_rows(&mut self) -> Vec<(u32, Row)> {
        std::mem::take(&mut self.staged)
    }

    pub fn release(&mut self, key: NodeKey) -> Option<u32> {
        let layer = self.layers.release(key)?;
        self.staged.retain(|(staged, _)| *staged != layer);
        Some(layer)
    }
}

pub fn placeholder_image() -> Image {
    Image::new(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0u8; 4],
        TextureFormat::R32Float,
        RenderAssetUsages::default(),
    )
}

pub fn place(atlas: &mut HeightAtlas, key: NodeKey, row: Row) -> Option<u32> {
    let layer = atlas.layers.allocate(key)?;
    atlas.stage_row(layer, row);
    Some(layer)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct InstanceRecord {
    pub origin: [f32; 3],
    pub layer: u32,
    pub morph_start: f32,
    pub epoch_face_level: u32,
    pub x: u32,
    pub y: u32,
}

impl InstanceRecord {
    pub fn face(&self) -> u8 {
        (self.epoch_face_level >> 8) as u8
    }

    pub fn level(&self) -> u8 {
        self.epoch_face_level as u8
    }

    pub fn epoch(&self) -> u32 {
        self.epoch_face_level >> 16
    }

    pub fn set_epoch(&mut self, epoch: u32) {
        self.epoch_face_level = (self.epoch_face_level & 0xffff) | (epoch << 16);
    }

    pub fn centre(&self, shifts: &EpochShifts) -> Vec3 {
        let shift = shifts.0[self.epoch() as usize];
        Vec3::from_array(self.origin) + Vec3::new(shift[0], shift[1], shift[2])
    }

    fn order(&self) -> (u8, u32, u32) {
        (self.face(), self.x, self.y)
    }
}

pub fn patch_radius(level: u8) -> f32 {
    PLANET_RADIUS_M * 2.0 / (1u32 << level) as f32 * 0.75 + RELIEF_MARGIN_M
}

pub fn sphere_in_frustum(planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
    planes.iter().all(|plane| plane.truncate().dot(center) + plane.w >= -radius)
}

pub type LevelOrder = Vec<(u8, Vec<u32>)>;

pub struct InstanceChanges {
    pub records: Vec<(u32, InstanceRecord)>,
    pub order: Option<LevelOrder>,
    pub shifts: Option<EpochShifts>,
}

#[derive(Resource)]
pub struct InstanceTable {
    records: Vec<InstanceRecord>,
    keys: Vec<Option<NodeKey>>,
    hidden: Vec<bool>,
    replaced: Vec<u32>,
    slot_of: HashMap<NodeKey, u32, FixedHasher>,
    levels: Vec<Vec<u32>>,
    epoch_origins: [DVec3; EPOCHS],
    epoch_live: [u32; EPOCHS],
    epoch: u32,
    dirty: Vec<u32>,
    dirty_mark: Vec<bool>,
    order_changed: bool,
    shifts_changed: bool,
    generation: u64,
    morphs_end: f32,
    morph_clock: f32,
    morphs_seen_at: f32,
}

impl Default for InstanceTable {
    fn default() -> Self {
        Self {
            records: vec![InstanceRecord::default(); ATLAS_LAYERS],
            keys: vec![None; ATLAS_LAYERS],
            hidden: vec![false; ATLAS_LAYERS],
            replaced: Vec::new(),
            slot_of: HashMap::default(),
            levels: Vec::new(),
            epoch_origins: [DVec3::ZERO; EPOCHS],
            epoch_live: [0; EPOCHS],
            epoch: 0,
            dirty: Vec::new(),
            dirty_mark: vec![false; ATLAS_LAYERS],
            order_changed: true,
            shifts_changed: true,
            generation: 0,
            morphs_end: MORPH_CLOCK_START,
            morph_clock: MORPH_CLOCK_START,
            morphs_seen_at: 0.0,
        }
    }
}

pub static COARSE_LEVELS_FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct PlacedLevel {
    radius: f32,
    spheres: std::ops::Range<usize>,
}

#[derive(Default)]
pub struct PlacedRecords {
    spheres: Vec<(Vec3, u32)>,
    levels: Vec<PlacedLevel>,
}

impl PlacedRecords {
    pub fn place(&mut self, records: &[InstanceRecord], order: &[(u8, Vec<u32>)], shifts: &EpochShifts) {
        let Self { spheres, levels } = self;
        spheres.clear();
        levels.clear();
        for (level, slots) in order {
            let start = spheres.len();
            spheres.extend(slots.iter().map(|&slot| (records[slot as usize].centre(shifts), slot)));
            levels.push(PlacedLevel { radius: patch_radius(*level), spheres: start..spheres.len() });
        }
        if !COARSE_LEVELS_FIRST.load(std::sync::atomic::Ordering::Relaxed) {
            levels.reverse();
        }
    }

    pub fn select_visible(&self, planes: &[Vec4; 6], out: &mut Vec<u32>) -> u32 {
        let mut levels = 0;
        for level in &self.levels {
            let before = out.len();
            out.extend(self.spheres[level.spheres.clone()].iter().filter(|(centre, _)| sphere_in_frustum(planes, *centre, level.radius)).map(|(_, slot)| *slot));
            levels += u32::from(out.len() > before);
        }
        levels
    }
}

impl InstanceTable {
    fn mark(&mut self, slot: u32) {
        if !std::mem::replace(&mut self.dirty_mark[slot as usize], true) {
            self.dirty.push(slot);
        }
    }

    fn level_slots(&mut self, level: u8) -> &mut Vec<u32> {
        if self.levels.len() <= level as usize {
            self.levels.resize_with(level as usize + 1, Vec::new);
        }
        &mut self.levels[level as usize]
    }

    fn list(&mut self, slot: u32) {
        let record = self.records[slot as usize];
        let records = std::mem::take(&mut self.records);
        let slots = self.level_slots(record.level());
        let at = slots.binary_search_by_key(&record.order(), |other| records[*other as usize].order()).unwrap_or_else(|at| at);
        slots.insert(at, slot);
        self.records = records;
    }

    fn unlist(&mut self, slot: u32) {
        if self.hidden[slot as usize] || self.replaced.contains(&slot) {
            return;
        }
        let record = self.records[slot as usize];
        let order = record.order();
        let records = std::mem::take(&mut self.records);
        let slots = self.level_slots(record.level());
        if let Ok(at) = slots.binary_search_by_key(&order, |other| records[*other as usize].order()) {
            slots.remove(at);
        }
        self.records = records;
    }

    pub fn insert(&mut self, key: NodeKey, origin_local: [f32; 3], layer: u32) {
        self.insert_drawn(key, origin_local, layer, true);
    }

    pub fn set_drawn(&mut self, key: NodeKey, drawn: bool) -> bool {
        let Some(&slot) = self.slot_of.get(&key) else { return false };
        if self.hidden[slot as usize] != drawn {
            return false;
        }
        if drawn {
            self.hidden[slot as usize] = false;
            if !self.replaced.contains(&slot) {
                self.list(slot);
            }
        } else {
            self.unlist(slot);
            self.hidden[slot as usize] = true;
        }
        self.order_changed = true;
        self.generation += 1;
        true
    }

    pub fn is_replaced(&self, key: &NodeKey) -> bool {
        self.slot_of.get(key).is_some_and(|slot| self.replaced.contains(slot))
    }

    pub fn set_replaced(&mut self, key: NodeKey, replaced: bool) -> bool {
        let Some(&slot) = self.slot_of.get(&key) else { return false };
        if self.replaced.contains(&slot) == replaced {
            return false;
        }
        if replaced {
            self.unlist(slot);
            self.replaced.push(slot);
        } else {
            self.replaced.retain(|other| *other != slot);
            if !self.hidden[slot as usize] {
                self.list(slot);
            }
        }
        self.order_changed = true;
        self.generation += 1;
        true
    }

    pub fn placement(&self, key: &NodeKey) -> Option<(Vec3, f32)> {
        let record = self.records[*self.slot_of.get(key)? as usize];
        let shift = (self.epoch_origins[record.epoch() as usize] - self.epoch_origins[self.epoch as usize]).as_vec3();
        Some((Vec3::from_array(record.origin) + shift, record.morph_start))
    }

    pub fn begin_morph(&mut self, key: NodeKey) {
        let Some(&slot) = self.slot_of.get(&key) else { return };
        self.records[slot as usize].morph_start = self.morph_clock;
        self.morphs_end = self.morph_clock + MORPH_SECONDS;
        self.mark(slot);
    }

    pub fn advance_morphs(&mut self, now: f32) {
        let step = (now - self.morphs_seen_at).clamp(0.0, MORPH_STEP_MAX_SECONDS);
        self.morphs_seen_at = now;
        self.morph_clock = (self.morph_clock + step).min(self.morphs_end);
    }

    pub fn is_morphing(&self) -> bool {
        self.morph_clock < self.morphs_end
    }

    pub fn morph_clock(&self) -> f32 {
        self.morph_clock
    }

    pub fn is_drawn(&self, key: &NodeKey) -> bool {
        self.slot_of.get(key).is_some_and(|slot| !self.hidden[*slot as usize])
    }

    pub fn drawn_keys(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.levels.iter().flatten().chain(self.replaced.iter().filter(|slot| !self.hidden[**slot as usize])).filter_map(|slot| self.keys[*slot as usize])
    }

    pub fn insert_drawn(&mut self, key: NodeKey, origin_local: [f32; 3], layer: u32, drawn: bool) {
        self.remove(key);
        if let Some(previous) = self.keys[layer as usize] {
            self.remove(previous);
        }
        let record = InstanceRecord { origin: origin_local, layer, morph_start: NEVER_MORPHED, epoch_face_level: (self.epoch << 16) | (u32::from(key.face) << 8) | u32::from(key.level), x: key.x, y: key.y };
        self.records[layer as usize] = record;
        self.keys[layer as usize] = Some(key);
        self.slot_of.insert(key, layer);
        self.epoch_live[self.epoch as usize] += 1;
        self.hidden[layer as usize] = !drawn;
        if drawn {
            self.list(layer);
        }
        self.mark(layer);
        self.order_changed = true;
        self.generation += 1;
    }

    pub fn remove(&mut self, key: NodeKey) -> Option<InstanceRecord> {
        let slot = self.slot_of.remove(&key)?;
        self.unlist(slot);
        self.hidden[slot as usize] = false;
        self.replaced.retain(|other| *other != slot);
        self.keys[slot as usize] = None;
        let record = self.records[slot as usize];
        self.epoch_live[record.epoch() as usize] -= 1;
        self.order_changed = true;
        self.generation += 1;
        Some(record)
    }

    pub fn shift(&mut self, by: Vec3) {
        let next = self.epoch_origins[self.epoch as usize] + by.as_dvec3();
        match (0..EPOCHS as u32).find(|&epoch| epoch != self.epoch && self.epoch_live[epoch as usize] == 0) {
            Some(free) => {
                self.epoch_origins[free as usize] = next;
                self.epoch = free;
            }
            None => self.rehome(next),
        }
        self.shifts_changed = true;
        self.generation += 1;
    }

    fn rehome(&mut self, origin: DVec3) {
        let slots: Vec<u32> = self.slot_of.values().copied().collect();
        for slot in slots {
            let record = &mut self.records[slot as usize];
            record.origin = (Vec3::from_array(record.origin) + (self.epoch_origins[record.epoch() as usize] - origin).as_vec3()).to_array();
            record.set_epoch(0);
            self.mark(slot);
        }
        self.epoch_live = [0; EPOCHS];
        self.epoch_live[0] = self.slot_of.len() as u32;
        self.epoch_origins = [DVec3::ZERO; EPOCHS];
        self.epoch_origins[0] = origin;
        self.epoch = 0;
    }

    pub fn shifts(&self) -> EpochShifts {
        let current = self.epoch_origins[self.epoch as usize];
        EpochShifts(std::array::from_fn(|epoch| {
            let shift = (self.epoch_origins[epoch] - current).as_vec3();
            [shift.x, shift.y, shift.z, 0.0]
        }))
    }

    pub fn take_changes(&mut self) -> InstanceChanges {
        let dirty = std::mem::take(&mut self.dirty);
        for &slot in &dirty {
            self.dirty_mark[slot as usize] = false;
        }
        let records = dirty.into_iter().map(|slot| (slot, self.records[slot as usize])).collect();
        let order = std::mem::take(&mut self.order_changed).then(|| self.order());
        let shifts = std::mem::take(&mut self.shifts_changed).then(|| self.shifts());
        InstanceChanges { records, order, shifts }
    }

    pub fn order(&self) -> LevelOrder {
        self.levels.iter().enumerate().filter(|(_, slots)| !slots.is_empty()).map(|(level, slots)| (level as u8, slots.clone())).collect()
    }

    pub fn records(&self) -> &[InstanceRecord] {
        &self.records
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn level_count(&self, level: u8) -> usize {
        self.levels.get(level as usize).map_or(0, Vec::len)
    }

    pub fn level_counts(&self) -> impl Iterator<Item = (u8, usize)> + '_ {
        self.levels.iter().enumerate().filter(|(_, slots)| !slots.is_empty()).map(|(level, slots)| (level as u8, slots.len()))
    }

    pub fn level(&self, level: u8) -> Vec<InstanceRecord> {
        let shifts = self.shifts();
        self.levels.get(level as usize).map_or_else(Vec::new, |slots| {
            slots.iter().map(|&slot| {
                let record = self.records[slot as usize];
                InstanceRecord { origin: record.centre(&shifts).to_array(), ..record }
            }).collect()
        })
    }

    pub fn len(&self) -> usize {
        self.slot_of.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slot_of.is_empty()
    }
}

pub struct LayerAllocator {
    used: Vec<bool>,
    cursor: usize,
    layers: HashMap<NodeKey, u32>,
    peak: usize,
    refused: usize,
}

impl LayerAllocator {
    pub fn new(capacity: usize) -> Self {
        Self { used: vec![false; capacity], cursor: 0, layers: HashMap::new(), peak: 0, refused: 0 }
    }

    pub fn aim_at_run(&mut self, wanted: usize) {
        let capacity = self.used.len();
        let (mut best_start, mut best_length) = (self.cursor, 0);
        let (mut start, mut length) = (self.cursor, 0);
        for step in 0..capacity {
            let layer = (self.cursor + step) % capacity;
            if layer == 0 || self.used[layer] {
                (start, length) = (layer, 0);
            }
            if self.used[layer] {
                continue;
            }
            if length == 0 {
                start = layer;
            }
            length += 1;
            if length > best_length {
                (best_start, best_length) = (start, length);
            }
            if best_length >= wanted {
                break;
            }
        }
        self.cursor = best_start;
    }

    pub fn allocate(&mut self, key: NodeKey) -> Option<u32> {
        if let Some(&layer) = self.layers.get(&key) {
            return Some(layer);
        }
        let capacity = self.used.len();
        if self.layers.len() == capacity {
            self.refused += 1;
            return None;
        }
        let layer = (0..capacity).map(|step| (self.cursor + step) % capacity).find(|layer| !self.used[*layer])?;
        self.used[layer] = true;
        self.cursor = (layer + 1) % capacity;
        self.layers.insert(key, layer as u32);
        self.peak = self.peak.max(self.layers.len());
        Some(layer as u32)
    }

    pub fn release(&mut self, key: NodeKey) -> Option<u32> {
        let layer = self.layers.remove(&key)?;
        self.used[layer as usize] = false;
        Some(layer)
    }

    pub fn layer(&self, key: NodeKey) -> Option<u32> {
        self.layers.get(&key).copied()
    }

    pub fn resident(&self) -> usize {
        self.layers.len()
    }

    pub fn peak(&self) -> usize {
        self.peak
    }

    pub fn refused(&self) -> usize {
        self.refused
    }
}

pub fn grid_uv() -> Vec<[f32; 2]> {
    (0..SIDE * SIDE).map(|n| [(n % SIDE) as f32, (n / SIDE) as f32]).collect()
}

pub fn grid_indices() -> Vec<u32> {
    patch_indices()
}

pub fn vertex_corner_map() -> Vec<usize> {
    (0..SIDE * SIDE).map(|n| corner_index(n % SIDE, n / SIDE)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_veg::gpu::cull::frustum_planes;
    use bevy::math::Mat4;

    fn culled(table: &mut InstanceTable, planes: &[Vec4; 6]) -> (Vec<u32>, u32) {
        let mut out = Vec::new();
        let mut placed = PlacedRecords::default();
        placed.place(table.records(), &table.order(), &table.shifts());
        let levels = placed.select_visible(planes, &mut out);
        (out, levels)
    }

    #[test]
    fn culling_keeps_only_the_records_in_view_finest_level_first() {
        let planes = frustum_planes(Mat4::perspective_rh(1.0, 1.0, 0.1, 100_000.0));
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 0, level: 13, x: 0, y: 0 }, [0.0, 0.0, -5_000.0], 0);
        table.insert(NodeKey { face: 0, level: 13, x: 1, y: 0 }, [0.0, 0.0, 10_000.0], 1);
        table.insert(NodeKey { face: 0, level: 12, x: 0, y: 0 }, [0.0, 0.0, -20_000.0], 2);
        let (visible, levels) = culled(&mut table, &planes);
        assert_eq!(visible, vec![0, 2], "the record behind the camera is culled and level 13, the nearer, comes first so its depth rejects the coarser fragments behind it");
        assert_eq!(levels, 2);
    }

    #[test]
    fn a_sphere_outside_a_plane_by_more_than_its_radius_is_culled() {
        let planes = frustum_planes(Mat4::perspective_rh(1.0, 1.0, 0.1, 100_000.0));
        assert!(sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, -100.0), 1.0));
        assert!(!sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, 100.0), 1.0));
        assert!(sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, 100.0), 300.0), "a large sphere that reaches into view is kept");
    }

    fn vertex_output_locations(module: &naga::Module, entry: &str) -> Vec<u32> {
        let entry = module.entry_points.iter().find(|point| point.name == entry).expect("the entry point exists");
        let result = entry.function.result.as_ref().expect("the entry point returns its output");
        let naga::TypeInner::Struct { members, .. } = &module.types[result.ty].inner else { panic!("the output is a struct") };
        members.iter().filter_map(|member| match member.binding {
            Some(naga::Binding::Location { location, .. }) => Some(location),
            _ => None,
        }).collect()
    }

    #[test]
    fn the_instanced_atlas_shader_parses_and_validates() {
        let source = super::super::atlas_render::atlas_text(false);
        crate::wgsl_check::assert_browser_accepts("atlas", &source);
        let module = naga::front::wgsl::parse_str(&source).expect("the instanced atlas shader parses");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .expect("the instanced atlas shader validates");
        for (name, stage) in [("vertex", naga::ShaderStage::Vertex), ("shadow_vertex", naga::ShaderStage::Vertex), ("shadow_vertex_clamped", naga::ShaderStage::Vertex), ("shadow_fragment", naga::ShaderStage::Fragment)] {
            assert!(module.entry_points.iter().any(|entry| entry.name == name && entry.stage == stage), "{name}");
        }
        assert_eq!(vertex_output_locations(&module, "vertex"), vec![0, 1, 2, 3, 6], "world position, world normal, uv, uv_b and the instance index, as the terrain fragment reads them");
        assert_eq!(vertex_output_locations(&module, "shadow_vertex"), vec![0]);
        let bindings: Vec<(u32, u32)> = module.global_variables.iter().filter_map(|(_, global)| global.binding.as_ref().map(|binding| (binding.group, binding.binding))).collect();
        assert_eq!(bindings, vec![(0, 0), (2, super::super::atlas_render::RECORDS_BINDING), (2, super::super::atlas_render::ROWS_BINDING), (2, super::super::atlas_render::FRAME_BINDING)]);
        assert!(source.contains(&format!("const MORPH_SECONDS: f32 = {MORPH_SECONDS:?};")) && source.contains(&format!("const TEXELS_PER_CORNER: u32 = {TEXELS_PER_CORNER}u;")));
        for (name, value) in [("EPOCH_WORDS", EPOCH_WORDS), ("RECORD_WORDS", RECORD_WORDS), ("VISIBLE_BASE", VISIBLE_BASE_WORDS)] {
            assert!(source.contains(&format!("const {name}: u32 = {value}u;")), "{name} matches the Rust layout");
        }
    }

    #[test]
    fn staged_rows_are_taken_once_and_the_latest_row_for_a_layer_wins() {
        let mut atlas = HeightAtlas::default();
        atlas.stage_row(3, vec![[1.0; 4]]);
        atlas.stage_row(5, vec![[2.0; 4]]);
        atlas.stage_row(3, vec![[4.0; 4]]);
        assert_eq!(atlas.take_rows(), vec![(3, vec![[4.0; 4]]), (5, vec![[2.0; 4]])]);
        assert!(atlas.take_rows().is_empty());
    }

    #[test]
    fn the_morph_clock_runs_only_while_a_patch_morphs_and_a_slow_frame_moves_it_one_short_step() {
        let mut table = InstanceTable::default();
        let key = NodeKey { face: 3, level: 13, x: 1, y: 1 };
        table.insert(key, [1.0; 3], 5);
        table.shift(Vec3::X);
        table.advance_morphs(4.0);
        assert_eq!(table.morph_clock(), MORPH_CLOCK_START, "nothing has morphed yet");
        table.take_changes();
        table.begin_morph(key);
        let changes = table.take_changes();
        assert_eq!(changes.records.len(), 1);
        let record = changes.records[0].1;
        assert_eq!((record.morph_start, record.face(), record.level(), record.epoch()), (MORPH_CLOCK_START, 3, 13, 0));
        table.advance_morphs(4.015625);
        assert_eq!(table.morph_clock(), MORPH_CLOCK_START + 0.015625, "a 60 Hz frame advances by its own length");
        table.advance_morphs(5.0);
        assert_eq!(table.morph_clock(), MORPH_CLOCK_START + 0.015625 + MORPH_STEP_MAX_SECONDS, "a one second frame moves the ground no further than a 30 Hz frame");
        for frame in 1..=30 {
            table.advance_morphs(5.0 + frame as f32 / 30.0);
        }
        assert_eq!(table.morph_clock(), MORPH_CLOCK_START + MORPH_SECONDS, "the clock stops when the last morph ends");
    }

    #[test]
    fn a_rebase_moves_records_by_one_epoch_shift_without_rewriting_them() {
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 0, level: 13, x: 1, y: 1 }, [1.0, 2.0, 3.0], 5);
        table.insert(NodeKey { face: 0, level: 12, x: 3, y: 1 }, [0.0; 3], 4);
        let changes = table.take_changes();
        assert_eq!(changes.records.len(), 2);
        assert!(changes.order.is_some() && changes.shifts.is_some());
        let before = table.generation();
        table.shift(Vec3::new(1.0, 0.5, -1.0));
        assert!(table.generation() > before);
        assert_eq!(table.level(13)[0].origin, [0.0, 1.5, 4.0]);
        let changes = table.take_changes();
        assert!(changes.records.is_empty(), "a rebase rewrites no record");
        assert!(changes.order.is_none());
        let shifts = changes.shifts.expect("a rebase publishes the epoch shifts");
        assert_eq!(shifts.0[table.records()[5].epoch() as usize], [-1.0, -0.5, 1.0, 0.0]);
        table.insert(NodeKey { face: 2, level: 12, x: 0, y: 9 }, [2.0; 3], 6);
        assert_eq!(table.records()[6].centre(&table.shifts()), Vec3::splat(2.0), "a record placed after the rebase is in the current epoch");
        assert!(table.remove(NodeKey { face: 9, level: 1, x: 0, y: 0 }).is_none());
    }

    #[test]
    fn a_single_rebase_gives_the_same_f32_origin_as_shifting_the_record() {
        let mut table = InstanceTable::default();
        let origin = [12_345.678f32, -9_876.543, 31_415.926];
        let by = Vec3::new(1_234.567, -765.432, 999.001);
        table.insert(NodeKey { face: 1, level: 14, x: 2, y: 3 }, origin, 7);
        table.shift(by);
        assert_eq!(table.records()[7].centre(&table.shifts()), Vec3::from_array(origin) - by);
    }

    #[test]
    fn running_out_of_epochs_rehomes_every_record_and_keeps_its_position() {
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 0, level: 12, x: 0, y: 0 }, [100.0, 0.0, 0.0], 0);
        let mut expected = Vec3::new(100.0, 0.0, 0.0);
        for step in 0..(2 * EPOCHS) {
            let key = NodeKey { face: 1, level: 12, x: step as u32, y: 0 };
            table.insert(key, [0.0; 3], 1 + step as u32);
            let by = Vec3::new(1.0, 0.0, 0.0);
            table.shift(by);
            expected -= by;
            assert!(table.records()[0].centre(&table.shifts()).distance(expected) < 1e-3);
        }
        assert_eq!(table.len(), 1 + 2 * EPOCHS);
    }

    #[test]
    fn instance_records_are_the_thirty_two_byte_layout_the_shader_reads() {
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 1, level: 12, x: 7, y: 2 }, [1.5, -2.0, 3.25], 9);
        table.records[9].set_epoch(3);
        let bytes = bytemuck::bytes_of(&table.records()[9]);
        assert_eq!(bytes.len(), INSTANCE_BYTES);
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1.5);
        assert_eq!(f32::from_le_bytes(bytes[8..12].try_into().unwrap()), 3.25);
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 9, "layer");
        assert_eq!(f32::from_le_bytes(bytes[16..20].try_into().unwrap()), NEVER_MORPHED, "morph start");
        assert_eq!(u32::from_le_bytes(bytes[20..24].try_into().unwrap()), (3 << 16) | (1 << 8) | 12, "epoch, face and level");
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 7, "x");
        assert_eq!(u32::from_le_bytes(bytes[28..32].try_into().unwrap()), 2, "y");
    }

    #[test]
    fn changed_slots_are_reported_once_until_taken() {
        let mut table = InstanceTable::default();
        table.take_changes();
        table.insert(NodeKey { face: 0, level: 12, x: 0, y: 0 }, [0.0; 3], 4);
        table.insert(NodeKey { face: 0, level: 12, x: 0, y: 0 }, [1.0; 3], 4);
        table.insert(NodeKey { face: 0, level: 12, x: 1, y: 0 }, [0.0; 3], 9);
        let changes = table.take_changes();
        assert_eq!(changes.records.iter().map(|(slot, _)| *slot).collect::<Vec<_>>(), vec![4, 9]);
        assert_eq!(changes.records[0].1.origin, [1.0; 3]);
        assert_eq!(changes.order, Some(vec![(12, vec![4, 9])]));
        let quiet = table.take_changes();
        assert!(quiet.records.is_empty() && quiet.order.is_none() && quiet.shifts.is_none());
    }

    #[test]
    fn instance_table_groups_records_by_level_and_forgets_removed_patches() {
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 0, level: 12, x: 3, y: 1 }, [0.0; 3], 4);
        table.insert(NodeKey { face: 0, level: 13, x: 1, y: 1 }, [1.0; 3], 5);
        table.insert(NodeKey { face: 2, level: 12, x: 0, y: 9 }, [2.0; 3], 6);
        assert_eq!(table.len(), 3);
        let level12 = table.level(12);
        assert_eq!(level12.len(), 2);
        assert_eq!((level12[0].face(), level12[0].x), (0, 3), "records sort by face then grid position");
        assert_eq!(table.level(13).len(), 1);
        assert_eq!(table.level_counts().collect::<Vec<_>>(), vec![(12, 2), (13, 1)]);
        assert!(table.remove(NodeKey { face: 0, level: 13, x: 1, y: 1 }).is_some());
        assert!(table.level(13).is_empty());
        assert_eq!(table.level_count(13), 0);
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn a_slot_taken_by_a_new_key_drops_the_old_one() {
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 0, level: 12, x: 3, y: 1 }, [0.0; 3], 4);
        table.insert(NodeKey { face: 1, level: 12, x: 0, y: 0 }, [0.0; 3], 4);
        assert_eq!(table.len(), 1);
        assert_eq!(table.order(), vec![(12, vec![4])]);
    }

    fn key(x: u32) -> NodeKey {
        NodeKey { face: 2, level: 5, x, y: 7 }
    }

    #[test]
    fn allocator_hands_out_distinct_layers_and_reuses_released_ones_once_the_rest_are_taken() {
        let mut layers = LayerAllocator::new(3);
        let a = layers.allocate(key(1)).unwrap();
        let b = layers.allocate(key(2)).unwrap();
        assert_ne!(a, b);
        assert_eq!(layers.allocate(key(1)), Some(a), "a resident key keeps its layer");
        assert_eq!(layers.release(key(1)), Some(a));
        assert_eq!(layers.layer(key(1)), None);
        let c = layers.allocate(key(3)).unwrap();
        assert!(c != a && c != b, "a layer nobody used yet comes before a released one");
        assert_eq!(layers.allocate(key(4)), Some(a), "the released layer is reused once every other layer is taken");
        assert_eq!(layers.resident(), 3);
    }

    #[test]
    fn a_frame_of_patches_lands_in_few_runs_of_layers_while_patches_churn() {
        const LIVE: usize = 1_700;
        const PER_FRAME: usize = 6;
        const FRAMES: usize = 6_000;
        let mut layers = LayerAllocator::new(ATLAS_LAYERS);
        let mut live: Vec<NodeKey> = Vec::new();
        let mut next = 0u32;
        let mut runs = 0usize;
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for frame in 0..FRAMES {
            while live.len() > LIVE {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let gone = live.swap_remove(state as usize % live.len());
                assert!(layers.release(gone).is_some());
            }
            layers.aim_at_run(PER_FRAME);
            let mut taken: Vec<u32> = (0..PER_FRAME)
                .map(|_| {
                    next += 1;
                    let key = NodeKey { face: 0, level: 24, x: next, y: 0 };
                    live.push(key);
                    layers.allocate(key).unwrap()
                })
                .collect();
            taken.sort_unstable();
            if frame > FRAMES / 2 {
                runs += 1 + taken.windows(2).filter(|pair| pair[1] != pair[0] + 1).count();
            }
        }
        let mean = runs as f64 / (FRAMES / 2 - 1) as f64;
        assert!(mean < 1.5, "{PER_FRAME} patches a frame landed in {mean:.2} runs of layers");
    }

    #[test]
    fn allocator_refuses_past_capacity_and_releases_nothing_for_unknown_keys() {
        let mut layers = LayerAllocator::new(2);
        assert!(layers.allocate(key(1)).is_some());
        assert!(layers.allocate(key(2)).is_some());
        assert_eq!(layers.allocate(key(3)), None);
        assert_eq!(layers.release(key(9)), None);
        assert_eq!(layers.resident(), 2);
    }

    #[test]
    fn shared_grid_covers_every_corner_and_matches_the_patch_topology() {
        let uv = grid_uv();
        assert_eq!(uv.len(), SIDE * SIDE);
        assert_eq!(grid_indices(), patch_indices());
        let map = vertex_corner_map();
        assert_eq!(map.len(), SIDE * SIDE);
        assert!(map.iter().all(|&corner| corner < CORNER_COUNT));
        let mut seen = vec![false; CORNER_COUNT];
        for corner in &map {
            seen[*corner] = true;
        }
        assert!(seen.iter().all(|&used| used), "every corner is reached by some vertex");
    }

    #[test]
    fn a_replaced_patch_leaves_the_draw_lists_and_comes_back_exactly_where_it_was() {
        let key = |x: u32| NodeKey { face: 2, level: 13, x, y: 7 };
        let mut table = InstanceTable::default();
        for x in 0..5 {
            table.insert(key(x), [x as f32, 0.0, 0.0], 9 - x);
        }
        let untouched = table.order();
        assert!(table.set_replaced(key(2), true) && !table.set_replaced(key(2), true));
        assert_eq!(table.level_count(13), 4);
        assert!(table.is_drawn(&key(2)) && table.drawn_keys().any(|drawn| drawn == key(2)), "a stand-in is still drawn ground");
        table.set_drawn(key(2), false);
        table.set_drawn(key(2), true);
        assert_eq!(table.level_count(13), 4, "drawing it again does not list it beside its stand-in");
        assert!(table.set_replaced(key(2), false));
        assert_eq!(table.order(), untouched);
        table.set_replaced(key(2), true);
        table.remove(key(2));
        table.insert(key(2), [2.0, 0.0, 0.0], 7);
        assert_eq!(table.order(), untouched, "a patch that streams in again is no longer replaced");
    }

    #[test]
    fn a_placement_follows_every_rebase() {
        let key = NodeKey { face: 0, level: 13, x: 1, y: 1 };
        let mut table = InstanceTable::default();
        table.insert(key, [5.0, 6.0, 7.0], 3);
        table.shift(Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(table.placement(&key), Some((Vec3::new(4.0, 4.0, 4.0), NEVER_MORPHED)));
    }
}
