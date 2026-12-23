use super::body::MatterView;
use super::debris::{PUFF_BYTES, PUFFS_MAX, wrapped};
use super::gpu::{MatterFrame, buffer_entry, storage_buffer};
use super::hearth::{EMBERS_PER_HEARTH, EMITTERS_MAX, HEARTH_BYTES, HEARTHS_MAX, LIGHTS_MAX, PLUMES_PER_HEARTH, VOLUME, far_first};
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_veg::gpu::buffers::Packer;
use crate::planet_veg::gpu::draw::{VegCamera, VegEnvironment};
use bevy::asset::uuid_handle;
use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::math::{DVec3, Vec3};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{
    AddressMode, BindGroup, BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource, BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState, Buffer, BufferBindingType,
    BufferDescriptor, BufferUsages, CachedComputePipelineId, CachedRenderPipelineId, ColorTargetState, ColorWrites, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, Face, FilterMode, FragmentState,
    LoadOp, Operations, PipelineCache, PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, StorageTextureAccess,
    StoreOp, TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension, VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget};
use bevy::shader::Shader;
use std::sync::Arc;

const FIRE_SHADER: Handle<Shader> = uuid_handle!("3c95a7f0-e1d4-4b68-a2c7-5890fb63d1ee");
const FIRE_SHADER_MSAA: Handle<Shader> = uuid_handle!("a617c42d-908b-4ef3-8d5a-1be7f4296c03");
pub(super) const FIRE_SOURCE: &str = include_str!("fire.wgsl");
const PLAIN_DEPTH: &str = "var depth: texture_depth_2d;";
const MSAA_DEPTH: &str = "var depth: texture_depth_multisampled_2d;";
pub const VIEW_VEC4S: usize = 15 + LIGHTS_MAX * 2;
const VAPOUR_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const GROUP_CELLS: u32 = 4;
const STEPS: [[f32; 2]; 2] = [[90.0, 0.06], [150.0, 0.038]];
const FIRE_PATH: &str = "planet_matter_view/fire.wgsl";
const FIRE_MSAA_PATH: &str = "planet_matter_view/fire_msaa.wgsl";
pub(super) const KEYS: &str = "planet_matter_view/fire.wgsl\t\nplanet_matter_view/fire_msaa.wgsl\t\n";
const BOX_VERTICES: u32 = 36;
const QUAD_VERTICES: u32 = 6;

pub(super) fn msaa_source() -> String {
    FIRE_SOURCE.replace(PLAIN_DEPTH, MSAA_DEPTH)
}

pub(super) fn insert_shaders(shaders: &mut Assets<Shader>) {
    let _ = shaders.insert(FIRE_SHADER.id(), Shader::from_wgsl(FIRE_SOURCE, FIRE_PATH));
    let _ = shaders.insert(FIRE_SHADER_MSAA.id(), Shader::from_wgsl(msaa_source(), FIRE_MSAA_PATH));
}

#[derive(Clone, Debug, PartialEq)]
pub struct FireFrame {
    hearths: Arc<Vec<u8>>,
    hearth_count: u32,
    puff_count: u32,
    lights: Arc<Vec<[f32; 8]>>,
    wind: Vec3,
    zenith: Vec3,
    steps: [f32; 2],
    seconds: f32,
    loudness: f64,
    toward: DVec3,
}

