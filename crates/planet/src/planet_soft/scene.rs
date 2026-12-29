use super::gpu::{self, NODE_FLOATS, ROWS, Rows, SlotFill, SoftImages, SoftOut, TEXELS, Texel};
use super::grid::{self, Cast, Frame, Pin, SLOTS, SoftTier};
use super::material::{AfloatMaterial, ClothMaterial, JellyMaterial, slot_mesh};
use super::place::{self, CORNERS, POST_SUNK_MM, SoftKind, SoftThing, Support, Verdict};
use super::posts;
use crate::globe::GlobeWorld;
use crate::planet_living::Living;
use crate::planet_living::chart::{Chart, Fine};
use crate::planet_living::messages::Happened;
use crate::planet_living::session::{Need, Stand};
use crate::planet_living::shapes::Planter;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_sky::air::AirStorage;
use crate::planet_veg::gpu::draw::{FrozenAnimation, VegEnvironment};
use crate::planet_water::world_clock::WorldClockNow;
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::ecs::system::SystemParam;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use jayzee_world::clock::SHADER_PERIOD_TICKS;
use jayzee_world::place::{BodyKey, CHUNK_MM, ChunkKey, Ground, Place};
use jayzee_world::state::{Happening, LivingWorld};
use jayzee_world::walk::{self, edge};
use jayzee_world::{sea, sway, weather, wind};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

pub const RANGE_MM: i32 = 110_000;
pub const STEP_S: f64 = 1.0 / 60.0;
pub const STEPS_MOST: u32 = 3;
pub const FELL_MM: i32 = 250;
pub const PATCH_SIDE: usize = 5;
pub const PUSHERS: usize = 4;
const SORTED_AT_ITS_ORIGIN: f32 = 1e-4;
const LEAVE_SHARE: f64 = 1.15;
const DECIDED_PER_FRAME: usize = 2;
const TENDED_AT_ONCE: usize = 6;
const WALKED_MM: i64 = 8_000;
const STANDING_AROUND_MM: i32 = 48_000;
const CHOOSE_EVERY: u32 = 15;
const FADE_S: f32 = 0.8;
const FALL_S: f32 = 0.9;
const FALL_RAD: f64 = 1.45;
const LAG_MOST_S: f64 = 0.1;
const QUIET_S: f64 = 4.0;
const SEEN_MARGIN_M: f32 = 3.0;
const IDLE_S: f64 = 10.0;
const SEA_NEAR_MM: i32 = 3_000;
pub const FAR_BELOW_M: f32 = -100.0;
const NEAR_GROUND_WIND: f64 = 0.8;
pub const FLUTTER: f32 = 0.2;
const DRIFT_MM: f64 = 900.0;
const DRIFT_S: [f64; 2] = [131.0, 97.0];
const GUST_M: [f64; 3] = [4.1, 1.7, 0.83];
const SWAY_STIFFNESS: f32 = 0.6;
const CLOTH_GIVE: [f32; 3] = [1e-7, 2e-6, 6e-4];
const NET_GIVE: [f32; 3] = [1e-7, 3e-3, 1e-1];
const JELLY_GIVE: [f32; 3] = [2e-5, 6e-5, 4e-4];

pub mod at {
    pub const ORIGIN: usize = 0;
    pub const AXIS_X: usize = 1;
    pub const AXIS_UP: usize = 2;
    pub const AXIS_Z: usize = 3;
    pub const GRID: usize = 4;
    pub const WIND: usize = 5;
    pub const GUST: usize = 6;
    pub const SEA: usize = 7;
    pub const SLOPE: usize = 8;
    pub const MOTION: usize = 9;
    pub const STEP: usize = 10;
    pub const MAP: usize = 11;
    pub const STUFF: usize = 12;
    pub const KNOCK: usize = 13;
    pub const KICK: usize = 14;
    pub const LOOK: usize = 15;
    pub const PINS: usize = 16;
    pub const PATCH: usize = 20;
    pub const PUSHERS: usize = 27;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoftPusher {
    pub foot: DVec3,
    pub radius_m: f32,
    pub tall_m: f32,
}

#[derive(Resource, Default)]
pub struct SoftPushers(pub Vec<SoftPusher>);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Knock {
    at: Vec3,
    reach_m: f32,
    kick: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skin {
    Cloth,
    Wet,
    Afloat,
}

struct Seated {
    thing: SoftThing,
    frame: Frame,
    height_mm: f64,
    motion: Vec3,
    pins: [Pin; CORNERS],
    spacing: Vec2,
    patch: [f32; PATCH_SIDE * PATCH_SIDE],
    half_m: f32,
    fade: f32,
    leaving: bool,
    fell: Vec<f32>,
    stands: Vec<bool>,
    floor_mm: f64,
    stirred_s: f64,
    sea: Option<[Texel; 2]>,
    knock: Option<Knock>,
    skin: Skin,
    posed: [Pin; CORNERS],
    drawn: Entity,
    posts: Vec<Entity>,
}

struct Wardrobe {
    images: SoftImages,
    cloth: Handle<ClothMaterial>,
    wet: Handle<JellyMaterial>,
    afloat: Handle<AfloatMaterial>,
    wood: Handle<StandardMaterial>,
    posts: Vec<Handle<Mesh>>,
    sheets: HashMap<(usize, bool), Handle<Mesh>>,
}

#[derive(Resource)]
pub struct SoftScene {
    tier: SoftTier,
    planter: Planter,
    from: Option<Place>,
    wanted: Vec<ChunkKey>,
    decided: HashMap<ChunkKey, Vec<SoftThing>>,
    waiting: HashMap<ChunkKey, Vec<Need>>,
    chosen: Vec<SoftThing>,
    seats: Vec<Option<Seated>>,
    wardrobe: Option<Wardrobe>,
    beat: u32,
    turn: usize,
    lag_s: f64,
    idle_s: f64,
    sent: Option<Box<Rows>>,
}

impl SoftScene {
    pub fn new(tier: SoftTier, planter: Planter) -> SoftScene {
        SoftScene {
            tier,
            planter,
            from: None,
            wanted: Vec::new(),
            decided: HashMap::new(),
            waiting: HashMap::new(),
            chosen: Vec::new(),
            seats: (0..SLOTS).map(|_| None).collect(),
            wardrobe: None,
            beat: 0,
            turn: 0,
            lag_s: 0.0,
            idle_s: 0.0,
            sent: None,
        }
    }

