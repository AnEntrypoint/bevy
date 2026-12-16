use std::collections::HashMap;
use std::ops::Range;

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::math::{Vec3, Vec4};
use bevy::prelude::Resource;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::patch::{corner_index, patch_indices, PatchMesh, CORNER_COUNT, GRID_CELLS, PROBES, SIDE};
use super::quadtree::NodeKey;

pub const ATLAS_LEVEL: u8 = 11;
pub const PLANET_RADIUS_M: f32 = 63_600.0;
pub const RELIEF_MARGIN_M: f32 = 2_000.0;
pub const ATLAS_LAYERS: usize = 2048;
pub const TEXELS_PER_CORNER: usize = 3;
pub const ROW_TEXELS: usize = CORNER_COUNT * TEXELS_PER_CORNER;
pub const NO_LAYER: f32 = -1.0;
const CORNERS: usize = GRID_CELLS + 1;

#[derive(Resource, Clone, Copy, Default)]
pub struct AtlasEnabled(pub bool);

#[derive(Resource)]
pub struct HeightAtlas {
    pub layers: LayerAllocator,
    dirty: Vec<u32>,
    rows: HashMap<u32, Vec<[f32; 4]>>,
}

impl Default for HeightAtlas {
    fn default() -> Self {
        Self { layers: LayerAllocator::new(ATLAS_LAYERS), dirty: Vec::new(), rows: HashMap::new() }
    }
}

impl HeightAtlas {
    pub fn mark_dirty(&mut self, layer: u32) {
        if !self.dirty.contains(&layer) {
            self.dirty.push(layer);
        }
    }

    pub fn take_dirty(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.dirty)
    }

    pub fn stage_row(&mut self, layer: u32, row: Vec<[f32; 4]>) {
        self.rows.insert(layer, row);
        self.mark_dirty(layer);
    }

    pub fn take_rows(&mut self) -> Vec<(u32, Vec<[f32; 4]>)> {
        let dirty = self.take_dirty();
        dirty.into_iter().filter_map(|layer| self.rows.remove(&layer).map(|row| (layer, row))).collect()
    }
}

pub fn new_image() -> Image {
    Image::new(
        Extent3d { width: LAYER_TEXELS as u32, height: ATLAS_LAYERS as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0u8; LAYER_TEXELS * ATLAS_LAYERS * 4],
        TextureFormat::R32Float,
        RenderAssetUsages::default(),
    )
}

fn skirted_vertex(cx: usize, cy: usize) -> usize {
    let (x, y) = match (cx, cy) {
        (0, _) => (0, cy + 1),
        (GRID_CELLS, _) => (SIDE - 1, cy + 1),
        (_, 0) => (cx + 1, 0),
        (_, GRID_CELLS) => (cx + 1, SIDE - 1),
        _ => (cx + 1, cy + 1),
    };
    y * SIDE + x
}

pub fn pack_row(patch: &PatchMesh) -> Vec<[f32; 4]> {
    let mut row = Vec::with_capacity(ROW_TEXELS);
    for corner in 0..CORNER_COUNT {
        let (cx, cy) = (corner % CORNERS, corner / CORNERS);
        let inner = (cy + 1) * SIDE + cx + 1;
        let [px, py, pz] = patch.positions[inner];
        let [sx, sy, sz] = patch.positions[skirted_vertex(cx, cy)];
        let [nx, ny, nz] = patch.normals[inner];
        let [temperature, humidity] = patch.climate[inner];
        row.extend([[px, py, pz, patch.height[inner]], [sx, sy, sz, temperature], [nx, ny, nz, humidity]]);
    }
    row
}

pub fn place(atlas: &mut HeightAtlas, key: NodeKey, patch: &PatchMesh) -> Option<u32> {
    let layer = atlas.layers.allocate(key)?;
    atlas.stage_row(layer, pack_row(patch));
    Some(layer)
}