impl FireFrame {
    pub fn of(view: &MatterView, origin: &FloatingOrigin, [eye, zenith]: [DVec3; 2], now_s: f64, wind: impl Fn(DVec3) -> DVec3, density: f32) -> Option<FireFrame> {
        let most = if density < 0.7 { HEARTHS_MAX / 2 } else { HEARTHS_MAX };
        let torches = if view.torches.are_out() { Vec::new() } else { view.torches.hearths(eye, &wind, most / 2) };
        let mut hearths = if view.fires.is_out() { Vec::new() } else { view.fires.hearths(eye, &wind, most - torches.len()) };
        if !torches.is_empty() {
            hearths.extend(torches);
            far_first(&mut hearths, eye);
        }
        let puff_count = view.debris.puffs().count() as u32;
        if hearths.is_empty() && puff_count == 0 {
            return None;
        }
        let mut bytes = Vec::with_capacity(hearths.len() * HEARTH_BYTES);
        let (mut lights, mut loudness, mut toward) = (Vec::new(), 0.0f64, DVec3::ZERO);
        for hearth in &hearths {
            hearth.pack(origin, &mut bytes);
            for (seat, colour, at) in hearth.lights(now_s) {
                let [x, y, z] = origin.to_local(at).to_array();
                lights.push([x, y, z, seat[3], colour[0], colour[1], colour[2], 0.0]);
            }
            let from = hearth.middle - eye;
            let loud = f64::from(hearth.power.min(9.0)).sqrt() * 0.5 * f64::from(hearth.unit) / (1.0 + from.length() / 5.0);
            loudness += loud;
            toward += from.normalize_or_zero() * loud;
        }
        lights.truncate(LIGHTS_MAX);
        Some(FireFrame {
            hearths: Arc::new(bytes),
            hearth_count: hearths.len() as u32,
            puff_count,
            lights: Arc::new(lights),
            wind: wind(eye).as_vec3(),
            zenith: zenith.as_vec3(),
            steps: STEPS[usize::from(density > 0.7)],
            seconds: wrapped(now_s),
            loudness: loudness.min(1.0),
            toward: toward.normalize_or_zero(),
        })
    }

    pub fn heard(&self, right: DVec3) -> (f64, f64) {
        (self.loudness, self.toward.dot(right) * 0.7)
    }

    fn view_bytes(&self, view: &ExtractedView, size: [u32; 2], lit: &VegEnvironment) -> Vec<u8> {
        let world = view.world_from_view.to_matrix();
        let clip = view.clip_from_view;
        let clip_from_world = view.clip_from_world.unwrap_or_else(|| clip * world.inverse());
        let [width, height] = size.map(|side| side as f32);
        let mut out = Vec::with_capacity(VIEW_VEC4S * 16);
        let mut pack = Packer(&mut out);
        let mut row = |xyz: Vec3, w: f32| {
            pack.f32s(&xyz.extend(w).to_array());
        };
        row(world.w_axis.truncate(), self.seconds);
        row(world.x_axis.truncate() / clip.x_axis.x, width);
        row(world.y_axis.truncate() / clip.y_axis.y, height);
        row(-world.z_axis.truncate(), clip.z_axis.z);
        let [most, fine_m] = self.steps;
        row(Vec3::new(clip.w_axis.z, fine_m, clip.y_axis.y * height * 0.5), most);
        for column in clip_from_world.to_cols_array_2d() {
            row(Vec3::new(column[0], column[1], column[2]), column[3]);
        }
        row(lit.sun_direction, 0.0);
        row(lit.sun_irradiance, 0.0);
        row(lit.ambient_mul, 0.0);
        row(self.wind, 0.0);
        row(self.zenith, 0.0);
        pack.u32s(&[self.hearth_count, self.lights.len() as u32, 0, self.puff_count]);
        for n in 0..LIGHTS_MAX {
            pack.f32s(&self.lights.get(n).copied().unwrap_or([0.0; 8]));
        }
        out
    }
}

struct Layouts {
    burn: BindGroupLayoutDescriptor,
    shade: BindGroupLayoutDescriptor,
    vapour: BindGroupLayoutDescriptor,
    composite: BindGroupLayoutDescriptor,
}

