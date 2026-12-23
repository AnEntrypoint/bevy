mod assets;
pub use assets::TREE_SAMPLE_MODE;
mod budget;
mod coverage;
mod gpu;
#[cfg(test)]
mod tests;

pub use assets::{TreeAssets, TreeLook};
pub use budget::TextureBudget;

use crate::planet_sky::air;
use crate::planet_veg::gpu::buffers::{VegBounds, VegGpuConfig};
use crate::planet_veg::gpu::draw::{VegDrawSet, VegMaterial, insert_veg_shader, veg_mesh};
use crate::planet_veg::living::{TREE_LEAN, living_source, plain_source};
use assets::build_tree_assets_sliced;
use crate::planet_lod::yield_slice::{background, timed_bake};
use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::renderer::RenderGraph;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::shader::Shader;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use crate::refusal::Refusal;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const TREE_SHADER: Handle<Shader> = uuid_handle!("3f6a0d9e-71c2-4b58-a1d4-5e9c8b2f7a13");
const IMPOSTOR_SHADER: Handle<Shader> = uuid_handle!("b24e7c51-08d3-4f96-9c2a-6d1f3e5a8b70");
const CAPTURE_SHADER: Handle<Shader> = uuid_handle!("c97d15a3-4e60-4b2f-8a71-0f3d6c9e2b58");
const TREE_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_tree_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_tree_material.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_tree.wgsl"),
);
const IMPOSTOR_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_tree_common.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_octahedral.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_impostor.wgsl"),
);
const CAPTURE_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/planet/vegetation_octahedral.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_tree_material.wgsl"),
    include_str!("../../../../assets/shaders/planet/vegetation_capture.wgsl"),
);
const SWAY_ROOM: f32 = 1.35;
const TREE_SHADER_PATH: &str = "shaders/planet/vegetation_tree.wgsl";
const IMPOSTOR_SHADER_PATH: &str = "shaders/planet/vegetation_impostor.wgsl";
const CAPTURE_SHADER_PATH: &str = "shaders/planet/vegetation_capture.wgsl";

#[derive(Clone, Debug)]
pub struct TreesRenderPlugin {
    pub directory: PathBuf,
    pub budget: TextureBudget,
    pub look: TreeLook,
    pub bake_atlas: bool,
}

const VEGETATION_SUBDIR: &str = "assets/planet/vegetation";

#[cfg(target_arch = "wasm32")]
fn vegetation_directory() -> PathBuf {
    PathBuf::from(VEGETATION_SUBDIR)
}

#[cfg(not(target_arch = "wasm32"))]
fn vegetation_directory() -> PathBuf {
    let in_repository = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(VEGETATION_SUBDIR);
    if in_repository.is_dir() { in_repository } else { PathBuf::from(VEGETATION_SUBDIR) }
}

impl Default for TreesRenderPlugin {
    fn default() -> Self {
        Self { directory: vegetation_directory(), budget: TextureBudget::default(), look: TreeLook::default(), bake_atlas: true }
    }
}

#[derive(Resource, Clone, Default)]
pub struct TreesWitness {
    pub loaded: Arc<AtomicBool>,
    pub baked: Arc<AtomicBool>,
    pub refusal: Arc<Mutex<Option<Refusal>>>,
    pub bake_state: Arc<Mutex<String>>,
}

#[derive(Resource, ExtractResource, Clone)]
#[extract_app(RenderApp)]
pub struct TreeRenderData {
    pub assets: Arc<TreeAssets>,
    pub bake_atlas: bool,
}

#[derive(Resource)]
struct TreeRenderDataNextFrame(TreeRenderData);

fn publish_tree_data(mut commands: Commands, pending: Option<Res<TreeRenderDataNextFrame>>, witness: Res<TreesWitness>) {
    let Some(pending) = pending else { return };
    commands.insert_resource(pending.0.clone());
    commands.remove_resource::<TreeRenderDataNextFrame>();
    witness.loaded.store(true, Ordering::SeqCst);
}

#[derive(Resource)]
struct TreeLoad {
    task: Task<Result<TreeAssets, Refusal>>,
    bake_atlas: bool,
}

fn tree_material() -> VegMaterial {
    VegMaterial { shader: TREE_SHADER, vertex_entry: "vs_tree", fragment_entry: "fs_tree", group2: Some(gpu::material_layout()), cull_back: false }
}

#[cfg(test)]
fn tree_probe_material() -> VegMaterial {
    VegMaterial { vertex_entry: "vs_tree_probe", fragment_entry: "fs_tree_probe", ..tree_material() }
}

fn impostor_material() -> VegMaterial {
    VegMaterial { shader: IMPOSTOR_SHADER, vertex_entry: "vs_impostor", fragment_entry: "fs_impostor", group2: Some(gpu::impostor_layout()), cull_back: false }
}

fn tier_mesh(geometry: &assets::MergedGeometry) -> Mesh {
    veg_mesh(geometry.positions.clone(), geometry.normals.clone(), geometry.uvs.clone(), geometry.indices.clone())
}