    pub fn holds_gpu_memory(&self) -> bool {
        self.wardrobe.is_some()
    }

    pub fn things(&self) -> impl Iterator<Item = &SoftThing> + '_ {
        self.seats.iter().flatten().map(|seat| &seat.thing)
    }

    #[cfg(test)]
    pub(super) fn hold(&mut self, things: Vec<SoftThing>) {
        let chunk = self.wanted[0];
        self.waiting.clear();
        self.decided = self.wanted.iter().map(|chunk| (*chunk, Vec::new())).collect();
        self.decided.insert(chunk, things);
        self.beat = 0;
    }

    pub fn aim(&self, chart: &Chart, eye: DVec3, gaze: DVec3, reach_m: f64) -> Option<(BodyKey, [i16; 3], f64)> {
        let mut best: Option<(BodyKey, [i16; 3], f64)> = None;
        for seat in self.seats.iter().flatten().filter(|seat| !seat.leaving) {
            let Some(far) = seat.ray(chart, eye, gaze).filter(|far| *far <= reach_m && best.is_none_or(|best| *far < best.2)) else { continue };
            let point = chart.chart_offset(Fine::of(seat.thing.root), eye + gaze * far - chart.world(Fine::of(seat.thing.root)));
            best = Some((seat.thing.key, point.map(|mm| mm.clamp(-32_000.0, 32_000.0) as i16), far));
        }
        best
    }
}

fn ray_triangle(eye: DVec3, gaze: DVec3, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    let (ab, ac) = (b - a, c - a);
    let across = gaze.cross(ac);
    let size = ab.dot(across);
    if size.abs() < 1e-9 {
        return None;
    }
    let from = eye - a;
    let u = from.dot(across) / size;
    let turned = from.cross(ab);
    let v = gaze.dot(turned) / size;
    let far = ac.dot(turned) / size;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && far > 0.0).then_some(far)
}

pub fn patch_height(patch: &[f32; PATCH_SIDE * PATCH_SIDE], half_m: f32, x: f32, z: f32) -> f32 {
    let last = (PATCH_SIDE - 1) as f32;
    let [p, q] = [x, z].map(|at| ((at / half_m * 0.5 + 0.5) * last).clamp(0.0, last - 0.001));
    let (c, r) = (p as usize, q as usize);
    let (f, g) = (p.fract(), q.fract());
    let row = |r: usize| patch[r * PATCH_SIDE + c] * (1.0 - f) + patch[r * PATCH_SIDE + c + 1] * f;
    row(r) * (1.0 - g) + row(r + 1) * g
}

pub fn blown_mps(now: &WorldClockNow, chart: &Chart, frame: &Frame, at: Fine) -> Vec3 {
    frame.turned(DVec3::from_array(wind::over(now.clock, now.fraction, now.front, chart.dir(at.face, at.u, at.v).to_array())) * NEAR_GROUND_WIND)
}

pub fn gust_phases(seconds: f64) -> [f32; 3] {
    GUST_M.map(|size| (-TAU * (seconds * wind::GUST_TRAVEL_MPS / size).fract()) as f32)
}

pub fn give_of(kind: SoftKind) -> [f32; 3] {
    match kind {
        SoftKind::Net => NET_GIVE,
        SoftKind::Stranded | SoftKind::Drifting => JELLY_GIVE,
        SoftKind::Awning | SoftKind::Sail | SoftKind::Flag => CLOTH_GIVE,
    }
}

fn is_standing(world: &LivingWorld, thing: &SoftThing, support: Support) -> bool {
    match support {
        Support::Post(index) => world.sand.delta_mm(thing.posts[index].foot.place) > -FELL_MM,
        Support::Tree(body) => !world.has_fallen(body),
    }
}

pub fn pins_now(world: &LivingWorld, thing: &SoftThing, mut pins: [Pin; CORNERS]) -> [Pin; CORNERS] {
    for tie in &thing.ties {
        pins[tie.corner].holds = is_standing(world, thing, tie.support);
    }
    pins
}

