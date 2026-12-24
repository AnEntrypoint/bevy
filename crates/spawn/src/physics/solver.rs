use avian3d::dynamics::solver::softness_parameters::{SoftnessCoefficients, SoftnessParameters};
use bevy::math::{DMat3, DQuat, DVec3, Mat3, Vec2, Vec3};

use super::{
    joints::{Held, Joints},
    layout::{self, BODY, DYNAMIC, FLAT, HEAD, JOINT, KINEMATIC, MANIFOLD, MOVES_NOT, POINT, STATIC, TOLD, TURNS_NOT, UPRIGHT},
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
    lock: u16,
    slides: DVec3,
    spins: DVec3,
    round: bool,
    even: bool,
    lean: Option<(DVec3, f64)>,
    swift: f64,
}

#[derive(Clone, Copy, Default)]
struct Moving {
    v: Vec3,
    w: Vec3,
    went: Vec3,
    turned: Vec3,
}

#[derive(Clone, Copy, Default)]
struct Mass {
    line: Vec3,
    turn: Mat3,
}

#[derive(Clone, Copy, Default)]
struct Way {
    along: Vec3,
    gives: [Vec3; 2],
    belt: f32,
}

#[derive(Clone, Copy, Default)]
struct Spot {
    turns: [[Vec3; 2]; 3],
    gives: [[Vec3; 2]; 3],
    mass: f32,
    rubs: [f32; 3],
    gap: f32,
    push: f32,
    rub: Vec2,
    closes: f32,
    all: f32,
    most: f32,
    before: f32,
    last: f32,
    arm: Vec3,
}

#[derive(Clone, Copy)]
struct Contact {
    a: usize,
    b: usize,
    slot: usize,
    count: usize,
    friction: f32,
    restitution: f32,
    soft: SoftnessCoefficients,
    cap: f32,
    roll: f32,
    roll_mass: f32,
    deep: bool,
    ways: [Way; 3],
    spots: [Spot; 4],
}

#[derive(Default)]
pub struct Solver {
    facts: Vec<Facts>,
    turned: Vec<DVec3>,
    bodies: Vec<Moving>,
    masses: Vec<Mass>,
    contacts: Vec<Contact>,
    order: Vec<(i64, u32)>,
    trees: Vec<usize>,
    rubs: Vec<[f64; 2]>,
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
    fn tie(&mut self) {
        let free = |bits: [u16; 3]| DVec3::from_array(bits.map(|bit| if self.lock & bit == 0 { 1.0 } else { 0.0 }));
        let flat = if self.lock & FLAT != 0 { 0.0 } else { 1.0 };
        self.slides = free(MOVES_NOT) * DVec3::new(1.0, 1.0, flat);
        self.spins = free(TURNS_NOT) * DVec3::new(flat, flat, 1.0);
    }

    fn tied(&self) -> bool {
        self.slides != DVec3::ONE || self.spins != DVec3::ONE
    }

    fn turn_inertia(&mut self) {
        let r = DMat3::from_quat(self.now);
        self.world = r * self.inertia * r.transpose();
    }

    fn touched_as(&self) -> Mass {
        let mut inverse = self.world;
        if let Some((along, share)) = self.lean {
            let keeps = DMat3::IDENTITY
                - DMat3::from_cols(along * along.x, along * along.y, along * along.z) * (1.0 - share);
            inverse = keeps * inverse * keeps;
        }
        let spins = if self.lock & UPRIGHT != 0 { DVec3::ZERO } else { self.spins };
        let free = DMat3::from_diagonal(spins);
        Mass { line: (self.slides * self.inverse_mass).as_vec3(), turn: (free * inverse * free).as_mat3() }
    }

    fn moves(&self) -> bool {
        self.kind == DYNAMIC && self.inverse_mass > 0.0
    }
}

