use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy::asset::LoadState;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, NoFrustumCulling};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::light::NotShadowCaster;
use bevy::light::cluster::{ClusterConfig, GlobalClusterSettings};
use bevy::math::Affine3A;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::window::PrimaryWindow;
use bevy_jayzee::net::foretold::Foretold;
use bevy_jayzee::shell::controls::Selection;
use bevy_jayzee::shell::ground::GroundPlan;
use bevy_jayzee::shell::ground_look::{GroundLookPlugin, GroundMaterial};
use bevy_jayzee::shell::map_frame::MapFrame;
use bevy_jayzee::shell::match_view::{LocalSeat, ShellSet};
use bevy_jayzee::shell::panels::{PanelState, UiHover};
use bevy_jayzee::shell::pick3d::{self, Ground, SceneCamera, ScenePick};
use bevy_jayzee::shell::plots::{boxed, Plots, Sight};
use bevy_jayzee::shell::plugin::{keep_match_terrain, playing, AppState, GameOut, MatchTerrain, TICKS_PER_SECOND};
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

mod motion;

#[cfg(all(feature = "gpu", feature = "gl"))]
compile_error!("bevy ignores webgl2 when webgpu is on: build one renderer, --no-default-features --features gl for WebGL2");
#[cfg(not(any(feature = "gpu", feature = "gl")))]
compile_error!("build one renderer: --features gpu for WebGPU or --features gl for WebGL2");

const SIZES: &str = include_str!("../../testdata/moba/prop_sizes.json");
const SKY: Color = Color::srgb(29.0 / 255.0, 37.0 / 255.0, 44.0 / 255.0);
const SKIRT: Color = Color::srgb(0.13, 0.17, 0.09);
const BARE_GROUND: Color = Color::srgb(0.2, 0.27, 0.13);
const BARE_MODEL: [f32; 3] = [0.55, 0.5, 0.42];
const NEUTRAL_COLOR: Color = Color::srgb(0.75, 0.75, 0.75);
const TEAM_COLORS: [Color; 2] = [Color::srgb(0.227, 0.482, 0.835), Color::srgb(0.835, 0.329, 0.227)];
const SELECT_COLOR: Color = Color::srgb(0.95, 0.85, 0.3);
const AMBIENT_TINT: Color = Color::srgb(0.85, 0.92, 1.0);
const AMBIENT_BRIGHTNESS: f32 = 80.0;
const SUN_ILLUMINANCE: f32 = 3_500.0;
const SKIRT_SCALE: f32 = 5.0;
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

struct PropSpot {
    model: &'static str,
    pose: PropPose,
}

#[derive(Resource)]
pub struct SceneSource {
    spots: Vec<PropSpot>,
    unknown_kinds: BTreeSet<String>,
    heroes: BTreeSet<String>,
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
        let heroes = world.cat.units.iter().zip(&world.cat.unit_ext).filter(|(_, ext)| ext.player_controlled).map(|(unit, _)| world.cat.name(unit.model).to_owned()).collect();
        SceneSource { spots, unknown_kinds, heroes }
    }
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
}

impl Paint {
    fn of_team(&self, team: u8) -> Handle<StandardMaterial> {
        self.teams.get(usize::from(team)).unwrap_or(&self.neutral).clone()
    }
}

#[derive(Resource)]
pub struct GroundPaint {
    pub material: Handle<GroundMaterial>,
}

#[derive(Resource)]
struct GroundBed {
    material: Handle<GroundMaterial>,
    skirt: Handle<StandardMaterial>,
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
    Loading(Handle<GlbScene>),
    Ready(Model),
}

#[derive(Resource)]
pub struct Library {
    shelves: HashMap<String, Shelf>,
    sizes: ModelSizes,
    missing: BTreeSet<String>,
    loading: usize,
}

impl Library {
    #[cfg(feature = "gpu")]
    pub fn is_loaded(&self) -> bool {
        self.loading == 0
    }

    fn request(&mut self, name: &str, server: &AssetServer) {
        if self.shelves.contains_key(name) {
            return;
        }
        self.shelves.insert(name.to_owned(), Shelf::Loading(server.load(format!("rts/models/{name}.glb.zst"))));
        self.loading += 1;
    }

    fn ready(&self, name: &str) -> Option<&Model> {
        match self.shelves.get(name) {
            Some(Shelf::Ready(model)) => Some(model),
            _ => None,
        }
    }
}

