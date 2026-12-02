use crate::query_value;
use bevy::camera::primitives::Aabb;
use bevy::camera::{PerspectiveProjection, Projection};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy_jayzee::engine::ground_splat;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use crate::glb::GlbScene;
use std::collections::HashMap;
use bevy_jayzee::engine::adapter::load_native;
use bevy_jayzee::engine::fixed;
use bevy_jayzee::engine::replay::Recording;
use bevy_jayzee::engine::replay_commands::decode_command_line;
use bevy_jayzee::engine::world::EngineWorld;
use bevy_jayzee::shell::seam::Engine;

#[path = "../../src/rts/capture.rs"]
mod capture;

const IMAGE: &[u8] = include_bytes!("../../testdata/duel-routes/duel-routes.osdt");
const RULES: &str = include_str!("../../testdata/duel-routes/attr_rules.txt");
const REPLAY: &str = include_str!("../../testdata/duel-routes/duel-routes.replay");
const PROP_SIZES: &str = include_str!("../../testdata/rts/prop_sizes.json");
const MAX_UNITS: usize = 1024;
const MODEL_FALLBACK_SIZE: f32 = 1.8;
const SETTLE_FRAMES: u32 = 10;
const AMBIENT_BRIGHTNESS: f32 = 80.0;
const SUN_ILLUMINANCE: f32 = 3_500.0;
const AMBIENT_TINT: (f32, f32, f32) = (0.85, 0.92, 1.0);
const MAP_WIDTH: f32 = 40.0;
const MAP_DEPTH: f32 = 25.0;
const MAP_CENTRE_X: f32 = 20.0;
const MAP_CENTRE_Z: f32 = 12.5;
const GROUND_TILE: f32 = 10.0;
const GROUND_TINT: f32 = 0.65;
const SKY: (f32, f32, f32) = (29.0 / 255.0, 37.0 / 255.0, 44.0 / 255.0);
const MODEL_FOR_KIND: [(&str, &str); 4] = [
    ("skirmisher", "character-archer"),
    ("warden", "arc-warden-skinned"),
    ("tender", "tender-skinned"),
    ("beacon", "pillar-obelisk"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub tick: u32,
    pub lane: Option<f64>,
    pub fog_player: Option<u8>,
    pub ground_tile: f32,
    pub ground_tint: f32,
    pub ground_nearest: bool,
    pub ambient_scale: f32,
    pub sun_scale: f32,
}

pub fn request() -> Option<Request> {
    let tick = query_value("tick")?.parse().ok()?;
    let lane = query_value("lane").and_then(|lane| if lane == "all" { None } else { lane.parse().ok() });
    let fog_player = (query_value("fog").as_deref() == Some("1")).then_some(1);
    let ground_tile = query_value("gtile").and_then(|v| v.parse().ok()).unwrap_or(GROUND_TILE);
    let ground_tint = query_value("gtint").and_then(|v| v.parse().ok()).unwrap_or(GROUND_TINT);
    let ground_nearest = query_value("gfilter").as_deref() == Some("nearest");
    let ambient_scale = query_value("gamb").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let sun_scale = query_value("gsun").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    Some(Request { tick, lane, fog_player, ground_tile, ground_tint, ground_nearest, ambient_scale, sun_scale })
}

fn replay_at(tick: u32) -> EngineWorld {
    let mut world = load_native(IMAGE, RULES, MAX_UNITS).expect("duel-routes image");
    let recording = Recording::parse(REPLAY).expect("duel-routes replay parses");
    let mut commands = recording.commands.iter().peekable();
    while world.tick_number() < tick {
        let now = world.tick_number();
        while let Some(command) = commands.peek() {
            if command.tick != now {
                break;
            }
            let line = command.tokens.join(" ");
            let decoded = decode_command_line(&line).expect("duel-routes command decodes");
            decoded.apply(&mut world);
            commands.next();
        }
        Engine::tick(&mut world, &[]).expect("duel-routes tick");
    }
    world
}

fn kind_name(world: &EngineWorld, unit: usize) -> String {
    usize::try_from(world.type_of[unit])
        .ok()
        .and_then(|kind| world.cat.units.get(kind))
        .map(|def| world.cat.name(def.name).to_string())
        .unwrap_or_default()
}

fn units_of(world: &EngineWorld, fog_player: Option<u8>) -> Vec<(capture::Unit, String)> {
    (0..world.n)
        .filter(|&i| world.alive[i] != 0 && fog_player.is_none_or(|p| world.visible(p, i, &|_, _| false)))
        .map(|i| {
            let unit = capture::Unit { id: i, x: f64::from(world.pos_x[i]) / f64::from(fixed::ONE), z: f64::from(world.pos_y[i]) / f64::from(fixed::ONE) };
            (unit, kind_name(world, i))
        })
        .collect()
}

fn model_name(kind: &str) -> &'static str {
    MODEL_FOR_KIND.iter().find(|(name, _)| *name == kind).map(|(_, model)| *model).unwrap_or("character-archer")
}

