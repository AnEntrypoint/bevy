use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy::asset::LoadState;
#[cfg(feature = "gpu")]
use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, NoFrustumCulling};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::light::NotShadowCaster;
use bevy::light::cluster::{ClusterConfig, GlobalClusterSettings};
use bevy::math::Affine3A;
use bevy::mesh::skinning::SkinnedMesh;
#[cfg(feature = "gpu")]
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues, skinning::SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::window::PrimaryWindow;
use bevy_jayzee::net::foretold::Foretold;
use bevy_jayzee::shell::controls::Selection;
use bevy_jayzee::shell::ground::GroundPlan;
use bevy_jayzee::shell::ground_look::{GroundLookPlugin, GroundMaterial};
use bevy_jayzee::shell::lobby::{hero_at, Lobby};
use bevy_jayzee::shell::map_edge::land_beyond;
use bevy_jayzee::shell::map_frame::MapFrame;
use bevy_jayzee::shell::match_view::{LocalSeat, ShellSet};
use bevy_jayzee::shell::model_queue::{creep_need, ModelQueue, Need};
use bevy_jayzee::shell::opening::Opening;
use bevy_jayzee::shell::panels::{PanelState, UiHover};
use bevy_jayzee::shell::pick3d::{self, Ground, SceneCamera, ScenePick};
use bevy_jayzee::shell::plots::{boxed, thrown, Plots, Sight};
use bevy_jayzee::shell::plugin::{keep_match_terrain, past_the_first_frame, playing, AppState, GameOut, MatchTerrain, TICKS_PER_SECOND};
use bevy_jayzee::shell::scene_math::{self, CameraMove, Fit, ModelSizes, PropPose};
use bevy_jayzee::shell::seam::{Engine, EngineHandle, OutEvent, SceneUnit};
use jayzee_engine::fixed;
use jayzee_engine::grid::TREE;
use jayzee_engine::heightfield::Heightfield;
use jayzee_engine::world::EngineWorld;
use wasm_bindgen::JsValue;

use crate::models::rig::{Rig as Bones, Timing};
use crate::models::{GlbScene, GlbSkin};
use crate::{page_state, terrain};
use motion::{Eye, Motion, Scratch, Step};

mod figures;
mod motion;

#[cfg(all(feature = "gpu", feature = "gl"))]
compile_error!("bevy ignores webgl2 when webgpu is on: build one renderer, --no-default-features --features gl for WebGL2");
#[cfg(not(any(feature = "gpu", feature = "gl")))]
compile_error!("build one renderer: --features gpu for WebGPU or --features gl for WebGL2");

const SIZES: &str = include_str!("../../testdata/moba/prop_sizes.json");
const SKY: Color = Color::srgb(29.0 / 255.0, 37.0 / 255.0, 44.0 / 255.0);
const BARE_GROUND: Color = Color::srgb(0.2, 0.27, 0.13);
const BARE_MODEL: [f32; 3] = [0.55, 0.5, 0.42];
const NEUTRAL_COLOR: Color = Color::srgb(0.75, 0.75, 0.75);
const TEAM_COLORS: [Color; 2] = [Color::srgb(0.227, 0.482, 0.835), Color::srgb(0.835, 0.329, 0.227)];
const SELECT_COLOR: Color = Color::srgb(0.95, 0.85, 0.3);
const AMBIENT_TINT: Color = Color::srgb(0.85, 0.92, 1.0);
const AMBIENT_BRIGHTNESS: f32 = 80.0;
const SUN_ILLUMINANCE: f32 = 3_500.0;
const WARM_SPECK_SCALE: f32 = 1e-4;
const PROPS_PER_FRAME: usize = 400;
const TREE_POLL_TICKS: u32 = 8;
const PUBLISH_FRAMES: u32 = 10;
const UNWATCHED_PUBLISH_FRAMES: u32 = 120;
const BAR_WIDTH: f32 = 1.3;
const BAR_HEIGHT: f32 = 0.14;
const BAR_LIFT: f32 = 0.35;
const RING_LIFT: f32 = 0.06;
const RING_DEPTH_BIAS: f32 = 200.0;
const RING_MIN_RADIUS: f32 = 0.6;
const EVENT_FOLLOW_S: f32 = 0.1;
const PIXELS_PER_NOTCH: f32 = 100.0;
const JUMP_CELLS: f32 = 2.0;
const STALL_TICKS: f32 = 1.5;
const MISSILE_UNITS: f32 = 64.0;
const NOMINAL_MODEL_SPAN: f32 = 2.0;
const POSE_REACH: f32 = 0.8;
const MAX_CORPSES: usize = 48;
const VIEW_REACH: f32 = 1.3;
const SHADOW_FALLS_BELOW_FEET: f32 = 8.0;
const CLAY: [Color; 3] = [Color::srgb(0.33, 0.45, 0.62), Color::srgb(0.62, 0.38, 0.32), Color::srgb(0.52, 0.5, 0.45)];

struct PropSpot {
    model: &'static str,
    pose: PropPose,
}

#[derive(Resource)]
pub struct SceneSource {
    spots: Vec<PropSpot>,
    unknown_kinds: BTreeSet<String>,
    heroes: BTreeSet<String>,
    hero_models: HashMap<String, String>,
    first_needs: Vec<(String, Need)>,
}

impl SceneSource {
    pub fn of(world: &EngineWorld) -> SceneSource {
        let mut spots = Vec::with_capacity(world.props.len());
        let mut unknown_kinds = BTreeSet::new();
        for prop in &world.props {
            let kind = world.cat.names.prop_kinds.get(usize::from(prop.kind)).map_or("", String::as_str);
            match scene_math::prop_model(kind) {
                Some(model) => spots.push(PropSpot { model, pose: scene_math::prop_pose(prop.x, prop.y, prop.rotation, prop.scale) }),
                None => {
                    unknown_kinds.insert(kind.to_owned());
                }
            }
        }
        let hero_models: HashMap<String, String> = world
            .cat
            .units
            .iter()
            .zip(&world.cat.unit_ext)
            .filter(|(_, ext)| ext.player_controlled)
            .map(|(unit, _)| (world.cat.name(unit.name).to_owned(), world.cat.name(unit.model).to_owned()))
            .collect();
        let heroes = hero_models.values().cloned().collect();
        let first_needs = first_needs(world, &spots);
        SceneSource { spots, unknown_kinds, heroes, hero_models, first_needs }
    }

    fn picks(&self, lobby: &Lobby) -> BTreeMap<String, Need> {
        let own = lobby.local_seat.map(usize::from);
        let mut picks = BTreeMap::new();
        for (seat, &code) in lobby.assigned.iter().enumerate() {
            let Some(model) = hero_at(lobby.pack(), code).and_then(|hero| self.hero_models.get(hero)).filter(|model| !model.is_empty()) else { continue };
            let need = if own == Some(seat) { Need::OwnHero } else { Need::Hero };
            let held = picks.entry(model.clone()).or_insert(need);
            *held = need.min(*held);
        }
        picks
    }

    fn drawn_size(&self, sizes: &ModelSizes, model: &str) -> f32 {
        sizes.of(model) * if self.heroes.contains(model) { scene_math::HERO_DRAW_SCALE } else { 1.0 }
    }
}

fn first_needs(world: &EngineWorld, spots: &[PropSpot]) -> Vec<(String, Need)> {
    let model_of = |kind: usize| world.cat.units.get(kind).map_or("", |unit| world.cat.name(unit.model));
    let buildings = (0..world.n)
        .filter(|&unit| world.alive[unit] != 0 && Engine::is_structure(world, unit as u32))
        .filter_map(|unit| usize::try_from(world.type_of[unit]).ok())
        .map(|kind| (model_of(kind), Need::Building));
    let creeps = world.cat.units.iter().filter_map(|unit| Some((world.cat.name(unit.model), creep_need(world.cat.name(unit.name))?)));
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for spot in spots {
        *uses.entry(spot.model).or_default() += 1;
    }
    let mut props: Vec<(&str, usize)> = uses.into_iter().collect();
    props.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    buildings.chain(creeps).chain(props.into_iter().map(|(model, _)| (model, Need::Prop))).filter(|(model, _)| !model.is_empty()).map(|(model, need)| (model.to_owned(), need)).collect()
}

#[derive(Component)]
pub struct SceneItem;

#[derive(Component)]
pub struct Placed;

#[derive(Component)]
pub struct Skirt;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SceneSet;

#[derive(Component)]
struct SceneView;

#[derive(Component)]
struct Limb;

#[derive(Resource)]
struct Paint {
    bar: Handle<Mesh>,
    ring: Handle<Mesh>,
    shape: Handle<Mesh>,
    back: Handle<StandardMaterial>,
    select: Handle<StandardMaterial>,
    plain: Handle<StandardMaterial>,
    teams: [Handle<StandardMaterial>; 2],
    neutral: Handle<StandardMaterial>,
    person: Handle<Mesh>,
    building: Handle<Mesh>,
    clay: [Handle<StandardMaterial>; 3],
}

impl Paint {
    fn of_team(&self, team: u8) -> Handle<StandardMaterial> {
        self.teams.get(usize::from(team)).unwrap_or(&self.neutral).clone()
    }

