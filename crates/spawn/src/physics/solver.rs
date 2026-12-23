use avian3d::{
    collision::contact_types::ContactId,
    dynamics::solver::{
        contact::{ContactConstraint, ContactConstraintPoint, ContactNormalPart, ContactTangentPart},
        softness_parameters::{SoftnessCoefficients, SoftnessParameters},
        solver_body::{SolverBody, SolverBodyIndex, SolverBodyInertia},
    },
    math::SymmetricTensor,
    prelude::LockedAxes,
};
use bevy::math::{DMat3, DQuat, DVec3, Quat, Vec2, Vec3};

use super::{
    joints::{Held, Joints},
    layout::{self, BODY, DYNAMIC, FLAT, HEAD, JOINT, KINEMATIC, MANIFOLD, POINT, STATIC, TOLD, UPRIGHT},
};

const PASSES_PER_PART: usize = 2;
const TREE_PASSES: usize = 3;
const DEEP_PASSES: usize = 4;
const CONTACT_HERTZ: f64 = 30.0;
const CONTACT_DAMPING: f32 = 10.0;
const PARTING_SPEED: f32 = 4.0;
const QUARTER_TURN: f64 = std::f64::consts::FRAC_PI_2;
const FAST: f64 = 1e6;
const TRICE: f64 = 9.0;
const FOOT: f64 = 0.7;

#[derive(Debug, PartialEq)]
pub enum Refused {
    Version,
    Short,
    Slot,
}

#[derive(Clone, Copy, Default)]
struct Facts {
    x: DVec3,
    now: DQuat,
    inverse_mass: f64,
    inertia: DMat3,
    world: DMat3,
    damp: [f64; 2],
    push: DVec3,
    spin: DVec3,
    told: DVec3,
    told_turn: DVec3,
    bear: f64,
    belt: Vec3,
    roll: f64,
    friction: f64,
    restitution: f64,
    kind: u8,
    lock: u8,
    round: bool,
    even: bool,
    lean: Option<(DVec3, f64)>,
    swift: f64,
}

#[derive(Clone, Copy, Default)]
struct Extra {
    a: usize,
    b: usize,
    slot: usize,
    cap: f32,
    roll: f32,
    roll_mass: f32,
    belted: bool,
    deep: bool,
    height: f64,
    gaps: [f32; 4],
    most: [f32; 4],
    before: [f32; 4],
    last: [f32; 4],
}

#[derive(Default)]
pub struct Solver {
    facts: Vec<Facts>,
    turned: Vec<DVec3>,
    bodies: Vec<SolverBody>,
    inertias: Vec<SolverBodyInertia>,
    contacts: Vec<ContactConstraint>,
    extras: Vec<Extra>,
    order: Vec<usize>,
    trees: Vec<usize>,
    joints: Joints,
    island: Vec<usize>,
}

fn three(room: &[f64], at: usize) -> DVec3 {
    DVec3::new(room[at], room[at + 1], room[at + 2])
}

fn lay(room: &mut [f64], at: usize, v: DVec3) {
    room[at] = v.x;
    room[at + 1] = v.y;
    room[at + 2] = v.z;
}

fn tensor(m: DMat3) -> SymmetricTensor {
    SymmetricTensor {
        m00: m.x_axis.x as f32,
        m01: m.x_axis.y as f32,
        m02: m.x_axis.z as f32,
        m11: m.y_axis.y as f32,
        m12: m.y_axis.z as f32,
        m22: m.z_axis.z as f32,
    }
}

fn root(island: &mut [usize], mut i: usize) -> usize {
    while island[i] != i {
        island[i] = island[island[i]];
        i = island[i];
    }
    i
}

fn pair<T>(all: &mut [T], a: usize, b: usize) -> (&mut T, &mut T) {
    if a < b {
        let (low, high) = all.split_at_mut(b);
        (&mut low[a], &mut high[0])
    } else {
        let (low, high) = all.split_at_mut(a);
        (&mut high[0], &mut low[b])
    }
}

