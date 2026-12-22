use super::gpu::{SOLVE_WGSL, TEXELS, Texel};
use super::grid::{BELL_SHARE, Cast, Frame, cast, normals_of};
use super::place::{CORNERS, SoftKind, SoftThing, cloth, jelly, soft_key};
use super::scene::{FAR_BELOW_M, FLUTTER, PATCH_SIDE, PUSHERS, at as column, beat_of, blown_mps, drifting_at, give_of, gust_phases, patch_height, washed};
use super::tests::{constant, net_between};
use crate::planet_living::chart::{Chart, Fine};
use crate::planet_living::ground::PlanetGround;
use crate::planet_water::world_clock::WorldClockNow;
use bevy::math::{DVec3, Vec2, Vec3, Vec4};
use jayzee_world::clock::{TICKS_PER_SECOND, WorldClock};
use jayzee_world::place::{Ground, Place, Spot};
use jayzee_world::weather::Front;

const SUBSTEPS: usize = 5;
const STEPS_PER_S: usize = 60;
const STEP_S: f32 = 0.016666667;
const LINK_TURNS: usize = 12;
const GRAVITY: f32 = 9.81;
const AIR_PUSH: f32 = 1.3;
const AIR_PUSH_MOST: f32 = 160.0;
const AIR_DRAG: f32 = 0.12;
const NET_SOLIDITY: f32 = 0.16;
const JELLY_AIR: f32 = 0.05;
const WATER_PUSH: f32 = 60.0;
const WATER_DRAG: f32 = 6.0;
const BUOYANCY: f32 = 0.97;
const OWN_DAMPING: f32 = 0.35;
const JELLY_DAMPING: f32 = 3.2;
const SPEED_MOST: f32 = 9.0;
const TETHER_SLACK: f32 = 1.02;
const TETHER_EXTRA_M: f32 = 0.004;
const SKIN_M: f32 = 0.012;
const GRIP: f32 = 0.55;
const WET_IN: f32 = 3.0;
const WET_RAIN: f32 = 0.15;
const WET_OUT: f32 = 0.012;
const WET_WEIGHT: f32 = 0.6;
const FLAT_HALF_M: f32 = 3.0;
const SIDE: usize = 12;
pub(super) const CHART: Chart = Chart { centre: DVec3::ZERO, radius_m: 63_600.0 };
pub(super) const HERE: Place = Place { face: 4, u: 30_000_000, v: 52_000_000 };

fn link_pairs(side: usize, wraps: bool, turn: usize) -> Vec<[usize; 2]> {
    let (across, down): (i32, i32) = [(1, 0), (0, 1), (1, 1), (-1, 1), (2, 0), (0, 2)][turn / 2];
    let reach = across.abs().max(down) as usize;
    let mut pairs = Vec::new();
    for row in 0..side {
        for column in 0..side {
            let along = if across == 0 { row } else { column };
            if along / reach % 2 != turn % 2 || row + down as usize >= side {
                continue;
            }
            let (a, b) = (column + (-across).max(0) as usize, column + across.max(0) as usize);
            if !wraps && (a >= side || b >= side) {
                continue;
            }
            pairs.push([row * side + a % side, (row + down as usize) * side + b % side]);
        }
    }
    pairs
}

pub(super) type Row = [Texel; TEXELS];

pub(super) struct Twin {
    pub(super) row: Row,
    pub(super) at: Vec<Vec4>,
    pub(super) last: Vec<Vec4>,
    pub(super) home: Vec<Vec4>,
    velocity: Vec<Vec3>,
    pairs: Vec<Vec<[usize; 2]>>,
    side: usize,
    wraps: bool,
}

pub(super) fn three(texel: Texel) -> Vec3 {
    Vec4::from_array(texel).truncate()
}

fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn still_row(kind: SoftKind, cast: &Cast, half_m: f32) -> Row {
    let mut row = [[0.0; 4]; TEXELS];
    row[column::ORIGIN][3] = kind.index() as f32;
    row[column::GRID] = [cast.spacing.x, cast.spacing.y, 0.0, f32::from(u8::from(cast.wraps))];
    row[column::WIND][3] = FLUTTER;
    row[column::SEA][0] = FAR_BELOW_M;
    row[column::SLOPE][2] = half_m;
    let [stretch, shear, bend] = give_of(kind);
    row[column::STUFF] = [stretch, shear, bend, 0.0];
    for (index, pin) in cast.pins.iter().enumerate() {
        row[column::PINS + index] = [pin.column as f32, pin.row as f32, f32::from(u8::from(pin.holds)), 0.0];
    }
    row
}

