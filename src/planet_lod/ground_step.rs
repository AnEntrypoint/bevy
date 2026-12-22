use avian3d::collision::collider::contact_query::contact_manifolds;
use avian3d::collision::contact_types::ContactId;
use avian3d::dynamics::solver::contact::{ContactConstraint, ContactConstraintPoint, ContactNormalPart, ContactTangentPart};
use avian3d::dynamics::solver::softness_parameters::{SoftnessCoefficients, SoftnessParameters};
use avian3d::dynamics::solver::solver_body::{SolverBody, SolverBodyIndex, SolverBodyInertia};
use avian3d::dynamics::solver::SolverConfig;
use avian3d::prelude::{Collider, ComputedAngularInertia, ComputedCenterOfMass, ComputedMass, ContactManifold, DefaultFriction, DefaultRestitution, Gravity, LockedAxes, NarrowPhaseConfig, PhysicsLengthUnit};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

const MATCH_DISTANCE: f32 = 0.1;
const MANIFOLDS_MATCHED: usize = 4;
const POINTS_KEPT: usize = 4;
const SOLVE_COLOURS: usize = 22;

#[derive(SystemParam)]
pub struct StepRules<'w> {
    narrow: Res<'w, NarrowPhaseConfig>,
    solver: Res<'w, SolverConfig>,
    unit: Res<'w, PhysicsLengthUnit>,
    friction: Res<'w, DefaultFriction>,
    restitution: Res<'w, DefaultRestitution>,
    gravity: Res<'w, Gravity>,
}

#[derive(Clone, Copy)]
pub struct StepLengths {
    pub step: f32,
    pub substep: f32,
    pub substeps: u32,
}

#[derive(Clone, Copy)]
pub struct Motion {
    pub position: Vec3,
    pub rotation: Quat,
    pub linear: Vec3,
    pub angular: Vec3,
}

pub struct StepBody<'a> {
    pub collider: &'a Collider,
    pub mass: &'a ComputedMass,
    pub inertia: &'a ComputedAngularInertia,
    pub centre_of_mass: &'a ComputedCenterOfMass,
    pub gravity_scale: f32,
}

pub struct Ground<'a> {
    pub collider: &'a Collider,
    pub position: Vec3,
    pub rotation: Quat,
}

struct Evaluated {
    body: Quat,
    ground: Quat,
    translation: Vec3,
}

pub struct GroundContact {
    pub ground: Entity,
    manifolds: Vec<ContactManifold>,
    evaluated: Option<Evaluated>,
}

impl GroundContact {
    pub fn new(ground: Entity) -> Self {
        Self { ground, manifolds: Vec::new(), evaluated: None }
    }

    pub fn step(&mut self, motion: &Motion, body: &StepBody, ground: &Ground, rules: &StepRules, lengths: StepLengths) -> Motion {
        self.find_contacts(motion, body, ground, rules, lengths.step);
        self.solve(motion, body, rules, lengths)
    }

    fn reuse(&mut self, motion: &Motion, body: &StepBody, ground: &Ground, rules: &StepRules) -> bool {
        let Some(last) = &self.evaluated else {
            return false;
        };
        let reach = rules.unit.0 * rules.narrow.recycle_distance;
        let tolerance = if self.manifolds.is_empty() { reach.min(rules.unit.0 * rules.narrow.contact_tolerance) } else { reach };
        let turned = |now: Quat, then: Quat| now.dot(then) * now.dot(then);
        let least_turn = bevy::math::ops::cos(rules.narrow.recycle_angle * 0.5);
        let offset = ground.position - motion.position;
        let local_offset = motion.rotation.inverse() * offset;
        let kept = reach > 0.0 && turned(motion.rotation, last.body).min(turned(ground.rotation, last.ground)) > least_turn * least_turn && local_offset.distance_squared(last.translation) < tolerance * tolerance;
        if kept {
            let body_turn = Mat3::from_quat(motion.rotation * last.body.inverse());
            let ground_turn = Mat3::from_quat(ground.rotation * last.ground.inverse());
            let centres = Vec3::ZERO - motion.rotation * body.centre_of_mass.0 + offset;
            for manifold in &mut self.manifolds {
                for point in &mut manifold.points {
                    let separation = centres + (ground_turn * point.anchor2 - body_turn * point.anchor1);
                    point.penetration = point.base_penetration - separation.dot(manifold.normal);
                }
            }
        }
        kept
    }

