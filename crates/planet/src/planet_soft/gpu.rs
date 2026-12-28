use super::grid::{SLOTS, SoftTier};
use crate::planet_sky::air;
use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{storage_buffer_sized, texture_2d, texture_storage_2d};
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor, BufferUsages, CachedComputePipelineId, ComputePassDescriptor,
    ComputePipelineDescriptor, Extent3d, Origin3d, PipelineCache, ShaderStages, StorageTextureAccess, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect, TextureDimension,
    TextureFormat, TextureSampleType, TextureUsages, TextureViewId,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue};
use bevy::render::storage::ShaderBuffer;
use bevy::render::texture::GpuImage;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use bevy::shader::Shader;
use jayzee_world::{sway, tide};

pub const SOLVE_SHADER: Handle<Shader> = uuid_handle!("6b1d3f70-92ce-4a58-bd17-0e54c8a7f293");
pub const DRAW_SHADER: Handle<Shader> = uuid_handle!("d8402a9e-57b3-4c6d-8f21-a37e9b60c51d");
pub const SHADOW_SHADER: Handle<Shader> = uuid_handle!("41c7e58b-0d9a-4f36-b6e2-7a1f93d5c084");
pub const SOLVE_PATH: &str = "shaders/planet/soft_solve.wgsl";
pub const DRAW_PATH: &str = "shaders/planet/soft_draw.wgsl";
pub const SHADOW_PATH: &str = "shaders/planet/soft_shadow.wgsl";
pub const PLAY_SHADER_KEYS: &str = "shaders/planet/soft_solve.wgsl\t\nshaders/planet/soft_draw.wgsl\t\nshaders/planet/soft_shadow.wgsl\t\n";
pub const SOLVE_ENTRY: &str = "solve";
pub const TEXELS: usize = 35;
pub const ROWS: usize = SLOTS + 1;
pub const NODE_FLOATS: usize = 20;
const TEXEL_BYTES: u32 = 16;
const QUIET_FRAMES: u32 = 120;
const FRAME_WGSL: &str = include_str!("shaders/soft_frame.wgsl");
pub const SOLVE_WGSL: &str = include_str!("shaders/soft_solve.wgsl");
pub const DRAW_WGSL: &str = include_str!("shaders/soft_draw.wgsl");
const SIDE_LINE: &str = "const SIDE: u32 = 32u;";
const CASCADES_LINE: &str = "const CASCADES: u32 = 4u;";
const LIGHTS_LINE: &str = "const LIGHTS: u32 = 10u;";
const SHADOW_ARRAY: &str = "var directional_shadow_textures: texture_depth_2d_array;";
const SHADOW_FLAT: &str = "var directional_shadow_textures: texture_depth_2d;";
const SHADOW_ARRAY_TAP: &str = "textureSampleCompareLevel(directional_shadow_textures, directional_shadow_sampler, at, layer, depth)";
const SHADOW_FLAT_TAP: &str = "textureSampleCompareLevel(directional_shadow_textures, directional_shadow_sampler, at, depth)";

pub type Texel = [f32; 4];
pub type Rows = [[Texel; TEXELS]; ROWS];

pub fn frame_text(tier: SoftTier) -> String {
    FRAME_WGSL.replace(SIDE_LINE, &format!("const SIDE: u32 = {}u;", tier.side()))
}

pub fn solve_text(tier: SoftTier) -> String {
    [frame_text(tier).as_str(), SOLVE_WGSL].concat()
}

