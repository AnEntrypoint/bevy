use super::surface::SandMesh;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_material::terrain::{TERM_SKIP, TerrainFrame, TerrainFrameTerms, TerrainMaterial, TerrainParams, framed};
use crate::planet_sky::air::{self, PlanetAir};
use crate::planet_sky::lut::sampling_source;
use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::mesh::{Indices, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::platform::collections::HashSet;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::mesh::RenderMesh;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::encase::StorageBuffer;
use bevy::render::render_resource::{
    AsBindGroup, BufferId, CachedPipelineState, PipelineCache, PipelineDescriptor, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, VertexFormat,
};
use bevy::render::renderer::RenderQueue;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::{Shader, ShaderDefVal, ShaderRef};
use std::sync::{Arc, Mutex, MutexGuard};
use std::sync::atomic::{AtomicBool, Ordering};

const FRAGMENT_SHADER: Handle<Shader> = uuid_handle!("c1f4a7d2-6b38-4e05-9d71-2a8e5c3b0f64");
const VERTEX_SHADER: Handle<Shader> = uuid_handle!("48e0b9c5-1d72-4f3a-8a96-7b5d0e2c9f13");
const PREPASS_SHADER: Handle<Shader> = uuid_handle!("b7263e1a-95fc-4d08-a4b1-e60c8d39f572");
pub const LID_SHADER: Handle<Shader> = uuid_handle!("d92c5f08-3ae7-4b61-8c1d-54f7a0b6e839");
const FRAGMENT_PATH: &str = "shaders/planet/sand_fragment.wesl";
const VERTEX_PATH: &str = "shaders/planet/sand_vertex.wesl";
const PREPASS_PATH: &str = "shaders/planet/sand_prepass.wesl";
const TERRAIN: &str = include_str!("../../../../assets/shaders/planet/terrain_material.wesl");
const FRAME: &str = include_str!("../../../../assets/shaders/planet/sand_frame.wesl");
const POINT: &str = include_str!("../../../../assets/shaders/planet/sand_point.wesl");
const VERTEX: &str = include_str!("../../../../assets/shaders/planet/sand_vertex.wesl");
const PREPASS: &str = include_str!("../../../../assets/shaders/planet/sand_prepass.wesl");
const DUG: &str = include_str!("../../../../assets/shaders/planet/sand_dug.wesl");
const LUT_BINDINGS: [u32; 3] = [105, 106, 107];
const DUG_IMPORTS: &str = "import bevy_pbr::render::{
    mesh_view_bindings::lights,
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
};
";
pub const SPLICES: [[&str; 2]; 5] = [
    ["return FrameTerms(terrain.planet_center, terrain.skip, terrain.tex_cam_frac, terrain.sun_dir);", "return FrameTerms(sand.planet_center, sand.skip, sand.tex_cam_frac, sand.sun_dir);"],
    ["let slope = 1.0 - max(0.0, dot(n, dir0));", "let slope = 1.0 - max(0.0, dot(undug_slope_normal(in, dir0), dir0));\n    let dug = dug_sand(in, rel, px_world, dir0);"],
    ["* mix(1.0, WET_DARKEN, wet);", "* mix(1.0, WET_DARKEN, wet) * dug.tone;"],
    ["let n_relief = select(n, normalize(dir0 + (n - dir0) * terrain.relief_shade), terrain.relief_shade > 1.0);", "let n_relief = dug_relief(n, dir0, in, dug);"],
    ["legacy_lit(pbr_input.material.base_color.rgb, pbr_input.N, dir0)", "dug_lit(pbr_input.material.base_color.rgb, pbr_input.N, dir0, in, dug)"],
];

const PLAIN_END: &str = "    share: f32,\n}";
const LIVING_END: &str = "    share: f32,\n    air: PlanetAir,\n}";
const SHADE_BY_VERTEX: &str = "return select(in.uv_b.y, 1.0, in.uv_b.y < 0.0);";
const SHADE_BY_PIXEL: &str = "return air_shade(in.world_position.xyz);";