impl Facts {
    fn locked(&self) -> LockedAxes {
        let mut axes = LockedAxes::new();
        if self.lock & FLAT != 0 {
            axes = axes.lock_translation_z().lock_rotation_x().lock_rotation_y();
        }
        if self.lock & UPRIGHT != 0 {
            axes = axes.lock_rotation_x().lock_rotation_y().lock_rotation_z();
        }
        axes
    }

    fn turn_inertia(&mut self) {
        let r = DMat3::from_quat(self.now);
        self.world = r * self.inertia * r.transpose();
    }

    fn touched_as(&self) -> SolverBodyInertia {
        let mut inverse = self.world;
        if let Some((along, share)) = self.lean {
            let keeps = DMat3::IDENTITY
                - DMat3::from_cols(along * along.x, along * along.y, along * along.z) * (1.0 - share);
            inverse = keeps * inverse * keeps;
        }
        SolverBodyInertia::new(self.inverse_mass as f32, tensor(inverse), self.locked(), 0, self.moves())
    }

    fn moves(&self) -> bool {
        self.kind == DYNAMIC && self.inverse_mass > 0.0
    }
}

impl Solver {
    pub fn solve(&mut self, room: &mut [f64]) -> Result<(), Refused> {
        use layout::head;
        if room.len() < HEAD || room[head::VERSION] != layout::VERSION {
            return Err(Refused::Version);
        }
        let bodies = room[head::BODIES] as usize;
        let manifolds = room[head::MANIFOLDS] as usize;
        let joints = room[head::JOINTS] as usize;
        if room.len() < layout::room(bodies, manifolds, joints) {
            return Err(Refused::Short);
        }
        let dt = room[head::DT];
        let passes = (room[head::PARTS] as usize).max(1) * PASSES_PER_PART;
        let h = dt / passes as f64;
        let gravity = three(room, head::GRAVITY);
        let bounce = room[head::BOUNCE];
        let manifolds_at = HEAD + bodies * BODY;
        let joints_at = manifolds_at + manifolds * MANIFOLD;
        for m in 0..manifolds {
            let at = manifolds_at + m * MANIFOLD;
            if room[at] as usize >= bodies || room[at + 1] as usize >= bodies || room[at] == room[at + 1] {
                return Err(Refused::Slot);
            }
        }
        for j in 0..joints {
            let at = joints_at + j * JOINT;
            if room[at] as usize >= bodies || room[at + 1] as usize >= bodies || room[at] == room[at + 1] {
                return Err(Refused::Slot);
            }
        }

        self.read_bodies(&room[HEAD..manifolds_at], dt);
        self.joints.read(&room[joints_at..joints_at + joints * JOINT], |i| self.facts[i].moves());
        for (wheel, along, share) in self.joints.wheels(|i| (self.facts[i].now, self.facts[i].inverse_mass)) {
            self.facts[wheel].lean = Some((along, share));
        }
        self.inertias.clear();
        self.inertias.extend(self.facts.iter().map(Facts::touched_as));
        self.read_manifolds(&room[manifolds_at..joints_at], gravity, h, dt);

        let ends = if self.extras.iter().any(|e| e.deep) { DEEP_PASSES } else { 1 };
        for pass in 0..passes {
            self.speeds(gravity, h);
            self.warm();
            self.start_joints(h);
            self.touch::<true>(h);
            for _ in 0..self.tree_passes() {
                self.solve_joints(h, true);
                self.touch_trees::<true>(h);
            }
            self.places(h);
            for _ in 0..if pass + 1 == passes { ends } else { 1 } {
                self.solve_joints(h, false);
                self.touch::<false>(h);
                for _ in 0..self.tree_passes() {
                    self.solve_joints(h, false);
                    self.touch_trees::<false>(h);
                }
            }
            self.tell();
        }
        self.bounce(bounce as f32, h);
        for i in 0..self.bodies.len() {
            self.tame(i, h);
        }
        self.write(room, manifolds_at, joints_at);
        Ok(())
    }

