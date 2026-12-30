use super::body::CHAR_WORDS;
use super::cut::Look;
use super::debris::{FLECK_BYTES, FLECKS_MAX, solid_flecks};
use super::fire_gpu::FireFrame;
use super::marks::{MARK_BYTES, MARK_VERTICES, MARKS_MAX};
use crate::planet_sky::air::{self, AirBuffer};
use crate::planet_veg::gpu::bands::shore_tables;
use crate::planet_veg::gpu::buffers::{VegGpu, VegGpuConfig};
use crate::planet_veg::gpu::draw::{VegCamera, VegDrawSet, VegMaterialGroups};
use crate::planet_veg::living::{ROCK_LEAN, living_source, plain_source};
use bevy::asset::{AssetId, uuid_handle};
use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, OpaquePassAppends};
use bevy::mesh::{MeshVertexBufferLayoutRef, VertexBufferLayout};
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::TrackedRenderPass;
use bevy::render::render_resource::{
    BindGroup, BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState, Buffer, BufferBindingType, BufferDescriptor, BufferUsages, CachedRenderPipelineId, ColorTargetState, ColorWrites,
    CompareFunction, DepthBiasState, DepthStencilState, Face, FragmentState, MultisampleState, PipelineCache, PrimitiveState, RenderPipelineDescriptor, ShaderStages, StencilState, TextureFormat, VertexFormat, VertexState, VertexStepMode,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::view::{ExtractedView, Msaa};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::Shader;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub const PIECE_BYTES: usize = 23 * 16;
const CLOCK_BYTES: u64 = 16;
const FLECK_VERTICES: u32 = 36;
const APPEND_ORDER: u8 = 2;
const TREE_SHADER: Handle<Shader> = uuid_handle!("5b1f9c62-0a7e-4d13-9f48-2c6e71d3a805");
const ROCK_SHADER: Handle<Shader> = uuid_handle!("8e34d7a1-6b52-4c9f-b0e7-91a5f3c2d846");
const SHORE_SHADER: Handle<Shader> = uuid_handle!("a4f7e1c3-58d2-4b06-93ea-c4d10b7f6e29");
const GROUND_SHADER: Handle<Shader> = uuid_handle!("61c8f0d4-7b3e-4a92-a5d7-3e80b94c1f26");
const FLECK_SHADER: Handle<Shader> = uuid_handle!("d2076e9b-35c8-47fa-8b16-7f0c94e1a3d5");
const TREE_PATH: &str = "planet_matter_view/matter_tree.wgsl";
const ROCK_PATH: &str = "planet_matter_view/matter_rock.wgsl";
const SHORE_PATH: &str = "planet_matter_view/matter_shore.wgsl";
const FLECK_PATH: &str = "planet_matter_view/matter_flecks.wgsl";
const GROUND_PATH: &str = "planet_matter_view/matter_ground.wgsl";
pub(super) const KEYS: &str =
    "planet_matter_view/matter_tree.wgsl\t\nplanet_matter_view/matter_rock.wgsl\t\nplanet_matter_view/matter_flecks.wgsl\t\nplanet_matter_view/matter_ground.wgsl\t\nplanet_matter_view/matter_shore.wgsl\t\n";
const TREE_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_tree_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_tree_material.wgsl"),
    include_str!("matter_light.wgsl"),
    include_str!("matter_piece.wgsl"),
    include_str!("matter_tree.wgsl"),
);
const ROCK_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_rock.wgsl"),
    include_str!("matter_light.wgsl"),
    include_str!("matter_piece.wgsl"),
    include_str!("matter_rock.wgsl"),
);
const SHORE_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_rock.wgsl"),
    include_str!("matter_light.wgsl"),
    include_str!("matter_piece.wgsl"),
    include_str!("matter_shore.wgsl"),
);
const SHORE_SURFACE: &str = include_str!("../../../../assets/shaders/planet/vegetation_shore.wgsl");
const FLECK_SOURCE: &str = concat!(include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl"), include_str!("matter_light.wgsl"), include_str!("matter_flecks.wgsl"));
const GROUND_SOURCE: &str = concat!(include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl"), include_str!("matter_light.wgsl"), include_str!("matter_ground.wgsl"));

pub(super) fn sources(living: bool) -> Vec<(Handle<Shader>, String, &'static str)> {
    let plants = [(TREE_SHADER, TREE_SOURCE, TREE_PATH), (ROCK_SHADER, ROCK_SOURCE, ROCK_PATH), (FLECK_SHADER, FLECK_SOURCE, FLECK_PATH), (GROUND_SHADER, GROUND_SOURCE, GROUND_PATH)]
        .map(|(handle, source, path)| (handle, if living { living_source(source, &[]) } else { plain_source(source) }, path));
    let shore = living.then(|| (SHORE_SHADER, living_source(SHORE_SOURCE, &[ROCK_LEAN, &shore_tables(&VegGpuConfig::default().with_life()), SHORE_SURFACE]), SHORE_PATH));
    plants.into_iter().chain(shore).collect()
}

fn slot_of(look: Look) -> usize {
    match look {
        Look::Tree => 0,
        Look::Rock => 1,
        Look::Shore(_) => 2,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub mesh: AssetId<Mesh>,
    pub look: Look,
    pub instance: u32,
    pub centre: Vec3,
    pub radius: f32,
}

#[derive(Debug, PartialEq)]
pub struct CharGrid {
    pub slot: u32,
    pub stamp: u64,
    pub words: Vec<u32>,
}

#[derive(Clone, Default)]
pub struct Ready(Arc<Mutex<HashSet<AssetId<Mesh>>>>);

impl Ready {
    pub fn has(&self, mesh: AssetId<Mesh>) -> bool {
        self.0.lock().is_ok_and(|ready| ready.contains(&mesh))
    }

    pub fn set(&self, meshes: HashSet<AssetId<Mesh>>) {
        if let Ok(mut ready) = self.0.lock() {
            *ready = meshes;
        }
    }
}

#[derive(Resource, ExtractResource, Clone, Default)]
#[extract_app(RenderApp)]
pub struct MatterFrame {
    pub items: Arc<Vec<Item>>,
    pub wanted: Arc<Vec<(AssetId<Mesh>, Look)>>,
    pub pieces: Arc<Vec<u8>>,
    pub chars: Arc<Vec<Arc<CharGrid>>>,
    pub marks: Arc<Vec<u8>>,
    pub flecks: Arc<Vec<u8>>,
    pub puffs: Arc<Vec<u8>>,
    pub fire: Option<FireFrame>,
    pub seconds: f32,
    pub ready: Ready,
}

impl MatterFrame {
    pub fn is_idle(&self) -> bool {
        self.items.is_empty() && self.wanted.is_empty() && self.marks.is_empty() && self.flecks.is_empty() && self.puffs.is_empty() && self.fire.is_none()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    format: TextureFormat,
    samples: u32,
}

struct Held {
    pieces: Buffer,
    chars: Buffer,
    bodies: BindGroup,
    char_stamps: Vec<u64>,
    written: Arc<Vec<u8>>,
}

struct Flecks {
    buffer: Buffer,
    clock: Buffer,
    group: BindGroup,
    pipeline: CachedRenderPipelineId,
    sand_pipeline: CachedRenderPipelineId,
    target: Target,
    solid: u32,
    written: Arc<Vec<u8>>,
}

struct Marks {
    buffer: Buffer,
    group: BindGroup,
    pipeline: CachedRenderPipelineId,
    target: Target,
    written: Arc<Vec<u8>>,
}

#[derive(Default, Resource)]
pub struct MatterGpu {
    held: Option<Held>,
    marks: Option<Marks>,
    flecks: Option<Flecks>,
    view: Option<BindGroup>,
    bodies: [Option<(Target, CachedRenderPipelineId)>; 3],
    tree_group: Option<BindGroup>,
    draws: Vec<Item>,
    mark_count: u32,
    fleck_count: u32,
}

pub(super) fn insert_shaders(shaders: &mut Assets<Shader>) {
    for (handle, source, path) in sources(air::enabled()) {
        let _ = shaders.insert(handle.id(), Shader::from_wgsl(source, path));
    }
}

pub(super) fn add(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app.init_resource::<MatterGpu>().init_resource::<OpaquePassAppends>().add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups));
    render_app.world_mut().resource_mut::<OpaquePassAppends>().add(APPEND_ORDER, append);
}

pub(super) fn buffer_entry(binding: u32, visibility: ShaderStages, ty: BufferBindingType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry { binding, visibility, ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None }
}

fn view_layout() -> BindGroupLayoutDescriptor {
    let uniform = |binding| buffer_entry(binding, ShaderStages::VERTEX_FRAGMENT, BufferBindingType::Uniform);
    if air::enabled() { BindGroupLayoutDescriptor::new("matter_view", &[uniform(0), uniform(1), uniform(2)]) } else { BindGroupLayoutDescriptor::new("matter_view", &[uniform(0), uniform(1)]) }
}

fn piece_layout() -> BindGroupLayoutDescriptor {
    let storage = |binding| buffer_entry(binding, ShaderStages::VERTEX_FRAGMENT, BufferBindingType::Storage { read_only: true });
    BindGroupLayoutDescriptor::new("matter_pieces", &[storage(8), storage(9)])
}

fn mark_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("matter_marks", &[buffer_entry(8, ShaderStages::VERTEX_FRAGMENT, BufferBindingType::Storage { read_only: true })])
}

fn fleck_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "matter_flecks",
        &[buffer_entry(8, ShaderStages::VERTEX, BufferBindingType::Storage { read_only: true }), buffer_entry(9, ShaderStages::VERTEX, BufferBindingType::Uniform)],
    )
}

