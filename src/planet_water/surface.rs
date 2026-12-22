use super::leaves::{LandCache, water_instances_sliced};
use super::mesh::{TileVertices, VERTEX_FLOATS, WaterMesh, build_slot_mesh};
use super::tiles::{TileChange, WaterTiles, write_runs};
use super::waves::{DEFAULT_AMPLITUDE, DEFAULT_CHOPPINESS, DEFAULT_FOAM, sea_height_mean_sliced, shipped_sea_height_mean, wave_tile_offset};
use crate::height::Planet;
use crate::planet_lod::guard::note_build;
use crate::planet_lod::origin::{FloatingOrigin, rebase_system};
use crate::planet_lod::quadtree::{NodeKey, QuadtreeConfig};
use crate::planet_lod::stream::{SelectedLeaves, horizon_m};
use crate::planet_lod::yield_slice::timed_bake;
use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::DVec3;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey, ScreenSpaceTransmission};
use bevy::prelude::*;
use bevy::render::render_resource::encase::StorageBuffer;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::BufferId;
use bevy::render::renderer::RenderQueue;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use bevy::shader::{Shader, ShaderRef};
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use std::sync::Arc;

pub const UNDERWATER_BELOW_M: f64 = 2.0;
const WAVE_MARGIN_M: f64 = 10.0;
const HAZE_MUL: f32 = 0.4;
const EXPOSURE: f32 = 1.0;
const WATER_SHADER: Handle<Shader> = uuid_handle!("3b8f6c1e-94a2-4d0b-8c35-6a1d2e7f4b90");
const WATER_SHADER_PATH: &str = "shaders/planet/water.wgsl";
const VERTEX_ENTRY: &str = "water_vertex";
const FRAGMENT_ENTRY: &str = "water_fragment";
const CENSUS_ENTRY: &str = "water_census_fragment";

#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct WaterParams {
    pub origin_in_render: Vec3,
    pub time: f32,
    pub camera_in_render: Vec3,
    pub sea_mean: f32,
    pub sun_dir: Vec3,
    pub planet_radius: f32,
    pub cam_mod: Vec3,
    pub amp: f32,
    pub cam_dir: Vec3,
    pub choppy: f32,
    pub cam_alt: f32,
    pub foam: f32,
    pub haze_mul: f32,
    pub underwater: f32,
    pub viewport: Vec2,
    pub exposure: f32,
    pub aces: f32,
    pub census_mode: f32,
}