    fn clay_of(&self, team: u8) -> Handle<StandardMaterial> {
        let [.., neutral] = &self.clay;
        self.clay.get(usize::from(team)).unwrap_or(neutral).clone()
    }
}

#[derive(Resource)]
pub struct GroundPaint {
    pub material: Handle<GroundMaterial>,
}

#[derive(Resource)]
struct GroundBed {
    material: Handle<GroundMaterial>,
    shape: Option<(Arc<Heightfield>, Handle<Mesh>)>,
    warm: Option<Entity>,
    painted: bool,
}

struct Part {
    mesh: Handle<Mesh>,
    tints: Vec<Handle<StandardMaterial>>,
}

struct Model {
    parts: Vec<Part>,
    fit: Fit,
    size: f32,
    skin: Option<GlbSkin>,
    bounds: (Vec3, Vec3),
}

struct Limbs {
    rig: Arc<Bones>,
    joints: Vec<Entity>,
    globals: Vec<Affine3A>,
    fitted: Affine3A,
    reach: f32,
    lift: f32,
    posed: bool,
}

enum Shelf {
    Loading(Handle<GlbScene>, Need),
    Broken(Handle<GlbScene>, Model),
    Ready(Model),
}

#[derive(Resource)]
pub struct Library {
    shelves: HashMap<String, Shelf>,
    sizes: ModelSizes,
    missing: BTreeSet<String>,
    loading: usize,
    queue: ModelQueue,
    stirred: bool,
}

impl Library {
    fn new(sizes: ModelSizes) -> Library {
        Library { shelves: HashMap::new(), sizes, missing: BTreeSet::new(), loading: 0, queue: ModelQueue::default(), stirred: false }
    }

    #[cfg(feature = "planet")]
    pub fn is_loaded(&self) -> bool {
        self.loading == 0 && self.queue.is_empty()
    }

    fn want(&mut self, name: &str, need: Need) {
        if !self.shelves.contains_key(name) {
            self.queue.want(name, need);
            self.stirred = true;
        }
    }

    fn unfinished(&self) -> Vec<(&str, Need)> {
        let loading = self.shelves.iter().filter_map(|(name, shelf)| match shelf {
            Shelf::Loading(_, need) => Some((name.as_str(), *need)),
            Shelf::Broken(..) | Shelf::Ready(_) => None,
        });
        let mut all: Vec<(&str, Need)> = loading.chain(self.queue.waiting()).collect();
        all.sort_unstable_by_key(|&(name, need)| (need, name));
        all
    }

    fn ready(&self, name: &str) -> Option<&Model> {
        match self.shelves.get(name) {
            Some(Shelf::Ready(model)) => Some(model),
            _ => None,
        }
    }

    fn for_a_prop(&self, name: &str) -> Option<(&Model, bool)> {
        match self.shelves.get(name)? {
            Shelf::Ready(model) => Some((model, true)),
            Shelf::Broken(_, model) => Some((model, false)),
            Shelf::Loading(..) => None,
        }
    }
}

struct Actor {
    holder: Entity,
    body: Entity,
    figure: Option<Entity>,
    bar: Entity,
    fill: Entity,
    ring: Option<Entity>,
    model: String,
    dressed: bool,
    visible: bool,
    from: Vec2,
    to: Vec2,
    heading: Option<f32>,
    yaw: f32,
    goal: f32,
    scale: f32,
    size: f32,
    height: f32,
    team: u8,
    share: f32,
    feet: Vec3,
    stamp: u32,
    changed: bool,
    structure: bool,
    motion: Motion,
    timing: Timing,
    stride: f32,
    stance: Transform,
    limbs: Option<Limbs>,
}

struct Corpse {
    id: u32,
    actor: Actor,
    age: f32,
}

#[derive(Resource, Default)]
struct Cast {
    actors: HashMap<u32, Actor>,
    corpses: Vec<Corpse>,
    fallen: Vec<u32>,
    called: Vec<u32>,
    animated: usize,
    tick: Option<u32>,
    since: f32,
}

struct Prop {
    parts: Vec<Entity>,
    plot: usize,
    standing: bool,
}

struct Tree {
    cell: usize,
    prop: usize,
}

#[derive(Resource, Default)]
struct Scenery {
    waiting: BTreeMap<&'static str, Vec<usize>>,
    standing_in: BTreeMap<&'static str, Vec<(usize, usize)>>,
    props: Vec<Prop>,
    plots: Plots,
    trees: Vec<Tree>,
    placed: usize,
    polled: Option<u32>,
}

#[derive(Resource, Default)]
struct Rig {
    shown: Option<(Vec2, f32)>,
    play: Option<CameraMove>,
    lift: Option<f32>,
    last_event: f32,
}

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(SKY))
            .insert_resource(GlobalAmbientLight { color: AMBIENT_TINT, brightness: AMBIENT_BRIGHTNESS, ..default() })
            .insert_resource(Library::new(ModelSizes::parse(SIZES).expect("the model sizes shipped with the game parse")))
            .init_resource::<Opening>()
            .init_resource::<Cast>()
            .init_resource::<Scenery>()
            .init_resource::<Rig>()
            .init_resource::<ScenePick>()
            .init_resource::<SceneCamera>()
            .add_plugins(GroundLookPlugin)
            .add_systems(Startup, (set_the_stage, make_ground_bed, want_first_models))
            .add_systems(OnEnter(AppState::Match), (clear_scene, lay_props).chain().after(keep_match_terrain))
            .add_systems(OnEnter(AppState::Lobby), clear_scene)
            .add_systems(Update, (want_picks.run_if(resource_changed::<Lobby>), settle_models, fetch_models, tell_opening, shape_ground, paint_ground).chain())
            .add_systems(
                Update,
                (raise_ground.run_if(not(resource_exists::<Ground>)), hear_cues, follow_engine, want_seen_models, dress_units, (place_props, replace_stand_ins).chain(), fell_trees, steer_camera, show_props, pose_units, bury_dead, pose_joints, ring_units, pick_scene)
                    .chain()
                    .after(paint_ground)
                    .in_set(SceneSet)
                    .after(ShellSet::Apply)
                    .run_if(playing)
                    .run_if(past_the_first_frame),
            )
            .add_systems(PostUpdate, publish_scene);
    }

    fn finish(&self, app: &mut App) {
        #[cfg(feature = "gpu")]
        app.add_systems(Startup, warm_the_models.after(make_ground_bed));
        if let Some(mut clusters) = app.world_mut().get_resource_mut::<GlobalClusterSettings>() {
            clusters.gpu_clustering = None;
        }
    }
}

fn set_the_stage(mut commands: Commands, frame: Option<Res<MapFrame>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let view = Transform::from_translation(scene_math::camera_eye(Vec3::ZERO, scene_math::CAMERA_DISTANCE)).with_rotation(scene_math::camera_rotation());
    commands.spawn((
        SceneView,
        Camera3d::default(),
        ClusterConfig::Single,
        Tonemapping::None,
        Projection::Perspective(PerspectiveProjection { fov: scene_math::CAMERA_FOV_Y, far: scene_math::CAMERA_FAR, ..default() }),
        frame.as_ref().map_or(view, |frame| frame.place(view)),
    ));
    let sun = Vec3::new(0.4, 1.0, 0.6).normalize() * 10.0;
    if frame.is_none() {
        commands.spawn((DirectionalLight { illuminance: SUN_ILLUMINANCE, shadow_maps_enabled: false, ..default() }, Transform::from_translation(sun).looking_at(Vec3::ZERO, Vec3::Y)));
    }
    let mut flat = |colour: Color| materials.add(StandardMaterial { base_color: colour, unlit: true, ..default() });
    let paint = Paint {
        bar: meshes.add(Rectangle::new(BAR_WIDTH, BAR_HEIGHT)),
        ring: meshes.add(Annulus::new(0.9, 1.0)),
        shape: meshes.add(Cylinder::new(0.5, 1.0)),
        back: flat(Color::srgb(0.05, 0.05, 0.06)),
        teams: TEAM_COLORS.map(&mut flat),
        neutral: flat(NEUTRAL_COLOR),
        person: meshes.add(figures::person()),
        building: meshes.add(figures::building()),
        clay: CLAY.map(|colour| materials.add(StandardMaterial { base_color: colour, perceptual_roughness: 0.9, ..default() })),
        select: materials.add(StandardMaterial { base_color: SELECT_COLOR, unlit: true, depth_bias: RING_DEPTH_BIAS, ..default() }),
        plain: materials.add(StandardMaterial { base_color: bare(1.0, 1.0, 1.0), ..default() }),
    };
    commands.insert_resource(paint);
}

fn bare(r: f32, g: f32, b: f32) -> Color {
    Color::srgb(BARE_MODEL[0] * r, BARE_MODEL[1] * g, BARE_MODEL[2] * b)
}


fn want_first_models(source: Res<SceneSource>, mut library: ResMut<Library>) {
    for (model, need) in &source.first_needs {
        library.want(model, *need);
    }
}

fn want_picks(lobby: Res<Lobby>, source: Res<SceneSource>, mut library: ResMut<Library>) {
    let picks = source.picks(&lobby);
    library.queue.repick(&picks);
    library.stirred = true;
    for (model, need) in &picks {
        library.want(model, *need);
    }
}

