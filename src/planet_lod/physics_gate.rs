use super::collider::ColliderReach;
use crate::globe::GlobeBody;
use avian3d::prelude::{AngularVelocity, Collider, ComputedAngularInertia, LinearVelocity, LockedAxes, Physics, PhysicsSystems, PhysicsTime, Position, RigidBody, Rotation, Sleeping, SubstepCount};
use avian3d::schedule::LastPhysicsTick;
use bevy::app::PluginGroupBuilder;
use bevy::ecs::system::SystemChangeTick;
use bevy::prelude::*;

const REACH_SLACK_M: f32 = 1.0;
const TRAVEL_REACH_FACTOR: f32 = 2.0;
const ISOTROPY_EPSILON: f32 = 1e-6;

pub fn viewer_physics_plugins() -> PluginGroupBuilder {
    avian3d::prelude::PhysicsPlugins::default()
        .build()
        .disable::<avian3d::dynamics::rigid_body::body_size_metrics::BodySizeMetricsPlugin<Collider>>()
}

pub fn planet_physics_plugins() -> PluginGroupBuilder {
    viewer_physics_plugins()
        .disable::<avian3d::prelude::JointPlugin>()
        .disable::<avian3d::prelude::SpatialQueryPlugin>()
        .disable::<avian3d::prelude::PhysicsInterpolationPlugin>()
}

#[derive(Resource, Debug, Clone, Copy)]
pub struct PhysicsGate {
    pub enabled: bool,
    pub step: bool,
    pub stepped: u64,
    pub skipped: u64,
}

impl Default for PhysicsGate {
    fn default() -> Self {
        Self { enabled: true, step: true, stepped: 0, skipped: 0 }
    }
}

pub struct PhysicsGatePlugin;

impl Plugin for PhysicsGatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PhysicsGate>()
            .add_systems(FixedPostUpdate, gate_physics.after(PhysicsSystems::Prepare).before(PhysicsSystems::StepSimulation))
            .configure_sets(FixedPostUpdate, PhysicsSystems::StepSimulation.run_if(|gate: Res<PhysicsGate>| gate.step));
    }
}

fn bounding_radius(collider: &Collider) -> f32 {
    let local = avian3d::collision::collider::SimpleCollider::aabb(collider, Vec3::ZERO, Quat::IDENTITY, 0.0);
    local.min.abs().max(local.max.abs()).length()
}

