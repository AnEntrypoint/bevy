use super::gpu::{FIELDS, ShoreAssets, ShoreTier};
use super::source::ShoreSources;
use super::window::ShoreWindow;
use crate::planet_water::surface::{WaterMaterial, WaterParamsBuffer};
use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::{Shader, ShaderRef};

pub const CUT_SHADER: Handle<Shader> = uuid_handle!("5f2d90c8-71ab-4e6f-93d4-0c8a1be7f352");
pub const SHEET_SHADER: Handle<Shader> = uuid_handle!("e83b1a6d-4f07-4c59-b2e8-96d17fa0c435");
pub const SPRAY_SHADER: Handle<Shader> = uuid_handle!("27c6f4be-d835-41a0-8b9f-e14a5c3d7096");
const CUT_SHADER_PATH: &str = "shaders/planet/shore_cut.wgsl";
const SHEET_SHADER_PATH: &str = "shaders/planet/shore_sheet.wgsl";
const SPRAY_SHADER_PATH: &str = "shaders/planet/shore_spray.wgsl";
pub const CUT_ENTRIES: [&str; 2] = ["water_vertex", "shored_sea_fragment"];
pub const SHEET_ENTRIES: [&str; 2] = ["shore_vertex", "shore_fragment"];
pub const SPRAY_ENTRIES: [&str; 2] = ["spray_vertex", "spray_fragment"];

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct CutSeaMaterial {
    #[storage(0, read_only)]
    pub water: Handle<ShaderBuffer>,
    #[storage(1, read_only)]
    pub shore: Handle<ShaderBuffer>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ShoreSheetMaterial {
    #[storage(0, read_only)]
    pub water: Handle<ShaderBuffer>,
    #[storage(1, read_only)]
    pub shore: Handle<ShaderBuffer>,
    #[texture(2, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub bed: Handle<Image>,
    #[texture(3, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub surface: Handle<Image>,
    #[texture(4, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub foam: Handle<Image>,
    #[texture(5, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub trail: Handle<Image>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ShoreSprayMaterial {
    #[storage(0, read_only)]
    pub water: Handle<ShaderBuffer>,
    #[storage(1, read_only)]
    pub shore: Handle<ShaderBuffer>,
    #[storage(2, read_only)]
    pub spray: Handle<ShaderBuffer>,
}

fn entered(descriptor: &mut RenderPipelineDescriptor, entries: [&'static str; 2]) {
    descriptor.primitive.cull_mode = None;
    descriptor.vertex.entry_point = Some(entries[0].into());
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.entry_point = Some(entries[1].into());
    }
}

impl Material for CutSeaMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(CUT_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(CUT_SHADER)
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
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        entered(descriptor, CUT_ENTRIES);
        Ok(())
    }
}

impl Material for ShoreSheetMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(SHEET_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SHEET_SHADER)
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
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        entered(descriptor, SHEET_ENTRIES);
        Ok(())
    }
}

impl Material for ShoreSprayMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(SPRAY_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SPRAY_SHADER)
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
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
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        entered(descriptor, SPRAY_ENTRIES);
        Ok(())
    }
}

const STRIP_QUADS: usize = 7;

pub fn sheet_mesh(quads: u32) -> Mesh {
    let span = 2.0 / quads as f32;
    let side = quads + 1;
    let at = |step: u32| step as f32 * span - 1.0;
    let positions: Vec<[f32; 3]> = (0..side).flat_map(|y| (0..side).map(move |x| [at(x), at(y), span])).collect();
    let nearest = |step: u32| {
        let (low, high) = (at(step), at(step + 1));
        if low > 0.0 { low } else if high < 0.0 { -high } else { 0.0 }
    };
    let mut indices = Vec::with_capacity((quads * quads * 6) as usize);
    for first in (0..quads).step_by(STRIP_QUADS) {
        for y in 0..quads {
            for x in first..quads.min(first + STRIP_QUADS as u32) {
                if nearest(x).hypot(nearest(y)) > 1.0 {
                    continue;
                }
                let a = y * side + x;
                let (b, c, d) = (a + 1, a + side, a + side + 1);
                indices.extend(if (x + y) % 2 == 0 { [a, b, d, a, d, c] } else { [a, b, c, b, d, c] });
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions).with_inserted_indices(Indices::U32(indices))
}

pub fn spray_mesh(droplets: u32) -> Mesh {
    let positions: Vec<[f32; 3]> = (0..droplets).flat_map(|n| [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| [x, y, n as f32])).collect();
    let indices: Vec<u32> = (0..droplets).flat_map(|n| [0, 1, 2, 0, 2, 3].map(|corner| n * 4 + corner)).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions).with_inserted_indices(Indices::U32(indices))
}

fn unseen_sea_mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32; 3]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
}