fn want_seen_models(source: Res<SceneSource>, camera: Res<SceneCamera>, cast: Res<Cast>, mut library: ResMut<Library>) {
    for actor in cast.actors.values().filter(|actor| !actor.dressed && !actor.model.is_empty()) {
        if library.shelves.contains_key(&actor.model) {
            continue;
        }
        let need = if !actor.visible {
            Need::Later
        } else if actor.to.distance(camera.centre) < camera.distance * VIEW_REACH {
            Need::InView
        } else if source.heroes.contains(&actor.model) {
            Need::Hero
        } else if actor.structure {
            Need::Building
        } else {
            Need::Creep
        };
        library.want(&actor.model, need);
    }
}

fn fetch_models(server: Res<AssetServer>, mut library: ResMut<Library>) {
    let library = &mut *library;
    while let Some((name, need)) = library.queue.next(library.loading) {
        let handle = server.load(format!("rts/models/{name}.glb.zst"));
        library.shelves.insert(name, Shelf::Loading(handle, need));
        library.loading += 1;
        library.stirred = true;
    }
}

fn tell_opening(mut library: ResMut<Library>, mut opening: ResMut<Opening>) {
    if !library.stirred {
        return;
    }
    library.stirred = false;
    let unfinished = library.unfinished();
    let needed: Vec<String> = unfinished.iter().filter(|(_, need)| need.opens_the_match()).map(|(name, _)| (*name).to_owned()).collect();
    let others = unfinished.iter().filter(|(_, need)| *need == Need::Prop).count();
    if opening.needed != needed || opening.others != others {
        opening.needed = needed;
        opening.others = others;
    }
}

fn clear_scene(mut commands: Commands, items: Query<Entity, With<SceneItem>>, mut cast: ResMut<Cast>, mut scenery: ResMut<Scenery>, mut rig: ResMut<Rig>, mut pick: ResMut<ScenePick>) {
    for item in &items {
        commands.entity(item).despawn();
    }
    commands.remove_resource::<Ground>();
    commands.remove_resource::<GroundPaint>();
    *cast = Cast::default();
    *scenery = Scenery::default();
    *rig = Rig::default();
    *pick = ScenePick::default();
}

fn make_ground_bed(mut commands: Commands, frame: Option<Res<MapFrame>>, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut grounds: ResMut<Assets<GroundMaterial>>) {
    let unlit = frame.is_none();
    let material = grounds.add(GroundMaterial::bare(BARE_GROUND, unlit, &mut images));
    let speck = terrain::mesh(&Heightfield { w: 1, h: 1, corners: vec![0.0; 4] });
    let place = Transform::from_scale(Vec3::splat(WARM_SPECK_SCALE));
    let place = frame.map_or(place, |frame| frame.place(place));
    let warm = commands.spawn((Mesh3d(meshes.add(speck)), MeshMaterial3d(material.clone()), place, NoFrustumCulling)).id();
    commands.insert_resource(GroundBed { material, shape: None, warm: Some(warm), painted: false });
}

#[cfg(feature = "gpu")]
fn model_look() -> StandardMaterial {
    StandardMaterial { double_sided: true, cull_mode: None, ..default() }
}

#[cfg(feature = "gpu")]
fn still_looks() -> [StandardMaterial; 3] {
    [model_look(), StandardMaterial::default(), StandardMaterial { unlit: true, depth_bias: RING_DEPTH_BIAS, ..default() }]
}

#[cfg(feature = "gpu")]
fn warm_the_models(mut commands: Commands, bed: Res<GroundBed>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut poses: ResMut<Assets<SkinnedMeshInverseBindposes>>) {
    let Some(warm) = bed.warm else { return };
    let still = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
    let bent = still
        .clone()
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(vec![[0; 4]; 3]))
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1.0, 0.0, 0.0, 0.0]; 3]);
    let [still, bent] = [still, bent].map(|mesh| meshes.add(mesh));
    let joint = commands.spawn((Transform::default(), Visibility::default(), ChildOf(warm))).id();
    let skin = SkinnedMesh { inverse_bindposes: poses.add(SkinnedMeshInverseBindposes::from(vec![Mat4::IDENTITY])), joints: vec![joint] };
    for look in still_looks() {
        commands.spawn((Mesh3d(still.clone()), MeshMaterial3d(materials.add(look)), Transform::default(), NoFrustumCulling, ChildOf(warm)));
    }
    commands.spawn((Mesh3d(bent), MeshMaterial3d(materials.add(model_look())), skin, Transform::default(), NoFrustumCulling, ChildOf(warm)));
}

fn shape_ground(plan: Res<GroundPlan>, mut bed: ResMut<GroundBed>, mut meshes: ResMut<Assets<Mesh>>) {
    let Some(field) = &plan.field else { return };
    if bed.shape.as_ref().is_some_and(|(shaped, _)| Arc::ptr_eq(shaped, field)) {
        return;
    }
    bed.shape = Some((field.clone(), meshes.add(terrain::mesh(field))));
}

fn paint_ground(plan: Res<GroundPlan>, mut bed: ResMut<GroundBed>, mut grounds: ResMut<Assets<GroundMaterial>>) {
    let Some(worn) = grounds.get(&bed.material) else { return };
    let ready = plan.field.as_ref().zip(plan.control.as_ref()).zip(plan.detail.as_ref());
    let current = match ready {
        Some(((_, control), detail)) => worn.wears(control, detail),
        None => !worn.is_painted(),
    };
    if current {
        return;
    }
    let Some(mut material) = grounds.get_mut(&bed.material) else { return };
    match ready {
        Some(((field, control), detail)) => material.wear((field.w, field.h), control.clone(), detail.clone()),
        None => material.undress(),
    }
    bed.painted = ready.is_some();
}

fn raise_ground(mut commands: Commands, plan: Res<GroundPlan>, mut bed: ResMut<GroundBed>, mut meshes: ResMut<Assets<Mesh>>) {
    let Some(field) = &plan.field else { return };
    let Some(mesh) = bed.shape.as_ref().filter(|(shaped, _)| Arc::ptr_eq(shaped, field)).map(|(_, mesh)| mesh.clone()) else { return };
    let ground = Ground::new(Heightfield::clone(field));
    commands.spawn((SceneItem, Mesh3d(mesh), MeshMaterial3d(bed.material.clone()), Transform::default()));
    commands.spawn((SceneItem, Skirt, Mesh3d(meshes.add(land_beyond(field))), MeshMaterial3d(bed.material.clone()), Transform::default()));
    if let Some(warm) = bed.warm.take() {
        commands.entity(warm).despawn();
    }
    commands.insert_resource(GroundPaint { material: bed.material.clone() });
    commands.insert_resource(ground);
}

fn settle_models(mut library: ResMut<Library>, paint: Res<Paint>, source: Res<SceneSource>, scenes: Res<Assets<GlbScene>>, server: Res<AssetServer>, mut materials: ResMut<Assets<StandardMaterial>>) {
    if library.loading == 0 && library.missing.is_empty() {
        return;
    }
    let Library { shelves, sizes, missing, loading, stirred, .. } = &mut *library;
    for (name, shelf) in shelves.iter_mut() {
        let (handle, awaited) = match &*shelf {
            Shelf::Loading(handle, _) => (handle, true),
            Shelf::Broken(handle, _) => (handle, false),
            Shelf::Ready(_) => continue,
        };
        let size = source.drawn_size(sizes, name);
        let next = if let Some(scene) = scenes.get(handle) {
            missing.remove(name);
            Shelf::Ready(shelve(scene, size, &server, &mut materials))
        } else if awaited && matches!(server.load_state(handle), LoadState::Failed(_)) {
            missing.insert(name.clone());
            Shelf::Broken(handle.clone(), stand_in(size, &paint))
        } else {
            continue;
        };
        if awaited {
            *loading -= 1;
            *stirred = true;
        }
        *shelf = next;
    }
}

fn shelve(scene: &GlbScene, size: f32, server: &AssetServer, materials: &mut Assets<StandardMaterial>) -> Model {
    let parts = scene
        .parts
        .iter()
        .map(|part| {
            let mut look = part.material.clone();
            if let Some(path) = &part.external_texture {
                look.base_color_texture = Some(server.load(format!("rts/models/{path}")));
            }
            if look.base_color_texture.is_none() && look.base_color == Color::linear_rgba(1.0, 1.0, 1.0, 1.0) {
                look.base_color = bare(1.0, 1.0, 1.0);
            }
            let base = look.base_color.to_linear();
            let tints = scene_math::PROP_TINTS
                .iter()
                .map(|[r, g, b]| materials.add(StandardMaterial { base_color: Color::linear_rgba(base.red * r, base.green * g, base.blue * b, base.alpha), ..look.clone() }))
                .collect();
            Part { mesh: part.mesh.clone(), tints }
        })
        .collect();
    Model { parts, fit: scene_math::fit(scene.min, scene.max, size), size, skin: scene.skin.clone(), bounds: (scene.min, scene.max) }
}