pub const LAYER_TEXELS: usize = PROBES;
pub const INSTANCE_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct InstanceRecord {
    pub origin: [f32; 3],
    pub layer: u32,
    pub face: u32,
    pub level: u32,
    pub x: u32,
    pub y: u32,
}

#[derive(Resource, Default)]
pub struct InstanceTable {
    records: HashMap<NodeKey, InstanceRecord>,
    generation: u64,
}

pub fn patch_radius(level: u8) -> f32 {
    PLANET_RADIUS_M * 2.0 / (1u32 << level) as f32 * 0.75 + RELIEF_MARGIN_M
}

pub fn sphere_in_frustum(planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
    planes.iter().all(|plane| plane.truncate().dot(center) + plane.w >= -radius)
}

fn record_origin(record: &[u8]) -> Vec3 {
    Vec3::new(
        f32::from_le_bytes(record[0..4].try_into().unwrap()),
        f32::from_le_bytes(record[4..8].try_into().unwrap()),
        f32::from_le_bytes(record[8..12].try_into().unwrap()),
    )
}

pub fn cull_packed(bytes: &[u8], levels: &[(u8, Range<u32>)], planes: &[Vec4; 6]) -> (Vec<u8>, Vec<(u8, Range<u32>)>) {
    let mut out = Vec::with_capacity(bytes.len());
    let mut visible = Vec::new();
    for (level, range) in levels {
        let start = (out.len() / INSTANCE_BYTES) as u32;
        for index in range.start as usize..range.end as usize {
            let record = &bytes[index * INSTANCE_BYTES..(index + 1) * INSTANCE_BYTES];
            if sphere_in_frustum(planes, record_origin(record), patch_radius(*level)) {
                out.extend_from_slice(record);
            }
        }
        let end = (out.len() / INSTANCE_BYTES) as u32;
        if end > start {
            visible.push((*level, start..end));
        }
    }
    (out, visible)
}

pub struct PackedInstances {
    pub bytes: Vec<u8>,
    pub levels: Vec<(u8, Range<u32>)>,
}