#[derive(Resource)]
struct Frame {
    request: Request,
    fit: capture::Fit,
    frames: u32,
    reported: bool,
    sim_ticks: u32,
    hash: u64,
    alive: usize,
    all_units: usize,
    control: u64,
}

#[derive(Component)]
struct RtsUnit {
    model: &'static str,
    base: Vec3,
    fitted: bool,
    attached: bool,
}

#[derive(Resource)]
struct Models(HashMap<&'static str, Handle<GlbScene>>);

fn sizes() -> HashMap<String, f32> {
    let value: serde_json::Value = serde_json::from_str(PROP_SIZES).expect("prop sizes");
    value.as_object().expect("prop sizes object").iter().map(|(name, size)| (name.clone(), size.as_f64().unwrap_or(0.0) as f32)).collect()
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, asset_server: Res<AssetServer>, frame: Res<Frame>) {
    let layers: [Handle<Image>; 4] = ["rts/textures/grass.jpg", "rts/textures/grass_b_256.jpg", "rts/textures/lane_earth_256.jpg", "rts/textures/rock024_color.jpg"].map(|path| asset_server.load(path));
    commands.insert_resource(GroundLayers(layers));
    let target = Vec3::new(frame.fit.target[0] as f32, frame.fit.target[1] as f32, frame.fit.target[2] as f32);
    let camera = capture::Camera::orbit(frame.fit.target, frame.fit.distance, capture::FIT_PITCH);
    let eye = Vec3::new(camera.eye()[0] as f32, camera.eye()[1] as f32, camera.eye()[2] as f32);
    commands.spawn((
        Camera3d::default(),
        Tonemapping::None,
        Projection::Perspective(PerspectiveProjection {
            fov: capture::FOV_Y as f32,
            aspect_ratio: (capture::VIEWPORT_CSS.0 / capture::VIEWPORT_CSS.1) as f32,
            near: camera.near_of() as f32,
            far: camera.far as f32,
            ..default()
        }),
        Transform::from_translation(eye).looking_at(target, Vec3::Y),
    ));
    let sun = Vec3::new(0.4, 1.0, 0.6).normalize() * 10.0;
    commands.spawn((DirectionalLight { illuminance: SUN_ILLUMINANCE * frame.request.sun_scale, shadow_maps_enabled: false, ..default() }, Transform::from_translation(sun).looking_at(Vec3::ZERO, Vec3::Y)));
    let ground_material = materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
    commands.insert_resource(GroundMaterial(ground_material.clone()));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(MAP_WIDTH, MAP_DEPTH))),
        MeshMaterial3d(ground_material),
        Transform::from_xyz(MAP_CENTRE_X, 0.0, MAP_CENTRE_Z),
    ));
    let mut handles = HashMap::new();
    for (_, model) in MODEL_FOR_KIND {
        handles.insert(model, asset_server.load::<GlbScene>(format!("rts/models/{model}.glb")));
    }
    commands.insert_resource(Models(handles));
}

fn spawn_units(mut commands: Commands, frame: Res<Frame>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    let world = replay_at(frame.request.tick);
    for (unit, kind) in units_of(&world, frame.request.fog_player) {
        if frame.request.lane.is_some_and(|lane| (unit.z - lane).abs() > capture::LANE_REACH) {
            continue;
        }
        let model = model_name(&kind);
        commands.spawn((
            Transform::from_xyz(unit.x as f32, 0.0, unit.z as f32),
            Visibility::default(),
            RtsUnit { model, base: Vec3::new(unit.x as f32, 0.0, unit.z as f32), fitted: false, attached: false },
        ));
    }
}