impl Twin {
    pub(super) fn new(row: Row, cast: Cast) -> Twin {
        let at: Vec<Vec4> = cast.home.iter().map(|home| home.truncate().extend(0.0)).collect();
        let pairs = (0..LINK_TURNS).map(|turn| link_pairs(cast.side, cast.wraps, turn)).collect();
        Twin { row, velocity: vec![Vec3::ZERO; at.len()], last: at.clone(), at, pairs, side: cast.side, wraps: cast.wraps, home: cast.home }
    }

    fn is_kind(&self, kind: SoftKind) -> bool {
        self.row[column::ORIGIN][3] == kind.index() as f32
    }

    pub(super) fn is_held(&self, index: usize) -> bool {
        let w = self.home[index].w;
        w < 0.0 && self.row[column::PINS + (-w - 0.5) as usize][2] > 0.5
    }

    pub(super) fn water_depth(&self, at: Vec3) -> f32 {
        self.row[column::SEA][0] + self.row[column::SLOPE][0] * at.x + self.row[column::SLOPE][1] * at.z - at.y
    }

    fn flutter(&self, at: Vec3) -> Vec3 {
        let (wind, gust) = (three(self.row[column::WIND]), self.row[column::GUST]);
        let ahead = wind.normalize_or(Vec3::X);
        let aside = Vec3::Y.cross(ahead).normalize_or(Vec3::Z);
        let along = at.dot(ahead);
        let a = (gust[0] + along * 1.5325 + at.dot(aside) * 0.9).sin();
        let b = (gust[1] + along * 3.696 - at.y * 2.3).sin();
        let c = (gust[2] + along * 7.57 + at.y * 3.1).sin();
        (aside * (a * 0.6 + b * 0.4) + Vec3::Y * (b * 0.35 + c * 0.25) + ahead * (a * c * 0.3)) * (wind.length() * self.row[column::WIND][3])
    }

    fn push(&mut self, h: f32) {
        let air_push = if self.wraps { JELLY_AIR } else { AIR_PUSH * if self.is_kind(SoftKind::Net) { NET_SOLIDITY } else { 1.0 } };
        let damping = if self.wraps { JELLY_DAMPING } else { OWN_DAMPING };
        let [_, sea_x, sea_y, sea_z] = self.row[column::SEA];
        let (wind, motion) = (three(self.row[column::WIND]), three(self.row[column::MOTION]));
        let normals = normals_of(&self.at, self.side, self.wraps);
        for (index, n) in normals.into_iter().enumerate() {
            if self.is_held(index) {
                self.velocity[index] = Vec3::ZERO;
                continue;
            }
            let (at, wet) = (self.at[index].truncate(), self.at[index].w);
            let sunk = smoothstep(-0.02, 0.05, self.water_depth(at));
            let dry = 1.0 - sunk;
            let mut v = self.velocity[index] - Vec3::Y * (GRAVITY * (1.0 - BUOYANCY * sunk) * h);

            let blown = wind + self.flutter(at) - motion - v;
            let square_on = blown.dot(n);
            let gale = air_push / (1.0 + wet * WET_WEIGHT) * square_on * square_on;
            let eased = gale / (1.0 + gale / AIR_PUSH_MOST) / square_on.abs().max(0.05);
            v += n * (square_on * (1.0 - (-eased * h * dry).exp()));
            v += (blown - n * square_on) * (1.0 - (-AIR_DRAG * air_push * blown.length() * h * dry).exp());

            let stream = Vec3::new(sea_x, sea_y, sea_z) - motion - v;
            let stream_on = stream.dot(n);
            v += n * (stream_on * (1.0 - (-WATER_PUSH * stream_on.abs() * h * sunk).exp()));
            v += (stream - n * stream_on) * (1.0 - (-(WATER_DRAG * stream.length() + 1.0) * h * sunk).exp());
            self.velocity[index] = v * (-damping * h).exp();
        }
    }

