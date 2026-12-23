use super::bands::sway_tables;
use super::buffers::{DRAW_ARGS_BYTES, GRASS_PARAMS_BYTES, Packer, ROCK_PARAMS_BYTES, STATS_BYTES, TREE_PARAMS_BYTES, VegBounds, VegGpu, VegGpuConfig, VegKind};
use super::store::OrderChunk;
use super::draw::VegCamera;
use super::reach::{VegReach, reach_slots};
use super::store::VegFrame;
use crate::planet_sky::air::{self, AirBuffer};
use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::render_resource::{
    BindGroup, BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType, Buffer, BufferBindingType, BufferDescriptor, BufferUsages, CachedComputePipelineId,
    ComputePass, ComputePassDescriptor, ComputePipeline, ComputePipelineDescriptor, MapMode, PipelineCache, ShaderStages,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue};
use bevy::render::view::ExtractedView;
use bevy::shader::Shader;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const CULL_SHADER: Handle<Shader> = uuid_handle!("6d1c4a52-0b7e-4f3a-9a58-2e8f61c7d3b4");
pub const CULL_SHADER_PATH: &str = "shaders/planet/cull_vegetation.wgsl";
pub const CULL_STATS_SHADER: Handle<Shader> = uuid_handle!("9e2b7c41-3d58-4a06-b1f7-6c0d8e5a2f93");
pub const CULL_STATS_SHADER_PATH: &str = "shaders/planet/cull_vegetation_stats.wgsl";
pub const CULL_SOURCE: &str = include_str!("../../../../../assets/shaders/planet/cull_vegetation.wgsl");
const STATS_OPEN: &str = "#ifdef VEG_STATS";
const STATS_CLOSE: &str = "#endif";

const AIR_BINDING: u32 = 28;

pub fn cull_source(stats: bool) -> String {
    without_stats(&air::variant(CULL_SOURCE, false), stats)
}

pub fn living_cull_source(stats: bool, config: &VegGpuConfig) -> String {
    [air::source(0, AIR_BINDING), sway_tables(config), without_stats(&air::variant(CULL_SOURCE, true), stats)].concat()
}

fn without_stats(source: &str, stats: bool) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        match line.trim() {
            STATS_OPEN => inside = true,
            STATS_CLOSE if inside => inside = false,
            _ if inside && !stats => {}
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}
pub const WORKGROUP_SIZE: u32 = 64;

const STAGING_IDLE: u8 = 0;
const STAGING_COPIED: u8 = 1;
const STAGING_MAPPING: u8 = 2;

const TREE_ENTRIES: [&str; 4] = ["reset_tree_draws", "cull_trees_ordered", "cull_trees", "finish_tree_draws"];
const ROCK_ENTRIES: [&str; 4] = ["reset_rock_draws", "cull_rocks_ordered", "cull_rocks", "finish_rock_draws"];
pub const ORDER_RESORT_M: f32 = 8.0;
const ORDER_RESORT_SHARE: f32 = 0.05;
const GRASS_ENTRIES: [&str; 4] = ["reset_grass_draws", "select_grass_chunks", "cull_grass", "finish_grass_draws"];
const GRASS_INDIRECT_ENTRY: &str = "cull_grass";
const GRASS_INDIRECT_GROUP: usize = 3;
const CULL_ENTRIES: [&[&str]; 3] = [&TREE_ENTRIES, &ROCK_ENTRIES, &GRASS_ENTRIES];


#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeCullSettings {
    pub ring_enter_m: f32,
    pub ring_drop_m: f32,
    pub render_distance_m: f32,
    pub falloff_near_m: f32,
    pub falloff_floor: f32,
    pub hysteresis: f32,
    pub d1_m: f32,
    pub d2_m: f32,
    pub mesh_far_m: f32,
    pub mesh_reentry_m: f32,
    pub impostor_start_m: f32,
    pub shadow_distance_m: f32,
}

pub const TREE_LOD_BYTES: u64 = 16;
pub const TREE_LOD_PIXEL_EDGE: f32 = 3.0;

impl TreeCullSettings {
    pub fn geo_lod(&self) -> [f32; 4] {
        [self.d2_m, self.mesh_far_m, self.impostor_start_m, self.mesh_reentry_m]
    }

    pub fn with_lod(&self, lod: [f32; 4]) -> Self {
        Self { d2_m: lod[0], mesh_far_m: lod[1], impostor_start_m: lod[2], mesh_reentry_m: lod[3], ..*self }
    }

