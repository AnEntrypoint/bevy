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
use crate::terrain;
use std::collections::HashMap;
use bevy_jayzee::engine::adapter::{apply_replay_command, load_native};
use bevy_jayzee::games::moba::rules::MobaRules;
use std::collections::BTreeMap;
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
const MOBA_IMAGE: &[u8] = include_bytes!("../../testdata/moba/moba.osdt");
const MOBA_RULES: &str = include_str!("../../testdata/moba/attr_rules.txt");
const MOBA_REPLAY: &str = include_str!("../../testdata/moba/moba-mod-hosted.replay");
const MOBA_PROP_SIZES: &str = include_str!("../../testdata/moba/prop_sizes.json");
const BOTA_IMAGE: &[u8] = include_bytes!("../../testdata/bota/bota.osdt");
const BOTA_RULES: &str = include_str!("../../testdata/bota/attr_rules.txt");
const BOTA_REPLAY: &str = include_str!("../../testdata/bota/bota-mod-hosted.replay");
const BOTA_PROP_SIZES: &str = include_str!("../../testdata/bota/prop_sizes.json");
const INPUT_CODES: [&str; 6] = ["ui", "ta", "tg", "tm", "sg", "sw"];
const MAX_UNITS: usize = 1024;
const MODEL_FALLBACK_SIZE: f32 = 1.8;
const SETTLE_FRAMES: u32 = 10;
const AMBIENT_BRIGHTNESS: f32 = 80.0;
const SUN_ILLUMINANCE: f32 = 3_500.0;
const AMBIENT_TINT: (f32, f32, f32) = (0.85, 0.92, 1.0);
const MAP_WIDTH: f32 = 40.0;
const MAP_DEPTH: f32 = 25.0;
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
    pub pack: Pack,
    pub band: Option<Band>,
    pub auto_band: bool,
    pub rock_tint: Option<f64>,
    pub lane: Option<f64>,
    pub fog_player: Option<u8>,
    pub ground_tile: f32,
    pub ground_tint: f32,
    pub ground_nearest: bool,
    pub ambient_scale: f32,
    pub sun_scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pack {
    Duel,
    Moba,
    Bota,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub z: f64,
    pub half_width: f64,
    pub x_min: f64,
    pub x_max: f64,
}

#[derive(Resource)]
struct ModelNames(Vec<String>);

#[derive(Resource)]
struct SizeTable(HashMap<String, f32>);

fn parse_band(text: &str) -> Option<Band> {
    let values: Vec<f64> = text.split(',').map(|v| v.parse().ok()).collect::<Option<Vec<f64>>>()?;
    match values[..] {
        [z, half_width, x_min, x_max] => Some(Band { z, half_width, x_min, x_max }),
        _ => None,
    }
}

const BAND_HALF_WIDTH: f64 = 8.0;

fn densest_band(units: &[capture::Unit]) -> Option<Band> {
    let centre = units.iter().copied().max_by_key(|c| units.iter().filter(|o| (o.z - c.z).abs() <= BAND_HALF_WIDTH && (o.x - c.x).abs() <= BAND_HALF_WIDTH).count())?;
    Some(Band { z: centre.z, half_width: BAND_HALF_WIDTH, x_min: centre.x - BAND_HALF_WIDTH, x_max: centre.x + BAND_HALF_WIDTH })
}

fn band_units(units: &[capture::Unit], band: Band) -> Vec<capture::Unit> {
    units.iter().copied().filter(|unit| (unit.z - band.z).abs() <= band.half_width && unit.x >= band.x_min && unit.x <= band.x_max).collect()
}

