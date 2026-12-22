use avian3d::prelude::{
    AngularDamping, AngularInertia, AngularVelocity, CenterOfMass, Collider, CollisionLayers, ConstantForce, ConstantTorque, Friction, Gravity, GravityScale, IslandSleepingPlugin, LinearDamping, LinearVelocity, Mass, MaxAngularSpeed, MaxLinearSpeed, NoAutoAngularInertia, NoAutoCenterOfMass, NoAutoMass,
    Position, Restitution, RigidBody, Rotation,
};
use bevy::app::Main;
use bevy::ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy::math::DAffine3;
use bevy::prelude::*;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use jayzee_world::bodies::turn::{self, Quat as Turn, Vec3 as Point, add, dot, scaled, sub, unit};
use jayzee_world::bodies::{Id, Kind, Level, Motion, Scene, spot_of};
use jayzee_world::breakage::{Broken, PieceQ};
use jayzee_world::place::{BodyKey, Shape};
use jayzee_world::sea::RADIUS_M;
use std::collections::HashMap;
use std::time::Duration;

pub const STEPS_PER_TICK: u32 = 2;
pub const STEP_S: f64 = 1.0 / 32.0;
pub const YARD_REACH_M: f64 = 600.0;
pub const YARDS_MAX: usize = 32;
pub const TILE_M: f64 = 8.0;
const TILE_CELLS: usize = 32;
const TILE_IDLE_TICKS: u64 = 160;
const PIT_M: f64 = 5.0;
const TRUNK_LOW_MM: i32 = -2_000;
const TRUNK_HIGH_MM: i32 = 4_000;
const SPEED_MAX: f32 = 12.0;
const SPIN_MAX: f32 = 20.0;

pub type Tile = (i32, i32);

pub struct Solver(World);

pub struct Yard {
    lane: CollisionLayers,
    anchor: Point,
    level: Level,
    tiles: HashMap<Tile, (Entity, u64)>,
    trunks: HashMap<BodyKey, (Option<Entity>, bool)>,
    rests: HashMap<Id, Entity>,
    bodies: HashMap<Id, Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loose {
    pub at: Point,
    pub turn: Quat,
    pub velocity: Vec3,
    pub spin: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub force: Point,
    pub torque: Point,
    pub roll_brake: f64,
    pub spin_damping: f64,
}

pub fn single(v: Point) -> Vec3 {
    Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
}

pub fn double(v: Vec3) -> Point {
    v.to_array().map(f64::from)
}

pub fn single_turn(q: Turn) -> Quat {
    Quat::from_xyzw(q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32).normalize()
}

fn double_turn(q: Quat) -> Turn {
    turn::normal(q.to_array().map(f64::from))
}

pub fn collider(kind: Kind) -> Collider {
    let make = kind.make();
    let (radius, length) = (make.radius_m as f32, make.length_m as f32);
    match kind {
        Kind::Barrel | Kind::Log => Collider::cylinder(radius, length),
        Kind::Crate => Collider::cuboid(2.0 * radius, length, 2.0 * radius),
        Kind::Coconut | Kind::Buoy => Collider::sphere(radius),
    }
}

fn grip(kind: Kind) -> (Friction, Restitution) {
    let (rub, bounce) = match kind {
        Kind::Barrel => (0.55, 0.12),
        Kind::Log => (0.65, 0.05),
        Kind::Crate => (0.6, 0.05),
        Kind::Coconut => (0.55, 0.2),
        Kind::Buoy => (0.5, 0.2),
    };
    (Friction::new(rub), Restitution::new(bounce))
}

#[cfg(test)]
thread_local! {
    pub static WORLDS_BUILT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn private_world() -> World {
    #[cfg(test)]
    WORLDS_BUILT.set(WORLDS_BUILT.get() + 1);
    bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TransformPlugin, crate::planet_lod::physics_gate::planet_physics_plugins().disable::<IslandSleepingPlugin>()));
    app.insert_resource(Time::<Fixed>::from_hz(1.0 / STEP_S)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos((STEP_S * 1e9) as u64))).insert_resource(Gravity(Vec3::ZERO));
    app.finish();
    app.cleanup();
    for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
    let mut world = std::mem::take(app.world_mut());
    for _ in 0..2 {
        run(&mut world);
    }
    world
}

