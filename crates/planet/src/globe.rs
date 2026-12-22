use crate::height::{CarveConfig, HashVersion, MAX_TERRAIN_CARVES, Planet, PlanetConfig};
use crate::planet_lod::lattice::Lattice;
use crate::planet_lod::near_field::{NearField, NearFieldOptions};
use crate::planet_lod::quadtree::{FarDetail, QuadtreeConfig};
use crate::planet_lod::stream::PlanetLodPlugin;
use crate::planet_material::terrain::TerrainFrame;
use crate::planet_sky::light::{DIRECTIONAL_ONLY_CLUSTERS, FILL_FROM, Fill, Quality, Sun};
use crate::planet_sky::sky::{SkyCamera, SkySun};
use crate::planet_sky::tonemap::reference_view;
use crate::planet_veg::gpu::draw::{FrozenAnimation, VegCamera, VegEnvironment};
use crate::planet_veg::stream::{VegMask, VegSource, VegStreamPlugin};
use crate::planet_water::surface::WaterPlugin;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(feature = "physics")]
mod physics;
#[cfg(feature = "physics")]
pub use physics::*;

#[derive(Resource, Clone, Debug)]
pub struct GlobeWorld {
    pub name: String,
    pub center: Vec3,
    pub radius: f32,
    pub sea_level: f32,
    pub amplitude: f32,
    pub seed: u64,
    pub max_level: u8,
    pub gravity: f32,
    pub body_altitude: f32,
    pub drop_height: f32,
    pub bodies: Vec<(f32, f32)>,
    pub hpf_tex_res: usize,
    pub hash_version: HashVersion,
    pub quality: Quality,
    pub relief_scale: Option<f64>,
    pub anchor_dir: [f64; 3],
    pub carves: Vec<CarveConfig>,
    pub veg_mask: Option<VegMask>,
    pub grows_inland: bool,
    pub detail_within_m: Option<f64>,
    pub planet: Arc<Planet>,
}

const DEFAULT_SEED: u64 = 1337;
const DEFAULT_RADIUS: f32 = 63_600.0;
const DEFAULT_HPF_TEX_RES: usize = 128;
const DEFAULT_MAX_LEVEL: u8 = 13;
const MAX_LEVEL_LIMIT: u64 = 24;
const DEFAULT_ANCHOR_DIR: [f64; 3] = [-0.641, 0.2558, 0.7237];
const CAMERA_VIEWPORT_HEIGHT_PX: f64 = 720.0;
const CAMERA_FOV_Y_RAD: f64 = std::f64::consts::FRAC_PI_4;
const CAMERA_FAR_RADII: f32 = 4.0;

impl Default for GlobeWorld {
    fn default() -> Self {
        Self {
            name: "globe".into(),
            center: Vec3::ZERO,
            radius: DEFAULT_RADIUS,
            sea_level: 0.0,
            amplitude: DEFAULT_RADIUS * 3.0 / 64.0,
            seed: DEFAULT_SEED,
            max_level: DEFAULT_MAX_LEVEL,
            gravity: 9.81,
            body_altitude: 0.5,
            drop_height: 0.0,
            bodies: vec![(0.0, 0.0)],
            hpf_tex_res: DEFAULT_HPF_TEX_RES,
            hash_version: HashVersion::Integer,
            quality: Quality::default(),
            relief_scale: None,
            anchor_dir: DEFAULT_ANCHOR_DIR,
            carves: Vec::new(),
            veg_mask: None,
            grows_inland: true,
            detail_within_m: None,
            planet: Arc::new(Planet::new(&default_planet_config())),
        }
    }
}

impl GlobeWorld {
    pub const RADIUS_M: f32 = DEFAULT_RADIUS;

    pub fn seeded(seed: Option<u64>) -> Self {
        match seed {
            Some(seed) if seed != DEFAULT_SEED => Self { seed, planet: Arc::new(Planet::new(&PlanetConfig { seed: seed as i32, ..default_planet_config() })), ..Default::default() },
            _ => Self::default(),
        }
    }
}

pub fn default_planet_config() -> PlanetConfig {
    PlanetConfig { seed: DEFAULT_SEED as i32, hpf_res: DEFAULT_HPF_TEX_RES, hash: HashVersion::Integer, relief_scale: None, anchor_dir: DEFAULT_ANCHOR_DIR, radius: f64::from(DEFAULT_RADIUS), carves: Vec::new() }
}

fn quality_named(name: &str) -> Option<Quality> {
    match name {
        "low" => Some(Quality::Low),
        "medium" => Some(Quality::Medium),
        "high" => Some(Quality::High),
        "ultra" => Some(Quality::Ultra),
        _ => None,
    }
}

fn vec3_of(value: &Value) -> Option<[f64; 3]> {
    let array = value.as_array()?;
    Some([array.first()?.as_f64()?, array.get(1)?.as_f64()?, array.get(2)?.as_f64()?])
}

fn carve_of(value: &Value) -> Option<CarveConfig> {
    if let Some(dir) = value.get("dir").and_then(vec3_of) {
        let inner_m = value.get("innerM")?.as_f64()?;
        let outer_m = value.get("outerM")?.as_f64()?;
        let length = dir.iter().map(|component| component * component).sum::<f64>().sqrt();
        return (length > 0.0 && inner_m >= 0.0 && outer_m > inner_m).then_some(CarveConfig::Parsed { dir, inner_m, outer_m });
    }
    let centre = value.get("center").and_then(Value::as_array)?;
    let (x, z) = (centre.first()?.as_f64()?, centre.get(1)?.as_f64()?);
    let radius_m = value.get("radius")?.as_f64()?;
    let falloff_m = value.get("falloff")?.as_f64()?;
    (x.is_finite() && z.is_finite() && radius_m >= 0.0 && falloff_m > 0.0).then_some(CarveConfig::Centre { x, z, radius_m, falloff_m })
}

#[derive(Component, Clone, Debug, Default)]
pub struct GlobeOrientation {
    pub up: Vec3,
    pub heading: Vec3,
}

#[derive(Component, Clone, Debug, Default)]
pub struct GlobeBody {
    pub latitude: f32,
    pub longitude: f32,
    pub altitude: f32,
    pub speed: f32,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct GlobeFocus(pub Vec3);

#[derive(Resource, Clone, Debug, Default)]
pub struct GlobeSummary {
    pub chunks: usize,
    pub bodies: usize,
    pub vertices: usize,
    pub min_elevation: f32,
    pub max_elevation: f32,
    pub seed: u64,
    pub radius: f32,
    pub altitude: f32,
    pub body_radius: f32,
    pub gravity_at_body: Vec3,
    pub focus: Vec3,
}

impl GlobeWorld {
    fn planet_config(&self) -> PlanetConfig {
        PlanetConfig { seed: self.seed as i32, hpf_res: self.hpf_tex_res, hash: self.hash_version, relief_scale: self.relief_scale, anchor_dir: self.anchor_dir, radius: f64::from(self.radius), carves: self.carves.clone() }
    }

    pub fn from_value(value: Option<&Value>) -> Self {
        let mut globe = Self::default();
        if let Some(value) = value {
            globe.from_json(value);
        }
        globe
    }