pub fn request() -> Option<Request> {
    let tick = query_value("tick")?.parse().ok()?;
    let lane = query_value("lane").and_then(|lane| if lane == "all" { None } else { lane.parse().ok() });
    let pack = match query_value("pack").as_deref() {
        Some("moba") => Pack::Moba,
        Some("bota") => Pack::Bota,
        _ => Pack::Duel,
    };
    let band = query_value("band").and_then(|text| parse_band(&text));
    let fog_player = (query_value("fog").as_deref() == Some("1")).then_some(1);
    let ground_tile = query_value("gtile").and_then(|v| v.parse().ok()).unwrap_or(GROUND_TILE);
    let ground_tint = query_value("gtint").and_then(|v| v.parse().ok()).unwrap_or(GROUND_TINT);
    let ground_nearest = query_value("gfilter").as_deref() == Some("nearest");
    let ambient_scale = query_value("gamb").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let sun_scale = query_value("gsun").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let auto_band = query_value("band").as_deref() == Some("auto");
    let rock_tint = query_value("rock").and_then(|v| v.parse().ok());
    Some(Request { tick, pack, band, auto_band, rock_tint, lane, fog_player, ground_tile, ground_tint, ground_nearest, ambient_scale, sun_scale })
}

fn replay_at(pack: Pack, tick: u32) -> EngineWorld {
    match pack {
        Pack::Duel => duel_replay_at(tick),
        Pack::Moba => replay_with_rules(MOBA_IMAGE, MOBA_RULES, MOBA_REPLAY, tick),
        Pack::Bota => replay_with_rules(BOTA_IMAGE, BOTA_RULES, BOTA_REPLAY, tick),
    }
}

fn replay_with_rules(image: &[u8], rules: &str, replay: &str, tick: u32) -> EngineWorld {
    let recording = Recording::parse(replay).expect("replay parses");
    let mut world = load_native(image, rules, recording.header.max_units).expect("image loads");
    let mut inputs: BTreeMap<u32, Vec<Vec<String>>> = BTreeMap::new();
    for command in &recording.commands {
        let code = command.tokens.first().map(String::as_str).unwrap_or("");
        if INPUT_CODES.contains(&code) {
            inputs.entry(command.tick).or_default().push(command.tokens.clone());
        }
    }
    let mut rules = MobaRules::default();
    while world.tick_number() < tick {
        let now = world.tick_number();
        for tokens in inputs.get(&now).into_iter().flatten() {
            apply_replay_command(&mut world, tokens).expect("moba command applies");
        }
        Engine::tick(&mut world, &[]).expect("moba tick");
        rules.on_tick(&mut world);
    }
    world
}

fn duel_replay_at(tick: u32) -> EngineWorld {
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

fn catalog_model(world: &EngineWorld, unit: usize) -> String {
    usize::try_from(world.type_of[unit]).ok().and_then(|kind| world.cat.units.get(kind)).map(|def| world.cat.name(def.model).to_string()).unwrap_or_default()
}

fn units_of(pack: Pack, world: &EngineWorld, fog_player: Option<u8>) -> Vec<(capture::Unit, String)> {
    (0..world.n)
        .filter(|&i| world.alive[i] != 0 && fog_player.is_none_or(|p| world.visible(p, i, &|_, _| false)))
        .map(|i| {
            let unit = capture::Unit { id: i, x: f64::from(world.pos_x[i]) / f64::from(fixed::ONE), z: f64::from(world.pos_y[i]) / f64::from(fixed::ONE) };
            let model = match pack {
                Pack::Duel => model_name(&kind_name(world, i)).to_string(),
                Pack::Moba | Pack::Bota => catalog_model(world, i),
            };
            (unit, model)
        })
        .collect()
}

fn model_name(kind: &str) -> &'static str {
    MODEL_FOR_KIND.iter().find(|(name, _)| *name == kind).map(|(_, model)| *model).unwrap_or("character-archer")
}

#[derive(Resource)]
struct Frame {
    request: Request,
    map: [f32; 2],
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
    model: String,
    base: Vec3,
    fitted: bool,
    attached: bool,
}

#[derive(Resource)]
struct Models(HashMap<String, Handle<GlbScene>>);