fn run(world: &mut World) {
    world.run_schedule(Main);
    world.clear_trackers();
}

impl Default for Solver {
    fn default() -> Solver {
        Solver(private_world())
    }
}

impl Solver {
    pub fn step(&mut self) {
        run(&mut self.0);
    }
}

impl Yard {
    pub fn new(index: usize, anchor: Point) -> Yard {
        assert!(index < YARDS_MAX);
        let lane = 1 << index;
        Yard { lane: CollisionLayers::from_bits(lane, lane), anchor, level: Level::at(spot_of(anchor).place), tiles: HashMap::new(), trunks: HashMap::new(), rests: HashMap::new(), bodies: HashMap::new() }
    }

    pub fn covers(&self, at: Point) -> bool {
        turn::length(sub(at, self.anchor)) < YARD_REACH_M
    }

    pub fn is_idle(&self) -> bool {
        self.bodies.is_empty()
    }

    pub fn move_to(&mut self, solver: &mut Solver, anchor: Point) {
        let tiles = self.tiles.drain().map(|(_, (entity, _))| entity);
        let trunks = self.trunks.drain().filter_map(|(_, (entity, _))| entity);
        let loose = self.rests.drain().chain(self.bodies.drain()).map(|(_, entity)| entity);
        for entity in tiles.chain(trunks).chain(loose) {
            solver.0.despawn(entity);
        }
        self.anchor = anchor;
        self.level = Level::at(spot_of(anchor).place);
    }

    fn pose(&self, at: Point, turn: Turn) -> (Transform, Position, Rotation) {
        self.posed(at, single_turn(turn))
    }

    fn posed(&self, at: Point, turn: Quat) -> (Transform, Position, Rotation) {
        let place = single(sub(at, self.anchor));
        (Transform::from_translation(place).with_rotation(turn), Position(place), Rotation(turn))
    }

    pub fn add(&mut self, solver: &mut Solver, id: Id, kind: Kind, motion: &Motion, spin: Point) {
        let low = turn::turned(motion.turn, [0.0, -kind.make().low_centre_m, 0.0]);
        let velocity = single(add(motion.velocity, turn::cross(spin, low)));
        self.put(solver, id, kind, Loose { at: motion.at, turn: single_turn(motion.turn), velocity, spin: single(spin) });
    }

    pub fn take(&mut self, solver: &mut Solver, id: Id) -> Option<Loose> {
        let entity = self.bodies.remove(&id)?;
        let body = solver.0.get_entity(entity).ok()?;
        let loose = Loose {
            at: add(self.anchor, double(body.get::<Position>()?.0)),
            turn: body.get::<Rotation>()?.0,
            velocity: body.get::<LinearVelocity>()?.0,
            spin: body.get::<AngularVelocity>()?.0,
        };
        solver.0.despawn(entity);
        Some(loose)
    }

    pub fn put(&mut self, solver: &mut Solver, id: Id, kind: Kind, loose: Loose) {
        self.lift_rest(solver, id);
        let make = kind.make();
        let mass = (
            Mass(make.mass_kg as f32),
            AngularInertia::new(single(kind.inertia())),
            CenterOfMass(Vec3::new(0.0, -make.low_centre_m as f32, 0.0)),
            NoAutoMass,
            NoAutoAngularInertia,
            NoAutoCenterOfMass,
        );
        let limits = (self.lane, GravityScale(0.0), LinearDamping(0.03), AngularDamping(0.1), MaxLinearSpeed(SPEED_MAX), MaxAngularSpeed(SPIN_MAX));
        let body = (RigidBody::Dynamic, collider(kind), self.posed(loose.at, loose.turn), LinearVelocity(loose.velocity), AngularVelocity(loose.spin), ConstantForce::default(), ConstantTorque::default(), grip(kind));
        let entity = solver.0.spawn((body, mass, limits)).id();
        if let Some(old) = self.bodies.insert(id, entity) {
            solver.0.despawn(old);
        }
    }