pub const COARSE: MeshVertexAttribute = MeshVertexAttribute::new("SandCoarse", 0x5a4d_0001, VertexFormat::Float32x4);
pub const FACING_BEFORE: MeshVertexAttribute = MeshVertexAttribute::new("SandFacingBefore", 0x5a4d_0002, VertexFormat::Float32x3);
pub const FACING_AFTER: MeshVertexAttribute = MeshVertexAttribute::new("SandFacingAfter", 0x5a4d_0003, VertexFormat::Float32x3);
pub const AFTER_AND_FRESH: MeshVertexAttribute = MeshVertexAttribute::new("SandAfterAndFresh", 0x5a4d_0004, VertexFormat::Float32x2);

pub type SandMaterial = ExtendedMaterial<TerrainMaterial, SandExtension>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct SandExtension {
    #[storage(110, read_only)]
    pub frame: Handle<ShaderBuffer>,
}

pub fn fragment_source(living: bool) -> String {
    let [transmittance, scattering, sampler] = LUT_BINDINGS;
    let spliced = SPLICES.iter().fold(air::variant(TERRAIN, living), |source, [from, to]| source.replace(from, to));
    let sampling = sampling_source("constants::MATERIAL_BIND_GROUP", transmittance, scattering, sampler);
    if living {
        let shaded = spliced.replace(SHADE_BY_VERTEX, SHADE_BY_PIXEL);
        return [DUG_IMPORTS, &shaded, "\n", &sampling, &FRAME.replace(PLAIN_END, LIVING_END), "\n", &air::carried("sand"), DUG].concat();
    }
    [DUG_IMPORTS, &spliced, "\n", &sampling, FRAME, DUG].concat()
}

pub fn vertex_source() -> String {
    [VERTEX, FRAME, POINT].concat()
}

pub fn prepass_source() -> String {
    [PREPASS, FRAME, POINT].concat()
}

impl MaterialExtension for SandExtension {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(VERTEX_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(FRAGMENT_SHADER)
    }

    fn prepass_vertex_shader() -> ShaderRef {
        ShaderRef::Handle(PREPASS_SHADER)
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            Mesh::ATTRIBUTE_UV_1.at_shader_location(3),
            COARSE.at_shader_location(8),
            FACING_BEFORE.at_shader_location(9),
            FACING_AFTER.at_shader_location(10),
            AFTER_AND_FRESH.at_shader_location(11),
        ])?];
        let in_prepass: ShaderDefVal = "PREPASS_PIPELINE".into();
        if !descriptor.vertex.shader_defs.contains(&in_prepass) {
            descriptor.vertex.shader_defs.push("VERTEX_COLORS".into());
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment.shader_defs.push("VERTEX_COLORS".into());
            }
        }
        Ok(())
    }
}

pub fn mesh_asset(mesh: SandMesh) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, mesh.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, mesh.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, mesh.climate)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, mesh.height_and_before)
        .with_inserted_attribute(COARSE, mesh.coarse)
        .with_inserted_attribute(FACING_BEFORE, mesh.facing_before)
        .with_inserted_attribute(FACING_AFTER, mesh.facing_after)
        .with_inserted_attribute(AFTER_AND_FRESH, mesh.after_and_fresh)
        .with_inserted_indices(Indices::U32(mesh.indices))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct SandFrame {
    pub planet_center: Vec3,
    pub skip: u32,
    pub tex_cam_frac: Vec3,
    pub morph_clock: f32,
    pub sun_dir: Vec3,
    pub share: f32,
}

impl SandFrame {
    pub fn seen(frame: &TerrainFrame, origin: &FloatingOrigin, camera_local: Vec3, sun_forward: Vec3, morph_clock: f32, share: f32) -> SandFrame {
        let terms = framed(TerrainParams::default(), frame, origin, camera_local, sun_forward);
        SandFrame { planet_center: terms.planet_center, skip: u32::from(TERM_SKIP.load(Ordering::Relaxed)), tex_cam_frac: terms.tex_cam_frac, morph_clock, sun_dir: terms.sun_dir, share }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut buffer = StorageBuffer::new(Vec::new());
        buffer.write(self).expect("the sand frame encodes");
        buffer.into_inner()
    }
}

#[derive(Resource, ExtractResource, Clone)]
#[extract_app(RenderApp)]
pub struct SandLook {
    pub material: Handle<SandMaterial>,
    pub buffer: Handle<ShaderBuffer>,
    pub frame: SandFrame,
}

fn still_params(material: &TerrainMaterial) -> TerrainParams {
    TerrainFrameTerms::default().applied(material.extension.params)
}