    fn tree_passes(&self) -> usize {
        if self.trees.is_empty() { 0 } else { TREE_PASSES }
    }

    fn read_bodies(&mut self, room: &[f64], dt: f64) {
        use layout::body as at;
        self.facts.clear();
        self.bodies.clear();
        for r in room.chunks_exact(BODY) {
            let i = at::INVERSE_INERTIA;
            let q = DQuat::from_xyzw(r[at::Q], r[at::Q + 1], r[at::Q + 2], r[at::Q + 3]).normalize();
            let kind = r[at::KIND] as u8;
            let lock = r[at::LOCK] as u8;
            let inertia = DMat3::from_cols(
                DVec3::new(r[i], r[i + 1], r[i + 2]),
                DVec3::new(r[i + 1], r[i + 3], r[i + 4]),
                DVec3::new(r[i + 2], r[i + 4], r[i + 5]),
            );
            let mut facts = Facts {
                x: three(r, at::X),
                now: q,
                inverse_mass: if kind == DYNAMIC { r[at::INVERSE_MASS] } else { 0.0 },
                inertia: if kind == DYNAMIC { inertia } else { DMat3::ZERO },
                damp: [r[at::DAMP], r[at::DAMP + 1]],
                push: three(r, at::PUSH),
                spin: three(r, at::PUSH + 3),
                told: three(r, at::TOLD),
                told_turn: three(r, at::TOLD + 3),
                bear: r[at::BEAR],
                belt: (q * three(r, at::BELT)).as_vec3(),
                roll: r[at::ROLL],
                friction: r[at::FRICTION],
                restitution: r[at::RESTITUTION],
                kind,
                lock,
                round: r[at::ROUND] != 0.0,
                even: r[i] == r[i + 3] && r[i] == r[i + 5] && r[i + 1] == 0.0 && r[i + 2] == 0.0 && r[i + 4] == 0.0,
                ..Facts::default()
            };
            facts.turn_inertia();
            let v = three(r, at::V);
            let comes = (v + facts.push * dt).length_squared() * TRICE;
            facts.swift = if comes > FAST { comes } else { 0.0 };
            self.bodies.push(SolverBody {
                linear_velocity: v.as_vec3(),
                angular_velocity: three(r, at::W).as_vec3(),
                delta_position: Vec3::ZERO,
                delta_rotation: Quat::IDENTITY,
                ..SolverBody::default()
            });
            self.facts.push(facts);
        }
        self.turned.clear();
        self.turned.resize(self.facts.len(), DVec3::ZERO);
    }