fn stand_in(size: f32, paint: &Paint) -> Model {
    let half = Vec3::splat(0.5);
    Model { parts: vec![Part { mesh: paint.shape.clone(), tints: vec![paint.plain.clone()] }], fit: scene_math::fit(-half, half, size), size, skin: None, bounds: (-half, half) }
}

fn part_material(part: &Part, tint: usize) -> Handle<StandardMaterial> {
    part.tints.get(tint).or(part.tints.first()).cloned().unwrap_or_default()
}

fn lay_props(source: Res<SceneSource>, mut scenery: ResMut<Scenery>) {
    for (at, spot) in source.spots.iter().enumerate() {
        scenery.waiting.entry(spot.model).or_default().push(at);
    }
}

fn spot_transform(pose: &PropPose, model: &Model, ground: &Ground) -> Transform {
    let feet = Vec3::new(pose.at.x, ground.field.at(pose.at.x, pose.at.y), pose.at.y);
    let rotation = Quat::from_rotation_y(pose.yaw);
    Transform { translation: feet + rotation * (model.fit.offset * pose.scale), rotation, scale: Vec3::splat(model.fit.scale * pose.scale) }
}

fn raise_parts(commands: &mut Commands, frame: Option<&MapFrame>, model: &Model, tint: usize, transform: Transform, visibility: Visibility) -> Vec<Entity> {
    let stands = frame.map_or(transform, |frame| frame.place(transform));
    model.parts.iter().map(|part| commands.spawn((SceneItem, Placed, Mesh3d(part.mesh.clone()), MeshMaterial3d(part_material(part, tint)), stands, visibility)).id()).collect()
}

fn replace_stand_ins(mut commands: Commands, frame: Option<Res<MapFrame>>, source: Res<SceneSource>, library: Res<Library>, ground: Option<Res<Ground>>, mut scenery: ResMut<Scenery>) {
    let Some(ground) = ground else { return };
    if scenery.standing_in.is_empty() {
        return;
    }
    let Scenery { standing_in, props, plots, .. } = &mut *scenery;
    let mut budget = PROPS_PER_FRAME;
    for (name, spots) in standing_in.iter_mut() {
        let Some(model) = library.ready(name) else { continue };
        while budget > 0 {
            let Some((spot, at)) = spots.pop() else { break };
            budget -= 1;
            let pose = &source.spots[spot].pose;
            let prop = &mut props[at];
            let transform = spot_transform(pose, model, &ground);
            let (low, high) = boxed(&transform, model.bounds.0, model.bounds.1);
            plots.grow(prop.plot, low, high);
            for part in prop.parts.drain(..) {
                commands.entity(part).despawn();
            }
            prop.parts = raise_parts(&mut commands, frame.as_deref(), model, pose.tint, transform, shown_as(prop.standing && plots.is_shown(prop.plot)));
        }
    }
    standing_in.retain(|_, spots| !spots.is_empty());
}

fn place_props(mut commands: Commands, frame: Option<Res<MapFrame>>, source: Res<SceneSource>, library: Res<Library>, terrain: Res<MatchTerrain>, ground: Option<Res<Ground>>, mut scenery: ResMut<Scenery>) {
    let Some(ground) = ground else { return };
    if scenery.waiting.is_empty() {
        return;
    }
    let scenery = &mut *scenery;
    let mut budget = PROPS_PER_FRAME;
    for (name, waiting) in &mut scenery.waiting {
        let Some((model, real)) = library.for_a_prop(name) else { continue };
        while budget > 0 {
            let Some(at) = waiting.pop() else { break };
            budget -= 1;
            let pose = source.spots[at].pose;
            let transform = spot_transform(&pose, model, &ground);
            let prop = scenery.props.len();
            let (low, high) = boxed(&transform, model.bounds.0, model.bounds.1);
            let plot = scenery.plots.put(prop, low, high);
            let visibility = shown_as(scenery.plots.is_shown(plot));
            let parts = raise_parts(&mut commands, frame.as_deref(), model, pose.tint, transform, visibility);
            if !real {
                scenery.standing_in.entry(*name).or_default().push((at, prop));
            }
            scenery.props.push(Prop { parts, plot, standing: true });
            scenery.placed += 1;
            if let Some(cell) = tree_cell(&terrain, pose.at) {
                scenery.trees.push(Tree { cell, prop });
            }
        }
    }
    scenery.waiting.retain(|_, waiting| !waiting.is_empty());
}

fn tree_cell(terrain: &MatchTerrain, at: Vec2) -> Option<usize> {
    let map = &terrain.0;
    let (x, y) = (at.x.floor(), at.y.floor());
    if x < 0.0 || y < 0.0 || x as usize >= map.w || y as usize >= map.h {
        return None;
    }
    let cell = y as usize * map.w + x as usize;
    map.flags.get(cell).is_some_and(|flags| flags & TREE != 0).then_some(cell)
}

fn fell_trees(engine: Res<EngineHandle>, mut scenery: ResMut<Scenery>, mut shown: Query<&mut Visibility>) {
    let tick = engine.0.tick_number();
    if scenery.trees.is_empty() || scenery.polled.is_some_and(|last| tick < last + TREE_POLL_TICKS) {
        return;
    }
    scenery.polled = Some(tick);
    let flags = engine.0.cell_flags();
    let Scenery { props, plots, trees, .. } = &mut *scenery;
    for tree in trees {
        let standing = flags.get(tree.cell).is_some_and(|f| f & TREE != 0);
        let prop = &mut props[tree.prop];
        if standing != prop.standing {
            prop.standing = standing;
            show_parts(prop, plots.is_shown(prop.plot), &mut shown);
        }
    }
}

fn show_parts(prop: &Prop, in_sight: bool, shown: &mut Query<&mut Visibility>) {
    for &part in &prop.parts {
        if let Ok(mut visibility) = shown.get_mut(part) {
            visibility.set_if_neq(shown_as(in_sight && prop.standing));
        }
    }
}

fn sun_on_map<'a>(frame: Option<&MapFrame>, mut lights: impl Iterator<Item = (&'a DirectionalLight, &'a GlobalTransform)>) -> Option<Vec3> {
    lights.find(|(light, _)| light.shadow_maps_enabled).map(|(_, at)| {
        let falls = *at.forward();
        frame.map_or(falls, |frame| frame.transform().rotation.inverse() * falls)
    })
}

fn show_props(frame: Option<Res<MapFrame>>, views: Query<(&Transform, &Projection), With<SceneView>>, suns: Query<(&DirectionalLight, &GlobalTransform)>, mut scenery: ResMut<Scenery>, mut shown: Query<&mut Visibility>) {
    let Ok((eye, projection)) = views.single() else { return };
    let eye = frame.as_ref().map_or(*eye, |frame| frame.unplace(*eye));
    let sun = sun_on_map(frame.as_deref(), suns.iter());
    let sight = Sight::new(&projection.compute_frustum(&GlobalTransform::from(eye)), sun);
    let Scenery { props, plots, .. } = &mut *scenery;
    plots.look(&sight, |turned, in_sight| {
        for &prop in turned {
            show_parts(&props[prop], in_sight, &mut shown);
        }
    });
}

fn shown_as(visible: bool) -> Visibility {
    if visible { Visibility::Inherited } else { Visibility::Hidden }
}

fn health(unit: &SceneUnit) -> f32 {
    (unit.hp as f32 / unit.hp_max.max(1) as f32).clamp(0.0, 1.0)
}

struct Entry {
    team: u8,
    visible: bool,
    structure: bool,
    risen: bool,
    size: f32,
}

fn enter_actor(commands: &mut Commands, paint: &Paint, unit: &SceneUnit, entry: &Entry) -> Actor {
    let &Entry { team, visible, structure, risen, size } = entry;
    let holder = commands.spawn((SceneItem, Transform::default(), shown_as(visible))).id();
    let body = commands.spawn((Transform::default(), Visibility::default(), ChildOf(holder))).id();
    let shape = if structure { &paint.building } else { &paint.person };
    let figure = commands.spawn((Mesh3d(shape.clone()), MeshMaterial3d(paint.clay_of(team)), Transform::from_scale(Vec3::splat(size)), ChildOf(body))).id();
    let bar = commands.spawn((Mesh3d(paint.bar.clone()), MeshMaterial3d(paint.back.clone()), Transform::from_rotation(scene_math::camera_rotation()), NotShadowCaster, ChildOf(holder))).id();
    let fill = commands.spawn((Mesh3d(paint.bar.clone()), MeshMaterial3d(paint.of_team(team)), Transform::default(), NotShadowCaster, ChildOf(bar))).id();
    let at = Vec2::new(unit.x, unit.y);
    let yaw = scene_math::target_yaw(unit.heading, Vec2::ZERO, 0.0);
    Actor {
        holder,
        body,
        figure: Some(figure),
        bar,
        fill,
        ring: None,
        model: unit.model.to_owned(),
        dressed: false,
        visible,
        from: at,
        to: at,
        heading: unit.heading,
        yaw,
        goal: yaw,
        scale: unit.scale,
        size,
        height: size * if structure { figures::BUILDING_HEIGHT } else { 1.0 },
        team,
        share: health(unit),
        feet: Vec3::ZERO,
        stamp: 0,
        changed: true,
        structure,
        motion: Motion::new(unit.id, risen),
        timing: Timing::STILL,
        stride: 1.0,
        stance: Transform::default(),
        limbs: None,
    }
}