fn same_look(a: &TerrainMaterial, b: &TerrainMaterial) -> bool {
    let handles = |material: &TerrainMaterial| {
        let extension = &material.extension;
        [&extension.albedo, &extension.normals, &extension.transmittance, &extension.scattering, &extension.heights].map(Handle::id)
    };
    still_params(a) == still_params(b) && handles(a) == handles(b) && a.extension.key == b.extension.key
}

pub fn dress(look: Option<&SandLook>, terrain: &TerrainMaterial, materials: &mut Assets<SandMaterial>, buffers: &mut Assets<ShaderBuffer>) -> Option<SandLook> {
    let stilled = || {
        let mut base = terrain.clone();
        base.extension.params = still_params(terrain);
        base
    };
    match look {
        Some(look) => {
            if materials.get(&look.material).is_some_and(|worn| !same_look(&worn.base, terrain))
                && let Some(mut worn) = materials.get_mut(&look.material)
            {
                worn.base = stilled();
            }
            None
        }
        None => {
            let frame = SandFrame::default();
            let mut bytes = frame.bytes();
            bytes.resize(bytes.len() + air::carried_bytes(), 0);
            let mut buffer = ShaderBuffer::new(bytes, RenderAssetUsages::default());
            buffer.label = "sand_frame".into();
            let buffer = buffers.add(buffer);
            let material = materials.add(ExtendedMaterial { base: stilled(), extension: SandExtension { frame: buffer.clone() } });
            Some(SandLook { material, buffer, frame })
        }
    }
}

fn write_frame(
    look: Res<SandLook>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    felt: Option<Res<PlanetAir>>,
    queue: Res<RenderQueue>,
    mut written: Local<Option<(BufferId, SandFrame)>>,
) {
    let Some(gpu) = buffers.get(&look.buffer) else { return };
    if let Some(felt) = felt.filter(|_| air::enabled()) {
        air::write_carried(&queue, Some(gpu), SandFrame::min_size().get(), &felt);
    }
    let state = (gpu.buffer.id(), look.frame);
    if written.as_ref() != Some(&state) {
        queue.write_buffer(&gpu.buffer, 0, &look.frame.bytes());
        *written = Some(state);
    }
}

#[derive(Default)]
struct Warmth {
    wanted: AtomicBool,
    ready: AtomicBool,
}

#[derive(Resource, Clone, Default)]
pub struct SandWarm(Arc<Warmth>);

impl SandWarm {
    pub fn ask(&self) {
        self.0.wanted.store(true, Ordering::Relaxed);
    }