    pub fn from_json(&mut self, value: &Value) {
        let Some(object) = value.as_object() else { return; };
        let before = self.planet_config();
        if let Some(name) = object.get("name").and_then(Value::as_str) { self.name = name.into(); }
        if object.contains_key("center") { self.center = json_vec3(object.get("center")); }
        for (field, target) in [("radius", &mut self.radius), ("seaLevel", &mut self.sea_level), ("amplitude", &mut self.amplitude), ("gravity", &mut self.gravity), ("bodyAltitude", &mut self.body_altitude), ("dropHeight", &mut self.drop_height)] {
            if let Some(value) = object.get(field).and_then(Value::as_f64) { *target = value as f32; }
        }
        if let Some(value) = object.get("seed").and_then(Value::as_u64) { self.seed = value; }
        if let Some(value) = object.get("maxLevel").and_then(Value::as_u64) { self.max_level = value.clamp(1, MAX_LEVEL_LIMIT) as u8; }
        if let Some(bodies) = object.get("bodies").and_then(Value::as_array) {
            self.bodies = bodies.iter().map(|body| {
                (number(body.get("latitude"), 0.0), self.wrap_lon(number(body.get("longitude"), 0.0)))
            }).collect();
        }
        self.radius = self.radius.max(1.0);
        if let Some(res) = object.get("hpfTexRes").and_then(Value::as_f64) {
            self.hpf_tex_res = (res as usize).max(2);
        }
        if let Some(hash) = object.get("hashVersion").and_then(Value::as_f64) {
            if hash == 1.0 {
                self.hash_version = HashVersion::Float;
            } else if hash == 2.0 {
                self.hash_version = HashVersion::Integer;
            } else {
                eprintln!("globe: hashVersion {hash} is not 1 or 2, keeping the current one");
            }
        }
        if let Some(name) = object.get("quality").and_then(Value::as_str) {
            match quality_named(name) {
                Some(quality) => self.quality = quality,
                None => eprintln!("globe: quality {name} is not low, medium, high or ultra, keeping the current one"),
            }
        }
        if let Some(scale) = object.get("reliefScale").and_then(Value::as_f64) {
            self.relief_scale = Some(scale);
        }
        let anchor: Option<Vec<f64>> = object.get("anchorDir").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect());
        if let Some(v) = anchor.filter(|v| v.len() == 3) {
            self.anchor_dir = [v[0], v[1], v[2]];
        }
        if let Some(carves) = object.get("carves").and_then(Value::as_array) {
            self.carves = carves
                .iter()
                .filter_map(|value| {
                    let carve = carve_of(value);
                    if carve.is_none() {
                        eprintln!("globe: dropping a carve that needs dir, innerM and outerM, with innerM >= 0 and outerM > innerM: {value}");
                    }
                    carve
                })
                .collect();
            if self.carves.len() > MAX_TERRAIN_CARVES {
                eprintln!("globe: {} carves given, only the first {MAX_TERRAIN_CARVES} are used", self.carves.len());
                self.carves.truncate(MAX_TERRAIN_CARVES);
            }
        }
        if self.planet_config() != before {
            self.planet = Arc::new(Planet::new(&self.planet_config()));
        }
    }

    pub fn lat_lon_to_unit(&self, latitude: f32, longitude: f32) -> Vec3 {
        let (lat, lon) = (latitude.to_radians(), longitude.to_radians());
        Vec3::new(lat.cos() * lon.sin(), lat.sin(), lat.cos() * lon.cos())
    }

    pub fn unit_to_lat_lon(&self, direction: Vec3) -> (f32, f32) {
        let unit = direction.normalize_or_zero();
        (unit.y.asin().to_degrees(), unit.x.atan2(unit.z).to_degrees())
    }

    pub fn wrap_lon(&self, longitude: f32) -> f32 {
        ((longitude + 180.0) % 360.0 + 360.0) % 360.0 - 180.0
    }

    pub fn elevation(&self, latitude: f32, longitude: f32) -> f32 {
        let (lat, lon) = (f64::from(latitude).to_radians(), f64::from(longitude).to_radians());
        let unit = [lat.cos() * lon.sin(), lat.sin(), lat.cos() * lon.cos()];
        self.planet.height(unit, f64::from(self.radius)) as f32
    }

    pub fn surface_position(&self, latitude: f32, longitude: f32, altitude: f32) -> Vec3 {
        let unit = self.lat_lon_to_unit(latitude, longitude);
        self.center + unit * (self.radius + self.elevation(latitude, longitude) + altitude)
    }

    pub fn gravity_vector(&self, position: Vec3) -> Vec3 {
        let toward = self.center - position;
        if toward.length_squared() < 1e-6 { return Vec3::ZERO; }
        toward.normalize() * self.gravity
    }

    pub fn orientation(&self, latitude: f32, longitude: f32, heading: f32) -> Quat {
        let (lat, lon) = (latitude.to_radians(), longitude.to_radians());
        let up = self.lat_lon_to_unit(latitude, longitude);
        let east = Vec3::new(lon.cos(), 0.0, -lon.sin());
        let north = Vec3::new(-lat.sin() * lon.sin(), lat.cos(), -lat.sin() * lon.cos());
        let forward = north * heading.to_radians().cos() + east * heading.to_radians().sin();
        let back = -forward;
        let right = up.cross(back);
        Quat::from_mat3(&Mat3::from_cols(right, up, back)).normalize()
    }

    pub fn lod_plugin(&self) -> PlanetLodPlugin {
        PlanetLodPlugin { planet: self.planet.clone(), config: self.quadtree_config(), centre: self.center.as_dvec3(), seed: self.seed as i32 }
    }

    pub fn veg_stream_plugin(&self) -> VegStreamPlugin {
        let source = VegSource { planet: self.planet.clone(), seed: self.seed as u32, radius: f64::from(self.radius), hash: self.hash_version, mask: self.veg_mask };
        VegStreamPlugin { source, centre: self.center.as_dvec3(), anchor_dir: self.anchor_dir }
    }

    pub fn water_plugin(&self) -> WaterPlugin {
        WaterPlugin { planet: self.planet.clone(), config: self.quadtree_config(), centre: self.center.as_dvec3() }
    }

    pub fn terrain_frame(&self) -> TerrainFrame {
        let radius = f64::from(self.radius);
        TerrainFrame { centre: self.center.as_dvec3(), radius, relief_scale: self.planet.relief(radius) }
    }

    pub fn quadtree_config(&self) -> QuadtreeConfig {
        let radius = f64::from(self.radius);
        let reference = QuadtreeConfig::reference(radius, CAMERA_VIEWPORT_HEIGHT_PX, CAMERA_FOV_Y_RAD);
        let collider = Lattice::default();
        let field = NearField::new(NearFieldOptions { spacing_m: Some(collider.spacing), extent_m: Some(collider.extent), ..Default::default() }).expect("the collider lattice names a positive spacing and extent");
        let spawn = self.lat_lon_to_unit(0.0, 0.0).as_dvec3();
        let ground = f64::from(self.elevation(0.0, 0.0));
        let far_detail = self.detail_within_m.map(FarDetail::beyond);
        QuadtreeConfig { max_level: self.max_level, far_detail, ..reference }.with_near_field(field, spawn * (radius + ground + f64::from(self.body_altitude)), ground)
    }

