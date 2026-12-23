use super::yard::{Load, STEP_S, STEPS_PER_TICK, Solver, YARDS_MAX, Yard};
use crate::planet_living::chart::Chart;
use bevy::math::DAffine3;
use jayzee_world::bodies::turn::{self, Vec3 as Point, add, cross, dot, length, scaled, sub, unit};
use jayzee_world::bodies::{Bodies, Entry, Id, Kind, Level, Listener, Mode, Motion, Playout, Post, Pusher, Scene, Sender, State, Walked, extrapolated, holds_still, point_of, shove, spot_of};
use jayzee_world::buoyancy::{Hull, WATER_KG_M3, lift};
use jayzee_world::clock::{TICK_MS, TICKS_PER_SECOND};
use jayzee_world::place::{BodyKey, ChunkKey, Ground, Place, Shapes, Spot};
use jayzee_world::state::LivingWorld;
use jayzee_world::walk::{LYING_REACH_MM, edge};
use jayzee_world::wind;
use std::collections::{BTreeMap, BTreeSet};

pub const AWAKE_MAX: usize = 24;
const _: () = assert!(AWAKE_MAX <= YARDS_MAX);
const TICKS_AT_ONCE: u64 = 4;
const ROSTER_TICKS: u64 = 8;
const ROSTER_REACH_M: f64 = 60.0;
const AFLOAT_WAKES_M: f64 = 40.0;
const MOORED_WAKES_M: f64 = 10.0;
const AFLOAT_PARKS_M: f64 = 52.0;
const MOORED_PARKS_M: f64 = 16.0;
const SHORE_PARKS_M: f64 = 75.0;
const BUMP_SPEED: f64 = 0.05;
const BUMP_M: f64 = 0.1;
const NEIGHBOUR_M: f64 = 4.0;
const MERGE_SLACK_M: f64 = 1.0;
const TRUNK_REACH_MM: i32 = 4_000;
const STILL_SPEED: f64 = 0.05;
const STILL_SPIN: f64 = 0.15;
const STILL_TICKS: u32 = 12;
const FLOATS_FROM: f64 = 0.35;
const RESTS_BELOW: f64 = 0.25;
const GRAVITY: f64 = 9.81;
const AIR_KG_M3: f64 = 1.2;
const ROLLING_ON_SAND: f64 = 0.09;
const MOORING_SLACK_M: f64 = 1.0;
const MOORING_N_PER_M: f64 = 160.0;
const MOORING_N_MAX: f64 = 900.0;
const BURIED_M: f64 = 1.5;

pub struct Field<'a> {
    pub world: &'a LivingWorld,
    pub ground: &'a dyn Ground,
    pub shapes: &'a dyn Shapes,
    pub chart: &'a Chart,
}

impl Field<'_> {
    pub fn scene(&self, ticks: f64) -> Scene<'_> {
        Scene { world: self.world, ground: self.ground, front: self.world.front, ticks }
    }

    pub fn trunks_about(&self, place: Place) -> BTreeSet<BodyKey> {
        let views: Vec<Place> = std::iter::once(place).chain(edge::neighbours(place, LYING_REACH_MM)).collect();
        let reach = i64::from(LYING_REACH_MM);
        let standing = views.iter().flat_map(|view| self.shapes.near(*view, TRUNK_REACH_MM));
        let is_about = |root: Place| views.iter().any(|view| view.distance2(&root) <= reach * reach);
        let fallen = self.world.bodies().filter(|(body, root)| is_about(*root) && self.world.has_fallen(*body)).map(|(body, _)| body);
        standing.chain(fallen).collect()
    }
}

#[derive(Clone, Copy, Debug)]
struct Live {
    kind: Kind,
    motion: Motion,
    spin: Point,
    mode: Mode,
    still_ticks: u32,
    drift: Point,
    yard: usize,
    home: Option<Point>,
    lifted: f64,
}

#[derive(Clone, Copy, Debug)]
struct Rostered {
    id: Id,
    kind: Kind,
    state: State,
    at: Point,
}

#[derive(Default)]
pub struct Changes {
    pub dug: Vec<ChunkKey>,
    pub bodies: Vec<BodyKey>,
}

pub struct Host {
    bodies: Bodies,
    live: BTreeMap<Id, Live>,
    moorings: BTreeMap<Id, Point>,
    solver: Solver,
    yards: Vec<Yard>,
    sender: Sender,
    playouts: BTreeMap<u32, Playout>,
    roster: Vec<Rostered>,
    rota: usize,
    tick: Option<u64>,
    steps: u64,
}