    fn knock(&mut self) {
        let [x, y, z, reach] = self.row[column::KNOCK];
        if reach <= 0.0 {
            return;
        }
        let kick = three(self.row[column::KICK]);
        for index in (0..self.at.len()).filter(|index| !self.is_held(*index)).collect::<Vec<_>>() {
            let away = self.at[index].truncate() - Vec3::new(x, y, z);
            self.velocity[index] += kick * (-away.length_squared() / (reach * reach)).exp();
        }
    }

    fn rest(&self, [a, b]: [usize; 2]) -> f32 {
        if self.wraps {
            return (self.home[b] - self.home[a]).truncate().length();
        }
        let side = self.side;
        let apart = Vec2::new((b % side) as f32 - (a % side) as f32, (b / side) as f32 - (a / side) as f32);
        (apart * self.spacing()).length()
    }

    fn spacing(&self) -> Vec2 {
        Vec2::new(self.row[column::GRID][0], self.row[column::GRID][1])
    }

    fn link(&mut self, h: f32) {
        for turn in 0..LINK_TURNS {
            let give = self.row[column::STUFF][turn / 4] / (h * h);
            for pair in 0..self.pairs[turn].len() {
                let [a, b] = self.pairs[turn][pair];
                let share = |held: bool| if held { 0.0 } else { 1.0 };
                let (share_a, share_b) = (share(self.is_held(a)), share(self.is_held(b)));
                let apart = (self.at[b] - self.at[a]).truncate();
                let size = apart.length();
                if share_a + share_b == 0.0 || size < 1e-6 {
                    continue;
                }
                let pull = (apart * ((size - self.rest([a, b])) / (size * (share_a + share_b + give)))).extend(0.0);
                self.at[a] += pull * share_a;
                self.at[b] -= pull * share_b;
            }
        }
    }

    fn goal(&self, index: usize) -> Vec3 {
        let home = self.home[index].truncate();
        if !self.is_kind(SoftKind::Drifting) {
            return home;
        }
        let beat = self.row[column::STUFF][3];
        let down = (index / self.side) as f32 / (self.side - 1) as f32;
        let rim = smoothstep(0.1, BELL_SHARE, down);
        let tail = smoothstep(BELL_SHARE, 1.0, down);
        let squeeze = beat * rim * (0.24 + (0.1 - 0.24) * tail);
        Vec3::new(home.x * (1.0 - squeeze), home.y - beat * self.spacing().x * 0.12 * rim, home.z * (1.0 - squeeze))
    }

    fn out_of_the_way(&self, mut p: Vec3) -> Vec3 {
        for pusher in 0..PUSHERS {
            let [x, y, z, radius] = self.row[column::PUSHERS + pusher * 2];
            if radius <= 0.0 {
                continue;
            }
            let tall = self.row[column::PUSHERS + pusher * 2 + 1][0];
            let spine = Vec3::new(x, p.y.clamp(y + radius, y + (tall - radius).max(radius)), z);
            let away = p - spine;
            if away.length() < radius {
                p = spine + away.normalize_or(Vec3::X) * radius;
            }
        }
        p
    }

    fn settle(&mut self, before: &[Vec4]) {
        let half_m = self.row[column::SLOPE][2];
        let patch: [f32; PATCH_SIDE * PATCH_SIDE] = std::array::from_fn(|index| self.row[column::PATCH + index / 4][index % 4]);
        for index in 0..self.at.len() {
            if self.is_held(index) {
                continue;
            }
            let mut p = self.at[index].truncate();
            if self.wraps {
                p = p.lerp(self.goal(index), self.home[index].w);
            }
            p = self.out_of_the_way(p);
            let floor = patch_height(&patch, half_m, p.x, p.z) + SKIN_M;
            if p.y < floor {
                p = Vec3::new(p.x + (before[index].x - p.x) * GRIP, floor, p.z + (before[index].z - p.z) * GRIP);
            }
            for (knot, most) in self.tethers(index) {
                let away = p - knot;
                let size = away.length();
                if size > most {
                    p = knot + away * (most / size);
                }
            }
            self.at[index] = p.extend(self.at[index].w);
        }
    }

