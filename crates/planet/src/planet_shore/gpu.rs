use super::chart::SPAN_M;
use super::coast::CoastNodes;
use super::material::{CUT_SHADER, SHEET_SHADER, SPRAY_SHADER};
use super::source::ShoreSources;
use super::swell::held_back;
use super::touch::{TOUCHES_PER_FRAME, Touch};
use crate::planet_sky::air::AIR_BYTES;
use crate::planet_water::surface::{WaterParams, WaterParamsBuffer, water_params_bytes};
use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, texture_storage_2d};
use bevy::render::render_resource::encase::StorageBuffer;
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor, BufferId, BufferUsages, CachedComputePipelineId, CachedPipelineState,
    ComputePass, ComputePassDescriptor, ComputePipeline, ComputePipelineDescriptor, Extent3d, Origin3d, PipelineCache, PipelineDescriptor, ShaderStages, ShaderType,
    StorageTextureAccess, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewId,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::texture::GpuImage;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;
use jayzee_world::surf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub const SIM_SHADER: Handle<Shader> = uuid_handle!("0a7e5d34-6c1b-4f92-8e47-b35d9c20f618");
pub const DRIVE_SHADER: Handle<Shader> = uuid_handle!("c41f8b76-2e95-4d3a-a06c-7198e4d5b20f");
const SIM_SHADER_PATH: &str = "shaders/planet/shore_sim.wgsl";
const DRIVE_SHADER_PATH: &str = "shaders/planet/shore_drive.wgsl";
pub const DRIVE_SIDE: u32 = 81;
pub const DRIVE_SLABS: u64 = 6;
pub const DRIVE_ENTRIES: [&str; 2] = ["drive_edges", "drive_before"];
pub const SIM_ENTRIES: [&str; 7] = ["continuity", "momentum", "carry", "react", "compose_surface", "compose_foam", "fling"];
pub const GRID_WORKGROUP: u32 = 8;
pub const SPRAY_WORKGROUP: u32 = 64;
pub const DROPLET_BYTES: usize = 32;
const TEXEL_BYTES: u32 = 16;
pub const TOUCH_BYTES: u64 = (TOUCHES_PER_FRAME * size_of::<Touch>()) as u64;
const WATER_BINDING: u32 = 40;
const SHORE_BINDING: u32 = 41;
const DRIVE_BINDING: u32 = 42;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShoreTier {
    #[default]
    High,
    Medium,
    Low,
}

impl ShoreTier {
    pub const ALL: [ShoreTier; 3] = [ShoreTier::High, ShoreTier::Medium, ShoreTier::Low];

    pub fn named(name: &str) -> Option<ShoreTier> {
        match name {
            "high" => Some(ShoreTier::High),
            "medium" => Some(ShoreTier::Medium),
            "low" => Some(ShoreTier::Low),
            _ => None,
        }
    }

    pub fn cells(self) -> u32 {
        match self {
            ShoreTier::High => 512,
            ShoreTier::Medium => 384,
            ShoreTier::Low => 256,
        }
    }

    pub fn cell_m(self) -> f64 {
        SPAN_M / f64::from(self.cells())
    }

    pub fn step_s(self) -> f64 {
        match self {
            ShoreTier::High => 1.0 / 120.0,
            ShoreTier::Medium | ShoreTier::Low => 1.0 / 60.0,
        }
    }

    pub fn most_steps(self) -> u32 {
        match self {
            ShoreTier::High => 4,
            ShoreTier::Medium | ShoreTier::Low => 2,
        }
    }

    pub fn sheet_quads(self) -> u32 {
        match self {
            ShoreTier::High => 256,
            ShoreTier::Medium => 192,
            ShoreTier::Low => 128,
        }
    }

    pub fn droplets(self) -> u32 {
        match self {
            ShoreTier::High => 6144,
            ShoreTier::Medium => 4096,
            ShoreTier::Low => 2048,
        }
    }

