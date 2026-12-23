use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::f64::consts::{FRAC_PI_4, TAU};

use crate::clock::{TICKS_PER_SECOND, WorldClock};
use crate::flood;
use crate::hash::mix3;
use crate::lossy::DATAGRAM_OVERHEAD;
use crate::place::{CHUNK_MM, ChunkKey, Ground, Place, Spot};
use crate::sand::OFF_FACE_MM;
use crate::sea::{self, FACES, RADIUS_M};
use crate::state::LivingWorld;
use crate::tide;
use crate::walk;
use crate::weather::Front;
use crate::wind;

pub mod turn;

use turn::{Quat, Vec3, add, cross, dot, length, scaled, sub, unit};

pub const TAG: u8 = 0xb9;
pub const BYTES_PER_SECOND: f64 = 400.0;
pub const RESTING_PACKET_MAX: usize = 1100;
pub const MOVED_MAX: usize = 1024;
pub const INTEREST_M: f64 = 120.0;
pub const FRAME_STEP_MAX_M: f64 = 0.25;
pub const PUSH_MAX_N: f64 = 450.0;
pub const PUSH_SPEED_MAX_M_S: f64 = 4.0;

const TICK_RATE: f64 = TICKS_PER_SECOND as f64;
const GRAVITY: f64 = 9.81;
const WATER: f64 = 1000.0;
const SPEED_STEP: f64 = 4.0;
const SPIN_STEP: f64 = 8.0;
const HEADER_BYTES: usize = 10;
const RECORD_BYTES_MAX: usize = 48;
const BURST_BYTES: f64 = 480.0;
const AWAKE_GAP_MS: f64 = 400.0;
const RESTING_GAP_MS: f64 = 1_000.0;
const PUSH_KEPT_TICKS: f64 = 320.0;
const PUSH_GRACE_TICKS: f64 = 48.0;
const RESEND_S: f64 = 3.0;
const ERROR_LEAST: f64 = 0.04;
const DRIFT_S: f64 = 12.0;
const GLIDE_S: f64 = 3.0;
const ROLL_S: f64 = 0.7;
const SKID_S: f64 = 0.2;
const YAW_S: f64 = 1.5;
const SETTLE_S: f64 = 0.5;
const DRIFT_OF_WIND: f64 = 0.03;
const BLEND_PER_S: f64 = 4.0;
const TWIST_PER_S: f64 = 5.0;
const FADE_FROM_M: f64 = 12.0;
const FADE_S: f64 = 0.25;
const FRAME_MAX_S: f64 = 0.1;
const EARLIEST_S: f64 = -0.25;
const TELEPORT_M_S: f64 = 9.0;
const TELEPORT_SLACK_M: f64 = 0.5;
const PLAYOUT_MS: f64 = 150.0;
const PLAYOUT_SLIP_MS: f64 = 600.0;
const STEP_GAP_MS: f64 = 1_500.0;
const STEPS_KEPT: usize = 64;
const RELIEF_MAX_MM: f64 = 60.0;
const WALKER_KG: f64 = 75.0;
const PRESS_PER_S: f64 = 4.0;
const PRESS_MAX_M_S: f64 = 0.8;
const SALT: i32 = 0x00b0_d1e5;
const DRY_CANDIDATES: u32 = 7;
const APART_MM: i64 = 3_200;
const MARGIN_MM: i32 = 1_600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Barrel,
    Log,
    Crate,
    Coconut,
    Buoy,
}

pub const KINDS: [Kind; 5] = [Kind::Barrel, Kind::Log, Kind::Crate, Kind::Coconut, Kind::Buoy];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Make {
    pub radius_m: f64,
    pub length_m: f64,
    pub volume_m3: f64,
    pub mass_kg: f64,
    pub low_centre_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Rest,
    Afloat,
    Ashore,
    Airborne,
    Moored,
}

const MODES: [Mode; 5] = [Mode::Rest, Mode::Afloat, Mode::Ashore, Mode::Airborne, Mode::Moored];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub tick: u64,
    pub mode: Mode,
    pub spot: Spot,
    pub turn: u32,
    pub velocity_mm_s: [i32; 3],
    pub spin_mrad_s: [i32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub at: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub x: Vec3,
    pub up: Vec3,
    pub z: Vec3,
    along_u: f64,
    along_v: [f64; 2],
}

#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub world: &'a LivingWorld,
    pub ground: &'a dyn Ground,
    pub front: Front,
    pub ticks: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swell {
    pub height_m: f64,
    pub slope: [f64; 2],
}

impl Kind {
    pub fn make(self) -> Make {
        match self {
            Kind::Barrel => Make { radius_m: 0.285, length_m: 0.88, volume_m3: 0.2015, mass_kg: 44.0, low_centre_m: 0.0 },
            Kind::Log => Make { radius_m: 0.16, length_m: 2.6, volume_m3: 0.2091, mass_kg: 125.0, low_centre_m: 0.0 },
            Kind::Crate => Make { radius_m: 0.21, length_m: 0.62, volume_m3: 0.1094, mass_kg: 34.0, low_centre_m: 0.0 },
            Kind::Coconut => Make { radius_m: 0.11, length_m: 0.22, volume_m3: 0.005_575, mass_kg: 3.4, low_centre_m: 0.0 },
            Kind::Buoy => Make { radius_m: 0.36, length_m: 0.72, volume_m3: 0.1954, mass_kg: 58.0, low_centre_m: 0.16 },
        }
    }

    pub fn index(self) -> usize {
        KINDS.iter().position(|kind| *kind == self).unwrap_or(0)
    }

    pub fn is_round(self) -> bool {
        matches!(self, Kind::Coconut | Kind::Buoy)
    }

    pub fn rolls(self) -> bool {
        self != Kind::Crate
    }

    pub fn reach_m(self) -> f64 {
        let make = self.make();
        match self {
            Kind::Barrel | Kind::Log => libm::hypot(make.radius_m, make.length_m / 2.0),
            Kind::Crate => libm::sqrt(2.0 * make.radius_m * make.radius_m + make.length_m * make.length_m / 4.0),
            Kind::Coconut | Kind::Buoy => make.radius_m,
        }
    }

    pub fn inertia(self) -> Vec3 {
        let Make { radius_m: r, length_m: l, mass_kg: m, .. } = self.make();
        match self {
            Kind::Barrel => [m * (6.0 * r * r + l * l) / 11.0, 0.8 * m * r * r, m * (6.0 * r * r + l * l) / 11.0],
            Kind::Log => [m * (3.0 * r * r + l * l) / 12.0, 0.5 * m * r * r, m * (3.0 * r * r + l * l) / 12.0],
            Kind::Crate => [m * (4.0 * r * r + l * l) / 11.0, m * 8.0 * r * r / 11.0, m * (4.0 * r * r + l * l) / 11.0],
            Kind::Coconut | Kind::Buoy => [0.45 * m * r * r; 3],
        }
    }