fn fit_models(
    mut units: Query<(&mut RtsUnit, &mut Transform, &Children)>,
    children: Query<&Children>,
    meshes: Query<(&Aabb, &GlobalTransform)>,
) {
    let table = sizes();
    for (mut unit, mut transform, root_children) in &mut units {
        if unit.fitted {
            continue;
        }
        let mut corners = Vec::new();
        let mut stack: Vec<Entity> = root_children.iter().collect();
        while let Some(entity) = stack.pop() {
            if let Ok((aabb, global)) = meshes.get(entity) {
                for corner in 0..8 {
                    let offset = Vec3::new(if corner & 1 == 0 { -1.0 } else { 1.0 }, if corner & 2 == 0 { -1.0 } else { 1.0 }, if corner & 4 == 0 { -1.0 } else { 1.0 });
                    corners.push(global.transform_point(Vec3::from(aabb.center) + offset * Vec3::from(aabb.half_extents)) - unit.base);
                }
            }
            if let Ok(more) = children.get(entity) {
                stack.extend(more.iter());
            }
        }
        if corners.is_empty() {
            continue;
        }
        let ready = children_have_scene(root_children, &children, &meshes);
        if !ready {
            continue;
        }
        let (min, max) = corners.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let size = table.get(unit.model).copied().unwrap_or(MODEL_FALLBACK_SIZE);
        let extent = (max.x - min.x).max(max.z - min.z).max(f32::EPSILON);
        let scale = size / extent;
        let centre = (min + max) * 0.5;
        transform.scale = Vec3::splat(scale);
        transform.translation = unit.base + Vec3::new(-centre.x * scale, -min.y * scale, -centre.z * scale);
        unit.fitted = true;
    }
}

fn children_have_scene(root: &Children, children: &Query<&Children>, meshes: &Query<(&Aabb, &GlobalTransform)>) -> bool {
    let mut stack: Vec<Entity> = root.iter().collect();
    let mut found = false;
    while let Some(entity) = stack.pop() {
        if meshes.get(entity).is_ok() {
            found = true;
        }
        if let Ok(more) = children.get(entity) {
            stack.extend(more.iter());
        }
    }
    found
}

fn report_ready(mut frame: ResMut<Frame>, units: Query<(Entity, &RtsUnit)>, cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>, meshes: Query<(&Aabb, &GlobalTransform, &ChildOf), With<Mesh3d>>) {
    if frame.reported {
        return;
    }
    frame.frames += 1;
    let fitted = units.iter().filter(|(_, unit)| unit.fitted).count();
    let expected = units.iter().count();
    if frame.frames >= SETTLE_FRAMES && fitted == expected {
        frame.reported = true;
        let window = web_sys::window().expect("window");
        let _ = js_sys::Reflect::set(&window, &"__rtsReady".into(), &true.into());
        let boxes = unit_boxes(&units, &cameras, &meshes);
        let state = format!("{{\"tick\":{},\"sim_ticks\":{},\"hash\":\"{:016x}\",\"control\":\"{:016x}\",\"alive\":{},\"all_units\":{},\"in_lane\":{},\"distance\":{},\"units\":{},\"boxes\":[{}]}}", frame.request.tick, frame.sim_ticks, frame.hash, frame.control, frame.alive, frame.all_units, expected, frame.fit.distance, expected, boxes);
        let _ = js_sys::Reflect::set(&window, &"__rtsState".into(), &state.into());
    }
}

fn unit_boxes(units: &Query<(Entity, &RtsUnit)>, cameras: &Query<(&Camera, &GlobalTransform), With<Camera3d>>, meshes: &Query<(&Aabb, &GlobalTransform, &ChildOf), With<Mesh3d>>) -> String {
    let Some((camera, camera_transform)) = cameras.iter().next() else {
        return String::new();
    };
    let mut parts = Vec::new();
    for (entity, unit) in units.iter() {
        let mut corners = Vec::new();
        for (aabb, global, parent) in meshes.iter() {
            if parent.parent() != entity {
                continue;
            }
            let (c, h) = (Vec3::from(aabb.center), Vec3::from(aabb.half_extents));
            for corner in 0..8 {
                let sign = Vec3::new(
                    if corner & 1 == 0 { -1.0 } else { 1.0 },
                    if corner & 2 == 0 { -1.0 } else { 1.0 },
                    if corner & 4 == 0 { -1.0 } else { 1.0 },
                );
                if let Ok(p) = camera.world_to_viewport(camera_transform, global.transform_point(c + sign * h)) {
                    corners.push(p);
                }
            }
        }
        if corners.is_empty() {
            continue;
        }
        let (lo, hi) = corners.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        parts.push(format!("{{\"model\":\"{}\",\"box\":[{},{},{},{}]}}", unit.model, lo.x, lo.y, hi.x, hi.y));
    }
    parts.join(",")
}

