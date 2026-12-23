use super::gpu::bands::shore_tables;
use super::gpu::buffers::{VegBounds, VegGpuConfig};
use super::gpu::draw::{CONTACT_ENTRY, VegDrawSet, VegMaterial, insert_veg_shader, veg_mesh};
use super::living::{ROCK_LEAN, living_source};
use super::rock_render::ROCK_SOURCE;
use super::shore::{CONTACT_SHADE, CREEPER, DRIFTWOOD, LEAF_LITTER, PALM, SEAWEED, SHELLS, THICKET, TUSSOCK};
use super::shore_mesh::{ShoreMesh, contact, creeper, driftwood, litter, palm, seaweed, shells, thicket, tussock};
use crate::planet_lod::guard::note_build;
use crate::planet_lod::yield_slice::{background, yield_slice};
use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::shader::Shader;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};

const PALM_TALLEST_M: f32 = 9.4;
const ROUNDED_OUT_MOST_M: [f32; 2] = [0.0066, 0.0019];

pub const SHORE_SHADER: Handle<Shader> = uuid_handle!("7c1f0e94-2b6d-4a35-8e07-d59b3f6a1c82");
pub const SHORE_SHADER_PATH: &str = "shaders/planet/vegetation_shore.wgsl";
const KEYS: &str = "shaders/planet/vegetation_shore.wgsl\t\n";
const SHORE_SOURCE: &str = include_str!("../../../../assets/shaders/planet/vegetation_shore.wgsl");

pub fn shore_source(config: &VegGpuConfig) -> String {
    living_source(ROCK_SOURCE, &[ROCK_LEAN, &shore_tables(config), SHORE_SOURCE])
}

pub fn build_shore_mesh(class: u32, far: bool) -> ShoreMesh {
    match class {
        PALM..THICKET => palm((class - PALM) as usize, far),
        THICKET..TUSSOCK => thicket((class - THICKET) as usize, far),
        TUSSOCK..CREEPER => tussock((class - TUSSOCK) as usize, far),
        CREEPER => creeper(),
        LEAF_LITTER => litter(),
        SEAWEED => seaweed(),
        SHELLS => shells(),
        DRIFTWOOD => driftwood(),
        _ => contact(),
    }
}

pub fn stands_round(class: u32) -> bool {
    (PALM..THICKET).contains(&class)
}

#[cfg(not(feature = "living"))]
pub(crate) async fn build_near(class: u32) -> ShoreMesh {
    build_shore_mesh(class, false)
}

#[cfg(feature = "living")]
pub(crate) async fn build_near(class: u32) -> ShoreMesh {
    use crate::planet_matter_view::{Geometry, Look, rounded_within, shore_kind};
    let ShoreMesh { positions, normals, uvs, indices, triangle_kinds, bounds } = build_shore_mesh(class, false);
    if !stands_round(class) {
        return ShoreMesh { positions, normals, uvs, indices, triangle_kinds, bounds };
    }
    yield_slice().await;
    let flat_sided = Geometry { positions, normals, uvs, indices };
    let Geometry { positions, normals, uvs, indices } = rounded_within(&flat_sided, Look::Shore(class), ROUNDED_OUT_MOST_M.map(|metres| metres / PALM_TALLEST_M)).await;
    let triangle_kinds = indices.chunks_exact(3).map(|triangle| shore_kind(uvs[triangle[0] as usize])).collect();
    ShoreMesh { positions, normals, uvs, indices, triangle_kinds, bounds }
}

fn material(class: u32, far: bool) -> VegMaterial {
    let (vertex_entry, fragment_entry) = match class {
        CONTACT_SHADE => ("vs_contact", CONTACT_ENTRY),
        LEAF_LITTER => ("vs_shore", "fs_shore_litter"),
        _ if far => ("vs_shore_far", "fs_shore"),
        _ => ("vs_shore", "fs_shore"),
    };
    VegMaterial { shader: SHORE_SHADER, vertex_entry, fragment_entry, group2: None, cull_back: false }
}

struct BuiltShore {
    near: ShoreMesh,
    far: Option<ShoreMesh>,
}

#[derive(Resource)]
struct ShoreBuild(Task<Vec<BuiltShore>>);

async fn build_shore(tiered: Vec<bool>) -> Vec<BuiltShore> {
    let mut built = Vec::with_capacity(tiered.len());
    for (class, tiered) in tiered.into_iter().enumerate() {
        note_build();
        let near = build_near(class as u32).await;
        yield_slice().await;
        built.push(BuiltShore { near, far: tiered.then(|| build_shore_mesh(class as u32, true)) });
        yield_slice().await;
    }
    built
}

fn start_shore(mut commands: Commands, config: Res<VegGpuConfig>) {
    let tiered = config.shore.iter().map(|band| band.far).collect();
    commands.insert_resource(ShoreBuild(AsyncComputeTaskPool::get().spawn(background(build_shore(tiered)))));
}

fn finish_shore(mut commands: Commands, config: Res<VegGpuConfig>, mut build: ResMut<ShoreBuild>, mut meshes: ResMut<Assets<Mesh>>, mut bounds: ResMut<VegBounds>) {
    let Some(built) = check_ready(&mut build.0) else { return };
    commands.remove_resource::<ShoreBuild>();
    let base = config.rock_base();
    bounds.set_rocks(base as usize, built.iter().map(|shore| shore.near.bounds));
    for (class, shore) in built.into_iter().enumerate() {
        let class = class as u32;
        let mut draw = |slot: u32, mesh: ShoreMesh, far: bool| {
            let mesh = meshes.add(veg_mesh(mesh.positions, mesh.normals, mesh.uvs, mesh.indices));
            commands.spawn(VegDrawSet::rock(slot, mesh, material(class, far)));
        };
        draw(base + class, shore.near, false);
        if let (Some(slot), Some(far)) = (config.far_slot(base + class), shore.far) {
            draw(slot, far, true);
        }
    }
}

pub struct ShoreRenderPlugin;

impl Plugin for ShoreRenderPlugin {
    fn build(&self, app: &mut App) {
        let source = shore_source(app.world().resource::<VegGpuConfig>());
        insert_veg_shader(app, &SHORE_SHADER, source, SHORE_SHADER_PATH);
        crate::pipeline_budget::warm_in_play(app, KEYS);
        app.add_systems(Startup, start_shore).add_systems(Update, finish_shore.run_if(resource_exists::<ShoreBuild>));
    }
}

#[cfg(test)]
mod tests;