    pub fn points(self) -> Vec<Vec3> {
        let Make { radius_m: r, length_m: l, .. } = self.make();
        match self {
            Kind::Barrel => [-1.0, 0.0, 1.0].map(|k| [0.0, k * l / 3.0, 0.0]).to_vec(),
            Kind::Log => [-3.0, -1.0, 1.0, 3.0].map(|k| [0.0, k * l / 8.0, 0.0]).to_vec(),
            Kind::Crate => (0..8).map(|n| [n & 1, n >> 1 & 1, n >> 2 & 1].map(|side| f64::from(2 * side - 1))).map(|[x, y, z]| [x * r / 2.0, y * l / 4.0, z * r / 2.0]).collect(),
            Kind::Coconut | Kind::Buoy => vec![[0.0; 3]],
        }
    }

    fn upright(self, up_in_body: Vec3) -> [f64; 2] {
        let along = up_in_body[1].abs().min(1.0);
        [along, libm::sqrt(1.0 - along * along)]
    }

    pub fn extent_m(self, up_in_body: Vec3) -> f64 {
        let Make { radius_m: r, length_m: l, .. } = self.make();
        let [along, across] = self.upright(up_in_body);
        match self {
            Kind::Barrel | Kind::Log => along * l + across * 2.0 * r,
            Kind::Crate => along * l + (up_in_body[0].abs() + up_in_body[2].abs()) * 2.0 * r,
            Kind::Coconut | Kind::Buoy => 2.0 * r,
        }
    }

    pub fn column_m(self, up_in_body: Vec3) -> f64 {
        let Make { radius_m: r, length_m: l, .. } = self.make();
        let [along, across] = self.upright(up_in_body);
        match self {
            Kind::Barrel => along * l / 3.0 + across * 2.0 * r,
            Kind::Log => along * l / 4.0 + across * 2.0 * r,
            Kind::Crate => self.extent_m(up_in_body) / 2.0,
            Kind::Coconut | Kind::Buoy => 2.0 * r,
        }
    }

    pub fn float_offset_m(self, up_in_body: Vec3) -> f64 {
        let make = self.make();
        (0.5 - make.mass_kg / (make.volume_m3 * WATER)) * self.extent_m(up_in_body)
    }

    fn glide_s(self, mode: Mode) -> f64 {
        match mode {
            Mode::Afloat | Mode::Moored => GLIDE_S,
            _ if self.rolls() => ROLL_S,
            _ => SKID_S,
        }
    }
}

impl Id {
    pub fn new(home: ChunkKey, index: u32) -> Option<Id> {
        let fits = |axis: i32| (0..4096).contains(&axis);
        (home.face < 6 && fits(home.i) && fits(home.j) && index < 16).then(|| Id(u32::from(home.face) << 28 | (home.i as u32) << 16 | (home.j as u32) << 4 | index))
    }

    pub fn home(self) -> Option<ChunkKey> {
        let face = (self.0 >> 28) as u8;
        (face < 6).then_some(ChunkKey { face, i: (self.0 >> 16 & 4095) as i32, j: (self.0 >> 4 & 4095) as i32 })
    }
}

pub fn point(face: u8, [u, v]: [f64; 2], height_m: f64) -> Vec3 {
    let [normal, axis_u, axis_v] = FACES[usize::from(face) % FACES.len()];
    let [a, b] = [u, v].map(|mm| libm::tan(mm / 1000.0 / RADIUS_M - FRAC_PI_4));
    scaled(unit([0, 1, 2].map(|k| normal[k] + a * axis_u[k] + b * axis_v[k])), RADIUS_M + height_m)
}

pub fn point_of(spot: Spot) -> Vec3 {
    point(spot.place.face, [f64::from(spot.place.u), f64::from(spot.place.v)], f64::from(spot.height_mm) / 1000.0)
}

fn rounded(value: f64) -> i32 {
    libm::floor(value + 0.5) as i32
}

pub fn spot_of(at: Vec3) -> Spot {
    let axis = (0..3).fold(0, |best, k| if at[k].abs() > at[best].abs() { k } else { best });
    let face = axis * 2 + usize::from(at[axis] < 0.0);
    let [u, v] = sea::chart_m(face, at, RADIUS_M).map(|m| rounded(m * 1000.0));
    Spot { place: Place { face: face as u8, u, v }, height_mm: rounded((length(at) - RADIUS_M) * 1000.0) }
}

impl Level {
    pub fn at(place: Place) -> Level {
        let [normal, axis_u, axis_v] = FACES[usize::from(place.face) % FACES.len()];
        let [a, b] = [place.u, place.v].map(|mm| libm::tan(f64::from(mm) / 1000.0 / RADIUS_M - FRAC_PI_4));
        let spoke = [0, 1, 2].map(|k| normal[k] + a * axis_u[k] + b * axis_v[k]);
        let reach = length(spoke);
        let up = scaled(spoke, 1.0 / reach);
        let slide = |axis: Vec3, t: f64| scaled(sub(axis, scaled(up, dot(axis, up))), (1.0 + t * t) / reach);
        let (along_u, along_v) = (slide(axis_u, a), slide(axis_v, b));
        let x = unit(along_u);
        let z = cross(x, up);
        Level { x, up, z, along_u: length(along_u), along_v: [dot(along_v, x), dot(along_v, z)] }
    }

    pub fn world(&self, [x, up, z]: Vec3) -> Vec3 {
        add(add(scaled(self.x, x), scaled(self.up, up)), scaled(self.z, z))
    }

    pub fn local(&self, world: Vec3) -> Vec3 {
        [dot(world, self.x), dot(world, self.up), dot(world, self.z)]
    }

    pub fn turn(&self) -> Quat {
        turn::from_axes(self.x, self.up, self.z)
    }

    pub fn chart(&self, [x, z]: [f64; 2]) -> [f64; 2] {
        let v = z / self.along_v[1];
        [(x - self.along_v[0] * v) / self.along_u, v]
    }

    pub fn metres(&self, [u, v]: [f64; 2]) -> [f64; 2] {
        [self.along_u * u + self.along_v[0] * v, self.along_v[1] * v]
    }

    pub fn parts(&self, [x, z]: [f64; 2]) -> [f64; 2] {
        let size = libm::hypot(self.along_v[0], self.along_v[1]);
        let v = z * size / self.along_v[1];
        [x - self.along_v[0] / size * v, v]
    }

    pub fn joined(&self, [u, v]: [f64; 2]) -> [f64; 2] {
        let size = libm::hypot(self.along_v[0], self.along_v[1]);
        [u + self.along_v[0] / size * v, self.along_v[1] / size * v]
    }

    fn slope(&self, [u, v]: [f64; 2]) -> [f64; 2] {
        let by_x = u / self.along_u;
        [by_x, (v - by_x * self.along_v[0]) / self.along_v[1]]
    }
}

impl State {
    pub fn of_world(tick: u64, mode: Mode, at: Vec3, turn: Quat, velocity: Vec3, spin: Vec3) -> State {
        let spot = spot_of(at);
        let level = Level::at(spot.place);
        let still = mode == Mode::Rest;
        let stepped = |world: Vec3, step: f64| if still { [0; 3] } else { level.local(world).map(|m| rounded((m * 1000.0 / step).clamp(-8_000.0, 8_000.0)) * step as i32) };
        State {
            tick,
            mode,
            spot,
            turn: turn::pack(turn::product(turn::back(level.turn()), turn)),
            velocity_mm_s: stepped(velocity, SPEED_STEP),
            spin_mrad_s: stepped(spin, SPIN_STEP),
        }
    }