pub fn drifting_at(thing: &SoftThing, now: &WorldClockNow, ground: &dyn Ground) -> Fine {
    let seconds = now.seconds();
    let share = |shift: u32| f64::from(thing.dice >> shift & 0xff) / 255.0;
    let away = [0, 1].map(|k| DRIFT_MM * libm::sin(TAU * ((seconds / DRIFT_S[k]).fract() + share(8 * k as u32 + 8))));
    let at = Fine::of(thing.root).moved(away[0], away[1]);
    let place = at.spot().place;
    let level = sea::height_m(now.clock, now.fraction, now.front, place) * 1000.0;
    let floor = ground.height_mm(place).max(thing.root.height_mm - 5_000);
    let deep = 320.0 + 460.0 * share(24);
    Fine { height: (level - deep).max(f64::from(floor + thing.size_mm[1] + 150)), ..at }
}

pub(super) fn washed(now: &WorldClockNow, chart: &Chart, frame: &Frame, spot: Fine, height_mm: f64) -> (Texel, [f32; 2]) {
    let here = sea::surface(now.clock, now.fraction, now.front, chart.locate_on(spot.face, frame.origin).spot().place);
    let side = frame.z.dot(chart.tangents(spot).along_v).signum() as f32;
    let [x, y, z] = here.velocity.map(|speed| speed as f32);
    ([(here.height - height_mm / 1000.0) as f32, x, y, z * side], [here.slope[0] as f32, here.slope[1] as f32 * side])
}

pub(super) fn beat_of(thing: &SoftThing, seconds: f64) -> f32 {
    let share = f64::from(thing.dice >> 16 & 0xff) / 255.0;
    let turn = (seconds / (1.9 + 0.9 * share) + share).fract();
    let squeeze = if turn < 0.35 { 0.5 - 0.5 * libm::cos(TAU * 0.5 * turn / 0.35) } else { 0.5 + 0.5 * libm::cos(TAU * 0.5 * (turn - 0.35) / 0.65) };
    squeeze as f32
}

fn tint(thing: &SoftThing) -> [f32; 3] {
    let pick = |colors: &[[f32; 3]]| colors[(thing.dice >> 20) as usize % colors.len()];
    match thing.kind {
        SoftKind::Awning => pick(&[[0.12, 0.24, 0.36], [0.42, 0.13, 0.09], [0.14, 0.27, 0.2]]),
        SoftKind::Sail => pick(&[[0.56, 0.47, 0.33], [0.5, 0.24, 0.13], [0.6, 0.56, 0.46]]),
        SoftKind::Flag => pick(&[[0.5, 0.09, 0.07], [0.55, 0.36, 0.08], [0.09, 0.2, 0.34]]),
        SoftKind::Net => pick(&[[0.2, 0.24, 0.17], [0.32, 0.27, 0.18], [0.13, 0.21, 0.24]]),
        SoftKind::Stranded | SoftKind::Drifting => pick(&[[0.86, 0.36, 0.52], [0.62, 0.38, 0.82], [0.9, 0.52, 0.27]]),
    }
}

pub fn fill_of(slot: usize, cast: &Cast) -> SlotFill {
    let nodes = cast
        .home
        .iter()
        .map(|home| {
            let mut node = [0.0; NODE_FLOATS];
            for part in [0, 8, 12] {
                node[part..part + 3].copy_from_slice(&home.truncate().to_array());
            }
            node[16..20].copy_from_slice(&home.to_array());
            node
        })
        .collect();
    let mut pose = Vec::with_capacity(cast.side * cast.side * 2);
    for row in 0..cast.side {
        let line = row * cast.side..(row + 1) * cast.side;
        pose.extend(cast.home[line.clone()].iter().map(|home| [home.x, home.y, home.z, 0.0]));
        pose.extend(line.map(|index| cast.normals[index].extend(cast.freedom[index]).to_array()));
    }
    SlotFill { slot, nodes, pose }
}

impl Seated {
    fn ray(&self, chart: &Chart, eye: DVec3, gaze: DVec3) -> Option<f64> {
        if self.thing.kind.is_jelly() {
            let radius = f64::from(self.thing.size_mm[0]) * 0.0011;
            let to = self.frame.origin + self.frame.up * (radius * 0.3) - eye;
            let along = to.dot(gaze);
            let aside2 = to.length_squared() - along * along;
            return (along > 0.0 && aside2 < radius * radius).then(|| along - (radius * radius - aside2).sqrt()).filter(|far| *far > 0.0);
        }
        let [a, b, c, d] = self.thing.corners.map(|corner| chart.world(Fine::of(corner)));
        [[a, c, d], [a, d, b]].into_iter().filter_map(|triangle| ray_triangle(eye, gaze, triangle)).min_by(f64::total_cmp)
    }