#[derive(Component)]
pub struct ShoreDrawn;

#[derive(Component)]
pub struct CutSeaProbe;

#[derive(Resource)]
pub struct SheetLook(pub Handle<ShoreSheetMaterial>);

#[derive(Resource)]
pub struct CutSea(pub Handle<CutSeaMaterial>);

pub fn build(app: &mut App, sources: &ShoreSources) {
    {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        for (handle, source, path) in [(CUT_SHADER, &sources.cut, CUT_SHADER_PATH), (SHEET_SHADER, &sources.sheet, SHEET_SHADER_PATH), (SPRAY_SHADER, &sources.spray, SPRAY_SHADER_PATH)] {
            let _ = shaders.insert(handle.id(), Shader::from_wgsl(source.clone(), path));
        }
    }
    app.add_plugins((MaterialPlugin::<CutSeaMaterial>::default(), MaterialPlugin::<ShoreSheetMaterial>::default(), MaterialPlugin::<ShoreSprayMaterial>::default()));
}

pub fn spawn_drawn(world: &mut World, tier: ShoreTier) {
    let water = world.resource::<WaterParamsBuffer>().handle.clone();
    let assets = world.resource::<ShoreAssets>().clone();
    let (sheet, spray, unseen) = {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        (meshes.add(sheet_mesh(tier.sheet_quads())), meshes.add(spray_mesh(tier.droplets())), meshes.add(unseen_sea_mesh()))
    };
    let cut = world.resource_mut::<Assets<CutSeaMaterial>>().add(CutSeaMaterial { water: water.clone(), shore: assets.params.clone() });
    let sheet_look = world.resource_mut::<Assets<ShoreSheetMaterial>>().add(sheet_material(water.clone(), &assets));
    let spray_look = world.resource_mut::<Assets<ShoreSprayMaterial>>().add(ShoreSprayMaterial { water, shore: assets.params.clone(), spray: assets.spray.clone() });
    world.spawn((Mesh3d(sheet), MeshMaterial3d(sheet_look.clone()), Transform::IDENTITY, NoFrustumCulling, ShoreDrawn));
    world.spawn((Mesh3d(spray), MeshMaterial3d(spray_look), Transform::IDENTITY, NoFrustumCulling, ShoreDrawn));
    world.spawn((Mesh3d(unseen), MeshMaterial3d(cut.clone()), Transform::IDENTITY, NoFrustumCulling, CutSeaProbe));
    world.insert_resource(CutSea(cut));
    world.insert_resource(SheetLook(sheet_look));
}

pub fn sheet_material(water: Handle<ShaderBuffer>, assets: &ShoreAssets) -> ShoreSheetMaterial {
    let [bed, surface, foam, trail] = assets.drawn();
    ShoreSheetMaterial { water, shore: assets.params.clone(), bed, surface, foam, trail }
}

pub fn fit(wanted: bool, assets: &mut ShoreAssets, images: &mut Assets<Image>) -> bool {
    match (wanted, assets.held()) {
        (true, FIELDS) | (false, 0) => false,
        (true, _) => {
            assets.grow(images);
            assets.is_whole()
        }
        (false, _) => {
            assets.release();
            true
        }
    }
}

pub fn fit_fields(
    window: Res<ShoreWindow>,
    look: Option<Res<SheetLook>>,
    water: Option<Res<WaterParamsBuffer>>,
    mut assets: ResMut<ShoreAssets>,
    mut images: ResMut<Assets<Image>>,
    mut sheets: ResMut<Assets<ShoreSheetMaterial>>,
) {
    let (Some(look), Some(water)) = (look, water) else { return };
    let wanted = window.wants_fields();
    if assets.held() == if wanted { FIELDS } else { 0 } {
        return;
    }
    if fit(wanted, &mut assets, &mut images) {
        let _ = sheets.insert(look.0.id(), sheet_material(water.handle.clone(), &assets));
    }
}

pub fn cut_the_sea(commands: &mut Commands, cut: &CutSea, seas: &Query<Entity, With<MeshMaterial3d<WaterMaterial>>>, probes: &Query<Entity, With<CutSeaProbe>>) {
    for sea in seas {
        commands.entity(sea).remove::<MeshMaterial3d<WaterMaterial>>().insert(MeshMaterial3d(cut.0.clone()));
        for probe in probes {
            commands.entity(probe).despawn();
        }
    }
}