    fn find_contacts(&mut self, motion: &Motion, body: &StepBody, ground: &Ground, rules: &StepRules, step: f32) {
        if self.reuse(motion, body, ground, rules) {
            return;
        }
        self.evaluated = Some(Evaluated { body: motion.rotation, ground: ground.rotation, translation: motion.rotation.inverse() * (ground.position - motion.position) });
        let margin = rules.unit.0 * rules.narrow.contact_tolerance;
        let friction = rules.friction.0.combine(rules.friction.0).dynamic_coefficient;
        let restitution = rules.restitution.0.combine(rules.restitution.0).coefficient;
        let centre = motion.rotation * body.centre_of_mass.0;
        let before = std::mem::take(&mut self.manifolds);
        contact_manifolds(body.collider, motion.position, motion.rotation, ground.collider, ground.position, ground.rotation, margin, &mut self.manifolds);
        self.manifolds.retain_mut(|manifold| {
            manifold.friction = friction;
            manifold.restitution = restitution;
            let normal = manifold.normal;
            manifold.points.retain_mut(|point| {
                point.anchor1 += Vec3::ZERO - centre;
                point.normal_speed = (Vec3::ZERO - motion.linear + Vec3::ZERO - motion.angular.cross(point.anchor1)).dot(normal);
                -point.penetration < margin || point.normal_speed * step - point.penetration < margin
            });
            if manifold.points.len() > POINTS_KEPT {
                manifold.prune_points();
            }
            !manifold.points.is_empty()
        });
        if self.manifolds.len() <= MANIFOLDS_MATCHED && rules.narrow.match_contacts {
            for manifold in &mut self.manifolds {
                for old in &before {
                    manifold.match_contacts(&old.points, MATCH_DISTANCE * rules.unit.0);
                }
            }
        }
    }

    fn solve(&mut self, motion: &Motion, body: &StepBody, rules: &StepRules, lengths: StepLengths) -> Motion {
        let inertia = SolverBodyInertia::new(body.mass.inverse(), body.inertia.rotated(motion.rotation).inverse(), LockedAxes::default(), 0, true);
        let softness = ground_softness(&rules.solver, lengths);
        let mut constraints: Vec<ContactConstraint> = solve_order(self.manifolds.len()).map(|index| constraint(&self.manifolds[index], index, &inertia, motion.linear, softness, rules.narrow.match_contacts)).collect();
        let mut solver = SolverBody { linear_velocity: motion.linear, angular_velocity: motion.angular, ..default() };
        let fall = rules.gravity.0 * body.gravity_scale * lengths.substep;
        let push_out = rules.solver.max_overlap_solve_speed * rules.unit.0;
        let fixed = &SolverBodyInertia::DUMMY;
        for _ in 0..lengths.substeps {
            solver.linear_velocity += fall;
            solver.angular_velocity += Vec3::ZERO;
            for constraint in &constraints {
                constraint.warm_start(&mut solver, &mut SolverBody::DUMMY.clone(), &inertia, fixed, rules.solver.warm_start_coefficient);
            }
            for constraint in &mut constraints {
                constraint.solve::<true>(&mut solver, &mut SolverBody::DUMMY.clone(), &inertia, fixed, lengths.substep, push_out);
            }
            solver.delta_position += solver.linear_velocity * lengths.substep;
            solver.delta_rotation = Quat::from_scaled_axis(solver.angular_velocity * lengths.substep) * solver.delta_rotation;
            for constraint in &mut constraints {
                constraint.solve::<false>(&mut solver, &mut SolverBody::DUMMY.clone(), &inertia, fixed, lengths.substep, push_out);
            }
        }
        for constraint in constraints.iter_mut().filter(|constraint| constraint.restitution != 0.0) {
            let rounds = if constraint.points.len() > 1 { rules.solver.restitution_iterations } else { 1 };
            for _ in 0..rounds {
                constraint.apply_restitution(&mut solver, &mut SolverBody::DUMMY.clone(), &inertia, fixed, rules.solver.restitution_threshold * rules.unit.0);
            }
        }
        for constraint in &constraints {
            for (point, solved) in self.manifolds[constraint.manifold_index].points.iter_mut().zip(&constraint.points) {
                point.warm_start_normal_impulse = solved.normal_part.impulse;
                point.warm_start_tangent_impulse = solved.tangent_part.as_ref().map_or(Vec2::ZERO, |part| part.impulse);
                point.normal_impulse = solved.normal_part.total_impulse;
            }
        }
        let turned = solver.delta_rotation * motion.rotation;
        let rotation = turned * (0.5 * (3.0 - turned.length_squared()));
        let centre_shift = motion.rotation * body.centre_of_mass.0 - rotation * body.centre_of_mass.0;
        Motion { position: motion.position + (solver.delta_position + centre_shift), rotation, linear: solver.linear_velocity, angular: solver.angular_velocity }
    }
}