    pub fn motion(&self) -> Motion {
        let level = Level::at(self.spot.place);
        Motion { at: point_of(self.spot), turn: turn::product(level.turn(), turn::unpack(self.turn)), velocity: level.world(self.velocity_mm_s.map(|mm| f64::from(mm) / 1000.0)) }
    }

    pub fn spin(&self) -> Vec3 {
        Level::at(self.spot.place).world(self.spin_mrad_s.map(|mrad| f64::from(mrad) / 1000.0))
    }

    pub fn is_afloat(&self) -> bool {
        matches!(self.mode, Mode::Afloat | Mode::Moored)
    }
}

impl Scene<'_> {
    fn clock(&self, ticks: f64) -> (WorldClock, f64) {
        let whole = libm::floor(ticks.max(0.0));
        (WorldClock { seed: self.world.clock.seed, tick: whole as u64 }, ticks.max(0.0) - whole)
    }

    pub fn ground_m(&self, place: Place) -> Option<f64> {
        let height = self.world.sand.height_mm(self.ground, place);
        (height != OFF_FACE_MM).then(|| f64::from(height) / 1000.0)
    }

    pub fn swell(&self, place: Place, ticks: f64) -> Option<Swell> {
        let (clock, fraction) = self.clock(ticks);
        let floor = self.ground.height_mm(place);
        if floor != OFF_FACE_MM && floor < tide::level_mm(clock) {
            let water = sea::surface(clock, fraction, self.front, place);
            return Some(Swell { height_m: water.height, slope: Level::at(place).slope(water.slope) });
        }
        flood::water_mm(&self.world.sand, self.ground, clock, place).map(|level| Swell { height_m: f64::from(level) / 1000.0, slope: [0.0; 2] })
    }

    fn drift(&self, level: &Level, place: Place, ticks: f64) -> [f64; 2] {
        let (clock, fraction) = self.clock(ticks);
        level.joined(wind::field(clock, fraction, self.front, place)).map(|m| m * DRIFT_OF_WIND)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    pub ticks: f64,
    pub gained: [f64; 2],
}

fn gliding(seconds: f64, lasts: f64) -> f64 {
    lasts * (1.0 - libm::exp(-seconds / lasts))
}

fn fading(seconds: f64, lasts: f64) -> f64 {
    libm::exp(-seconds / lasts)
}

#[derive(Clone, Debug)]
struct Track {
    kind: Kind,
    state: State,
    level: Level,
    turn: Quat,
    drift: [f64; 2],
    lean: [f64; 2],
    residual_m: f64,
    floor_m: f64,
    lands_s: f64,
    bob: Option<(i64, [Option<Swell>; 2])>,
}

impl Track {
    fn new(kind: Kind, state: State, scene: &Scene) -> Track {
        let level = Level::at(state.spot.place);
        let turn = turn::unpack(state.turn);
        let up_in_body = turn::turned_back(turn, [0.0, 1.0, 0.0]);
        let height_m = f64::from(state.spot.height_mm) / 1000.0;
        let since = state.tick as f64;
        let mut track = Track { kind, state, level, turn, drift: [0.0; 2], lean: [0.0; 2], residual_m: 0.0, floor_m: scene.ground_m(state.spot.place).unwrap_or(height_m), lands_s: 0.0, bob: None };
        if state.mode == Mode::Afloat {
            track.drift = scene.drift(&level, state.spot.place, since);
        }
        if state.is_afloat()
            && state.tick > 0
            && let Some(swell) = scene.swell(state.spot.place, since)
        {
            track.lean = swell.slope;
            track.residual_m = height_m - swell.height_m - kind.float_offset_m(up_in_body);
        }
        if state.mode == Mode::Airborne {
            let climb = f64::from(state.velocity_mm_s[1]) / 1000.0;
            let above = (height_m - track.landing_m(scene, state.spot.place)).max(0.0);
            track.lands_s = (climb + libm::sqrt(climb * climb + 2.0 * GRAVITY * above)) / GRAVITY;
        }
        track
    }

    fn up_in_body(&self) -> Vec3 {
        turn::turned_back(self.turn, [0.0, 1.0, 0.0])
    }

    fn landing_m(&self, scene: &Scene, place: Place) -> f64 {
        let up = self.up_in_body();
        let dry = scene.ground_m(place).unwrap_or(self.floor_m) + self.kind.extent_m(up) / 2.0;
        let (clock, fraction) = scene.clock(scene.ticks);
        let level = tide::level_m(clock, fraction);
        if dry - self.kind.extent_m(up) / 2.0 < level { dry.max(level + self.kind.float_offset_m(up)) } else { dry }
    }

    fn water(&mut self, scene: &Scene, place: Place) -> Option<Swell> {
        let phased = scene.ticks + f64::from(self.state.spot.place.u & 7) / 8.0;
        let phase = phased - scene.ticks;
        let grid = libm::floor(phased) as i64;
        let sample = |index: i64| scene.swell(place, index as f64 - phase);
        let pair = match self.bob {
            Some((known, pair)) if known == grid => pair,
            Some((known, [_, later])) if known + 1 == grid => [later, sample(grid + 1)],
            _ => [sample(grid), sample(grid + 1)],
        };
        self.bob = Some((grid, pair));
        let share = phased - grid as f64;
        let mix = |a: f64, b: f64| a + (b - a) * share;
        match pair {
            [Some(a), Some(b)] => Some(Swell { height_m: mix(a.height_m, b.height_m), slope: [0, 1].map(|k| mix(a.slope[k], b.slope[k])) }),
            [a, b] => a.or(b),
        }
    }

    fn slid(&self, ticks: f64, pushes: &[Push]) -> ([f64; 2], [f64; 2], [f64; 2]) {
        let age = ((ticks - self.state.tick as f64) / TICK_RATE).max(EARLIEST_S);
        let own = [self.state.velocity_mm_s[0], self.state.velocity_mm_s[2]].map(|mm| f64::from(mm) / 1000.0);
        let (mut away, mut speed) = match self.state.mode {
            Mode::Rest | Mode::Moored => ([0.0; 2], [0.0; 2]),
            Mode::Afloat => (
                [0, 1].map(|k| self.drift[k] * gliding(age, DRIFT_S) + (own[k] - self.drift[k]) * gliding(age, GLIDE_S)),
                [0, 1].map(|k| self.drift[k] * fading(age, DRIFT_S) + (own[k] - self.drift[k]) * fading(age, GLIDE_S)),
            ),
            Mode::Ashore => {
                let lasts = self.kind.glide_s(Mode::Ashore);
                (own.map(|v| v * gliding(age, lasts)), own.map(|v| v * fading(age, lasts)))
            }
            Mode::Airborne => {
                let (flown, rolled) = (age.min(self.lands_s), (age - self.lands_s).max(0.0));
                (own.map(|v| v * (flown + gliding(rolled, SKID_S))), own.map(|v| v * fading(rolled, SKID_S)))
            }
        };
        let lasts = self.kind.glide_s(self.state.mode);
        let mut pushed = [0.0; 2];
        for push in pushes {
            let since = ((ticks - push.ticks) / TICK_RATE).max(0.0);
            for k in 0..2 {
                pushed[k] += push.gained[k] * gliding(since, lasts);
                speed[k] += push.gained[k] * fading(since, lasts);
            }
        }
        for k in 0..2 {
            away[k] += pushed[k];
        }
        (away, speed, pushed)
    }

