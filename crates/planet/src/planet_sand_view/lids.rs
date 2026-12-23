use super::SandView;
use super::material::{LID_SHADER, Layered, SandArrivals};
use super::pools::{PoolSurface, Rounds, middle_of_chunk};
use super::relief::Relief;
use crate::planet_living::Living;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_shore::gpu::{ShoreAssets, ShoreParams, shore_params_bytes};
use crate::planet_shore::source::{FRAME_WGSL, LOOK_WGSL};
use crate::planet_water::surface::{WaterParamsBuffer, water_mesh_asset};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::DVec3;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ColorWrites, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::{Shader, ShaderRef};
use jayzee_world::place::{ChunkKey, Ground, Place};
use jayzee_world::sand::{CELL_MM, CHUNK_CELLS, OFF_FACE_MM};
use jayzee_world::{flood, tide};
use std::collections::{BTreeMap, BTreeSet};

const LID_PATH: &str = "shaders/planet/sand_lid.wesl";
const LID: &str = include_str!("../../../../assets/shaders/planet/sand_lid.wesl");
pub const LID_ENTRIES: [&str; 2] = ["lid_vertex", "lid_fragment"];
const SHORE_CONSTANTS: [&str; 2] = ["SHORE_CUT_SHARE", "SHORE_FAR_SIDE_M"];
const LIFT_M: f64 = 0.008;
const TIDE_MARGIN_MM: i32 = 100;
const WIDEN_CELLS: i32 = 2;
const CHUNKS_PER_FRAME: usize = 2;
const BEFORE_ALL_WATER: f32 = -1.0e9;

pub fn lid_source() -> String {
    let constants = LOOK_WGSL.lines().filter(|line| SHORE_CONSTANTS.iter().any(|name| line.starts_with(&format!("const {name}:")))).collect::<Vec<_>>().join("\n");
    [LID, "\n", FRAME_WGSL, "\n", &constants, "\n"].concat()
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct LidMaterial {
    #[storage(0, read_only)]
    pub water: Handle<ShaderBuffer>,
    #[storage(1, read_only)]
    pub shore: Handle<ShaderBuffer>,
}

impl Material for LidMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(LID_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(LID_SHADER)
    }

    fn reads_view_transmission_texture(&self) -> bool {
        true
    }

    fn depth_bias(&self) -> f32 {
        BEFORE_ALL_WATER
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
        descriptor.primitive.cull_mode = None;
        descriptor.vertex.entry_point = Some(LID_ENTRIES[0].into());
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.entry_point = Some(LID_ENTRIES[1].into());
            for target in fragment.targets.iter_mut().flatten() {
                target.blend = None;
                target.write_mask = ColorWrites::empty();
            }
        }
        Ok(())
    }
}

#[derive(Resource)]
pub struct LidLook(pub Handle<LidMaterial>);

#[derive(Component)]
pub struct SandLid;

pub fn wear_lids(
    mut commands: Commands,
    look: Option<Res<LidLook>>,
    water: Option<Res<WaterParamsBuffer>>,
    shore: Option<Res<ShoreAssets>>,
    mut materials: ResMut<Assets<LidMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let (None, Some(water)) = (look, water) else { return };
    let shore = match shore {
        Some(shore) => shore.params.clone(),
        None => buffers.add(ShaderBuffer::new(shore_params_bytes(&ShoreParams::default()), RenderAssetUsages::default())),
    };
    commands.insert_resource(LidLook(materials.add(LidMaterial { water: water.handle.clone(), shore })));
}

pub fn lid_cells(relief: &Relief, ground: &dyn Ground, level_mm: i32, key: ChunkKey, joined: &[(u8, u8)]) -> BTreeSet<[i32; 2]> {
    let joined: BTreeSet<[i32; 2]> = joined.iter().map(|&(i, j)| [i32::from(i), i32::from(j)]).collect();
    let corner = key.origin();
    let floor_mm = |[i, j]: [i32; 2]| ground.height_mm(Place { face: key.face, u: corner.u + i * CELL_MM + CELL_MM / 2, v: corner.v + j * CELL_MM + CELL_MM / 2 });
    let above_the_sea = |floor_mm: i32| floor_mm != OFF_FACE_MM && floor_mm >= level_mm;
    let hollow: BTreeSet<[i32; 2]> = relief
        .hollows(key)
        .into_iter()
        .filter(|(cell, _)| !joined.contains(cell))
        .filter(|(cell, hollow_mm)| {
            let floor_mm = floor_mm(*cell);
            above_the_sea(floor_mm) && floor_mm + (*hollow_mm as i32) < level_mm + TIDE_MARGIN_MM
        })
        .map(|(cell, _)| cell)
        .collect();
    let near: BTreeSet<[i32; 2]> = hollow
        .iter()
        .flat_map(|&[i, j]| (-WIDEN_CELLS..=WIDEN_CELLS).flat_map(move |dj| (-WIDEN_CELLS..=WIDEN_CELLS).map(move |di| [i + di, j + dj])))
        .filter(|cell| !hollow.contains(cell) && !joined.contains(cell))
        .collect();
    let inside = |[i, j]: [i32; 2]| (0..CHUNK_CELLS).contains(&i) && (0..CHUNK_CELLS).contains(&j);
    let judged_elsewhere = |[i, j]: [i32; 2]| !inside([i, j]) && relief.hollow_mm(key.face, key.i * CHUNK_CELLS + i, key.j * CHUNK_CELLS + j) < 0.0;
    let widened: Vec<[i32; 2]> = near.into_iter().filter(|cell| !judged_elsewhere(*cell) && above_the_sea(floor_mm(*cell))).collect();
    hollow.into_iter().chain(widened).collect()
}