impl Layouts {
    fn new(multisampled: bool) -> Layouts {
        let (compute, both, fragment) = (ShaderStages::COMPUTE, ShaderStages::VERTEX_FRAGMENT, ShaderStages::FRAGMENT);
        let read = BufferBindingType::Storage { read_only: true };
        let texture = |binding, visibility, view_dimension| BindGroupLayoutEntry {
            binding,
            visibility,
            ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false },
            count: None,
        };
        let written = |binding| BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: BindingType::StorageTexture { access: StorageTextureAccess::WriteOnly, format: VAPOUR_FORMAT, view_dimension: TextureViewDimension::D3 },
            count: None,
        };
        let sampler = |visibility| BindGroupLayoutEntry { binding: 4, visibility, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None };
        let depth = BindGroupLayoutEntry { binding: 5, visibility: fragment, ty: BindingType::Texture { sample_type: TextureSampleType::Depth, view_dimension: TextureViewDimension::D2, multisampled }, count: None };
        let uniform = |visibility| buffer_entry(0, visibility, BufferBindingType::Uniform);
        let (flat, deep) = (TextureViewDimension::D2, TextureViewDimension::D3);
        Layouts {
            burn: BindGroupLayoutDescriptor::new("matter_fire_burn", &[uniform(compute), buffer_entry(1, compute, read), written(9)]),
            shade: BindGroupLayoutDescriptor::new("matter_fire_shade", &[uniform(compute), buffer_entry(1, compute, read), texture(2, compute, deep), sampler(compute), written(10)]),
            vapour: BindGroupLayoutDescriptor::new(
                "matter_fire_vapour",
                &[uniform(both), buffer_entry(1, both, read), texture(2, fragment, deep), texture(3, fragment, deep), sampler(fragment), depth, buffer_entry(8, ShaderStages::VERTEX, read)],
            ),
            composite: BindGroupLayoutDescriptor::new("matter_fire_composite", &[uniform(fragment), buffer_entry(1, fragment, read), sampler(fragment), depth, texture(6, fragment, flat), texture(7, fragment, flat)]),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Made {
    format: TextureFormat,
    samples: u32,
}

struct Pipelines {
    made: Made,
    layouts: Layouts,
    burn: CachedComputePipelineId,
    shade: CachedComputePipelineId,
    march: CachedRenderPipelineId,
    plume: CachedRenderPipelineId,
    puff: CachedRenderPipelineId,
    ember: CachedRenderPipelineId,
    composite: CachedRenderPipelineId,
}

impl Pipelines {
    fn new(cache: &PipelineCache, made: Made) -> Pipelines {
        let multisampled = made.samples > 1;
        let shader = if multisampled { FIRE_SHADER_MSAA } else { FIRE_SHADER };
        let layouts = Layouts::new(multisampled);
        let compute = |label: &'static str, entry: &'static str, layout: &BindGroupLayoutDescriptor| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor { label: Some(label.into()), layout: vec![layout.clone()], shader: shader.clone(), entry_point: Some(entry.into()), ..default() })
        };
        let draw = |label: &'static str, entries: [&'static str; 2], layout: &BindGroupLayoutDescriptor, format: TextureFormat, blend: Option<BlendState>, cull_mode: Option<Face>| {
            cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some(label.into()),
                layout: vec![layout.clone()],
                vertex: VertexState { shader: shader.clone(), entry_point: Some(entries[0].into()), ..default() },
                primitive: PrimitiveState { cull_mode, ..default() },
                fragment: Some(FragmentState {
                    shader: shader.clone(),
                    entry_point: Some(entries[1].into()),
                    targets: vec![Some(ColorTargetState { format, blend, write_mask: ColorWrites::ALL })],
                    ..default()
                }),
                ..default()
            })
        };
        let over = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add };
        let over = Some(BlendState { color: over, alpha: over });
        Pipelines {
            made,
            burn: compute("matter_fire_burn", "cs_fire", &layouts.burn),
            shade: compute("matter_fire_shade", "cs_shade", &layouts.shade),
            march: draw("matter_fire_march", ["vs_march", "fs_march"], &layouts.vapour, VAPOUR_FORMAT, over, Some(Face::Front)),
            plume: draw("matter_fire_plume", ["vs_plume", "fs_cloud"], &layouts.vapour, VAPOUR_FORMAT, over, None),
            puff: draw("matter_fire_puff", ["vs_puff", "fs_cloud"], &layouts.vapour, VAPOUR_FORMAT, over, None),
            ember: draw("matter_fire_ember", ["vs_ember", "fs_ember"], &layouts.vapour, VAPOUR_FORMAT, over, None),
            composite: draw("matter_fire_composite", ["vs_whole", "fs_composite"], &layouts.composite, made.format, None, None),
            layouts,
        }
    }
}

struct Store {
    view: Buffer,
    hearths: Buffer,
    puffs: Buffer,
    volume: TextureView,
    shade: TextureView,
    sampler: Sampler,
    written: Arc<Vec<u8>>,
}