    fn read_manifolds(&mut self, room: &[f64], gravity: DVec3, h: f64, dt: f64) {
        use layout::{manifold as at, point};
        let up = -gravity.normalize_or_zero();
        let hertz = CONTACT_HERTZ.min(0.25 / h) as f32;
        let soft = SoftnessParameters::new(CONTACT_DAMPING, hertz).compute_coefficients(h as f32);
        let hard = SoftnessParameters::new(CONTACT_DAMPING, 2.0 * hertz).compute_coefficients(h as f32);
        let mut used = 0;
        self.extras.clear();
        self.trees.clear();
        for (slot, r) in room.chunks_exact(MANIFOLD).enumerate() {
            let (a, b) = (r[at::A] as usize, r[at::B] as usize);
            let count = (r[at::COUNT] as usize).min(4);
            let (fa, fb) = (self.facts[a], self.facts[b]);
            if count == 0 || !(fa.moves() || fb.moves()) {
                continue;
            }
            let mut normal = three(r, at::NORMAL);
            let both = fa.moves() && fb.moves();
            let still = if fa.moves() { b } else { a };
            let rises = normal.dot(up);
            if !both && self.facts[still].kind == KINEMATIC && self.facts[still].lock & UPRIGHT != 0 && rises.abs() > FOOT {
                normal = up * rises.signum();
            }
            if used == self.contacts.len() {
                self.contacts.push(empty_contact());
            }
            let contact = &mut self.contacts[used];
            let softness = if both { soft } else { hard };
            fill_contact(contact, r, a, b, count, normal, [&fa, &fb], [&self.bodies[a], &self.bodies[b]], [&self.inertias[a], &self.inertias[b]], softness, dt);
            let mut middle = DVec3::ZERO;
            let mut gap = f64::INFINITY;
            for k in 0..count {
                let p = at::POINTS + k * POINT;
                middle += three(r, p + point::AT);
                gap = gap.min(r[p + point::GAP]);
            }
            middle /= count as f64;
            let cap = if both { 0.0 } else { self.facts[still].bear * h / count as f64 };
            if cap > 0.0 {
                for p in &mut contact.points {
                    p.normal_part.impulse = p.normal_part.impulse.min(cap as f32);
                }
            }
            let (la, lb) = ((middle - fa.x).length(), (middle - fb.x).length());
            let reach = if both { la.min(lb) } else if fa.moves() { la } else { lb };
            let roll = if fa.round && (!fb.round || fa.roll > fb.roll) { fa.roll } else if fb.round { fb.roll } else { 0.0 };
            let trace = |m: DMat3| m.x_axis.x + m.y_axis.y + m.z_axis.z;
            let turns = trace(fa.world) + trace(fb.world);
            let tree = fa.moves() && self.joints.holds(a) || fb.moves() && self.joints.holds(b);
            if tree {
                self.trees.push(used);
            }
            self.extras.push(Extra {
                a,
                b,
                slot,
                cap: cap as f32,
                roll: (roll * f64::from(contact.friction) * reach) as f32,
                roll_mass: if turns > 0.0 { (1.0 / turns) as f32 } else { 0.0 },
                belted: fa.belt != Vec3::ZERO || fb.belt != Vec3::ZERO,
                deep: !both && self.facts[still].kind == KINEMATIC && gap < -4.0 * dt,
                height: middle.dot(up),
                gaps: std::array::from_fn(|k| contact.points.get(k).map_or(0.0, |p| p.initial_separation)),
                most: [0.0; 4],
                before: [0.0; 4],
                last: [0.0; 4],
            });
            used += 1;
        }
        self.order.clear();
        self.order.extend(0..used);
        let extras = &self.extras;
        self.order.sort_by(|&m, &n| extras[m].height.total_cmp(&extras[n].height));
        self.trees.sort_by(|&m, &n| extras[m].height.total_cmp(&extras[n].height));
    }

    fn speeds(&mut self, gravity: DVec3, h: f64) {
        let back = 1.0 / (1.0 + h * 2.0 * std::f64::consts::TAU * CONTACT_HERTZ.min(0.25 / h));
        for (body, facts) in self.bodies.iter_mut().zip(&self.facts) {
            let (v, w) = (body.linear_velocity.as_dvec3(), body.angular_velocity.as_dvec3());
            if facts.lock & TOLD != 0 {
                body.linear_velocity = (facts.told + (v - facts.told) * back).as_vec3();
                body.angular_velocity = (facts.told_turn + (w - facts.told_turn) * back).as_vec3();
                continue;
            }
            if facts.kind != DYNAMIC {
                continue;
            }
            let v = (v + gravity * h) / (1.0 + h * facts.damp[0]) + facts.push * h;
            let w = w / (1.0 + h * facts.damp[1]) + facts.spin * h;
            body.linear_velocity = v.as_vec3();
            body.angular_velocity = w.as_vec3();
            flatten(body, facts);
        }
    }

    fn warm(&mut self) {
        for (contact, extra) in self.contacts.iter().zip(&self.extras) {
            let (a, b) = pair(&mut self.bodies, extra.a, extra.b);
            contact.warm_start(a, b, &self.inertias[extra.a], &self.inertias[extra.b], 1.0);
        }
    }