fn sizes(pack: Pack) -> HashMap<String, f32> {
    let source = match pack {
        Pack::Duel => PROP_SIZES,
        Pack::Moba => MOBA_PROP_SIZES,
        Pack::Bota => BOTA_PROP_SIZES,
    };
    let value: serde_json::Value = serde_json::from_str(source).expect("prop sizes");
    value.as_object().expect("prop sizes object").iter().map(|(name, size)| (name.clone(), size.as_f64().unwrap_or(0.0) as f32)).collect()
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, asset_server: Res<AssetServer>, frame: Res<Frame>, names: Res<ModelNames>, field: Option<Res<terrain::GroundField>>) {
    let layers: [Handle<Image>; 4] = ["rts/textures/grass.jpg", "rts/textures/grass_b_256.jpg", "rts/textures/lane_earth_256.jpg", "rts/textures/rock024_color.jpg"].map(|path| asset_server.load(path));
    commands.insert_resource(GroundLayers(layers));
    let disp: [Handle<Image>; 4] = ["rts/textures/grass_disp.jpg", "rts/textures/grass_b_256_disp.jpg", "rts/textures/lane_disp.jpg", "rts/textures/rock024_disp.jpg"].map(|path| asset_server.load(path));
    commands.insert_resource(GroundDisplacement(disp));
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
    let (ground_mesh, ground_transform) = match field.as_deref() {
        Some(field) => (meshes.add(terrain::mesh(&field.0)), Transform::default()),
        None => (meshes.add(Plane3d::default().mesh().size(frame.map[0], frame.map[1])), Transform::from_xyz(frame.map[0] * 0.5, 0.0, frame.map[1] * 0.5)),
    };
    commands.spawn((Mesh3d(ground_mesh), MeshMaterial3d(ground_material), ground_transform));
    if frame.request.pack != Pack::Duel {
        let skirt_material = materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
        commands.insert_resource(SkirtMaterial(skirt_material.clone()));
        commands.spawn((
            Mesh3d(meshes.add(Plane3d::default().mesh().size(frame.map[0] * SKIRT_SCALE, frame.map[1] * SKIRT_SCALE))),
            MeshMaterial3d(skirt_material),
            Transform::from_xyz(frame.map[0] * 0.5, -0.02, frame.map[1] * 0.5),
        ));
    }
    let mut handles = HashMap::new();
    for model in &names.0 {
        handles.insert(model.clone(), asset_server.load::<GlbScene>(format!("rts/models/{model}.glb")));
    }
    commands.insert_resource(Models(handles));
}

fn spawn_units(mut commands: Commands, frame: Res<Frame>, field: Option<Res<terrain::GroundField>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    let world = replay_at(frame.request.pack, frame.request.tick);
    for (unit, model) in units_of(frame.request.pack, &world, frame.request.fog_player) {
        if frame.request.lane.is_some_and(|lane| (unit.z - lane).abs() > capture::LANE_REACH) {
            continue;
        }
        let height = field.as_deref().map_or(0.0, |f| f.0.at(unit.x as f32, unit.z as f32));
        commands.spawn((
            Transform::from_xyz(unit.x as f32, height, unit.z as f32),
            Visibility::default(),
            RtsUnit { model, base: Vec3::new(unit.x as f32, height, unit.z as f32), fitted: false, attached: false },
        ));
    }
}

fn fit_models(
    mut units: Query<(&mut RtsUnit, &mut Transform, &Children)>,
    children: Query<&Children>,
    meshes: Query<(&Aabb, &GlobalTransform)>,
    table: Res<SizeTable>,
) {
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
        let size = table.0.get(&unit.model).copied().unwrap_or(MODEL_FALLBACK_SIZE);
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
        let (boxes, missing) = unit_boxes(&units, &cameras, &meshes);
        let state = format!("{{\"tick\":{},\"sim_ticks\":{},\"hash\":\"{:016x}\",\"control\":\"{:016x}\",\"alive\":{},\"all_units\":{},\"in_lane\":{},\"distance\":{},\"units\":{},\"boxes\":[{}],\"missing\":[{}]}}", frame.request.tick, frame.sim_ticks, frame.hash, frame.control, frame.alive, frame.all_units, expected, frame.fit.distance, expected, boxes, missing);
        let _ = js_sys::Reflect::set(&window, &"__rtsState".into(), &state.into());
    }
}