fn target(device: &RenderDevice, label: &'static str, size: Extent3d, dimension: TextureDimension, usage: TextureUsages) -> TextureView {
    let texture = device.create_texture(&TextureDescriptor { label: Some(label), size, mip_level_count: 1, sample_count: 1, dimension, format: VAPOUR_FORMAT, usage: usage | TextureUsages::TEXTURE_BINDING, view_formats: &[] });
    texture.create_view(&TextureViewDescriptor::default())
}

impl Store {
    fn new(device: &RenderDevice) -> Store {
        let [x, y, z] = VOLUME;
        let deep = z * HEARTHS_MAX as u32;
        Store {
            view: device.create_buffer(&BufferDescriptor { label: Some("matter_fire_view"), size: (VIEW_VEC4S * 16) as u64, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false }),
            hearths: storage_buffer(device, "matter_fire_hearths", (HEARTHS_MAX * HEARTH_BYTES) as u64),
            puffs: storage_buffer(device, "matter_fire_puffs", (PUFFS_MAX * PUFF_BYTES) as u64),
            volume: target(device, "matter_fire_volume", Extent3d { width: x, height: y, depth_or_array_layers: deep }, TextureDimension::D3, TextureUsages::STORAGE_BINDING),
            shade: target(device, "matter_fire_shade", Extent3d { width: x / 2, height: y / 2, depth_or_array_layers: deep / 2 }, TextureDimension::D3, TextureUsages::STORAGE_BINDING),
            sampler: device.create_sampler(&SamplerDescriptor {
                label: Some("matter_fire"),
                address_mode_u: AddressMode::ClampToEdge,
                address_mode_v: AddressMode::ClampToEdge,
                address_mode_w: AddressMode::ClampToEdge,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..default()
            }),
            written: Arc::default(),
        }
    }
}

#[derive(Default, Resource)]
pub struct FireGpu {
    pipelines: Option<Pipelines>,
    store: Option<Store>,
    vapour: Option<([u32; 2], TextureView)>,
}

pub(super) fn add(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app.init_resource::<FireGpu>().add_systems(Core3d, render_fire.in_set(Core3dSystems::EarlyPostProcess));
}