    fn resurvey(&mut self, living: &Living) {
        let (chart, world, ground) = (living.chart(), living.world(), living.ground());
        for (index, height) in self.patch.iter_mut().enumerate() {
            let across = |step: usize| (step as f32 / (PATCH_SIDE - 1) as f32 * 2.0 - 1.0) * self.half_m;
            let place = chart.locate_on(self.thing.root.place.face, self.frame.world(Vec3::new(across(index % PATCH_SIDE), 0.0, across(index / PATCH_SIDE)))).spot().place;
            let found = world.sand.height_mm(ground, place);
            *height = if found > i32::MIN / 2 { ((f64::from(found) - self.height_mm) / 1000.0) as f32 } else { 0.0 };
        }
        if self.thing.kind == SoftKind::Stranded {
            self.floor_mm = f64::from(world.sand.height_mm(ground, self.thing.root.place));
        }
        self.pins = pins_now(world, &self.thing, self.pins);
        for (index, stands) in self.stands.iter_mut().enumerate() {
            *stands = is_standing(world, &self.thing, Support::Post(index));
        }
    }

    fn follow(&mut self, living: &Living, now: &WorldClockNow, delta_s: f64, holds_still: bool) {
        let chart = living.chart();
        let next = match self.thing.kind {
            SoftKind::Drifting => drifting_at(&self.thing, now, living.ground()),
            SoftKind::Stranded => {
                let eased = self.height_mm + (self.floor_mm - self.height_mm) * if holds_still { 1.0 } else { 1.0 - (-delta_s * 9.0).exp() };
                Fine { height: eased, ..Fine::of(self.thing.root) }
            }
            _ => return,
        };
        let was = self.frame.origin;
        if (chart.world(next) - was).length_squared() > 1e-10 {
            self.frame = Frame::at(chart, next);
            self.height_mm = next.height;
        }
        let speed = if delta_s > 1e-4 { (self.frame.origin - was) / delta_s } else { DVec3::ZERO };
        self.motion = self.frame.turned(speed.clamp_length_max(3.0));
    }

    fn row(&self, now: &WorldClockNow, chart: &Chart, origin: &FloatingOrigin, pushers: &[SoftPusher], held_sea: Option<[Texel; 2]>) -> [Texel; TEXELS] {
        let mut row = [[0.0; 4]; TEXELS];
        let place = self.thing.root.place;
        let spot = Fine::of(self.thing.root);
        let four = |v: Vec3, w: f32| v.extend(w).to_array();
        row[at::ORIGIN] = four(origin.to_local(self.frame.origin), self.thing.kind.index() as f32);
        row[at::AXIS_X] = four(self.frame.x.as_vec3(), self.fade);
        row[at::AXIS_UP] = four(self.frame.up.as_vec3(), 0.0);
        row[at::AXIS_Z] = four(self.frame.z.as_vec3(), 0.0);
        row[at::GRID] = [self.spacing.x, self.spacing.y, 0.0, f32::from(u8::from(self.thing.kind.is_jelly()))];
        row[at::WIND] = four(blown_mps(now, chart, &self.frame, spot), FLUTTER);
        let gust = gust_phases(now.seconds());
        row[at::GUST] = [gust[0], gust[1], gust[2], (self.thing.dice & 0xff) as f32 / 255.0 * TAU as f32];
        let rain = weather::at(now.clock, now.front, place).rain as f32;
        row[at::SEA] = [FAR_BELOW_M, 0.0, 0.0, 0.0];
        row[at::SLOPE] = [0.0, 0.0, self.half_m, (rain * 1.6).min(1.0)];
        if let Some([sea, slope]) = held_sea {
            (row[at::SEA], row[at::SLOPE]) = (sea, slope);
        } else if self.thing.root.height_mm < SEA_NEAR_MM {
            let (sea, slope) = washed(now, chart, &self.frame, spot, self.height_mm);
            row[at::SEA] = sea;
            row[at::SLOPE][..2].copy_from_slice(&slope);
        }
        row[at::MOTION] = four(self.motion, 0.0);
        let give = give_of(self.thing.kind);
        row[at::STUFF] = [give[0], give[1], give[2], beat_of(&self.thing, now.seconds())];
        if let Some(knock) = self.knock {
            row[at::KNOCK] = four(knock.at, knock.reach_m);
            row[at::KICK] = four(knock.kick, 0.0);
        }
        let [r, g, b] = tint(&self.thing);
        row[at::LOOK] = [r, g, b, (self.thing.dice >> 4 & 63) as f32];
        for (index, pin) in self.pins.iter().enumerate() {
            row[at::PINS + index] = [pin.column as f32, pin.row as f32, f32::from(u8::from(pin.holds)), 0.0];
        }
        for (index, height) in self.patch.iter().enumerate() {
            row[at::PATCH + index / 4][index % 4] = *height;
        }
        for (index, pusher) in self.near(pushers).take(PUSHERS).enumerate() {
            row[at::PUSHERS + index * 2] = four(self.frame.local(pusher.foot), pusher.radius_m);
            row[at::PUSHERS + index * 2 + 1] = [pusher.tall_m, 0.0, 0.0, 0.0];
        }
        row
    }

