use super::air::{self, AirBuffer};
use super::atmosphere::ATMOSPHERE;
use super::lut::{AtmosphereLuts, sampling_source};
use crate::planet_lod::atlas_render::TerrainDrawn;
use bevy::asset::uuid_handle;
use bevy::camera::{MainPassResolutionOverride, Viewport};
use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, OpaquePassAppends, main_opaque_pass_3d};
use bevy::render::render_phase::TrackedRenderPass;
use bevy::render::render_resource::RenderPipeline;
use bevy::core_pipeline::schedule::Core3d;
use bevy::pbr::main_transmissive_pass_3d;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_2d_array, uniform_buffer, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId, CompareFunction, DepthBiasState,
    DepthStencilState, FragmentState, PipelineCache, RenderPassDescriptor, RenderPipelineDescriptor, SamplerBindingType, ShaderStages, ShaderType,
    SpecializedRenderPipeline, SpecializedRenderPipelines, StencilFaceState, StencilState, StoreOp, TextureFormat, TextureSampleType, TextureViewId, UniformBuffer,
    VertexState, ColorTargetState, ColorWrites,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;

pub const SKY_FADE_ALTITUDE_M: f32 = 100_000.0;
const SKY_SHADER: Handle<Shader> = uuid_handle!("3b0f5c2e-8d41-4f7a-9c36-5a1e72d0b4f8");
const SKY_SHADER_PATH: &str = "shaders/planet/atmosphere_sky.wgsl";
const SKY_DISPLAY_SOURCE: &str = include_str!("../../../../assets/shaders/planet/atmosphere_display.wgsl");
const SKY_SOURCE: &str = include_str!("../../../../assets/shaders/planet/atmosphere_sky.wgsl");
const SKY_UNIFORM_BINDING: u32 = 0;
const LUT_TRANSMITTANCE_BINDING: u32 = 1;
const LUT_SCATTERING_BINDING: u32 = 2;
const LUT_SAMPLER_BINDING: u32 = 3;
const AIR_BINDING: u32 = 4;
const REFERENCE_PLANET_RADIUS_M: f32 = 6_360_000.0;

#[derive(Resource, ExtractResource, Clone, Copy, Debug, PartialEq)]
#[extract_app(RenderApp)]
pub struct SkySun(pub Vec3);

impl Default for SkySun {
    fn default() -> Self {
        Self(Vec3::Y)
    }
}

#[derive(Resource, ExtractResource, Clone, Copy, Debug, PartialEq)]
#[extract_app(RenderApp)]
pub struct SkyPlanet {
    pub centre: Vec3,
    pub radius: f32,
}

impl Default for SkyPlanet {
    fn default() -> Self {
        Self { centre: Vec3::ZERO, radius: REFERENCE_PLANET_RADIUS_M }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SkyView {
    #[default]
    Sky,
    #[cfg(test)]
    ProbeTransmittance,
    #[cfg(test)]
    ProbeScattering,
    #[cfg(test)]
    ProbeAerialRadiance,
    #[cfg(test)]
    ProbeAerialTransmittance,
    #[cfg(test)]
    ProbeRadiance,
    #[cfg(test)]
    ProbeDisplay,
}

impl SkyView {
    fn fragment_entry(self) -> &'static str {
        match self {
            Self::Sky => "sky_fragment",
            #[cfg(test)]
            Self::ProbeTransmittance => "probe_transmittance",
            #[cfg(test)]
            Self::ProbeScattering => "probe_scattering",
            #[cfg(test)]
            Self::ProbeAerialRadiance => "probe_aerial_radiance",
            #[cfg(test)]
            Self::ProbeAerialTransmittance => "probe_aerial_transmittance",
            #[cfg(test)]
            Self::ProbeRadiance => "probe_radiance",
            #[cfg(test)]
            Self::ProbeDisplay => "probe_display",
        }
    }
}

#[derive(Resource, ExtractResource, Clone, Copy, Debug, PartialEq)]
#[extract_app(RenderApp)]
pub struct SkyConfig {
    pub enabled: bool,
    pub display_exposure: f32,
    pub aces: bool,
    pub halo_lead: bool,
    pub view: SkyView,
}

impl Default for SkyConfig {
    fn default() -> Self {
        Self { enabled: true, display_exposure: 1.0, aces: false, halo_lead: true, view: SkyView::Sky }
    }
}

#[derive(Resource, ExtractResource, Clone, Copy, Debug, Default, PartialEq)]
#[extract_app(RenderApp)]
pub struct SkyCovered(pub bool);

fn ground_hides_sky(covered: Option<&SkyCovered>, terrain: Option<&TerrainDrawn>) -> bool {
    let drawn = terrain.is_some_and(TerrainDrawn::take);
    drawn && covered.is_some_and(|covered| covered.0)
}

#[derive(Component, ExtractComponent, Clone, Copy, Debug, Default)]
#[extract_app(RenderApp)]
pub struct SkyCamera;

#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct SkyFrame {
    pub view_to_planet: Mat3,
    pub proj_diag: Vec2,
    pub fade: f32,
    pub exposure: f32,
    pub cam_atm: Vec3,
    pub aces: f32,
    pub sun_dir: Vec3,
    pub cam_excess: f32,
    pub halo_lead: f32,
}