impl InstanceTable {
    pub fn bytes(&self, level: u8) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(INSTANCE_BYTES * self.level(level).len());
        for record in self.level(level) {
            for value in record.origin {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            for value in [record.layer, record.face, record.level, record.x, record.y] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        bytes
    }

    pub fn insert(&mut self, key: NodeKey, origin_local: [f32; 3], layer: u32) {
        self.records.insert(key, instance(key, origin_local, layer));
        self.generation += 1;
    }

    pub fn remove(&mut self, key: NodeKey) -> Option<InstanceRecord> {
        let removed = self.records.remove(&key);
        self.generation += u64::from(removed.is_some());
        removed
    }

    pub fn shift(&mut self, by: Vec3) {
        for record in self.records.values_mut() {
            record.origin = (Vec3::from_array(record.origin) - by).to_array();
        }
        self.generation += 1;
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn packed(&self) -> PackedInstances {
        let mut levels: Vec<u8> = self.records.values().map(|record| record.level as u8).collect();
        levels.sort_unstable();
        levels.dedup();
        let mut packed = PackedInstances { bytes: Vec::with_capacity(INSTANCE_BYTES * self.records.len()), levels: Vec::with_capacity(levels.len()) };
        for level in levels {
            let start = (packed.bytes.len() / INSTANCE_BYTES) as u32;
            packed.bytes.extend(self.bytes(level));
            packed.levels.push((level, start..(packed.bytes.len() / INSTANCE_BYTES) as u32));
        }
        packed
    }

    pub fn level(&self, level: u8) -> Vec<InstanceRecord> {
        let mut records: Vec<InstanceRecord> = self.records.values().copied().filter(|record| record.level == u32::from(level)).collect();
        records.sort_by_key(|record| (record.face, record.x, record.y));
        records
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }
}

pub struct LayerAllocator {
    capacity: usize,
    next: u32,
    free: Vec<u32>,
    layers: HashMap<NodeKey, u32>,
}

impl LayerAllocator {
    pub fn new(capacity: usize) -> Self {
        Self { capacity, next: 0, free: Vec::new(), layers: HashMap::new() }
    }

    pub fn allocate(&mut self, key: NodeKey) -> Option<u32> {
        if let Some(&layer) = self.layers.get(&key) {
            return Some(layer);
        }
        let layer = match self.free.pop() {
            Some(layer) => layer,
            None if (self.next as usize) < self.capacity => {
                self.next += 1;
                self.next - 1
            }
            None => return None,
        };
        self.layers.insert(key, layer);
        Some(layer)
    }

    pub fn release(&mut self, key: NodeKey) -> Option<u32> {
        let layer = self.layers.remove(&key)?;
        self.free.push(layer);
        Some(layer)
    }

    pub fn layer(&self, key: NodeKey) -> Option<u32> {
        self.layers.get(&key).copied()
    }

    pub fn resident(&self) -> usize {
        self.layers.len()
    }
}

pub fn pack_layer(heights: &[f64]) -> Vec<f32> {
    assert_eq!(heights.len(), LAYER_TEXELS, "a layer holds one height per probe");
    heights.iter().map(|&height| height as f32).collect()
}

pub fn instance(key: NodeKey, origin_local: [f32; 3], layer: u32) -> InstanceRecord {
    InstanceRecord { origin: origin_local, layer, face: u32::from(key.face), level: u32::from(key.level), x: key.x, y: key.y }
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

    #[test]
    fn culling_keeps_only_the_records_in_view_and_renumbers_their_levels() {
        let planes = frustum_planes(Mat4::perspective_rh(1.0, 1.0, 0.1, 100_000.0));
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 0, level: 13, x: 0, y: 0 }, [0.0, 0.0, -5_000.0], 0);
        table.insert(NodeKey { face: 0, level: 13, x: 1, y: 0 }, [0.0, 0.0, 10_000.0], 1);
        table.insert(NodeKey { face: 0, level: 12, x: 0, y: 0 }, [0.0, 0.0, -20_000.0], 2);
        let packed = table.packed();
        let (bytes, levels) = cull_packed(&packed.bytes, &packed.levels, &planes);
        assert_eq!(bytes.len(), 2 * INSTANCE_BYTES, "the record behind the camera is culled");
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[0].1, 0..1);
        assert_eq!(levels[1].1, 1..2);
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
        let module = naga::front::wgsl::parse_str(include_str!("../../assets/shaders/planet/atlas_instanced.wgsl")).expect("the instanced atlas shader parses");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .expect("the instanced atlas shader validates");
        for (name, stage) in [("vertex", naga::ShaderStage::Vertex), ("shadow_vertex", naga::ShaderStage::Vertex), ("shadow_vertex_clamped", naga::ShaderStage::Vertex), ("shadow_fragment", naga::ShaderStage::Fragment)] {
            assert!(module.entry_points.iter().any(|entry| entry.name == name && entry.stage == stage), "{name}");
        }
        assert_eq!(vertex_output_locations(&module, "vertex"), vec![0, 1, 2, 3, 6], "world position, world normal, uv, uv_b and the instance index, as the terrain fragment reads them");
        assert_eq!(vertex_output_locations(&module, "shadow_vertex"), vec![0]);
        let bindings: Vec<(u32, u32)> = module.global_variables.iter().filter_map(|(_, global)| global.binding.as_ref().map(|binding| (binding.group, binding.binding))).collect();
        assert_eq!(bindings, vec![(0, 0), (2, super::super::atlas_render::RECORDS_BINDING), (2, super::super::atlas_render::ROWS_BINDING)]);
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
    fn packed_instances_run_level_by_level_and_follow_a_rebase() {
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 0, level: 13, x: 1, y: 1 }, [1.0, 2.0, 3.0], 5);
        table.insert(NodeKey { face: 0, level: 12, x: 3, y: 1 }, [0.0; 3], 4);
        table.insert(NodeKey { face: 2, level: 12, x: 0, y: 9 }, [2.0; 3], 6);
        let packed = table.packed();
        assert_eq!(packed.bytes.len(), 3 * INSTANCE_BYTES);
        assert_eq!(packed.levels, vec![(12, 0..2), (13, 2..3)]);
        assert_eq!(&packed.bytes[2 * INSTANCE_BYTES..3 * INSTANCE_BYTES], table.bytes(13).as_slice());
        let before = table.generation();
        table.shift(Vec3::new(1.0, 0.5, -1.0));
        assert!(table.generation() > before);
        assert_eq!(table.level(13)[0].origin, [0.0, 1.5, 4.0]);
        assert!(table.remove(NodeKey { face: 9, level: 1, x: 0, y: 0 }).is_none());
    }

    #[test]
    fn instance_bytes_are_the_thirty_two_byte_records_in_order() {
        let mut table = InstanceTable::default();
        table.insert(NodeKey { face: 1, level: 12, x: 7, y: 2 }, [1.5, -2.0, 3.25], 9);
        let bytes = table.bytes(12);
        assert_eq!(bytes.len(), INSTANCE_BYTES);
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1.5);
        assert_eq!(f32::from_le_bytes(bytes[8..12].try_into().unwrap()), 3.25);
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 9, "layer");
        assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 1, "face");
        assert_eq!(u32::from_le_bytes(bytes[20..24].try_into().unwrap()), 12, "level");
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 7, "x");
        assert_eq!(u32::from_le_bytes(bytes[28..32].try_into().unwrap()), 2, "y");
        assert!(table.bytes(13).is_empty());
    }

    #[test]
    fn dirty_rows_are_reported_once_until_taken() {
        let mut atlas = HeightAtlas::default();
        atlas.mark_dirty(4);
        atlas.mark_dirty(4);
        atlas.mark_dirty(9);
        assert_eq!(atlas.take_dirty(), vec![4, 9]);
        assert!(atlas.take_dirty().is_empty());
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
        assert_eq!((level12[0].face, level12[0].x), (0, 3), "records sort by face then grid position");
        assert_eq!(table.level(13).len(), 1);
        assert!(table.remove(NodeKey { face: 0, level: 13, x: 1, y: 1 }).is_some());
        assert!(table.level(13).is_empty());
        assert_eq!(table.len(), 2);
    }

    fn key(x: u32) -> NodeKey {
        NodeKey { face: 2, level: 5, x, y: 7 }
    }

    #[test]
    fn allocator_hands_out_distinct_layers_and_reuses_released_ones() {
        let mut layers = LayerAllocator::new(3);
        let a = layers.allocate(key(1)).unwrap();
        let b = layers.allocate(key(2)).unwrap();
        assert_ne!(a, b);
        assert_eq!(layers.allocate(key(1)), Some(a), "a resident key keeps its layer");
        assert_eq!(layers.release(key(1)), Some(a));
        assert_eq!(layers.layer(key(1)), None);
        let c = layers.allocate(key(3)).unwrap();
        assert_eq!(c, a, "the released layer is reused before a new one is taken");
        assert_eq!(layers.resident(), 2);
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
    fn layer_packs_one_f32_per_probe_and_round_trips_the_heights() {
        let heights: Vec<f64> = (0..LAYER_TEXELS).map(|n| n as f64 * 0.25 - 3.0).collect();
        let packed = pack_layer(&heights);
        assert_eq!(packed.len(), PROBES);
        for (want, got) in heights.iter().zip(&packed) {
            assert!((want - f64::from(*got)).abs() < 1e-5);
        }
    }

    #[test]
    fn instance_record_is_thirty_two_bytes_and_carries_the_key() {
        assert_eq!(std::mem::size_of::<InstanceRecord>(), INSTANCE_BYTES);
        let record = instance(key(11), [1.0, 2.0, 3.0], 4);
        assert_eq!(record, InstanceRecord { origin: [1.0, 2.0, 3.0], layer: 4, face: 2, level: 5, x: 11, y: 7 });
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
}
