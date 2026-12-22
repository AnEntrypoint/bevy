use super::collider::ColliderReach;
use super::ground_step::{Ground, GroundContact, Motion, StepBody, StepLengths, StepRules};
use crate::globe::GlobeBody;
use avian3d::prelude::{
    AngularDamping, AngularVelocity, Collider, ColliderDisabled, CollisionLayers, CollisionMargin, ComputedAngularInertia, ComputedCenterOfMass, ComputedMass, ConstantAngularAcceleration, ConstantForce, ConstantLinearAcceleration, ConstantLocalAngularAcceleration, ConstantLocalForce,
    ConstantLocalLinearAcceleration, ConstantLocalTorque, ConstantTorque, CustomPositionIntegration, CustomVelocityIntegration, Dominance, Friction, GravityScale, LinearDamping, LinearVelocity, LockedAxes, MaxAngularSpeed, MaxLinearSpeed, Physics, PhysicsSystems, PhysicsTime, Position,
    Restitution, RigidBody, RigidBodyColliders, RigidBodyDisabled, Rotation, Sensor, Sleeping, SpeculativeCcd, SubstepCount, SweptCcd,
};
use avian3d::schedule::LastPhysicsTick;
use bevy::app::PluginGroupBuilder;
use bevy::ecs::query::QueryData;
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
    pub direct: bool,
    pub step: bool,
    pub stepped: u64,
    pub solved: u64,
    pub skipped: u64,
}