pub fn sky_frame(world_from_view: &GlobalTransform, clip_from_view: Mat4, planet: &SkyPlanet, sun: &SkySun, config: &SkyConfig) -> SkyFrame {
    let from_centre = world_from_view.translation() - planet.centre;
    SkyFrame {
        view_to_planet: Mat3::from_quat(world_from_view.rotation()),
        proj_diag: Vec2::new(clip_from_view.x_axis.x, clip_from_view.y_axis.y),
        fade: (1.0 - (from_centre.length() - planet.radius) / SKY_FADE_ALTITUDE_M).max(0.0),
        exposure: config.display_exposure,
        cam_atm: from_centre * (ATMOSPHERE.bottom as f32 / planet.radius),
        aces: f32::from(config.aces),
        sun_dir: sun.0.normalize_or(Vec3::Y),
        cam_excess: camera_excess(from_centre, planet.radius),
        halo_lead: f32::from(config.halo_lead),
    }
}

fn camera_excess(from_centre: Vec3, radius: f32) -> f32 {
    let share = from_centre.as_dvec3().length() / f64::from(radius) - 1.0;
    let atmosphere_altitude_km = share * ATMOSPHERE.bottom;
    (atmosphere_altitude_km * (2.0 * ATMOSPHERE.bottom + atmosphere_altitude_km)) as f32
}

pub fn sky_source(living: bool) -> String {
    let sampling = sampling_source("0", LUT_TRANSMITTANCE_BINDING, LUT_SCATTERING_BINDING, LUT_SAMPLER_BINDING);
    let air = if living { air::source(0, AIR_BINDING) } else { String::new() };
    [SKY_DISPLAY_SOURCE, &sampling, &air, &air::variant(SKY_SOURCE, living)].concat()
}

fn sky_layout(living: bool) -> BindGroupLayoutDescriptor {
    let uniform = uniform_buffer::<SkyFrame>(false);
    let transmittance = texture_2d(TextureSampleType::Float { filterable: true });
    let scattering = texture_2d_array(TextureSampleType::Float { filterable: true });
    let filtering = sampler(SamplerBindingType::Filtering);
    let label = "planet_sky_bind_group_layout";
    if living {
        let air = uniform_buffer_sized(false, None);
        let entries = ((SKY_UNIFORM_BINDING, uniform), (LUT_TRANSMITTANCE_BINDING, transmittance), (LUT_SCATTERING_BINDING, scattering), (LUT_SAMPLER_BINDING, filtering), (AIR_BINDING, air));
        return BindGroupLayoutDescriptor::new(label, &BindGroupLayoutEntries::with_indices(ShaderStages::FRAGMENT, entries));
    }
    let entries = ((SKY_UNIFORM_BINDING, uniform), (LUT_TRANSMITTANCE_BINDING, transmittance), (LUT_SCATTERING_BINDING, scattering), (LUT_SAMPLER_BINDING, filtering));
    BindGroupLayoutDescriptor::new(label, &BindGroupLayoutEntries::with_indices(ShaderStages::FRAGMENT, entries))
}