pub fn gap_m(kind: Kind, motion: &Motion, scene: &Scene) -> f64 {
    let up = unit(motion.at);
    let up_in_body = turn::turned_back(motion.turn, up);
    let make = kind.make();
    let half = if kind.is_round() { 0.0 } else { make.length_m / 2.0 };
    let under = kind.extent_m(up_in_body) / 2.0 - up_in_body[1].abs() * half;
    [-0.9, 0.0, 0.9]
        .iter()
        .take(if half > 0.0 { 3 } else { 1 })
        .map(|share| if half > 0.0 { *share } else { 0.0 })
        .filter_map(|share| {
            let spot = spot_of(add(motion.at, turn::turned(motion.turn, [0.0, share * half, 0.0])));
            scene.ground_m(spot.place).map(|ground| f64::from(spot.height_mm) / 1000.0 - under - ground)
        })
        .fold(f64::INFINITY, f64::min)
}

fn buoyancy(kind: Kind, motion: &Motion, spin: Point, field: &Field, fraction: f64) -> (Vec<(Point, Point)>, f64, f64) {
    let spot = spot_of(motion.at);
    let level = Level::at(spot.place);
    let make = kind.make();
    let arms: Vec<Point> = kind.points().into_iter().map(|point| turn::turned(motion.turn, point)).collect();
    let points: Vec<[f32; 3]> = arms
        .iter()
        .map(|arm| {
            let [x, up, z] = level.local(*arm);
            let [u, v] = level.chart([x, z]);
            [u as f32, up as f32, v as f32]
        })
        .collect();
    let velocities: Vec<[f32; 3]> = arms
        .iter()
        .map(|arm| {
            let [x, up, z] = level.local(add(motion.velocity, cross(spin, *arm)));
            let [u, v] = level.parts([x, z]);
            [u as f32, up as f32, v as f32]
        })
        .collect();
    let column = kind.column_m(turn::turned_back(motion.turn, level.up));
    let hull = Hull { anchor: spot, volume_m3: make.volume_m3 as f32, mass_kg: make.mass_kg as f32, column_m: column as f32 };
    let force = lift(&points, &velocities, &hull, field.world, field.ground, fraction);
    let pushes = force
        .at
        .iter()
        .zip(arms)
        .map(|(push, arm)| {
            let [u, up, v] = push.map(f64::from);
            let [x, z] = level.joined([u, v]);
            (level.world([x, up, z]), arm)
        })
        .collect();
    let wet = f64::from(force.wet);
    (pushes, wet * make.volume_m3 * f64::from(WATER_KG_M3) / make.mass_kg, wet)
}

fn load(body: &Live, field: &Field, pushers: &[Pusher], fraction: f64) -> (Load, f64) {
    let make = body.kind.make();
    let up = unit(body.motion.at);
    let low = turn::turned(body.motion.turn, [0.0, -make.low_centre_m, 0.0]);
    let mut load = Load { force: scaled(up, -make.mass_kg * GRAVITY), ..Load::default() };
    let push = |load: &mut Load, force: Point, arm: Point| {
        load.force = add(load.force, force);
        load.torque = add(load.torque, cross(sub(arm, low), force));
    };
    let (floats, lifted, wet) = buoyancy(body.kind, &body.motion, body.spin, field, fraction);
    for (force, arm) in floats {
        push(&mut load, force, arm);
    }
    let spot = spot_of(body.motion.at);
    let level = Level::at(spot.place);
    let [x, z] = level.joined(wind::field(field.world.clock, fraction, field.world.front, spot.place));
    let across = sub(level.world([x, 0.0, z]), body.motion.velocity);
    let side_m2 = make.radius_m * 2.0 * make.length_m;
    push(&mut load, scaled(across, 0.4 * AIR_KG_M3 * side_m2 * length(across) * (1.0 - wet).max(0.0)), [0.0; 3]);
    for walker in pushers {
        if let Some(shoved) = shove(body.kind, &body.motion, body.spin, walker, STEP_S) {
            push(&mut load, scaled(shoved.impulse, 1.0 / STEP_S), sub(shoved.at, body.motion.at));
        }
    }
    if let Some(home) = body.home {
        let away = sub(home, body.motion.at);
        let flat = sub(away, scaled(up, dot(away, up)));
        let taut = (length(flat) - MOORING_SLACK_M).max(0.0);
        push(&mut load, scaled(unit(flat), (taut * MOORING_N_PER_M).min(MOORING_N_MAX)), turn::turned(body.motion.turn, [0.0, -make.radius_m, 0.0]));
    }
    load.spin_damping = 0.1 + 1.6 * wet.min(1.0);
    if body.mode == Mode::Ashore && body.kind.rolls() {
        load.roll_brake = 2.0 * ROLLING_ON_SAND * GRAVITY * STEP_S / make.radius_m * (1.0 - lifted).clamp(0.0, 1.0);
    }
    (load, lifted)
}