fn entry(binding: u32, resource: BindingResource<'_>) -> BindGroupEntry<'_> {
    BindGroupEntry { binding, resource }
}

#[allow(clippy::too_many_arguments)]
fn render_fire(
    view: ViewQuery<(&ExtractedView, &ViewTarget, &ViewDepthStencilTexture), With<VegCamera>>,
    frame: Option<Res<MatterFrame>>,
    environment: Option<Res<VegEnvironment>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut gpu: ResMut<FireGpu>,
    mut ctx: RenderContext,
) {
    let Some(frame) = frame else { return };
    let Some(fire) = &frame.fire else { return };
    let (view, target_view, depth) = view.into_inner();
    if !depth.texture().usage().contains(TextureUsages::TEXTURE_BINDING) {
        return;
    }
    let gpu = &mut *gpu;
    let made = Made { format: target_view.main_texture_format(), samples: depth.texture().sample_count() };
    if gpu.pipelines.as_ref().is_none_or(|pipelines| pipelines.made != made) {
        gpu.pipelines = Some(Pipelines::new(&cache, made));
    }
    let Some(pipelines) = &gpu.pipelines else { return };
    let (Some(burn), Some(shade)) = (cache.get_compute_pipeline(pipelines.burn), cache.get_compute_pipeline(pipelines.shade)) else { return };
    let ready = [pipelines.march, pipelines.plume, pipelines.puff, pipelines.ember, pipelines.composite].map(|id| cache.get_render_pipeline(id));
    let [Some(march), Some(plume), Some(puff), Some(ember), Some(composite)] = ready else { return };
    let whole = target_view.main_texture().size();
    let size = [whole.width, whole.height];
    let store = gpu.store.get_or_insert_with(|| Store::new(&device));
    if gpu.vapour.as_ref().is_none_or(|(made_for, _)| *made_for != size) {
        let half = Extent3d { width: size[0].div_ceil(2), height: size[1].div_ceil(2), depth_or_array_layers: 1 };
        gpu.vapour = Some((size, target(&device, "matter_fire_vapour", half, TextureDimension::D2, TextureUsages::RENDER_ATTACHMENT)));
    }
    let Some((_, vapour)) = &gpu.vapour else { return };
    let lit = environment.map(|environment| *environment).unwrap_or_default();
    queue.write_buffer(&store.view, 0, &fire.view_bytes(view, size, &lit));
    if !fire.hearths.is_empty() {
        queue.write_buffer(&store.hearths, 0, &fire.hearths);
    }
    if fire.puff_count > 0 && !Arc::ptr_eq(&store.written, &frame.puffs) {
        queue.write_buffer(&store.puffs, 0, &frame.puffs);
        store.written = frame.puffs.clone();
    }
    let depth_view = depth.texture().create_view(&TextureViewDescriptor { aspect: TextureAspect::DepthOnly, ..default() });
    let group = |label: &'static str, layout: &BindGroupLayoutDescriptor, entries: &[BindGroupEntry]| -> BindGroup { device.create_bind_group(label, &cache.get_bind_group_layout(layout), entries) };
    let shared = || [entry(0, store.view.as_entire_binding()), entry(1, store.hearths.as_entire_binding())];
    let [view_entry, hearth_entry] = shared();
    let layouts = &pipelines.layouts;
    if fire.hearth_count > 0 {
        let burn_group = group("matter_fire_burn", &layouts.burn, &[view_entry.clone(), hearth_entry.clone(), entry(9, BindingResource::TextureView(&store.volume))]);
        let shade_group = group(
            "matter_fire_shade",
            &layouts.shade,
            &[view_entry.clone(), hearth_entry.clone(), entry(2, BindingResource::TextureView(&store.volume)), entry(4, BindingResource::Sampler(&store.sampler)), entry(10, BindingResource::TextureView(&store.shade))],
        );
        let [x, y, z] = VOLUME.map(|side| side / GROUP_CELLS);
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("matter_fire"), timestamp_writes: None });
        pass.set_pipeline(burn);
        pass.set_bind_group(0, &burn_group, &[]);
        pass.dispatch_workgroups(x, y, z * fire.hearth_count);
        pass.set_pipeline(shade);
        pass.set_bind_group(0, &shade_group, &[]);
        pass.dispatch_workgroups(x / 2, y / 2, z / 2 * fire.hearth_count);
    }
    let vapour_group = group(
        "matter_fire_vapour",
        &layouts.vapour,
        &[
            view_entry.clone(),
            hearth_entry.clone(),
            entry(2, BindingResource::TextureView(&store.volume)),
            entry(3, BindingResource::TextureView(&store.shade)),
            entry(4, BindingResource::Sampler(&store.sampler)),
            entry(5, BindingResource::TextureView(&depth_view)),
            entry(8, store.puffs.as_entire_binding()),
        ],
    );
    {
        let attachments = [Some(RenderPassColorAttachment { view: vapour, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store } })];
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor { label: Some("matter_fire_vapour"), color_attachments: &attachments, ..default() });
        pass.set_bind_group(0, &vapour_group, &[]);
        let hearths = fire.hearth_count;
        for (pipeline, vertices, instances) in
            [(plume, QUAD_VERTICES, hearths * PLUMES_PER_HEARTH), (march, BOX_VERTICES, hearths), (puff, QUAD_VERTICES, fire.puff_count), (ember, QUAD_VERTICES, hearths * EMBERS_PER_HEARTH)]
        {
            if instances > 0 {
                pass.set_render_pipeline(pipeline);
                pass.draw(0..vertices, 0..instances);
            }
        }
    }
    let written = target_view.post_process_write();
    let composite_group = group(
        "matter_fire_composite",
        &layouts.composite,
        &[
            view_entry,
            hearth_entry,
            entry(4, BindingResource::Sampler(&store.sampler)),
            entry(5, BindingResource::TextureView(&depth_view)),
            entry(6, BindingResource::TextureView(written.source)),
            entry(7, BindingResource::TextureView(vapour)),
        ],
    );
    let attachments = [Some(RenderPassColorAttachment { view: written.destination, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store } })];
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor { label: Some("matter_fire_composite"), color_attachments: &attachments, ..default() });
    pass.set_render_pipeline(composite);
    pass.set_bind_group(0, &composite_group, &[]);
    pass.draw(0..3, 0..1);
}

const _: () = assert!(EMITTERS_MAX == 16 && HEARTH_BYTES == 37 * 16);