#[derive(Resource)]
struct SkyPipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SkyKey {
    target_format: TextureFormat,
    samples: u32,
    view: SkyView,
}

impl SpecializedRenderPipeline for SkyPipeline {
    type Key = SkyKey;

    fn specialize(&self, key: SkyKey) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("planet_sky_pipeline".into()),
            layout: vec![self.layout.clone()],
            vertex: VertexState { shader: self.shader.clone(), entry_point: Some("sky_vertex".into()), ..default() },
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: StencilState { front: StencilFaceState::IGNORE, back: StencilFaceState::IGNORE, read_mask: 0, write_mask: 0 },
                bias: DepthBiasState { constant: 0, slope_scale: 0.0, clamp: 0.0 },
            }),
            multisample: bevy::render::render_resource::MultisampleState { count: key.samples, mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some(key.view.fragment_entry().into()),
                targets: vec![Some(ColorTargetState { format: key.target_format, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        }
    }
}

fn init_sky_pipeline(mut commands: Commands, air: Option<Res<AirBuffer>>) {
    commands.insert_resource(SkyPipeline { layout: sky_layout(air.is_some()), shader: SKY_SHADER });
}

#[derive(Component)]
struct SkyPipelineId(CachedRenderPipelineId);

#[derive(Component)]
struct SkyBindGroup(BindGroup);

#[derive(Component)]
struct SkyBinding {
    uniform: UniformBuffer<SkyFrame>,
    luts: (TextureViewId, TextureViewId),
    key: SkyKey,
}

#[allow(clippy::too_many_arguments)]
fn prepare_sky(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<SkyPipeline>>,
    pipeline: Res<SkyPipeline>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    luts: Option<Res<AtmosphereLuts>>,
    config: Option<Res<SkyConfig>>,
    sun: Option<Res<SkySun>>,
    planet: Option<Res<SkyPlanet>>,
    air: Option<Res<AirBuffer>>,
    mut views: Query<(Entity, &ExtractedView, &Msaa, Option<&mut SkyBinding>), With<SkyCamera>>,
) {
    let uploaded = luts.as_ref().and_then(|luts| Some((gpu_images.get(&luts.transmittance)?, gpu_images.get(&luts.scattering)?)));
    let (Some((transmittance, scattering)), Some(config), Some(sun), Some(planet)) = (uploaded, config, sun, planet) else {
        for (entity, ..) in &views {
            commands.entity(entity).remove::<(SkyPipelineId, SkyBindGroup, SkyBinding)>();
        }
        return;
    };
    let lut_ids = (transmittance.texture_view.id(), scattering.texture_view.id());
    for (entity, view, msaa, binding) in &mut views {
        if !config.enabled {
            commands.entity(entity).remove::<(SkyPipelineId, SkyBindGroup, SkyBinding)>();
            continue;
        }
        let key = SkyKey { target_format: view.target_format, samples: msaa.samples(), view: config.view };
        let frame = sky_frame(&view.world_from_view, view.clip_from_view, &planet, &sun, &config);
        if let Some(mut binding) = binding.filter(|binding| binding.luts == lut_ids) {
            binding.uniform.set(frame);
            binding.uniform.write_buffer(&device, &queue);
            if binding.key != key {
                binding.key = key;
                commands.entity(entity).insert(SkyPipelineId(pipelines.specialize(&pipeline_cache, &pipeline, key)));
            }
            continue;
        }
        let mut uniform = UniformBuffer::from(frame);
        uniform.write_buffer(&device, &queue);
        let layout = pipeline_cache.get_bind_group_layout(&pipeline.layout);
        let frame_binding = (SKY_UNIFORM_BINDING, uniform.binding().unwrap());
        let (first, second, filtering) =
            ((LUT_TRANSMITTANCE_BINDING, &transmittance.texture_view), (LUT_SCATTERING_BINDING, &scattering.texture_view), (LUT_SAMPLER_BINDING, &transmittance.sampler));
        let bind_group = match &air {
            Some(air) => {
                let entries = BindGroupEntries::with_indices((frame_binding, first, second, filtering, (AIR_BINDING, air.0.as_entire_binding())));
                device.create_bind_group("planet_sky_bind_group", &layout, &entries)
            }
            None => device.create_bind_group("planet_sky_bind_group", &layout, &BindGroupEntries::with_indices((frame_binding, first, second, filtering))),
        };
        commands.entity(entity).insert((SkyPipelineId(pipelines.specialize(&pipeline_cache, &pipeline, key)), SkyBindGroup(bind_group), SkyBinding { uniform, luts: lut_ids, key }));
    }
}

fn render_sky(
    view: ViewQuery<(&ExtractedCamera, &ViewTarget, &ViewDepthStencilTexture, &SkyPipelineId, &SkyBindGroup, Option<&MainPassResolutionOverride>)>,
    pipeline_cache: Res<PipelineCache>,
    covered: Option<Res<SkyCovered>>,
    terrain: Option<Res<TerrainDrawn>>,
    mut ctx: RenderContext,
) {
    if ground_hides_sky(covered.as_deref(), terrain.as_deref()) {
        return;
    }
    let (camera, target, depth, pipeline_id, bind_group, resolution_override) = view.into_inner();
    let Some(pipeline) = pipeline_cache.get_render_pipeline(pipeline_id.0) else { return };
    let color_attachments = [Some(target.get_color_attachment())];
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("planet_sky"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some(viewport) = Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution_override) {
        pass.set_camera_viewport(&viewport);
    }
    draw_sky(&mut pass, pipeline, bind_group);
}

fn draw_sky<'w>(pass: &mut TrackedRenderPass<'w>, pipeline: &'w RenderPipeline, bind_group: &'w SkyBindGroup) {
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &bind_group.0, &[]);
    pass.draw(0..3, 0..1);
}