impl Solver {
    pub fn rubs(&mut self) -> &mut Vec<[f64; 2]> {
        &mut self.rubs
    }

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
        self.masses.clear();
        self.masses.extend(self.facts.iter().map(Facts::touched_as));
        self.read_manifolds(&room[manifolds_at..joints_at], gravity, h, dt);

        let ends = if self.contacts.iter().any(|c| c.deep) { DEEP_PASSES } else { 1 };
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
            let q = unit(DQuat::from_xyzw(r[at::Q], r[at::Q + 1], r[at::Q + 2], r[at::Q + 3]));
            let kind = r[at::KIND] as u8;
            let lock = r[at::LOCK] as u16;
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
            facts.tie();
            facts.turn_inertia();
            let v = three(r, at::V);
            let comes = (v + facts.push * dt).length_squared() * TRICE;
            facts.swift = if comes > FAST { comes } else { 0.0 };
            self.bodies.push(Moving { v: v.as_vec3(), w: three(r, at::W).as_vec3(), ..Moving::default() });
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
        self.order.clear();
        self.contacts.clear();
        self.trees.clear();
        for (slot, r) in room.chunks_exact(MANIFOLD).enumerate() {
            let (a, b) = (r[at::A] as usize, r[at::B] as usize);
            let count = (r[at::COUNT] as usize).min(4);
            if count == 0 || !(self.facts[a].moves() || self.facts[b].moves()) {
                continue;
            }
            let height = (0..count).map(|k| three(r, at::POINTS + k * POINT + point::AT).dot(up)).sum::<f64>() / count as f64;
            self.order.push((ranked(height), slot as u32));
        }
        self.order.sort_unstable();
        for at_order in 0..self.order.len() {
            let slot = self.order[at_order].1 as usize;
            let r = &room[slot * MANIFOLD..(slot + 1) * MANIFOLD];
            let (a, b) = (r[at::A] as usize, r[at::B] as usize);
            let count = (r[at::COUNT] as usize).min(4);
            let (fa, fb) = (&self.facts[a], &self.facts[b]);
            let mut normal = three(r, at::NORMAL);
            let both = fa.moves() && fb.moves();
            let still = if fa.moves() { fb } else { fa };
            let rises = normal.dot(up);
            if !both && still.kind == KINEMATIC && still.lock & UPRIGHT != 0 && rises.abs() > FOOT {
                normal = up * rises.signum();
            }
            let mut middle = DVec3::ZERO;
            let mut gap = f64::INFINITY;
            for k in 0..count {
                let p = at::POINTS + k * POINT;
                middle += three(r, p + point::AT);
                gap = gap.min(r[p + point::GAP]);
            }
            middle /= count as f64;
            let rubs = self.rubs.get(slot).copied().unwrap_or([(fa.friction * fb.friction).sqrt(), fa.restitution.max(fb.restitution)]);
            let (la, lb) = (long(middle - fa.x), long(middle - fb.x));
            let reach = if both { la.min(lb) } else if fa.moves() { la } else { lb };
            let roll = if fa.round && (!fb.round || fa.roll > fb.roll) { fa.roll } else if fb.round { fb.roll } else { 0.0 };
            let trace = |m: DMat3| m.x_axis.x + m.y_axis.y + m.z_axis.z;
            let turns = trace(fa.world) + trace(fb.world);
            let mut contact = Contact {
                a,
                b,
                slot,
                count,
                friction: rubs[0] as f32,
                restitution: rubs[1] as f32,
                soft: if both { soft } else { hard },
                cap: if both { 0.0 } else { still.bear * h / count as f64 } as f32,
                roll: (roll * rubs[0] * reach) as f32,
                roll_mass: if turns > 0.0 { (1.0 / turns) as f32 } else { 0.0 },
                deep: !both && still.kind == KINEMATIC && gap < -4.0 * dt,
                ways: [Way::default(); 3],
                spots: [Spot::default(); 4],
            };
            contact.lay(r, normal, middle, [fa, fb], [&self.bodies[a], &self.bodies[b]], [&self.masses[a], &self.masses[b]], dt);
            if fa.moves() && self.joints.holds(a) || fb.moves() && self.joints.holds(b) {
                self.trees.push(self.contacts.len());
            }
            self.contacts.push(contact);
        }
    }

    fn speeds(&mut self, gravity: DVec3, h: f64) {
        let back = 1.0 / (1.0 + h * 2.0 * std::f64::consts::TAU * CONTACT_HERTZ.min(0.25 / h));
        for (body, facts) in self.bodies.iter_mut().zip(&self.facts) {
            let (v, w) = (body.v.as_dvec3(), body.w.as_dvec3());
            if facts.lock & TOLD != 0 {
                body.v = (facts.told + (v - facts.told) * back).as_vec3();
                body.w = (facts.told_turn + (w - facts.told_turn) * back).as_vec3();
                continue;
            }
            if facts.kind != DYNAMIC {
                continue;
            }
            let v = (v + gravity * h) / (1.0 + h * facts.damp[0]) + facts.push * h;
            let w = w / (1.0 + h * facts.damp[1]) + facts.spin * h;
            body.v = v.as_vec3();
            body.w = w.as_vec3();
            flatten(body, facts);
        }
    }

    fn warm(&mut self) {
        for contact in &self.contacts {
            let (a, b) = pair(&mut self.bodies, contact.a, contact.b);
            for spot in &contact.spots[..contact.count] {
                for (k, by) in [spot.push, spot.rub.x, spot.rub.y].into_iter().enumerate() {
                    contact.ways[k].pushes(spot, k, by, a, b);
                }
            }
        }
    }

    fn touch<const PARTS: bool>(&mut self, h: f64) {
        if PARTS {
            for at in 0..self.contacts.len() {
                self.touch_one::<PARTS>(at, h);
            }
        } else {
            for at in (0..self.contacts.len()).rev() {
                self.touch_one::<PARTS>(at, h);
            }
        }
    }

    fn touch_trees<const PARTS: bool>(&mut self, h: f64) {
        for at in 0..self.trees.len() {
            let at = if PARTS { at } else { self.trees.len() - 1 - at };
            self.touch_one::<PARTS>(self.trees[at], h);
        }
    }

    fn touch_one<const PARTS: bool>(&mut self, m: usize, h: f64) {
        let contact = &mut self.contacts[m];
        let (a, b) = pair(&mut self.bodies, contact.a, contact.b);
        contact.solve::<PARTS>(a, b, h as f32);
        if contact.cap > 0.0 {
            contact.hold(a, b);
        }
        if PARTS && contact.roll > 0.0 {
            let total: f32 = contact.spots[..contact.count].iter().map(|p| p.push).sum();
            if total > 0.0 {
                let slows = ((a.w - b.w) * contact.roll_mass).clamp_length_max(contact.roll * total);
                a.w -= self.masses[contact.a].turn * slows;
                b.w += self.masses[contact.b].turn * slows;
            }
        }
    }

    fn tell(&mut self) {
        for contact in &mut self.contacts {
            for spot in &mut contact.spots[..contact.count] {
                spot.most = spot.most.max(spot.last + spot.push);
                spot.before = spot.last;
                spot.last = spot.push;
            }
        }
    }

    fn bounce(&mut self, faster: f32, h: f64) {
        for contact in self.contacts.iter_mut().filter(|c| c.restitution != 0.0) {
            let (a, b) = pair(&mut self.bodies, contact.a, contact.b);
            contact.bounce(a, b, faster);
            if contact.cap > 0.0 {
                contact.hold(a, b);
            }
            for spot in &mut contact.spots[..contact.count] {
                spot.most = spot.most.max(spot.before + spot.push);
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
            let turn = body.w.as_dvec3() * h;
            body.went += body.v * h as f32;
            self.turned[i] += turn;
            body.turned = self.turned[i].as_vec3();
            if turn != DVec3::ZERO {
                facts.now = turned_by(facts.now, turn);
                if facts.moves() && !facts.even {
                    facts.turn_inertia();
                    self.masses[i] = facts.touched_as();
                }
            }
        }
    }

    fn tame(&mut self, i: usize, h: f64) {
        flatten(&mut self.bodies[i], &self.facts[i]);
        if self.facts[i].kind == STATIC {
            return;
        }
        let v = self.bodies[i].v.as_dvec3().length_squared();
        if !(v < FAST) && !(v <= self.facts[i].swift) && self.is_lost(i, v) {
            self.bodies[i].v = Vec3::ZERO;
            self.bodies[i].w = Vec3::ZERO;
        }
        let w = self.bodies[i].w.as_dvec3();
        let turn = long(w) * h;
        if !(turn <= QUARTER_TURN) {
            let kept = if turn.is_finite() { w * (QUARTER_TURN / turn) } else { DVec3::ZERO };
            self.bodies[i].w = kept.as_vec3();
        }
    }

    fn is_lost(&mut self, i: usize, speed: f64) -> bool {
        let carried = self.facts.iter().filter(|f| f.kind == KINEMATIC).fold(0.0f64, |most, f| most.max(f.swift));
        if speed <= carried {
            return false;
        }
        self.island.clear();
        self.island.extend(0..self.facts.len());
        for contact in &self.contacts {
            if self.facts[contact.a].moves() && self.facts[contact.b].moves() {
                let (a, b) = (root(&mut self.island, contact.a), root(&mut self.island, contact.b));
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
            held.x = facts.x + body.went.as_dvec3();
            held.q = facts.now;
            held.v = body.v.as_dvec3();
            held.w = body.w.as_dvec3();
        }
    }

    fn take(&mut self) {
        for held in self.joints.bodies() {
            if held.moves() {
                let body = &mut self.bodies[held.body];
                body.v = held.v.as_vec3();
                body.w = held.w.as_vec3();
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
            held.inverse_mass = facts.slides * facts.inverse_mass;
            held.inverse_inertia = facts.world;
            held.own_inertia = facts.inertia;
            if TURNS_NOT.iter().any(|bit| facts.lock & bit != 0) {
                let free = DMat3::from_diagonal(facts.spins);
                held.inverse_inertia = free * facts.world * free;
            }
        }
        self.joints.start(h);
        for held in self.joints.bodies() {
            let Held { body, drawn, drawn_turn, .. } = *held;
            if !held.moves() || (drawn == DVec3::ZERO && drawn_turn == DVec3::ZERO) {
                continue;
            }
            let facts = &mut self.facts[body];
            let solved = &mut self.bodies[body];
            solved.went += drawn.as_vec3();
            facts.now = turned_by(facts.now, drawn_turn);
            self.turned[body] += drawn_turn;
            solved.turned = self.turned[body].as_vec3();
        }
        self.take();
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
            let went = solved.went.as_dvec3();
            lay(r, body::X, facts.x + went);
            lay(r, body::V, solved.v.as_dvec3());
            lay(r, body::W, solved.w.as_dvec3());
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
        for contact in &self.contacts {
            let r = &mut room[manifolds_at + contact.slot * MANIFOLD..manifolds_at + (contact.slot + 1) * MANIFOLD];
            let spots = &contact.spots[..contact.count];
            let middle = spots.iter().map(|p| p.arm).sum::<Vec3>() / contact.count as f32;
            let mut rub = Vec3::ZERO;
            let mut twist = 0.0;
            for (k, spot) in spots.iter().enumerate() {
                let p = at::POINTS + k * POINT;
                r[p + point::CLOSED] = spot.closes.into();
                r[p + point::PUSH] = spot.push.into();
                r[p + point::MOST] = spot.most.into();
                let push = spot.rub.x * contact.ways[1].along + spot.rub.y * contact.ways[2].along;
                rub += push;
                twist += (spot.arm - middle).cross(push).dot(contact.ways[0].along);
            }
            lay(r, at::RUB, rub.as_dvec3());
            r[at::TWIST] = twist.into();
        }
        let end = joints_at + self.joints.len() * JOINT;
        self.joints.write(&mut room[joints_at..end]);
    }
}

pub fn long(v: DVec3) -> f64 {
    v.length_squared().sqrt()
}

pub fn unit(q: DQuat) -> DQuat {
    q * (1.0 / q.length_squared().sqrt())
}

fn turned_by(q: DQuat, turn: DVec3) -> DQuat {
    let half = turn * 0.5;
    unit(q + DQuat::from_xyzw(half.x, half.y, half.z, 0.0) * q)
}

fn ranked(height: f64) -> i64 {
    let bits = height.to_bits() as i64;
    bits ^ (((bits >> 63) as u64) >> 1) as i64
}

fn flatten(body: &mut Moving, facts: &Facts) {
    if facts.tied() {
        body.v *= facts.slides.as_vec3();
        body.w *= facts.spins.as_vec3();
    }
}

impl Way {
    #[inline(always)]
    fn parts(&self, spot: &Spot, k: usize, a: &Moving, b: &Moving) -> f32 {
        self.along.dot(b.v - a.v) + spot.turns[k][1].dot(b.w) - spot.turns[k][0].dot(a.w)
    }

    #[inline(always)]
    fn pushes(&self, spot: &Spot, k: usize, by: f32, a: &mut Moving, b: &mut Moving) {
        a.v -= self.gives[0] * by;
        a.w -= spot.gives[k][0] * by;
        b.v += self.gives[1] * by;
        b.w += spot.gives[k][1] * by;
    }
}

impl Contact {
    #[expect(clippy::too_many_arguments)]
    fn lay(&mut self, r: &[f64], normal: DVec3, middle: DVec3, facts: [&Facts; 2], bodies: [&Moving; 2], masses: [&Mass; 2], dt: f64) {
        use layout::{manifold as at, point};
        let n = normal.as_vec3();
        let slides = bodies[1].v - bodies[0].v;
        let slides = slides - n * n.dot(slides);
        let side = if slides.length_squared() > 1e-6 { slides.normalize() } else { n.any_orthonormal_vector() };
        let belt = facts[1].belt - facts[0].belt;
        self.ways = [n, side, side.cross(n)].map(|along| Way { along, gives: masses.map(|m| m.line * along), belt: along.dot(belt) });
        let points = |k: usize| at::POINTS + k * POINT;
        let count = self.count;
        let deep = (0..count).any(|k| r[points(k) + point::GAP] < -dt);
        let total: f64 = (0..count).map(|k| r[points(k) + point::PUSH]).sum();
        let share = |k: usize| if total > 0.0 { r[points(k) + point::PUSH] / total } else { 1.0 / count as f64 };
        let spread: f64 = (0..count).map(|k| share(k) * (three(r, points(k) + point::AT) - middle).length_squared()).sum();
        let rub = three(r, at::RUB);
        let twist = if spread > 1e-9 { r[at::TWIST] / spread } else { 0.0 };
        for k in 0..count {
            let p = points(k);
            let place = three(r, p + point::AT);
            let mut arms = [(place - facts[0].x).as_vec3(), (place - facts[1].x).as_vec3()];
            for i in 0..2 {
                if facts[i].kind == STATIC {
                    arms[i] = arms[1 - i];
                }
            }
            let ways = &self.ways;
            let spot = &mut self.spots[k];
            let mut eases = [0.0f32; 3];
            for (way, ease) in eases.iter_mut().enumerate() {
                spot.turns[way] = arms.map(|arm| arm.cross(ways[way].along));
                spot.gives[way] = [masses[0].turn * spot.turns[way][0], masses[1].turn * spot.turns[way][1]];
                *ease = ways[way].along.dot(ways[way].gives[0] + ways[way].gives[1])
                    + spot.turns[way][0].dot(spot.gives[way][0])
                    + spot.turns[way][1].dot(spot.gives[way][1]);
            }
            spot.mass = if eases[0] > 0.0 { 1.0 / eases[0] } else { 0.0 };
            spot.rubs = [eases[1], eases[2], 2.0 * (spot.turns[1][0].dot(spot.gives[2][0]) + spot.turns[1][1].dot(spot.gives[2][1]))];
            spot.arm = arms[0];
            spot.gap = r[p + point::GAP] as f32;
            spot.closes = ways[0].parts(spot, 0, bodies[0], bodies[1]) + ways[0].belt;
            if deep {
                continue;
            }
            spot.push = r[p + point::PUSH] as f32;
            if self.cap > 0.0 {
                spot.push = spot.push.min(self.cap);
            }
            if self.friction > 0.0 {
                let held = ((rub + normal.cross(place - middle) * twist) * share(k)).as_vec3();
                spot.rub = Vec2::new(held.dot(ways[1].along), held.dot(ways[2].along));
            }
        }
    }

    #[inline(always)]
    fn solve<const PARTS: bool>(&mut self, a: &mut Moving, b: &mut Moving, h: f32) {
        let [n, u, w] = &self.ways;
        let apart = n.along.dot(b.went - a.went);
        let soft = &self.soft;
        for spot in &mut self.spots[..self.count] {
            let gap = spot.gap + apart + spot.turns[0][1].dot(b.turned) - spot.turns[0][0].dot(a.turned);
            let speed = n.parts(spot, 0, a, b) + n.belt;
            let by = if gap > 0.0 {
                -spot.mass * (speed + gap / h)
            } else if PARTS {
                let bias = (soft.bias * gap).max(-PARTING_SPEED);
                -soft.mass_scale * spot.mass * (speed + bias) - soft.impulse_scale * spot.push
            } else {
                -spot.mass * speed
            };
            let now = (spot.push + by).max(0.0);
            let by = now - spot.push;
            spot.push = now;
            spot.all += now;
            n.pushes(spot, 0, by, a, b);
        }
        if PARTS || self.friction <= 0.0 {
            return;
        }
        for spot in &mut self.spots[..self.count] {
            let slides = Vec2::new(u.parts(spot, 1, a, b) + u.belt, w.parts(spot, 2, a, b) + w.belt);
            let (uu, ww) = (slides.x * slides.x, slides.y * slides.y);
            let ease = uu * spot.rubs[0] + ww * spot.rubs[1] + slides.x * slides.y * spot.rubs[2];
            let mass = (uu + ww) / ease;
            if !mass.is_finite() {
                continue;
            }
            let now = (spot.rub - slides * mass).clamp_length_max(self.friction * spot.push);
            let by = now - spot.rub;
            spot.rub = now;
            u.pushes(spot, 1, by.x, a, b);
            w.pushes(spot, 2, by.y, a, b);
        }
    }

    fn hold(&mut self, a: &mut Moving, b: &mut Moving) {
        for spot in &mut self.spots[..self.count] {
            let over = spot.push - self.cap;
            if over > 0.0 {
                spot.push = self.cap;
                self.ways[0].pushes(spot, 0, -over, a, b);
            }
        }
    }

    fn bounce(&mut self, a: &mut Moving, b: &mut Moving, faster: f32) {
        for spot in &mut self.spots[..self.count] {
            if spot.closes > -faster || spot.all == 0.0 {
                continue;
            }
            let speed = self.ways[0].parts(spot, 0, a, b);
            let now = (spot.push - spot.mass * (speed + self.restitution * spot.closes)).max(0.0);
            let by = now - spot.push;
            spot.push = now;
            spot.all += by;
            self.ways[0].pushes(spot, 0, by, a, b);
        }
    }
}
