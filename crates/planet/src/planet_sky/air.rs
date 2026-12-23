use super::light::{DAY_LENGTH_S, START_FRACTION, evaluate};
use super::sky::{SkyPlanet, SkySun};
use crate::globe::GlobeWorld;
use crate::planet_veg::gpu::draw::FrozenAnimation;
use crate::planet_water::world_clock::{WorldClockNow, WorldClockPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{Buffer, BufferDescriptor, BufferUsages};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use jayzee_world::clock::SHADER_PERIOD_TICKS;
use jayzee_world::weather::TRAVEL_MPS;
use jayzee_world::wind::{Phase, air, salt};
use jayzee_world::{sway, tide, weather, wind};
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};

const AIR_SOURCE: &str = include_str!("../../../../assets/shaders/planet/planet_air.wgsl");
const LIVING: &str = "VEG_LIVING";
const PUFFS_M: [f64; 3] = [900.0, 330.0, 120.0];
const WET_SAMPLES: u64 = 8;
const WET_STEP_TICKS: u64 = 160;
const MOON_LAG: f64 = 0.46;
const OVERCAST_FROM: f64 = 0.55;
const SEAT_WRAP_M: f64 = 348.16;
pub const AIR_WORDS: usize = 132;
pub const AIR_BYTES: usize = AIR_WORDS * 4;
pub const AIR_STRUCT: &str = "struct PlanetAir {";

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn declared(declaration: &str) -> String {
    [wind::WGSL, weather::WGSL, sway::WGSL, declaration, AIR_SOURCE].concat()
}

pub fn source(group: u32, binding: u32) -> String {
    declared(&format!("@group({group}) @binding({binding}) var<uniform> air: PlanetAir;\n"))
}

pub fn carried(holder: &str) -> String {
    [wind::WGSL, weather::WGSL, sway::WGSL, &held_by(AIR_SOURCE, holder)].concat()
}

pub fn carried_bytes() -> usize {
    if enabled() { AIR_BYTES } else { 0 }
}

fn held_by(source: &str, holder: &str) -> String {
    let mut held = String::with_capacity(source.len() + source.len() / 4);
    let mut rest = source;
    while let Some(at) = rest.find("air.") {
        let (before, after) = rest.split_at(at);
        held.push_str(before);
        if !before.ends_with(|last: char| last.is_ascii_alphanumeric() || last == '_') {
            held.push_str(holder);
            held.push('.');
        }
        held.push_str("air.");
        rest = &after["air.".len()..];
    }
    held.push_str(rest);
    held
}

pub fn variant(source: &str, living: bool) -> String {
    let mut open: Vec<Option<bool>> = Vec::new();
    let mut kept = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let word = line.trim();
        if let Some(name) = word.strip_prefix("#ifdef ") {
            let ours = (name.trim() == LIVING).then_some(living);
            open.push(ours);
            if ours.is_some() {
                continue;
            }
        } else if word == "#else" {
            if let Some(Some(shown)) = open.last_mut() {
                *shown = !*shown;
                continue;
            }
        } else if word == "#endif" && open.pop().flatten().is_some() {
            continue;
        }
        if open.iter().all(|shown| shown.unwrap_or(true)) {
            kept.push_str(line);
        }
    }
    kept
}

fn smooth(from: f64, to: f64, value: f64) -> f64 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn overcast(cloud: f64) -> f64 {
    smooth(OVERCAST_FROM, 1.0, cloud)
}

pub fn day_fraction(now: &WorldClockNow) -> f64 {
    let turned = START_FRACTION + now.seconds() / DAY_LENGTH_S;
    turned - turned.floor()
}

