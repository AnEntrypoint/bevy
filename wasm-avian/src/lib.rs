mod oscraft;

use std::cell::RefCell;
use std::time::Duration;

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use wasm_bindgen::prelude::*;

const TICK_HZ: f64 = 64.0;
const GRAVITY_Y: f32 = -9.81;
const BALL_RADIUS: f32 = 0.5;
const GROUND_HALF_WIDTH: f32 = 12.0;
const CHAIN_LINKS: usize = 4;
const CHAIN_Y: f32 = 12.0;
const CHAIN_X: f32 = -4.0;
const CHAIN_SPACING: f32 = 1.2;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Clone, Copy, Debug)]
struct Config {
    disable_transform_sync: bool,
    disable_interpolation: bool,
    disable_sleeping: bool,
    with_transform: bool,
    half_space_ground: bool,
}

const DEFAULT_CONFIG: Config = Config {
    disable_transform_sync: false,
    disable_interpolation: false,
    disable_sleeping: false,
    with_transform: true,
    half_space_ground: true,
};

#[derive(Component)]
struct ChainLink;

#[derive(Component)]
struct ChainAnchor;

struct Run {
    app: App,
    tick: u32,
    pending: Vec<(u32, Vec3)>,
    applied: u32,
}

thread_local! {
    static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
}

fn next_random(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state as f32 / 4_294_967_296.0
}

fn place(commands: &mut Commands, config: Config, bundle: impl Bundle, position: Vec3) -> Entity {
    let id = commands.spawn((bundle, Position::new(position))).id();
    if config.with_transform {
        commands.entity(id).insert(Transform::from_translation(position));
    }
    id
}

fn spawn_scene(mut commands: Commands, bodies: usize, config: Config) {
    let ground = if config.half_space_ground {
        Collider::half_space(Vec3::Y)
    } else {
        Collider::cuboid(GROUND_HALF_WIDTH * 2.0, 1.0, GROUND_HALF_WIDTH * 2.0)
    };
    let ground_at = if config.half_space_ground { Vec3::ZERO } else { Vec3::new(0.0, -0.5, 0.0) };
    place(&mut commands, config, (RigidBody::Static, ground, Friction::new(0.4), Restitution::new(0.2)), ground_at);
    let mut seed = 1u32;
    for _ in 0..bodies {
        let position = Vec3::new(
            next_random(&mut seed) * 16.0 - 8.0,
            2.0 + next_random(&mut seed) * 30.0,
            next_random(&mut seed) * 16.0 - 8.0,
        );
        place(
            &mut commands,
            config,
            (
                RigidBody::Dynamic,
                Collider::sphere(BALL_RADIUS),
                LinearVelocity::default(),
                AngularVelocity::default(),
                Friction::new(0.4),
                Restitution::new(0.2),
            ),
            position,
        );
    }
    let anchor = place(
        &mut commands,
        config,
        (RigidBody::Static, Collider::sphere(0.2), ChainAnchor),
        Vec3::new(CHAIN_X, CHAIN_Y, 0.0),
    );
    let mut previous = anchor;
    for link in 0..CHAIN_LINKS {
        let x = CHAIN_X + (link as f32 + 1.0) * CHAIN_SPACING;
        let body = place(
            &mut commands,
            config,
            (
                RigidBody::Dynamic,
                Collider::cuboid(1.0, 0.4, 0.4),
                LinearVelocity::default(),
                AngularVelocity::default(),
                Friction::new(0.4),
                ChainLink,
            ),
            Vec3::new(x, CHAIN_Y, 0.0),
        );
        commands.spawn(
            RevoluteJoint::new(previous, body)
                .with_aligned_axis(Vec3::Z)
                .with_local_anchor1(Vec3::new(if link == 0 { 0.0 } else { CHAIN_SPACING * 0.5 }, 0.0, 0.0))
                .with_local_anchor2(Vec3::new(-CHAIN_SPACING * 0.5, 0.0, 0.0)),
        );
        previous = body;
    }
}

fn build_app(bodies: usize, config: Config) -> App {
    let mut app = App::new();
    let mut physics = PhysicsPlugins::default().build();
    if config.disable_transform_sync {
        physics = physics.disable::<PhysicsTransformPlugin>();
    }
    if config.disable_interpolation {
        physics = physics.disable::<PhysicsInterpolationPlugin>();
    }
    if config.disable_sleeping {
        physics = physics.disable::<IslandSleepingPlugin>();
    }
    app.add_plugins((MinimalPlugins, TransformPlugin, physics));
    app.insert_resource(Time::<Fixed>::from_hz(TICK_HZ));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ)));
    app.insert_resource(Gravity(Vec3::new(0.0, GRAVITY_Y, 0.0)));
    app.add_systems(Startup, move |commands: Commands| spawn_scene(commands, bodies, config));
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

struct SceneStats {
    resting: u32,
    fallen: u32,
    lowest_link: f32,
    reach: f32,
    joints: u32,
}