    pub fn remove(&mut self, solver: &mut Solver, id: Id) {
        if let Some(entity) = self.bodies.remove(&id) {
            solver.0.despawn(entity);
        }
    }

    pub fn lay_rest(&mut self, solver: &mut Solver, id: Id, kind: Kind, motion: &Motion) {
        if !self.rests.contains_key(&id) {
            let entity = solver.0.spawn((RigidBody::Static, collider(kind), self.lane, self.pose(motion.at, motion.turn), grip(kind))).id();
            self.rests.insert(id, entity);
        }
    }

    pub fn lift_rest(&mut self, solver: &mut Solver, id: Id) {
        if let Some(entity) = self.rests.remove(&id) {
            solver.0.despawn(entity);
        }
    }

    pub fn keep_rests(&mut self, solver: &mut Solver, wanted: impl Fn(Id) -> bool) {
        let gone: Vec<Id> = self.rests.keys().copied().filter(|id| !wanted(*id)).collect();
        gone.into_iter().for_each(|id| self.lift_rest(solver, id));
    }

    pub fn tiles_under(&self, at: Point, reach_m: f64) -> Vec<Tile> {
        let [x, _, z] = self.level.local(sub(at, self.anchor));
        let index = |m: f64| ((m + TILE_M / 2.0) / TILE_M).floor() as i32;
        let (across, along) = (index(x - reach_m)..=index(x + reach_m), index(z - reach_m)..=index(z + reach_m));
        across.flat_map(|i| along.clone().map(move |j| (i, j))).collect()
    }

    pub fn pave(&mut self, solver: &mut Solver, tile: Tile, scene: &Scene, tick: u64) {
        if let Some((_, used)) = self.tiles.get_mut(&tile) {
            *used = tick;
            return;
        }
        let middle = [tile.0, tile.1].map(|index| f64::from(index) * TILE_M);
        let cell = TILE_M / TILE_CELLS as f64;
        let height = |i: usize, j: usize| {
            let x = middle[0] - TILE_M / 2.0 + i as f64 * cell;
            let z = middle[1] - TILE_M / 2.0 + j as f64 * cell;
            let over = add(self.anchor, self.level.world([x, 0.0, z]));
            let ground = scene.ground_m(spot_of(over).place).unwrap_or(-PIT_M);
            dot(sub(scaled(unit(over), RADIUS_M + ground), self.anchor), self.level.up) as f32
        };
        let rows: Vec<Vec<f32>> = (0..=TILE_CELLS).map(|i| (0..=TILE_CELLS).map(|j| height(i, j)).collect()).collect();
        let at = add(self.anchor, self.level.world([middle[0], 0.0, middle[1]]));
        let surface = (RigidBody::Static, Collider::heightfield(rows, Vec3::new(TILE_M as f32, 1.0, TILE_M as f32)), self.lane, self.pose(at, self.level.turn()), Friction::new(0.75));
        let entity = solver.0.spawn(surface).id();
        self.tiles.insert(tile, (entity, tick));
    }

    pub fn dig_up(&mut self, solver: &mut Solver, touches: impl Fn(Point) -> bool) {
        let half = TILE_M / 2.0;
        let gone: Vec<Tile> = self
            .tiles
            .keys()
            .copied()
            .filter(|(i, j)| {
                let edges = [-half, 0.0, half];
                edges.iter().any(|x| edges.iter().any(|z| touches(add(self.anchor, self.level.world([f64::from(*i) * TILE_M + x, 0.0, f64::from(*j) * TILE_M + z])))))
            })
            .collect();
        for tile in gone {
            if let Some((entity, _)) = self.tiles.remove(&tile) {
                solver.0.despawn(entity);
            }
        }
    }

    pub fn sweep(&mut self, solver: &mut Solver, tick: u64) {
        let gone: Vec<Tile> = self.tiles.iter().filter(|(_, (_, used))| used + TILE_IDLE_TICKS < tick).map(|(tile, _)| *tile).collect();
        for tile in gone {
            if let Some((entity, _)) = self.tiles.remove(&tile) {
                solver.0.despawn(entity);
            }
        }
    }