    fn near<'a>(&'a self, pushers: &'a [SoftPusher]) -> impl Iterator<Item = &'a SoftPusher> + 'a {
        let reach = f64::from(self.half_m) * 1.5 + 0.5;
        pushers.iter().filter(move |pusher| (pusher.foot - self.frame.origin).length() < reach + f64::from(pusher.radius_m))
    }

    fn post_transform(&self, chart: &Chart, origin: &FloatingOrigin, index: usize) -> Transform {
        let post = &self.thing.posts[index];
        let fell = self.fell[index];
        let foot = Fine::of(post.foot);
        let stood = (chart.world(Fine::of(place::top_of(post))) - chart.world(foot)).normalize();
        let toward = chart.world_offset(foot, [f64::from(post.falls[0]), 0.0, f64::from(post.falls[1])]).normalize();
        let angle = FALL_RAD * f64::from(fell * fell);
        let axis = (stood * angle.cos() + toward * angle.sin()).normalize();
        let sunk = f64::from(POST_SUNK_MM) / 1000.0 * f64::from(1.0 - fell);
        let radius = post.radius_mm as f32 / 1000.0;
        Transform {
            translation: origin.to_local(chart.world(foot) - axis * sunk + self.frame.up * f64::from(radius * fell)),
            rotation: DQuat::from_rotation_arc(DVec3::Y, axis).as_quat(),
            scale: Vec3::new(radius, post.length_mm as f32 / 1000.0 + sunk as f32, radius),
        }
    }
}

pub fn chunks_around(at: Place, reach_mm: i32) -> Vec<ChunkKey> {
    let mut found: Vec<(i64, ChunkKey)> = Vec::new();
    let last = edge::span_mm() / CHUNK_MM;
    for centre in std::iter::once(at).chain(edge::neighbours(at, reach_mm)) {
        let span = |mm: i32| ((mm - reach_mm).div_euclid(CHUNK_MM)).max(0)..=((mm + reach_mm).div_euclid(CHUNK_MM)).min(last);
        for i in span(centre.u) {
            for j in span(centre.v) {
                let chunk = ChunkKey { face: centre.face, i, j };
                let away = chunk.origin().moved(CHUNK_MM / 2, CHUNK_MM / 2).distance2(&centre);
                if away <= i64::from(reach_mm).pow(2) {
                    found.push((away, chunk));
                }
            }
        }
    }
    found.sort_unstable();
    found.into_iter().map(|(_, chunk)| chunk).collect()
}

pub fn look_around(living: Res<Living>, mut scene: ResMut<SoftScene>) {
    let scene = &mut *scene;
    let spot = living.walker().spot;
    if scene.from.is_none_or(|from| from.distance2(&spot.place) > WALKED_MM * WALKED_MM) {
        scene.from = Some(spot.place);
        scene.wanted = chunks_around(spot.place, RANGE_MM + CHUNK_MM);
        let kept: HashSet<ChunkKey> = scene.wanted.iter().copied().collect();
        scene.decided.retain(|chunk, _| kept.contains(chunk));
        scene.waiting.retain(|chunk, _| kept.contains(chunk));
    }
    if scene.decided.len() == scene.wanted.len() {
        return;
    }
    let shapes = living.shapes();
    let next: Vec<(ChunkKey, Vec<Need>)> =
        scene.wanted.iter().filter_map(|chunk| scene.waiting.get(chunk).map(|needs| (*chunk, needs.clone()))).take(TENDED_AT_ONCE).collect();
    if !next.is_empty() {
        let mut plots = shapes.plots_of(Need::Around(spot.place, STANDING_AROUND_MM));
        plots.extend(next.iter().flat_map(|(_, needs)| needs).flat_map(|need| shapes.plots_of(*need)));
        scene.planter.tend(shapes, &plots);
    }
    let grown = next.iter().filter(|(_, needs)| needs.iter().all(|need| shapes.has(*need))).map(|(chunk, _)| *chunk);
    let fresh = scene.wanted.iter().copied().filter(|chunk| !scene.decided.contains_key(chunk) && !scene.waiting.contains_key(chunk));
    let due: Vec<ChunkKey> = grown.chain(fresh).take(DECIDED_PER_FRAME).collect();
    for chunk in due {
        match place::decide(living.world().clock.seed, chunk, living.ground(), shapes) {
            Verdict::Wait(needs) => {
                scene.waiting.insert(chunk, needs);
            }
            Verdict::Done(things) => {
                scene.waiting.remove(&chunk);
                scene.decided.insert(chunk, things);
                scene.beat = 0;
            }
        }
    }
}

#[derive(SystemParam)]
pub struct Cupboard<'w> {
    images: ResMut<'w, Assets<Image>>,
    air: Res<'w, AirStorage>,
    meshes: ResMut<'w, Assets<Mesh>>,
    cloths: ResMut<'w, Assets<ClothMaterial>>,
    jellies: ResMut<'w, Assets<JellyMaterial>>,
    afloats: ResMut<'w, Assets<AfloatMaterial>>,
    woods: ResMut<'w, Assets<StandardMaterial>>,
}

impl Wardrobe {
    fn open(cupboard: &mut Cupboard, side: usize, solves: bool) -> Wardrobe {
        let images = gpu::make_images(&mut cupboard.images, cupboard.air.0.clone(), side, solves);
        Wardrobe {
            cloth: cupboard.cloths.add(ClothMaterial::of(&images)),
            wet: cupboard.jellies.add(JellyMaterial::of(&images)),
            afloat: cupboard.afloats.add(AfloatMaterial::of(&images)),
            wood: cupboard.woods.add(posts::post_material()),
            posts: (0..posts::VARIANTS).map(|variant| cupboard.meshes.add(posts::post_mesh(variant))).collect(),
            sheets: HashMap::new(),
            images,
        }
    }