    pub fn report(&self, summary: &GlobeSummary) -> Value {
        json!({
            "name": self.name, "center": vec_json(self.center), "radius": self.radius,
            "seaLevel": self.sea_level, "amplitude": self.amplitude, "seed": self.seed,
            "maxLevel": self.max_level, "gravity": self.gravity,
            "bodyAltitude": self.body_altitude, "dropHeight": self.drop_height,
            "chunks": summary.chunks, "bodies": summary.bodies, "vertices": summary.vertices,
            "minElevation": summary.min_elevation, "maxElevation": summary.max_elevation, "altitude": summary.altitude, "bodyRadius": summary.body_radius, "gravityAtBody": vec_json(summary.gravity_at_body), "focus": vec_json(summary.focus),
            "native": ["Mesh", "StandardMaterial", "Collider::heightfield", "RigidBody", "Transform", "GlobalTransform", "Time", "Component", "Resource", "FixedUpdate"]
        })
    }
}

pub fn vec_json(value: Vec3) -> Value { json!({ "x": value.x, "y": value.y, "z": value.z }) }
pub fn quat_json(value: Quat) -> Value { json!({ "x": value.x, "y": value.y, "z": value.z, "w": value.w }) }
pub fn json_vec3(value: Option<&Value>) -> Vec3 {
    let Some(value) = value else { return Vec3::ZERO };
    if let Some(array) = value.as_array().filter(|array| array.len() >= 3) {
        return Vec3::from_array([0, 1, 2].map(|axis| array[axis].as_f64().unwrap_or(0.0) as f32));
    }
    if let Some(object) = value.as_object() {
        return Vec3::from_array(["x", "y", "z"].map(|axis| number(object.get(axis), 0.0)));
    }
    value.as_f64().map_or(Vec3::ZERO, |along| Vec3::Y * along as f32)
}
pub fn number(value: Option<&Value>, fallback: f32) -> f32 { value.and_then(Value::as_f64).map(|v| v as f32).unwrap_or(fallback) }

const TEXTURES_SUBDIR: &str = "assets/planet/textures";
#[cfg(not(target_arch = "wasm32"))]
const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn first_with_textures(roots: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    roots.into_iter().map(|root| root.join(TEXTURES_SUBDIR)).find(|dir| dir.is_dir())
}

#[cfg(target_arch = "wasm32")]
pub fn texture_dir() -> Option<PathBuf> {
    Some(PathBuf::from(TEXTURES_SUBDIR))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn texture_dir() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok();
    let beside_build_tree = executable.iter().flat_map(|path| path.ancestors().skip(2).take(2).map(PathBuf::from));
    first_with_textures(std::iter::once(PathBuf::from(REPOSITORY)).chain(beside_build_tree).chain(std::iter::once(PathBuf::from("."))))
}

pub fn align_lights_with_focus(
    globe: Res<GlobeWorld>,
    focus: Res<GlobeFocus>,
    mut toward_sun: ResMut<SkySun>,
    mut sun: Query<&mut Transform, (With<Sun>, Without<Fill>)>,
    mut fill: Query<&mut Transform, (With<Fill>, Without<Sun>)>,
) {
    let up = (focus.0 - globe.center).normalize_or(Vec3::Y);
    let local = Quat::from_rotation_arc(Vec3::Y, up);
    toward_sun.0 = local * toward_sun.0;
    for mut transform in &mut sun {
        transform.rotation = local * transform.rotation;
    }
    for mut transform in &mut fill {
        *transform = Transform::from_rotation(local) * Transform::IDENTITY.looking_to(-FILL_FROM, Vec3::Y);
    }
}

pub fn equip_camera(mut commands: Commands, quality: Res<Quality>, cameras: Query<Entity, Added<Camera3d>>) {
    for camera in &cameras {
        commands.entity(camera).insert((SkyCamera, VegCamera, reference_view(*quality), DIRECTIONAL_ONLY_CLUSTERS));
    }
}

pub fn light_vegetation(
    time: Res<Time>,
    frozen: Option<Res<FrozenAnimation>>,
    quality: Res<Quality>,
    toward_sun: Res<SkySun>,
    ambient: Res<GlobalAmbientLight>,
    sun: Query<&DirectionalLight, With<Sun>>,
    mut environment: ResMut<VegEnvironment>,
) {
    let sun_irradiance = sun.single().map_or(Vec3::ZERO, |light| light.color.to_linear().to_vec3() * light.illuminance);
    let ambient_mul = ambient.color.to_linear().to_vec3() * ambient.brightness * std::f32::consts::PI;
    let lit = VegEnvironment { sun_direction: toward_sun.0.normalize_or(Vec3::Y), sun_irradiance, ambient_mul, exposure: quality.exposure(), time_s: if frozen.is_some() { 0.0 } else { time.elapsed_secs() }, ..*environment };
    environment.set_if_neq(lit);
}

const FRAMING_HEIGHT_M: f32 = 10.0;
const FRAMING_BACK_M: f32 = 14.0;
const FRAMING_DIP: f32 = 0.1;

pub fn frame_globe_camera(globe: Res<GlobeWorld>, focus: Res<GlobeFocus>, mut cameras: Query<(&mut Transform, &mut Projection, &mut Tonemapping), With<Camera3d>>) {
    let up = (focus.0 - globe.center).normalize_or_zero();
    let back = up.any_orthogonal_vector();
    let altitude = (focus.0 - globe.center).length().max(globe.radius);
    let eye = globe.center + up * (altitude + FRAMING_HEIGHT_M) + back * FRAMING_BACK_M;
    let gaze = -back - up * FRAMING_DIP;
    for (mut transform, mut projection, mut tonemapping) in &mut cameras {
        *tonemapping = Tonemapping::None;
        *transform = Transform::from_translation(eye).looking_to(gaze, up);
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.far = globe.radius * CAMERA_FAR_RADII;
        }
    }
}