fn hear_cues(mut events: MessageReader<GameOut>, mut cast: ResMut<Cast>) {
    let unit = |id: Option<usize>| id.and_then(|id| u32::try_from(id).ok());
    for GameOut(event) in events.read() {
        let OutEvent::Effect(fx) = event else { continue };
        match fx.kind.as_str() {
            "kill_burst" => cast.fallen.extend(unit(fx.target)),
            "cast_ring" | "fx_cast_nova" | "fx_cast_spiral" | "fx_cast_ring" => cast.called.extend(unit(fx.source)),
            _ => {}
        }
    }
}

fn lay_out(commands: &mut Commands, actor: &mut Actor) {
    commands.entity(actor.bar).despawn();
    if let Some(ring) = actor.ring.take() {
        commands.entity(ring).despawn();
    }
    actor.motion.die();
}

fn follow_engine(
    mut commands: Commands,
    engine: Res<EngineHandle>,
    seat: Res<LocalSeat>,
    clock: (Res<Time>, Res<Time<Fixed>>),
    paint: Res<Paint>,
    source: Res<SceneSource>,
    library: Res<Library>,
    mut cast: ResMut<Cast>,
    mut shown: Query<&mut Visibility>,
    mut looks: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let tick = engine.0.tick_number();
    let Cast { actors, corpses, fallen, called, tick: last, since, .. } = &mut *cast;
    if *last == Some(tick) && !seat.is_changed() {
        *since += clock.0.delta_secs() * TICKS_PER_SECOND as f32;
        return;
    }
    if *last != Some(tick) {
        *since = clock.1.overstep_fraction();
    }
    let opening = last.is_none();
    *last = Some(tick);
    for unit in engine.0.scene_units() {
        let team = engine.0.team_of(unit.owner);
        let visible = engine.0.is_visible(seat.0, unit.id);
        if actors.get(&unit.id).is_some_and(|actor| actor.model != unit.model) {
            if let Some(old) = actors.remove(&unit.id) {
                commands.entity(old.holder).despawn();
            }
        }
        let actor = actors.entry(unit.id).or_insert_with(|| {
            corpses.retain(|corpse| {
                let other = corpse.id != unit.id;
                if !other {
                    commands.entity(corpse.actor.holder).despawn();
                }
                other
            });
            let entry = Entry { team, visible, structure: engine.0.is_structure(unit.id), risen: opening, size: source.drawn_size(&library.sizes, unit.model) };
            enter_actor(&mut commands, &paint, &unit, &entry)
        });
        actor.stamp = tick;
        actor.from = actor.to;
        actor.to = Vec2::new(unit.x, unit.y);
        actor.heading = unit.heading;
        actor.motion.follow(tick, unit.swinging, unit.casting, called.contains(&unit.id), &actor.timing);
        let share = health(&unit);
        if actor.share != share || actor.scale != unit.scale {
            actor.share = share;
            actor.scale = unit.scale;
            actor.changed = true;
        }
        if actor.visible != visible {
            actor.visible = visible;
            if let Ok(mut visibility) = shown.get_mut(actor.holder) {
                *visibility = shown_as(visible);
            }
        }
        if actor.team != team {
            actor.team = team;
            if let Ok(mut look) = looks.get_mut(actor.fill) {
                look.0 = paint.of_team(team);
            }
            if let Some(figure) = actor.figure {
                if let Ok(mut look) = looks.get_mut(figure) {
                    look.0 = paint.clay_of(team);
                }
            }
        }
    }
    for (id, mut actor) in actors.extract_if(|_, actor| actor.stamp != tick) {
        if actor.visible && fallen.contains(&id) {
            lay_out(&mut commands, &mut actor);
            corpses.push(Corpse { id, actor, age: 0.0 });
        } else {
            commands.entity(actor.holder).despawn();
        }
    }
    fallen.clear();
    called.clear();
    let crowded = corpses.len().saturating_sub(MAX_CORPSES);
    for corpse in corpses.drain(..crowded) {
        commands.entity(corpse.actor.holder).despawn();
    }
}

fn pose_bounds((min, max): (Vec3, Vec3)) -> (Vec3, Vec3) {
    let margin = Vec3::splat((max.y - min.y) * POSE_REACH);
    (min - margin, max + margin)
}

fn pose_reach((min, max): (Vec3, Vec3), fit: &Fit) -> f32 {
    let middle = Vec3::Y * fit.height / 2.0;
    (0..8)
        .map(|corner| Vec3::new(if corner & 1 == 0 { min.x } else { max.x }, if corner & 2 == 0 { min.y } else { max.y }, if corner & 4 == 0 { min.z } else { max.z }))
        .map(|corner| (fit.offset + corner * fit.scale - middle).length())
        .fold(0.0, f32::max)
}

fn dress_units(mut commands: Commands, library: Res<Library>, mut cast: ResMut<Cast>) {
    for actor in cast.actors.values_mut().filter(|actor| !actor.dressed) {
        let Some(model) = library.ready(&actor.model) else { continue };
        if let Some(figure) = actor.figure.take() {
            commands.entity(figure).despawn();
        }
        let fitted = Transform { translation: model.fit.offset, rotation: Quat::IDENTITY, scale: Vec3::splat(model.fit.scale) };
        let bounds = pose_bounds(model.bounds);
        let joints: Vec<Entity> = model.skin.iter().flat_map(|skin| &skin.rig.slots).map(|_| commands.spawn((Limb, GlobalTransform::default(), ChildOf(actor.holder))).id()).collect();
        for part in &model.parts {
            let mut drawn = commands.spawn((Mesh3d(part.mesh.clone()), MeshMaterial3d(part_material(part, 0)), fitted, ChildOf(actor.body)));
            if let Some(skin) = &model.skin {
                drawn.insert((SkinnedMesh { inverse_bindposes: skin.inverse_bindposes.clone(), joints: joints.clone() }, Aabb::from_min_max(bounds.0, bounds.1), NoAutoAabb));
            }
        }
        actor.stride = model.size / NOMINAL_MODEL_SPAN;
        if let Some(skin) = &model.skin {
            actor.timing = skin.rig.timing;
            actor.stride = model.fit.scale;
            actor.limbs = Some(Limbs { rig: skin.rig.clone(), joints, globals: Vec::new(), fitted: fitted.compute_affine(), reach: pose_reach(bounds, &model.fit), lift: 0.0, posed: false });
        }
        actor.size = model.size;
        actor.height = model.fit.height;
        actor.dressed = true;
        actor.changed = true;
    }
}

fn stand(actor: &Actor, sunk: f32) -> Transform {
    let yaw = Quat::from_rotation_y(actor.yaw);
    let scale = actor.scale * actor.motion.grown();
    let down = Vec3::NEG_Y * sunk;
    if actor.limbs.is_some() {
        return Transform { translation: down, rotation: yaw, scale: Vec3::splat(scale) };
    }
    let sway = actor.motion.sway(actor.height * actor.scale, actor.structure);
    Transform { translation: down + yaw * sway.offset, rotation: yaw * sway.turn, scale: sway.scale * scale }
}

fn bury_dead(mut commands: Commands, time: Res<Time>, mut cast: ResMut<Cast>, mut transforms: Query<&mut Transform>) {
    let still = Step { dt: time.delta_secs(), walked: 0.0, speed: 0.0, scale: 1.0, since: 1.0 };
    cast.corpses.retain_mut(|corpse| {
        corpse.age += still.dt;
        if motion::buried(corpse.age) {
            commands.entity(corpse.actor.holder).despawn();
            return false;
        }
        let actor = &mut corpse.actor;
        actor.motion.advance(&still, &actor.timing);
        actor.stance = stand(actor, motion::sunk(corpse.age, actor.height * actor.scale));
        if let Ok(mut body) = transforms.get_mut(actor.body) {
            body.set_if_neq(actor.stance);
        }
        true
    });
}