    fn touch<const PARTS: bool>(&mut self, h: f64) {
        for at in 0..self.order.len() {
            let at = if PARTS { at } else { self.order.len() - 1 - at };
            self.touch_one::<PARTS>(self.order[at], h);
        }
    }

    fn touch_trees<const PARTS: bool>(&mut self, h: f64) {
        for at in 0..self.trees.len() {
            let at = if PARTS { at } else { self.trees.len() - 1 - at };
            self.touch_one::<PARTS>(self.trees[at], h);
        }
    }

    fn touch_one<const PARTS: bool>(&mut self, m: usize, h: f64) {
        let extra = &mut self.extras[m];
        let contact = &mut self.contacts[m];
        let (ia, ib) = (&self.inertias[extra.a], &self.inertias[extra.b]);
        let (belt_a, belt_b) = if extra.belted { (self.facts[extra.a].belt, self.facts[extra.b].belt) } else { (Vec3::ZERO, Vec3::ZERO) };
        let (a, b) = pair(&mut self.bodies, extra.a, extra.b);
        if extra.belted {
            a.linear_velocity += belt_a;
            b.linear_velocity += belt_b;
        }
        contact.solve::<PARTS>(a, b, ia, ib, h as f32, PARTING_SPEED);
        if extra.cap > 0.0 {
            hold(contact, extra.cap, a, b, ia, ib);
        }
        let total: f32 = contact.points.iter().map(|p| p.normal_part.impulse).sum();
        if PARTS && extra.roll > 0.0 && total > 0.0 {
            let slows = ((a.angular_velocity - b.angular_velocity) * extra.roll_mass).clamp_length_max(extra.roll * total);
            a.angular_velocity -= ia.effective_inv_angular_inertia() * slows;
            b.angular_velocity += ib.effective_inv_angular_inertia() * slows;
        }
        if extra.belted {
            a.linear_velocity -= belt_a;
            b.linear_velocity -= belt_b;
        }
    }

    fn tell(&mut self) {
        for (extra, contact) in self.extras.iter_mut().zip(&self.contacts) {
            for (k, point) in contact.points.iter().enumerate() {
                let push = point.normal_part.impulse;
                extra.most[k] = extra.most[k].max(extra.last[k] + push);
                extra.before[k] = extra.last[k];
                extra.last[k] = push;
            }
        }
    }

    fn bounce(&mut self, faster: f32, h: f64) {
        for m in 0..self.extras.len() {
            if self.contacts[m].restitution == 0.0 {
                continue;
            }
            let extra = &mut self.extras[m];
            let contact = &mut self.contacts[m];
            let (ia, ib) = (&self.inertias[extra.a], &self.inertias[extra.b]);
            let (a, b) = pair(&mut self.bodies, extra.a, extra.b);
            contact.apply_restitution(a, b, ia, ib, faster);
            if extra.cap > 0.0 {
                hold(contact, extra.cap, a, b, ia, ib);
            }
            for (k, point) in contact.points.iter().enumerate() {
                extra.most[k] = extra.most[k].max(extra.before[k] + point.normal_part.impulse);
            }
        }
        if !self.trees.is_empty() {
            self.solve_joints(h, false);
        }
    }

    fn places(&mut self, h: f64) {
        for i in 0..self.bodies.len() {
            if self.facts[i].kind == STATIC {
                continue;
            }
            self.tame(i, h);
            let facts = &mut self.facts[i];
            let body = &mut self.bodies[i];
            let turn = body.angular_velocity.as_dvec3() * h;
            body.delta_position += body.linear_velocity * h as f32;
            self.turned[i] += turn;
            if turn != DVec3::ZERO {
                facts.now = turned_by(facts.now, turn);
                if facts.moves() && !facts.even {
                    facts.turn_inertia();
                    self.inertias[i] = facts.touched_as();
                }
            }
        }
        self.open_gaps();
    }