    fn motion(&mut self, scene: &Scene, pushes: &[Push]) -> Motion {
        if self.state.mode == Mode::Rest && pushes.is_empty() {
            return self.state.motion();
        }
        let age = ((scene.ticks - self.state.tick as f64) / TICK_RATE).max(EARLIEST_S);
        let (away, speed, pushed) = self.slid(scene.ticks, pushes);
        let [du, dv] = self.level.chart(away).map(|m| m * 1000.0);
        let from = self.state.spot;
        let (u, v) = (f64::from(from.place.u) + du, f64::from(from.place.v) + dv);
        let place = Place { face: from.place.face, u: rounded(u), v: rounded(v) };
        let up = self.up_in_body();
        let spin = self.state.spin_mrad_s.map(|mrad| f64::from(mrad) / 1000.0);
        let own_height = f64::from(from.height_mm) / 1000.0;
        let dry = |track: &Track| scene.ground_m(place).unwrap_or(track.floor_m) + own_height - track.floor_m;
        let mut climb = 0.0;
        let (height, turn) = match self.state.mode {
            Mode::Afloat | Mode::Moored => match self.water(scene, place) {
                Some(water) => {
                    let least = scene.ground_m(place).map_or(f64::NEG_INFINITY, |floor| floor + self.kind.extent_m(up) / 2.0);
                    let floating = water.height_m + self.kind.float_offset_m(up) + self.residual_m * fading(age, SETTLE_S);
                    let share = if self.kind == Kind::Log { 0.6 } else { 0.8 };
                    let normal = |slope: [f64; 2]| unit([-slope[0] * share, 1.0, -slope[1] * share]);
                    let leaned = turn::between(normal(self.lean), normal(water.slope));
                    let yaw = turn::of_vector([0.0, spin[1] * gliding(age, YAW_S), 0.0]);
                    (floating.max(least), turn::product(turn::product(leaned, yaw), self.turn))
                }
                None => (dry(&*self), self.turn),
            },
            Mode::Rest | Mode::Ashore => (dry(&*self), turn::product(turn::of_vector(add(scaled(spin, gliding(age, ROLL_S)), self.rolled(pushed))), self.turn)),
            Mode::Airborne => {
                let rise = f64::from(self.state.velocity_mm_s[1]) / 1000.0;
                let turn = turn::product(turn::of_vector(scaled(spin, age.min(self.lands_s))), self.turn);
                let landing = self.landing_m(scene, place);
                if age < self.lands_s {
                    climb = rise - GRAVITY * age;
                    ((own_height + rise * age - 0.5 * GRAVITY * age * age).max(landing), turn)
                } else {
                    (landing, turn)
                }
            }
        };
        Motion { at: point(place.face, [u, v], height), turn: turn::product(self.level.turn(), turn), velocity: self.level.world([speed[0], climb, speed[1]]) }
    }

    fn rolled(&self, pushed: [f64; 2]) -> Vec3 {
        if !self.kind.rolls() {
            return [0.0; 3];
        }
        let whole = scaled([pushed[1], 0.0, -pushed[0]], 1.0 / self.kind.make().radius_m);
        if self.kind.is_round() {
            return whole;
        }
        let axis = turn::turned(self.turn, [0.0, 1.0, 0.0]);
        scaled(axis, dot(whole, axis))
    }
}

pub fn extrapolated(kind: Kind, state: State, scene: &Scene) -> Motion {
    Track::new(kind, state, scene).motion(scene, &[])
}