fn pose_joints(
    placed: Option<Res<MapFrame>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    views: Query<&Transform, With<SceneView>>,
    suns: Query<(&DirectionalLight, &GlobalTransform), Without<Limb>>,
    mut cast: ResMut<Cast>,
    mut scratch: Local<Scratch>,
    mut frame: Local<u32>,
    mut limbs: Query<&mut GlobalTransform, With<Limb>>,
    mut shown: Query<&mut Visibility>,
) {
    let (Ok(window), Ok(view)) = (windows.single(), views.single()) else { return };
    let up = scene_math::CAMERA_FOV_Y / 2.0;
    let across = (up.tan() * window.width() / window.height().max(1.0)).atan();
    let eye = Eye { view: placed.as_ref().map_or(*view, |placed| placed.unplace(*view)), half: (across, up) };
    let sun = sun_on_map(placed.as_deref(), suns.iter());
    let map = placed.as_ref().map_or(Affine3A::IDENTITY, |placed| placed.transform().compute_affine());
    *frame = frame.wrapping_add(1);
    let Cast { actors, corpses, animated, .. } = &mut *cast;
    let crowd = std::mem::take(animated);
    let bodies = actors.iter_mut().map(|(id, actor)| (*id, actor)).chain(corpses.iter_mut().map(|corpse| (corpse.id, &mut corpse.actor)));
    for (id, actor) in bodies {
        let Some(own) = &mut actor.limbs else { continue };
        let height = actor.height * actor.scale;
        let centre = actor.feet + Vec3::Y * height / 2.0;
        let radius = own.reach * actor.scale.max(1.0) + height;
        let seen = actor.visible && eye.sees(centre, radius, thrown(sun, height + radius + SHADOW_FALLS_BELOW_FEET));
        if let Ok(mut visibility) = shown.get_mut(actor.body) {
            visibility.set_if_neq(shown_as(seen));
        }
        if !seen {
            own.posed = false;
            continue;
        }
        *animated += 1;
        let every = motion::stride(eye.pixels(centre, height, window.height()), crowd, actor.motion.acting());
        if !own.posed || frame.wrapping_add(id) % every == 0 {
            own.lift = motion::compose(&own.rig, &actor.motion.plan(&actor.timing), &mut scratch, &mut own.globals);
            own.posed = true;
        }
        let world = map * Affine3A::from_translation(actor.feet) * actor.stance.compute_affine() * own.fitted * Affine3A::from_translation(Vec3::Y * own.lift);
        for (joint, bone) in own.joints.iter().zip(&own.rig.slots) {
            if let Ok(mut global) = limbs.get_mut(*joint) {
                *global = GlobalTransform::from(world * own.globals[usize::from(*bone)]);
            }
        }
    }
}

fn pose_units(time: Res<Time>, ground: Option<Res<Ground>>, foretold: Res<Foretold>, mut cast: ResMut<Cast>, mut transforms: Query<&mut Transform>) {
    let Some(ground) = ground else { return };
    let dt = time.delta_secs();
    let Cast { actors, since, .. } = &mut *cast;
    for (&id, actor) in actors.iter_mut() {
        let at = scene_math::between_ticks(actor.from, actor.to, *since);
        let leap = actor.from.distance(actor.to);
        let step = Step {
            dt,
            walked: at.distance(Vec2::new(actor.feet.x, actor.feet.z)),
            speed: if leap > JUMP_CELLS || *since > STALL_TICKS { 0.0 } else { leap * TICKS_PER_SECOND as f32 },
            scale: actor.stride * actor.scale,
            since: *since,
        };
        actor.motion.advance(&step, &actor.timing);
        actor.feet = Vec3::new(at.x, ground.field.at(at.x, at.y), at.y);
        actor.goal = scene_math::target_yaw(foretold.heading(id, (actor.to.x, actor.to.y)).or(actor.heading), actor.to - actor.from, actor.goal);
        actor.yaw = scene_math::turn_toward(actor.yaw, actor.goal, dt);
        if !actor.visible {
            continue;
        }
        if let Ok(mut holder) = transforms.get_mut(actor.holder) {
            holder.set_if_neq(Transform::from_translation(actor.feet));
        }
        if let Ok(mut body) = transforms.get_mut(actor.body) {
            actor.stance = stand(actor, 0.0);
            body.set_if_neq(actor.stance);
        }
        if !actor.changed {
            continue;
        }
        actor.changed = false;
        if let Ok(mut bar) = transforms.get_mut(actor.bar) {
            bar.translation = Vec3::Y * (actor.height * actor.scale + BAR_LIFT);
        }
        if let Ok(mut fill) = transforms.get_mut(actor.fill) {
            fill.translation = Vec3::new((actor.share - 1.0) * BAR_WIDTH / 2.0, 0.0, 0.02);
            fill.scale = Vec3::new(actor.share.max(1e-3), 0.7, 1.0);
        }
        if let Some(ring) = actor.ring {
            if let Ok(mut pose) = transforms.get_mut(ring) {
                *pose = ring_pose(actor.size * actor.scale);
            }
        }
    }
}

fn ring_pose(size: f32) -> Transform {
    Transform { translation: Vec3::Y * RING_LIFT, rotation: Quat::from_rotation_x(-FRAC_PI_2), scale: Vec3::splat((size / 2.0).max(RING_MIN_RADIUS)) }
}

fn ring_units(mut commands: Commands, selection: Res<Selection>, paint: Res<Paint>, mut cast: ResMut<Cast>) {
    for (id, actor) in &mut cast.actors {
        let wanted = selection.0.contains(id);
        match actor.ring {
            Some(ring) if !wanted => {
                commands.entity(ring).despawn();
                actor.ring = None;
            }
            None if wanted => {
                let ring = commands.spawn((Mesh3d(paint.ring.clone()), MeshMaterial3d(paint.select.clone()), ring_pose(actor.size * actor.scale), NotShadowCaster, ChildOf(actor.holder))).id();
                actor.ring = Some(ring);
            }
            _ => {}
        }
    }
}

fn key_pan(keys: &ButtonInput<KeyCode>, letters: bool) -> Vec2 {
    let held = |arrow: KeyCode, letter: KeyCode| f32::from(u8::from(keys.pressed(arrow) || (letters && keys.pressed(letter))));
    Vec2::new(held(KeyCode::ArrowRight, KeyCode::KeyD) - held(KeyCode::ArrowLeft, KeyCode::KeyA), held(KeyCode::ArrowDown, KeyCode::KeyS) - held(KeyCode::ArrowUp, KeyCode::KeyW))
}

fn edge_pan(window: &Window) -> Vec2 {
    let Some(cursor) = window.cursor_position() else { return Vec2::ZERO };
    let side = |at: f32, length: f32| if at < scene_math::EDGE_PX { -1.0 } else if at > length - scene_math::EDGE_PX { 1.0 } else { 0.0 };
    Vec2::new(side(cursor.x, window.width()), side(cursor.y, window.height()))
}

fn steer_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: (Res<ButtonInput<MouseButton>>, Res<AccumulatedMouseScroll>, Res<AccumulatedMouseMotion>),
    windows: Query<&Window, With<PrimaryWindow>>,
    panels: (Res<PanelState>, Res<UiHover>),
    seat: Res<LocalSeat>,
    selection: Res<Selection>,
    (ground, frame): (Option<Res<Ground>>, Option<Res<MapFrame>>),
    mut events: MessageReader<GameOut>,
    mut camera: ResMut<SceneCamera>,
    mut rig: ResMut<Rig>,
    mut views: Query<&mut Transform, With<SceneView>>,
) {
    let (Some(ground), Ok(window), Ok(mut view)) = (ground, windows.single(), views.single_mut()) else { return };
    let (buttons, scroll, motion) = mouse;
    let (panels, hover) = panels;
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let before = rig.shown.unwrap_or((camera.centre, camera.distance));
    let (mut centre, mut distance) = (camera.centre, camera.distance);
    if (centre, distance) != before {
        rig.play = None;
    }
    for GameOut(event) in events.read() {
        let OutEvent::Camera { player, x, y, zoom, seconds } = event else { continue };
        if *player != seat.0 {
            continue;
        }
        let target = Vec2::new(*x as f32, *y as f32) / fixed::ONE as f32;
        let following = rig.last_event > 0.0 && now - rig.last_event < EVENT_FOLLOW_S;
        rig.last_event = now;
        rig.play = Some(CameraMove { from: before, to: (target, scene_math::event_distance(before.1, *zoom)), elapsed: 0.0, seconds: if following { 0.0 } else { *seconds as f32 } });
    }
    let mut pan = Vec2::ZERO;
    if !panels.typing() {
        pan += key_pan(&keys, selection.0.is_empty());
    }
    if !hover.0 && buttons.get_pressed().next().is_none() {
        pan += edge_pan(window);
    }
    let reach = scene_math::cells_per_pixel(distance, window.height());
    let mut drift = pan.clamp(Vec2::NEG_ONE, Vec2::ONE) * scene_math::PAN_PX_PER_S * dt * reach;
    if buttons.pressed(MouseButton::Middle) {
        drift -= motion.delta * reach;
    }
    if drift != Vec2::ZERO {
        rig.play = None;
        centre += drift;
    }
    if scroll.delta.y != 0.0 && !hover.0 {
        let notches = if scroll.unit == MouseScrollUnit::Line { scroll.delta.y } else { scroll.delta.y / PIXELS_PER_NOTCH };
        distance = scene_math::zoomed(distance, notches);
    }
    if let Some(mut play) = rig.play.take() {
        (centre, distance) = play.step(dt);
        if !play.done() {
            rig.play = Some(play);
        }
    }
    let next = SceneCamera { centre: scene_math::clamp_centre(centre, ground.size()), distance: scene_math::clamp_distance(distance) };
    camera.set_if_neq(next);
    rig.shown = Some((next.centre, next.distance));
    let height = ground.field.at(next.centre.x, next.centre.y);
    let lift = rig.lift.map_or(height, |lift| lift + (height - lift) * (dt * scene_math::TURN_RATE).min(1.0));
    rig.lift = Some(lift);
    let target = Vec3::new(next.centre.x, lift, next.centre.y);
    let pose = Transform::from_translation(scene_math::camera_eye(target, next.distance)).with_rotation(scene_math::camera_rotation());
    view.set_if_neq(frame.map_or(pose, |frame| frame.place(pose)));
}