    fn open_gaps(&mut self) {
        for (contact, extra) in self.contacts.iter_mut().zip(&self.extras) {
            let (a, b) = (self.turned[extra.a].as_vec3(), self.turned[extra.b].as_vec3());
            let n = contact.normal;
            for (point, gap) in contact.points.iter_mut().zip(&extra.gaps) {
                point.initial_separation = gap + n.dot(b.cross(point.anchor2) - a.cross(point.anchor1));
            }
        }
    }

    fn tame(&mut self, i: usize, h: f64) {
        flatten(&mut self.bodies[i], &self.facts[i]);
        if self.facts[i].kind == STATIC {
            return;
        }
        let v = self.bodies[i].linear_velocity.as_dvec3().length_squared();
        if !(v < FAST) && !(v <= self.facts[i].swift) && self.is_lost(i, v) {
            self.bodies[i].linear_velocity = Vec3::ZERO;
            self.bodies[i].angular_velocity = Vec3::ZERO;
        }
        let w = self.bodies[i].angular_velocity.as_dvec3();
        let turn = w.length() * h;
        if !(turn <= QUARTER_TURN) {
            let kept = if turn.is_finite() { w * (QUARTER_TURN / turn) } else { DVec3::ZERO };
            self.bodies[i].angular_velocity = kept.as_vec3();
        }
    }

    fn is_lost(&mut self, i: usize, speed: f64) -> bool {
        let carried = self.facts.iter().filter(|f| f.kind == KINEMATIC).fold(0.0f64, |most, f| most.max(f.swift));
        if speed <= carried {
            return false;
        }
        self.island.clear();
        self.island.extend(0..self.facts.len());
        for extra in &self.extras {
            if self.facts[extra.a].moves() && self.facts[extra.b].moves() {
                let (a, b) = (root(&mut self.island, extra.a), root(&mut self.island, extra.b));
                self.island[a] = b;
            }
        }
        for (a, b) in self.joints.pairs() {
            if self.facts[a].moves() && self.facts[b].moves() {
                let (a, b) = (root(&mut self.island, a), root(&mut self.island, b));
                self.island[a] = b;
            }
        }
        let mine = root(&mut self.island, i);
        let most = (0..self.facts.len())
            .filter(|&k| self.facts[k].swift > 0.0 && root(&mut self.island, k) == mine)
            .fold(0.0f64, |most, k| most.max(self.facts[k].swift));
        !(speed <= most)
    }

    fn lend(&mut self) {
        for held in self.joints.bodies() {
            let (facts, body) = (&self.facts[held.body], &self.bodies[held.body]);
            held.x = facts.x + body.delta_position.as_dvec3();
            held.q = facts.now;
            held.v = body.linear_velocity.as_dvec3();
            held.w = body.angular_velocity.as_dvec3();
        }
    }

    fn take(&mut self) {
        for held in self.joints.bodies() {
            if held.moves() {
                let body = &mut self.bodies[held.body];
                body.linear_velocity = held.v.as_vec3();
                body.angular_velocity = held.w.as_vec3();
            }
        }
    }

    fn start_joints(&mut self, h: f64) {
        if self.joints.is_empty() {
            return;
        }
        self.lend();
        for held in self.joints.bodies() {
            let facts = &self.facts[held.body];
            let flat = facts.lock & FLAT != 0;
            let m = facts.inverse_mass;
            held.inverse_mass = DVec3::new(m, m, if flat { 0.0 } else { m });
            held.inverse_inertia = facts.world;
            held.own_inertia = facts.inertia;
        }
        self.joints.start(h);
        for held in self.joints.bodies() {
            let Held { body, drawn, drawn_turn, .. } = *held;
            if !held.moves() || (drawn == DVec3::ZERO && drawn_turn == DVec3::ZERO) {
                continue;
            }
            let facts = &mut self.facts[body];
            let solved = &mut self.bodies[body];
            solved.delta_position += drawn.as_vec3();
            facts.now = turned_by(facts.now, drawn_turn);
            self.turned[body] += drawn_turn;
        }
        self.take();
        self.open_gaps();
    }