impl Host {
    pub fn new(epoch: u32) -> Host {
        Host {
            bodies: Bodies::default(),
            live: BTreeMap::new(),
            moorings: BTreeMap::new(),
            solver: Solver::default(),
            yards: Vec::new(),
            sender: Sender::new(epoch),
            playouts: BTreeMap::new(),
            roster: Vec::new(),
            rota: 0,
            tick: None,
            steps: 0,
        }
    }

    pub fn awake(&self) -> usize {
        self.live.len()
    }

    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn wants_litter(&self, newest: u64) -> bool {
        self.tick.is_none_or(|tick| newest / ROSTER_TICKS != tick / ROSTER_TICKS)
    }

    pub fn moved(&self) -> &Bodies {
        &self.bodies
    }

    pub fn guests(&self) -> impl Iterator<Item = Spot> + '_ {
        self.playouts.values().filter_map(Playout::stands)
    }

    pub fn hear(&mut self, post: &mut Post, now_ms: f64) {
        if post.epoch != 0 && post.epoch != self.sender.epoch() {
            let mut sender = Sender::new(post.epoch);
            self.playouts.keys().for_each(|peer| sender.open(*peer, &self.bodies, now_ms));
            self.sender = sender;
        }
        for peer in post.opened.drain(..) {
            self.playouts.insert(peer, Playout::default());
            self.sender.open(peer, &self.bodies, now_ms);
        }
        for peer in post.closed.drain(..) {
            self.playouts.remove(&peer);
            self.sender.close(peer);
        }
        for Walked { peer, room_ms, spot } in post.walked.drain(..) {
            if let Some(playout) = self.playouts.get_mut(&peer) {
                playout.hear(room_ms, spot, now_ms);
            }
        }
        post.arrived.clear();
    }

    pub fn tell(&mut self, post: &mut Post, now_ms: f64) {
        let Some(tick) = self.tick else { return };
        for (&peer, playout) in &self.playouts {
            let listener = Listener { peer, stands: playout.stands(), heard_ticks_ago: playout.heard_ticks_ago(tick) };
            post.leaving.extend(self.sender.packets(listener, now_ms, tick, &self.bodies));
        }
    }

    pub fn advance(&mut self, field: &Field, own: Pusher, litter: &[(Id, Kind, State)], changes: &Changes) -> Vec<(Id, Kind, State)> {
        let newest = field.world.clock.tick;
        let from = self.tick.map_or(newest.saturating_sub(1), |tick| if tick > newest { newest } else { tick.max(newest.saturating_sub(TICKS_AT_ONCE)) });
        let mut told = BTreeMap::new();
        self.take_changes(field, changes);
        for tick in from + 1..=newest {
            let mut pushers = vec![own];
            pushers.extend(self.playouts.values_mut().filter_map(|playout| playout.advance(TICK_MS)));
            if tick.is_multiple_of(ROSTER_TICKS) || self.tick.is_none() {
                self.call_roster(&pushers, litter);
            }
            self.tick = Some(tick);
            self.wake_touched(field, &pushers, tick);
            if !self.live.is_empty() {
                self.simulate(field, &pushers, tick);
                self.settle(field, &pushers, tick, &mut told);
            }
        }
        told.into_iter().map(|(id, (kind, state))| (id, kind, state)).collect()
    }

    fn take_changes(&mut self, field: &Field, changes: &Changes) {
        if changes.dug.is_empty() && changes.bodies.is_empty() {
            return;
        }
        let tick = field.world.clock.tick;
        let scene = field.scene(tick as f64);
        let dug = |at: Point| {
            let place = spot_of(at).place;
            [-500, 0, 500].iter().any(|du| [-500, 0, 500].iter().any(|dv| changes.dug.contains(&place.moved(*du, *dv).chunk())))
        };
        let roots: Vec<Point> = changes.bodies.iter().filter_map(|body| field.shapes.shape(*body)).map(|shape| point_of(shape.root)).collect();
        for yard in &mut self.yards {
            yard.dig_up(&mut self.solver, dug);
            changes.bodies.iter().for_each(|body| yard.fell(&mut self.solver, *body));
        }
        let loosened: Vec<Rostered> = self
            .roster
            .iter()
            .filter(|body| body.state.mode == Mode::Rest && !self.live.contains_key(&body.id))
            .filter(|body| {
                let hollow = dug(body.at) && !(-0.08..0.04).contains(&gap_m(body.kind, &body.state.motion(), &scene));
                hollow || roots.iter().any(|root| length(sub(*root, body.at)) < NEIGHBOUR_M)
            })
            .copied()
            .collect();
        for body in loosened {
            self.wake(body, field, tick);
        }
    }

    fn call_roster(&mut self, pushers: &[Pusher], litter: &[(Id, Kind, State)]) {
        let near = |at: Point| pushers.iter().any(|walker| length(sub(walker.feet, at)) < ROSTER_REACH_M);
        let moved = self.bodies.iter().map(|(id, entry)| (id, entry.kind, entry.state));
        let unmoved = litter.iter().copied().filter(|(id, ..)| self.bodies.get(*id).is_none());
        self.roster = moved.chain(unmoved).map(|(id, kind, state)| Rostered { id, kind, state, at: point_of(state.spot) }).filter(|body| near(body.at)).collect();
    }

    fn wake_touched(&mut self, field: &Field, pushers: &[Pusher], tick: u64) {
        let scene = field.scene(tick.saturating_sub(1) as f64);
        self.rota = (self.rota + 1) % self.roster.len().max(1);
        let mut woken = Vec::new();
        for (index, body) in self.roster.iter().enumerate() {
            if self.live.contains_key(&body.id) {
                continue;
            }
            let nearest = pushers.iter().map(|walker| length(sub(walker.feet, body.at))).fold(f64::INFINITY, f64::min);
            let floats_near = match body.state.mode {
                Mode::Afloat => nearest < AFLOAT_WAKES_M,
                Mode::Moored => nearest < MOORED_WAKES_M,
                _ => false,
            };
            let reach = body.kind.reach_m();
            let bumped = || self.live.values().any(|other| length(other.motion.velocity) > BUMP_SPEED && length(sub(other.motion.at, body.at)) < reach + other.kind.reach_m() + BUMP_M);
            let pushed = || {
                nearest < reach + 2.0 && {
                    let motion = extrapolated(body.kind, body.state, &scene);
                    pushers.iter().filter_map(|walker| shove(body.kind, &motion, [0.0; 3], walker, STEP_S)).any(|shoved| !holds_still(body.kind, &body.state, &shoved, STEP_S))
                }
            };
            let washed = || index == self.rota && body.state.mode == Mode::Rest && buoyancy(body.kind, &body.state.motion(), [0.0; 3], field, -1.0).1 > FLOATS_FROM;
            if floats_near || pushed() || bumped() || washed() {
                woken.push((nearest, *body));
            }
        }
        woken.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, body) in woken {
            self.wake(body, field, tick);
        }
    }

    fn wake(&mut self, body: Rostered, field: &Field, tick: u64) {
        if self.live.len() >= AWAKE_MAX || !self.bodies.has_room_for(body.id) {
            return;
        }
        let motion = extrapolated(body.kind, body.state, &field.scene(tick.saturating_sub(1) as f64));
        let spin = if tick.saturating_sub(body.state.tick) < 8 { body.state.spin() } else { [0.0; 3] };
        let beside = self.live.values().find(|live| length(sub(live.motion.at, motion.at)) < NEIGHBOUR_M).map(|live| live.yard);
        let yard = beside.or_else(|| self.yards.iter().position(|yard| yard.covers(motion.at))).unwrap_or_else(|| {
            let anchor = point_of(spot_of(motion.at));
            match self.yards.iter().position(Yard::is_idle) {
                Some(idle) => {
                    self.yards[idle].move_to(&mut self.solver, anchor);
                    idle
                }
                None => {
                    self.yards.push(Yard::new(self.yards.len(), anchor));
                    self.yards.len() - 1
                }
            }
        });
        self.yards.iter_mut().for_each(|yard| yard.lift_rest(&mut self.solver, body.id));
        self.yards[yard].add(&mut self.solver, body.id, body.kind, &motion, spin);
        self.bodies.put(body.id, Entry { kind: body.kind, state: body.state, settled: false });
        let home = (body.kind == Kind::Buoy).then(|| *self.moorings.entry(body.id).or_insert_with(|| point_of(body.state.spot)));
        let mode = if home.is_none() && body.state.is_afloat() { Mode::Afloat } else { body.state.mode };
        self.live.insert(body.id, Live { kind: body.kind, motion, spin, mode, still_ticks: 0, drift: motion.velocity, yard, home, lifted: 0.0 });
    }

    fn crossing(&self) -> Option<(Id, usize)> {
        let speed = |live: &Live| length(live.motion.velocity);
        for (index, (id, live)) in self.live.iter().enumerate() {
            for (other_id, other) in self.live.iter().skip(index + 1).filter(|(_, other)| other.yard != live.yard) {
                let travel = (speed(live) + speed(other)) / f64::from(TICKS_PER_SECOND);
                if length(sub(live.motion.at, other.motion.at)) < live.kind.reach_m() + other.kind.reach_m() + MERGE_SLACK_M + travel {
                    return Some(if live.yard > other.yard { (*id, other.yard) } else { (*other_id, live.yard) });
                }
            }
        }
        None
    }

    fn shift(&mut self, id: Id, yard: usize) {
        let Some(live) = self.live.get_mut(&id) else { return };
        let from = std::mem::replace(&mut live.yard, yard);
        live.still_ticks = 0;
        match self.yards[from].take(&mut self.solver, id) {
            Some(loose) => self.yards[yard].put(&mut self.solver, id, live.kind, loose),
            None => self.yards[yard].add(&mut self.solver, id, live.kind, &live.motion, live.spin),
        }
    }

    fn merge_yards(&mut self) {
        while let Some((id, yard)) = self.crossing() {
            self.shift(id, yard);
        }
    }

    #[cfg(test)]
    pub fn part_yards(&mut self) {
        let lives: Vec<(Id, Point)> = self.live.iter().map(|(id, live)| (*id, live.motion.at)).collect();
        for (index, (id, at)) in lives.into_iter().enumerate() {
            if index == self.yards.len() {
                self.yards.push(Yard::new(index, add(at, [40.0, 30.0, 20.0])));
            }
            self.shift(id, index);
        }
    }

    #[cfg(test)]
    pub fn lanes(&self) -> BTreeSet<usize> {
        self.live.values().map(|live| live.yard).collect()
    }

    fn surround(&mut self, field: &Field, tick: u64) {
        let scene = field.scene(tick as f64);
        let mut wanted: BTreeSet<(usize, Id)> = BTreeSet::new();
        for (index, live) in self.live.values().enumerate() {
            let yard = &mut self.yards[live.yard];
            let reach = live.kind.reach_m() + 0.5 + length(live.motion.velocity) / f64::from(TICKS_PER_SECOND);
            for tile in yard.tiles_under(live.motion.at, reach) {
                yard.pave(&mut self.solver, tile, &scene, tick);
            }
            for rest in self.roster.iter().filter(|rest| !self.live.contains_key(&rest.id) && length(sub(rest.at, live.motion.at)) < NEIGHBOUR_M) {
                let motion = extrapolated(rest.kind, rest.state, &scene);
                if rest.state.is_afloat() {
                    yard.lift_rest(&mut self.solver, rest.id);
                }
                yard.lay_rest(&mut self.solver, rest.id, rest.kind, &motion);
                wanted.insert((live.yard, rest.id));
            }
            if !(tick + index as u64).is_multiple_of(4) && live.still_ticks > 0 {
                continue;
            }
            let place = spot_of(live.motion.at).place;
            for key in field.trunks_about(place) {
                let broken = field.world.broken(key);
                let falls = broken.as_ref().is_some_and(|broken| broken.moving(tick));
                if (!yard.has_still_trunk(key) || falls)
                    && let Some(shape) = field.shapes.shape(key)
                {
                    let to_world = field.chart.left_handed_body_to_world(&shape);
                    let to_planet = DAffine3 { translation: to_world.translation - field.chart.centre, ..to_world };
                    yard.raise(&mut self.solver, key, &shape, broken.as_deref(), to_planet, tick, !falls);
                }
            }
        }
        for (index, yard) in self.yards.iter_mut().enumerate() {
            yard.keep_rests(&mut self.solver, |id| wanted.contains(&(index, id)));
            if tick.is_multiple_of(32) {
                yard.sweep(&mut self.solver, tick);
            }
        }
    }

    fn simulate(&mut self, field: &Field, pushers: &[Pusher], tick: u64) {
        self.merge_yards();
        self.surround(field, tick);
        let behind = tick as f64 - field.world.clock.tick as f64;
        for step in 0..STEPS_PER_TICK {
            let fraction = behind - 1.0 + f64::from(step) / f64::from(STEPS_PER_TICK);
            for (id, live) in &mut self.live {
                let (load, lifted) = load(live, field, pushers, fraction);
                live.lifted = lifted;
                self.yards[live.yard].load(&mut self.solver, *id, &load);
            }
            self.solver.step();
            self.steps += 1;
            for (id, live) in &mut self.live {
                if let Some((motion, spin)) = self.yards[live.yard].motion(&self.solver, *id, live.kind) {
                    (live.motion, live.spin) = (motion, spin);
                }
            }
        }
    }

    fn settle(&mut self, field: &Field, pushers: &[Pusher], tick: u64, told: &mut BTreeMap<Id, (Kind, State)>) {
        let scene = field.scene(tick as f64);
        let mut parked = Vec::new();
        for (id, live) in &mut self.live {
            let gap = gap_m(live.kind, &live.motion, &scene);
            let sound = live.motion.at.iter().chain(&live.motion.turn).chain(&live.motion.velocity).all(|value| value.is_finite());
            if !sound || gap < -BURIED_M {
                rescue(live, self.bodies.get(*id), &scene);
                self.yards[live.yard].remove(&mut self.solver, *id);
                self.yards[live.yard].add(&mut self.solver, *id, live.kind, &live.motion, live.spin);
            }
            let up = unit(live.motion.at);
            let climb = dot(live.motion.velocity, up);
            live.mode = if live.home.is_some() {
                Mode::Moored
            } else if live.lifted > 0.5 {
                Mode::Afloat
            } else if gap > 0.1 && gap.is_finite() && climb.abs() > 0.6 {
                Mode::Airborne
            } else {
                Mode::Ashore
            };
            let ease = 1.0 - (-1.0f64 / f64::from(TICKS_PER_SECOND)).exp();
            live.drift = add(live.drift, scaled(sub(live.motion.velocity, live.drift), ease));
            let still = live.mode == Mode::Ashore && length(live.motion.velocity) < STILL_SPEED && length(live.spin) < STILL_SPIN && live.lifted < RESTS_BELOW;
            live.still_ticks = if still { live.still_ticks + 1 } else { 0 };
            let nearest = pushers.iter().map(|walker| length(sub(walker.feet, live.motion.at))).fold(f64::INFINITY, f64::min);
            let far = live.mode != Mode::Airborne && nearest
                > match live.mode {
                    Mode::Moored => MOORED_PARKS_M,
                    Mode::Afloat => AFLOAT_PARKS_M,
                    _ => SHORE_PARKS_M,
                };
            let rests = live.still_ticks >= STILL_TICKS;
            let mode = if rests || (far && !matches!(live.mode, Mode::Afloat | Mode::Moored)) { Mode::Rest } else { live.mode };
            let velocity = if live.mode == Mode::Afloat { live.drift } else { live.motion.velocity };
            let state = State::of_world(tick, mode, live.motion.at, live.motion.turn, velocity, live.spin);
            self.bodies.put(*id, Entry { kind: live.kind, state, settled: rests || far });
            told.insert(*id, (live.kind, state));
            if rests || far {
                parked.push((*id, state));
            }
        }
        for (id, state) in parked {
            if let Some(live) = self.live.remove(&id) {
                self.yards[live.yard].remove(&mut self.solver, id);
            }
            self.sender.settled(id);
            if let Some(rostered) = self.roster.iter_mut().find(|rostered| rostered.id == id) {
                (rostered.state, rostered.at) = (state, point_of(state.spot));
            }
        }
    }
}

fn rescue(live: &mut Live, last: Option<&Entry>, scene: &Scene) {
    let spot = last.map(|entry| entry.state.spot).unwrap_or_default();
    let floor = scene.ground_m(spot.place).unwrap_or(0.0);
    let turn = Level::at(spot.place).turn();
    let height_mm = ((floor + live.kind.reach_m()) * 1000.0) as i32;
    live.motion = Motion { at: point_of(Spot { height_mm, ..spot }), turn, velocity: [0.0; 3] };
    (live.spin, live.drift, live.still_ticks) = ([0.0; 3], [0.0; 3], 0);
}