    fn tethers(&self, index: usize) -> impl Iterator<Item = (Vec3, f32)> + use<> {
        let side = self.side;
        let here = Vec2::new((index % side) as f32, (index / side) as f32);
        let ties: [Option<(Vec3, f32)>; CORNERS] = std::array::from_fn(|corner| {
            let [across, down, holds, _] = self.row[column::PINS + corner];
            let knot = self.home[down as usize * side + across as usize].truncate();
            (!self.wraps && holds > 0.5).then(|| (knot, ((here - Vec2::new(across, down)) * self.spacing()).length() * TETHER_SLACK + TETHER_EXTRA_M))
        });
        ties.into_iter().flatten()
    }

    fn soak(&mut self) {
        let rain = self.row[column::SLOPE][3];
        for index in 0..self.at.len() {
            let sunk = self.water_depth(self.at[index].truncate()) > 0.0;
            let wet = self.at[index].w;
            let wanted = if sunk { 1.0 } else { rain };
            let rate = if sunk { WET_IN } else if wanted > wet { WET_RAIN } else { WET_OUT };
            self.at[index].w = wet + (wanted - wet) * (1.0 - (-rate * STEP_S).exp());
        }
    }

    pub(super) fn run(&mut self, steps: usize) {
        let h = STEP_S / SUBSTEPS as f32;
        self.knock();
        for _ in 0..steps {
            self.last.clone_from(&self.at);
            for _ in 0..SUBSTEPS {
                self.push(h);
                let before = self.at.clone();
                for index in 0..self.at.len() {
                    let next = if self.is_held(index) { self.home[index].truncate() } else { self.at[index].truncate() + self.velocity[index] * h };
                    self.at[index] = next.extend(self.at[index].w);
                }
                self.link(h);
                self.settle(&before);
                for index in 0..self.at.len() {
                    self.velocity[index] = ((self.at[index] - before[index]).truncate() / h).clamp_length_max(SPEED_MOST);
                }
            }
            self.soak();
        }
    }

    fn strains(&self) -> Vec<f32> {
        self.pairs[..4].iter().flatten().map(|pair| (self.at[pair[1]] - self.at[pair[0]]).truncate().length() / self.rest(*pair) - 1.0).collect()
    }

    fn blow(&mut self, wind: Vec3, gust: [f32; 3]) {
        self.row[column::WIND][..3].copy_from_slice(&wind.to_array());
        self.row[column::GUST][..3].copy_from_slice(&gust);
    }

    fn off_shape(&self) -> f32 {
        let bell = (BELL_SHARE * (self.side - 1) as f32) as usize * self.side;
        self.at[..bell].iter().zip(&self.home).map(|(at, home)| (*at - *home).truncate().length()).sum::<f32>() / bell as f32
    }
}

pub(super) fn sheet_of(kind: SoftKind, ground: &PlanetGround, at: Place) -> SoftThing {
    (0..200u32).filter_map(|dice| cloth(ground, soft_key(at.chunk(), 0), at, dice)).find(|thing| thing.kind == kind).expect("the ground is flat enough for every kind")
}

fn stormy(step: usize) -> WorldClockNow {
    let ticks = step as f64 / STEPS_PER_S as f64 * f64::from(TICKS_PER_SECOND);
    WorldClockNow { clock: WorldClock { seed: 9, tick: 40_000 + ticks as u64 }, fraction: ticks.fract(), front: Front::steady(3) }
}