fn laid(label: &'static str, shader: Handle<Shader>, entries: [&'static str; 2], layout: Vec<BindGroupLayoutDescriptor>, target: Target) -> RenderPipelineDescriptor {
    let part = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
    let through = BlendState { color: part(BlendFactor::One, BlendFactor::SrcAlpha), alpha: part(BlendFactor::Zero, BlendFactor::One) };
    let mut descriptor = opaque(label, shader, entries, layout, Vec::new(), None, target);
    if let Some(depth) = &mut descriptor.depth_stencil {
        depth.depth_write_enabled = Some(false);
    }
    if let Some(fragment) = &mut descriptor.fragment {
        fragment.targets = vec![Some(ColorTargetState { format: target.format, blend: Some(through), write_mask: ColorWrites::ALL })];
    }
    descriptor
}

fn see_through_sand(target: Target) -> RenderPipelineDescriptor {
    let part = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
    let over = BlendState { color: part(BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha), alpha: part(BlendFactor::Zero, BlendFactor::One) };
    let mut descriptor = opaque("matter_sand_flecks", FLECK_SHADER, ["vs_fleck", "fs_sand_fleck"], vec![view_layout(), fleck_layout()], Vec::new(), Some(Face::Back), target);
    if let Some(fragment) = &mut descriptor.fragment {
        fragment.targets = vec![Some(ColorTargetState { format: target.format, blend: Some(over), write_mask: ColorWrites::ALL })];
    }
    descriptor
}