impl Default for WaterParams {
    fn default() -> Self {
        Self {
            origin_in_render: Vec3::ZERO,
            time: 0.0,
            camera_in_render: Vec3::ZERO,
            sea_mean: 0.0,
            sun_dir: Vec3::Y,
            planet_radius: 6_360_000.0,
            cam_mod: Vec3::ZERO,
            amp: DEFAULT_AMPLITUDE as f32,
            cam_dir: Vec3::Y,
            choppy: DEFAULT_CHOPPINESS as f32,
            cam_alt: 0.0,
            foam: DEFAULT_FOAM as f32,
            haze_mul: HAZE_MUL,
            underwater: 0.0,
            viewport: Vec2::ONE,
            exposure: EXPOSURE,
            aces: 1.0,
            census_mode: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct WaterKey {
    pub census: bool,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(WaterKey)]
pub struct WaterMaterial {
    #[storage(0, read_only)]
    pub params: Handle<ShaderBuffer>,
    pub key: WaterKey,
}

pub fn water_params_bytes(params: &WaterParams) -> Vec<u8> {
    let mut buffer = StorageBuffer::new(Vec::new());
    buffer.write(params).expect("water params encode");
    buffer.into_inner()
}

pub fn water_params_buffer(params: &WaterParams) -> ShaderBuffer {
    let mut buffer = ShaderBuffer::new(water_params_bytes(params), RenderAssetUsages::default());
    buffer.label = "water_params".into();
    buffer
}

#[derive(Resource, ExtractResource, Clone)]
#[extract_app(RenderApp)]
pub struct WaterParamsBuffer {
    pub handle: Handle<ShaderBuffer>,
    pub current: WaterParams,
}

impl WaterParamsBuffer {
    pub fn write(&mut self, params: WaterParams) {
        self.current = params;
    }
}

fn write_water_params(
    params: Option<Res<WaterParamsBuffer>>,
    buffers: Option<Res<RenderAssets<GpuShaderBuffer>>>,
    queue: Res<RenderQueue>,
    mut written: Local<Option<(BufferId, WaterParams)>>,
) {
    let (Some(params), Some(buffers)) = (params, buffers) else { return };
    let Some(gpu) = buffers.get(&params.handle) else { return };
    let state = (gpu.buffer.id(), params.current);
    if written.as_ref() == Some(&state) {
        return;
    }
    queue.write_buffer(&gpu.buffer, 0, &water_params_bytes(&params.current));
    *written = Some(state);
}

impl From<&WaterMaterial> for WaterKey {
    fn from(material: &WaterMaterial) -> Self {
        material.key
    }
}

impl Material for WaterMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(WATER_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(WATER_SHADER)
    }

    fn reads_view_transmission_texture(&self) -> bool {
        true
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        descriptor.vertex.entry_point = Some(VERTEX_ENTRY.into());
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.entry_point = Some(if key.bind_group_data.census { CENSUS_ENTRY } else { FRAGMENT_ENTRY }.into());
        }
        Ok(())
    }
}

#[derive(Resource)]
pub struct WaterMaterialHandle(pub Handle<WaterMaterial>);

#[derive(Resource, Clone, Copy, Debug)]
pub struct WaterFrame {
    pub centre: DVec3,
    pub radius: f64,
}

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct WaterClock(pub f32);

#[derive(Resource, Clone, Copy, Debug)]
pub struct WaterOcean {
    pub amplitude: f64,
    pub choppiness: f64,
    pub foam: f64,
}

impl Default for WaterOcean {
    fn default() -> Self {
        Self { amplitude: DEFAULT_AMPLITUDE, choppiness: DEFAULT_CHOPPINESS, foam: DEFAULT_FOAM }
    }
}

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct WaterSurface {
    pub origin: DVec3,
}

pub fn water_shader() -> Shader {
    let display = include_str!("../../assets/shaders/planet/atmosphere_display.wgsl");
    let water = include_str!("../../assets/shaders/planet/water.wgsl");
    Shader::from_wgsl(format!("{display}\n{water}"), WATER_SHADER_PATH)
}

pub fn framed(
    mut params: WaterParams,
    frame: &WaterFrame,
    origin: &FloatingOrigin,
    camera_local: Vec3,
    sun_forward: Vec3,
    surface_origin: DVec3,
    viewport: Vec2,
) -> WaterParams {
    let camera = origin.to_world(camera_local) - frame.centre;
    params.origin_in_render = origin.to_local(surface_origin + frame.centre);
    params.camera_in_render = camera_local;
    params.sun_dir = -sun_forward.normalize_or_zero();
    params.planet_radius = frame.radius as f32;
    params.cam_mod = DVec3::new(wave_tile_offset(camera.x), wave_tile_offset(camera.y), wave_tile_offset(camera.z)).as_vec3();
    params.cam_dir = camera.normalize_or_zero().as_vec3();
    params.cam_alt = (camera.length() - frame.radius) as f32;
    params.underwater = f32::from(camera.length() < frame.radius - UNDERWATER_BELOW_M);
    params.viewport = viewport;
    params
}

pub fn water_mesh_asset(mesh: WaterMesh) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, mesh.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, mesh.dirs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, mesh.land)
        .with_inserted_indices(Indices::U32(mesh.indices))
}

#[cfg(test)]
use super::leaves::water_instances;
#[cfg(test)]
use super::mesh::build_water_mesh;

#[cfg(test)]
pub fn build_water<'a>(planet: &Planet, radius: f64, leaves: impl IntoIterator<Item = &'a NodeKey>, origin: DVec3) -> WaterMesh {
    note_build();
    let instances = water_instances(leaves, |dir| planet.height(dir.to_array(), radius));
    build_water_mesh(&instances, radius, origin)
}

#[derive(Resource)]
struct Source {
    planet: Arc<Planet>,
    radius: f64,
}

const WATER_REBUILD_FRAMES: u32 = 6;

#[derive(Resource, Default)]
struct WaterStreamer {
    generation: u64,
    live: Option<Handle<Mesh>>,
    heights: LandCache,
    tiles: WaterTiles,
    started_frame: u32,
    pending: Option<Task<(WaterBuild, WaterTiles, LandCache)>>,
}

enum WaterBuild {
    Unchanged,
    Mesh(Mesh),
    Tiles(Vec<(u32, TileVertices)>),
}

#[derive(Resource, Default)]
pub struct WaterTileWrites {
    mesh: Option<AssetId<Mesh>>,
    replaced: bool,
    tiles: Vec<(u32, TileVertices)>,
}

fn extract_tile_writes(mut uploads: ResMut<WaterTileWrites>, mut main_world: ResMut<MainWorld>) {
    let Some(mut writes) = main_world.get_resource_mut::<WaterTileWrites>() else { return };
    if writes.tiles.is_empty() && !writes.replaced {
        return;
    }
    if std::mem::take(&mut writes.replaced) {
        uploads.tiles.clear();
    }
    uploads.mesh = writes.mesh;
    uploads.tiles.append(&mut writes.tiles);
}