    pub fn for_geo(&self, lod: &[[f32; 4]], geo: usize) -> Self {
        lod.get(geo).map_or(*self, |lod| self.with_lod(*lod))
    }

    pub fn reference(render_distance_m: f32) -> Self {
        let hysteresis = 0.12;
        let d1_m = (0.045 * render_distance_m).min(14.0);
        let d2_m = (0.11 * render_distance_m).min(35.0);
        let d3_m = render_distance_m.min((d2_m + 12.0).max(0.13 * render_distance_m));
        let cutoff_m = 0.92 * d3_m;
        Self {
            ring_enter_m: render_distance_m + 40.0,
            ring_drop_m: render_distance_m + 104.0,
            render_distance_m,
            falloff_near_m: 96.0,
            falloff_floor: 0.15,
            hysteresis,
            d1_m,
            d2_m,
            mesh_far_m: (d2_m * (1.0 + hysteresis)).max(cutoff_m + 3.0),
            mesh_reentry_m: cutoff_m + 0.5,
            impostor_start_m: cutoff_m - 3.0,
            shadow_distance_m: 35.0,
        }
    }
}

pub fn tree_lod_table(settings: &TreeCullSettings, edges: &[[f32; 3]], pixels_per_metre_at_one_metre: f32, pixel_edge: f32) -> Vec<[f32; 4]> {
    edges
        .iter()
        .map(|edge| {
            if pixel_edge <= 0.0 || pixels_per_metre_at_one_metre <= 0.0 {
                return settings.geo_lod();
            }
            let h = settings.hysteresis;
            let below_pixel_edge = |edge_m: f32| edge_m * pixels_per_metre_at_one_metre / pixel_edge;
            let d2_floor = (settings.d1_m * (1.0 + h) / (1.0 - h) + 1.0).min(settings.d2_m);
            let d2 = below_pixel_edge(edge[1]).min(settings.d2_m).max(d2_floor);
            let far_floor = (d2 * (1.0 + h) + 4.0).min(settings.mesh_far_m);
            let far = below_pixel_edge(edge[2]).min(settings.mesh_far_m).max(far_floor);
            let shift = settings.mesh_far_m - far;
            [d2, far, settings.impostor_start_m - shift, settings.mesh_reentry_m - shift]
        })
        .collect()
}