fn pick_scene(frame: Option<Res<MapFrame>>, windows: Query<&Window, With<PrimaryWindow>>, views: Query<(&Camera, &Transform), With<SceneView>>, ground: Option<Res<Ground>>, cast: Res<Cast>, mut pick: ResMut<ScenePick>) {
    let ray = windows.single().ok().and_then(Window::cursor_position).and_then(|cursor| {
        let (camera, transform) = views.single().ok()?;
        let on_map = frame.as_ref().map_or(*transform, |frame| frame.unplace(*transform));
        camera.viewport_to_world(&GlobalTransform::from(on_map), cursor).ok()
    });
    let found = match (ray, ground) {
        (Some(ray), Some(ground)) => {
            let targets = cast.actors.iter().filter(|(_, actor)| actor.visible).map(|(id, actor)| pick3d::target(*id, actor.feet, actor.size * actor.scale, actor.height * actor.scale));
            pick3d::pick(&ground, ray.origin, *ray.direction, targets)
        }
        _ => ScenePick::default(),
    };
    pick.set_if_neq(found);
}

fn publish_scene(mut frames: Local<u32>, source: Res<SceneSource>, library: Res<Library>, cast: Res<Cast>, scenery: Res<Scenery>, camera: Res<SceneCamera>, pick: Res<ScenePick>, ground: Option<Res<GroundPaint>>, bed: Res<GroundBed>, adapter: Option<Res<RenderAdapterInfo>>) {
    *frames = frames.wrapping_add(1);
    if *frames % PUBLISH_FRAMES != 0 || (*frames % UNWATCHED_PUBLISH_FRAMES != 0 && !page_state::watched()) {
        return;
    }
    let Some(window) = web_sys::window() else { return };
    let actors = cast.actors.values();
    let missing: Vec<&String> = library.missing.iter().chain(&source.unknown_kinds).collect();
    let report = serde_json::json!({
        "units": cast.actors.len(),
        "unitsDrawn": actors.clone().filter(|actor| actor.dressed && actor.visible).count(),
        "unitsStandingIn": actors.clone().filter(|actor| actor.figure.is_some() && actor.visible).count(),
        "unitsHidden": actors.clone().filter(|actor| !actor.visible).count(),
        "unitsAnimated": cast.animated,
        "corpses": cast.corpses.len(),
        "rings": actors.filter(|actor| actor.ring.is_some()).count(),
        "modelsLoaded": library.shelves.len() - library.loading - library.missing.len(),
        "modelsPending": library.loading + library.queue.len(),
        "modelsWaitedFor": library.unfinished().into_iter().map(|(name, _)| name).collect::<Vec<_>>(),
        "missingModels": missing,
        "props": scenery.placed,
        "propsTotal": source.spots.len(),
        "treesFelled": scenery.props.iter().filter(|prop| !prop.standing).count(),
        "groundPainted": ground.is_some() && bed.painted,
        "camera": [camera.centre.x, camera.centre.y, camera.distance],
        "pickGround": pick.ground.map(|(x, y)| [x, y]),
        "pickUnit": pick.unit,
        "backend": adapter.map(|adapter| format!("{:?}", adapter.backend)),
    });
    if let Ok(value) = js_sys::JSON::parse(&report.to_string()) {
        let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__scene"), &value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy_jayzee::shell::lobby::Action;
    use bevy_jayzee::shell::plugin::LOCAL_PEER;
    use jayzee_engine::adapter::load_native;

    const HERO: &str = "axe-skinned";

    fn world_of_the_game() -> EngineWorld {
        load_native(include_bytes!("../../testdata/moba/moba.osdt"), include_str!("../../testdata/moba/attr_rules.txt"), 1024).expect("the pack loads")
    }

    fn library() -> Library {
        Library::new(ModelSizes::parse(SIZES).expect("the sizes parse"))
    }

    fn order_of(mut library: Library) -> Vec<String> {
        std::iter::from_fn(|| library.queue.next(0)).map(|(name, _)| name).collect()
    }

    #[test]
    fn the_lobby_fetches_picked_heroes_then_buildings_and_creeps_then_the_commonest_props() {
        let source = SceneSource::of(&world_of_the_game());
        let mut lobby = Lobby::server();
        lobby.act(LOCAL_PEER, Action::Claim(4)).expect("a free seat");
        lobby.local_seat = Some(4);
        lobby.act(LOCAL_PEER, Action::FillBots).expect("bots sit down");
        let own = lobby.pack().roster().heroes.iter().position(|hero| *hero == "largo").expect("a hero of the list");
        lobby.act(LOCAL_PEER, Action::Pick(own as u8)).expect("a free hero");
        let mut world = World::new();
        world.insert_resource(source);
        world.insert_resource(lobby);
        world.insert_resource(library());
        world.run_system_once(want_first_models).expect("the first models are asked for");
        world.run_system_once(want_picks).expect("the picks are asked for");
        let source = world.remove_resource::<SceneSource>().expect("the source");
        let order = order_of(world.remove_resource::<Library>().expect("the library"));
        let at = |name: &str| order.iter().position(|held| held == name).unwrap_or_else(|| panic!("{name} is not fetched: {order:?}"));
        assert_eq!(order[0], "largo-skinned");
        assert!(order[1..10].iter().all(|name| source.heroes.contains(name)), "{order:?}");
        assert!(at("tower-skinned") < at("melee-creep-skinned") && at("melee-creep-skinned") < at("tall-tree-skinned"));
        let props: Vec<usize> = order.iter().map(|name| source.spots.iter().filter(|spot| spot.model == name).count()).filter(|&count| count > 0).collect();
        assert!(props.len() > 3 && props.windows(2).all(|pair| pair[0] >= pair[1]), "{props:?}");
        assert_eq!(order.iter().collect::<BTreeSet<_>>().len(), order.len(), "no model is fetched twice");
    }

    fn paint() -> Paint {
        Paint {
            bar: Handle::default(),
            ring: Handle::default(),
            shape: Handle::default(),
            back: Handle::default(),
            select: Handle::default(),
            plain: Handle::default(),
            teams: [Handle::default(), Handle::default()],
            neutral: Handle::default(),
            person: Handle::default(),
            building: Handle::default(),
            clay: [Handle::default(), Handle::default(), Handle::default()],
        }
    }

    fn stage() -> World {
        let mut world = World::new();
        let paint = paint();
        let unit = SceneUnit { id: 7, x: 3.0, y: 4.0, heading: None, owner: 0, hp: 5, hp_max: 10, scale: 1.0, model: HERO, swinging: None, casting: None };
        let entry = Entry { team: 0, visible: true, structure: false, risen: true, size: 2.0 };
        let actor = enter_actor(&mut world.commands(), &paint, &unit, &entry);
        world.flush();
        world.insert_resource(Cast { actors: HashMap::from([(unit.id, actor)]), ..Cast::default() });
        world.insert_resource(library());
        world
    }

    fn drawn_under(world: &World, entity: Entity) -> usize {
        world.get::<Children>(entity).map_or(0, |children| children[..].iter().filter(|&&child| world.get::<Mesh3d>(child).is_some()).count())
    }

    #[test]
    fn a_unit_whose_model_is_still_loading_stands_as_a_figure_until_the_model_takes_its_place() {
        let mut world = stage();
        let (body, figure) = {
            let actor = &world.resource::<Cast>().actors[&7];
            (actor.body, actor.figure.expect("a figure stands in"))
        };
        world.run_system_once(dress_units).expect("dressing runs");
        assert_eq!(drawn_under(&world, body), 1, "the unit is more than a health bar");
        assert!(!world.resource::<Cast>().actors[&7].dressed);

        let part = || Part { mesh: Handle::default(), tints: vec![Handle::default()] };
        let half = Vec3::splat(0.5);
        let model = Model { parts: vec![part(), part()], fit: scene_math::fit(-half, half, 2.0), size: 2.0, skin: None, bounds: (-half, half) };
        world.resource_mut::<Library>().shelves.insert(HERO.to_owned(), Shelf::Ready(model));
        world.run_system_once(dress_units).expect("dressing runs");
        assert!(world.get_entity(figure).is_err(), "the figure leaves when the model comes");
        assert_eq!(drawn_under(&world, body), 2);
        let actor = &world.resource::<Cast>().actors[&7];
        assert!(actor.dressed && actor.figure.is_none());
    }

    const HALF_A_CREEP: Vec3 = Vec3::new(0.5, 1.0, 0.5);

    fn stage_with_a_skinned_unit(feet: Vec3, sun: Option<Vec3>) -> World {
        let mut world = stage();
        let skin = GlbSkin { rig: Arc::new(crate::models::rig::tests::mannequin_rig(1.0)), inverse_bindposes: Handle::default() };
        let part = Part { mesh: Handle::default(), tints: vec![Handle::default()] };
        let model = Model { parts: vec![part], fit: scene_math::fit(-HALF_A_CREEP, HALF_A_CREEP, 2.0), size: 2.0, skin: Some(skin), bounds: (-HALF_A_CREEP, HALF_A_CREEP) };
        world.resource_mut::<Library>().shelves.insert(HERO.to_owned(), Shelf::Ready(model));
        world.resource_mut::<Cast>().actors.get_mut(&7).expect("the unit").feet = feet;
        world.spawn((Window::default(), PrimaryWindow));
        world.spawn((SceneView, Transform::default()));
        if let Some(falls) = sun {
            world.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, GlobalTransform::from(Transform::default().looking_to(falls, Vec3::X))));
        }
        world.run_system_once(dress_units).expect("dressing runs");
        world
    }

    fn look_at(world: &mut World, target: Vec3) {
        let view = Transform::from_translation(scene_math::camera_eye(target, scene_math::CAMERA_DISTANCE)).with_rotation(scene_math::camera_rotation());
        *world.query_filtered::<&mut Transform, With<SceneView>>().single_mut(world).expect("one view") = view;
        world.run_system_once(pose_joints).expect("posing runs");
    }

    fn is_drawn_at(world: &mut World, feet: Vec3) -> bool {
        let body = world.resource::<Cast>().actors[&7].body;
        if *world.get::<Visibility>(body).expect("the body") == Visibility::Hidden {
            return false;
        }
        let joints: Vec<Vec3> = world.query_filtered::<&GlobalTransform, With<Limb>>().iter(world).map(GlobalTransform::translation).collect();
        assert!(!joints.is_empty());
        for joint in joints {
            assert!(joint.distance(feet) < 6.0, "a unit at {feet} may be drawn, into the shadow map too, with a joint at {joint}");
        }
        true
    }

    #[test]
    fn a_skinned_unit_is_never_drawn_with_joints_that_are_not_where_it_stands() {
        let feet = Vec3::new(200.0, 0.0, 200.0);
        let mut world = stage_with_a_skinned_unit(feet, None);
        look_at(&mut world, Vec3::new(120.0, 0.0, 120.0));
        assert!(!is_drawn_at(&mut world, feet), "nothing of the unit can be seen");
        look_at(&mut world, feet);
        assert!(is_drawn_at(&mut world, feet), "the unit is in the middle of the view");
        let walked = feet + Vec3::X * 60.0;
        world.resource_mut::<Cast>().actors.get_mut(&7).expect("the unit").feet = walked;
        look_at(&mut world, feet);
        assert!(!is_drawn_at(&mut world, walked), "the unit left the view and its joints stayed behind");
    }

    #[test]
    fn a_skinned_unit_beside_the_view_is_posed_while_its_shadow_falls_into_the_view() {
        let feet = Vec3::new(200.0, 0.0, 200.0);
        let falls = Vec3::new(-0.9, -0.4, 0.0);
        let beside = |world: &mut World, apart: f32| {
            look_at(world, feet - Vec3::X * apart);
            is_drawn_at(world, feet)
        };
        let mut unshaded = stage_with_a_skinned_unit(feet, None);
        let apart = (0..200).map(|step| step as f32).find(|apart| !beside(&mut unshaded, *apart)).expect("the view ends");
        assert!(beside(&mut stage_with_a_skinned_unit(feet, Some(falls)), apart), "the shadow falls into the view");
        assert!(!beside(&mut stage_with_a_skinned_unit(feet, Some(falls * Vec3::new(-1.0, 1.0, 1.0))), apart), "the shadow falls away from the view");
    }

    #[test]
    fn a_model_that_failed_leaves_the_figure_holds_nothing_up_and_takes_its_place_when_it_arrives() {
        let mut world = stage();
        world.insert_resource(SceneSource::of(&world_of_the_game()));
        world.insert_resource(paint());
        world.init_resource::<Assets<StandardMaterial>>();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin { file_path: "no-such-folder".to_owned(), ..default() })).init_asset::<GlbScene>().init_asset_loader::<crate::models::GlbLoader>();
        let handle: Handle<GlbScene> = app.world().resource::<AssetServer>().load("rts/models/axe-skinned.glb.zst");
        for _ in 0..2000 {
            app.update();
            if app.world().resource::<AssetServer>().load_state(&handle).is_failed() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(app.world().resource::<AssetServer>().load_state(&handle).is_failed());
        world.insert_resource(app.world().resource::<AssetServer>().clone());
        let scenes = app.world_mut().remove_resource::<Assets<GlbScene>>().expect("the scenes");
        world.insert_resource(scenes);
        {
            let mut library = world.resource_mut::<Library>();
            library.shelves.insert(HERO.to_owned(), Shelf::Loading(handle.clone(), Need::Hero));
            library.loading = 1;
        }
        let (body, figure) = {
            let actor = &world.resource::<Cast>().actors[&7];
            (actor.body, actor.figure.expect("a figure stands in"))
        };
        let settle = |world: &mut World| {
            world.run_system_once(settle_models).expect("settling runs");
            world.run_system_once(dress_units).expect("dressing runs");
        };
        settle(&mut world);
        assert_eq!(drawn_under(&world, body), 1);
        assert!(world.get_entity(figure).is_ok(), "the figure stays while the file is asked for again");
        let library = world.resource::<Library>();
        assert!(library.missing.contains(HERO) && library.loading == 0 && library.unfinished().is_empty(), "a broken file does not hold the match up");

        let part = || crate::models::GlbPart { mesh: Handle::default(), material: StandardMaterial::default(), external_texture: None };
        let scene = GlbScene { parts: vec![part(), part()], min: Vec3::splat(-0.5), max: Vec3::splat(0.5), skin: None };
        world.resource_mut::<Assets<GlbScene>>().insert(handle.id(), scene).expect("the handle lives");
        settle(&mut world);
        assert!(world.get_entity(figure).is_err(), "the figure leaves when the model arrives");
        assert_eq!(drawn_under(&world, body), 2);
        let library = world.resource::<Library>();
        assert!(library.missing.is_empty() && library.loading == 0);
    }

    #[test]
    fn a_prop_that_stands_in_is_replaced_where_it_stands_and_a_felled_tree_stays_felled() {
        const TREE_MODEL: &str = "tall-tree-skinned";
        let mut world = World::new();
        let spot = |x: f32| PropSpot { model: TREE_MODEL, pose: PropPose { at: Vec2::new(x, 5.0), yaw: 0.0, scale: 1.0, tint: 0 } };
        world.insert_resource(SceneSource { spots: vec![spot(5.0), spot(9.0)], unknown_kinds: BTreeSet::new(), heroes: BTreeSet::new(), hero_models: HashMap::new(), first_needs: Vec::new() });
        world.insert_resource(MatchTerrain::default());
        world.insert_resource(Ground::new(Heightfield { w: 32, h: 32, corners: vec![0.0; 33 * 33] }));
        world.insert_resource(library());
        world.init_resource::<Scenery>();
        let broken = Shelf::Broken(Handle::default(), stand_in(2.0, &paint()));
        world.resource_mut::<Library>().shelves.insert(TREE_MODEL.to_owned(), broken);
        let place = |world: &mut World| {
            world.run_system_once(place_props).expect("placing runs");
            world.run_system_once(replace_stand_ins).expect("replacing runs");
        };
        world.run_system_once(lay_props).expect("the spots are laid out");
        place(&mut world);
        let stood = |world: &World| world.resource::<Scenery>().props.iter().map(|prop| prop.parts.clone()).collect::<Vec<_>>();
        let before = stood(&world);
        assert_eq!(before.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1]);
        place(&mut world);
        assert_eq!(stood(&world), before, "nothing changes while the model is away");

        world.resource_mut::<Scenery>().props[0].standing = false;
        let part = || Part { mesh: Handle::default(), tints: vec![Handle::default()] };
        let half = Vec3::splat(0.5);
        let model = Model { parts: vec![part(), part()], fit: scene_math::fit(-half, half, 2.0), size: 2.0, skin: None, bounds: (-half, half) };
        world.resource_mut::<Library>().shelves.insert(TREE_MODEL.to_owned(), Shelf::Ready(model));
        place(&mut world);
        let after = stood(&world);
        assert_eq!(after.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
        assert!(before.iter().flatten().all(|&part| world.get_entity(part).is_err()), "no stand-in is left under the model");
        assert_eq!(world.get::<Visibility>(after[0][0]), Some(&Visibility::Hidden));
        let scenery = world.resource::<Scenery>();
        assert!(scenery.standing_in.is_empty() && scenery.placed == 2);
    }

    #[test]
    fn a_model_in_view_is_asked_for_before_one_that_is_far_or_hidden() {
        let mut world = stage();
        world.insert_resource(SceneSource::of(&world_of_the_game()));
        world.insert_resource(SceneCamera { centre: Vec2::new(3.0, 4.0), distance: scene_math::CAMERA_DISTANCE });
        world.run_system_once(want_seen_models).expect("asking runs");
        assert_eq!(world.resource::<Library>().queue.waiting().collect::<Vec<_>>(), [(HERO, Need::InView)]);

        world.insert_resource(library());
        world.insert_resource(SceneCamera { centre: Vec2::new(200.0, 200.0), distance: scene_math::CAMERA_DISTANCE });
        world.run_system_once(want_seen_models).expect("asking runs");
        assert_eq!(world.resource::<Library>().queue.waiting().collect::<Vec<_>>(), [(HERO, Need::Hero)]);
    }
}