fn upload_tile_writes(mut uploads: ResMut<WaterTileWrites>, allocator: Res<MeshAllocator>, queue: Res<RenderQueue>) {
    if uploads.tiles.is_empty() {
        return;
    }
    let Some(slice) = uploads.mesh.as_ref().and_then(|mesh| allocator.mesh_vertex_slice(mesh)) else { return };
    let tile_bytes = size_of::<TileVertices>() as u64;
    let base = u64::from(slice.range.start) * (VERTEX_FLOATS * size_of::<f32>()) as u64;
    for (slot, tiles) in write_runs(std::mem::take(&mut uploads.tiles)) {
        queue.write_buffer(slice.buffer, base + u64::from(slot) * tile_bytes, bytemuck::cast_slice(tiles.as_flattened()));
    }
}

#[derive(Resource)]
struct SeaMean {
    baking: Option<Task<f64>>,
    value: Option<f64>,
}

fn tick_clock(time: Res<Time>, frozen: Option<Res<crate::planet_veg::gpu::draw::FrozenAnimation>>, mut clock: ResMut<WaterClock>) {
    if frozen.is_none() {
        clock.0 += time.delta_secs();
    }
}

fn spawn_sea_mean(mut mean: ResMut<SeaMean>, ocean: Res<WaterOcean>) {
    if mean.baking.is_some() || mean.value.is_some() {
        return;
    }
    let (choppiness, amplitude) = (ocean.choppiness, ocean.amplitude);
    if let Some(value) = shipped_sea_height_mean(choppiness, amplitude) {
        mean.value = Some(value);
        return;
    }
    mean.baking = Some(AsyncComputeTaskPool::get().spawn(timed_bake("seaMean", async move {
        note_build();
        sea_height_mean_sliced(choppiness, amplitude).await
    })));
}

fn poll_sea_mean(mut mean: ResMut<SeaMean>) {
    let Some(task) = mean.baking.as_mut() else { return };
    if let Some(value) = check_ready(task) {
        mean.baking = None;
        mean.value = Some(value);
    }
}

fn start_water(source: Res<Source>, mean: Res<SeaMean>, selection: Res<SelectedLeaves>, frame: Res<bevy::diagnostic::FrameCount>, mut streamer: ResMut<WaterStreamer>) {
    crate::frame_clock::timed(5, || {
    if mean.value.is_none() || streamer.pending.is_some() || streamer.generation == selection.generation {
        return;
    }
    if streamer.live.is_some() && frame.0.wrapping_sub(streamer.started_frame) < WATER_REBUILD_FRAMES {
        return;
    }
    streamer.started_frame = frame.0;
    let (planet, radius, position) = (source.planet.clone(), source.radius, selection.camera);
    let keys: Vec<NodeKey> = if selection.staged {
        let sea_horizon = horizon_m(radius, position.length() - radius) + horizon_m(radius, WAVE_MARGIN_M);
        selection.keys.iter().filter(|key| (key.centre_dir() * radius - position).length() <= sea_horizon + key.size_m(radius) * 0.75).copied().collect()
    } else {
        selection.keys.iter().copied().collect()
    };
    let mut heights = std::mem::take(&mut streamer.heights);
    let mut tiles = std::mem::take(&mut streamer.tiles);
    streamer.generation = selection.generation;
    streamer.pending = Some(AsyncComputeTaskPool::get().spawn(async move {
        note_build();
        #[cfg(target_arch = "wasm32")]
        if crate::planet_lod::offload::available() {
            let missing = super::leaves::missing_keys(&keys, &heights);
            if let Some(filled) = crate::planet_lod::offload::land_heights(&missing).await {
                heights.extend(missing.into_iter().zip(filled));
            }
        }
        let instances = water_instances_sliced(&keys, &mut heights, |dir| planet.height(dir.to_array(), radius)).await;
        let build = match tiles.update(&instances, radius, position) {
            TileChange::None => WaterBuild::Unchanged,
            TileChange::Rebuild => WaterBuild::Mesh(water_mesh_asset(build_slot_mesh(tiles.slots(), radius, tiles.anchor()))),
            TileChange::Write(writes) => WaterBuild::Tiles(writes),
        };
        (build, tiles, heights)
    }));
});
}