fn attach_models(mut commands: Commands, scenes: Res<Assets<GlbScene>>, models: Res<Models>, asset_server: Res<AssetServer>, mut materials: ResMut<Assets<StandardMaterial>>, mut units: Query<(Entity, &mut RtsUnit)>) {
    for (entity, mut unit) in &mut units {
        if unit.attached {
            continue;
        }
        let Some(scene) = scenes.get(&models.0[unit.model]) else {
            continue;
        };
        for primitive in &scene.primitives {
            let mut standard = primitive.material.standard.clone();
            if let Some(uri) = &primitive.material.external_texture {
                standard.base_color_texture = Some(asset_server.load(format!("rts/models/{uri}")));
            }
            commands.spawn((
                Mesh3d(primitive.mesh.clone()),
                MeshMaterial3d(materials.add(standard)),
                primitive.transform,
                ChildOf(entity),
            ));
        }
        unit.attached = true;
    }
}

#[derive(Resource)]
struct GroundLayers([Handle<Image>; 4]);

#[derive(Resource)]
struct GroundMaterial(Handle<StandardMaterial>);

#[derive(Resource)]
struct GroundControl(ground_splat::ControlMap);

#[derive(Resource, Default)]
struct GroundBaked(bool);

const GROUND_RES: usize = 16;
const GROUND_UV_PER_CELL: f64 = 0.25;

fn bake_ground(
    mut baked_flag: ResMut<GroundBaked>,
    layers: Res<GroundLayers>,
    control: Res<GroundControl>,
    ground: Res<GroundMaterial>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if baked_flag.0 { return; }
    let (baked, size) = {
        let mut sources: Vec<(&[u8], usize, usize)> = Vec::with_capacity(4);
        for handle in &layers.0 {
            let Some(image) = images.get(handle) else { return };
            let Some(bytes) = image.data.as_deref() else { return };
            let size = image.texture_descriptor.size;
            let (w, h) = (size.width as usize, size.height as usize);
            assert_eq!(bytes.len(), w * h * 4, "ground layer is RGBA8");
            sources.push((bytes, w, h));
        }
        let four: [ground_splat::Layer; 4] = std::array::from_fn(|k| sources[k]);
        let baked = ground_splat::bake(&control.0, four, GROUND_RES, GROUND_UV_PER_CELL, (MAP_WIDTH as f64, MAP_DEPTH as f64));
        (baked, (MAP_WIDTH as u32 * GROUND_RES as u32, MAP_DEPTH as u32 * GROUND_RES as u32))
    };
    let image = Image::new(Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 }, TextureDimension::D2, baked, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    let texture = images.add(image);
    if let Some(mut material) = materials.get_mut(&ground.0) { material.base_color_texture = Some(texture); }
    baked_flag.0 = true;
}

pub fn add(app: &mut App, request: Request) {
    app.insert_resource(ClearColor(Color::srgb(SKY.0, SKY.1, SKY.2)));
    app.insert_resource(GlobalAmbientLight { color: Color::srgb(AMBIENT_TINT.0, AMBIENT_TINT.1, AMBIENT_TINT.2), brightness: AMBIENT_BRIGHTNESS * request.ambient_scale, ..default() });
    let world = replay_at(request.tick);
    let units: Vec<capture::Unit> = units_of(&world, None).into_iter().map(|(unit, _)| unit).collect();
    let lane = capture::lane_units(&units, request.lane);
    let fit = capture::capture_fit(&lane).expect("lane fit");
    let hash = world.state_hash();
    let sim_ticks = world.tick_number();
    let alive = (0..world.n).filter(|&i| world.alive[i] != 0).count();
    let all_units = units_of(&world, None).len();
    let control = ground_splat::control_map(&world.grid);
    let control_sum = control.checksum();
    app.insert_resource(GroundControl(control));
    app.insert_resource(GroundBaked::default());
    app.insert_resource(Frame {
        control: control_sum, request, fit, frames: 0, reported: false, sim_ticks, hash, alive, all_units })
        .add_systems(Startup, setup)
        .add_systems(Update, (spawn_units, attach_models, fit_models, report_ready).chain())
        .add_systems(Update, bake_ground);
}