fn corner_quad() -> Mesh {
    veg_mesh(vec![[-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.5, 0.5, 0.0], [-0.5, 0.5, 0.0]], vec![[0.0, 0.0, 1.0]; 4], vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], vec![0, 1, 2, 0, 2, 3])
}

fn spawn_tree_draws(mut commands: Commands, assets: &TreeAssets, config: &VegGpuConfig, meshes: &mut Assets<Mesh>, bounds: &mut VegBounds) {
    let species_meshes: Vec<[Handle<Mesh>; 3]> = assets.tiers.iter().map(|tiers| tiers.each_ref().map(|geometry| meshes.add(tier_mesh(geometry)))).collect();
    let species_count = config.tree_species;
    let room = if config.living { SWAY_ROOM } else { 1.0 };
    bounds.tree_geometry = (0..config.tree_geo_count())
        .map(|geometry| {
            let [x, y, z, radius] = assets.spheres[(geometry % species_count) as usize];
            [x, y, z, radius * room]
        })
        .collect();
    bounds.impostor_dims = assets.spheres.clone();
    let species_edges: Vec<[f32; 3]> = assets.tiers.iter().map(|tiers| tiers.each_ref().map(|tier| tier.mean_edge_m())).collect();
    bounds.tree_tier_edges = (0..config.tree_geo_count()).map(|geometry| species_edges[(geometry % species_count) as usize]).collect();
    for geometry in 0..config.tree_geo_count() {
        let species = (geometry % species_count) as usize;
        commands.spawn(VegDrawSet::tree(config, geometry, species_meshes[species].clone(), tree_material()));
    }
    commands.spawn(VegDrawSet::impostor(config, meshes.add(corner_quad()), impostor_material()));
}

fn finish_load(mut commands: Commands, load: Option<ResMut<TreeLoad>>, config: Res<VegGpuConfig>, mut meshes: ResMut<Assets<Mesh>>, mut bounds: ResMut<VegBounds>, witness: Res<TreesWitness>, frames: Option<Res<bevy::diagnostic::FrameCount>>) {
    if frames.is_some_and(|frames| frames.0 == 0) {
        return;
    }
    let Some(mut load) = load else { return };
    let Some(result) = future::block_on(future::poll_once(&mut load.task)) else { return };
    commands.remove_resource::<TreeLoad>();
    match result {
        Ok(assets) if assets.species_count() as u32 == config.tree_species => {
            spawn_tree_draws(commands.reborrow(), &assets, &config, &mut meshes, &mut bounds);
            commands.insert_resource(TreeRenderDataNextFrame(TreeRenderData { assets: Arc::new(assets), bake_atlas: load.bake_atlas }));
        }
        Ok(assets) => *witness.refusal.lock().unwrap() = Some(Refusal { name: "tree-species-count", message: format!("{} species loaded for {} configured", assets.species_count(), config.tree_species) }),
        Err(refusal) => *witness.refusal.lock().unwrap() = Some(refusal),
    }
}

impl Plugin for TreesRenderPlugin {
    fn build(&self, app: &mut App) {
        let living = app.world().get_resource::<VegGpuConfig>().is_some_and(|config| config.living);
        let drawn = |source: &str| if living { living_source(source, &[TREE_LEAN]) } else { plain_source(source) };
        insert_veg_shader(app, &TREE_SHADER, drawn(TREE_SOURCE), TREE_SHADER_PATH);
        insert_veg_shader(app, &IMPOSTOR_SHADER, drawn(IMPOSTOR_SOURCE), IMPOSTOR_SHADER_PATH);
        insert_veg_shader(app, &CAPTURE_SHADER, air::variant(CAPTURE_SOURCE, living), CAPTURE_SHADER_PATH);
        let (directory, budget, look) = (self.directory.clone(), self.budget, self.look);
        let build = async move {
            let mut assets = build_tree_assets_sliced(&directory, budget, look).await?;
            if living {
                assets.leaf = coverage::keep_leaf_coverage(assets.leaf, &assets.materials).await;
            }
            Ok::<TreeAssets, Refusal>(assets)
        };
        let task = AsyncComputeTaskPool::get_or_init(Default::default).spawn(background(async move { timed_bake("treeTextures", build).await }));
        let witness = TreesWitness::default();
        app.insert_resource(TreeLoad { task, bake_atlas: self.bake_atlas })
            .insert_resource(witness.clone())
            .add_plugins(ExtractResourcePlugin::<TreeRenderData>::default())
            .add_systems(Update, (publish_tree_data, finish_load).chain());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .insert_resource(witness)
            .add_systems(Render, (gpu::create_tree_gpu, gpu::upload_tree_layers, gpu::write_impostor_params).chain().in_set(RenderSystems::PrepareResources))
            .add_systems(RenderGraph, gpu::run_atlas_bake.before(camera_driver));
    }
}