fn opaque(label: &'static str, shader: Handle<Shader>, entries: [&'static str; 2], layout: Vec<BindGroupLayoutDescriptor>, buffers: Vec<VertexBufferLayout>, cull: Option<Face>, target: Target) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some(label.into()),
        layout,
        vertex: VertexState { shader: shader.clone(), entry_point: Some(entries[0].into()), buffers, ..default() },
        primitive: PrimitiveState { cull_mode: cull, ..default() },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        multisample: MultisampleState { count: target.samples, mask: !0, alpha_to_coverage_enabled: false },
        fragment: Some(FragmentState {
            shader,
            entry_point: Some(entries[1].into()),
            targets: vec![Some(ColorTargetState { format: target.format, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    }
}

fn piece_vertices() -> VertexBufferLayout {
    VertexBufferLayout::from_vertex_formats(VertexStepMode::Vertex, [VertexFormat::Float32x3, VertexFormat::Float32x3, VertexFormat::Float32x2])
}

fn body_pipeline(slot: usize, trees: Option<BindGroupLayoutDescriptor>, target: Target) -> Option<RenderPipelineDescriptor> {
    let buffers = vec![piece_vertices()];
    let layouts = vec![view_layout(), piece_layout()];
    match slot {
        0 => trees.map(|material| opaque("matter_trees", TREE_SHADER, ["vs_matter_tree", "fs_matter_tree"], vec![view_layout(), piece_layout(), material], buffers, None, target)),
        1 => Some(opaque("matter_rocks", ROCK_SHADER, ["vs_matter_rock", "fs_matter_rock"], layouts, buffers, Some(Face::Back), target)),
        2 if air::enabled() => Some(opaque("matter_shore", SHORE_SHADER, ["vs_matter_shore", "fs_matter_shore"], layouts, buffers, None, target)),
        _ => None,
    }
}

fn vertex_layout(layout: &MeshVertexBufferLayoutRef) -> Option<VertexBufferLayout> {
    layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1), Mesh::ATTRIBUTE_UV_0.at_shader_location(2)]).ok()
}