impl Default for PhysicsGate {
    fn default() -> Self {
        Self { enabled: true, direct: true, step: true, stepped: 0, solved: 0, skipped: 0 }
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

#[derive(QueryData)]
#[query_data(mutable)]
struct GateBody {
    entity: Entity,
    collider: &'static Collider,
    position: &'static mut Position,
    rotation: &'static mut Rotation,
    linear: &'static mut LinearVelocity,
    angular: &'static mut AngularVelocity,
    kind: &'static RigidBody,
    mass: &'static ComputedMass,
    inertia: &'static ComputedAngularInertia,
    centre_of_mass: &'static ComputedCenterOfMass,
    gravity_scale: Option<&'static GravityScale>,
}

fn isotropic(inertia: &ComputedAngularInertia) -> bool {
    let m = inertia.inverse();
    let near = |a: f32, b: f32| (a - b).abs() <= ISOTROPY_EPSILON;
    near(m.m00, m.m11) && near(m.m11, m.m22) && [m.m01, m.m02, m.m12].iter().all(|x| x.abs() < ISOTROPY_EPSILON)
}

type SpecialSurface = Or<(With<Friction>, With<Restitution>, With<CollisionMargin>, With<Sensor>, With<ColliderDisabled>, With<RigidBodyDisabled>)>;
type SpecialMotion = Or<(
    With<LockedAxes>,
    With<Sleeping>,
    With<LinearDamping>,
    With<AngularDamping>,
    With<MaxLinearSpeed>,
    With<MaxAngularSpeed>,
    With<Dominance>,
    With<SpeculativeCcd>,
    With<SweptCcd>,
    With<CustomVelocityIntegration>,
    With<CustomPositionIntegration>,
)>;
type ConstantPush = Or<(
    With<ConstantForce>,
    With<ConstantTorque>,
    With<ConstantLocalForce>,
    With<ConstantLocalTorque>,
    With<ConstantLinearAcceleration>,
    With<ConstantAngularAcceleration>,
    With<ConstantLocalLinearAcceleration>,
    With<ConstantLocalAngularAcceleration>,
)>;
type SpecialBodies<'w, 's> = Query<'w, 's, (), (Or<(With<GlobeBody>, With<ColliderReach>)>, Or<(SpecialSurface, SpecialMotion, ConstantPush)>)>;
type UnknownColliders<'w, 's> = Query<'w, 's, (), (Or<(With<Collider>, With<RigidBody>)>, Without<GlobeBody>, Without<ColliderReach>)>;
type Grounds<'w, 's> = Query<'w, 's, (Entity, &'static ColliderReach, &'static Collider, &'static Position, &'static Rotation), Without<GlobeBody>>;

#[derive(bevy::ecs::system::SystemParam)]
struct Surroundings<'w, 's> {
    grounds: Grounds<'w, 's>,
    unknown: UnknownColliders<'w, 's>,
    special: SpecialBodies<'w, 's>,
    layers: Query<'w, 's, &'static CollisionLayers, Or<(With<GlobeBody>, With<ColliderReach>)>>,
    parts: Query<'w, 's, &'static RigidBodyColliders, With<GlobeBody>>,
}

impl Surroundings<'_, '_> {
    fn beyond_the_direct_step(&self) -> bool {
        !self.unknown.is_empty() || !self.special.is_empty() || self.layers.iter().any(|layers| *layers != CollisionLayers::default()) || self.parts.iter().any(|parts| parts.iter().count() != 1)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Below {
    Nothing,
    One(Entity),
    Several,
}

#[allow(clippy::too_many_arguments)]
fn gate_physics(
    mut gate: ResMut<PhysicsGate>,
    time: Res<Time>,
    physics: Res<Time<Physics>>,
    substeps: Res<SubstepCount>,
    rules: StepRules,
    mut last_tick: ResMut<LastPhysicsTick>,
    ticks: SystemChangeTick,
    mut bodies: Query<GateBody, With<GlobeBody>>,
    around: Surroundings,
    mut contacts: Local<bevy::platform::collections::HashMap<Entity, GroundContact>>,
    mut bypassed: Local<bool>,
) {
    let timestep = time.delta().mul_f64(physics.relative_speed_f64());
    let dt = timestep.as_secs_f32();
    let spheres: Vec<(Vec3, f32, bool, Below)> = bodies
        .iter()
        .map(|body| {
            let (centre, dynamic) = (body.position.0, body.kind.is_dynamic());
            let reach = bounding_radius(body.collider) + body.linear.0.length() * dt * TRAVEL_REACH_FACTOR + REACH_SLACK_M;
            let mut below = around.grounds.iter().filter(|(_, field, ..)| dynamic && field.reaches(centre, reach)).map(|(ground, ..)| ground);
            let ground = match (below.next(), below.next()) {
                (None, _) => Below::Nothing,
                (Some(ground), None) => Below::One(ground),
                _ => Below::Several,
            };
            (centre, reach, dynamic, ground)
        })
        .collect();
    let near_each_other = spheres
        .iter()
        .enumerate()
        .any(|(index, &(centre, reach, dynamic, _))| spheres[index + 1..].iter().any(|&(other, other_reach, other_dynamic, _)| (dynamic || other_dynamic) && centre.distance(other) <= reach + other_reach));
    let on_ground = spheres.iter().any(|sphere| sphere.3 != Below::Nothing);
    let on_several = spheres.iter().any(|sphere| sphere.3 == Below::Several);
    let beyond_free_flight = bodies.iter().any(|body| body.kind.is_static() || (body.kind.is_dynamic() && !isotropic(body.inertia)));
    gate.step = !gate.enabled || physics.is_paused() || dt <= 0.0 || (on_ground && !gate.direct) || on_several || near_each_other || beyond_free_flight || around.beyond_the_direct_step();
    if gate.step {
        gate.stepped += 1;
        contacts.clear();
        if std::mem::take(&mut *bypassed) {
            for mut body in &mut bodies {
                body.position.set_changed();
            }
        }
        return;
    }
    if on_ground {
        gate.solved += 1;
    } else {
        gate.skipped += 1;
    }
    *bypassed = true;
    let lengths = StepLengths { step: dt, substep: timestep.div_f64(f64::from(substeps.0)).as_secs_f32(), substeps: substeps.0 };
    for (mut body, sphere) in (&mut bodies).into_iter().zip(&spheres) {
        let motion = Motion { position: body.position.0, rotation: body.rotation.0, linear: body.linear.0, angular: body.angular.0 };
        let Below::One(ground) = sphere.3 else {
            contacts.remove(&body.entity);
            (body.position.0, body.rotation.0) = fly(&motion, lengths);
            continue;
        };
        let contact = contacts.entry(body.entity).or_insert_with(|| GroundContact::new(ground));
        if contact.ground != ground {
            *contact = GroundContact::new(ground);
        }
        let (_, _, collider, position, rotation) = around.grounds.get(ground).expect("the ground found above");
        let part = StepBody { collider: body.collider, mass: body.mass, inertia: body.inertia, centre_of_mass: body.centre_of_mass, gravity_scale: body.gravity_scale.map_or(1.0, |scale| scale.0) };
        let moved = contact.step(&motion, &part, &Ground { collider, position: position.0, rotation: rotation.0 }, &rules, lengths);
        (body.position.0, body.rotation.0, body.linear.0, body.angular.0) = (moved.position, moved.rotation, moved.linear, moved.angular);
    }
    last_tick.0 = ticks.this_run();
}

fn fly(motion: &Motion, lengths: StepLengths) -> (Vec3, Quat) {
    let mut delta = Vec3::ZERO;
    let mut turn = Quat::IDENTITY;
    for _ in 0..lengths.substeps {
        delta += motion.linear * lengths.substep;
        turn = Quat::from_scaled_axis(motion.angular * lengths.substep) * turn;
    }
    let turned = turn * motion.rotation;
    (motion.position + delta, turned * (0.5 * (3.0 - turned.length_squared())))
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
        assert!(gate.skipped > 60 && gate.solved > 60 && gate.stepped <= STARTUP_STEPS, "the drop should be skipped in flight and solved directly near the field: {gate:?}");
        assert_eq!(first_difference(&reference, &gated), None, "the gated drop left the reference trajectory");
        assert_eq!(first_difference(&reference, &planet), None, "the planet plugin set left the reference trajectory");
        assert_eq!((planet_gate.skipped, planet_gate.solved, planet_gate.stepped), (gate.skipped, gate.solved, gate.stepped));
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
        assert!(gate.skipped > 150 && gate.solved > 90 && gate.stepped <= STARTUP_STEPS, "{gate:?}");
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
        assert_eq!((gate.skipped, gate.solved), (0, 0), "{gate:?}");
    }

    #[test]
    fn a_body_rolling_across_the_field_follows_the_same_bits_without_the_solver() {
        let rolling = |gated: bool, plugins: PluginGroupBuilder| {
            let mut app = app(plugins, gated, 1.6, None);
            let along = field_pose().rotation * Vec3::new(4.0, 0.0, 2.5);
            let mut bodies = app.world_mut().query_filtered::<&mut LinearVelocity, With<GlobeBody>>();
            bodies.single_mut(app.world_mut()).unwrap().0 = along;
            trajectory(app)
        };
        let (reference, _) = rolling(false, viewer_physics_plugins());
        let (direct, gate) = rolling(true, planet_physics_plugins());
        assert!(gate.solved > 250 && gate.stepped <= STARTUP_STEPS, "{gate:?}");
        let travelled = |frame: &[u32; 10]| Vec3::new(f32::from_bits(frame[0]), f32::from_bits(frame[1]), f32::from_bits(frame[2]));
        assert!(travelled(&reference[0]).distance(travelled(&reference[FRAMES - 1])) > 3.0, "the body should roll across several cells");
        assert_eq!(first_difference(&reference, &direct), None, "the rolling body left the reference trajectory");
    }

    #[test]
    fn a_special_body_keeps_every_step() {
        let mut gated = app(planet_physics_plugins(), true, 1.6, None);
        let body = gated.world_mut().query_filtered::<Entity, With<GlobeBody>>().single(gated.world()).unwrap();
        gated.world_mut().entity_mut(body).insert(Friction::new(0.1));
        let (_, gate) = trajectory(gated);
        assert_eq!((gate.skipped, gate.solved), (0, 0), "{gate:?}");
    }
}