    fn dress(&self, entity: &mut EntityCommands, skin: Skin) {
        entity.remove::<(MeshMaterial3d<ClothMaterial>, MeshMaterial3d<JellyMaterial>, MeshMaterial3d<AfloatMaterial>)>();
        match skin {
            Skin::Cloth => entity.insert(MeshMaterial3d(self.cloth.clone())),
            Skin::Wet => entity.insert(MeshMaterial3d(self.wet.clone())),
            Skin::Afloat => entity.insert(MeshMaterial3d(self.afloat.clone())),
        };
    }
}

pub fn seat_things(
    time: Res<Time>,
    living: Res<Living>,
    now: Res<WorldClockNow>,
    device: Option<Res<RenderDevice>>,
    mut scene: ResMut<SoftScene>,
    mut out: ResMut<SoftOut>,
    mut cupboard: Cupboard,
    mut commands: Commands,
) {
    let scene = &mut *scene;
    let chart = living.chart();
    let eye = chart.world(Fine::of(living.walker().spot));
    if scene.beat == 0 {
        scene.beat = CHOOSE_EVERY;
        let away = |thing: &SoftThing| (chart.world(Fine::of(thing.root)) - eye).length();
        let range = f64::from(RANGE_MM) / 1000.0;
        let sits = |key: BodyKey| scene.seats.iter().flatten().any(|seat| seat.thing.key == key);
        let mut near: Vec<(f64, &SoftThing)> = scene
            .decided
            .values()
            .flatten()
            .map(|thing| (away(thing) / if sits(thing.key) { LEAVE_SHARE } else { 1.0 }, thing))
            .filter(|(far, _)| *far <= range)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.key.cmp(&b.1.key)));
        scene.chosen = near.into_iter().take(SLOTS).map(|(_, thing)| thing.clone()).collect();
    }
    scene.beat -= 1;

    for seat in scene.seats.iter_mut() {
        let Some(held) = seat else { continue };
        held.leaving = !scene.chosen.iter().any(|thing| thing.key == held.thing.key);
        if held.leaving && held.fade <= 0.0 {
            for entity in held.posts.iter().chain([&held.drawn]) {
                commands.entity(*entity).despawn();
            }
            *seat = None;
        }
    }

    let next = scene.chosen.iter().find(|thing| !scene.seats.iter().flatten().any(|seat| seat.thing.key == thing.key)).cloned();
    if let (Some(thing), Some(slot)) = (next, scene.seats.iter().position(Option::is_none)) {
        let side = scene.tier.side();
        let wardrobe = scene.wardrobe.get_or_insert_with(|| {
            let solves = device.as_ref().is_some_and(|device| gpu::can_solve(device));
            let wardrobe = Wardrobe::open(&mut cupboard, side, solves);
            (out.images, out.side, out.solves) = (Some(wardrobe.images.clone()), side, solves);
            wardrobe
        });
        let seat = take_seat(thing, slot, side, &living, &now, wardrobe, &mut cupboard, &mut commands, &mut out);
        scene.seats[slot] = Some(seat);
    }

    if scene.seats.iter().any(Option::is_some) {
        scene.idle_s = 0.0;
    } else if scene.wardrobe.is_some() {
        scene.idle_s += time.delta_secs_f64();
        if scene.idle_s > IDLE_S {
            scene.wardrobe = None;
            scene.sent = None;
            *out = SoftOut::default();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn take_seat(
    thing: SoftThing,
    slot: usize,
    side: usize,
    living: &Living,
    now: &WorldClockNow,
    wardrobe: &mut Wardrobe,
    cupboard: &mut Cupboard,
    commands: &mut Commands,
    out: &mut SoftOut,
) -> Seated {
    let chart = living.chart();
    let is_jelly = thing.kind.is_jelly();
    let start = match thing.kind {
        SoftKind::Drifting => drifting_at(&thing, now, living.ground()),
        SoftKind::Stranded => Fine { height: f64::from(living.world().sand.height_mm(living.ground(), thing.root.place)), ..Fine::of(thing.root) },
        _ => Fine::of(thing.root),
    };
    let frame = Frame::at(chart, start);
    let cast = grid::cast(chart, &frame, &thing, side);
    out.fills.push(fill_of(slot, &cast));
    let sheet = wardrobe.sheets.entry((slot, is_jelly)).or_insert_with(|| cupboard.meshes.add(slot_mesh(slot, side, is_jelly))).clone();
    let skin = match thing.kind {
        SoftKind::Drifting => Skin::Afloat,
        SoftKind::Stranded => Skin::Wet,
        _ => Skin::Cloth,
    };
    let mut drawn = commands.spawn((Name::new("planet-soft"), Mesh3d(sheet), Transform::default(), Visibility::Visible, NoFrustumCulling));
    wardrobe.dress(&mut drawn, skin);
    let drawn = drawn.id();
    let posts = thing
        .posts
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let mesh = wardrobe.posts[(thing.dice as usize + index) % posts::VARIANTS].clone();
            commands.spawn((Name::new("planet-soft-post"), Mesh3d(mesh), MeshMaterial3d(wardrobe.wood.clone()), Transform::from_scale(Vec3::ZERO), Visibility::Visible)).id()
        })
        .collect();
    let half_m = if is_jelly { (thing.size_mm[0] + thing.size_mm[1]) as f32 / 1000.0 + 0.3 } else { thing.size_mm[0].max(thing.size_mm[1]) as f32 / 2000.0 + 1.3 };
    let count = thing.posts.len();
    let mut seat = Seated {
        frame,
        height_mm: start.height,
        motion: Vec3::ZERO,
        pins: cast.pins,
        spacing: cast.spacing,
        patch: [0.0; PATCH_SIDE * PATCH_SIDE],
        half_m,
        fade: 0.0,
        leaving: false,
        fell: vec![0.0; count],
        stands: vec![true; count],
        floor_mm: start.height,
        stirred_s: 0.0,
        sea: None,
        knock: None,
        skin,
        posed: cast.pins,
        drawn,
        posts,
        thing,
    };
    seat.resurvey(living);
    seat.fell = seat.stands.iter().map(|stands| if *stands { 0.0 } else { 1.0 }).collect();
    seat
}

