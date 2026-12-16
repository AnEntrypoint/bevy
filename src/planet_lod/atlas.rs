use std::collections::HashMap;

use bevy::asset::{Assets, RenderAssetUsages};
use bevy::image::Image;
use bevy::prelude::{Handle, Resource};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::patch::{corner_index, patch_indices, CORNER_COUNT, PROBES, SIDE};
use super::quadtree::NodeKey;

pub const ATLAS_LEVEL: u8 = 11;
pub const ATLAS_LAYERS: usize = 2048;

#[derive(Resource, Clone, Copy, Default)]
pub struct AtlasEnabled(pub bool);

#[derive(Resource)]
pub struct HeightAtlas {
    pub handle: Handle<Image>,
    pub layers: LayerAllocator,
    dirty: Vec<u32>,
}

impl HeightAtlas {
    pub fn new(handle: Handle<Image>) -> Self {
        Self { handle, layers: LayerAllocator::new(ATLAS_LAYERS), dirty: Vec::new() }
    }

    pub fn mark_dirty(&mut self, layer: u32) {
        if !self.dirty.contains(&layer) {
            self.dirty.push(layer);
        }
    }

    pub fn take_dirty(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.dirty)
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

pub fn corner_heights(per_vertex: &[f32]) -> Vec<f32> {
    let mut corners = vec![0.0; CORNER_COUNT];
    for (vertex, &height) in per_vertex.iter().enumerate() {
        corners[corner_index(vertex % SIDE, vertex / SIDE)] = height;
    }
    corners
}

pub fn write_layer(image: &mut Image, layer: u32, corners: &[f32]) {
    let Some(data) = image.data.as_mut() else { return };
    let base = layer as usize * LAYER_TEXELS * 4;
    for (texel, &height) in corners.iter().enumerate() {
        data[base + texel * 4..base + texel * 4 + 4].copy_from_slice(&height.to_le_bytes());
    }
}

pub fn place(atlas: &mut HeightAtlas, images: &mut Assets<Image>, key: NodeKey, per_vertex: &[f32]) -> f32 {
    let Some(layer) = atlas.layers.allocate(key) else { return -1.0 };
    if let Some(mut image) = images.get_mut(&atlas.handle) {
        write_layer(&mut image, layer, &corner_heights(per_vertex));
        atlas.mark_dirty(layer);
    }
    layer as f32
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
    }

    pub fn remove(&mut self, key: NodeKey) -> Option<InstanceRecord> {
        self.records.remove(&key)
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

    #[test]
    fn the_instanced_atlas_shader_parses_and_validates() {
        let module = naga::front::wgsl::parse_str(include_str!("../../assets/shaders/planet/atlas_instanced.wgsl")).expect("the instanced atlas shader parses");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .expect("the instanced atlas shader validates");
        assert!(module.entry_points.iter().any(|entry| entry.name == "vertex"));
        assert!(module.entry_points.iter().any(|entry| entry.name == "fragment"));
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
        let mut atlas = HeightAtlas::new(Handle::default());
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

    #[test]
    fn corner_heights_pick_each_corner_from_its_vertices() {
        let per_vertex: Vec<f32> = (0..SIDE * SIDE).map(|v| corner_index(v % SIDE, v / SIDE) as f32).collect();
        let corners = corner_heights(&per_vertex);
        assert_eq!(corners.len(), CORNER_COUNT);
        for (corner, height) in corners.iter().enumerate() {
            assert_eq!(*height as usize, corner);
        }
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