fn ten_minutes_of_storm(thing: &SoftThing, mean_most: f32) {
    let kind = thing.kind;
    let root = Fine::of(thing.root);
    let frame = Frame::at(&CHART, root);
    let hung = cast(&CHART, &frame, thing, SIDE);
    let mut twin = Twin::new(still_row(kind, &hung, FLAT_HALF_M), hung);
    let mut fastest = 0.0f32;
    let mut moved = 0.0f32;
    for step in 0..10 * 60 * STEPS_PER_S {
        let now = stormy(step);
        let wind = blown_mps(&now, &CHART, &frame, root);
        fastest = fastest.max(wind.length());
        let was = twin.at[SIDE * SIDE / 2 + SIDE / 2];
        twin.blow(wind, gust_phases(now.seconds()));
        twin.run(1);
        moved = moved.max((twin.at[SIDE * SIDE / 2 + SIDE / 2] - was).truncate().length());
        assert!(twin.at.iter().all(|at| at.is_finite()), "{kind:?} blew up at step {step}");
        for index in (0..twin.at.len()).filter(|index| !twin.is_held(*index)) {
            for (knot, most) in twin.tethers(index) {
                let far = (twin.at[index].truncate() - knot).length();
                assert!(far <= most * 1.05 + 0.01, "{kind:?} node {index} is {far} m from a knot that lets it {most} m away at step {step}");
            }
        }
        if step % STEPS_PER_S == 0 {
            let strains = twin.strains();
            let mean = strains.iter().map(|strain| strain.abs()).sum::<f32>() / strains.len() as f32;
            let worst = strains.iter().copied().fold(0.0, f32::max);
            assert!(worst < 0.35 && mean < mean_most, "{kind:?} at step {step}: links stretch {worst} at most and {mean} on average");
        }
    }
    assert!(fastest > 8.0, "that was no storm: {fastest} m/s");
    assert!(moved > 0.001, "{kind:?} hung still in a storm");
}

fn a_jelly_through_ten_minutes_of_storm(kind: SoftKind) {
    let is_afloat = kind == SoftKind::Drifting;
    let depth_m = if is_afloat { -3.0 } else { 0.2 };
    let ground = PlanetGround::sampled(move |_, _, _| depth_m);
    let thing = jelly(kind, soft_key(HERE.chunk(), 2), Spot { place: HERE, height_mm: ground.height_mm(HERE) }, 77);
    let seat = |now: &WorldClockNow| if is_afloat { drifting_at(&thing, now, &ground) } else { Fine::of(thing.root) };
    let shape = cast(&CHART, &Frame::at(&CHART, seat(&stormy(0))), &thing, SIDE);
    let (radius, arms) = (shape.spacing.x, shape.spacing.y);
    let mut twin = Twin::new(still_row(kind, &shape, radius + arms + 0.3), shape);
    twin.row[column::SLOPE][3] = 1.0;
    let mut was = Frame::at(&CHART, seat(&stormy(0))).origin;
    let mut moved = 0.0f32;
    for step in 0..10 * 60 * STEPS_PER_S {
        let now = stormy(step);
        let spot = seat(&now);
        let frame = Frame::at(&CHART, spot);
        twin.blow(blown_mps(&now, &CHART, &frame, spot), gust_phases(now.seconds()));
        let motion = frame.turned((frame.origin - was) / f64::from(STEP_S)).clamp_length_max(3.0);
        was = frame.origin;
        if is_afloat {
            let (sea, slope) = washed(&now, &CHART, &frame, spot, spot.height);
            twin.row[column::SEA] = sea;
            twin.row[column::SLOPE][..2].copy_from_slice(&slope);
            twin.row[column::MOTION] = motion.extend(0.0).to_array();
            let floor = (f64::from(ground.height_mm(HERE)) - spot.height) as f32 / 1000.0;
            twin.row[column::PATCH..column::PUSHERS].fill([floor; 4]);
        }
        twin.row[column::STUFF][3] = beat_of(&thing, now.seconds());
        let middle = twin.at[SIDE * SIDE / 2];
        twin.run(1);
        moved = moved.max((twin.at[SIDE * SIDE / 2] - middle).truncate().length());
        let reach = twin.at.iter().map(|at| at.truncate().length()).fold(0.0, f32::max);
        assert!(twin.at.iter().all(|at| at.is_finite()) && reach < (radius + arms) * 2.5 + 0.2, "{kind:?} is spread over {reach} m at step {step}");
        let off = twin.off_shape();
        assert!(off < radius * 2.0, "the bell of {kind:?} is {off} m off its shape at step {step}");
    }
    assert!(moved > 1e-5, "{kind:?} lay still in a storm");
    assert!(twin.at.iter().all(|at| at.w > 0.9), "{kind:?} is dry after ten minutes of rain");
    twin.blow(Vec3::ZERO, [0.0; 3]);
    twin.row[column::SEA][1..].fill(0.0);
    twin.row[column::SLOPE][..2].fill(0.0);
    twin.row[column::MOTION] = [0.0; 4];
    twin.row[column::STUFF][3] = 0.0;
    twin.run(20 * STEPS_PER_S);
    let off = twin.off_shape();
    assert!(off < radius * 0.35, "{kind:?} is still {off} m off its shape in the calm after the storm");
}