struct Standing {
    drawn: Layered,
    surface: PoolSurface,
    anchor: DVec3,
}

#[derive(Resource, Default)]
pub struct Lids {
    rounds: Rounds,
    standing: BTreeMap<ChunkKey, Standing>,
    behind: bool,
}

impl Lids {
    pub fn disturb<'a>(&mut self, changed: impl IntoIterator<Item = &'a ChunkKey>) {
        self.rounds.disturb(changed);
    }

    pub fn is_empty(&self) -> bool {
        self.rounds.is_empty() && self.standing.is_empty()
    }

    pub fn at_rest(&self) -> bool {
        !self.behind
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tend_lids(
    mut commands: Commands,
    living: Res<Living>,
    look: Option<Res<LidLook>>,
    time: Res<Time<Real>>,
    origin: Res<FloatingOrigin>,
    arrivals: Res<SandArrivals>,
    eye: Query<&Transform, (With<Camera3d>, Without<SandLid>)>,
    mut view: ResMut<SandView>,
    mut lids: ResMut<Lids>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut placed: Query<&mut Transform, With<SandLid>>,
) {
    let disturbed = std::mem::take(&mut view.disturbed);
    let (Some(look), Some(eye)) = (look, eye.iter().next()) else { return };
    let lids = &mut *lids;
    lids.disturb(&disturbed);
    let (now_s, eye) = (time.elapsed_secs_f64(), origin.to_world(eye.translation));
    let (chart, ground, world) = (view.chart, living.ground(), living.world());
    let away_m = |key: &ChunkKey| middle_of_chunk(&chart, *key).distance(eye);
    for _ in 0..CHUNKS_PER_FRAME {
        let Some(key) = lids.rounds.next(now_s, away_m) else { break };
        let joined = flood::pools(&world.sand, ground, world.clock, key);
        let cells = lid_cells(&view.relief, ground, tide::level_mm(world.clock), key, &joined);
        if view.relief.hollows(key).is_empty() {
            lids.rounds.leave(key);
        } else {
            lids.rounds.looked(key, now_s);
        }
        let surface = PoolSurface::covering(&cells, key, &chart, |at| if chart.contains(at) { 0 } else { OFF_FACE_MM });
        if surface.is_empty() {
            if let Some(gone) = lids.standing.remove(&key) {
                gone.drawn.remove(&mut commands, &arrivals);
            }
            continue;
        }
        if lids.standing.get(&key).is_some_and(|lid| lid.surface == surface) {
            continue;
        }
        let anchor = middle_of_chunk(&chart, key);
        let mesh = meshes.add(water_mesh_asset(surface.mesh(chart.radius_m + LIFT_M, anchor - chart.centre)));
        let id = mesh.id();
        let entity = commands.spawn((SandLid, Mesh3d(mesh), MeshMaterial3d(look.0.clone()), Transform::from_translation(origin.to_local(anchor)), NoFrustumCulling)).id();
        match lids.standing.get_mut(&key) {
            Some(lid) => {
                lid.drawn.cover(entity, id, &arrivals);
                lid.surface = surface;
            }
            None => {
                lids.standing.insert(key, Standing { drawn: Layered::new(entity, id, &arrivals), surface, anchor });
            }
        }
    }
    for lid in lids.standing.values_mut() {
        lid.drawn.settle(&mut commands, &arrivals);
        for entity in lid.drawn.entities() {
            if let Ok(mut transform) = placed.get_mut(entity) {
                transform.set_if_neq(Transform::from_translation(origin.to_local(lid.anchor)));
            }
        }
    }
    lids.behind = lids.rounds.any_new_near(away_m) || lids.standing.values().any(|lid| !lid.drawn.has_arrived(&arrivals));
}

pub struct LidMaterialPlugin;

impl Plugin for LidMaterialPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(LID_SHADER.id(), Shader::from_wesl(lid_source(), LID_PATH));
        }
        app.add_plugins(MaterialPlugin::<LidMaterial>::default());
    }
}