    pub fn spray_gain(self) -> f32 {
        ShoreTier::High.droplets() as f32 / self.droplets() as f32
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct ShoreParams {
    pub centre_in_render: Vec3,
    pub half_m: f32,
    pub east: Vec3,
    pub cell_m: f32,
    pub north: Vec3,
    pub strength: f32,
    pub up: Vec3,
    pub radius: f32,
    pub origin: IVec2,
    pub previous_origin: IVec2,
    pub pattern: Vec2,
    pub inward: Vec2,
    pub wind: Vec2,
    pub size: i32,
    pub covers: f32,
    pub step_s: f32,
    pub frame_s: f32,
    pub time: f32,
    pub tide: f32,
    pub spray_gain: f32,
    pub seed: u32,
    pub touches: u32,
    pub surf_passed: f32,
    pub coast_turn: Vec4,
    pub coast_at: Vec2,
    pub coast_low: IVec2,
    pub waves: [Vec2; surf::HELD],
    pub coast: CoastNodes,
}

pub fn shore_params_bytes(params: &ShoreParams) -> Vec<u8> {
    let mut buffer = StorageBuffer::new(Vec::new());
    buffer.write(params).expect("shore params encode");
    buffer.into_inner()
}

#[derive(Resource, ExtractResource, Clone, Copy, Debug, Default, PartialEq)]
#[extract_app(RenderApp)]
pub struct ShoreFrame {
    pub params: ShoreParams,
    pub steps: u32,
    pub serial: u64,
    pub behind_s: f64,
    pub passed_s: f64,
    pub touches: [Touch; TOUCHES_PER_FRAME],
}

#[derive(Clone, Debug, PartialEq)]
pub struct BedWrite {
    pub at: UVec2,
    pub size: UVec2,
    pub texels: Vec<[f32; 4]>,
}

#[derive(Resource, Default)]
pub struct ShoreUploads(pub Vec<BedWrite>);

#[derive(Default)]
pub struct Report {
    pub warm: AtomicBool,
    pub fitted: AtomicU32,
    pub frames: AtomicU32,
}

#[derive(Resource, Clone, Default)]
pub struct ShoreReport(pub Arc<Report>);

pub const FIELDS: usize = 10;
pub const BED: usize = 0;
pub const SURFACE: usize = 7;
pub const FOAM: usize = 8;
pub const TRAIL: usize = 9;
const DESTROY_AFTER_FRAMES: u32 = 4;

#[derive(Resource, ExtractResource, Clone)]
#[extract_app(RenderApp)]
pub struct ShoreAssets {
    pub params: Handle<ShaderBuffer>,
    pub spray: Handle<ShaderBuffer>,
    pub blank: Handle<Image>,
    pub fields: [Option<Handle<Image>>; FIELDS],
    pub cells: u32,
}

pub fn field_image(cells: u32, usage: TextureUsages) -> Image {
    let size = Extent3d { width: cells, height: cells, depth_or_array_layers: 1 };
    let mut image = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba32Float, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | usage;
    image
}

pub fn spray_bytes(tier: ShoreTier) -> usize {
    tier.droplets() as usize * DROPLET_BYTES
}

impl ShoreAssets {
    pub fn add(world: &mut World, tier: ShoreTier) -> ShoreAssets {
        let (params, spray) = {
            let mut buffers = world.resource_mut::<Assets<ShaderBuffer>>();
            let mut held = |bytes: Vec<u8>, label: &'static str| {
                let mut buffer = ShaderBuffer::new(bytes, RenderAssetUsages::default());
                buffer.label = label.into();
                buffers.add(buffer)
            };
            (held(shore_params_bytes(&ShoreParams::default()), "shore_params"), held(vec![0; spray_bytes(tier)], "shore_spray"))
        };
        let blank = world.resource_mut::<Assets<Image>>().add(field_image(1, TextureUsages::COPY_DST));
        ShoreAssets { params, spray, blank, fields: std::array::from_fn(|_| None), cells: tier.cells() }
    }

    pub fn held(&self) -> usize {
        self.fields.iter().flatten().count()
    }

    pub fn is_whole(&self) -> bool {
        self.held() == FIELDS
    }

    pub fn grow(&mut self, images: &mut Assets<Image>) {
        if let Some(at) = self.fields.iter().position(Option::is_none) {
            let usage = if at == BED { TextureUsages::COPY_DST } else { TextureUsages::STORAGE_BINDING };
            self.fields[at] = Some(images.add(field_image(self.cells, usage)));
        }
    }

    pub fn release(&mut self) {
        self.fields = std::array::from_fn(|_| None);
    }

    pub fn drawn(&self) -> [Handle<Image>; 4] {
        let whole = self.is_whole();
        [BED, SURFACE, FOAM, TRAIL].map(|at| self.fields[at].as_ref().filter(|_| whole).unwrap_or(&self.blank).clone())
    }
}

#[derive(Resource)]
struct ShorePipelines {
    sim_layout: BindGroupLayoutDescriptor,
    drive_layout: BindGroupLayoutDescriptor,
    sim: [CachedComputePipelineId; SIM_ENTRIES.len()],
    drive: [CachedComputePipelineId; DRIVE_ENTRIES.len()],
    edges: Buffer,
    touches: Buffer,
    seas: [Buffer; DRIVE_ENTRIES.len()],
}

#[derive(Resource, Default)]
struct Retired(Vec<(u32, Texture)>);

#[derive(Clone, Debug, PartialEq)]
struct GroupKey {
    buffers: [BufferId; 2],
    views: [TextureViewId; 10],
}

#[derive(Resource)]
struct ShoreGroups {
    key: GroupKey,
    drive: [BindGroup; DRIVE_ENTRIES.len()],
    ahead: BindGroup,
    back: BindGroup,
    finish: BindGroup,
    cells: u32,
    droplets: u32,
    textures: Vec<Texture>,
}

pub fn grid_groups(cells: u32) -> u32 {
    cells.div_ceil(GRID_WORKGROUP)
}

pub fn spray_groups(droplets: u32) -> u32 {
    droplets.div_ceil(SPRAY_WORKGROUP)
}

fn init_pipelines(mut commands: Commands, cache: Res<PipelineCache>, device: Res<RenderDevice>) {
    let read = || texture_2d(TextureSampleType::Float { filterable: false });
    let write = || texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly);
    let sim_layout = BindGroupLayoutDescriptor::new(
        "shore_sim",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                storage_buffer_read_only_sized(false, None),
                read(),
                read(),
                write(),
                read(),
                write(),
                read(),
                write(),
                storage_buffer_read_only_sized(false, None),
                write(),
                storage_buffer_sized(false, None),
                storage_buffer_read_only_sized(false, None),
            ),
        ),
    );
    let drive_layout = BindGroupLayoutDescriptor::new(
        "shore_drive",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (WATER_BINDING, storage_buffer_read_only_sized(false, None)),
                (SHORE_BINDING, storage_buffer_read_only_sized(false, None)),
                (DRIVE_BINDING, storage_buffer_sized(false, None)),
            ),
        ),
    );
    let pipeline = |layout: &BindGroupLayoutDescriptor, shader: Handle<Shader>, entry: &'static str| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor { label: Some(entry.into()), layout: vec![layout.clone()], shader, entry_point: Some(entry.into()), ..default() })
    };
    let sim = SIM_ENTRIES.map(|entry| pipeline(&sim_layout, SIM_SHADER, entry));
    let drive = DRIVE_ENTRIES.map(|entry| pipeline(&drive_layout, DRIVE_SHADER, entry));
    let edges = device.create_buffer(&BufferDescriptor {
        label: Some("shore_edges"),
        size: u64::from(DRIVE_SIDE * DRIVE_SIDE) * 4 * DRIVE_SLABS,
        usage: BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let touches = device.create_buffer(&BufferDescriptor {
        label: Some("shore_touches"),
        size: TOUCH_BYTES,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let seas = ["shore_sea", "shore_sea_before"].map(|label| {
        device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: WaterParams::min_size().get() + AIR_BYTES as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    commands.insert_resource(ShorePipelines { sim_layout, drive_layout, sim, drive, edges, touches, seas });
}

fn take_uploads(mut uploads: ResMut<ShoreUploads>, mut main_world: ResMut<MainWorld>) {
    let Some(mut waiting) = main_world.get_resource_mut::<ShoreUploads>() else { return };
    if !waiting.0.is_empty() {
        uploads.0.append(&mut waiting.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn write_shore(
    frame: Res<ShoreFrame>,
    water: Option<Res<WaterParamsBuffer>>,
    assets: Res<ShoreAssets>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
    pipelines: Option<Res<ShorePipelines>>,
    mut uploads: ResMut<ShoreUploads>,
    mut written: Local<Option<(BufferId, ShoreParams)>>,
) {
    if let Some(gpu) = buffers.get(&assets.params) {
        let state = (gpu.buffer.id(), frame.params);
        if written.as_ref() != Some(&state) {
            queue.write_buffer(&gpu.buffer, 0, &shore_params_bytes(&frame.params));
            *written = Some(state);
        }
    }
    if let Some(pipelines) = pipelines.filter(|_| frame.steps > 0) {
        if frame.params.touches > 0 {
            queue.write_buffer(&pipelines.touches, 0, bytemuck::cast_slice(&frame.touches));
        }
        if let Some(water) = water {
            for (buffer, back_s) in pipelines.seas.iter().zip([frame.behind_s, frame.behind_s + frame.passed_s]) {
                let sea = WaterParams { faces: held_back(&water.current.faces, back_s), ..water.current };
                queue.write_buffer(buffer, 0, &water_params_bytes(&sea));
            }
        }
    }
    if uploads.0.is_empty() {
        return;
    }
    let Some(bed) = assets.fields[BED].as_ref().and_then(|bed| images.get(bed)) else {
        uploads.0.clear();
        return;
    };
    for write in uploads.0.drain(..) {
        queue.write_texture(
            TexelCopyTextureInfo { texture: &bed.texture, mip_level: 0, origin: Origin3d { x: write.at.x, y: write.at.y, z: 0 }, aspect: TextureAspect::All },
            bytemuck::cast_slice(&write.texels),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(write.size.x * TEXEL_BYTES), rows_per_image: None },
            Extent3d { width: write.size.x, height: write.size.y, depth_or_array_layers: 1 },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn bind_shore(
    mut commands: Commands,
    assets: Res<ShoreAssets>,
    water: Option<Res<WaterParamsBuffer>>,
    pipelines: Option<Res<ShorePipelines>>,
    groups: Option<Res<ShoreGroups>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    report: Res<ShoreReport>,
    mut retired: ResMut<Retired>,
) {
    let whole: Option<Vec<&Handle<Image>>> = assets.fields.iter().map(Option::as_ref).collect();
    let Some(handles) = whole else {
        if let Some(groups) = groups {
            retired.0.extend(groups.textures.iter().map(|texture| (0, texture.clone())));
            commands.remove_resource::<ShoreGroups>();
        }
        report.0.fitted.store(0, Ordering::Relaxed);
        return;
    };
    let Some(pipelines) = pipelines.filter(|_| water.is_some()) else { return };
    let (Some(params), Some(spray)) = (buffers.get(&assets.params), buffers.get(&assets.spray)) else { return };
    let Some(found) = handles.iter().map(|handle| images.get(*handle)).collect::<Option<Vec<&GpuImage>>>() else { return };
    let Ok(views) = <[&TextureView; 10]>::try_from(found.iter().map(|image| &image.texture_view).collect::<Vec<_>>()) else { return };
    let key = GroupKey { buffers: [params.buffer.id(), spray.buffer.id()], views: views.map(|view| view.id()) };
    if groups.is_some_and(|groups| groups.key == key) {
        return;
    }
    let [bed, water_a, water_b, air_a, air_b, drift_a, drift_b, surface, foam, trail] = views;
    let layout = cache.get_bind_group_layout(&pipelines.sim_layout);
    let group = |label: &'static str, water: [&TextureView; 2], air: [&TextureView; 2], drift: [&TextureView; 2]| {
        device.create_bind_group(
            label,
            &layout,
            &BindGroupEntries::sequential((
                params.buffer.as_entire_binding(),
                bed,
                water[0],
                water[1],
                air[0],
                air[1],
                drift[0],
                drift[1],
                pipelines.edges.as_entire_binding(),
                surface,
                spray.buffer.as_entire_binding(),
                pipelines.touches.as_entire_binding(),
            )),
        )
    };
    let drive_layout = cache.get_bind_group_layout(&pipelines.drive_layout);
    let drive = pipelines.seas.each_ref().map(|sea| {
        device.create_bind_group(
            "shore_drive",
            &drive_layout,
            &BindGroupEntries::with_indices((
                (WATER_BINDING, sea.as_entire_binding()),
                (SHORE_BINDING, params.buffer.as_entire_binding()),
                (DRIVE_BINDING, pipelines.edges.as_entire_binding()),
            )),
        )
    });
    commands.insert_resource(ShoreGroups {
        key,
        drive,
        ahead: group("shore_ahead", [water_a, water_b], [air_a, air_b], [drift_a, drift_b]),
        back: group("shore_back", [water_b, water_a], [air_b, air_a], [drift_b, drift_a]),
        finish: group("shore_finish", [water_a, water_b], [air_a, foam], [drift_a, trail]),
        cells: found[0].texture_descriptor.size.width,
        droplets: (spray.buffer.size() / DROPLET_BYTES as u64) as u32,
        textures: found.iter().map(|image| image.texture.clone()).collect(),
    });
    report.0.fitted.store(found[0].texture_descriptor.size.width, Ordering::Relaxed);
}

type Compiled<'a, const N: usize> = [&'a ComputePipeline; N];

fn all_compiled<'a, const N: usize>(ids: &[CachedComputePipelineId; N], cache: &'a PipelineCache) -> Option<Compiled<'a, N>> {
    let found: Vec<&ComputePipeline> = ids.iter().map(|id| cache.get_compute_pipeline(*id)).collect::<Option<_>>()?;
    found.try_into().ok()
}

fn compiled<'a>(pipelines: &ShorePipelines, cache: &'a PipelineCache) -> Option<(Compiled<'a, { SIM_ENTRIES.len() }>, Compiled<'a, { DRIVE_ENTRIES.len() }>)> {
    Some((all_compiled(&pipelines.sim, cache)?, all_compiled(&pipelines.drive, cache)?))
}

fn drawable(cache: &PipelineCache, shader: &Handle<Shader>) -> bool {
    let mut found = false;
    for pipeline in cache.pipelines() {
        let PipelineDescriptor::RenderPipelineDescriptor(descriptor) = &pipeline.descriptor else { continue };
        if descriptor.vertex.shader != *shader {
            continue;
        }
        if !matches!(pipeline.state, CachedPipelineState::Ok(_)) {
            return false;
        }
        found = true;
    }
    found
}

fn destroy_retired(mut retired: ResMut<Retired>) {
    if retired.0.is_empty() {
        return;
    }
    retired.0.retain_mut(|(age, texture)| {
        *age += 1;
        let kept = *age <= DESTROY_AFTER_FRAMES;
        if !kept {
            texture.destroy();
        }
        kept
    });
}

fn note_warm(pipelines: Option<Res<ShorePipelines>>, cache: Res<PipelineCache>, report: Res<ShoreReport>) {
    if report.0.warm.load(Ordering::Relaxed) {
        return;
    }
    let Some(pipelines) = pipelines else { return };
    let ready = compiled(&pipelines, &cache).is_some() && [CUT_SHADER, SHEET_SHADER, SPRAY_SHADER].iter().all(|shader| drawable(&cache, shader));
    if ready {
        report.0.warm.store(true, Ordering::Relaxed);
    }
}

fn dispatch(pass: &mut ComputePass, pipeline: &ComputePipeline, group: &BindGroup, x: u32, y: u32) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.dispatch_workgroups(x, y, 1);
}

fn run_shore(
    mut ctx: RenderContext,
    frame: Res<ShoreFrame>,
    pipelines: Option<Res<ShorePipelines>>,
    groups: Option<Res<ShoreGroups>>,
    cache: Res<PipelineCache>,
    report: Res<ShoreReport>,
    mut done: Local<u64>,
) {
    if frame.steps == 0 || *done == frame.serial {
        return;
    }
    let (Some(pipelines), Some(groups)) = (pipelines, groups) else { return };
    let Some(([continuity, momentum, carry, react, compose_surface, compose_foam, fling], drive)) = compiled(&pipelines, &cache) else { return };
    *done = frame.serial;
    let across = grid_groups(groups.cells);
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("planet_shore"), timestamp_writes: None });
    for (pipeline, group) in drive.into_iter().zip(&groups.drive) {
        dispatch(&mut pass, pipeline, group, grid_groups(DRIVE_SIDE), grid_groups(DRIVE_SIDE));
    }
    for _ in 0..frame.steps {
        dispatch(&mut pass, continuity, &groups.ahead, across, across);
        dispatch(&mut pass, momentum, &groups.back, across, across);
    }
    dispatch(&mut pass, carry, &groups.ahead, across, across);
    dispatch(&mut pass, react, &groups.back, across, across);
    dispatch(&mut pass, compose_surface, &groups.finish, across, across);
    dispatch(&mut pass, compose_foam, &groups.finish, across, across);
    dispatch(&mut pass, fling, &groups.finish, spray_groups(groups.droplets), 1);
    drop(pass);
    report.0.frames.fetch_add(1, Ordering::Relaxed);
}

pub fn build(app: &mut App, sources: &ShoreSources, assets: &ShoreAssets) {
    {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        let _ = shaders.insert(SIM_SHADER.id(), Shader::from_wgsl(sources.sim.clone(), SIM_SHADER_PATH));
        let _ = shaders.insert(DRIVE_SHADER.id(), Shader::from_wgsl(sources.drive.clone(), DRIVE_SHADER_PATH));
    }
    let report = ShoreReport::default();
    app.insert_resource(report.clone())
        .insert_resource(assets.clone())
        .init_resource::<ShoreFrame>()
        .init_resource::<ShoreUploads>()
        .add_plugins((ExtractResourcePlugin::<ShoreFrame>::default(), ExtractResourcePlugin::<ShoreAssets>::default()));
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .insert_resource(report)
        .insert_resource(assets.clone())
        .init_resource::<ShoreFrame>()
        .init_resource::<ShoreUploads>()
        .init_resource::<Retired>()
        .add_systems(RenderStartup, init_pipelines)
        .add_systems(ExtractSchedule, take_uploads)
        .add_systems(
            Render,
            (write_shore.in_set(RenderSystems::PrepareResources), bind_shore.in_set(RenderSystems::PrepareBindGroups), (note_warm, destroy_retired).in_set(RenderSystems::Cleanup)),
        )
        .add_systems(RenderGraph, run_shore.before(camera_driver));
}
