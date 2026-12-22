use super::{GlobeBody, GlobeFocus, GlobeOrientation, GlobeSummary, GlobeWorld, align_lights_with_focus, equip_camera};
use crate::height::Planet;
use crate::height::planet_frame::{ChartFrame, anchor_basis};
use crate::planet_lod::collider::{Chart, ColliderGround, ColliderStreamPlugin, NearBody};
use crate::planet_lod::stream::PlanetLodStats;
use crate::planet_sky::lut::luts_ready;
use avian3d::prelude::{Collider, GravityScale, LinearVelocity, PhysicsSystems, Position, RigidBody, Rotation};
use bevy::ecs::system::SystemParam;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::view::window::screenshot::{Screenshot, save_to_disk};
use bevy::time::{TimeUpdateStrategy, Virtual};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScriptSet;

fn to_vec3(components: [f64; 3]) -> Vec3 {
    Vec3::from_array(components.map(|component| component as f32))
}

pub fn chart_at(planet: &Arc<Planet>, centre: Vec3, radius: f64, relief_scale: Option<f64>, body: Vec3) -> Chart {
    let basis = anchor_basis((body - centre).as_dvec3().normalize_or(DVec3::Y).to_array());
    let height_at = {
        let planet = planet.clone();
        move |direction: [f64; 3]| planet.height(direction, radius)
    };
    let anchor_height = height_at(basis.up);
    let frame = RefCell::new(ChartFrame::new(basis.up, radius, 0.0, relief_scale, &height_at));
    let rotation = Quat::from_mat3(&Mat3::from_cols(to_vec3(basis.east), to_vec3(basis.up), to_vec3(basis.north)));
    let translation = centre + to_vec3(basis.up) * (radius + anchor_height) as f32;
    Chart {
        pose: Transform { translation, rotation, scale: Vec3::ONE },
        body: [0.0, 0.0],
        height: Box::new(move |x, z| frame.borrow_mut().ground_height_local(x, z, |direction| Some(height_at(direction))).unwrap_or(f64::NAN)),
    }
}

fn insert_collider_ground(mut commands: Commands, globe: Res<GlobeWorld>) {
    let (planet, centre, radius, relief_scale) = (globe.planet.clone(), globe.center, f64::from(globe.radius), globe.relief_scale);
    commands.insert_resource(ColliderGround(Arc::new(move |body| chart_at(&planet, centre, radius, relief_scale, body))));
}

pub fn register(app: &mut App) {
    let globe = app.world().get_resource::<GlobeWorld>().cloned().unwrap_or_default();
    let focus = GlobeFocus(globe.surface_position(0.0, 0.0, globe.body_altitude));
    if app.world().contains_resource::<Assets<Mesh>>() {
        crate::planet_scene::add_planet(app, &globe);
        app.add_systems(Update, equip_camera)
            .add_systems(PostUpdate, align_lights_with_focus.before(TransformSystems::Propagate));
    } else {
        app.add_plugins(ColliderStreamPlugin);
    }
    app.init_resource::<GlobeWorld>()
        .init_resource::<GlobeSummary>()
        .insert_resource(focus)
        .add_systems(Startup, (spawn_bodies, insert_collider_ground))
        .add_systems(FixedUpdate, update_focus.before(ScriptSet))
        .add_systems(FixedUpdate, apply_spherical_gravity.before(ScriptSet))
        .add_systems(FixedUpdate, read_summary.after(update_focus).before(ScriptSet))
        .add_systems(FixedPostUpdate, settle_bodies.after(PhysicsSystems::StepSimulation).before(PhysicsSystems::Writeback));
}

fn spawn_bodies(mut commands: Commands, globe: Res<GlobeWorld>) {
    for &(latitude, longitude) in &globe.bodies {
        let spawn_altitude = globe.body_altitude + globe.drop_height;
        let surface = globe.surface_position(latitude, longitude, spawn_altitude);
        let rotation = globe.orientation(latitude, longitude, 0.0);
        commands.spawn((
            GlobeBody { latitude, longitude, altitude: spawn_altitude, speed: 0.0 },
            GlobeOrientation::default(),
            NearBody,
            RigidBody::Dynamic,
            Collider::sphere(0.5),
            GravityScale(0.0),
            LinearVelocity::default(),
            Position(surface),
            Rotation(rotation),
            Transform::from_translation(surface).with_rotation(rotation),
        ));
    }
}

pub const CENSUS_ENV: &str = "BEVY_JAYZEE_CENSUS";
pub const CENSUS_OUT_ENV: &str = "BEVY_JAYZEE_CENSUS_OUT";
pub(super) const CENSUS_FREEZE_S: f64 = 10.0;
const CENSUS_CAPTURE_FRAME: u32 = 1500;

#[derive(Resource)]
pub struct CensusMode {
    out: PathBuf,
}

pub(super) fn census_frame() -> Duration {
    Duration::from_secs_f64(1.0 / 60.0)
}

pub fn add_census_systems(app: &mut App) {
    if std::env::var(CENSUS_ENV).as_deref() != Ok("1") {
        return;
    }
    let out = std::env::var(CENSUS_OUT_ENV).unwrap_or_else(|_| String::from("census.png"));
    app.insert_resource(CensusMode { out: PathBuf::from(out) });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(census_frame()));
    app.add_systems(Update, (census_freeze, census_capture.run_if(luts_ready)));
}