    pub fn ready(&self) -> bool {
        self.0.ready.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub fn pretend(&self) {
        self.0.ready.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Awaited {
    tracked: bool,
    waiting: HashSet<AssetId<Mesh>>,
    arrived: HashSet<AssetId<Mesh>>,
}

#[derive(Resource, Clone, Default)]
pub struct SandArrivals(Arc<Mutex<Awaited>>);

impl SandArrivals {
    fn held(&self) -> MutexGuard<'_, Awaited> {
        self.0.lock().expect("the sand mesh arrivals")
    }

    pub fn track(&self) {
        self.held().tracked = true;
    }

    pub fn watch(&self, mesh: AssetId<Mesh>) {
        self.held().waiting.insert(mesh);
    }

    pub fn has(&self, mesh: AssetId<Mesh>) -> bool {
        let held = self.held();
        !held.tracked || held.arrived.contains(&mesh)
    }

    pub fn forget(&self, mesh: AssetId<Mesh>) {
        let mut held = self.held();
        held.waiting.remove(&mesh);
        held.arrived.remove(&mesh);
    }

    fn receive(&self, is_uploaded: impl Fn(&AssetId<Mesh>) -> bool) {
        let mut held = self.held();
        let Awaited { waiting, arrived, .. } = &mut *held;
        waiting.retain(|mesh| {
            let uploaded = is_uploaded(mesh);
            if uploaded {
                arrived.insert(*mesh);
            }
            !uploaded
        });
    }

    #[cfg(test)]
    pub fn pretend_one(&self, uploaded: AssetId<Mesh>) {
        self.receive(|mesh| *mesh == uploaded);
    }

    #[cfg(test)]
    pub fn pretend_all(&self) {
        self.receive(|_| true);
    }
}

pub struct Layered {
    entity: Entity,
    mesh: AssetId<Mesh>,
    older: Vec<(Entity, AssetId<Mesh>)>,
}

impl Layered {
    pub fn new(entity: Entity, mesh: AssetId<Mesh>, arrivals: &SandArrivals) -> Layered {
        arrivals.watch(mesh);
        Layered { entity, mesh, older: Vec::new() }
    }

    pub fn mesh(&self) -> AssetId<Mesh> {
        self.mesh
    }

    pub fn has_arrived(&self, arrivals: &SandArrivals) -> bool {
        arrivals.has(self.mesh)
    }

    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.older.iter().map(|(entity, _)| *entity).chain([self.entity])
    }

    pub fn cover(&mut self, entity: Entity, mesh: AssetId<Mesh>, arrivals: &SandArrivals) {
        arrivals.watch(mesh);
        self.older.push((std::mem::replace(&mut self.entity, entity), std::mem::replace(&mut self.mesh, mesh)));
    }

    pub fn drop_older(&mut self, commands: &mut Commands, arrivals: &SandArrivals) {
        for (entity, mesh) in self.older.drain(..) {
            commands.entity(entity).despawn();
            arrivals.forget(mesh);
        }
    }

    pub fn settle(&mut self, commands: &mut Commands, arrivals: &SandArrivals) {
        if !self.older.is_empty() && self.has_arrived(arrivals) {
            self.drop_older(commands, arrivals);
        }
    }

    pub fn remove(mut self, commands: &mut Commands, arrivals: &SandArrivals) {
        self.drop_older(commands, arrivals);
        commands.entity(self.entity).despawn();
        arrivals.forget(self.mesh);
    }
}

fn awaits_meshes(arrivals: Res<SandArrivals>) -> bool {
    !arrivals.held().waiting.is_empty()
}

fn receive_meshes(arrivals: Res<SandArrivals>, meshes: Res<RenderAssets<RenderMesh>>, allocator: Res<MeshAllocator>) {
    arrivals.receive(|mesh| meshes.get(*mesh).is_some() && allocator.mesh_vertex_slice(mesh).is_some() && allocator.mesh_index_slice(mesh).is_some());
}

fn warming(warm: Res<SandWarm>) -> bool {
    warm.0.wanted.load(Ordering::Relaxed) && !warm.ready()
}

fn watch_pipelines(warm: Res<SandWarm>, cache: Res<PipelineCache>) {
    let mut drawn = false;
    for pipeline in cache.pipelines() {
        let PipelineDescriptor::RenderPipelineDescriptor(descriptor) = &pipeline.descriptor else { continue };
        let shader = descriptor.vertex.shader.id();
        if ![VERTEX_SHADER.id(), PREPASS_SHADER.id(), LID_SHADER.id()].contains(&shader) {
            continue;
        }
        if !matches!(pipeline.state, CachedPipelineState::Ok(_)) {
            return;
        }
        drawn |= shader == VERTEX_SHADER.id();
    }
    warm.0.ready.store(drawn, Ordering::Relaxed);
}

pub struct SandMaterialPlugin;

impl Plugin for SandMaterialPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(FRAGMENT_SHADER.id(), Shader::from_wesl(fragment_source(air::enabled()), FRAGMENT_PATH));
            let _ = shaders.insert(VERTEX_SHADER.id(), Shader::from_wesl(vertex_source(), VERTEX_PATH));
            let _ = shaders.insert(PREPASS_SHADER.id(), Shader::from_wesl(prepass_source(), PREPASS_PATH));
        }
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        let warm = SandWarm::default();
        let arrivals = SandArrivals::default();
        app.insert_resource(warm.clone()).insert_resource(arrivals.clone()).add_plugins((MaterialPlugin::<SandMaterial>::default(), ExtractResourcePlugin::<SandLook>::default()));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            arrivals.track();
            render
                .insert_resource(warm)
                .insert_resource(arrivals)
                .add_systems(Render, receive_meshes.run_if(awaits_meshes).in_set(RenderSystems::Cleanup))
                .add_systems(Render, write_frame.run_if(resource_exists::<SandLook>).in_set(RenderSystems::PrepareResources))
                .add_systems(Render, watch_pipelines.run_if(warming).in_set(RenderSystems::Cleanup));
        } else {
            app.world().resource::<SandWarm>().0.ready.store(true, Ordering::Relaxed);
        }
    }
}