fn put_varint(out: &mut Vec<u8>, mut value: u32) {
    while value >= 128 {
        out.push(value as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}

fn take_varint(input: &mut &[u8]) -> Option<u32> {
    let mut value = 0u64;
    for shift in 0..5 {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        value |= u64::from(byte & 127) << (7 * shift);
        if byte < 128 {
            return u32::try_from(value).ok();
        }
    }
    None
}

fn put_signed(out: &mut Vec<u8>, value: i32) {
    put_varint(out, ((value << 1) ^ (value >> 31)) as u32);
}

fn take_signed(input: &mut &[u8]) -> Option<i32> {
    let value = take_varint(input)?;
    Some((value >> 1) as i32 ^ -((value & 1) as i32))
}

fn take_word(input: &mut &[u8]) -> Option<u32> {
    let (head, tail) = input.split_first_chunk::<4>()?;
    *input = tail;
    Some(u32::from_le_bytes(*head))
}

fn take_byte(input: &mut &[u8]) -> Option<u8> {
    let (&head, tail) = input.split_first()?;
    *input = tail;
    Some(head)
}

pub fn encode(id: Id, kind: Kind, state: &State, tick: u64, out: &mut Vec<u8>) {
    let home = id.home().unwrap_or_default();
    let away = home.face != state.spot.place.face;
    let origin = if away { Place::default() } else { home.origin() };
    let mode = MODES.iter().position(|mode| *mode == state.mode).unwrap_or(0);
    out.push(kind.index() as u8 | (mode as u8) << 3 | u8::from(away) << 6);
    out.extend_from_slice(&id.0.to_le_bytes());
    put_varint(out, u32::try_from(tick.saturating_sub(state.tick)).unwrap_or(u32::MAX));
    if away {
        out.push(state.spot.place.face);
    }
    put_signed(out, state.spot.place.u.wrapping_sub(origin.u));
    put_signed(out, state.spot.place.v.wrapping_sub(origin.v));
    put_signed(out, state.spot.height_mm);
    out.extend_from_slice(&state.turn.to_le_bytes());
    if state.mode != Mode::Rest {
        state.velocity_mm_s.iter().for_each(|mm| put_signed(out, mm / SPEED_STEP as i32));
        state.spin_mrad_s.iter().for_each(|mrad| put_signed(out, mrad / SPIN_STEP as i32));
    }
}

pub fn decode(input: &mut &[u8], tick: u64) -> Option<(Id, Kind, State)> {
    let flags = take_byte(input)?;
    let kind = *KINDS.get(usize::from(flags & 7))?;
    let mode = *MODES.get(usize::from(flags >> 3 & 7))?;
    let id = Id(take_word(input)?);
    let home = id.home()?;
    let since = tick.checked_sub(u64::from(take_varint(input)?))?;
    let away = flags & 64 != 0;
    let (face, origin) = if away { (take_byte(input)?, Place::default()) } else { (home.face, home.origin()) };
    let place = Place { face, u: origin.u.checked_add(take_signed(input)?)?, v: origin.v.checked_add(take_signed(input)?)? };
    let height_mm = take_signed(input)?;
    let turn = take_word(input)?;
    let mut parts = [0; 6];
    if mode != Mode::Rest {
        for (index, part) in parts.iter_mut().enumerate() {
            let step = (if index < 3 { SPEED_STEP } else { SPIN_STEP }) as i32;
            *part = take_signed(input).filter(|value| value.unsigned_abs() <= 8_000)? * step;
        }
    }
    let span = walk::edge::span_mm();
    let sane = flags < 128 && face < 6 && (0..=span).contains(&place.u) && (0..=span).contains(&place.v) && height_mm.unsigned_abs() < 10_000_000;
    let [x, y, z, a, b, c] = parts;
    sane.then_some((id, kind, State { tick: since, mode, spot: Spot { place, height_mm }, turn, velocity_mm_s: [x, y, z], spin_mrad_s: [a, b, c] }))
}

pub fn is_packet(bytes: &[u8]) -> bool {
    bytes.first() == Some(&TAG) && bytes.len() >= HEADER_BYTES
}

fn begin(epoch: u32, tick: u64, heard: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    out.push(TAG);
    out.extend_from_slice(&epoch.to_le_bytes());
    out.extend_from_slice(&(tick as u32).to_le_bytes());
    out.push(heard);
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub state: State,
    pub settled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Bodies {
    entries: BTreeMap<Id, Entry>,
}

impl Bodies {
    pub fn get(&self, id: Id) -> Option<&Entry> {
        self.entries.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id, &Entry)> {
        self.entries.iter().map(|(id, entry)| (*id, entry))
    }

    pub fn put(&mut self, id: Id, entry: Entry) -> bool {
        let fits = self.entries.len() < MOVED_MAX || self.entries.contains_key(&id);
        if fits {
            self.entries.insert(id, entry);
        }
        fits
    }

    pub fn has_room_for(&self, id: Id) -> bool {
        self.entries.len() < MOVED_MAX || self.entries.contains_key(&id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parcel {
    pub to: u32,
    pub reliable: bool,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct Watch {
    tokens: f64,
    counted_ms: f64,
    awake_ms: f64,
    resting_ms: f64,
    sent: BTreeMap<Id, (State, f64)>,
    owed: BTreeSet<Id>,
}

#[derive(Clone, Debug)]
pub struct Sender {
    epoch: u32,
    peers: BTreeMap<u32, Watch>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    pub peer: u32,
    pub stands: Option<Spot>,
    pub heard_ticks_ago: u8,
}

fn urgency(kind: Kind, state: &State, tick: u64, sent: Option<&(State, f64)>, now_ms: f64) -> f64 {
    let Some((old, at_ms)) = sent else { return 2.0 };
    let age_s = (now_ms - at_ms) / 1000.0;
    let glided = {
        let own = [old.velocity_mm_s[0], old.velocity_mm_s[2]].map(|mm| f64::from(mm) / 1000.0);
        let seconds = tick.saturating_sub(old.tick) as f64 / TICK_RATE;
        let moves = !matches!(old.mode, Mode::Rest | Mode::Moored);
        let level = Level::at(old.spot.place);
        let away = own.map(|v| if moves { v * gliding(seconds, kind.glide_s(old.mode)) } else { 0.0 });
        add(point_of(old.spot), level.world([away[0], 0.0, away[1]]))
    };
    let level = Level::at(state.spot.place);
    let [x, rise, z] = level.local(sub(point_of(state.spot), glided));
    let floats = state.is_afloat();
    let off = libm::hypot(x, z) + if floats { 0.0 } else { rise.abs() };
    let surge = [0, 2].map(|k| f64::from(state.velocity_mm_s[k] - old.velocity_mm_s[k]) / 1000.0);
    let twist = turn::angle(turn::unpack(old.turn), turn::unpack(state.turn)) - if floats { 0.25 } else { 0.03 };
    let error = off + 0.3 * libm::hypot(surge[0], surge[1]) + 0.3 * twist.max(0.0) + if old.mode == state.mode { 0.0 } else { 0.5 };
    if error < ERROR_LEAST && age_s < RESEND_S { 0.0 } else { error + 0.15 * age_s }
}

impl Sender {
    pub fn new(epoch: u32) -> Sender {
        Sender { epoch, peers: BTreeMap::new() }
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub fn open(&mut self, peer: u32, bodies: &Bodies, now_ms: f64) {
        let owed = bodies.iter().filter(|(_, entry)| entry.settled).map(|(id, _)| id).collect();
        self.peers.insert(peer, Watch { tokens: BURST_BYTES, counted_ms: now_ms, awake_ms: f64::NEG_INFINITY, resting_ms: f64::NEG_INFINITY, sent: BTreeMap::new(), owed });
    }

    pub fn close(&mut self, peer: u32) {
        self.peers.remove(&peer);
    }

    pub fn settled(&mut self, id: Id) {
        for watch in self.peers.values_mut() {
            watch.owed.insert(id);
        }
    }

    pub fn packets(&mut self, listener: Listener, now_ms: f64, tick: u64, bodies: &Bodies) -> Vec<Parcel> {
        let epoch = self.epoch;
        let Some(watch) = self.peers.get_mut(&listener.peer) else { return Vec::new() };
        let mut out = Vec::new();
        watch.tokens = (watch.tokens + (now_ms - watch.counted_ms).max(0.0) * BYTES_PER_SECOND / 1000.0).min(BURST_BYTES);
        watch.counted_ms = now_ms;
        let eye = listener.stands.map(point_of);
        let apart = |state: &State| eye.map_or(0.0, |eye| length(sub(eye, point_of(state.spot))));
        if !watch.owed.is_empty() && now_ms - watch.resting_ms >= RESTING_GAP_MS {
            let mut due: Vec<(f64, Id, Entry)> = watch.owed.iter().filter_map(|id| bodies.get(*id).filter(|entry| entry.settled).map(|entry| (apart(&entry.state), *id, *entry))).collect();
            due.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let known: BTreeSet<Id> = due.iter().map(|(_, id, _)| *id).collect();
            watch.owed = known;
            let mut bytes = begin(epoch, tick, listener.heard_ticks_ago);
            for (_, id, entry) in due {
                if bytes.len() + RECORD_BYTES_MAX > RESTING_PACKET_MAX {
                    break;
                }
                encode(id, entry.kind, &entry.state, tick, &mut bytes);
                watch.owed.remove(&id);
                watch.sent.insert(id, (entry.state, now_ms));
            }
            if bytes.len() > HEADER_BYTES {
                watch.resting_ms = now_ms;
                out.push(Parcel { to: listener.peer, reliable: true, bytes });
            }
        }
        let least = DATAGRAM_OVERHEAD + HEADER_BYTES + RECORD_BYTES_MAX;
        if eye.is_none() || now_ms - watch.awake_ms < AWAKE_GAP_MS || watch.tokens < least as f64 {
            return out;
        }
        let mut due: Vec<(f64, Id, Entry)> = bodies
            .iter()
            .filter(|(_, entry)| !entry.settled)
            .filter_map(|(id, entry)| {
                let far = apart(&entry.state);
                let urgent = urgency(entry.kind, &entry.state, tick, watch.sent.get(&id), now_ms);
                (far < INTEREST_M && urgent > 0.0).then_some((urgent / (6.0 + far), id, *entry))
            })
            .collect();
        due.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut bytes = begin(epoch, tick, listener.heard_ticks_ago);
        for (_, id, entry) in due {
            if (bytes.len() + RECORD_BYTES_MAX + DATAGRAM_OVERHEAD) as f64 > watch.tokens {
                break;
            }
            encode(id, entry.kind, &entry.state, tick, &mut bytes);
            watch.sent.insert(id, (entry.state, now_ms));
        }
        if bytes.len() > HEADER_BYTES {
            watch.tokens -= (bytes.len() + DATAGRAM_OVERHEAD) as f64;
            watch.awake_ms = now_ms;
            out.push(Parcel { to: listener.peer, reliable: false, bytes });
        }
        out
    }
}

#[derive(Clone, Debug)]
struct Known {
    kind: Kind,
    state: State,
    acked: f64,
    heard: bool,
    orphan: bool,
    fresh: bool,
    at: Vec3,
    track: Option<Track>,
    pushes: Vec<Push>,
    offset: Vec3,
    rate: Vec3,
    twist: Quat,
    drawn_ticks: Option<f64>,
    presence: f64,
    leaving: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub kind: Kind,
    pub mode: Mode,
    pub motion: Motion,
    pub presence: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Receiver {
    epoch: Option<u32>,
    known: BTreeMap<Id, Known>,
    generation: u64,
    acked: f64,
}

impl Known {
    fn new(kind: Kind, state: State, heard: bool) -> Known {
        Known {
            kind,
            state,
            acked: f64::NEG_INFINITY,
            heard,
            orphan: false,
            fresh: true,
            at: point_of(state.spot),
            track: None,
            pushes: Vec::new(),
            offset: [0.0; 3],
            rate: [0.0; 3],
            twist: turn::NONE,
            drawn_ticks: None,
            presence: 1.0,
            leaving: false,
        }
    }

    fn set(&mut self, state: State, acked: f64) {
        self.state = state;
        self.acked = acked;
        self.at = point_of(state.spot);
        self.fresh = true;
    }

    fn follow(&mut self, scene: &Scene, expired: f64) -> Motion {
        let acked = self.acked.max(expired);
        let is_settled = !self.fresh && self.pushes.iter().all(|push| push.ticks > acked);
        if let Some(track) = self.track.as_mut().filter(|_| is_settled) {
            return track.motion(scene, &self.pushes);
        }
        let before = self.track.as_mut().map(|track| track.motion(scene, &self.pushes));
        self.pushes.retain(|push| push.ticks > acked);
        let kept = self.track.take().filter(|_| !self.fresh);
        self.fresh = false;
        let mut track = kept.unwrap_or_else(|| Track::new(self.kind, self.state, scene));
        let now = track.motion(scene, &self.pushes);
        self.track = Some(track);
        if let Some(before) = before {
            self.offset = add(self.offset, sub(before.at, now.at));
            self.rate = add(self.rate, sub(before.velocity, now.velocity));
            self.twist = turn::product(turn::product(self.twist, before.turn), turn::back(now.turn));
        }
        now
    }

    fn eased(&mut self, seconds: f64) {
        self.twist = turn::shared(self.twist, libm::exp(-TWIST_PER_S * seconds));
        if self.leaving || length(self.offset) > FADE_FROM_M {
            self.leaving = true;
            self.presence -= seconds / FADE_S;
            if self.presence <= 0.0 {
                (self.presence, self.leaving, self.offset, self.rate, self.twist) = (0.0, false, [0.0; 3], [0.0; 3], turn::NONE);
            }
            return;
        }
        self.presence = (self.presence + seconds / FADE_S).min(1.0);
        let pull = add(self.rate, scaled(self.offset, BLEND_PER_S));
        let left = libm::exp(-BLEND_PER_S * seconds);
        let next = scaled(add(self.offset, scaled(pull, seconds)), left);
        self.rate = scaled(sub(self.rate, scaled(pull, BLEND_PER_S * seconds)), left);
        let step = sub(next, self.offset);
        let size = length(step);
        let share = if size > FRAME_STEP_MAX_M { FRAME_STEP_MAX_M / size } else { 1.0 };
        self.offset = add(self.offset, scaled(step, share));
    }
}

impl Receiver {
    pub fn accept(&mut self, bytes: &[u8]) -> bool {
        if !is_packet(bytes) {
            return false;
        }
        let mut input = &bytes[1..];
        let (Some(epoch), Some(tick), Some(heard)) = (take_word(&mut input), take_word(&mut input), take_byte(&mut input)) else { return false };
        let tick = u64::from(tick);
        let mut records = Vec::new();
        while !input.is_empty() {
            let Some(record) = decode(&mut input, tick) else { return false };
            records.push(record);
        }
        match self.epoch {
            Some(known) if epoch < known => return false,
            Some(known) if epoch > known => self.start_over(),
            _ => {}
        }
        self.epoch = Some(epoch);
        let acked = tick as f64 - f64::from(heard);
        self.acked = self.acked.max(acked);
        for (id, kind, state) in records {
            self.learn(id, kind, state, acked);
        }
        true
    }

    pub fn learn(&mut self, id: Id, kind: Kind, state: State, acked: f64) {
        let known = self.known.entry(id).or_insert_with(|| Known::new(kind, state, true));
        if known.fresh && known.heard && known.state == state && known.track.is_none() {
            known.acked = acked;
            return;
        }
        if known.heard && !known.orphan && state.tick <= known.state.tick {
            return;
        }
        (known.heard, known.orphan, known.kind) = (true, false, kind);
        known.set(state, acked);
    }

    pub fn expect(&mut self, id: Id, kind: Kind, state: State) {
        let known = self.known.entry(id).or_insert_with(|| Known::new(kind, state, false));
        if known.orphan {
            (known.heard, known.orphan, known.kind) = (false, false, kind);
            known.pushes.clear();
            known.set(state, f64::NEG_INFINITY);
        }
    }

    pub fn start_over(&mut self) {
        self.known.values_mut().for_each(|known| known.orphan = true);
        self.generation += 1;
        self.acked = 0.0;
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn forget(&mut self, home: ChunkKey) {
        self.known.retain(|id, known| known.heard || id.home() != Some(home));
    }

    pub fn state(&self, id: Id) -> Option<(Kind, State)> {
        self.known.get(&id).filter(|known| !known.orphan).map(|known| (known.kind, known.state))
    }

    pub fn around(&self, eye: Vec3, reach_m: f64) -> Vec<Id> {
        self.known.iter().filter(|(_, known)| !known.orphan && length(sub(known.at, eye)) < reach_m).map(|(id, _)| *id).collect()
    }

    pub fn still(&self, id: Id) -> Option<State> {
        let known = self.known.get(&id)?;
        let calm = known.state.mode == Mode::Rest && !known.fresh && !known.orphan && known.pushes.is_empty();
        (calm && known.offset == [0.0; 3] && known.rate == [0.0; 3] && known.twist == turn::NONE && known.presence == 1.0).then_some(known.state)
    }

    pub fn push(&mut self, id: Id, ticks: f64, gained: Vec3) {
        if let Some(known) = self.known.get_mut(&id) {
            let [x, _, z] = Level::at(known.state.spot.place).local(gained);
            match known.pushes.last_mut().filter(|last| (0.0..1.0).contains(&(ticks - last.ticks))) {
                Some(last) => last.gained = [last.gained[0] + x, last.gained[1] + z],
                None => known.pushes.push(Push { ticks, gained: [x, z] }),
            }
        }
    }

    pub fn draw(&mut self, id: Id, scene: &Scene) -> Option<Drawn> {
        let known = self.known.get_mut(&id).filter(|known| !known.orphan)?;
        let mut motion = known.follow(scene, (scene.ticks - PUSH_KEPT_TICKS).max(self.acked - PUSH_GRACE_TICKS));
        let seconds = known.drawn_ticks.map_or(0.0, |drawn| ((scene.ticks - drawn) / TICK_RATE).clamp(0.0, FRAME_MAX_S));
        known.drawn_ticks = Some(scene.ticks);
        if known.offset != [0.0; 3] || known.rate != [0.0; 3] || known.twist != turn::NONE || known.presence < 1.0 {
            known.eased(seconds);
            if length(known.offset) < 1e-4 && length(known.rate) < 1e-4 && turn::angle(known.twist, turn::NONE) < 1e-4 {
                (known.offset, known.rate, known.twist) = ([0.0; 3], [0.0; 3], turn::NONE);
            }
        }
        motion.at = add(motion.at, known.offset);
        motion.velocity = add(motion.velocity, known.rate);
        motion.turn = turn::product(known.twist, motion.turn);
        Some(Drawn { kind: known.kind, mode: known.state.mode, motion, presence: known.presence })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pusher {
    pub feet: Vec3,
    pub velocity: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shove {
    pub impulse: Vec3,
    pub at: Vec3,
}

struct Touch {
    outward: Vec3,
    at: Vec3,
    overlap: f64,
    top: f64,
}

impl Pusher {
    pub fn of(spot: Spot, velocity_mm_s: [i32; 3]) -> Pusher {
        let level = Level::at(spot.place);
        let [u, up, v] = velocity_mm_s.map(|mm| f64::from(mm) / 1000.0);
        let [x, z] = level.metres([u, v]);
        Pusher { feet: point_of(spot), velocity: level.world([x, up, z]) }
    }

    fn touch(&self, kind: Kind, at: Vec3, turn: Quat) -> Option<Touch> {
        let up = unit(self.feet);
        let make = kind.make();
        let radius = if kind == Kind::Crate { make.radius_m * 1.12 } else { make.radius_m };
        let half = (make.length_m / 2.0 - if kind == Kind::Crate { radius } else { make.radius_m }).max(0.0);
        let axis = turn::turned(turn, [0.0, 1.0, 0.0]);
        let away = sub(at, self.feet);
        if length(away) > kind.reach_m() + 3.0 {
            return None;
        }
        let flat = |v: Vec3| sub(v, scaled(up, dot(v, up)));
        let (from, along) = (flat(away), flat(axis));
        let share = dot(along, along);
        let slide = if share > 1e-6 { (-dot(from, along) / share).clamp(-half, half) } else { 0.0 };
        let nearest = add(away, scaled(axis, slide));
        let (level, height) = (flat(nearest), dot(nearest, up));
        let distance = length(level);
        let overlap = f64::from(walk::RADIUS_MM) / 1000.0 + radius - distance;
        let steep = share < 0.25;
        let reach = if steep { make.length_m / 2.0 } else { radius };
        if overlap <= 0.0 || height + reach < 0.03 || height - reach > f64::from(walk::TALL_MM) / 1000.0 {
            return None;
        }
        let outward = if distance > 1e-3 { scaled(level, 1.0 / distance) } else { unit(flat(self.velocity)) };
        Some(Touch { outward, at: add(self.feet, nearest), overlap, top: height + reach })
    }
}

pub fn shove(kind: Kind, motion: &Motion, spin: Vec3, walker: &Pusher, seconds: f64) -> Option<Shove> {
    let touch = walker.touch(kind, motion.at, motion.turn)?;
    let own = add(motion.velocity, cross(spin, sub(touch.at, motion.at)));
    let speed = length(walker.velocity);
    let walked = if speed > PUSH_SPEED_MAX_M_S { scaled(walker.velocity, PUSH_SPEED_MAX_M_S / speed) } else { walker.velocity };
    let pressed = (touch.overlap * PRESS_PER_S).min(PRESS_MAX_M_S);
    let wanted = dot(walked, touch.outward).max(0.0) + pressed - dot(own, touch.outward);
    if wanted <= 0.0 {
        return None;
    }
    let share = if touch.top < f64::from(walk::KNEE_MM) / 1000.0 { 0.35 } else { 1.0 };
    let impulse = (kind.make().mass_kg * wanted).min(PUSH_MAX_N * share * seconds);
    Some(Shove { impulse: scaled(touch.outward, impulse), at: touch.at })
}

pub fn holds_still(kind: Kind, state: &State, shove: &Shove, seconds: f64) -> bool {
    if state.is_afloat() {
        return false;
    }
    let axis = turn::turned(state.motion().turn, [0.0, 1.0, 0.0]);
    let along = dot(unit(shove.impulse), axis).abs();
    let friction = match kind {
        Kind::Coconut | Kind::Buoy => 0.08,
        Kind::Barrel | Kind::Log => 0.1 + 0.45 * along,
        Kind::Crate => 0.55,
    };
    length(shove.impulse) <= friction * kind.make().mass_kg * GRAVITY * seconds
}

pub fn relief(walker: Spot, bodies: impl IntoIterator<Item = (Kind, Motion)>) -> [i32; 2] {
    let level = Level::at(walker.place);
    let pusher = Pusher::of(walker, [0; 3]);
    let mut out = [0.0; 3];
    for (kind, motion) in bodies {
        if let Some(touch) = pusher.touch(kind, motion.at, motion.turn).filter(|touch| touch.top > f64::from(walk::KNEE_MM) / 1000.0) {
            let mass = kind.make().mass_kg;
            out = sub(out, scaled(touch.outward, touch.overlap * mass / (mass + WALKER_KG)));
        }
    }
    let size = length(out) * 1000.0;
    let share = if size > RELIEF_MAX_MM { RELIEF_MAX_MM / size } else { 1.0 };
    let [x, _, z] = level.local(scaled(out, share * 1000.0));
    level.chart([x, z]).map(rounded)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    room_ms: f64,
    spot: Spot,
    at: Vec3,
}

#[derive(Clone, Debug, Default)]
pub struct Playout {
    steps: VecDeque<Step>,
    play_ms: Option<f64>,
    held: bool,
}

impl Playout {
    pub fn hear(&mut self, room_ms: f64, spot: Spot, now_ms: f64) -> bool {
        let span = walk::edge::span_mm();
        let known = spot.place.face < 6 && (0..=span).contains(&spot.place.u) && (0..=span).contains(&spot.place.v) && spot.height_mm.unsigned_abs() < 10_000_000;
        let newer = self.steps.back().is_none_or(|last| room_ms > last.room_ms);
        if !known || !newer || !room_ms.is_finite() || !(0.0..=now_ms + 1_000.0).contains(&room_ms) {
            return false;
        }
        let at = point_of(spot);
        if let Some(last) = self.steps.back() {
            let seconds = (room_ms - last.room_ms) / 1000.0;
            if length(sub(at, last.at)) > TELEPORT_M_S * seconds + TELEPORT_SLACK_M {
                self.steps.clear();
            }
        }
        if self.steps.len() >= STEPS_KEPT {
            self.steps.pop_front();
        }
        self.steps.push_back(Step { room_ms, spot, at });
        true
    }

    pub fn stands(&self) -> Option<Spot> {
        self.steps.back().map(|step| step.spot)
    }

    pub fn advance(&mut self, delta_ms: f64) -> Option<Pusher> {
        let newest = self.steps.back()?.room_ms;
        let target = newest - PLAYOUT_MS;
        let near = self.play_ms.filter(|play| (play - target).abs() < PLAYOUT_SLIP_MS);
        self.held &= near.is_some_and(|play| play > target);
        let play = match near {
            Some(play) if self.held => play,
            Some(play) => play + delta_ms * (1.0 + ((target - play) / 1000.0).clamp(-0.1, 0.1)),
            None => target,
        };
        self.held |= play >= newest;
        let play = play.min(newest);
        self.play_ms = Some(play);
        while self.steps.get(1).is_some_and(|next| next.room_ms <= play) {
            self.steps.pop_front();
        }
        let from = *self.steps.front()?;
        let Some(to) = self.steps.get(1).copied().filter(|to| to.room_ms - from.room_ms < STEP_GAP_MS && play >= from.room_ms) else {
            return Some(Pusher { feet: from.at, velocity: [0.0; 3] });
        };
        let gap = to.room_ms - from.room_ms;
        let feet = add(from.at, scaled(sub(to.at, from.at), (play - from.room_ms) / gap));
        if self.held {
            return Some(Pusher { feet, velocity: [0.0; 3] });
        }
        let velocity = scaled(sub(to.at, from.at), 1000.0 / gap);
        let speed = length(velocity);
        let kept = if speed > PUSH_SPEED_MAX_M_S { scaled(velocity, PUSH_SPEED_MAX_M_S / speed) } else { velocity };
        Some(Pusher { feet, velocity: kept })
    }

    pub fn heard_ticks_ago(&self, tick: u64) -> u8 {
        let played = self.play_ms.map_or(0.0, |ms| ms * TICK_RATE / 1000.0);
        (tick as f64 - played).clamp(0.0, 255.0) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walked {
    pub peer: u32,
    pub room_ms: f64,
    pub spot: Spot,
}

#[derive(Clone, Debug, Default)]
pub struct Post {
    pub epoch: u32,
    pub opened: Vec<u32>,
    pub closed: Vec<u32>,
    pub walked: Vec<Walked>,
    pub arrived: Vec<Vec<u8>>,
    pub leaving: Vec<Parcel>,
}

fn gentle(ground: &dyn Ground, place: Place) -> bool {
    let rise = |du: i32, dv: i32| ground.height_mm(place.moved(du, dv)).saturating_sub(ground.height_mm(place.moved(-du, -dv))).saturating_abs();
    rise(500, 0) < 350 && rise(0, 500) < 350
}

pub fn laid(kind: Kind, place: Place, yaw: u32, ground: &dyn Ground) -> State {
    let make = kind.make();
    let level = Level::at(place);
    let angle = f64::from(yaw & 0xffff) * TAU / 65_536.0;
    let heading = [libm::cos(angle), libm::sin(angle)];
    let height = |away: [f64; 2]| {
        let [du, dv] = level.chart(away).map(|m| rounded(m * 1000.0));
        let there = ground.height_mm(place.moved(du, dv));
        f64::from(if there == OFF_FACE_MM { ground.height_mm(place) } else { there }) / 1000.0
    };
    let middle = height([0.0; 2]);
    let (half, wide) = (make.length_m / 2.0, make.radius_m);
    let ends = [half, -half].map(|reach| height(heading.map(|c| c * reach)));
    let sides = [wide, -wide].map(|reach| height([-heading[1] * reach, heading[0] * reach]));
    let along = unit([heading[0] * 2.0 * half, ends[0] - ends[1], heading[1] * 2.0 * half]);
    let across = unit([-heading[1] * 2.0 * wide, if kind == Kind::Crate { sides[0] - sides[1] } else { 0.0 }, heading[0] * 2.0 * wide]);
    let out = cross(across, along);
    let out = if out[1] < 0.0 { scaled(out, -1.0) } else { out };
    let side = cross(along, unit(sub(out, scaled(along, dot(out, along)))));
    let forward = cross(side, along);
    let turn = turn::from_axes(side, along, forward);
    let support = if kind.is_round() { middle } else { middle.max((ends[0] + ends[1]) / 2.0) };
    State { tick: 0, mode: Mode::Rest, spot: Spot { place, height_mm: rounded((support + wide) * 1000.0) }, turn: turn::pack(turn), velocity_mm_s: [0; 3], spin_mrad_s: [0; 3] }
}

fn moored(kind: Kind, place: Place, yaw: u32) -> State {
    let angle = f64::from(yaw & 0xffff) * TAU / 65_536.0;
    let spun = turn::of_vector([0.0, angle, 0.0]);
    let turn = if kind == Kind::Buoy { spun } else { turn::product(spun, turn::of_vector([0.0, 0.0, 2.0 * FRAC_PI_4])) };
    let offset = kind.float_offset_m(turn::turned_back(turn, [0.0, 1.0, 0.0]));
    State { tick: 0, mode: Mode::Moored, spot: Spot { place, height_mm: rounded(offset * 1000.0) }, turn: turn::pack(turn), velocity_mm_s: [0; 3], spin_mrad_s: [0; 3] }
}

pub fn litter(seed: u64, home: ChunkKey, ground: &dyn Ground) -> Vec<(Id, Kind, State)> {
    let salt = mix3(seed as i32, (seed >> 32) as i32, SALT) as i32;
    let lot = mix3(i32::from(home.face), home.i, home.j) as i32;
    let mut found: Vec<(Id, Kind, State)> = Vec::new();
    for index in 0..DRY_CANDIDATES + 2 {
        let dice = |side: i32| mix3(salt, lot, index as i32 * 8 + side);
        let within = |side: i32| MARGIN_MM + (dice(side) % (CHUNK_MM - 2 * MARGIN_MM) as u32) as i32;
        let place = home.origin().moved(within(0), within(1));
        let height = ground.height_mm(place);
        if height == OFF_FACE_MM || found.iter().any(|(_, _, state)| state.spot.place.distance2(&place) < APART_MM * APART_MM) {
            continue;
        }
        let roll = dice(2) % 100;
        let dry = index < DRY_CANDIDATES;
        let kind = match (dry, index - index.min(DRY_CANDIDATES), roll) {
            (true, _, 0..34) => Kind::Log,
            (true, _, 34..48) => Kind::Barrel,
            (true, _, 48..62) => Kind::Crate,
            (true, _, 62..84) => Kind::Coconut,
            (false, 0, 0..14) => Kind::Buoy,
            (false, 1, 0..8) => Kind::Barrel,
            (false, 1, 8..16) => Kind::Log,
            (false, 1, 16..22) => Kind::Coconut,
            _ => continue,
        };
        let fits = match (dry, kind) {
            (true, _) => (450..=1_700).contains(&height) && gentle(ground, place),
            (false, Kind::Buoy) => (-6_000..=-1_800).contains(&height),
            (false, _) => (-1_800..=-900).contains(&height),
        };
        if let Some(id) = Id::new(home, index).filter(|_| fits) {
            let state = if dry { laid(kind, place, dice(3), ground) } else { moored(kind, place, dice(3)) };
            found.push((id, kind, state));
        }
    }
    found
}

#[cfg(test)]
mod tests;