pub fn feel_blows(living: Res<Living>, mut happened: MessageReader<Happened>, mut scene: ResMut<SoftScene>) {
    if happened.is_empty() {
        return;
    }
    let chart = living.chart();
    for message in happened.read() {
        if let Happening::Struck { body, point, direction, energy } = message.happening {
            feel_strike(&mut scene, chart, body, point, direction, energy);
        }
        let Happening::Dug { at, radius_mm, depth_mm } = message.happening else { continue };
        for seat in scene.seats.iter_mut().flatten().filter(|seat| seat.thing.kind == SoftKind::Stranded) {
            let reach = i64::from(radius_mm + seat.thing.size_mm[0] + 300);
            if seat.thing.root.place.distance2(&at) > reach * reach {
                continue;
            }
            let from = seat.frame.local(chart.world(Fine { height: seat.height_mm, ..Fine::of(jayzee_world::place::Spot { place: at, height_mm: 0 }) }));
            let push = (-from * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero() * 0.7 + Vec3::Y * 1.1;
            seat.knock = Some(Knock { at: from, reach_m: (radius_mm as f32 / 1000.0).max(0.25), kick: push * (depth_mm.abs() as f32 / 180.0).clamp(0.4, 1.6) });
            seat.stirred_s = 0.0;
        }
    }
}

fn feel_strike(scene: &mut SoftScene, chart: &Chart, body: BodyKey, point: [i16; 3], direction: [i8; 3], energy: u8) {
    for seat in scene.seats.iter_mut().flatten().filter(|seat| seat.thing.key == body) {
        let root = Fine::of(seat.thing.root);
        let point = chart.world(root) + chart.world_offset(root, point.map(f64::from));
        let along = seat.frame.turned(chart.world_offset(root, direction.map(f64::from))).normalize_or(Vec3::Y);
        let reach_m = if seat.thing.kind.is_jelly() { 0.16 } else { 0.4 };
        seat.knock = Some(Knock { at: seat.frame.local(point), reach_m, kick: along * (f32::from(energy) / 160.0 * 6.0).clamp(0.8, 6.0) });
        seat.stirred_s = 0.0;
    }
}

fn shared_row(now: &WorldClockNow, environment: &VegEnvironment, camera: &Transform, analytic: bool) -> [Texel; TEXELS] {
    let mut row = [[0.0; 4]; TEXELS];
    let four = |v: Vec3, w: f32| v.extend(w).to_array();
    let cycles = sway::cycles(SWAY_STIFFNESS);
    row[0] = four(environment.sun_direction, environment.day_shade);
    row[1] = four(environment.sun_irradiance, environment.exposure);
    row[2] = four(environment.ambient_mul, environment.look_saturation);
    row[3] = four(environment.ambient_add, environment.look_contrast);
    row[4] = four(environment.night_fill, environment.grade_mode as f32);
    row[5] = four(camera.translation, f32::from(u8::from(analytic)));
    row[6] = four(camera.forward().as_vec3(), 0.0);
    if analytic {
        row[7] = [cycles[0] as f32, cycles[1] as f32, (now.clock.tick % SHADER_PERIOD_TICKS) as f32, now.fraction as f32];
    }
    row
}

pub fn steps_due(lag_s: f64, delta_s: f64) -> (u32, f64) {
    let lag = lag_s + delta_s.clamp(0.0, LAG_MOST_S);
    let due = (lag / STEP_S + 1e-6).floor();
    let steps = (due as u32).min(STEPS_MOST);
    (steps, (lag - due * STEP_S).max(0.0))
}

#[derive(SystemParam)]
pub struct Surroundings<'w, 's> {
    time: Res<'w, Time>,
    now: Res<'w, WorldClockNow>,
    origin: Res<'w, FloatingOrigin>,
    environment: Option<Res<'w, VegEnvironment>>,
    frozen: Option<Res<'w, FrozenAnimation>>,
    pushers: Res<'w, SoftPushers>,
    cameras: Query<'w, 's, &'static Transform, With<Camera3d>>,
    frusta: Query<'w, 's, &'static Frustum, With<Camera3d>>,
    others: Query<'w, 's, (&'static Name, &'static Transform, &'static Visibility), Without<Camera3d>>,
}

pub fn drive_seats(living: Res<Living>, around: Surroundings, mut scene: ResMut<SoftScene>, mut out: ResMut<SoftOut>, mut commands: Commands) {
    let scene = &mut *scene;
    let Some(wardrobe) = scene.wardrobe.as_ref().filter(|_| scene.seats.iter().any(Option::is_some)) else { return };
    let (chart, now, origin) = (living.chart(), &*around.now, &*around.origin);
    let Some(camera) = around.cameras.iter().next() else { return };
    let frozen = around.frozen.is_some();
    let delta_s = around.time.delta_secs_f64();
    let (steps, lag_s) = if frozen { (0, 0.0) } else { steps_due(scene.lag_s, delta_s) };
    scene.lag_s = lag_s;

    let person = |foot: DVec3| SoftPusher { foot, radius_m: walk::RADIUS_MM as f32 / 1000.0 + 0.03, tall_m: walk::TALL_MM as f32 / 1000.0 };
    let mut pushers = vec![person(chart.world(Fine::of(living.walker().spot)))];
    let seen = around.others.iter().filter(|(name, _, visibility)| **visibility != Visibility::Hidden && name.as_str() == "planet-walker");
    pushers.extend(seen.map(|(_, transform, _)| person(origin.to_world(transform.translation))));
    pushers.extend_from_slice(&around.pushers.0);

    let frustum = around.frusta.iter().next();

    scene.turn = (scene.turn + 1) % SLOTS;
    let mut rows: Box<Rows> = Box::new([[[0.0; 4]; TEXELS]; ROWS]);
    let mut awake = 0;
    for (slot, seat) in scene.seats.iter_mut().enumerate() {
        let Some(seat) = seat else { continue };
        if slot == scene.turn {
            seat.resurvey(&living);
        }
        seat.follow(&living, now, delta_s, frozen);
        let toward = if seat.leaving { -1.0 } else { 1.0 };
        seat.fade = if frozen && !seat.leaving { 1.0 } else { (seat.fade + toward * delta_s as f32 / FADE_S).clamp(0.0, 1.0) };
        for (fell, stands) in seat.fell.iter_mut().zip(&seat.stands) {
            let toward = if *stands { -1.0 } else { 1.0 };
            *fell = (*fell + toward * delta_s as f32 / FALL_S).clamp(0.0, 1.0);
        }

        let is_seen = frustum.is_none_or(|frustum| {
            let around_it = Sphere { center: origin.to_local(seat.frame.origin).into(), radius: seat.half_m + SEEN_MARGIN_M };
            frustum.intersects_sphere(&around_it, false)
        });
        rows[slot] = seat.row(now, chart, origin, &pushers, seat.sea.filter(|_| !is_seen));
        seat.sea = Some([rows[slot][at::SEA], rows[slot][at::SLOPE]]);
        let wash = rows[slot][at::SEA][0];
        let skin = match (seat.thing.kind, seat.skin) {
            (SoftKind::Stranded, Skin::Wet) if wash > 0.03 => Skin::Afloat,
            (SoftKind::Stranded, Skin::Afloat) if wash < -0.02 => Skin::Wet,
            (_, skin) => skin,
        };
        if skin != seat.skin {
            seat.skin = skin;
            wardrobe.dress(&mut commands.entity(seat.drawn), skin);
        }

        let is_stirred = seat.thing.kind != SoftKind::Stranded || wash > -0.05 || seat.near(&pushers).next().is_some();
        seat.stirred_s = if is_stirred || !out.solver_ready { 0.0 } else { seat.stirred_s + delta_s };
        if out.solves && !frozen && is_seen && seat.stirred_s < QUIET_S {
            rows[slot][at::STEP] = [steps as f32, (lag_s / STEP_S) as f32, 0.0, 0.0];
            rows[awake][at::MAP][0] = slot as f32;
            awake += 1;
            if steps > 0 && out.solver_ready {
                seat.knock = None;
            }
        }

        if !out.solves && seat.posed != seat.pins {
            seat.posed = seat.pins;
            let cast = grid::cast(chart, &seat.frame, &seat.thing, scene.tier.side());
            let half_m = seat.half_m;
            let patch = seat.patch;
            out.fills.push(fill_of(slot, &grid::draped(cast, &seat.thing, &seat.pins, |x, z| patch_height(&patch, half_m, x, z))));
        }

        commands.entity(seat.drawn).insert(Transform::from_translation(origin.to_local(seat.frame.origin)).with_scale(Vec3::splat(SORTED_AT_ITS_ORIGIN)));
        for (index, entity) in seat.posts.iter().enumerate() {
            commands.entity(*entity).insert(seat.post_transform(chart, origin, index));
        }
    }
    let environment = around.environment.as_deref().copied().unwrap_or_default();
    rows[SLOTS] = shared_row(now, &environment, camera, !out.solves);
    out.awake = awake as u32;
    if scene.sent.as_ref() != Some(&rows) {
        out.rows = Some(rows.clone());
        scene.sent = Some(rows);
    }
}

pub fn planter_of(globe: &GlobeWorld) -> Planter {
    Planter::new(globe.veg_stream_plugin().source)
}