    fn solve_joints(&mut self, h: f64, draws: bool) {
        if self.joints.is_empty() {
            return;
        }
        self.lend();
        self.joints.solve(h, draws);
        self.take();
    }

    fn write(&self, room: &mut [f64], manifolds_at: usize, joints_at: usize) {
        use layout::{body, manifold as at, point};
        for (i, (facts, solved)) in self.facts.iter().zip(&self.bodies).enumerate() {
            let r = &mut room[HEAD + i * BODY..HEAD + (i + 1) * BODY];
            let went = solved.delta_position.as_dvec3();
            lay(r, body::X, facts.x + went);
            lay(r, body::V, solved.linear_velocity.as_dvec3());
            lay(r, body::W, solved.angular_velocity.as_dvec3());
            r[body::Q..body::Q + 4].copy_from_slice(&facts.now.to_array());
            lay(r, body::WENT, went);
            lay(r, body::TURNED, self.turned[i]);
        }
        for m in 0..(joints_at - manifolds_at) / MANIFOLD {
            let r = &mut room[manifolds_at + m * MANIFOLD..manifolds_at + (m + 1) * MANIFOLD];
            for k in 0..4 {
                let p = at::POINTS + k * POINT;
                r[p..p + POINT].fill(0.0);
            }
            r[at::RUB..at::TWIST + 1].fill(0.0);
        }
        for (contact, extra) in self.contacts.iter().zip(&self.extras) {
            let r = &mut room[manifolds_at + extra.slot * MANIFOLD..manifolds_at + (extra.slot + 1) * MANIFOLD];
            let sides = contact.tangent_directions();
            let middle = contact.points.iter().map(|p| p.anchor1).sum::<Vec3>() / contact.points.len() as f32;
            let mut rub = Vec3::ZERO;
            let mut twist = 0.0;
            for (k, held) in contact.points.iter().enumerate() {
                let p = at::POINTS + k * POINT;
                r[p + point::CLOSED] = held.normal_speed.into();
                r[p + point::PUSH] = held.normal_part.impulse.into();
                r[p + point::MOST] = extra.most[k].into();
                if let Some(tangent) = &held.tangent_part {
                    let push = tangent.impulse.x * sides[0] + tangent.impulse.y * sides[1];
                    rub += push;
                    twist += (held.anchor1 - middle).cross(push).dot(contact.normal);
                }
            }
            lay(r, at::RUB, rub.as_dvec3());
            r[at::TWIST] = twist.into();
        }
        let end = joints_at + self.joints.len() * JOINT;
        self.joints.write(&mut room[joints_at..end]);
    }
}

fn turned_by(q: DQuat, turn: DVec3) -> DQuat {
    let half = turn * 0.5;
    (q + DQuat::from_xyzw(half.x, half.y, half.z, 0.0) * q).normalize()
}

fn flatten(body: &mut SolverBody, facts: &Facts) {
    if facts.lock & FLAT != 0 {
        body.linear_velocity.z = 0.0;
        body.angular_velocity.x = 0.0;
        body.angular_velocity.y = 0.0;
    }
}

fn hold(contact: &mut ContactConstraint, cap: f32, a: &mut SolverBody, b: &mut SolverBody, ia: &SolverBodyInertia, ib: &SolverBodyInertia) {
    for point in &mut contact.points {
        let over = point.normal_part.impulse - cap;
        if over <= 0.0 {
            continue;
        }
        point.normal_part.impulse = cap;
        let back = contact.normal * over;
        a.linear_velocity += back * ia.effective_inv_mass();
        a.angular_velocity += ia.effective_inv_angular_inertia() * point.anchor1.cross(back);
        b.linear_velocity -= back * ib.effective_inv_mass();
        b.angular_velocity -= ib.effective_inv_angular_inertia() * point.anchor2.cross(back);
    }
}