pub(super) fn storage_buffer(device: &RenderDevice, label: &'static str, size: u64) -> Buffer {
    device.create_buffer(&BufferDescriptor { label: Some(label), size, usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false })
}

impl Held {
    fn new(device: &RenderDevice, cache: &PipelineCache, pieces: usize, slots: usize) -> Held {
        let pieces = storage_buffer(device, "matter_pieces", (pieces.next_power_of_two().max(8) * PIECE_BYTES) as u64);
        let slots = slots.next_power_of_two().max(1);
        let chars = storage_buffer(device, "matter_chars", (slots * CHAR_WORDS * 4) as u64);
        let bodies = device.create_bind_group(
            "matter_pieces",
            &cache.get_bind_group_layout(&piece_layout()),
            &[BindGroupEntry { binding: 8, resource: pieces.as_entire_binding() }, BindGroupEntry { binding: 9, resource: chars.as_entire_binding() }],
        );
        Held { pieces, chars, bodies, char_stamps: vec![0; slots], written: Arc::default() }
    }
}

impl Flecks {
    fn new(device: &RenderDevice, cache: &PipelineCache, target: Target) -> Flecks {
        let buffer = storage_buffer(device, "matter_flecks", (FLECKS_MAX * FLECK_BYTES) as u64);
        let clock = device.create_buffer(&BufferDescriptor { label: Some("matter_clock"), size: CLOCK_BYTES, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = device.create_bind_group(
            "matter_flecks",
            &cache.get_bind_group_layout(&fleck_layout()),
            &[BindGroupEntry { binding: 8, resource: buffer.as_entire_binding() }, BindGroupEntry { binding: 9, resource: clock.as_entire_binding() }],
        );
        let pipeline = cache.queue_render_pipeline(opaque("matter_flecks", FLECK_SHADER, ["vs_fleck", "fs_fleck"], vec![view_layout(), fleck_layout()], Vec::new(), None, target));
        let sand_pipeline = cache.queue_render_pipeline(see_through_sand(target));
        Flecks { buffer, clock, group, pipeline, sand_pipeline, target, solid: 0, written: Arc::default() }
    }
}

impl Marks {
    fn new(device: &RenderDevice, cache: &PipelineCache, target: Target) -> Marks {
        let buffer = storage_buffer(device, "matter_marks", (MARKS_MAX * MARK_BYTES) as u64);
        let group = device.create_bind_group("matter_marks", &cache.get_bind_group_layout(&mark_layout()), &[BindGroupEntry { binding: 8, resource: buffer.as_entire_binding() }]);
        let pipeline = cache.queue_render_pipeline(laid("matter_marks", GROUND_SHADER, ["vs_ground", "fs_ground"], vec![view_layout(), mark_layout()], target));
        Marks { buffer, group, pipeline, target, written: Arc::default() }
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare(
    frame: Option<Res<MatterFrame>>,
    mut matter: ResMut<MatterGpu>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    meshes: Res<RenderAssets<RenderMesh>>,
    allocator: Res<MeshAllocator>,
    veg: Option<Res<VegGpu>>,
    air_buffer: Option<Res<AirBuffer>>,
    groups: Option<Res<VegMaterialGroups>>,
    sets: Query<&VegDrawSet>,
    views: Query<(&ExtractedView, &Msaa), With<VegCamera>>,
) {
    let matter = &mut *matter;
    matter.draws.clear();
    matter.fleck_count = 0;
    matter.mark_count = 0;
    let (Some(frame), Some(veg), Some((view, msaa))) = (frame, veg, views.iter().next()) else { return };
    let target = Target { format: view.target_format, samples: msaa.samples() };
    if matter.view.is_none() {
        let mut entries = vec![BindGroupEntry { binding: 0, resource: veg.view.as_entire_binding() }, BindGroupEntry { binding: 1, resource: veg.light.as_entire_binding() }];
        if air::enabled() {
            let Some(air) = &air_buffer else { return };
            entries.push(BindGroupEntry { binding: 2, resource: air.0.as_entire_binding() });
        }
        matter.view = Some(device.create_bind_group("matter_view", &cache.get_bind_group_layout(&view_layout()), &entries));
    }
    if matter.marks.as_ref().is_none_or(|marks| marks.target != target) {
        matter.marks = Some(Marks::new(&device, &cache, target));
    }
    if matter.flecks.as_ref().is_none_or(|flecks| flecks.target != target) {
        matter.flecks = Some(Flecks::new(&device, &cache, target));
    }
    if !frame.marks.is_empty() {
        if let Some(marks) = &mut matter.marks {
            if !Arc::ptr_eq(&marks.written, &frame.marks) {
                queue.write_buffer(&marks.buffer, 0, &frame.marks);
                marks.written = frame.marks.clone();
            }
            matter.mark_count = (frame.marks.len() / MARK_BYTES) as u32;
        }
    }
    if !frame.flecks.is_empty() {
        if let Some(flecks) = &mut matter.flecks {
            if !Arc::ptr_eq(&flecks.written, &frame.flecks) {
                queue.write_buffer(&flecks.buffer, 0, &frame.flecks);
                flecks.solid = solid_flecks(&frame.flecks) as u32;
                flecks.written = frame.flecks.clone();
            }
            queue.write_buffer(&flecks.clock, 0, bytemuck::cast_slice(&[frame.seconds, 0.0, 0.0, 0.0]));
            matter.fleck_count = (frame.flecks.len() / FLECK_BYTES) as u32;
        }
    }
    let tree_set = sets.iter().find(|set| set.kind == crate::planet_veg::gpu::buffers::VegKind::Tree && set.tiers.len() > 1);
    let tree_layout = tree_set.and_then(|set| set.material.group2.clone());
    for slot in 0..matter.bodies.len() {
        if matter.bodies[slot].is_some_and(|(made_for, _)| made_for == target) {
            continue;
        }
        if let Some(descriptor) = body_pipeline(slot, tree_layout.clone(), target) {
            matter.bodies[slot] = Some((target, cache.queue_render_pipeline(descriptor)));
        }
    }
    if frame.items.is_empty() && frame.wanted.is_empty() {
        return;
    }
    let count = frame.pieces.len() / PIECE_BYTES;
    let slots = frame.chars.iter().map(|grid| grid.slot as usize + 1).max().unwrap_or(0);
    if matter.held.as_ref().is_none_or(|held| held.pieces.size() < frame.pieces.len() as u64 || held.char_stamps.len() < slots) {
        matter.held = Some(Held::new(&device, &cache, count, slots));
    }
    if let Some(held) = &mut matter.held {
        if !Arc::ptr_eq(&held.written, &frame.pieces) && !frame.pieces.is_empty() {
            queue.write_buffer(&held.pieces, 0, &frame.pieces);
            held.written = frame.pieces.clone();
        }
        for grid in frame.chars.iter() {
            let written = &mut held.char_stamps[grid.slot as usize];
            if *written != grid.stamp {
                *written = grid.stamp;
                queue.write_buffer(&held.chars, u64::from(grid.slot) * CHAR_WORDS as u64 * 4, bytemuck::cast_slice(&grid.words));
            }
        }
    }
    matter.tree_group = tree_set.and_then(|set| groups.as_ref().and_then(|groups| groups.0.get(&set.material.shader.id()).cloned()));
    let uploaded = |id: AssetId<Mesh>, look: Look| -> bool {
        let Some(mesh) = meshes.get(id) else { return false };
        if allocator.mesh_vertex_slice(&id).is_none() || allocator.mesh_index_slice(&id).is_none() {
            return false;
        }
        vertex_layout(&mesh.layout).as_ref() == Some(&piece_vertices())
            && matter.bodies[slot_of(look)].is_some_and(|(made_for, pipeline)| made_for == target && cache.get_render_pipeline(pipeline).is_some())
    };
    let ready: HashSet<AssetId<Mesh>> = frame.wanted.iter().filter(|(id, look)| uploaded(*id, *look)).map(|(id, _)| *id).collect();
    let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
    let mut draws: Vec<Item> = frame.items.iter().filter(|item| uploaded(item.mesh, item.look) && may_be_seen(&clip_from_world, item)).copied().collect();
    let has_trees = matter.tree_group.is_some();
    draws.sort_by_key(|item| slot_of(item.look));
    draws.retain(|item| item.look != Look::Tree || has_trees);
    matter.draws = draws;
    frame.ready.set(if has_trees { ready } else { ready.into_iter().filter(|id| frame.wanted.iter().any(|(wanted, look)| wanted == id && *look != Look::Tree)).collect() });
}

fn may_be_seen(clip_from_world: &Mat4, item: &Item) -> bool {
    if !item.radius.is_finite() {
        return true;
    }
    let rows = clip_from_world.transpose();
    let clip = *clip_from_world * item.centre.extend(1.0);
    let beyond = |plane: Vec4, side: f32| (rows.w_axis + plane * side).truncate().length() * item.radius;
    [(clip.x, rows.x_axis), (clip.y, rows.y_axis)].into_iter().all(|(at, plane)| clip.w + at >= -beyond(plane, 1.0) && clip.w - at >= -beyond(plane, -1.0))
}

fn append<'w>(world: &'w World, view: Entity, pass: &mut TrackedRenderPass<'w>) {
    let Some(matter) = world.get_resource::<MatterGpu>() else { return };
    if (matter.draws.is_empty() && matter.fleck_count == 0 && matter.mark_count == 0) || world.get::<VegCamera>(view).is_none() {
        return;
    }
    let (Some(group), cache, allocator, meshes) = (&matter.view, world.resource::<PipelineCache>(), world.resource::<MeshAllocator>(), world.resource::<RenderAssets<RenderMesh>>()) else { return };
    if let (Some(marks), true) = (&matter.marks, matter.mark_count > 0)
        && let Some(pipeline) = cache.get_render_pipeline(marks.pipeline)
    {
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_bind_group(1, &marks.group, &[]);
        pass.draw(0..MARK_VERTICES, 0..matter.mark_count);
    }
    for item in &matter.draws {
        let Some((_, pipeline)) = matter.bodies[slot_of(item.look)] else { continue };
        let (Some(pipeline), Some(held), Some(mesh)) = (cache.get_render_pipeline(pipeline), &matter.held, meshes.get(item.mesh)) else { continue };
        let RenderMeshBufferInfo::Indexed { index_format, count } = mesh.buffer_info else { continue };
        let (Some(vertices), Some(indices)) = (allocator.mesh_vertex_slice(&item.mesh), allocator.mesh_index_slice(&item.mesh)) else { continue };
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_bind_group(1, &held.bodies, &[]);
        if item.look == Look::Tree && let Some(material) = &matter.tree_group {
            pass.set_bind_group(2, material, &[]);
        }
        pass.set_vertex_buffer(0, vertices.buffer.slice(..));
        pass.set_index_buffer(indices.buffer.slice(..), index_format);
        pass.draw_indexed(indices.range.start..indices.range.start + count, vertices.range.start as i32, item.instance..item.instance + 1);
    }
    if let Some(flecks) = &matter.flecks {
        let solid = flecks.solid.min(matter.fleck_count);
        for (pipeline, instances) in [(flecks.pipeline, 0..solid), (flecks.sand_pipeline, solid..matter.fleck_count)] {
            if !instances.is_empty()
                && let Some(pipeline) = cache.get_render_pipeline(pipeline)
            {
                pass.set_render_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.set_bind_group(1, &flecks.group, &[]);
                pass.draw(0..FLECK_VERTICES, instances);
            }
        }
    }
}