fn unit_boxes(units: &Query<(Entity, &RtsUnit)>, cameras: &Query<(&Camera, &GlobalTransform), With<Camera3d>>, meshes: &Query<(&Aabb, &GlobalTransform, &ChildOf), With<Mesh3d>>) -> (String, String) {
    let Some((camera, camera_transform)) = cameras.iter().next() else {
        return (String::new(), String::new());
    };
    let mut parts = Vec::new();
    let mut missing = Vec::new();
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
            let view = camera_transform.affine().inverse().transform_point3(unit.base);
            missing.push(format!("{{\"model\":\"{}\",\"x\":{},\"z\":{},\"behind_camera\":{}}}", unit.model, unit.base.x, unit.base.z, view.z > 0.0));
            continue;
        }
        let (lo, hi) = corners.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        parts.push(format!("{{\"model\":\"{}\",\"box\":[{},{},{},{}]}}", unit.model, lo.x, lo.y, hi.x, hi.y));
    }
    (parts.join(","), missing.join(","))
}

fn attach_models(mut commands: Commands, scenes: Res<Assets<GlbScene>>, models: Res<Models>, asset_server: Res<AssetServer>, mut materials: ResMut<Assets<StandardMaterial>>, mut units: Query<(Entity, &mut RtsUnit)>) {
    for (entity, mut unit) in &mut units {
        if unit.attached {
            continue;
        }
        let Some(scene) = scenes.get(&models.0[&unit.model]) else {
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
struct GroundDisplacement([Handle<Image>; 4]);

#[derive(Resource)]
struct GroundMaterial(Handle<StandardMaterial>);

#[derive(Resource)]
struct SkirtMaterial(Handle<StandardMaterial>);

const SKIRT_SCALE: f32 = 5.0;

#[derive(Resource)]
struct GroundControl(ground_splat::ControlMap);

#[derive(Resource, Default)]
struct GroundBaked(bool);

const GROUND_RES: usize = 16;
const GROUND_UV_PER_CELL: f64 = 0.25;
const MOBA_LAYER_TINTS: [[f64; 3]; 4] = [[0.5, 0.5, 0.5], [1.92, 1.36, 1.35], [1.0, 1.0, 1.0], [0.7, 0.7, 0.7]];

fn mean_rgb(rgba: &[u8]) -> [f32; 3] {
    let texels = (rgba.len() / 4).max(1) as f64;
    let mut sum = [0f64; 3];
    for pixel in rgba.chunks_exact(4) {
        for (c, total) in sum.iter_mut().enumerate() {
            *total += f64::from(pixel[c]);
        }
    }
    std::array::from_fn(|c| (sum[c] / texels / 255.0) as f32)
}

fn bake_ground(
    mut baked_flag: ResMut<GroundBaked>,
    layers: Res<GroundLayers>,
    disp: Res<GroundDisplacement>,
    control: Res<GroundControl>,
    frame: Res<Frame>,
    ground: Res<GroundMaterial>,
    skirt: Option<Res<SkirtMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if baked_flag.0 { return; }
    let (baked, size) = {
        let mut sources: Vec<(&[u8], usize, usize)> = Vec::with_capacity(4);
        for handle in layers.0.iter().chain(disp.0.iter()) {
            let Some(image) = images.get(handle) else { return };
            let Some(bytes) = image.data.as_deref() else { return };
            let size = image.texture_descriptor.size;
            let (w, h) = (size.width as usize, size.height as usize);
            assert_eq!(bytes.len(), w * h * 4, "ground layer is RGBA8");
            sources.push((bytes, w, h));
        }
        let four: [ground_splat::Layer; 4] = std::array::from_fn(|k| sources[k]);
        let disps: [ground_splat::Layer; 4] = std::array::from_fn(|k| sources[4 + k]);
        let disps_opt = (frame.request.pack != Pack::Duel).then_some(disps);
        let mut tints = match frame.request.pack {
            Pack::Duel => ground_splat::LAYER_TINTS,
            Pack::Moba | Pack::Bota => MOBA_LAYER_TINTS,
        };
        if let Some(rock) = frame.request.rock_tint {
            tints[3] = [rock; 3];
        }
        let baked = ground_splat::bake(&control.0, four, disps_opt, tints, GROUND_RES, GROUND_UV_PER_CELL, (frame.map[0] as f64, frame.map[1] as f64));
        (baked, (frame.map[0] as u32 * GROUND_RES as u32, frame.map[1] as u32 * GROUND_RES as u32))
    };
    let skirt_mean = mean_rgb(&baked);
    let (mipped, levels) = ground_splat::mip_chain(&baked, size.0 as usize, size.1 as usize);
    let mut image = Image::new(Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 }, TextureDimension::D2, mipped, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { mipmap_filter: ImageFilterMode::Linear, ..ImageSamplerDescriptor::linear() });
    let texture = images.add(image);
    if let Some(mut material) = materials.get_mut(&ground.0) { material.base_color_texture = Some(texture); }
    if let Some(skirt) = skirt {
        if let Some(mut material) = materials.get_mut(&skirt.0) { material.base_color = Color::srgb(skirt_mean[0], skirt_mean[1], skirt_mean[2]); }
    }
    baked_flag.0 = true;
}

pub fn add(app: &mut App, request: Request) {
    app.insert_resource(ClearColor(Color::srgb(SKY.0, SKY.1, SKY.2)));
    app.insert_resource(GlobalAmbientLight { color: Color::srgb(AMBIENT_TINT.0, AMBIENT_TINT.1, AMBIENT_TINT.2), brightness: AMBIENT_BRIGHTNESS * request.ambient_scale, ..default() });
    let world = replay_at(request.pack, request.tick);
    if request.pack != Pack::Duel {
        app.insert_resource(terrain::GroundField::from_grid(&world.grid));
    }
    let units: Vec<capture::Unit> = units_of(request.pack, &world, None).into_iter().map(|(unit, _)| unit).collect();
    let band = if request.auto_band { densest_band(&units) } else { request.band };
    let fit_units = match band {
        Some(band) => band_units(&units, band),
        None => capture::lane_units(&units, request.lane),
    };
    let fit = capture::capture_fit(&fit_units).expect("capture fit");
    let map = match request.pack {
        Pack::Duel => [MAP_WIDTH, MAP_DEPTH],
        Pack::Moba | Pack::Bota => [world.grid.w as f32, world.grid.h as f32],
    };
    let names: Vec<String> = match request.pack {
        Pack::Duel => MODEL_FOR_KIND.iter().map(|(_, model)| model.to_string()).collect(),
        Pack::Moba | Pack::Bota => {
            let mut names: Vec<String> = units_of(request.pack, &world, None).into_iter().map(|(_, model)| model).collect();
            names.sort();
            names.dedup();
            names
        }
    };
    app.insert_resource(ModelNames(names));
    app.insert_resource(SizeTable(sizes(request.pack)));
    let hash = world.state_hash();
    let sim_ticks = world.tick_number();
    let alive = (0..world.n).filter(|&i| world.alive[i] != 0).count();
    let all_units = units_of(request.pack, &world, None).len();
    let control = ground_splat::control_map(&world.grid);
    let control_sum = control.checksum();
    app.insert_resource(GroundControl(control));
    app.insert_resource(GroundBaked::default());
    app.insert_resource(Frame {
        control: control_sum, request, map, fit, frames: 0, reported: false, sim_ticks, hash, alive, all_units })
        .add_systems(Startup, setup)
        .add_systems(Update, (spawn_units, attach_models, fit_models, report_ready).chain())
        .add_systems(Update, bake_ground);
}