struct Actor {
    holder: Entity,
    body: Entity,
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
            .insert_resource(Library { shelves: HashMap::new(), sizes: ModelSizes::parse(SIZES).expect("the model sizes shipped with the game parse"), missing: BTreeSet::new(), loading: 0 })
            .init_resource::<Cast>()
            .init_resource::<Scenery>()
            .init_resource::<Rig>()
            .init_resource::<ScenePick>()
            .init_resource::<SceneCamera>()
            .add_plugins(GroundLookPlugin)
            .add_systems(Startup, (set_the_stage, make_ground_bed, preload_props))
            .add_systems(OnEnter(AppState::Match), (clear_scene, lay_props).chain().after(keep_match_terrain))
            .add_systems(OnEnter(AppState::Lobby), clear_scene)
            .add_systems(Update, (settle_models, shape_ground, paint_ground).chain())
            .add_systems(
                Update,
                (raise_ground.run_if(not(resource_exists::<Ground>)), hear_cues, follow_engine, dress_units, place_props, fell_trees, steer_camera, show_props, pose_units, bury_dead, pose_joints, ring_units, pick_scene)
                    .chain()
                    .after(paint_ground)
                    .in_set(SceneSet)
                    .after(ShellSet::Apply)
                    .run_if(playing),
            )
            .add_systems(PostUpdate, publish_scene);
    }

    fn finish(&self, app: &mut App) {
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
        select: materials.add(StandardMaterial { base_color: SELECT_COLOR, unlit: true, depth_bias: RING_DEPTH_BIAS, ..default() }),
        plain: materials.add(StandardMaterial { base_color: bare(1.0, 1.0, 1.0), ..default() }),
    };
    commands.insert_resource(paint);
}

fn bare(r: f32, g: f32, b: f32) -> Color {
    Color::srgb(BARE_MODEL[0] * r, BARE_MODEL[1] * g, BARE_MODEL[2] * b)
}