fn append_sky<'w>(world: &'w World, view: Entity, pass: &mut TrackedRenderPass<'w>) {
    if crate::planet_veg::gpu::draw::drawn_in_own_pass() || ground_hides_sky(world.get_resource(), world.get_resource()) {
        return;
    }
    let (Some(pipeline_id), Some(bind_group)) = (world.get::<SkyPipelineId>(view), world.get::<SkyBindGroup>(view)) else { return };
    let Some(pipeline) = world.resource::<PipelineCache>().get_render_pipeline(pipeline_id.0) else { return };
    draw_sky(pass, pipeline, bind_group);
}

pub struct PlanetSkyPlugin;

impl Plugin for PlanetSkyPlugin {
    fn build(&self, app: &mut App) {
        let living = air::enabled() || app.is_plugin_added::<air::PlanetAirPlugin>();
        if living {
            air::PlanetAirPlugin::ensure(app);
        }
        let source = sky_source(living);
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(SKY_SHADER.id(), Shader::from_wgsl(source, SKY_SHADER_PATH));
        }
        app.init_resource::<SkyConfig>().init_resource::<SkySun>().init_resource::<SkyPlanet>().init_resource::<SkyCovered>().add_plugins((
            ExtractComponentPlugin::<SkyCamera>::default(),
            ExtractResourcePlugin::<SkyConfig>::default(),
            ExtractResourcePlugin::<SkySun>::default(),
            ExtractResourcePlugin::<SkyCovered>::default(),
            ExtractResourcePlugin::<SkyPlanet>::default(),
            ExtractResourcePlugin::<AtmosphereLuts>::default(),
        ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .init_gpu_resource::<SpecializedRenderPipelines<SkyPipeline>>()
            .add_systems(RenderStartup, init_sky_pipeline.after(air::create_air_buffer))
            .add_systems(Render, prepare_sky.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(Core3d, render_sky.run_if(crate::planet_veg::gpu::draw::drawn_in_own_pass).after(main_opaque_pass_3d).before(main_transmissive_pass_3d))
            .init_resource::<OpaquePassAppends>();
        render_app.world_mut().resource_mut::<OpaquePassAppends>().add(1, append_sky);
    }
}

#[cfg(test)]
mod tests;