fn solve_order(manifolds: usize) -> impl Iterator<Item = usize> {
    (SOLVE_COLOURS..manifolds).chain((0..manifolds.min(SOLVE_COLOURS)).rev())
}

fn ground_softness(solver: &SolverConfig, lengths: StepLengths) -> SoftnessCoefficients {
    let highest = 1.0 / (lengths.step * 2.0);
    let frequency = solver.contact_frequency_factor * highest.min(0.25 / lengths.substep);
    SoftnessParameters::new(solver.contact_damping_ratio, 2.0 * frequency).compute_coefficients(lengths.substep)
}

fn tangents(normal: Vec3, velocity: Vec3) -> [Vec3; 2] {
    let force = -normal;
    let relative = velocity - Vec3::ZERO;
    let tangent = (relative - force * force.dot(relative)).try_normalize().unwrap_or(force.any_orthonormal_vector());
    [tangent, force.cross(tangent)]
}

fn constraint(manifold: &ContactManifold, manifold_index: usize, inertia: &SolverBodyInertia, velocity: Vec3, softness: SoftnessCoefficients, warm: bool) -> ContactConstraint {
    let inverse_mass = inertia.effective_inv_mass() + Vec3::ZERO;
    let turning = inertia.effective_inv_angular_inertia();
    let still = SolverBodyInertia::DUMMY.effective_inv_angular_inertia();
    let tangents = tangents(manifold.normal, velocity);
    let points = manifold
        .points
        .iter()
        .map(|point| ContactConstraintPoint {
            normal_part: ContactNormalPart::generate(inverse_mass, &turning, &still, point.anchor1, point.anchor2, manifold.normal, warm.then_some(point.warm_start_normal_impulse), softness),
            tangent_part: (manifold.friction > 0.0).then(|| ContactTangentPart::generate(inverse_mass, &turning, &still, point.anchor1, point.anchor2, tangents, warm.then_some(point.warm_start_tangent_impulse))),
            anchor1: point.anchor1,
            anchor2: point.anchor2,
            normal_speed: point.normal_speed,
            initial_separation: -point.penetration - (point.anchor2 - point.anchor1).dot(manifold.normal),
        })
        .collect();
    ContactConstraint {
        body_index1: SolverBodyIndex::INVALID,
        body_index2: SolverBodyIndex::INVALID,
        relative_dominance: inertia.dominance() - SolverBodyInertia::DUMMY.dominance(),
        friction: manifold.friction,
        restitution: manifold.restitution,
        tangent_velocity: manifold.tangent_velocity,
        normal: manifold.normal,
        tangent1: tangents[0],
        points,
        contact_id: ContactId(0),
        manifold_index,
    }
}