fn finish_water(
    mut commands: Commands,
    handle: Res<WaterMaterialHandle>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surface: ResMut<WaterSurface>,
    mut streamer: ResMut<WaterStreamer>,
    mut writes: ResMut<WaterTileWrites>,
) {
    crate::frame_clock::timed(6, || {
    let Some(task) = streamer.pending.as_mut() else { return };
    let Some((build, tiles, heights)) = check_ready(task) else { return };
    streamer.pending = None;
    streamer.heights = heights;
    streamer.tiles = tiles;
    surface.origin = streamer.tiles.anchor();
    let mesh = match build {
        WaterBuild::Unchanged => return,
        WaterBuild::Tiles(tiles) => {
            writes.tiles.extend(tiles);
            return;
        }
        WaterBuild::Mesh(mesh) => mesh,
    };
    writes.tiles.clear();
    writes.replaced = true;
    match streamer.live.as_ref() {
        Some(live) => {
            let _ = meshes.insert(live, mesh);
        }
        None => {
            let live = meshes.add(mesh);
            commands.spawn((Mesh3d(live.clone()), MeshMaterial3d(handle.0.clone()), Transform::IDENTITY, NoFrustumCulling));
            writes.mesh = Some(live.id());
            streamer.live = Some(live);
        }
    }
});
}

fn update_params(
    frame: Res<WaterFrame>,
    origin: Res<FloatingOrigin>,
    surface: Res<WaterSurface>,
    clock: Res<WaterClock>,
    ocean: Res<WaterOcean>,
    mean: Res<SeaMean>,
    camera: Query<(&Transform, &Camera), With<Camera3d>>,
    sun: Query<&GlobalTransform, With<DirectionalLight>>,
    mut buffer: ResMut<WaterParamsBuffer>,
) {
    crate::frame_clock::timed(7, || {
    let Ok((transform, camera)) = camera.single() else { return };
    let current = buffer.current;
    let sun_forward = sun.single().map_or(-current.sun_dir, |sun| sun.forward().as_vec3());
    let viewport = camera.physical_viewport_size().map_or(Vec2::ONE, |size| size.as_vec2());
    let mut params = framed(current, &frame, &origin, transform.translation, sun_forward, surface.origin, viewport);
    params.time = clock.0;
    params.amp = ocean.amplitude as f32;
    params.choppy = ocean.choppiness as f32;
    params.foam = ocean.foam as f32;
    params.sea_mean = mean.value.unwrap_or_default() as f32;
    if params != current {
        buffer.write(params);
    }
});
}

fn add_screen_space_transmission(mut commands: Commands, cameras: Query<Entity, (With<Camera3d>, Without<ScreenSpaceTransmission>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(ScreenSpaceTransmission::default());
    }
}

fn insert_material(mut commands: Commands, mut materials: ResMut<Assets<WaterMaterial>>, mut buffers: ResMut<Assets<ShaderBuffer>>) {
    let params = WaterParams::default();
    let handle = buffers.add(water_params_buffer(&params));
    commands.insert_resource(WaterParamsBuffer { handle: handle.clone(), current: params });
    commands.insert_resource(WaterMaterialHandle(materials.add(WaterMaterial { params: handle, key: WaterKey::default() })));
}

pub struct WaterPipelinePlugin;

impl Plugin for WaterPipelinePlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(WATER_SHADER.id(), water_shader());
        }
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        app.add_plugins((MaterialPlugin::<WaterMaterial>::default(), ExtractResourcePlugin::<WaterParamsBuffer>::default())).add_systems(Startup, insert_material)
            .add_systems(Update, add_screen_space_transmission);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .init_resource::<WaterTileWrites>()
                .add_systems(ExtractSchedule, extract_tile_writes)
                .add_systems(Render, (write_water_params, upload_tile_writes).in_set(RenderSystems::PrepareResources));
        }
    }
}

pub struct WaterPlugin {
    pub planet: Arc<Planet>,
    pub config: QuadtreeConfig,
    pub centre: DVec3,
}

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        let ocean = WaterOcean::default();
        app.add_plugins(WaterPipelinePlugin)
            .insert_resource(WaterFrame { centre: self.centre, radius: self.config.radius })
            .insert_resource(Source { planet: self.planet.clone(), radius: self.config.radius })
            .insert_resource(SeaMean { baking: None, value: None })
            .insert_resource(ocean)
            .init_resource::<FloatingOrigin>()
            .init_resource::<WaterClock>()
            .init_resource::<WaterSurface>()
            .init_resource::<WaterStreamer>()
            .init_resource::<WaterTileWrites>()
            .add_systems(Startup, spawn_sea_mean)
            .add_systems(Update, (tick_clock, poll_sea_mean, start_water, finish_water, update_params).chain().after(rebase_system));
    }
}