fn empty_contact() -> ContactConstraint {
    ContactConstraint {
        body_index1: SolverBodyIndex::INVALID,
        body_index2: SolverBodyIndex::INVALID,
        relative_dominance: 0,
        friction: 0.0,
        restitution: 0.0,
        tangent_velocity: Vec3::ZERO,
        normal: Vec3::Y,
        tangent1: Vec3::X,
        points: Vec::with_capacity(4),
        contact_id: ContactId::PLACEHOLDER,
        manifold_index: 0,
    }
}

#[expect(clippy::too_many_arguments)]
fn fill_contact(
    contact: &mut ContactConstraint,
    r: &[f64],
    a: usize,
    b: usize,
    count: usize,
    normal: DVec3,
    facts: [&Facts; 2],
    bodies: [&SolverBody; 2],
    inertias: [&SolverBodyInertia; 2],
    softness: SoftnessCoefficients,
    dt: f64,
) {
    use layout::{manifold as at, point};
    let n = normal.as_vec3();
    let slides = bodies[1].linear_velocity - bodies[0].linear_velocity;
    let slides = slides - n * n.dot(slides);
    let side = if slides.length_squared() > 1e-6 { slides.normalize() } else { n.any_orthonormal_vector() };
    contact.body_index1 = SolverBodyIndex(a as u32);
    contact.body_index2 = SolverBodyIndex(b as u32);
    contact.relative_dominance = inertias[0].dominance() - inertias[1].dominance();
    contact.friction = (facts[0].friction * facts[1].friction).sqrt() as f32;
    contact.restitution = facts[0].restitution.max(facts[1].restitution) as f32;
    contact.normal = n;
    contact.tangent1 = side;
    contact.points.clear();
    let sides = contact.tangent_directions();
    let points = |k: usize| at::POINTS + k * POINT;
    let deep = (0..count).any(|k| r[points(k) + point::GAP] < -dt);
    let total: f64 = (0..count).map(|k| r[points(k) + point::PUSH]).sum();
    let share = |k: usize| if total > 0.0 { r[points(k) + point::PUSH] / total } else { 1.0 / count as f64 };
    let middle = (0..count).map(|k| three(r, points(k) + point::AT)).sum::<DVec3>() / count as f64;
    let spread: f64 = (0..count).map(|k| share(k) * (three(r, points(k) + point::AT) - middle).length_squared()).sum();
    let rub = three(r, at::RUB);
    let twist = if spread > 1e-9 { r[at::TWIST] / spread } else { 0.0 };
    let mass = inertias[0].effective_inv_mass() + inertias[1].effective_inv_mass();
    let (ia, ib) = (inertias[0].effective_inv_angular_inertia(), inertias[1].effective_inv_angular_inertia());
    for k in 0..count {
        let p = points(k);
        let place = three(r, p + point::AT);
        let mut anchors = [(place - facts[0].x).as_vec3(), (place - facts[1].x).as_vec3()];
        for i in 0..2 {
            if facts[i].kind == STATIC {
                anchors[i] = anchors[1 - i];
            }
        }
        let held = (rub + normal.cross(place - middle) * twist) * share(k);
        let held = held.as_vec3();
        let warm = if deep { Vec2::ZERO } else { Vec2::new(held.dot(sides[0]), held.dot(sides[1])) };
        let push = if deep { 0.0 } else { r[p + point::PUSH] as f32 };
        let closing = bodies[1].velocity_at_point(anchors[1]) + facts[1].belt - bodies[0].velocity_at_point(anchors[0]) - facts[0].belt;
        contact.points.push(ContactConstraintPoint {
            normal_part: ContactNormalPart::generate(mass, &ia, &ib, anchors[0], anchors[1], n, Some(push), softness),
            tangent_part: (contact.friction > 0.0).then(|| ContactTangentPart::generate(mass, &ia, &ib, anchors[0], anchors[1], sides, Some(warm))),
            anchor1: anchors[0],
            anchor2: anchors[1],
            normal_speed: closing.dot(n),
            initial_separation: r[p + point::GAP] as f32 - (anchors[1] - anchors[0]).dot(n),
        });
    }
}