pub fn draw_text(tier: SoftTier, lights: usize, cascades: usize, living: bool) -> String {
    let mut own = air::variant(DRAW_WGSL, living).replace(CASCADES_LINE, &format!("const CASCADES: u32 = {cascades}u;")).replace(LIGHTS_LINE, &format!("const LIGHTS: u32 = {lights}u;"));
    if cascades == 1 {
        own = own.replace(SHADOW_ARRAY, SHADOW_FLAT).replace(SHADOW_ARRAY_TAP, SHADOW_FLAT_TAP);
    }
    if living {
        return [air::declared(""), frame_text(tier), own].concat();
    }
    [tide::WGSL, sway::WGSL, &frame_text(tier), &own].concat()
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotFill {
    pub slot: usize,
    pub nodes: Vec<[f32; NODE_FLOATS]>,
    pub pose: Vec<Texel>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoftImages {
    pub params: Handle<Image>,
    pub pose: Handle<Image>,
    pub air: Handle<ShaderBuffer>,
}

#[derive(Resource, Default)]
pub struct SoftOut {
    pub images: Option<SoftImages>,
    pub side: usize,
    pub solves: bool,
    pub rows: Option<Box<Rows>>,
    pub fills: Vec<SlotFill>,
    pub awake: u32,
    pub solver_ready: bool,
}

#[derive(Resource, Default)]
struct SoftIn {
    images: Option<SoftImages>,
    side: usize,
    solves: bool,
    rows: Option<Box<Rows>>,
    fills: Vec<SlotFill>,
    awake: u32,
}

#[derive(Resource, Default)]
struct SoftGpu {
    pipeline: Option<(BindGroupLayoutDescriptor, CachedComputePipelineId)>,
    nodes: Option<Buffer>,
    group: Option<([TextureViewId; 2], BindGroup)>,
}

pub fn node_buffer_bytes(side: usize) -> u64 {
    (SLOTS * side * side * NODE_FLOATS * 4) as u64
}

fn image(width: usize, height: usize, usage: TextureUsages) -> Image {
    let size = Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 };
    let mut image = Image::new_fill(size, TextureDimension::D2, &[0; TEXEL_BYTES as usize], TextureFormat::Rgba32Float, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | usage;
    image
}

pub fn make_images(images: &mut Assets<Image>, air: Handle<ShaderBuffer>, side: usize, solves: bool) -> SoftImages {
    let written = if solves { TextureUsages::STORAGE_BINDING } else { TextureUsages::empty() };
    SoftImages { params: images.add(image(TEXELS, ROWS, TextureUsages::empty())), pose: images.add(image(side * 2, side * SLOTS, written)), air }
}

pub fn can_solve(device: &RenderDevice) -> bool {
    let limits = device.limits();
    limits.max_storage_buffers_per_shader_stage >= 1 && limits.max_storage_textures_per_shader_stage >= 1 && limits.max_compute_invocations_per_workgroup >= 256 && limits.max_compute_workgroup_size_x >= 256
}

fn take(mut held: ResMut<SoftIn>, gpu: Res<SoftGpu>, cache: Res<PipelineCache>, mut main_world: ResMut<MainWorld>) {
    let Some(mut out) = main_world.get_resource_mut::<SoftOut>() else { return };
    out.solver_ready = gpu.pipeline.as_ref().is_some_and(|(_, pipeline)| cache.get_compute_pipeline(*pipeline).is_some());
    if out.images.is_none() && held.images.is_none() {
        return;
    }
    if held.images != out.images {
        held.images.clone_from(&out.images);
        held.fills.clear();
        held.rows = None;
    }
    (held.side, held.solves, held.awake) = (out.side, out.solves, std::mem::take(&mut out.awake));
    if let Some(rows) = out.rows.take() {
        held.rows = Some(rows);
    }
    held.fills.append(&mut out.fills);
}

fn is_asked(held: Res<SoftIn>, gpu: Res<SoftGpu>) -> bool {
    held.images.is_some() || gpu.nodes.is_some() || gpu.group.is_some()
}

fn write_texels(queue: &RenderQueue, image: &GpuImage, x: u32, y: u32, width: u32, height: u32, texels: &[u8]) {
    queue.write_texture(
        TexelCopyTextureInfo { texture: &image.texture, mip_level: 0, origin: Origin3d { x, y, z: 0 }, aspect: TextureAspect::All },
        texels,
        TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * TEXEL_BYTES), rows_per_image: None },
        Extent3d { width, height, depth_or_array_layers: 1 },
    );
}

fn queue_solve(cache: &PipelineCache) -> (BindGroupLayoutDescriptor, CachedComputePipelineId) {
    let layout = BindGroupLayoutDescriptor::new(
        "soft_solve",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                storage_buffer_sized(false, None),
                texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly),
            ),
        ),
    );
    let pipeline = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("soft_solve".into()),
        layout: vec![layout.clone()],
        shader: SOLVE_SHADER,
        entry_point: Some(SOLVE_ENTRY.into()),
        ..default()
    });
    (layout, pipeline)
}

fn is_unqueued(gpu: Res<SoftGpu>) -> bool {
    gpu.pipeline.is_none()
}