pub fn dispatch(globe: &mut GlobeWorld, summary: &GlobeSummary, op: &str, payload: &Map<String, Value>) -> Value {
    match op {
        "configure" => {
            globe.from_json(&Value::Object(payload.clone()));
            json!({ "ok": true, "name": globe.name, "radius": globe.radius, "seed": globe.seed })
        }
        "info" => globe.report(&GlobeSummary::default()),
        "toCartesian" => {
            let lat = number(payload.get("latitude").or_else(|| payload.get("lat")), 0.0);
            let lon = globe.wrap_lon(number(payload.get("longitude").or_else(|| payload.get("lon")), 0.0));
            let altitude = number(payload.get("altitude"), 0.0);
            let position = globe.surface_position(lat, lon, altitude);
            json!({ "x": position.x, "y": position.y, "z": position.z, "latitude": lat, "longitude": lon, "altitude": altitude, "radius": position.distance(globe.center) })
        }
        "toSpherical" => {
            let position = json_vec3(payload.get("position"));
            let offset = position - globe.center;
            let (latitude, longitude) = globe.unit_to_lat_lon(offset);
            let distance = offset.length();
            json!({ "latitude": latitude, "longitude": longitude, "altitude": distance - globe.radius - globe.elevation(latitude, longitude), "radius": distance })
        }
        "elevation" | "terrainHeight" => {
            let lat = number(payload.get("latitude").or_else(|| payload.get("lat")).or_else(|| payload.get("z")), 0.0);
            let lon = number(payload.get("longitude").or_else(|| payload.get("lon")).or_else(|| payload.get("x")), 0.0);
            json!({ "height": globe.elevation(lat, lon), "latitude": lat, "longitude": globe.wrap_lon(lon) })
        }
        "chunks" => json!({ "count": summary.chunks, "vertices": summary.vertices, "minElevation": summary.min_elevation, "maxElevation": summary.max_elevation }),
        "gravity" => {
            let position = json_vec3(payload.get("position"));
            vec_json(globe.gravity_vector(position))
        }
        "orientation" => {
            let lat = number(payload.get("latitude").or_else(|| payload.get("lat")), 0.0);
            let lon = number(payload.get("longitude").or_else(|| payload.get("lon")), 0.0);
            let heading = number(payload.get("heading"), 0.0);
            let q = globe.orientation(lat, lon, heading);
            let mut value = quat_json(q).as_object().cloned().unwrap_or_default();
            value.insert("up".into(), vec_json(globe.lat_lon_to_unit(lat, lon)));
            value.insert("forward".into(), vec_json(q * Vec3::NEG_Z));
            Value::Object(value)
        }
        "navigation" | "navigate" | "wrap" => {
            let from_lat = number(payload.get("fromLatitude").or_else(|| payload.get("fromLat")), 0.0);
            let from_lon = number(payload.get("fromLongitude").or_else(|| payload.get("fromLon")), 0.0);
            let to_lat = number(payload.get("toLatitude").or_else(|| payload.get("toLat")), 0.0);
            let to_lon = globe.wrap_lon(number(payload.get("toLongitude").or_else(|| payload.get("toLon")), 0.0));
            let a = globe.lat_lon_to_unit(from_lat, from_lon);
            let b = globe.lat_lon_to_unit(to_lat, to_lon);
            let angle = a.dot(b).clamp(-1.0, 1.0).acos();
            let direction = (b - a * a.dot(b)).normalize_or_zero();
            json!({ "from": [from_lat, globe.wrap_lon(from_lon)], "to": [to_lat, to_lon], "distance": angle * globe.radius, "angle": angle.to_degrees(), "direction": vec_json(direction), "wrapped": to_lon })
        }
        _ => Value::Null,
    }
}

pub fn provenance() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("globeConfigure", "Bevy ECS GlobeWorld resource"),
        ("globeInfo", "Bevy ECS GlobeWorld/GlobeSummary"),
        ("globeToCartesian", "Bevy math Vec3/Quat spherical conversion"),
        ("globeToSpherical", "Bevy math Vec3 spherical conversion"),
        ("globeElevation", "Bevy ECS planet height from the spoint height spec"),
        ("globeChunks", "Bevy ECS PlanetLodStats from the async quadtree patch streamer"),
        ("globeGravity", "Bevy ECS radial gravity system"),
        ("globeOrientation", "Bevy math Quat/Transform"),
        ("globeNavigation", "Bevy math Vec3 great-circle wraparound"),
    ])
}

#[cfg(all(test, feature = "living"))]
mod tests {
    use super::physics::{CENSUS_FREEZE_S, census_frame, census_freeze, over_moved_sand};
    use avian3d::prelude::{Collider, Position};
    use bevy::math::DVec3;
    use bevy::time::TimeUpdateStrategy;
    const BAKED_HEIGHT_TOLERANCE_M: f64 = 1e-9;

    #[test]
    fn a_seeded_globe_is_the_default_globe_with_its_own_seed_and_planet() {
        let default = GlobeWorld::default();
        assert_eq!((GlobeWorld::seeded(None).seed, GlobeWorld::seeded(Some(DEFAULT_SEED)).seed), (default.seed, default.seed));
        let seeded = GlobeWorld::seeded(Some(7));
        assert_eq!((seeded.seed, seeded.radius, seeded.hpf_tex_res), (7, default.radius, default.hpf_tex_res));
        let radius = f64::from(default.radius);
        assert_ne!(seeded.planet.height([0.0, 1.0, 0.0], radius), default.planet.height([0.0, 1.0, 0.0], radius));
        assert_eq!(seeded.lod_plugin().seed, 7);
    }

    use super::*;
    use crate::planet_material::terrain::TerrainMaterialPlugin;
    use crate::planet_scene::RENDER_ASSET_BYTES_PER_FRAME;
    use crate::planet_sky::light::LightPlugin;
    use crate::planet_sky::lut::AtmosphereLutPlugin;
    use crate::planet_sky::sky::{PlanetSkyPlugin, SkyPlanet};
    use crate::planet_sky::tonemap::ToneMapPlugin;
    use bevy::render::render_asset::RenderAssetBytesPerFrame;
    use crate::planet_sky::lut::AtmosphereLuts;

    fn globe() -> GlobeWorld {
        GlobeWorld::default()
    }

    fn spoint_globe(config: Option<&Value>) -> GlobeWorld {
        let mut globe = GlobeWorld { radius: 6360.0, seed: 0x5eed_1234, anchor_dir: [0.0, 1.0, 0.0], ..GlobeWorld::default() };
        if let Some(config) = config {
            globe.from_json(config);
        }
        globe.planet = Arc::new(Planet::new(&globe.planet_config()));
        globe
    }

    #[test]
    fn moved_sand_lowers_the_floor_a_body_settles_on_and_undug_ground_keeps_its_bits() {
        use jayzee_world::sand::Sand;
        let globe = globe();
        let chart = crate::planet_living::chart::Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
        let ground = crate::planet_living::ground::PlanetGround::new(globe.planet.clone(), chart);
        let mut sand = Sand::new();
        let mut dug = 0;
        for index in 0..60 {
            let world = globe.surface_position(index as f32 * 2.3 - 60.0, index as f32 * 5.9 - 170.0, globe.body_altitude);
            let (latitude, longitude) = globe.unit_to_lat_lon((world - globe.center).normalize());
            let undug = globe.elevation(latitude, longitude);
            let before = crate::planet_sand_view::dug_m(&sand, &chart, world.as_dvec3());
            assert_eq!(over_moved_sand(undug, before).to_bits(), undug.to_bits());
            let place = chart.locate(world.as_dvec3()).spot().place;
            sand.dig(&ground, place, 900, 700);
            let depth_m = f64::from(sand.delta_mm(place)) / 1000.0;
            let floor = over_moved_sand(undug, crate::planet_sand_view::dug_m(&sand, &chart, world.as_dvec3()));
            assert!((f64::from(floor - undug) - depth_m).abs() < 0.001, "{floor} against {undug} and {depth_m}");
            dug += usize::from(depth_m < -0.3);
        }
        assert!(dug > 10, "only {dug} holes");
        assert_eq!(over_moved_sand(-0.0, 0.0).to_bits(), (-0.0f32).to_bits());
    }