fn preload_props(source: Res<SceneSource>, server: Res<AssetServer>, mut library: ResMut<Library>) {
    for spot in &source.spots {
        library.request(spot.model, &server);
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

fn make_ground_bed(mut commands: Commands, frame: Option<Res<MapFrame>>, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut grounds: ResMut<Assets<GroundMaterial>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let unlit = frame.is_none();
    let material = grounds.add(GroundMaterial::bare(BARE_GROUND, unlit, &mut images));
    let skirt = materials.add(StandardMaterial { base_color: SKIRT, unlit, perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
    let speck = terrain::mesh(&Heightfield { w: 1, h: 1, corners: vec![0.0; 4] });
    let place = Transform::from_scale(Vec3::splat(WARM_SPECK_SCALE));
    let place = frame.map_or(place, |frame| frame.place(place));
    let warm = commands.spawn((Mesh3d(meshes.add(speck)), MeshMaterial3d(material.clone()), place, NoFrustumCulling)).id();
    commands.insert_resource(GroundBed { material, skirt, shape: None, warm: Some(warm), painted: false });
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
    let size = ground.size();
    commands.spawn((SceneItem, Mesh3d(mesh), MeshMaterial3d(bed.material.clone()), Transform::default()));
    commands.spawn((
        SceneItem,
        Skirt,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(size.x * SKIRT_SCALE, size.y * SKIRT_SCALE))),
        MeshMaterial3d(bed.skirt.clone()),
        Transform::from_xyz(size.x / 2.0, -0.02, size.y / 2.0),
    ));
    if let Some(warm) = bed.warm.take() {
        commands.entity(warm).despawn();
    }
    commands.insert_resource(GroundPaint { material: bed.material.clone() });
    commands.insert_resource(ground);
}

fn settle_models(mut library: ResMut<Library>, paint: Res<Paint>, source: Res<SceneSource>, scenes: Res<Assets<GlbScene>>, server: Res<AssetServer>, mut materials: ResMut<Assets<StandardMaterial>>) {
    if library.loading == 0 {
        return;
    }
    let Library { shelves, sizes, missing, loading } = &mut *library;
    for (name, shelf) in shelves.iter_mut() {
        let Shelf::Loading(handle) = &*shelf else { continue };
        let size = sizes.of(name) * if source.heroes.contains(name) { scene_math::HERO_DRAW_SCALE } else { 1.0 };
        let model = if let Some(scene) = scenes.get(handle) {
            shelve(scene, size, &server, &mut materials)
        } else if matches!(server.load_state(handle), LoadState::Failed(_)) {
            missing.insert(name.clone());
            stand_in(size, &paint)
        } else {
            continue;
        };
        *shelf = Shelf::Ready(model);
        *loading -= 1;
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

fn place_props(mut commands: Commands, frame: Option<Res<MapFrame>>, source: Res<SceneSource>, library: Res<Library>, terrain: Res<MatchTerrain>, ground: Option<Res<Ground>>, mut scenery: ResMut<Scenery>) {
    let Some(ground) = ground else { return };
    if scenery.waiting.is_empty() {
        return;
    }
    let scenery = &mut *scenery;
    let mut budget = PROPS_PER_FRAME;
    for (name, waiting) in &mut scenery.waiting {
        let Some(model) = library.ready(name) else { continue };
        while budget > 0 {
            let Some(at) = waiting.pop() else { break };
            budget -= 1;
            let pose = source.spots[at].pose;
            let feet = Vec3::new(pose.at.x, ground.field.at(pose.at.x, pose.at.y), pose.at.y);
            let rotation = Quat::from_rotation_y(pose.yaw);
            let transform = Transform { translation: feet + rotation * (model.fit.offset * pose.scale), rotation, scale: Vec3::splat(model.fit.scale * pose.scale) };
            let prop = scenery.props.len();
            let (low, high) = boxed(&transform, model.bounds.0, model.bounds.1);
            let plot = scenery.plots.put(prop, low, high);
            let visibility = shown_as(scenery.plots.is_shown(plot));
            let stands = frame.as_ref().map_or(transform, |frame| frame.place(transform));
            let parts: Vec<Entity> = model
                .parts
                .iter()
                .map(|part| commands.spawn((SceneItem, Placed, Mesh3d(part.mesh.clone()), MeshMaterial3d(part_material(part, pose.tint)), stands, visibility)).id())
                .collect();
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

fn show_props(frame: Option<Res<MapFrame>>, views: Query<(&Transform, &Projection), With<SceneView>>, suns: Query<(&DirectionalLight, &GlobalTransform)>, mut scenery: ResMut<Scenery>, mut shown: Query<&mut Visibility>) {
    let Ok((eye, projection)) = views.single() else { return };
    let eye = frame.as_ref().map_or(*eye, |frame| frame.unplace(*eye));
    let sun = suns.iter().find(|(light, _)| light.shadow_maps_enabled).map(|(_, at)| {
        let falls = *at.forward();
        frame.as_ref().map_or(falls, |frame| frame.transform().rotation.inverse() * falls)
    });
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

fn enter_actor(commands: &mut Commands, paint: &Paint, unit: &SceneUnit, team: u8, visible: bool, structure: bool, risen: bool) -> Actor {
    let holder = commands.spawn((SceneItem, Transform::default(), shown_as(visible))).id();
    let body = commands.spawn((Transform::default(), Visibility::default(), ChildOf(holder))).id();
    let bar = commands.spawn((Mesh3d(paint.bar.clone()), MeshMaterial3d(paint.back.clone()), Transform::from_rotation(scene_math::camera_rotation()), NotShadowCaster, ChildOf(holder))).id();
    let fill = commands.spawn((Mesh3d(paint.bar.clone()), MeshMaterial3d(paint.of_team(team)), Transform::default(), NotShadowCaster, ChildOf(bar))).id();
    let at = Vec2::new(unit.x, unit.y);
    let yaw = scene_math::target_yaw(unit.heading, Vec2::ZERO, 0.0);
    Actor {
        holder,
        body,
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
        size: scene_math::MODEL_FALLBACK_SIZE,
        height: scene_math::MODEL_FALLBACK_SIZE,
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
    server: Res<AssetServer>,
    mut library: ResMut<Library>,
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
            library.request(unit.model, &server);
            corpses.retain(|corpse| {
                let other = corpse.id != unit.id;
                if !other {
                    commands.entity(corpse.actor.holder).despawn();
                }
                other
            });
            enter_actor(&mut commands, &paint, &unit, team, visible, engine.0.is_structure(unit.id), opening)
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
        }
    }
    for (id, mut actor) in actors.extract_if(|_, actor| actor.stamp != tick) {
        if actor.visible && actor.dressed && fallen.contains(&id) {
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

fn pose_joints(placed: Option<Res<MapFrame>>, windows: Query<&Window, With<PrimaryWindow>>, views: Query<&Transform, With<SceneView>>, mut cast: ResMut<Cast>, mut scratch: Local<Scratch>, mut frame: Local<u32>, mut limbs: Query<&mut GlobalTransform, With<Limb>>) {
    let (Ok(window), Ok(view)) = (windows.single(), views.single()) else { return };
    let up = scene_math::CAMERA_FOV_Y / 2.0;
    let across = (up.tan() * window.width() / window.height().max(1.0)).atan();
    let eye = Eye { view: placed.as_ref().map_or(*view, |placed| placed.unplace(*view)), half: (across, up) };
    let map = placed.as_ref().map_or(Affine3A::IDENTITY, |placed| placed.transform().compute_affine());
    *frame = frame.wrapping_add(1);
    let Cast { actors, corpses, animated, .. } = &mut *cast;
    let crowd = std::mem::take(animated);
    let bodies = actors.iter_mut().map(|(id, actor)| (*id, actor)).chain(corpses.iter_mut().map(|corpse| (corpse.id, &mut corpse.actor)));
    for (id, actor) in bodies {
        let Some(own) = &mut actor.limbs else { continue };
        let height = actor.height * actor.scale;
        let centre = actor.feet + Vec3::Y * height / 2.0;
        if !actor.visible || !eye.sees(centre, own.reach * actor.scale.max(1.0) + height) {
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
        "unitsHidden": actors.clone().filter(|actor| !actor.visible).count(),
        "unitsAnimated": cast.animated,
        "corpses": cast.corpses.len(),
        "rings": actors.filter(|actor| actor.ring.is_some()).count(),
        "modelsLoaded": library.shelves.len() - library.loading - library.missing.len(),
        "modelsPending": library.loading,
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