fn queue_once_quiet(mut gpu: ResMut<SoftGpu>, device: Res<RenderDevice>, cache: Res<PipelineCache>, mut quiet: Local<u32>) {
    *quiet = if cache.prewarm_left() + cache.pending_count() == 0 { *quiet + 1 } else { 0 };
    if *quiet == QUIET_FRAMES && can_solve(&device) {
        gpu.pipeline = Some(queue_solve(&cache));
    }
}

fn write_soft(mut held: ResMut<SoftIn>, mut gpu: ResMut<SoftGpu>, images: Res<RenderAssets<GpuImage>>, device: Res<RenderDevice>, queue: Res<RenderQueue>, cache: Res<PipelineCache>) {
    let Some(wanted) = held.images.clone() else {
        gpu.nodes = None;
        gpu.group = None;
        return;
    };
    if held.solves && gpu.pipeline.is_none() {
        gpu.pipeline = Some(queue_solve(&cache));
    }
    let (Some(params), Some(pose)) = (images.get(&wanted.params), images.get(&wanted.pose)) else { return };
    if let Some(rows) = held.rows.take() {
        write_texels(&queue, params, 0, 0, TEXELS as u32, ROWS as u32, bytemuck::cast_slice(rows.as_flattened()));
    }
    let side = held.side;
    if held.solves && gpu.nodes.is_none() {
        gpu.nodes = Some(device.create_buffer(&BufferDescriptor {
            label: Some("soft_nodes"),
            size: node_buffer_bytes(side),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    for fill in held.fills.drain(..) {
        write_texels(&queue, pose, 0, (fill.slot * side) as u32, side as u32 * 2, side as u32, bytemuck::cast_slice(&fill.pose));
        if let Some(nodes) = &gpu.nodes {
            queue.write_buffer(nodes, node_buffer_bytes(side) / SLOTS as u64 * fill.slot as u64, bytemuck::cast_slice(&fill.nodes));
        }
    }
    let views = [params.texture_view.id(), pose.texture_view.id()];
    if gpu.group.as_ref().is_some_and(|(known, _)| *known == views) {
        return;
    }
    let (Some((layout, _)), Some(nodes)) = (&gpu.pipeline, &gpu.nodes) else { return };
    let group = device.create_bind_group(
        "soft_solve",
        &cache.get_bind_group_layout(layout),
        &BindGroupEntries::sequential((&params.texture_view, nodes.as_entire_binding(), &pose.texture_view)),
    );
    gpu.group = Some((views, group));
}

fn run_soft(mut ctx: RenderContext, held: Res<SoftIn>, gpu: Res<SoftGpu>, cache: Res<PipelineCache>) {
    if held.awake == 0 || !held.solves || held.images.is_none() {
        return;
    }
    let (Some((_, pipeline)), Some((_, group))) = (&gpu.pipeline, &gpu.group) else { return };
    let Some(pipeline) = cache.get_compute_pipeline(*pipeline) else { return };
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("planet_soft"), timestamp_writes: None });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.dispatch_workgroups(held.awake, 1, 1);
}

#[cfg(test)]
pub(super) fn holds_nodes(app: &App) -> bool {
    app.sub_app(RenderApp).world().resource::<SoftGpu>().nodes.is_some()
}

pub fn build(app: &mut App, tier: SoftTier) {
    {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        let _ = shaders.insert(SOLVE_SHADER.id(), Shader::from_wgsl(solve_text(tier), SOLVE_PATH));
        let draw = draw_text(tier, bevy::pbr::MAX_DIRECTIONAL_LIGHTS, bevy::pbr::MAX_CASCADES_PER_LIGHT, air::enabled());
        let _ = shaders.insert(SHADOW_SHADER.id(), Shader::from_wgsl(draw.clone(), SHADOW_PATH));
        let _ = shaders.insert(DRAW_SHADER.id(), Shader::from_wgsl(draw, DRAW_PATH));
    }
    app.init_resource::<SoftOut>();
    air::AirStorage::ensure(app);
    crate::pipeline_budget::warm_in_play(app, PLAY_SHADER_KEYS);
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<SoftIn>()
        .init_resource::<SoftGpu>()
        .add_systems(ExtractSchedule, take)
        .add_systems(Render, queue_once_quiet.run_if(is_unqueued).in_set(RenderSystems::PrepareResources))
        .add_systems(Render, write_soft.run_if(is_asked).in_set(RenderSystems::PrepareBindGroups))
        .add_systems(RenderGraph, run_soft.before(camera_driver));
}