fn scene_stats(app: &mut App) -> SceneStats {
    let balls: Vec<f32> = app
        .world_mut()
        .query_filtered::<(&Position, &RigidBody), Without<ChainLink>>()
        .iter(app.world())
        .filter(|(_, body)| matches!(body, RigidBody::Dynamic))
        .map(|(position, _)| position.0.y)
        .collect();
    let resting = balls.iter().filter(|y| (**y - BALL_RADIUS).abs() < 0.1).count() as u32;
    let fallen = balls.iter().filter(|y| **y < 0.2).count() as u32;
    let anchor = app
        .world_mut()
        .query_filtered::<&Position, With<ChainAnchor>>()
        .iter(app.world())
        .next()
        .map_or(Vec3::ZERO, |position| position.0);
    let links: Vec<Vec3> = app
        .world_mut()
        .query_filtered::<&Position, With<ChainLink>>()
        .iter(app.world())
        .map(|position| position.0)
        .collect();
    let lowest_link = links.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let reach = links.iter().map(|p| p.distance(anchor)).fold(0.0, f32::max);
    let joints = app.world_mut().query::<&RevoluteJoint>().iter(app.world()).count() as u32;
    SceneStats { resting, fallen, lowest_link, reach, joints }
}

fn contacts(app: &App) -> (u32, u32) {
    let graph = app.world().resource::<ContactGraph>();
    let touching = graph.iter_active().filter(|pair| pair.is_touching()).count() as u32;
    (touching, graph.active_pairs().len() as u32)
}

fn apply_inputs(run: &mut Run) {
    let pending = std::mem::take(&mut run.pending);
    if pending.is_empty() {
        return;
    }
    let mut bodies = run.app.world_mut().query::<(&mut LinearVelocity, &RigidBody)>();
    let mut dynamic: Vec<_> = bodies.iter_mut(run.app.world_mut()).filter(|(_, body)| matches!(**body, RigidBody::Dynamic)).collect();
    if dynamic.is_empty() {
        return;
    }
    let count = dynamic.len();
    for (body, impulse) in pending {
        dynamic[body as usize % count].0.0 += impulse;
        run.applied += 1;
    }
}

fn start_with(bodies: u32, config: Config) {
    let mut app = build_app(bodies as usize, config);
    app.finish();
    app.cleanup();
    RUN.with(|cell| *cell.borrow_mut() = Some(Run { app, tick: 0, pending: Vec::new(), applied: 0 }));
}

#[wasm_bindgen]
pub fn start(bodies: u32) {
    start_with(bodies, DEFAULT_CONFIG);
}

#[wasm_bindgen]
pub fn push_input(body: u32, x: f32, y: f32, z: f32) {
    RUN.with(|cell| {
        let mut slot = cell.borrow_mut();
        let run = slot.as_mut().expect("start() first");
        run.pending.push((body, Vec3::new(x, y, z)));
    });
}

#[wasm_bindgen]
pub fn step() -> Vec<u32> {
    RUN.with(|cell| {
        let mut slot = cell.borrow_mut();
        let run = slot.as_mut().expect("start() first");
        apply_inputs(run);
        run.app.update();
        run.tick += 1;
        let hash = state_hash(&mut run.app);
        let stats = scene_stats(&mut run.app);
        let (touching, pairs) = contacts(&run.app);
        vec![
            hash as u32,
            (hash >> 32) as u32,
            run.tick,
            stats.resting,
            stats.joints,
            touching,
            stats.lowest_link.to_bits(),
            pairs,
            run.applied,
            stats.fallen,
            stats.reach.to_bits(),
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_scene(config: Config, ticks: u32) -> Vec<Vec<u32>> {
        start_with(48, config);
        (0..ticks).map(|_| step()).collect()
    }

    fn summary(config: Config, words: &[Vec<u32>]) -> String {
        let last = words.last().expect("ticks ran");
        let pairs = words.iter().map(|w| w[7]).max().unwrap_or(0);
        let reach = words.iter().map(|w| f32::from_bits(w[10])).fold(0.0, f32::max);
        format!("{config:?} fallen {} resting {} max_pairs {pairs} max_reach {reach:.2}", last[9], last[3])
    }

    #[test]
    fn variants_report() {
        let variants = [
            DEFAULT_CONFIG,
            Config { half_space_ground: false, ..DEFAULT_CONFIG },
            Config { with_transform: false, ..DEFAULT_CONFIG },
            Config { disable_transform_sync: true, disable_interpolation: true, disable_sleeping: true, with_transform: false, half_space_ground: false },
            Config { disable_transform_sync: true, disable_interpolation: true, disable_sleeping: true, with_transform: true, half_space_ground: false },
            Config { disable_sleeping: true, ..DEFAULT_CONFIG },
        ];
        for config in variants {
            println!("VARIANT {}", summary(config, &run_scene(config, 640)));
        }
    }

    #[test]
    fn balls_land_on_the_ground_and_touch_it() {
        let words = run_scene(DEFAULT_CONFIG, 640);
        let last = words.last().expect("ticks ran");
        assert_eq!(last[9], 0, "no ball may fall through the ground: {}", summary(DEFAULT_CONFIG, &words));
        assert!(last[3] > 0, "some balls rest on the ground");
        assert!(words.iter().any(|w| w[7] > 0), "the contact graph holds pairs while bodies land");
    }

    #[test]
    fn the_joint_chain_stays_within_reach_of_its_anchor() {
        let words = run_scene(DEFAULT_CONFIG, 640);
        let reach = words.iter().map(|w| f32::from_bits(w[10])).fold(0.0, f32::max);
        assert!(reach < 6.0, "revolute joints must hold the chain: reach {reach}");
    }

    #[test]
    fn two_runs_of_the_scene_give_identical_hashes() {
        let first = run_scene(DEFAULT_CONFIG, 300);
        let second = run_scene(DEFAULT_CONFIG, 300);
        assert_eq!(first, second);
    }
}
