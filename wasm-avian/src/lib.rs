use std::cell::RefCell;
use std::time::Duration;

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use wasm_bindgen::prelude::*;

const TICK_HZ: f64 = 64.0;
const GRAVITY_Y: f32 = -9.81;
const BALL_RADIUS: f32 = 0.5;
const GROUND_TOP: f32 = 0.5;
const CHAIN_LINKS: usize = 4;
const CHAIN_Y: f32 = 12.0;
const CHAIN_X: f32 = -4.0;
const CHAIN_SPACING: f32 = 1.2;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

struct Run {
    app: App,
    tick: u32,
}

thread_local! {
    static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
}

fn next_random(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state as f32 / 4_294_967_296.0
}

fn spawn_scene(mut commands: Commands, bodies: usize) {
    commands.spawn((
        RigidBody::Static,
        Collider::cuboid(10.0, GROUND_TOP, 10.0),
        Position::new(Vec3::ZERO),
        Friction::new(0.4),
        Restitution::new(0.2),
    ));
    let mut seed = 1u32;
    for _ in 0..bodies {
        let position = Vec3::new(
            next_random(&mut seed) * 16.0 - 8.0,
            2.0 + next_random(&mut seed) * 30.0,
            next_random(&mut seed) * 16.0 - 8.0,
        );
        commands.spawn((
            RigidBody::Dynamic,
            Collider::sphere(BALL_RADIUS),
            Position::new(position),
            LinearVelocity::default(),
            AngularVelocity::default(),
            Friction::new(0.4),
            Restitution::new(0.2),
        ));
    }
    let anchor = commands
        .spawn((
            RigidBody::Static,
            Collider::sphere(0.2),
            Position::new(Vec3::new(CHAIN_X, CHAIN_Y, 0.0)),
        ))
        .id();
    let mut previous = anchor;
    for link in 0..CHAIN_LINKS {
        let x = CHAIN_X + (link as f32 + 1.0) * CHAIN_SPACING;
        let body = commands
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(0.5, 0.2, 0.2),
                Position::new(Vec3::new(x, CHAIN_Y, 0.0)),
                LinearVelocity::default(),
                AngularVelocity::default(),
                Friction::new(0.4),
            ))
            .id();
        commands.spawn(
            RevoluteJoint::new(previous, body)
                .with_aligned_axis(Vec3::Z)
                .with_local_anchor1(Vec3::new(if link == 0 { 0.0 } else { CHAIN_SPACING * 0.5 }, 0.0, 0.0))
                .with_local_anchor2(Vec3::new(-CHAIN_SPACING * 0.5, 0.0, 0.0)),
        );
        previous = body;
    }
}

fn build_app(bodies: usize) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        PhysicsPlugins::default()
            .build()
            .disable::<PhysicsTransformPlugin>()
            .disable::<PhysicsInterpolationPlugin>()
            .disable::<IslandSleepingPlugin>(),
    ));
    app.insert_resource(Time::<Fixed>::from_hz(TICK_HZ));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ)));
    app.insert_resource(Gravity(Vec3::new(0.0, GRAVITY_Y, 0.0)));
    app.add_systems(Startup, move |commands: Commands| spawn_scene(commands, bodies));
    app
}

fn state_hash(app: &mut App) -> u64 {
    let mut query = app.world_mut().query::<(&Position, &LinearVelocity, &AngularVelocity)>();
    let mut hash = FNV_OFFSET;
    for (position, velocity, spin) in query.iter(app.world()) {
        for value in [
            position.0.x, position.0.y, position.0.z,
            velocity.0.x, velocity.0.y, velocity.0.z,
            spin.0.x, spin.0.y, spin.0.z,
        ] {
            hash = (hash ^ u64::from(value.to_bits())).wrapping_mul(FNV_PRIME);
        }
    }
    hash
}

fn scene_stats(app: &mut App) -> (u32, u32, f32) {
    let resting_limit = GROUND_TOP + BALL_RADIUS + 0.05;
    let mut bodies = app.world_mut().query::<(&Position, &RigidBody)>();
    let resting = bodies
        .iter(app.world())
        .filter(|(position, body)| matches!(body, RigidBody::Dynamic) && position.0.y < resting_limit)
        .count() as u32;
    let joints = app.world_mut().query::<&RevoluteJoint>().iter(app.world()).count() as u32;
    let tip = app
        .world_mut()
        .query::<(&Position, &RigidBody)>()
        .iter(app.world())
        .filter(|(_, body)| matches!(body, RigidBody::Dynamic))
        .map(|(position, _)| position.0.y)
        .filter(|y| (*y - CHAIN_Y).abs() < 1.0)
        .fold(f32::MAX, f32::min);
    (resting, joints, tip)
}

fn contacts(app: &App) -> u32 {
    app.world().resource::<ContactGraph>().iter_active().filter(|pair| pair.is_touching()).count() as u32
}

#[wasm_bindgen]
pub fn start(bodies: u32) {
    let mut app = build_app(bodies as usize);
    app.finish();
    app.cleanup();
    RUN.with(|cell| *cell.borrow_mut() = Some(Run { app, tick: 0 }));
}

#[wasm_bindgen]
pub fn step() -> Vec<u32> {
    RUN.with(|cell| {
        let mut slot = cell.borrow_mut();
        let run = slot.as_mut().expect("start() first");
        run.app.update();
        run.tick += 1;
        let hash = state_hash(&mut run.app);
        let (resting, joints, tip) = scene_stats(&mut run.app);
        let touching = contacts(&run.app);
        vec![hash as u32, (hash >> 32) as u32, run.tick, resting, joints, touching, tip.to_bits()]
    })
}