fn wetness(now: &WorldClockNow, direction: [f64; 3]) -> f64 {
    (0..WET_SAMPLES)
        .map(|back| {
            let mut then = now.clock;
            then.tick = then.tick.saturating_sub(back * WET_STEP_TICKS);
            let rain = weather::over(then, now.fraction, now.front, direction).rain;
            smooth(0.0, 0.35, rain) * (1.0 - back as f64 / WET_SAMPLES as f64)
        })
        .fold(0.0, f64::max)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirPlace {
    pub anchor: Vec3,
    pub centre: Vec3,
    pub radius_m: f32,
    pub sun: Vec3,
    pub day_fraction: f64,
    pub under_m: f32,
}

pub fn under_sea_m(altitude_m: f64, tide_m: f64, ground_m: impl FnOnce() -> f64) -> f64 {
    let depth = tide_m - altitude_m;
    if depth > 0.0 && ground_m() < tide_m { depth } else { 0.0 }
}

#[derive(Resource, ExtractResource, Clone, Debug, PartialEq)]
#[extract_app(RenderApp)]
pub struct PlanetAir {
    pub words: [u32; AIR_WORDS],
    pub rain: f32,
}

impl Default for PlanetAir {
    fn default() -> Self {
        Self { words: [0; AIR_WORDS], rain: 0.0 }
    }
}

impl PlanetAir {
    pub(super) fn real(&self, at: usize) -> f32 {
        f32::from_bits(self.words[at])
    }

    pub(super) fn point(&self, at: usize) -> Vec3 {
        Vec3::new(self.real(at), self.real(at + 1), self.real(at + 2))
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AirLook {
    pub ground_veiled: bool,
}

impl Default for AirLook {
    fn default() -> Self {
        Self { ground_veiled: true }
    }
}

struct Words {
    words: [u32; AIR_WORDS],
    at: usize,
}

impl Words {
    fn word(&mut self, word: u32) {
        self.words[self.at] = word;
        self.at += 1;
    }

    fn real(&mut self, value: f32) {
        self.word(value.to_bits());
    }

    fn row(&mut self, row: [f32; 3], last: u32) {
        row.into_iter().for_each(|value| self.real(value));
        self.word(last);
    }

    fn turn(&mut self, columns: [[f32; 3]; 3]) {
        columns.into_iter().for_each(|column| self.row(column, 0));
    }

    fn phases(&mut self, layers: &[Phase]) {
        for layer in layers {
            self.row(layer.part, 0);
            layer.cell.into_iter().for_each(|cell| self.word(cell as u32));
            self.word(0);
        }
    }
}

pub fn planet_air(now: &WorldClockNow, place: &AirPlace, frozen: bool, look: AirLook) -> PlanetAir {
    let from_centre = place.anchor.as_dvec3() - place.centre.as_dvec3();
    let above = from_centre.normalize_or(bevy::math::DVec3::Y);
    let here = above.to_array();
    let climate = now.front.climate(now.clock, now.fraction);
    let sky = weather::over(now.clock, now.fraction, now.front, here);
    let wind = wind::phases(now.clock, now.fraction, here);
    let weather = weather::phases(now.clock, now.fraction, here);
    let puffs = air(now.seconds(), here, TRAVEL_MPS, PUFFS_M);
    let amount = if frozen { 0.0 } else { 1.0 };
    let upright = Quat::from_rotation_arc(Vec3::Y, above.as_vec3());
    let moon = upright * evaluate((place.day_fraction + MOON_LAG).fract()).direction.as_vec3();
    let elevation = f64::from(place.sun.dot(above.as_vec3()));
    let star_turn = Mat3::from_quat(Quat::from_rotation_y((-place.day_fraction * TAU) as f32) * upright.inverse());
    let mut out = Words { words: [0; AIR_WORDS], at: 0 };
    out.turn(wind.turn);
    out.phases(&wind.layers);
    out.turn(weather.turn);
    out.phases(&weather.layers);
    out.phases(&puffs.layers);
    [climate.cloud, climate.rain, climate.haze, climate.gust].into_iter().for_each(|value| out.real(value as f32));
    out.row(place.anchor.to_array(), (climate.wind as f32).to_bits());
    out.row(place.centre.to_array(), salt(now.clock.seed) as u32);
    out.row(place.sun.to_array(), ((wetness(now, here) * amount) as f32).to_bits());
    out.row(moon.to_array(), (smooth(0.06, -0.14, elevation) as f32).to_bits());
    out.turn(star_turn.to_cols_array_2d());
    out.word((now.clock.tick % SHADER_PERIOD_TICKS) as u32);
    out.real(now.fraction as f32);
    out.real(place.radius_m);
    out.real(amount as f32);
    let rain = (sky.rain * amount) as f32;
    out.real((overcast(climate.cloud) * amount) as f32);
    out.real(f32::from(look.ground_veiled));
    out.real(rain);
    out.real((sky.haze * amount) as f32);
    out.row(from_centre.to_array().map(|along| along.rem_euclid(SEAT_WRAP_M) as f32), (place.under_m * amount as f32).to_bits());
    PlanetAir { words: out.words, rain }
}

#[derive(Resource)]
pub struct AirBuffer(pub Buffer);

pub fn create_air_buffer(mut commands: Commands, device: Res<RenderDevice>) {
    commands.insert_resource(AirBuffer(device.create_buffer(&BufferDescriptor {
        label: Some("planet_air"),
        size: AIR_BYTES as u64,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })));
}

fn write_air(air: Option<Res<PlanetAir>>, buffer: Option<Res<AirBuffer>>, queue: Res<RenderQueue>) {
    if let (Some(air), Some(buffer)) = (air, buffer) {
        queue.write_buffer(&buffer.0, 0, &air.bytes());
    }
}

#[derive(Resource, ExtractResource, Clone)]
#[extract_app(RenderApp)]
pub struct AirStorage(pub Handle<ShaderBuffer>);

impl AirStorage {
    pub fn ensure(app: &mut App) {
        if app.world().contains_resource::<Self>() {
            return;
        }
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        let mut buffer = ShaderBuffer::new(PlanetAir::default().bytes(), RenderAssetUsages::default());
        buffer.label = "planet_air_storage".into();
        let handle = app.world_mut().resource_mut::<Assets<ShaderBuffer>>().add(buffer);
        app.insert_resource(Self(handle)).add_plugins(ExtractResourcePlugin::<Self>::default());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(Render, write_air_storage.in_set(RenderSystems::PrepareResources));
        }
    }
}

fn write_air_storage(air: Option<Res<PlanetAir>>, storage: Option<Res<AirStorage>>, buffers: Option<Res<RenderAssets<GpuShaderBuffer>>>, queue: Res<RenderQueue>) {
    let (Some(air), Some(storage), Some(buffers)) = (air, storage, buffers) else { return };
    write_carried(&queue, buffers.get(&storage.0), 0, &air);
}

pub fn write_carried(queue: &RenderQueue, held: Option<&GpuShaderBuffer>, offset: u64, air: &PlanetAir) {
    let Some(held) = held else { return };
    if held.buffer.size() >= offset + AIR_BYTES as u64 {
        queue.write_buffer(&held.buffer, offset, &air.bytes());
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn feel_air(
    now: Res<WorldClockNow>,
    frozen: Option<Res<FrozenAnimation>>,
    look: Res<AirLook>,
    clock: Option<Res<super::light::TimeOfDayClock>>,
    planet: Res<SkyPlanet>,
    globe: Option<Res<GlobeWorld>>,
    sun: Res<SkySun>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut air: ResMut<PlanetAir>,
) {
    let Some(camera) = cameras.iter().next() else { return };
    let from_centre = camera.translation().as_dvec3() - planet.centre.as_dvec3();
    let radius = f64::from(planet.radius);
    let under = globe.map_or(0.0, |globe| {
        under_sea_m(from_centre.length() - radius, tide::level_m(now.clock, now.fraction), || globe.planet.height(from_centre.normalize_or(bevy::math::DVec3::Y).to_array(), radius))
    });
    let place = AirPlace {
        anchor: camera.translation(),
        centre: planet.centre,
        radius_m: planet.radius,
        sun: sun.0.normalize_or(Vec3::Y),
        day_fraction: clock.map_or(START_FRACTION, |clock| clock.fraction),
        under_m: under as f32,
    };
    air.set_if_neq(planet_air(&now, &place, frozen.is_some(), *look));
}

pub struct PlanetAirPlugin;

impl PlanetAirPlugin {
    pub fn ensure(app: &mut App) {
        if !app.is_plugin_added::<Self>() {
            app.add_plugins(Self);
        }
    }
}

impl Plugin for PlanetAirPlugin {
    fn build(&self, app: &mut App) {
        WorldClockPlugin::ensure(app);
        app.init_resource::<PlanetAir>()
            .init_resource::<AirLook>()
            .init_resource::<SkyPlanet>()
            .init_resource::<SkySun>()
            .add_plugins(ExtractResourcePlugin::<PlanetAir>::default())
            .add_systems(PostUpdate, feel_air.after(TransformSystems::Propagate));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app.add_systems(RenderStartup, create_air_buffer).add_systems(Render, write_air.in_set(RenderSystems::PrepareResources));
    }
}

#[cfg(test)]
pub(crate) mod tests;