    #[test]
    fn elevation_is_deterministic_and_bounded() {
        let g = globe();
        for i in 0..50 {
            let lat = -80.0 + i as f32 * 3.1;
            let lon = -170.0 + i as f32 * 6.7;
            assert_eq!(g.elevation(lat, lon).to_bits(), globe().elevation(lat, lon).to_bits());
            assert!(g.elevation(lat, lon) <= g.amplitude);
        }
    }

    #[test]
    fn default_radius_is_the_preset_radius() {
        assert_eq!(globe().radius, 63_600.0);
    }

    #[test]
    fn default_planet_is_the_preset() {
        let globe = globe();
        assert_eq!(globe.seed, 1337);
        assert_eq!(globe.max_level, 13);
        assert_eq!(globe.anchor_dir, [-0.641, 0.2558, 0.7237]);
        assert!((globe.planet.relief(f64::from(globe.radius)) - 0.001).abs() < 1e-12);
    }

    #[test]
    fn relief_scales_linearly_with_the_radius() {
        let g = globe();
        let direction = [0.3, 0.5, -0.8];
        let height = g.planet.height(direction, f64::from(g.radius));
        assert_eq!(g.planet.height(direction, 2.0 * f64::from(g.radius)), 2.0 * height);
    }

    #[test]
    fn surface_along_direction_matches_the_spoint_solve() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../../testdata/parity/spoint-surface.json")).unwrap();
        let globe = spoint_globe(None);
        assert_eq!(fixture["seed"].as_u64(), Some(globe.seed));
        assert_eq!(fixture["radius"].as_str().unwrap().parse::<f32>().unwrap(), globe.radius);
        let worst = fixture["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|point| {
                let latitude: f32 = point["lat"].as_str().unwrap().parse().unwrap();
                let longitude: f32 = point["lon"].as_str().unwrap().parse().unwrap();
                let spoint: f64 = point["r"].as_str().unwrap().parse().unwrap();
                (f64::from(globe.radius) + f64::from(globe.elevation(latitude, longitude)) - spoint).abs()
            })
            .fold(0.0_f64, f64::max);
        let ulp = f32::from_bits(globe.radius.to_bits() + 1) - globe.radius;
        assert!(worst <= f64::from(ulp), "surface radius differs from spoint by up to {worst} m, one f32 ulp at the radius is {ulp} m");
    }

    fn numeric(value: &Value) -> Value {
        match value {
            Value::String(text) => match text.parse::<f64>() {
                Ok(number) => Value::from(number),
                Err(_) => value.clone(),
            },
            Value::Array(items) => Value::Array(items.iter().map(numeric).collect()),
            Value::Object(map) => Value::Object(map.iter().map(|(key, value)| (key.clone(), numeric(value))).collect()),
            _ => value.clone(),
        }
    }

    fn spoint_sampler_fixture() -> Value {
        numeric(&serde_json::from_str::<Value>(include_str!("../../../testdata/parity/spoint-sampler.json")).unwrap())
    }

    fn spoint_case<'a>(fixture: &'a Value, name: &str) -> &'a Value {
        fixture["cases"].as_array().unwrap().iter().find(|case| case["name"] == name).unwrap()
    }

    fn worst_elevation_difference(globe: &GlobeWorld, fixture: &Value, case: &Value) -> f64 {
        fixture["points"]
            .as_array()
            .unwrap()
            .iter()
            .zip(case["heights"].as_array().unwrap())
            .map(|(point, height)| {
                let elevation = globe.elevation(point["lat"].as_f64().unwrap() as f32, point["lon"].as_f64().unwrap() as f32);
                (f64::from(elevation) - height.as_f64().unwrap()).abs()
            })
            .fold(0.0_f64, f64::max)
    }

    #[test]
    fn default_elevation_matches_the_spoint_sampler() {
        let fixture = spoint_sampler_fixture();
        let case = spoint_case(&fixture, "default");
        let globe = spoint_globe(None);
        assert_eq!(globe.seed, fixture["seed"].as_u64().unwrap());
        assert_eq!(f64::from(globe.radius), case["config"]["radius"].as_f64().unwrap());
        let worst = worst_elevation_difference(&globe, &fixture, case);
        let ulp = f32::from_bits(globe.radius.to_bits() + 1) - globe.radius;
        assert!(worst <= f64::from(ulp), "elevation differs from spoint by up to {worst} m, one f32 ulp at the radius is {ulp} m");
    }

    #[test]
    fn carved_elevation_matches_the_spoint_sampler() {
        let fixture = spoint_sampler_fixture();
        let case = spoint_case(&fixture, "carves");
        let globe = spoint_globe(Some(&case["config"]));
        let worst = worst_elevation_difference(&globe, &fixture, case);
        let ulp = f32::from_bits(globe.radius.to_bits() + 1) - globe.radius;
        assert!(worst <= f64::from(ulp), "carved elevation differs from spoint by up to {worst} m, one f32 ulp at the radius is {ulp} m");
    }

    #[test]
    fn hpf_tex_res_elevation_matches_the_spoint_sampler() {
        let fixture = spoint_sampler_fixture();
        let case = spoint_case(&fixture, "hpfTexRes");
        let globe = spoint_globe(Some(&case["config"]));
        assert_eq!(globe.hpf_tex_res as f64, case["config"]["hpfTexRes"].as_f64().unwrap());
        let worst = worst_elevation_difference(&globe, &fixture, case);
        let ulp = f32::from_bits(globe.radius.to_bits() + 1) - globe.radius;
        assert!(worst <= f64::from(ulp), "hpf elevation differs from spoint by up to {worst} m, one f32 ulp at the radius is {ulp} m");
    }

    #[test]
    fn census_clock_steps_one_frame_at_a_time_then_freezes() {
        let mut app = App::new();
        app.add_plugins(bevy::MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(census_frame()));
        app.add_systems(Update, census_freeze);
        app.finish();
        app.cleanup();
        let elapsed: Vec<f64> = (0..900)
            .map(|_| {
                app.update();
                app.world().resource::<Time<Virtual>>().elapsed_secs_f64()
            })
            .collect();
        let frame = 1.0 / 60.0;
        assert!((elapsed[60] - elapsed[0] - 60.0 * frame).abs() < 1e-6, "60 census frames advanced {} s, not 1 s", elapsed[60] - elapsed[0]);
        assert!(elapsed[899] >= CENSUS_FREEZE_S && elapsed[899] <= CENSUS_FREEZE_S + 2.0 * frame, "census froze at {} s", elapsed[899]);
        assert_eq!(elapsed[899], elapsed[800], "the census simulation kept moving after the freeze");
    }

    #[test]
    fn the_quality_key_selects_the_light_preset_and_unknown_names_keep_the_default() {
        for (name, want) in [("low", Quality::Low), ("medium", Quality::Medium), ("high", Quality::High), ("ultra", Quality::Ultra)] {
            assert_eq!(GlobeWorld::from_value(Some(&json!({ "quality": name }))).quality, want, "{name}");
        }
        assert_eq!(GlobeWorld::from_value(Some(&json!({ "quality": "extreme" }))).quality, Quality::Ultra);
        assert_eq!(GlobeWorld::from_value(Some(&json!({}))).quality, Quality::Ultra);
    }

    #[test]
    fn hash_version_one_elevation_matches_the_spoint_sampler() {
        let fixture = spoint_sampler_fixture();
        let case = spoint_case(&fixture, "hashVersion1");
        let globe = spoint_globe(Some(&case["config"]));
        assert_eq!(globe.hash_version, HashVersion::Float);
        let worst = worst_elevation_difference(&globe, &fixture, case);
        let ulp = f32::from_bits(globe.radius.to_bits() + 1) - globe.radius;
        assert!(worst <= f64::from(ulp), "hashVersion 1 elevation differs from spoint by up to {worst} m, one f32 ulp at the radius is {ulp} m");
    }

    #[test]
    fn relief_scale_elevation_matches_the_spoint_sampler() {
        let fixture = spoint_sampler_fixture();
        let case = spoint_case(&fixture, "reliefScale");
        let globe = spoint_globe(Some(&case["config"]));
        assert_eq!(globe.relief_scale, case["config"]["reliefScale"].as_f64());
        let worst = worst_elevation_difference(&globe, &fixture, case);
        let ulp = f32::from_bits(globe.radius.to_bits() + 1) - globe.radius;
        assert!(worst <= f64::from(ulp), "reliefScale elevation differs from spoint by up to {worst} m, one f32 ulp at the radius is {ulp} m");
    }

    #[test]
    fn baked_height_field_matches_the_spoint_loader() {
        let artifact: Value = serde_json::from_str(include_str!("../../../testdata/parity/baked-heightfield.json")).unwrap();
        let points: Value = serde_json::from_str(include_str!("../../../testdata/parity/baked-heightfield-points.json")).unwrap();
        let field = crate::height::baked::BakedHeightField::from_json(&artifact).unwrap();
        let mut worst = 0.0_f64;
        for sample in points["samples"].as_array().unwrap() {
            let (x, z, expected) = (sample[0].as_f64().unwrap(), sample[1].as_f64().unwrap(), sample[2].as_f64().unwrap());
            worst = worst.max((field.height_at_local(x, z) - expected).abs());
        }
        assert!(worst <= BAKED_HEIGHT_TOLERANCE_M, "baked height differs from spoint by up to {worst} m, bound {BAKED_HEIGHT_TOLERANCE_M} m");
    }

    #[test]
    fn tps_game_hf_matches_the_spoint_loader() {
        let bytes = include_bytes!("../../../testdata/parity/tps-game.hf");
        let points: Value = serde_json::from_str(include_str!("../../../testdata/parity/tps-game-hf-points.json")).unwrap();
        let field = crate::height::baked::BakedHeightField::from_hf(bytes).unwrap();
        let mut worst = 0.0_f64;
        for sample in points["samples"].as_array().unwrap() {
            let (x, z, expected) = (sample[0].as_f64().unwrap(), sample[1].as_f64().unwrap(), sample[2].as_f64().unwrap());
            worst = worst.max((field.height_at_local(x, z) - expected).abs());
        }
        assert!(worst <= BAKED_HEIGHT_TOLERANCE_M, "tps-game.hf height differs from spoint by up to {worst} m, bound {BAKED_HEIGHT_TOLERANCE_M} m");
    }

    #[test]
    fn tps_game_hf_refusals_match_the_spoint_codec() {
        let bytes = include_bytes!("../../../testdata/parity/tps-game.hf");
        let points: Value = serde_json::from_str(include_str!("../../../testdata/parity/tps-game-hf-points.json")).unwrap();
        let mut bad_magic = bytes.to_vec();
        bad_magic[0] ^= 0xff;
        let bad = crate::height::baked::BakedHeightField::from_hf(&bad_magic).err().expect("bad magic accepted");
        assert!(bad.starts_with(points["refusals"]["badMagic"].as_str().unwrap()), "bad magic refusal {bad:?}");
        let truncated = crate::height::baked::BakedHeightField::from_hf(&bytes[..bytes.len() - 1]).err().expect("truncated accepted");
        assert!(truncated.starts_with(points["refusals"]["truncated"].as_str().unwrap()), "truncated refusal {truncated:?}");
    }

    #[test]
    fn hf_encode_matches_the_spoint_encoder() {
        let points: Value = serde_json::from_str(include_str!("../../../testdata/parity/spoint-hf-encode.json")).unwrap();
        for case in points["cases"].as_array().unwrap() {
            let header = case["header"].as_str().unwrap().as_bytes();
            let bits = case["bits"].as_u64().unwrap() as u32;
            let floats = |key: &str| -> Vec<f32> { case[key].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect() };
            let q: Vec<u32> = case["q"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
            let bytes = crate::height::baked::encode_hf(header, bits, &floats("sectorMin"), &floats("sectorMax"), &q);
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(hex, case["bytesHex"].as_str().unwrap(), "encode differs from spoint for bits {bits}");
        }
    }

    #[test]
    fn tps_game_hf_reencodes_to_the_shipped_bytes() {
        let bytes = include_bytes!("../../../testdata/parity/tps-game.hf");
        let (_, parts) = crate::height::baked::split_hf(bytes).unwrap();
        let again = crate::height::baked::encode_hf(&parts.header, parts.bits, &parts.sector_min, &parts.sector_max, &parts.q);
        assert!(again.as_slice() == bytes.as_slice(), "re-encoded tps-game.hf differs from the shipped bytes ({} against {})", again.len(), bytes.len());
    }

    #[test]
    fn baked_height_field_refuses_a_truncated_artifact_like_spoint() {
        let short: Value = serde_json::from_str(include_str!("../../../testdata/parity/baked-heightfield-short.json")).unwrap();
        let points: Value = serde_json::from_str(include_str!("../../../testdata/parity/baked-heightfield-points.json")).unwrap();
        let refusal = crate::height::baked::BakedHeightField::from_json(&short).err().expect("truncated artifact accepted");
        let spoint = points["refusalShort"].as_str().unwrap();
        assert!(spoint.ends_with(&refusal), "refusal {refusal:?} is not spoint's {spoint:?}");
    }

    #[test]
    fn carve_centre_elevation_matches_the_spoint_sampler() {
        let fixture = spoint_sampler_fixture();
        let case = spoint_case(&fixture, "carveCentre");
        let globe = spoint_globe(Some(&case["config"]));
        assert_eq!(globe.carves.len(), 2);
        let worst = worst_elevation_difference(&globe, &fixture, case);
        let ulp = f32::from_bits(globe.radius.to_bits() + 1) - globe.radius;
        assert!(worst <= f64::from(ulp), "centre carve elevation differs from spoint by up to {worst} m, one f32 ulp at the radius is {ulp} m");
    }

    #[test]
    fn gravity_points_to_centre() {
        let g = globe();
        let position = g.surface_position(30.0, 45.0, 2.0);
        let pull = g.gravity_vector(position);
        assert!((pull.length() - g.gravity).abs() < 1e-4);
        assert!(pull.normalize().dot((g.center - position).normalize()) > 0.9999);
    }

    #[test]
    fn orientation_is_orthonormal_and_up_matches_normal() {
        let g = globe();
        let q = g.orientation(-20.0, 100.0, 35.0);
        assert!((q.length() - 1.0).abs() < 1e-5);
        let up = q * Vec3::Y;
        assert!(up.dot(g.lat_lon_to_unit(-20.0, 100.0)) > 0.9999);
        assert!((q * Vec3::NEG_Z).dot(up).abs() < 1e-4);
    }

    const BODY_SPOTS: [(f32, f32); 2] = [(55.0, 20.0), (-35.0, 140.0)];
    const DROP_HEIGHT_M: f32 = 3.0;
    const LATTICE_TOLERANCE_M: f64 = 0.25;
    const CHART_TOLERANCE_M: f64 = 0.05;
    const SETTLE_FRAMES: usize = 240;
    const COLLIDER_WAIT: std::time::Duration = std::time::Duration::from_secs(120);
    const FRAME_PAUSE: std::time::Duration = std::time::Duration::from_millis(5);

    fn physics_app(globe: GlobeWorld) -> App {
        let mut app = App::new();
        app.add_plugins((bevy::MinimalPlugins, bevy::transform::TransformPlugin, avian3d::prelude::PhysicsPlugins::default()));
        app.insert_resource(Time::<Fixed>::from_hz(60.0)).insert_resource(TimeUpdateStrategy::ManualDuration(census_frame()));
        app.insert_resource(globe);
        register(&mut app);
        app.finish();
        app.cleanup();
        app
    }

    fn viewer_app(globe: GlobeWorld) -> App {
        let mut app = App::new();
        app.add_plugins((bevy::MinimalPlugins, bevy::transform::TransformPlugin, bevy::asset::AssetPlugin::default(), avian3d::prelude::PhysicsPlugins::default()));
        app.init_asset::<Mesh>().init_asset::<Image>().init_asset::<Shader>();
        app.insert_resource(globe);
        register(&mut app);
        app.add_systems(Update, frame_globe_camera);
        app.finish();
        app.cleanup();
        app
    }

    #[test]
    fn the_viewer_adds_the_terrain_material_and_a_frame_matching_the_planet() {
        let globe = GlobeWorld { radius: 6360.0, center: Vec3::new(1.0, 2.0, 3.0), relief_scale: Some(0.25), ..GlobeWorld::default() };
        let globe = GlobeWorld { planet: Arc::new(Planet::new(&globe.planet_config())), ..globe };
        let app = viewer_app(globe);
        assert!(app.is_plugin_added::<TerrainMaterialPlugin>());
        let frame = app.world().resource::<TerrainFrame>();
        assert_eq!((frame.radius, frame.relief_scale, frame.centre), (6360.0, 0.25, DVec3::new(1.0, 2.0, 3.0)));
    }

    #[test]
    fn the_default_planet_frame_uses_the_radius_proportional_relief() {
        let app = viewer_app(globe());
        let frame = *app.world().resource::<TerrainFrame>();
        assert_eq!((frame.radius, frame.relief_scale, frame.centre), (63_600.0, 0.001, DVec3::ZERO));
    }

    #[test]
    fn the_globe_camera_renders_without_tonemapping() {
        let mut app = viewer_app(globe());
        app.world_mut().spawn((Camera3d::default(), Tonemapping::TonyMcMapface));
        app.update();
        app.update();
        let tonemapping = app.world_mut().query_filtered::<&Tonemapping, With<Camera3d>>().single(app.world()).unwrap();
        assert_eq!(*tonemapping, Tonemapping::None);
    }

    #[test]
    fn the_viewer_adds_each_sky_water_light_and_tone_map_plugin_once() {
        let app = viewer_app(globe());
        assert!(app.is_plugin_added::<WaterPlugin>());
        assert!(app.is_plugin_added::<AtmosphereLutPlugin>());
        assert!(app.is_plugin_added::<PlanetSkyPlugin>());
        assert!(app.is_plugin_added::<LightPlugin>());
        assert!(app.is_plugin_added::<ToneMapPlugin>());
    }

    #[test]
    fn the_viewer_caps_the_render_asset_bytes_uploaded_per_frame_once_the_sky_luts_are_up() {
        let mut app = viewer_app(globe());
        app.update();
        assert!(!app.world().contains_resource::<RenderAssetBytesPerFrame>(), "the cap held back the first uploads");
        app.insert_resource(AtmosphereLuts { transmittance: Handle::default(), scattering: Handle::default() });
        app.update();
        assert_eq!(app.world().resource::<RenderAssetBytesPerFrame>().max_bytes, Some(RENDER_ASSET_BYTES_PER_FRAME));
    }

    #[test]
    fn two_large_images_upload_on_separate_frames_under_the_budget() {
        use bevy::render::render_asset::RenderAssets;
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        use bevy::render::texture::GpuImage;
        let _serial = crate::offscreen::render_lock();
        let mut app = crate::offscreen::headless_app();
        app.insert_resource(RenderAssetBytesPerFrame::new(RENDER_ASSET_BYTES_PER_FRAME));
        app.finish();
        app.cleanup();
        crate::offscreen::pump(&mut app);
        let side = Extent3d { width: 2048, height: 2048, depth_or_array_layers: 1 };
        let image = || Image::new_fill(side, TextureDimension::D2, &[0, 0, 0, 255], TextureFormat::Rgba8Unorm, bevy::asset::RenderAssetUsages::RENDER_WORLD);
        let handles = [image(), image()].map(|image| app.world_mut().resource_mut::<Assets<Image>>().add(image));
        let uploaded = |app: &App| handles.each_ref().map(|handle| app.sub_app(bevy::render::RenderApp).world().resource::<RenderAssets<GpuImage>>().get(handle).is_some());
        let first = (0..8).find_map(|_| {
            crate::offscreen::pump(&mut app);
            Some(uploaded(&app)).filter(|frame| frame.contains(&true))
        });
        crate::offscreen::pump(&mut app);
        assert_eq!((first.map(|frame| frame.iter().filter(|done| **done).count()), uploaded(&app)), (Some(1), [true, true]));
    }

    #[test]
    fn the_sky_planet_is_the_globe_centre_and_radius() {
        let globe = GlobeWorld { radius: 6360.0, center: Vec3::new(1.0, 2.0, 3.0), ..GlobeWorld::default() };
        let app = viewer_app(globe);
        assert_eq!(*app.world().resource::<SkyPlanet>(), SkyPlanet { centre: Vec3::new(1.0, 2.0, 3.0), radius: 6360.0 });
    }

    #[test]
    fn a_new_globe_camera_gets_the_sky_marker_and_the_reference_tone_map() {
        let mut app = viewer_app(globe());
        app.world_mut().spawn((Camera3d::default(), Tonemapping::TonyMcMapface));
        app.update();
        let mut cameras = app.world_mut().query_filtered::<(&Tonemapping, &crate::planet_sky::tonemap::ToneMap), (With<Camera3d>, With<SkyCamera>)>();
        let (tonemapping, tone_map) = cameras.single(app.world()).unwrap();
        assert_eq!(*tonemapping, Tonemapping::None);
        assert_eq!(*tone_map, crate::planet_sky::tonemap::ToneMap::for_quality(Quality::default()));
    }

    #[test]
    fn the_sun_and_the_sky_sun_rise_above_the_local_horizon_of_the_focus() {
        let mut app = viewer_app(globe());
        app.update();
        app.update();
        let up = (app.world().resource::<GlobeFocus>().0 - app.world().resource::<GlobeWorld>().center).normalize();
        let toward_sun = app.world().resource::<SkySun>().0;
        let sun = app.world_mut().query_filtered::<&Transform, With<Sun>>().single(app.world()).unwrap().forward();
        assert!(toward_sun.dot(up) > 0.3, "the sky sun is below the local horizon: {toward_sun:?} against up {up:?}");
        assert!((-sun.as_vec3()).dot(toward_sun) > 0.999, "the light does not point from the sky sun: {sun:?} against {toward_sun:?}");
    }

    #[test]
    fn the_globe_camera_sits_above_the_sea_and_gazes_towards_the_horizon() {
        let mut app = viewer_app(globe());
        let camera = app.world_mut().spawn(Camera3d::default()).id();
        app.update();
        app.update();
        let (centre, radius) = (app.world().resource::<GlobeWorld>().center, app.world().resource::<GlobeWorld>().radius);
        let transform = *app.world().get::<Transform>(camera).unwrap();
        let from_centre = transform.translation - centre;
        assert!(from_centre.length() >= radius + FRAMING_HEIGHT_M - 0.01, "the eye is {} m from the centre, sea level is {radius} m", from_centre.length());
        let dip = transform.forward().dot(from_centre.normalize());
        assert!((-0.2..0.0).contains(&dip), "the gaze dips by {dip}");
    }

    #[test]
    fn exactly_one_shadow_casting_sun_exists_once_the_plugins_build() {
        let mut app = viewer_app(globe());
        app.update();
        let mut lights = app.world_mut().query::<&DirectionalLight>();
        let shadowed = lights.iter(app.world()).filter(|light| light.shadow_maps_enabled).count();
        assert_eq!(shadowed, 1);
    }

    #[test]
    fn textures_are_found_under_the_first_root_that_has_them() {
        let scratch = PathBuf::from(REPOSITORY).join("target/globe-texture-roots");
        let (empty, stocked, other) = (scratch.join("empty"), scratch.join("stocked"), scratch.join("other"));
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(stocked.join(TEXTURES_SUBDIR)).unwrap();
        std::fs::create_dir_all(other.join(TEXTURES_SUBDIR)).unwrap();
        assert_eq!(first_with_textures([stocked.clone(), other]), Some(stocked.join(TEXTURES_SUBDIR)));
        assert_eq!(first_with_textures([empty.clone(), stocked.clone()]), Some(stocked.join(TEXTURES_SUBDIR)));
        assert_eq!(first_with_textures([empty]), None);
        assert!(texture_dir().is_some());
    }

    #[test]
    fn chart_points_lie_on_the_planet_surface_wherever_the_chart_is_anchored() {
        let globe = globe();
        let radius = f64::from(globe.radius);
        for (latitude, longitude) in BODY_SPOTS {
            let body = globe.surface_position(latitude, longitude, 0.0);
            let chart = chart_at(&globe.planet, globe.center, radius, globe.relief_scale, body);
            let pose = chart.pose;
            assert!((pose.rotation * Vec3::Y).dot(globe.lat_lon_to_unit(latitude, longitude)) > 0.9999);
            for (x, z) in [(0.0, 0.0), (40.0, -25.0), (-90.0, 60.0)] {
                let local = Vec3::new(x as f32, (chart.height)(x, z) as f32, z as f32);
                let world = pose.transform_point(local) - globe.center;
                let direction = world.as_dvec3().normalize().to_array();
                let surface = globe.planet.height(direction, radius);
                let error = f64::from(world.length()) - radius - surface;
                assert!(error.abs() < CHART_TOLERANCE_M, "chart point ({x}, {z}) at {latitude}, {longitude} is {error} m off the surface");
            }
        }
    }

    #[test]
    fn bodies_dropped_at_two_latitudes_settle_on_the_planet_surface() {
        let mut app = physics_app(GlobeWorld { bodies: BODY_SPOTS.to_vec(), drop_height: DROP_HEIGHT_M, ..GlobeWorld::default() });
        let started = std::time::Instant::now();
        while app.world_mut().query::<&crate::planet_lod::collider::GroundField>().iter(app.world()).count() < BODY_SPOTS.len() {
            assert!(started.elapsed() < COLLIDER_WAIT, "no heightfield collider appeared within {COLLIDER_WAIT:?}");
            app.update();
            std::thread::sleep(FRAME_PAUSE);
        }
        for _ in 0..SETTLE_FRAMES {
            app.update();
        }
        let globe = app.world().resource::<GlobeWorld>().clone();
        let radius = f64::from(globe.radius);
        let mut settled = app.world_mut().query::<(&Position, &crate::planet_lod::collider::GroundField, &GlobeBody)>();
        for (position, field, body) in settled.iter(app.world()) {
            let (latitude, longitude) = (body.latitude, body.longitude);
            let offset = position.0 - globe.center;
            let surface = globe.planet.height(offset.as_dvec3().normalize().to_array(), radius);
            let resting_height = f64::from(offset.length() - globe.body_altitude) - radius;
            assert!((resting_height - surface).abs() < LATTICE_TOLERANCE_M, "body at {latitude}, {longitude} rests {resting_height} m above the radius, the planet surface is {surface} m");
            assert!((field.pose.rotation * Vec3::Y).dot(offset.normalize()) > 0.9999, "the heightfield at {latitude}, {longitude} is not oriented along the local up");
        }
        let colliders = app.world_mut().query_filtered::<(), (With<Collider>, Without<GlobeBody>)>().iter(app.world()).count();
        assert_eq!(colliders, BODY_SPOTS.len());
    }
}

#[cfg(test)]
mod geometry_probe {
    use super::GlobeWorld;

    #[test]
    fn the_bookmark_height_dump() {
        let Ok(text) = std::env::var("BEVY_GEO_DIRS") else { return };
        let dirs: Vec<[f64; 3]> = serde_json_dirs(&text);
        let world = GlobeWorld::default();
        let radius = f64::from(world.radius);
        let heights: Vec<f64> = dirs.iter().map(|d| world.planet.height(*d, radius)).collect();
        eprintln!("GEO_DUMP {}", heights.iter().map(|h| format!("{h:.9}")).collect::<Vec<_>>().join(","));
    }

    fn serde_json_dirs(text: &str) -> Vec<[f64; 3]> {
        text.trim().trim_start_matches('[').trim_end_matches(']').split("],[")
            .map(|chunk| {
                let cleaned = chunk.trim_matches(|c| c == '[' || c == ']');
                let parts: Vec<f64> = cleaned.split(',').map(|v| v.trim().parse().unwrap()).collect();
                [parts[0], parts[1], parts[2]]
            })
            .collect()
    }
}