type FreeBodies<'w, 's> = Query<
    'w,
    's,
    (&'static Collider, &'static mut Position, &'static mut Rotation, &'static LinearVelocity, &'static AngularVelocity, &'static RigidBody, &'static ComputedAngularInertia, Has<LockedAxes>, Has<Sleeping>),
    With<GlobeBody>,
>;

fn isotropic(inertia: &ComputedAngularInertia) -> bool {
    let m = inertia.inverse();
    let near = |a: f32, b: f32| (a - b).abs() <= ISOTROPY_EPSILON;
    near(m.m00, m.m11) && near(m.m11, m.m22) && [m.m01, m.m02, m.m12].iter().all(|x| x.abs() < ISOTROPY_EPSILON)
}
type UnknownColliders<'w, 's> = Query<'w, 's, (), (Or<(With<Collider>, With<RigidBody>)>, Without<GlobeBody>, Without<ColliderReach>)>;

#[allow(clippy::too_many_arguments)]
fn gate_physics(mut gate: ResMut<PhysicsGate>, time: Res<Time>, physics: Res<Time<Physics>>, substeps: Res<SubstepCount>, mut last_tick: ResMut<LastPhysicsTick>, ticks: SystemChangeTick, mut bodies: FreeBodies, reaches: Query<&ColliderReach>, unknown: UnknownColliders, mut flying: Local<bool>) {
    let timestep = time.delta().mul_f64(physics.relative_speed_f64());
    let dt = timestep.as_secs_f32();
    let spheres: Vec<(Vec3, f32, bool)> = bodies
        .iter()
        .map(|(collider, position, _, velocity, _, body, ..)| (position.0, bounding_radius(collider) + velocity.0.length() * dt * TRAVEL_REACH_FACTOR + REACH_SLACK_M, body.is_dynamic()))
        .collect();
    let near_ground = spheres.iter().any(|&(centre, reach, dynamic)| dynamic && reaches.iter().any(|field| field.reaches(centre, reach)));
    let near_each_other = spheres
        .iter()
        .enumerate()
        .any(|(index, &(centre, reach, dynamic))| spheres[index + 1..].iter().any(|&(other, other_reach, other_dynamic)| (dynamic || other_dynamic) && centre.distance(other) <= reach + other_reach));
    let beyond_free_flight = bodies.iter().any(|(_, _, _, _, _, body, inertia, locked, sleeping)| body.is_static() || locked || sleeping || (body.is_dynamic() && !isotropic(inertia)));
    gate.step = !gate.enabled || physics.is_paused() || !unknown.is_empty() || near_ground || near_each_other || beyond_free_flight;
    if gate.step {
        gate.stepped += 1;
        if std::mem::take(&mut *flying) {
            for (_, mut position, ..) in &mut bodies {
                position.set_changed();
            }
        }
        return;
    }
    gate.skipped += 1;
    *flying = true;
    let count = substeps.0;
    let substep = timestep.div_f64(f64::from(count)).as_secs_f32();
    for (_, mut position, mut rotation, velocity, angular, ..) in &mut bodies {
        let mut delta = Vec3::ZERO;
        let mut turn = Quat::IDENTITY;
        for _ in 0..count {
            delta += velocity.0 * substep;
            turn = Quat::from_scaled_axis(angular.0 * substep) * turn;
        }
        let turned = turn * rotation.0;
        rotation.0 = turned * (0.5 * (3.0 - turned.length_squared()));
        position.0 += delta;
    }
    last_tick.0 = ticks.this_run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::{GravityScale, Rotation};
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    const FRAMES: usize = 300;
    const GRAVITY: f32 = 9.81;
    const DROP_HEIGHT_M: f32 = 30.0;
    const CRUISE_HEIGHT_M: f32 = 60.0;
    const FIELD_TILT_RAD: f32 = 0.7;
    const STARTUP_STEPS: u64 = 2;

    #[derive(Resource, Clone, Copy)]
    struct FieldUp(Vec3);

    #[derive(Resource, Clone)]
    struct Teleport(Vec<Option<Vec3>>, usize);

    fn fall(up: Res<FieldUp>, time: Res<Time<Fixed>>, mut bodies: Query<(&mut LinearVelocity, &RigidBody), With<GlobeBody>>) {
        for (mut velocity, body) in &mut bodies {
            if body.is_dynamic() {
                velocity.0 -= up.0 * GRAVITY * time.delta_secs();
            }
        }
    }

    fn teleport(mut plan: ResMut<Teleport>, mut bodies: Query<&mut Transform, With<GlobeBody>>) {
        let frame = plan.1;
        plan.1 += 1;
        if let Some(target) = plan.0.get(frame).copied().flatten() {
            for mut transform in &mut bodies {
                transform.set_if_neq(Transform::from_translation(target));
            }
        }
    }

    fn field_pose() -> Transform {
        Transform::from_xyz(3.0, -2.0, 5.0).with_rotation(Quat::from_rotation_z(FIELD_TILT_RAD) * Quat::from_rotation_x(0.2))
    }

    fn field() -> Collider {
        let heights: Vec<Vec<f32>> = (0..33).map(|i| (0..33).map(|j| ((i * 7 + j * 3) % 11) as f32 * 0.07).collect()).collect();
        Collider::heightfield(heights, Vec3::new(64.0, 1.0, 64.0))
    }

    fn app(plugins: PluginGroupBuilder, gated: bool, start_height: f32, teleport_to: Option<f32>) -> App {
        app_with_plan(plugins, gated, start_height, vec![teleport_to; FRAMES])
    }

    fn app_with_plan(plugins: PluginGroupBuilder, gated: bool, start_height: f32, heights: Vec<Option<f32>>) -> App {
        app_with_body(plugins, gated, start_height, heights, RigidBody::Dynamic)
    }

    fn app_with_body(plugins: PluginGroupBuilder, gated: bool, start_height: f32, heights: Vec<Option<f32>>, body: RigidBody) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, plugins, PhysicsGatePlugin));
        app.insert_resource(Time::<Fixed>::from_hz(60.0)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
        app.insert_resource(PhysicsGate { enabled: gated, ..default() });
        let pose = field_pose();
        let up = pose.rotation * Vec3::Y;
        let targets = heights.iter().map(|height| height.map(|height| pose.translation + pose.rotation * Vec3::new(1.5, height, -2.5))).collect();
        app.insert_resource(FieldUp(up)).insert_resource(Teleport(targets, 0));
        app.add_systems(FixedUpdate, fall).add_systems(Update, teleport);
        let collider = field();
        let reach = ColliderReach::of(&collider, &pose).expect("an unscaled pose");
        app.world_mut().spawn((RigidBody::Static, collider, pose, reach));
        let start = pose.translation + pose.rotation * Vec3::new(1.5, start_height, -2.5);
        app.world_mut().spawn((GlobeBody::default(), body, Collider::sphere(0.5), GravityScale(0.0), LinearVelocity::default(), Transform::from_translation(start)));
        app.finish();
        app.cleanup();
        app
    }

    fn trajectory(mut app: App) -> (Vec<[u32; 10]>, PhysicsGate) {
        let mut frames = Vec::new();
        for _ in 0..FRAMES {
            app.update();
            let mut bodies = app.world_mut().query_filtered::<(&Position, &LinearVelocity, &Rotation), With<GlobeBody>>();
            let (position, velocity, rotation) = bodies.single(app.world()).unwrap();
            let bits = [position.0.x, position.0.y, position.0.z, velocity.0.x, velocity.0.y, velocity.0.z, rotation.0.x, rotation.0.y, rotation.0.z, rotation.0.w].map(f32::to_bits);
            frames.push(bits);
        }
        (frames, *app.world().resource::<PhysicsGate>())
    }

    fn first_difference(a: &[[u32; 10]], b: &[[u32; 10]]) -> Option<usize> {
        a.iter().zip(b).position(|(x, y)| x != y)
    }

    #[test]
    fn a_body_dropped_onto_a_field_follows_the_same_bits_with_the_gate_and_the_planet_plugins() {
        let (reference, ungated) = trajectory(app(viewer_physics_plugins(), false, DROP_HEIGHT_M, None));
        let (gated, gate) = trajectory(app(viewer_physics_plugins(), true, DROP_HEIGHT_M, None));
        let (planet, planet_gate) = trajectory(app(planet_physics_plugins(), true, DROP_HEIGHT_M, None));
        assert_eq!(ungated.skipped, 0);
        assert!(gate.skipped > 60 && gate.stepped > 60, "the drop should be skipped in flight and stepped near the field: {gate:?}");
        assert_eq!(first_difference(&reference, &gated), None, "the gated drop left the reference trajectory");
        assert_eq!(first_difference(&reference, &planet), None, "the planet plugin set left the reference trajectory");
        assert_eq!((planet_gate.skipped, planet_gate.stepped), (gate.skipped, gate.stepped));
        let rest = reference.last().unwrap();
        let resting = Vec3::new(f32::from_bits(rest[0]), f32::from_bits(rest[1]), f32::from_bits(rest[2]));
        let height = (field_pose().rotation.inverse() * (resting - field_pose().translation)).y;
        assert!((0.4..1.4).contains(&height), "the body should rest on the field, it is {height} m above its origin");
    }

    #[test]
    fn a_body_held_high_above_the_field_never_steps_and_keeps_the_reference_bits() {
        let (reference, _) = trajectory(app(viewer_physics_plugins(), false, CRUISE_HEIGHT_M, Some(CRUISE_HEIGHT_M)));
        let (gated, gate) = trajectory(app(planet_physics_plugins(), true, CRUISE_HEIGHT_M, Some(CRUISE_HEIGHT_M)));
        assert!(gate.stepped <= STARTUP_STEPS, "{gate:?}");
        assert!(gate.skipped + gate.stepped >= FRAMES as u64 - 1 && gate.skipped >= FRAMES as u64 - 1 - STARTUP_STEPS, "{gate:?}");
        let differs = first_difference(&reference, &gated);
        let show = |frame: &[u32; 10]| frame.map(f32::from_bits);
        assert_eq!(differs, None, "the held body left the reference trajectory: {:?} against {:?}, previous {:?} against {:?}", differs.map(|i| show(&reference[i])), differs.map(|i| show(&gated[i])), differs.map(|i| show(&reference[i - 1])), differs.map(|i| show(&gated[i - 1])));
    }

    #[test]
    fn a_body_teleported_down_onto_the_field_and_back_up_keeps_the_reference_bits() {
        let plan = |frame: usize| match frame {
            0..100 => Some(CRUISE_HEIGHT_M),
            100..110 => Some(1.2),
            110..200 => None,
            _ => Some(CRUISE_HEIGHT_M),
        };
        let heights: Vec<Option<f32>> = (0..FRAMES).map(plan).collect();
        let (reference, _) = trajectory(app_with_plan(viewer_physics_plugins(), false, CRUISE_HEIGHT_M, heights.clone()));
        let (gated, gate) = trajectory(app_with_plan(planet_physics_plugins(), true, CRUISE_HEIGHT_M, heights));
        assert!(gate.skipped > 150 && gate.stepped > 90, "{gate:?}");
        assert_eq!(first_difference(&reference, &gated), None, "the teleported body left the reference trajectory");
    }

    #[test]
    fn a_kinematic_body_held_against_the_field_never_steps_and_keeps_the_reference_bits() {
        let plan = |frame: usize| Some(if frame % 50 < 25 { 0.3 } else { 0.9 });
        let heights: Vec<Option<f32>> = (0..FRAMES).map(plan).collect();
        let (reference, _) = trajectory(app_with_body(viewer_physics_plugins(), false, 0.3, heights.clone(), RigidBody::Kinematic));
        let (gated, gate) = trajectory(app_with_body(planet_physics_plugins(), true, 0.3, heights, RigidBody::Kinematic));
        assert!(gate.stepped <= STARTUP_STEPS, "{gate:?}");
        assert_eq!(first_difference(&reference, &gated), None, "the held kinematic body left the reference trajectory");
    }

    #[test]
    fn an_unknown_collider_keeps_every_step() {
        let mut gated = app(planet_physics_plugins(), true, CRUISE_HEIGHT_M, Some(CRUISE_HEIGHT_M));
        gated.world_mut().spawn((RigidBody::Static, Collider::cuboid(1.0, 1.0, 1.0), Transform::from_xyz(500.0, 0.0, 0.0)));
        let (_, gate) = trajectory(gated);
        assert_eq!(gate.skipped, 0, "{gate:?}");
    }
}