pub(super) fn census_freeze(time: Res<Time<Virtual>>, bodies: Query<&Position, With<GlobeBody>>, mut strategy: ResMut<TimeUpdateStrategy>, mut frozen: Local<bool>) {
    if *frozen || time.elapsed_secs_f64() < CENSUS_FREEZE_S {
        return;
    }
    *strategy = TimeUpdateStrategy::ManualDuration(Duration::ZERO);
    *frozen = true;
    eprintln!("census: simulation frozen at {:.3} s of virtual time", time.elapsed_secs_f64());
    for position in &bodies {
        eprintln!("census: body frozen at {:?}", position.0);
    }
}

fn census_capture(mut commands: Commands, census: Res<CensusMode>, lod: Option<Res<PlanetLodStats>>, mut frames: Local<u32>, mut captured: Local<bool>) {
    *frames += 1;
    let streaming = lod.is_some_and(|stats| stats.tasks_in_flight > 0);
    if *frames >= CENSUS_CAPTURE_FRAME && !streaming && !*captured {
        *captured = true;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(census.out.clone()));
        eprintln!("census: captured frame {} to {}", *frames, census.out.display());
    }
}

fn update_focus(bodies: Query<&Position, With<GlobeBody>>, mut focus: ResMut<GlobeFocus>, census: Option<Res<CensusMode>>, mut latched: Local<bool>) {
    if *latched {
        return;
    }
    if let Some(position) = bodies.iter().next() {
        focus.0 = position.0;
        *latched = census.is_some();
        if *latched {
            eprintln!("census: camera latched at {:?}", focus.0);
        }
    }
}

fn apply_spherical_gravity(
    globe: Res<GlobeWorld>,
    time: Res<Time<Fixed>>,
    mut bodies: Query<(&Position, &mut LinearVelocity, &RigidBody), With<GlobeBody>>,
) {
    let dt = time.delta_secs();
    for (position, mut velocity, body) in &mut bodies {
        if body.is_dynamic() {
            velocity.0 += globe.gravity_vector(position.0) * dt;
        }
    }
}

pub(super) fn over_moved_sand(elevation: f32, dug_m: f64) -> f32 {
    if dug_m == 0.0 { elevation } else { (f64::from(elevation) + dug_m) as f32 }
}

#[cfg(feature = "living")]
#[derive(SystemParam)]
struct MovedSand<'w> {
    living: Option<Res<'w, crate::planet_living::Living>>,
}

#[cfg(feature = "living")]
impl MovedSand<'_> {
    fn dug_m(&self, world: DVec3) -> f64 {
        self.living.as_deref().map_or(0.0, |living| crate::planet_sand_view::dug_m(&living.world().sand, living.chart(), world))
    }
}

#[cfg(not(feature = "living"))]
#[derive(SystemParam)]
struct MovedSand<'w> {
    undug: std::marker::PhantomData<&'w ()>,
}

#[cfg(not(feature = "living"))]
impl MovedSand<'_> {
    fn dug_m(&self, _world: DVec3) -> f64 {
        0.0
    }
}

fn settle_bodies(
    globe: Res<GlobeWorld>,
    sand: MovedSand,
    mut bodies: Query<(&mut GlobeBody, &mut GlobeOrientation, &mut Position, &mut Rotation, &mut Transform, &mut LinearVelocity)>,
) {
    for (mut body, mut orientation, mut position, mut rotation, mut transform, mut velocity) in &mut bodies {
        let offset = position.0 - globe.center;
        let unit = offset.normalize_or_zero();
        let (latitude, longitude) = globe.unit_to_lat_lon(unit);
        let dug_m = sand.dug_m(position.0.as_dvec3());
        let elevation = over_moved_sand(globe.elevation(latitude, longitude), dug_m);
        let floor = globe.center + globe.lat_lon_to_unit(latitude, longitude) * (globe.radius + elevation + globe.body_altitude);
        if offset.length() < (floor - globe.center).length() {
            position.0 = floor;
            let radial = velocity.0.dot(unit);
            if radial < 0.0 { velocity.0 -= unit * radial; }
        }
        let q = globe.orientation(latitude, longitude, 0.0);
        let altitude = (position.0 - globe.center).length() - globe.radius - elevation;
        body.latitude = latitude;
        body.longitude = longitude;
        body.altitude = altitude;
        body.speed = velocity.0.length();
        orientation.up = unit;
        orientation.heading = q * Vec3::NEG_Z;
        rotation.0 = q;
        transform.rotation = q;
        transform.translation = position.0;
    }
}

fn read_summary(
    globe: Res<GlobeWorld>,
    focus: Res<GlobeFocus>,
    lod: Option<Res<PlanetLodStats>>,
    bodies: Query<&GlobeBody>,
    positions: Query<&Position, With<GlobeBody>>,
    mut summary: ResMut<GlobeSummary>,
) {
    let lod = lod.as_deref();
    summary.chunks = lod.map_or(0, |stats| stats.live_patches);
    summary.bodies = bodies.iter().count();
    summary.vertices = lod.map_or(0, |stats| stats.vertices);
    summary.min_elevation = lod.map_or(0.0, |stats| stats.min_elevation);
    summary.max_elevation = lod.map_or(0.0, |stats| stats.max_elevation);
    summary.altitude = bodies.iter().next().map(|body| body.altitude).unwrap_or(0.0);
    summary.body_radius = positions.iter().next().map(|p| p.0.distance(globe.center)).unwrap_or(0.0);
    summary.gravity_at_body = positions.iter().next().map(|p| globe.gravity_vector(p.0)).unwrap_or(Vec3::ZERO);
    summary.focus = focus.0;
    summary.seed = globe.seed;
    summary.radius = globe.radius;
}