pub fn pixels_per_metre_at_one_metre(view: &ExtractedView) -> f32 {
    let perspective = view.clip_from_view.w_axis.w == 0.0;
    if perspective { view.viewport.w as f32 * 0.5 * view.clip_from_view.y_axis.y } else { 0.0 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RockCullSettings {
    pub ring_enter_m: f32,
    pub ring_drop_m: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrassCullSettings {
    pub full_radius_m: f32,
    pub fade_m: f32,
    pub edge_cap_m: f32,
    pub near_m: f32,
    pub width_min: f32,
    pub width_span: f32,
    pub height_scale: f32,
}

#[derive(Resource, ExtractResource, Clone, Copy, Debug, PartialEq)]
#[extract_app(RenderApp)]
pub struct VegCullSettings {
    pub tree: TreeCullSettings,
    pub rock: RockCullSettings,
    pub grass: GrassCullSettings,
    pub reach: bool,
    pub order: bool,
    pub tree_lod_px: f32,
}

impl Default for VegCullSettings {
    fn default() -> Self {
        Self {
            tree: TreeCullSettings::reference(640.0),
            rock: RockCullSettings { ring_enter_m: 360.0, ring_drop_m: 424.0 },
            grass: GrassCullSettings { full_radius_m: 16.0, fade_m: 5.0, edge_cap_m: 80.0, near_m: 8.0, width_min: 2.268, width_span: 1.176, height_scale: 0.75 },
            reach: true,
            order: true,
            tree_lod_px: TREE_LOD_PIXEL_EDGE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CullView {
    pub planes: [Vec4; 6],
    pub eye: Vec3,
}

pub fn frustum_planes(clip_from_world: Mat4) -> [Vec4; 6] {
    let (r0, r1, r2, r3) = (clip_from_world.row(0), clip_from_world.row(1), clip_from_world.row(2), clip_from_world.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2].map(|plane| {
        let length = plane.truncate().length();
        if length > 0.0 { plane / length } else { plane }
    })
}

impl CullView {
    pub fn new(eye: Vec3, clip_from_world: Mat4) -> Self {
        Self { planes: frustum_planes(clip_from_world).map(|plane| plane + Vec4::W * plane.truncate().dot(eye)), eye }
    }

    pub fn from_extracted(view: &ExtractedView) -> Self {
        let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
        Self::new(view.world_from_view.translation(), clip_from_world)
    }

    fn write(&self, out: &mut Vec<u8>, instance_count: u32) {
        let mut packer = Packer(out);
        self.planes.iter().for_each(|plane| {
            packer.f32s(&plane.to_array());
        });
        packer.f32s(&self.eye.to_array()).u32s(&[instance_count]);
    }
}

pub fn tree_params_bytes(view: &CullView, settings: &TreeCullSettings, config: &VegGpuConfig, instance_count: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(TREE_PARAMS_BYTES as usize);
    view.write(&mut bytes, instance_count);
    Packer(&mut bytes).u32s(&[config.tree_species, config.tree_geo_count(), config.slot_count(VegKind::Tree), config.impostor_slot()]).f32s(&[
        settings.ring_enter_m,
        settings.ring_drop_m,
        settings.render_distance_m,
        settings.falloff_near_m,
        settings.falloff_floor,
        settings.hysteresis,
        settings.d1_m,
        settings.d2_m,
        settings.mesh_far_m,
        settings.mesh_reentry_m,
        settings.impostor_start_m,
        settings.shadow_distance_m,
    ]);
    bytes
}

pub fn rock_params_bytes(view: &CullView, settings: &RockCullSettings, config: &VegGpuConfig, instance_count: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(ROCK_PARAMS_BYTES as usize);
    view.write(&mut bytes, instance_count);
    Packer(&mut bytes).u32s(&[config.slot_count(VegKind::Rock), config.rock_slot_capacity]).f32s(&[settings.ring_enter_m, settings.ring_drop_m]);
    bytes
}

pub fn grass_params_bytes(view: &CullView, settings: &GrassCullSettings, config: &VegGpuConfig, instance_count: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(GRASS_PARAMS_BYTES as usize);
    view.write(&mut bytes, instance_count);
    Packer(&mut bytes)
        .f32s(&[settings.full_radius_m, settings.fade_m, settings.edge_cap_m, settings.near_m])
        .u32s(&[config.grass_slot_capacity])
        .f32s(&[settings.width_min, settings.width_span, settings.height_scale])
        .u32s(&[config.chunk_slots[VegKind::Grass.index()], 0, 0, 0]);
    bytes
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CullStats {
    pub overflow: u32,
    pub tree_mesh: u32,
    pub tree_impostor: u32,
    pub tree_shadow: u32,
    pub tree_resident: u32,
    pub tree_thinned: u32,
    pub tree_frustum_culled: u32,
    pub rock_visible: u32,
    pub grass_near: u32,
    pub grass_mid: u32,
}

impl CullStats {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let word = |index: usize| u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap());
        Self {
            overflow: word(0),
            tree_mesh: word(1),
            tree_impostor: word(2),
            tree_shadow: word(3),
            tree_resident: word(4),
            tree_thinned: word(5),
            tree_frustum_culled: word(6),
            rock_visible: word(7),
            grass_near: word(8),
            grass_mid: word(9),
        }
    }
}

#[derive(Resource, Clone, Default)]
pub struct VegWitness {
    pub dispatches: Arc<AtomicU32>,
    pub draws: Arc<AtomicU32>,
    pub entries: [Arc<AtomicU32>; 3],
    pub nonempty: [Arc<AtomicU32>; 3],
    pub slot_instances: [Arc<AtomicU32>; 3],
    pub slot_triangles: [Arc<AtomicU64>; 3],
    pub stats: Arc<Mutex<Option<CullStats>>>,
    pub view: Arc<Mutex<Option<CullView>>>,
    pub readback: Arc<AtomicBool>,
    pub draws_readback: Arc<AtomicBool>,
    pub frame_seq: Arc<AtomicU64>,
    pub issued: Arc<Mutex<std::collections::VecDeque<(u64, Vec<(usize, u32)>)>>>,
}

#[cfg(test)]
impl VegWitness {
    pub fn dispatches(&self) -> u32 {
        self.dispatches.load(Ordering::SeqCst)
    }

    pub fn draws(&self) -> u32 {
        self.draws.load(Ordering::SeqCst)
    }

    pub fn latest_stats(&self) -> Option<CullStats> {
        *self.stats.lock().unwrap()
    }

    pub fn latest_view(&self) -> Option<CullView> {
        *self.view.lock().unwrap()
    }
}

#[derive(Resource)]
pub struct StatsStaging {
    buffer: Buffer,
    phase: Arc<AtomicU8>,
}

#[derive(Resource)]
pub struct DrawsStaging {
    buffers: [Buffer; 3],
    sizes: [u64; 3],
    phase: Arc<AtomicU8>,
    copied: Arc<AtomicU64>,
}

pub fn issued_triangles(bytes: &[u8], slots: &[u32]) -> u64 {
    let stride = DRAW_ARGS_BYTES as usize;
    slots
        .iter()
        .map(|&slot| match bytes.get(slot as usize * stride..slot as usize * stride + stride) {
            Some(args) => {
                let index_count = u32::from_le_bytes(args[0..4].try_into().unwrap());
                let instance_count = u32::from_le_bytes(args[4..8].try_into().unwrap());
                u64::from(index_count / 3) * u64::from(instance_count)
            }
            None => 0,
        })
        .sum()
}

pub fn draws_summary(bytes: &[u8]) -> (u32, u32, u64) {
    let mut nonempty = 0;
    let mut instances = 0;
    let mut triangles = 0u64;
    for args in bytes.chunks_exact(DRAW_ARGS_BYTES as usize) {
        let index_count = u32::from_le_bytes(args[0..4].try_into().unwrap());
        let instance_count = u32::from_le_bytes(args[4..8].try_into().unwrap());
        if index_count > 0 && instance_count > 0 {
            nonempty += 1;
        }
        instances += instance_count;
        triangles += u64::from(index_count / 3) * u64::from(instance_count);
    }
    (nonempty, instances, triangles)
}

#[derive(Resource)]
pub struct VegCullPipelines {
    pub ids: [Vec<[CachedComputePipelineId; 2]>; 3],
    pub groups: [BindGroup; 4],
}

#[derive(Clone, Copy)]
enum Binding {
    Uniform,
    ReadOnly,
    ReadWrite,
}

fn layout_entry(binding: u32, kind: Binding) -> BindGroupLayoutEntry {
    let ty = match kind {
        Binding::Uniform => BufferBindingType::Uniform,
        Binding::ReadOnly => BufferBindingType::Storage { read_only: true },
        Binding::ReadWrite => BufferBindingType::Storage { read_only: false },
    };
    BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None }
}

pub fn init_cull(mut commands: Commands, device: Res<RenderDevice>, cache: Res<PipelineCache>, config: Res<VegGpuConfig>, air: Option<Res<AirBuffer>>) {
    let gpu = VegGpu::new(&device, &config);
    let felt = air.as_deref().filter(|_| config.living).map(|air| (AIR_BINDING, Binding::Uniform, &air.0));
    let mut tree: Vec<(u32, Binding, &Buffer)> = vec![
        (9, Binding::ReadOnly, &gpu.order[0]),
        (18, Binding::ReadOnly, &gpu.tree_lod),
        (0, Binding::Uniform, &gpu.cull_params[0]),
        (1, Binding::ReadOnly, &gpu.instances[0]),
        (2, Binding::ReadOnly, &gpu.chunks[0]),
        (3, Binding::ReadOnly, &gpu.tree_bounds),
        (4, Binding::ReadWrite, &gpu.tree_state),
        (5, Binding::ReadOnly, &gpu.tree_slot_layout),
        (6, Binding::ReadWrite, &gpu.draws[0]),
        (7, Binding::ReadWrite, &gpu.visible[0]),
        (8, Binding::ReadWrite, &gpu.stats),
    ];
    let mut rock: Vec<(u32, Binding, &Buffer)> = vec![
        (16, Binding::ReadOnly, &gpu.order[1]),
        (2, Binding::ReadOnly, &gpu.chunks[1]),
        (8, Binding::ReadWrite, &gpu.stats),
        (10, Binding::Uniform, &gpu.cull_params[1]),
        (11, Binding::ReadOnly, &gpu.instances[1]),
        (12, Binding::ReadWrite, &gpu.rock_state),
        (13, Binding::ReadOnly, &gpu.rock_bounds),
        (14, Binding::ReadWrite, &gpu.draws[1]),
        (15, Binding::ReadWrite, &gpu.visible[1]),
    ];
    let grass: [(u32, Binding, &Buffer); 10] = [
        (2, Binding::ReadOnly, &gpu.chunks[2]),
        (8, Binding::ReadWrite, &gpu.stats),
        (20, Binding::Uniform, &gpu.cull_params[2]),
        (21, Binding::ReadOnly, &gpu.instances[2]),
        (22, Binding::ReadWrite, &gpu.draws[2]),
        (23, Binding::ReadWrite, &gpu.visible[2]),
        (24, Binding::ReadOnly, &gpu.ranges[2]),
        (25, Binding::ReadWrite, &gpu.grass_chunk_list),
        (26, Binding::ReadWrite, &gpu.grass_dispatch),
        (27, Binding::ReadOnly, &gpu.order[2]),
    ];
    tree.extend(felt);
    rock.extend(felt);
    let specs: [&[(u32, Binding, &Buffer)]; 4] = [&tree, &rock, &grass, &grass[..8]];
    let layouts = specs.map(|spec| {
        let entries: Vec<_> = spec.iter().map(|(binding, kind, _)| layout_entry(*binding, *kind)).collect();
        BindGroupLayoutDescriptor::new("veg_cull_layout", &entries)
    });
    let groups = std::array::from_fn(|index| {
        let entries: Vec<_> = specs[index].iter().map(|(binding, _, buffer)| BindGroupEntry { binding: *binding, resource: buffer.as_entire_binding() }).collect();
        device.create_bind_group("veg_cull_group", &cache.get_bind_group_layout(&layouts[index]), &entries)
    });
    let ids = std::array::from_fn(|kind| {
        let entries = if config.kinds().contains(&VegKind::ALL[kind]) { CULL_ENTRIES[kind] } else { &[] };
        entries
            .iter()
            .map(|entry| {
                [false, true].map(|stats| {
                    cache.queue_compute_pipeline(ComputePipelineDescriptor {
                        label: Some((*entry).into()),
                        layout: vec![layouts[if *entry == GRASS_INDIRECT_ENTRY { GRASS_INDIRECT_GROUP } else { kind }].clone()],
                        shader: if stats { CULL_STATS_SHADER } else { CULL_SHADER },
                        entry_point: Some((*entry).into()),
                        ..default()
                    })
                })
            })
            .collect()
    });
    let staging = device.create_buffer(&BufferDescriptor { label: Some("veg_stats_staging"), size: STATS_BYTES, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
    commands.insert_resource(StatsStaging { buffer: staging, phase: Arc::new(AtomicU8::new(STAGING_IDLE)) });
    let sizes = VegKind::ALL.map(|kind| u64::from(config.slot_count(kind)) * DRAW_ARGS_BYTES);
    let buffers = VegKind::ALL.map(|kind| device.create_buffer(&BufferDescriptor { label: Some("veg_draws_staging"), size: sizes[kind.index()], usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false }));
    commands.insert_resource(DrawsStaging { buffers, sizes, phase: Arc::new(AtomicU8::new(STAGING_IDLE)), copied: Arc::new(AtomicU64::new(0)) });
    commands.insert_resource(VegCullPipelines { ids, groups });
    commands.insert_resource(gpu);
}

#[allow(clippy::too_many_arguments)]
pub fn prepare_cull(
    views: Query<&ExtractedView, With<VegCamera>>,
    settings: Option<Res<VegCullSettings>>,
    gpu: Option<ResMut<VegGpu>>,
    config: Res<VegGpuConfig>,
    witness: Res<VegWitness>,
    queue: Res<RenderQueue>,
    frame: Option<Res<VegFrame>>,
    bounds: Option<Res<VegBounds>>,
    mut reach: ResMut<VegReach>,
) {
    let (Some(mut gpu), Some(view)) = (gpu, views.iter().next()) else {
        reach.slots = None;
        return;
    };
    let settings = settings.map(|settings| *settings).unwrap_or_default();
    let scale = pixels_per_metre_at_one_metre(view);
    let view = CullView::from_extracted(view);
    let geo_count = config.tree_geo_count() as usize;
    let edges = bounds.as_deref().map_or(&[][..], |bounds| bounds.tree_tier_edges.as_slice());
    let lod = if !config.inland {
        Vec::new()
    } else if edges.len() == geo_count { tree_lod_table(&settings.tree, edges, scale, settings.tree_lod_px) } else { vec![settings.tree.geo_lod(); geo_count] };
    if lod != gpu.tree_lod_table {
        let mut bytes = Vec::with_capacity(lod.len() * TREE_LOD_BYTES as usize);
        lod.iter().for_each(|entry| {
            Packer(&mut bytes).f32s(entry);
        });
        queue.write_buffer(&gpu.tree_lod, 0, &bytes);
        gpu.tree_lod_table = lod.clone();
    }
    let extents = frame.as_deref().and_then(|frame| frame.extents.as_ref()).filter(|_| settings.reach);
    reach.slots = extents.map(|extents| reach_slots(&config, &settings, &view, bounds.as_deref().unwrap_or(&VegBounds::default()), extents, &lod));
    let orders = frame.as_deref().and_then(|frame| frame.order.clone()).filter(|_| settings.order);
    let gpu_state = &mut *gpu;
    for &kind in config.kinds() {
        let index = kind.index();
        let source = orders.as_ref().map(|orders| orders[index].clone());
        let state = &mut gpu_state.order_state[index];
        let same_source = match (&state.source, &source) {
            (Some(previous), Some(next)) => Arc::ptr_eq(previous, next),
            (None, None) => true,
            _ => false,
        };
        if state.encoded && same_source && state.eye.distance(view.eye) < state.resort_m {
            continue;
        }
        let permutation = (kind == VegKind::Grass).then(|| config.chunk_slots[index] as usize);
        let (bytes, total) = source.as_deref().map_or_else(|| (vec![0; 8], 0), |chunks| encode_order(chunks, view.eye, permutation));
        state.resort_m = source.as_deref().map_or(ORDER_RESORT_M, |chunks| resort_distance(chunks, view.eye));
        (state.source, state.eye, state.encoded) = (source, view.eye, true);
        if bytes != state.bytes {
            queue.write_buffer(&gpu_state.order[index], 0, &bytes);
            state.bytes = bytes;
        }
        gpu_state.ordered_totals[index] = total;
    }
    let counts = gpu.instance_counts;
    for &kind in config.kinds() {
        let count = counts[kind.index()];
        let bytes = match kind {
            VegKind::Tree => tree_params_bytes(&view, &settings.tree, &config, count),
            VegKind::Rock => rock_params_bytes(&view, &settings.rock, &config, count),
            VegKind::Grass => grass_params_bytes(&view, &settings.grass, &config, count),
        };
        queue.write_buffer(&gpu.cull_params[kind.index()], 0, &bytes);
    }
    gpu.view_ready = true;
    *witness.view.lock().unwrap() = Some(view);
}

pub fn poll_draws(staging: Option<Res<DrawsStaging>>, witness: Res<VegWitness>) {
    let Some(staging) = staging else { return };
    if staging.phase.compare_exchange(STAGING_COPIED, STAGING_MAPPING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    let copied = staging.copied.load(Ordering::SeqCst);
    let remaining = Arc::new(AtomicU8::new(3));
    for kind in VegKind::ALL {
        let index = kind.index();
        let buffer = staging.buffers[index].clone();
        let (phase, remaining, nonempty, instances, triangle_counts, issued) = (staging.phase.clone(), remaining.clone(), witness.nonempty[index].clone(), witness.slot_instances[index].clone(), witness.slot_triangles[index].clone(), witness.issued.clone());
        staging.buffers[index].slice(..).map_async(MapMode::Read, move |result| {
            if result.is_ok() {
                let view = buffer.slice(..).get_mapped_range().unwrap();
                let (count, total, _) = draws_summary(&view);
                nonempty.store(count, Ordering::SeqCst);
                instances.store(total, Ordering::SeqCst);
                let slots: Option<Vec<u32>> = issued.lock().ok().and_then(|history| history.iter().find(|(frame, _)| *frame == copied).map(|(_, draws)| draws.iter().filter(|(k, _)| *k == index).map(|(_, slot)| *slot).collect()));
                if let Some(slots) = slots {
                    triangle_counts.store(issued_triangles(&view, &slots), Ordering::SeqCst);
                }
                drop(view);
                buffer.unmap();
            }
            if remaining.fetch_sub(1, Ordering::SeqCst) == 1 {
                phase.store(STAGING_IDLE, Ordering::SeqCst);
            }
        });
    }
}

pub fn poll_stats(staging: Option<Res<StatsStaging>>, witness: Res<VegWitness>) {
    let Some(staging) = staging else { return };
    if staging.phase.compare_exchange(STAGING_COPIED, STAGING_MAPPING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    let (buffer, phase, latest) = (staging.buffer.clone(), staging.phase.clone(), witness.stats.clone());
    staging.buffer.slice(..).map_async(MapMode::Read, move |result| {
        if result.is_ok() {
            let snapshot = CullStats::from_bytes(&buffer.slice(..).get_mapped_range().unwrap());
            *latest.lock().unwrap() = Some(snapshot);
            buffer.unmap();
        }
        phase.store(STAGING_IDLE, Ordering::SeqCst);
    });
}

pub fn resort_distance(chunks: &[OrderChunk], eye: Vec3) -> f32 {
    let nearest = chunks.iter().map(|chunk| chunk.centre.distance_squared(eye)).fold(f32::INFINITY, f32::min).sqrt();
    if nearest.is_finite() { ORDER_RESORT_M.max(nearest * ORDER_RESORT_SHARE) } else { ORDER_RESORT_M }
}

pub fn encode_order(chunks: &[OrderChunk], eye: Vec3, permutation: Option<usize>) -> (Vec<u8>, u32) {
    let mut keys: Vec<u64> = chunks.iter().enumerate().map(|(index, chunk)| (u64::from(chunk.centre.distance_squared(eye).to_bits()) << 32) | (u64::from(chunk.slot) << 16) | index as u64).collect();
    keys.sort_unstable();
    let sorted: Vec<&OrderChunk> = keys.iter().map(|key| &chunks[(key & 0xffff) as usize]).collect();
    let mut bytes = Vec::with_capacity((sorted.len().max(permutation.unwrap_or(0)) + 1) * 8);
    match permutation {
        Some(slots) => {
            let mut listed = vec![false; slots];
            let mut order: Vec<u32> = Vec::with_capacity(slots);
            for chunk in sorted.iter().filter(|chunk| usize::from(chunk.slot) < slots) {
                listed[usize::from(chunk.slot)] = true;
                order.push(u32::from(chunk.slot));
            }
            order.extend((0..slots as u32).filter(|slot| !listed[*slot as usize]));
            Packer(&mut bytes).u32s(&[order.len() as u32, 0]);
            order.iter().for_each(|slot| {
                Packer(&mut bytes).u32s(&[*slot, 0]);
            });
            (bytes, 0)
        }
        None => {
            let total: u32 = sorted.iter().map(|chunk| chunk.count).sum();
            Packer(&mut bytes).u32s(&[sorted.len() as u32, total]);
            let mut end = 0u32;
            sorted.iter().for_each(|chunk| {
                end += chunk.count;
                Packer(&mut bytes).u32s(&[chunk.first, end]);
            });
            (bytes, total)
        }
    }
}

fn groups_for(count: u32) -> u32 {
    count.div_ceil(WORKGROUP_SIZE)
}

pub static MERGE_CULL_INTO_PREPROCESS: AtomicBool = AtomicBool::new(cfg!(target_arch = "wasm32"));
static CULL_IN_PREPROCESS: AtomicBool = AtomicBool::new(false);

fn cull_pipelines<'a>(pipelines: &VegCullPipelines, cache: &'a PipelineCache, variant: usize) -> Option<Vec<Vec<&'a ComputePipeline>>> {
    pipelines.ids.each_ref().map(|steps| steps.iter().map(|ids| cache.get_compute_pipeline(ids[variant])).collect::<Option<Vec<_>>>()).into_iter().collect::<Option<Vec<_>>>()
}

fn record_cull(pass: &mut ComputePass, gpu: &VegGpu, pipelines: &VegCullPipelines, config: &VegGpuConfig, compute: &[Vec<&ComputePipeline>]) {
    for &kind in config.kinds() {
        let steps = &compute[kind.index()];
        let slots = groups_for(config.slot_count(kind));
        let instances = groups_for(gpu.instance_counts[kind.index()]);
        pass.set_bind_group(0, &pipelines.groups[kind.index()], &[]);
        pass.set_pipeline(steps[0]);
        pass.dispatch_workgroups(slots, 1, 1);
        if kind == VegKind::Grass {
            pass.set_pipeline(steps[1]);
            pass.dispatch_workgroups(groups_for(config.chunk_slots[kind.index()]), 1, 1);
            if instances > 0 {
                pass.set_bind_group(0, &pipelines.groups[GRASS_INDIRECT_GROUP], &[]);
                pass.set_pipeline(steps[2]);
                pass.dispatch_workgroups_indirect(&gpu.grass_dispatch, 0);
                pass.set_bind_group(0, &pipelines.groups[kind.index()], &[]);
            }
        } else {
            let ordered = groups_for(gpu.ordered_totals[kind.index()]);
            if ordered > 0 {
                pass.set_pipeline(steps[1]);
                pass.dispatch_workgroups(ordered, 1, 1);
            }
            if instances > 0 {
                pass.set_pipeline(steps[2]);
                pass.dispatch_workgroups(instances, 1, 1);
            }
        }
        pass.set_pipeline(steps[steps.len() - 1]);
        pass.dispatch_workgroups(slots, 1, 1);
    }
}

pub fn append_cull(world: &World, pass: &mut ComputePass) {
    if !CULL_IN_PREPROCESS.swap(false, Ordering::SeqCst) {
        return;
    }
    let (Some(gpu), Some(pipelines), Some(config), Some(cache), Some(witness)) = (world.get_resource::<VegGpu>(), world.get_resource::<VegCullPipelines>(), world.get_resource::<VegGpuConfig>(), world.get_resource::<PipelineCache>(), world.get_resource::<VegWitness>()) else { return };
    let Some(compute) = cull_pipelines(pipelines, cache, 0) else { return };
    witness.frame_seq.fetch_add(1, Ordering::SeqCst);
    record_cull(pass, gpu, pipelines, config, &compute);
    witness.dispatches.fetch_add(1, Ordering::SeqCst);
}

pub fn run_cull(mut ctx: RenderContext, gpu: Option<Res<VegGpu>>, pipelines: Option<Res<VegCullPipelines>>, config: Res<VegGpuConfig>, cache: Res<PipelineCache>, witness: Res<VegWitness>, staging: Option<Res<StatsStaging>>, draws_staging: Option<Res<DrawsStaging>>) {
    let (Some(gpu), Some(pipelines)) = (gpu, pipelines) else { return };
    if !gpu.view_ready {
        return;
    }
    let stats = witness.readback.load(Ordering::SeqCst);
    let draws_wanted = draws_staging.is_some() && witness.draws_readback.load(Ordering::SeqCst);
    let merged = MERGE_CULL_INTO_PREPROCESS.load(Ordering::Relaxed) && !stats && !draws_wanted && cull_pipelines(&pipelines, &cache, 0).is_some();
    CULL_IN_PREPROCESS.store(merged, Ordering::SeqCst);
    if merged {
        return;
    }
    witness.frame_seq.fetch_add(1, Ordering::SeqCst);
    let variant = usize::from(stats);
    let Some(compute) = cull_pipelines(&pipelines, &cache, variant) else { return };
    let encoder = ctx.command_encoder();
    if stats {
        encoder.clear_buffer(&gpu.stats, 0, None);
    }
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("veg_cull"), timestamp_writes: None });
        record_cull(&mut pass, &gpu, &pipelines, &config, &compute);
    }
    witness.dispatches.fetch_add(1, Ordering::SeqCst);
    if let Some(draws) = draws_staging.as_deref()
        && witness.draws_readback.load(Ordering::SeqCst)
        && draws.phase.compare_exchange(STAGING_IDLE, STAGING_COPIED, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    {
        draws.copied.store(witness.frame_seq.load(Ordering::SeqCst), Ordering::SeqCst);
        for kind in VegKind::ALL {
            encoder.copy_buffer_to_buffer(&gpu.draws[kind.index()], 0, &draws.buffers[kind.index()], 0, draws.sizes[kind.index()]);
        }
    }
    if let Some(staging) = staging
        && stats
        && staging.phase.compare_exchange(STAGING_IDLE, STAGING_COPIED, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    {
        encoder.copy_buffer_to_buffer(&gpu.stats, 0, &staging.buffer, 0, STATS_BYTES);
    }
}

#[cfg(target_arch = "wasm32")]
pub fn follow_inspector(witness: Res<VegWitness>, mut frames: Local<u32>) {
    *frames = frames.wrapping_add(1);
    if *frames % 30 != 1 {
        return;
    }
    let Some(window) = web_sys::window() else { return };
    let flag = js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str("__BEVY_INSPECTOR_ENABLED")).ok().and_then(|value| value.as_bool()).unwrap_or(false);
    let query = window.location().search().is_ok_and(|search| search.contains("inspector="));
    witness.draws_readback.store(flag || query, Ordering::SeqCst);
}