    pub fn has_still_trunk(&self, key: BodyKey) -> bool {
        self.trunks.get(&key).is_some_and(|(_, still)| *still)
    }

    pub fn fell(&mut self, solver: &mut Solver, key: BodyKey) {
        if let Some((Some(entity), _)) = self.trunks.remove(&key) {
            solver.0.despawn(entity);
        }
    }

    pub fn raise(&mut self, solver: &mut Solver, key: BodyKey, shape: &Shape, broken: Option<&Broken>, to_planet: DAffine3, tick: u64, still: bool) {
        self.fell(solver, key);
        let (corners, faces) = solid_triangles(shape, broken, tick);
        let corners: Vec<Vec3> = corners.into_iter().map(|[x, y, z]| single(sub(to_planet.transform_point3(bevy::math::DVec3::new(f64::from(x), f64::from(y), f64::from(z))).to_array(), self.anchor))).collect();
        let solid = (!faces.is_empty()).then(|| Collider::try_trimesh(corners, faces).ok()).flatten();
        let entity = solid.map(|solid| solver.0.spawn((RigidBody::Static, solid, self.lane, self.pose(self.anchor, turn::NONE), Friction::new(0.6))).id());
        self.trunks.insert(key, (entity, still));
    }

    pub fn motion(&self, solver: &Solver, id: Id, kind: Kind) -> Option<(Motion, Point)> {
        let body = solver.0.get_entity(*self.bodies.get(&id)?).ok()?;
        let (position, rotation) = (body.get::<Position>()?, body.get::<Rotation>()?);
        let (velocity, spin) = (double(body.get::<LinearVelocity>()?.0), double(body.get::<AngularVelocity>()?.0));
        let turn = double_turn(rotation.0);
        let high = turn::turned(turn, [0.0, kind.make().low_centre_m, 0.0]);
        Some((Motion { at: add(self.anchor, double(position.0)), turn, velocity: add(velocity, turn::cross(spin, high)) }, spin))
    }

    pub fn load(&self, solver: &mut Solver, id: Id, load: &Load) {
        let Some(mut body) = self.bodies.get(&id).and_then(|entity| solver.0.get_entity_mut(*entity).ok()) else { return };
        if let Some(mut force) = body.get_mut::<ConstantForce>() {
            force.0 = single(load.force);
        }
        if let Some(mut torque) = body.get_mut::<ConstantTorque>() {
            torque.0 = single(load.torque);
        }
        if let Some(mut damping) = body.get_mut::<AngularDamping>() {
            damping.0 = load.spin_damping as f32;
        }
        if load.roll_brake > 0.0
            && let Some(mut spin) = body.get_mut::<AngularVelocity>()
        {
            let speed = spin.0.length();
            spin.0 *= if speed > 0.0 { (1.0 - load.roll_brake as f32 / speed).max(0.0) } else { 1.0 };
        }
    }
}

fn solid_triangles(shape: &Shape, broken: Option<&Broken>, tick: u64) -> (Vec<[i32; 3]>, Vec<[u32; 3]>) {
    let poses = broken.map(|broken| broken.poses(tick)).unwrap_or_default();
    let has_moved = poses.iter().any(|pose| *pose != PieceQ::STILL);
    let mut corners = Vec::new();
    let mut faces = Vec::new();
    for triangle in shape.triangles.iter().filter(|triangle| !triangle.leaf) {
        let [a, b, c] = triangle.corners;
        let middle = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3);
        if broken.is_some_and(|broken| broken.carved_at(middle)) {
            continue;
        }
        let posed = match broken.filter(|_| has_moved) {
            Some(broken) => triangle.corners.map(|corner| poses[broken.piece_at(middle)].apply(corner)),
            None => triangle.corners,
        };
        if posed.iter().all(|corner| corner[1] < TRUNK_LOW_MM) || posed.iter().all(|corner| corner[1] > TRUNK_HIGH_MM) {
            continue;
        }
        let first = corners.len() as u32;
        corners.extend(posed);
        faces.push([first, first + 1, first + 2]);
    }
    (corners, faces)
}