#[test]
fn an_awning_keeps_its_size_through_ten_minutes_of_storm() {
    ten_minutes_of_storm(&sheet_of(SoftKind::Awning, &PlanetGround::sampled(|_, _, _| 2.0), HERE), 0.06);
}

#[test]
fn a_sail_keeps_its_size_through_ten_minutes_of_storm() {
    ten_minutes_of_storm(&sheet_of(SoftKind::Sail, &PlanetGround::sampled(|_, _, _| 2.0), HERE), 0.06);
}

#[test]
fn a_flag_keeps_its_size_through_ten_minutes_of_storm() {
    ten_minutes_of_storm(&sheet_of(SoftKind::Flag, &PlanetGround::sampled(|_, _, _| 2.0), HERE), 0.06);
}

#[test]
fn a_net_keeps_its_size_through_ten_minutes_of_storm() {
    ten_minutes_of_storm(&net_between(&PlanetGround::sampled(|_, _, _| 2.0), HERE), 0.12);
}

#[test]
fn a_stranded_jelly_keeps_its_shape_through_ten_minutes_of_storm() {
    a_jelly_through_ten_minutes_of_storm(SoftKind::Stranded);
}

#[test]
fn a_drifting_jelly_keeps_its_shape_through_ten_minutes_of_storm() {
    a_jelly_through_ten_minutes_of_storm(SoftKind::Drifting);
}

#[test]
fn the_twin_uses_the_constants_of_the_shader() {
    for (name, value) in [("SUBSTEPS", SUBSTEPS), ("LINK_TURNS", LINK_TURNS)] {
        assert_eq!(constant(SOLVE_WGSL, name), value as f64, "{name}");
    }
    for (name, value) in [
        ("STEP_S", STEP_S),
        ("GRAVITY", GRAVITY),
        ("AIR_PUSH", AIR_PUSH),
        ("AIR_PUSH_MOST", AIR_PUSH_MOST),
        ("AIR_DRAG", AIR_DRAG),
        ("NET_SOLIDITY", NET_SOLIDITY),
        ("JELLY_AIR", JELLY_AIR),
        ("WATER_PUSH", WATER_PUSH),
        ("WATER_DRAG", WATER_DRAG),
        ("BUOYANCY", BUOYANCY),
        ("OWN_DAMPING", OWN_DAMPING),
        ("JELLY_DAMPING", JELLY_DAMPING),
        ("SPEED_MOST", SPEED_MOST),
        ("TETHER_SLACK", TETHER_SLACK),
        ("TETHER_EXTRA_M", TETHER_EXTRA_M),
        ("SKIN_M", SKIN_M),
        ("GRIP", GRIP),
        ("WET_IN", WET_IN),
        ("WET_RAIN", WET_RAIN),
        ("WET_OUT", WET_OUT),
        ("WET_WEIGHT", WET_WEIGHT),
    ] {
        assert_eq!(constant(SOLVE_WGSL, name) as f32, value, "{name}");
    }
}

#[test]
fn no_turn_writes_a_node_twice_and_the_turns_reach_every_neighbour() {
    for side in [SIDE, 20, 24, 32] {
        for wraps in [false, true] {
            let mut near = 0;
            for turn in 0..LINK_TURNS {
                let mut touched = vec![false; side * side];
                let pairs = link_pairs(side, wraps, turn);
                near += if turn < 4 { pairs.len() } else { 0 };
                for node in pairs.into_iter().flatten() {
                    assert!(!std::mem::replace(&mut touched[node], true), "side {side} wraps {wraps} turn {turn} writes node {node} twice");
                }
            }
            let across = if wraps { side } else { side - 1 };
            assert_eq!(near, side * across + side * (side - 1), "side {side} wraps {wraps}");
        }
    }
}
