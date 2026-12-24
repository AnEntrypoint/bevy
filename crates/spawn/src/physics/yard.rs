use avian3d::parry::{
    bounding_volume::{Aabb, BoundingVolume},
    math::Pose,
    partitioning::{Bvh, BvhWorkspace, TraversalAction},
    query::{ContactManifold, DefaultQueryDispatcher, PersistentQueryDispatcher, QueryDispatcher},
    shape::SharedShape,
};
use bevy::math::{DMat3, DQuat, DVec3};

use super::{
    joints::{BALL, HINGE, SLIDER},
    layout::{self, BODY, HEAD, JOINT, MANIFOLD, POINT},
    solver::{Solver, long, unit},
};

pub const LEFT: u32 = u32::MAX;
const SKIN: f32 = 0.02;
const LOOSE: f32 = 0.1;
const SLOW: f64 = 0.05;
const SLOW_TURN: f64 = 0.08;
const DOZES: f64 = 0.5;
const LETS_GO: u8 = 4;
const TOUCHES: f64 = 0.002;
const MATCHES: f64 = 1e-4;
const SWAPS: usize = 64;
const NEVER: f64 = 1e9;

pub const COLLIDED: f64 = 1.0;
pub const ENTERED: f64 = 2.0;
pub const WENT_OUT: f64 = 3.0;
pub const BROKE: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Static,
    Kinematic,
    Dynamic,
    Walker,
}

impl Kind {
    pub fn of(n: u32) -> Self {
        match n {
            1 => Self::Kinematic,
            2 => Self::Dynamic,
            3 => Self::Walker,
            _ => Self::Static,
        }
    }
}

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug, Default)]
pub enum Blend {
    #[default]
    Average,
    Min,
    Multiply,
    Max,
}

impl Blend {
    pub fn of(n: f64) -> Self {
        match n as i64 {
            1 => Self::Min,
            2 => Self::Multiply,
            3 => Self::Max,
            _ => Self::Average,
        }
    }

    fn joins(self, other: Self, a: f64, b: f64) -> f64 {
        match if self > other { self } else { other } {
            Self::Average => (a + b) * 0.5,
            Self::Min => a.min(b),
            Self::Multiply => a * b,
            Self::Max => a.max(b),
        }
    }
}

#[derive(Clone)]
pub struct Part {
    pub live: bool,
    pub body: u32,
    pub shape: SharedShape,
    pub at: DVec3,
    pub turn: DQuat,
    pub layer: u32,
    pub sensor: bool,
    pub friction: f64,
    pub restitution: f64,
    pub blends: [Blend; 2],
    pub size: f64,
    pub(super) fat: Aabb,
    skipped: u32,
}

#[derive(Clone)]
pub struct Body {
    pub live: bool,
    pub kind: Kind,
    pub x: DVec3,
    pub q: DQuat,
    pub v: DVec3,
    pub w: DVec3,
    pub com: DVec3,
    pub mass: f64,
    pub inverse_mass: f64,
    pub inverse_inertia: [f64; 6],
    pub inertia: [f64; 6],
    pub volume: f64,
    pub lock: u16,
    pub damp: [f64; 2],
    pub falls: f64,
    pub force: DVec3,
    pub torque: DVec3,
    pub belt: DVec3,
    pub roll: f64,
    pub round: bool,
    pub awake: bool,
    pub still: f64,
    pub sent: Option<(DVec3, DQuat)>,
    pub parts: Vec<u32>,
    pub pairs: Vec<u32>,
    pub ties: Vec<u32>,
    pub strangers: Vec<u32>,
    pub reach: f64,
    pub(super) seat: u32,
    pub(super) seated: u32,
    pub(super) seen: u32,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            live: true,
            kind: Kind::Static,
            x: DVec3::ZERO,
            q: DQuat::IDENTITY,
            v: DVec3::ZERO,
            w: DVec3::ZERO,
            com: DVec3::ZERO,
            mass: 0.0,
            inverse_mass: 0.0,
            inverse_inertia: [0.0; 6],
            inertia: [0.0; 6],
            volume: 0.0,
            lock: 0,
            damp: [0.0; 2],
            falls: 1.0,
            force: DVec3::ZERO,
            torque: DVec3::ZERO,
            belt: DVec3::ZERO,
            roll: 0.0,
            round: false,
            awake: false,
            still: 0.0,
            sent: None,
            parts: Vec::new(),
            pairs: Vec::new(),
            ties: Vec::new(),
            strangers: Vec::new(),
            reach: 0.0,
            seat: LEFT,
            seated: 0,
            seen: 0,
        }
    }
}

impl Body {
    pub fn feet(&self) -> DVec3 {
        self.x - self.q * self.com
    }

    pub fn moving(&self) -> bool {
        self.sent.is_some() || self.v != DVec3::ZERO || self.w != DVec3::ZERO
    }

    pub fn dynamic(&self) -> bool {
        self.kind == Kind::Dynamic
    }

    pub fn world_inverse(&self) -> DMat3 {
        let i = &self.inverse_inertia;
        let own = DMat3::from_cols(DVec3::new(i[0], i[1], i[2]), DVec3::new(i[1], i[3], i[4]), DVec3::new(i[2], i[4], i[5]));
        let r = DMat3::from_quat(self.q);
        r * own * r.transpose()
    }

    pub fn speed_at(&self, place: DVec3) -> DVec3 {
        self.v + self.w.cross(place - self.x)
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Kept {
    sub: [u32; 2],
    feature: [u32; 2],
    push: f64,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Rubbed {
    sub: [u32; 2],
    rub: DVec3,
    twist: f64,
}

#[derive(Default)]
struct Pair {
    live: bool,
    parts: [u32; 2],
    manifolds: Vec<ContactManifold<(), ()>>,
    kept: Vec<Kept>,
    rubbed: Vec<Rubbed>,
    touching: bool,
    quiet: u8,
    sensor: bool,
    pub(super) seen: u32,
}

#[derive(Clone, Copy, Default)]
struct Spot {
    at: DVec3,
    gap: f64,
    feature: [u32; 2],
    push: f64,
}

#[derive(Clone, Copy, Default)]
struct Touch {
    key: (u32, u32, u32),
    pair: u32,
    bodies: [u32; 2],
    sub: [u32; 2],
    normal: DVec3,
    rub: DVec3,
    twist: f64,
    count: usize,
    spots: [Spot; 4],
}

#[derive(Clone)]
pub struct Tie {
    pub live: bool,
    pub bodies: [u32; 2],
    pub kind: u8,
    pub on: f64,
    pub f: [f64; 40],
    pub arms: [DVec3; 2],
    pub contacts: bool,
    pub goal: Option<DQuat>,
    pub goal_along: Option<f64>,
    pub strength: f64,
    pub twist: Option<[f64; 2]>,
    pub breaks: [f64; 2],
    pub bore: [f64; 2],
}

#[derive(Default)]
pub struct Yard {
    pub gravity: DVec3,
    pub bodies: Vec<Body>,
    pub parts: Vec<Part>,
    pub ties: Vec<Tie>,
    pub layers: [u32; 32],
    pub events: Vec<[f64; 10]>,
    pub walkers: Vec<Option<super::walk::Walk>>,
    pub on_foot: Vec<u32>,
    pub(super) tree: Bvh,
    pairs: Vec<Pair>,
    free_bodies: Vec<u32>,
    free_parts: Vec<u32>,
    free_pairs: Vec<u32>,
    free_ties: Vec<u32>,
    awake: Vec<u32>,
    carriers: Vec<u32>,
    fresh: Vec<u32>,
    found: Vec<u32>,
    touches: Vec<Touch>,
    seats: Vec<u32>,
    room: Vec<f64>,
    island: Vec<u32>,
    calm: Vec<f64>,
    solver: Solver,
    workspace: BvhWorkspace,
    swaps: usize,
    turn: u32,
    skipping: u32,
    pub(super) dozed: Vec<u32>,
    pub(super) stands: usize,
}

fn root(of: &mut [u32], mut i: u32) -> u32 {
    while of[i as usize] != i {
        of[i as usize] = of[of[i as usize] as usize];
        i = of[i as usize];
    }
    i
}

fn lay(room: &mut [f64], at: usize, v: DVec3) {
    room[at..at + 3].copy_from_slice(&v.to_array());
}

fn three(room: &[f64], at: usize) -> DVec3 {
    DVec3::new(room[at], room[at + 1], room[at + 2])
}

fn drops(of: &mut Vec<u32>, one: u32) {
    if let Some(at) = of.iter().position(|&n| n == one) {
        of.swap_remove(at);
    }
}

pub fn turned(q: DQuat) -> DVec3 {
    let q = if q.w < 0.0 { -q } else { q };
    let side = DVec3::new(q.x, q.y, q.z);
    let long = side.length();
    if long < 1e-9 { side * 2.0 } else { side * (2.0 * long.atan2(q.w) / long) }
}

fn fewer(points: &[avian3d::parry::query::TrackedContact<()>], chosen: &mut [usize; 4]) -> usize {
    if points.len() <= 4 {
        for (k, to) in chosen.iter_mut().enumerate() {
            *to = k;
        }
        return points.len();
    }
    let best = |score: &dyn Fn(usize) -> f32| (0..points.len()).fold((0, f32::NEG_INFINITY), |best, k| if score(k) > best.1 { (k, score(k)) } else { best }).0;
    let at = |k: usize| points[k].local_p1;
    let first = best(&|k| -points[k].dist);
    let second = best(&|k| at(k).distance_squared(at(first)));
    let along = at(second) - at(first);
    let side = |k: usize| along.cross(at(k) - at(first));
    let third = best(&|k| side(k).length_squared());
    let way = side(third);
    let fourth = best(&|k| -side(k).dot(way));
    *chosen = [first, second, third, fourth];
    if side(fourth).dot(way) >= 0.0 { 3 } else { 4 }
}

impl Yard {
    pub fn new(gravity: DVec3) -> Self {
        Self { gravity, layers: [u32::MAX; 32], ..Self::default() }
    }

    pub fn add_body(&mut self, body: Body) -> u32 {
        let at = self.free_bodies.pop().unwrap_or(self.bodies.len() as u32);
        if at as usize == self.bodies.len() {
            self.bodies.push(body);
            self.walkers.push(None);
        } else {
            self.bodies[at as usize] = body;
        }
        match self.bodies[at as usize].kind {
            Kind::Dynamic => self.wake(at),
            Kind::Walker => {
                self.stands += 1;
                self.walkers[at as usize] = Some(super::walk::Walk::default());
                self.on_foot.push(at);
                self.on_foot.sort_unstable();
            }
            _ => {}
        }
        at
    }

    pub fn drop_body(&mut self, body: u32) {
        for part in std::mem::take(&mut self.bodies[body as usize].parts) {
            self.drop_part(part);
        }
        for tie in self.bodies[body as usize].ties.clone() {
            self.drop_tie(tie);
        }
        drops(&mut self.awake, body);
        drops(&mut self.carriers, body);
        self.on_foot.retain(|&b| b != body);
        self.stands -= usize::from(self.walkers[body as usize].take().is_some());
        self.bodies[body as usize].live = false;
        self.free_bodies.push(body);
    }

    pub fn change_kind(&mut self, body: u32, kind: Kind) {
        let was = self.bodies[body as usize].kind;
        if was == kind {
            return;
        }
        self.wake_near(body);
        self.wake_standing(body);
        for pair in self.bodies[body as usize].pairs.clone() {
            self.drop_pair(pair);
        }
        drops(&mut self.awake, body);
        drops(&mut self.carriers, body);
        self.on_foot.retain(|&b| b != body);
        self.stands -= usize::from(self.walkers[body as usize].take().is_some());
        let one = &mut self.bodies[body as usize];
        one.kind = kind;
        one.awake = false;
        one.sent = None;
        let parts = one.parts.clone();
        match kind {
            Kind::Dynamic => self.wake(body),
            Kind::Walker => {
                self.stands += 1;
                self.walkers[body as usize] = Some(super::walk::Walk::default());
                self.on_foot.push(body);
                self.on_foot.sort_unstable();
            }
            _ => {}
        }
        self.fresh.extend(parts);
    }

    pub fn add_part(&mut self, body: u32, shape: SharedShape, at: DVec3, turn: DQuat) -> u32 {
        let size = f64::from(shape.compute_local_aabb().extents().max_element());
        let part = Part {
            live: true,
            body,
            shape,
            at,
            turn,
            layer: 0,
            sensor: false,
            friction: 0.5,
            restitution: 0.0,
            blends: [Blend::Average; 2],
            size,
            fat: Aabb::new_invalid(),
            skipped: 0,
        };
        let slot = self.free_parts.pop().unwrap_or(self.parts.len() as u32);
        if slot as usize == self.parts.len() {
            self.parts.push(part);
        } else {
            self.parts[slot as usize] = part;
        }
        self.bodies[body as usize].parts.push(slot);
        self.rouse(body);
        let fat = self.box_of(slot, 0.0).loosened(SKIN);
        self.fatten(slot, fat);
        slot
    }

    pub fn drop_part(&mut self, part: u32) {
        let body = self.parts[part as usize].body;
        self.rouses_near(part);
        self.rouse(body);
        let mine: Vec<u32> = self.bodies[body as usize].pairs.iter().copied().filter(|&p| self.pairs[p as usize].parts.contains(&part)).collect();
        for pair in mine {
            for of in self.pairs[pair as usize].parts {
                let other = self.parts[of as usize].body;
                if other != body && self.bodies[other as usize].dynamic() {
                    self.wake(other);
                }
            }
            self.drop_pair(pair);
        }
        drops(&mut self.bodies[body as usize].parts, part);
        self.tree.remove(part);
        self.parts[part as usize].live = false;
        self.fresh.retain(|&p| p != part);
        self.free_parts.push(part);
    }

    pub fn add_tie(&mut self, tie: Tie) -> u32 {
        let slot = self.free_ties.pop().unwrap_or(self.ties.len() as u32);
        let (bodies, contacts) = (tie.bodies, tie.contacts);
        if slot as usize == self.ties.len() {
            self.ties.push(tie);
        } else {
            self.ties[slot as usize] = tie;
        }
        for body in bodies {
            self.bodies[body as usize].ties.push(slot);
            self.wake(body);
        }
        if !contacts {
            for pair in self.bodies[bodies[0] as usize].pairs.clone() {
                let on = self.pairs[pair as usize].parts.map(|p| self.parts[p as usize].body);
                if on.contains(&bodies[1]) && !self.pairs[pair as usize].sensor {
                    self.drop_pair(pair);
                }
            }
        }
        slot
    }

    pub fn drop_tie(&mut self, tie: u32) {
        if !self.ties[tie as usize].live {
            return;
        }
        self.ties[tie as usize].live = false;
        for body in self.ties[tie as usize].bodies {
            drops(&mut self.bodies[body as usize].ties, tie);
            self.wake(body);
            let parts = self.bodies[body as usize].parts.clone();
            self.fresh.extend(parts);
        }
        self.free_ties.push(tie);
    }

    pub fn weigh(&mut self, body: u32, mass: Option<f64>, density: f64, middle: Option<DVec3>) {
        let one = &self.bodies[body as usize];
        let feet = one.feet();
        let (mut all, mut volume, mut com) = (0.0f64, 0.0f64, DVec3::ZERO);
        let mut held: Vec<(f64, DVec3, DMat3)> = Vec::with_capacity(one.parts.len());
        let mut round = !one.parts.is_empty();
        let mut reach = 0.0f64;
        for &part in one.parts.iter() {
            let part = &self.parts[part as usize];
            if part.sensor {
                continue;
            }
            round &= part.shape.as_ball().is_some() || part.shape.as_capsule().is_some();
            let of = part.shape.mass_properties(1.0);
            let space = f64::from(of.mass());
            let at = part.at + part.turn * of.local_com.as_dvec3();
            let r = DMat3::from_quat(part.turn);
            let own = of.reconstruct_inertia_matrix();
            let own = DMat3::from_cols(own.x_axis.as_dvec3(), own.y_axis.as_dvec3(), own.z_axis.as_dvec3());
            reach = reach.max(part.at.length() + f64::from(part.shape.compute_local_bounding_sphere().radius));
            volume += space;
            com += at * space;
            held.push((space, at, r * own * r.transpose()));
        }
        if volume > 0.0 {
            com /= volume;
            all = mass.unwrap_or(volume * density);
        } else if let Some(mass) = mass {
            all = mass;
        }
        let com = middle.unwrap_or(com);
        let share = if volume > 0.0 { all / volume } else { 0.0 };
        let mut sum = DMat3::ZERO;
        for (space, at, own) in held {
            let d = at - com;
            let far = DMat3::from_diagonal(DVec3::splat(d.length_squared())) - DMat3::from_cols(d * d.x, d * d.y, d * d.z);
            sum += (own + far * space) * share;
        }
        if volume <= 0.0 && all > 0.0 {
            sum = DMat3::from_diagonal(DVec3::splat(all * 0.1));
        }
        let six = |m: DMat3| [m.x_axis.x, m.x_axis.y, m.x_axis.z, m.y_axis.y, m.y_axis.z, m.z_axis.z];
        let one = &mut self.bodies[body as usize];
        one.volume = volume;
        one.mass = all;
        one.inertia = six(sum);
        one.inverse_mass = if one.dynamic() && all > 0.0 { 1.0 / all } else { 0.0 };
        let turns = one.dynamic() && sum.determinant() > 0.0;
        one.inverse_inertia = if turns { six(sum.inverse()) } else { [0.0; 6] };
        if one.inertia[1].abs() + one.inertia[2].abs() + one.inertia[4].abs() < one.inertia[0] * 1e-6 {
            for k in [1, 2, 4] {
                one.inverse_inertia[k] = 0.0;
            }
            let i = one.inverse_inertia;
            if (i[0] - i[3]).abs() + (i[0] - i[5]).abs() < i[0] * 1e-6 {
                one.inverse_inertia[3] = i[0];
                one.inverse_inertia[5] = i[0];
            }
        }
        one.round = round;
        one.reach = reach;
        one.com = com;
        one.x = feet + one.q * com;
    }

    pub fn wake_standing(&mut self, body: u32) {
        for k in 0..self.bodies[body as usize].parts.len() {
            self.rouses_near(self.bodies[body as usize].parts[k]);
        }
    }

    pub fn place(&mut self, body: u32, feet: DVec3, turn: DQuat) {
        self.wake_standing(body);
        let one = &mut self.bodies[body as usize];
        one.q = turn.normalize();
        one.x = feet + one.q * one.com;
        one.sent = None;
        self.shown(body, 0.0);
        self.wake_standing(body);
        self.wake_near(body);
        self.wake(body);
    }

    pub fn send(&mut self, body: u32, feet: DVec3, turn: DQuat) {
        let one = &mut self.bodies[body as usize];
        let q = turn.normalize();
        one.sent = Some((feet + q * one.com, q));
        self.carries(body);
    }

    pub fn set_speed(&mut self, body: u32, v: DVec3, w: DVec3) {
        let one = &mut self.bodies[body as usize];
        if one.kind == Kind::Walker {
            if let Some(walk) = &mut self.walkers[body as usize] {
                if walk.wish != v {
                    walk.wish = v;
                    if walk.asleep {
                        self.rouse(body);
                    }
                }
            }
            return;
        }
        if one.v == v && one.w == w {
            return;
        }
        one.v = v;
        one.w = w;
        match one.kind {
            Kind::Dynamic => self.wake(body),
            Kind::Kinematic => self.carries(body),
            _ => {}
        }
    }

    pub fn push(&mut self, body: u32, impulse: DVec3, place: Option<DVec3>, turning: DVec3) {
        let one = &mut self.bodies[body as usize];
        if !one.dynamic() {
            if let Some(walk) = &mut self.walkers[body as usize] {
                walk.wish += impulse / walk.mass.max(1e-3);
                self.rouse(body);
            }
            return;
        }
        let gives = one.world_inverse();
        one.v += impulse * one.inverse_mass;
        one.w += gives * (turning + place.map_or(DVec3::ZERO, |place| (place - one.x).cross(impulse)));
        self.wake(body);
    }

    pub(super) fn carried_near(&self, body: u32) -> bool {
        self.carriers.iter().any(|&other| {
            let other = &self.bodies[other as usize];
            other.parts.iter().any(|&a| {
                let fat = &self.parts[a as usize].fat;
                self.bodies[body as usize].parts.iter().any(|&b| self.parts[b as usize].fat.intersects(fat))
            })
        })
    }

    fn carries(&mut self, body: u32) {
        if !self.carriers.contains(&body) {
            self.carriers.push(body);
            self.wake_standing(body);
        }
    }

    pub fn wake(&mut self, body: u32) {
        self.rouse(body);
        let mut next = vec![body];
        while let Some(body) = next.pop() {
            let one = &mut self.bodies[body as usize];
            if !one.live || !one.dynamic() {
                continue;
            }
            one.still = 0.0;
            if one.awake {
                continue;
            }
            one.awake = true;
            self.awake.push(body);
            let one = &self.bodies[body as usize];
            for &pair in &one.pairs {
                let pair = &self.pairs[pair as usize];
                if pair.touching && !pair.sensor {
                    next.extend(pair.parts.map(|p| self.parts[p as usize].body));
                }
            }
            for &tie in &one.ties {
                next.extend(self.ties[tie as usize].bodies);
            }
        }
    }

    pub fn wake_near(&mut self, body: u32) {
        let near: Vec<u32> = self.bodies[body as usize]
            .pairs
            .iter()
            .filter(|&&p| !self.pairs[p as usize].sensor)
            .flat_map(|&p| self.pairs[p as usize].parts.map(|p| self.parts[p as usize].body))
            .filter(|&b| b != body)
            .collect();
        for body in near {
            self.wake(body);
        }
    }

    pub fn sleep(&mut self, body: u32) {
        let one = &mut self.bodies[body as usize];
        if one.awake {
            one.awake = false;
            one.v = DVec3::ZERO;
            one.w = DVec3::ZERO;
            drops(&mut self.awake, body);
        }
    }

    pub fn near(&self, part: u32, from: DVec3) -> Pose {
        let part = &self.parts[part as usize];
        let body = &self.bodies[part.body as usize];
        let at = body.feet() + body.q * part.at - from;
        Pose::from_parts(at.as_vec3(), (body.q * part.turn).as_quat())
    }

    fn box_of(&self, part: u32, dt: f64) -> Aabb {
        let of = &self.parts[part as usize];
        let body = &self.bodies[of.body as usize];
        let here = of.shape.compute_aabb(&self.near(part, DVec3::ZERO));
        if dt == 0.0 || !body.moving() {
            return here;
        }
        let went = (body.v + if body.dynamic() { self.gravity * (body.falls * dt) } else { DVec3::ZERO }) * dt;
        let spins = (long(body.w) * dt).min(1.0) as f32 * here.half_extents().length();
        let there = Aabb::new(here.mins + went.as_vec3(), here.maxs + went.as_vec3());
        here.merged(&there).loosened(spins)
    }

    fn fatten(&mut self, part: u32, fat: Aabb) {
        self.parts[part as usize].fat = fat;
        self.tree.insert(fat, part);
        self.fresh.push(part);
        self.swaps += 1;
    }

    fn shown(&mut self, body: u32, dt: f64) {
        for k in 0..self.bodies[body as usize].parts.len() {
            let part = self.bodies[body as usize].parts[k];
            let now = self.box_of(part, dt);
            if !now.mins.is_finite() || !now.maxs.is_finite() {
                continue;
            }
            let now = now.loosened(SKIN);
            if !self.parts[part as usize].fat.contains(&now) {
                let loose = if self.bodies[body as usize].kind == Kind::Static { 0.0 } else { LOOSE };
                self.fatten(part, now.loosened(loose));
            }
        }
    }

    pub fn passes(&self, a: u32, b: u32) -> bool {
        self.layers[a as usize & 31] & (1 << (b & 31)) == 0
    }

    pub(super) fn tied(&self, a: u32, b: u32) -> bool {
        let (one, other) = (&self.bodies[a as usize], &self.bodies[b as usize]);
        one.strangers.contains(&b)
            || other.strangers.contains(&a)
            || one.ties.iter().any(|&tie| {
                let tie = &self.ties[tie as usize];
                !tie.contacts && tie.bodies.contains(&b)
            })
    }

    pub fn estrange(&mut self, body: u32, from: Vec<u32>) {
        self.wake_near(body);
        self.wake(body);
        self.bodies[body as usize].strangers = from;
        for pair in self.bodies[body as usize].pairs.clone() {
            if !self.pairs[pair as usize].sensor {
                self.drop_pair(pair);
            }
        }
        let parts = self.bodies[body as usize].parts.clone();
        self.fresh.extend(parts);
    }

    pub fn face(&mut self, body: u32, turn: DQuat) {
        let one = &self.bodies[body as usize];
        let (feet, was, turn) = (one.feet(), one.q, turn.normalize());
        let upright = |part: &u32| {
            let part = &self.parts[*part as usize];
            let round = part.shape.as_ball().is_some() || part.shape.as_capsule().is_some() || part.shape.as_cylinder().is_some();
            round && part.at.x.abs() + part.at.z.abs() < 1e-9 && part.turn.w.abs() > 1.0 - 1e-12
        };
        let same = (was * DVec3::Y).distance_squared(turn * DVec3::Y) < 1e-18 && one.parts.iter().all(upright);
        let walled = self.walkers[body as usize].as_ref().is_some_and(|walk| walk.flags & (super::walk::WALL_LEFT | super::walk::WALL_RIGHT) != 0);
        let one = &mut self.bodies[body as usize];
        one.q = turn;
        one.x = feet + one.q * one.com;
        if !same || walled {
            self.rouse(body);
        }
    }

    fn may_touch(&self, a: u32, b: u32) -> bool {
        let (pa, pb) = (&self.parts[a as usize], &self.parts[b as usize]);
        if !pa.live || !pb.live || pa.body == pb.body || pa.sensor && pb.sensor || self.passes(pa.layer, pb.layer) {
            return false;
        }
        let (ka, kb) = (self.bodies[pa.body as usize].kind, self.bodies[pb.body as usize].kind);
        if pa.sensor || pb.sensor {
            return ka != Kind::Static || kb != Kind::Static;
        }
        (ka == Kind::Dynamic || kb == Kind::Dynamic) && !self.tied(pa.body, pb.body)
    }

    fn find_pairs(&mut self) {
        let mut fresh = std::mem::take(&mut self.fresh);
        fresh.sort_unstable();
        fresh.dedup();
        for &part in &fresh {
            if !self.parts[part as usize].live {
                continue;
            }
            self.found.clear();
            let fat = self.parts[part as usize].fat;
            self.found.extend(self.tree.intersect_aabb(&fat));
            let holds = self.stands > 0 && self.holds(part);
            for k in 0..self.found.len() {
                let other = self.found[k];
                if holds {
                    self.rouse(self.parts[other as usize].body);
                }
                if other == part || !self.may_touch(part, other) || !self.parts[other as usize].fat.intersects(&fat) {
                    continue;
                }
                let key = [part.min(other), part.max(other)];
                let (ba, bb) = (self.parts[key[0] as usize].body, self.parts[key[1] as usize].body);
                let short = if self.bodies[ba as usize].pairs.len() < self.bodies[bb as usize].pairs.len() { ba } else { bb };
                if self.bodies[short as usize].pairs.iter().any(|&p| self.pairs[p as usize].parts == key) {
                    continue;
                }
                let slot = self.add_pair(key);
                if self.pairs[slot as usize].sensor {
                    self.senses(slot);
                }
            }
        }
        fresh.clear();
        self.fresh = fresh;
        if self.swaps > SWAPS {
            self.swaps = 0;
            self.tree.optimize_incremental(&mut self.workspace);
        }
    }

    fn add_pair(&mut self, parts: [u32; 2]) -> u32 {
        let slot = self.free_pairs.pop().unwrap_or(self.pairs.len() as u32);
        if slot as usize == self.pairs.len() {
            self.pairs.push(Pair::default());
        }
        let sensor = parts.iter().any(|&p| self.parts[p as usize].sensor);
        let pair = &mut self.pairs[slot as usize];
        pair.live = true;
        pair.parts = parts;
        pair.sensor = sensor;
        pair.touching = false;
        pair.quiet = 0;
        pair.kept.clear();
        pair.rubbed.clear();
        pair.seen = 0;
        for part in parts {
            let body = self.parts[part as usize].body;
            self.bodies[body as usize].pairs.push(slot);
        }
        slot
    }

    fn drop_pair(&mut self, slot: u32) {
        let pair = &mut self.pairs[slot as usize];
        if !pair.live {
            return;
        }
        pair.live = false;
        let (parts, touched, sensor) = (pair.parts, pair.touching, pair.sensor);
        pair.touching = false;
        for part in parts {
            let body = self.parts[part as usize].body;
            drops(&mut self.bodies[body as usize].pairs, slot);
        }
        if sensor && touched {
            self.crossed(WENT_OUT, parts);
        }
        self.free_pairs.push(slot);
    }

    pub(super) fn crossed(&mut self, what: f64, parts: [u32; 2]) {
        let first = usize::from(!self.parts[parts[0] as usize].sensor);
        self.events.push([what, parts[first].into(), parts[1 - first].into(), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    pub fn step(&mut self, dt: f64, slices: usize) {
        if !(dt > 0.0) {
            return;
        }
        self.dozed.clear();
        self.turn = self.turn.wrapping_add(1).max(1);
        for k in 0..self.carriers.len() {
            let one = &mut self.bodies[self.carriers[k] as usize];
            if let Some((x, q)) = one.sent {
                one.v = (x - one.x) / dt;
                one.w = turned(q * one.q.conjugate()) / dt;
            }
        }
        self.walks(dt);
        self.awake.sort_unstable();
        for list in 0..3 {
            for k in 0..[self.awake.len(), self.carriers.len(), self.on_foot.len()][list] {
                let body = [&self.awake, &self.carriers, &self.on_foot][list][k];
                self.shown(body, dt);
            }
        }
        self.find_pairs();
        self.meet(dt);
        self.pull(dt);
        self.solve(dt, slices);
        self.doze(dt);
        self.events.sort_by(|a, b| a[..3].iter().zip(&b[..3]).fold(std::cmp::Ordering::Equal, |so, (a, b)| so.then(a.total_cmp(b))));
    }

    fn meet(&mut self, dt: f64) {
        self.touches.clear();
        for list in 0..2 {
            for k in 0..[self.carriers.len(), self.on_foot.len()][list] {
                let body = [&self.carriers, &self.on_foot][list][k];
                self.meet_body(body, dt);
            }
        }
        let mut k = 0;
        while k < self.awake.len() {
            let body = self.awake[k];
            self.meet_body(body, dt);
            k += 1;
        }
        self.awake.sort_unstable();
        self.touches.sort_unstable_by_key(|touch| touch.key);
    }

    fn meet_body(&mut self, body: u32, dt: f64) {
        let mut k = 0;
        while k < self.bodies[body as usize].pairs.len() {
            let slot = self.bodies[body as usize].pairs[k];
            k += 1;
            let pair = &self.pairs[slot as usize];
            if pair.seen == self.turn {
                continue;
            }
            let [a, b] = pair.parts;
            if !self.parts[a as usize].fat.intersects(&self.parts[b as usize].fat) {
                self.drop_pair(slot);
                k -= 1;
                continue;
            }
            self.pairs[slot as usize].seen = self.turn;
            if self.pairs[slot as usize].sensor {
                self.senses(slot);
            } else {
                self.touch(slot, dt);
            }
        }
    }

    fn senses(&mut self, slot: u32) {
        let parts = self.pairs[slot as usize].parts;
        let from = self.bodies[self.parts[parts[0] as usize].body as usize].x;
        let (a, b) = (self.near(parts[0], from), self.near(parts[1], from));
        let shapes = parts.map(|p| self.parts[p as usize].shape.clone());
        let inside = avian3d::parry::query::intersection_test(&a, &*shapes[0].0, &b, &*shapes[1].0).is_ok_and(|hit| hit.intersecting);
        if inside != self.pairs[slot as usize].touching {
            self.pairs[slot as usize].touching = inside;
            self.crossed(if inside { ENTERED } else { WENT_OUT }, parts);
        }
    }

    fn touch(&mut self, slot: u32, dt: f64) {
        let mut pair = std::mem::take(&mut self.pairs[slot as usize]);
        let bodies = pair.parts.map(|p| self.parts[p as usize].body);
        let [ba, bb] = bodies.map(|b| &self.bodies[b as usize]);
        let from = if ba.dynamic() { ba.x } else { bb.x };
        let (pa, pb) = (self.near(pair.parts[0], from), self.near(pair.parts[1], from));
        let falls = long(self.gravity) * dt;
        let fast = long(bb.v - ba.v) + long(ba.w) * ba.reach.min(4.0) + long(bb.w) * bb.reach.min(4.0) + falls;
        let sight = SKIN + (fast * dt) as f32;
        for manifold in &mut pair.manifolds {
            manifold.points.clear();
        }
        let (sa, sb) = (&self.parts[pair.parts[0] as usize].shape, &self.parts[pair.parts[1] as usize].shape);
        let known = DefaultQueryDispatcher.contact_manifolds(&pa.inv_mul(&pb), &*sa.0, &*sb.0, sight, &mut pair.manifolds, &mut None);
        let mut any = false;
        if known.is_ok() {
            for (at, manifold) in pair.manifolds.iter().enumerate() {
                if manifold.points.is_empty() {
                    continue;
                }
                let mut chosen = [0; 4];
                let count = fewer(&manifold.points, &mut chosen);
                let sub = [manifold.subshape1, manifold.subshape2];
                let inner = manifold.subshape_pos1().copied();
                let frame = inner.map_or(pa, |inner| pa * inner);
                let normal = (frame.rotation * manifold.local_n1).as_dvec3().normalize_or_zero();
                if normal == DVec3::ZERO {
                    continue;
                }
                let old = pair.rubbed.iter().find(|r| r.sub == sub).copied().unwrap_or_default();
                let mut touch = Touch {
                    key: (pair.parts[0], pair.parts[1], at as u32),
                    pair: slot,
                    bodies,
                    sub,
                    normal,
                    rub: old.rub - normal * old.rub.dot(normal),
                    twist: old.twist,
                    count,
                    spots: [Spot::default(); 4],
                };
                for (spot, &k) in touch.spots.iter_mut().zip(&chosen[..count]) {
                    let point = &manifold.points[k];
                    let gap = f64::from(point.dist);
                    let feature = [point.fid1.0, point.fid2.0];
                    spot.at = from + (frame * point.local_p1).as_dvec3() + normal * (gap * 0.5);
                    spot.gap = gap;
                    spot.feature = feature;
                    spot.push = pair.kept.iter().find(|k| k.sub == sub && k.feature == feature).map_or(0.0, |k| k.push);
                }
                any = true;
                self.touches.push(touch);
            }
        }
        if any {
            for body in bodies {
                if self.bodies[body as usize].dynamic() && !self.bodies[body as usize].awake {
                    self.wake(body);
                }
            }
        } else {
            pair.kept.clear();
            pair.rubbed.clear();
            pair.quiet = pair.quiet.saturating_add(1);
            if pair.quiet >= LETS_GO {
                pair.touching = false;
            }
        }
        self.pairs[slot as usize] = pair;
    }

    fn pull(&mut self, dt: f64) {
        for at in 0..self.ties.len() {
            let tie = &self.ties[at];
            if !tie.live || !tie.bodies.iter().any(|&b| self.bodies[b as usize].awake) {
                continue;
            }
            for body in tie.bodies {
                self.wake(body);
            }
            let tie = &self.ties[at];
            let [a, b] = tie.bodies.map(|b| &self.bodies[b as usize]);
            let axis = a.q * DVec3::new(tie.f[6], tie.f[7], tie.f[8]);
            let rate = 0.3 / dt;
            if let (Some(goal), HINGE | SLIDER) = (tie.goal_along, tie.kind) {
                let now = if tie.kind == HINGE { self.angle(at) } else { self.along(at) };
                let speed = (goal - now) * rate * tie.strength.clamp(0.0, 1.0);
                self.ties[at].f[24] = speed;
                continue;
            }
            if tie.kind != BALL {
                continue;
            }
            let apart = b.w - a.w;
            let mut wants = DVec3::ZERO;
            if let Some(goal) = tie.goal {
                let off = turned(a.q * goal * b.q.conjugate());
                wants = (off * rate - apart) * tie.strength.clamp(0.0, 1.0);
            }
            if let Some([least, most]) = tie.twist {
                let twist = self.twist(at);
                let over = if twist < least { least - twist } else if twist > most { most - twist } else { 0.0 };
                if over != 0.0 {
                    let now = (apart + wants).dot(axis);
                    let to = over * rate;
                    if (to - now) * over.signum() > 0.0 {
                        wants += axis * (to - now);
                    }
                }
            }
            if wants == DVec3::ZERO {
                continue;
            }
            let (ia, ib) = (if a.dynamic() { a.world_inverse() } else { DMat3::ZERO }, if b.dynamic() { b.world_inverse() } else { DMat3::ZERO });
            let both = ia + ib;
            if both.determinant() <= 0.0 {
                continue;
            }
            let push = both.inverse() * wants;
            let bodies = tie.bodies;
            self.bodies[bodies[0] as usize].w -= ia * push;
            self.bodies[bodies[1] as usize].w += ib * push;
        }
        self.awake.sort_unstable();
    }

    pub fn angle(&self, tie: usize) -> f64 {
        let tie = &self.ties[tie];
        let [a, b] = tie.bodies.map(|b| self.bodies[b as usize].q);
        let axis = a * DVec3::new(tie.f[6], tie.f[7], tie.f[8]);
        let (sa, sb) = (a * DVec3::new(tie.f[12], tie.f[13], tie.f[14]), b * DVec3::new(tie.f[15], tie.f[16], tie.f[17]));
        sa.cross(sb).dot(axis).atan2(sa.dot(sb))
    }

    fn along(&self, tie: usize) -> f64 {
        let tie = &self.ties[tie];
        let [a, b] = tie.bodies.map(|b| &self.bodies[b as usize]);
        let axis = a.q * DVec3::new(tie.f[6], tie.f[7], tie.f[8]);
        (b.feet() + b.q * tie.arms[1] - a.feet() - a.q * tie.arms[0]).dot(axis)
    }

    fn twist(&self, tie: usize) -> f64 {
        let tie = &self.ties[tie];
        let [a, b] = tie.bodies.map(|b| self.bodies[b as usize].q);
        let (na, nb) = (a * DVec3::new(tie.f[6], tie.f[7], tie.f[8]), b * DVec3::new(tie.f[9], tie.f[10], tie.f[11]));
        let lean = DQuat::from_rotation_arc(nb, na);
        let (sa, sb) = (a * DVec3::new(tie.f[12], tie.f[13], tie.f[14]), lean * (b * DVec3::new(tie.f[15], tie.f[16], tie.f[17])));
        sa.cross(sb).dot(na).atan2(sa.dot(sb))
    }

    fn seat(&mut self, body: u32) -> usize {
        let one = &mut self.bodies[body as usize];
        if one.seated != self.turn {
            one.seated = self.turn;
            one.seat = self.seats.len() as u32;
            self.seats.push(body);
        }
        one.seat as usize
    }

    fn solve(&mut self, dt: f64, slices: usize) {
        use layout::{body as at, head, joint, manifold, point};
        self.seats.clear();
        for k in 0..self.awake.len() {
            self.seat(self.awake[k]);
        }
        for k in 0..self.touches.len() {
            for body in self.touches[k].bodies {
                self.seat(body);
            }
        }
        let ties: Vec<usize> = (0..self.ties.len()).filter(|&t| self.ties[t].live && self.ties[t].bodies.iter().any(|&b| self.bodies[b as usize].awake)).collect();
        for &tie in &ties {
            for body in self.ties[tie].bodies {
                self.seat(body);
            }
        }
        let (bodies, manifolds) = (self.seats.len(), self.touches.len());
        if !self.awake.is_empty() {
            let size = layout::room(bodies, manifolds, ties.len());
            self.room.clear();
            self.room.resize(size, 0.0);
            let room = &mut self.room;
            room[head::VERSION] = layout::VERSION;
            room[head::BODIES] = bodies as f64;
            room[head::MANIFOLDS] = manifolds as f64;
            room[head::JOINTS] = ties.len() as f64;
            room[head::DT] = dt;
            room[head::PARTS] = slices as f64;
            lay(room, head::GRAVITY, self.gravity);
            room[head::BOUNCE] = 0.5;
            for (r, &body) in room[HEAD..].chunks_exact_mut(BODY).zip(&self.seats) {
                let one = &self.bodies[body as usize];
                lay(r, at::X, one.x);
                r[at::Q..at::Q + 4].copy_from_slice(&one.q.to_array());
                r[at::BEAR] = 0.0;
                lay(r, at::BELT, one.belt);
                r[at::ROLL] = one.roll;
                r[at::ROUND] = f64::from(u8::from(one.round));
                if one.awake {
                    lay(r, at::V, one.v);
                    lay(r, at::W, one.w);
                    r[at::INVERSE_MASS] = one.inverse_mass;
                    r[at::INVERSE_INERTIA..at::INVERSE_INERTIA + 6].copy_from_slice(&one.inverse_inertia);
                    r[at::DAMP..at::DAMP + 2].copy_from_slice(&one.damp);
                    lay(r, at::PUSH, one.force * one.inverse_mass + self.gravity * (one.falls - 1.0));
                    if one.torque != DVec3::ZERO {
                        lay(r, at::PUSH + 3, one.world_inverse() * one.torque);
                    }
                    r[at::KIND] = layout::DYNAMIC.into();
                    r[at::LOCK] = one.lock.into();
                } else if matches!(one.kind, Kind::Kinematic | Kind::Walker) && one.moving() {
                    lay(r, at::V, one.v);
                    lay(r, at::W, one.w);
                    r[at::KIND] = layout::KINEMATIC.into();
                } else {
                    r[at::KIND] = layout::STATIC.into();
                }
            }
            let rubs = self.solver.rubs();
            rubs.clear();
            let from = HEAD + bodies * BODY;
            for (r, touch) in room[from..].chunks_exact_mut(MANIFOLD).zip(&self.touches) {
                let [a, b] = [touch.key.0, touch.key.1].map(|p| &self.parts[p as usize]);
                rubs.push([
                    a.blends[0].joins(b.blends[0], a.friction, b.friction),
                    a.blends[1].joins(b.blends[1], a.restitution, b.restitution),
                ]);
                r[manifold::A] = self.bodies[touch.bodies[0] as usize].seat.into();
                r[manifold::B] = self.bodies[touch.bodies[1] as usize].seat.into();
                r[manifold::COUNT] = touch.count as f64;
                lay(r, manifold::NORMAL, touch.normal);
                lay(r, manifold::RUB, touch.rub);
                r[manifold::TWIST] = touch.twist;
                for (k, spot) in touch.spots[..touch.count].iter().enumerate() {
                    let p = manifold::POINTS + k * POINT;
                    lay(r, p + point::AT, spot.at);
                    r[p + point::GAP] = spot.gap;
                    r[p + point::PUSH] = spot.push;
                }
            }
            let joints = from + manifolds * MANIFOLD;
            for (r, &tie) in room[joints..].chunks_exact_mut(JOINT).zip(&ties) {
                let tie = &self.ties[tie];
                r[joint::A] = self.bodies[tie.bodies[0] as usize].seat.into();
                r[joint::B] = self.bodies[tie.bodies[1] as usize].seat.into();
                r[joint::KIND] = tie.kind.into();
                r[joint::ON] = tie.on;
                r[joint::NUMBERS..joint::NUMBERS + 40].copy_from_slice(&tie.f);
                for k in 0..2 {
                    lay(r, joint::NUMBERS + 3 * k, tie.arms[k] - self.bodies[tie.bodies[k] as usize].com);
                }
            }
            if self.solver.solve(&mut self.room).is_ok() {
                self.takes(&ties, dt, slices);
            }
        }
        for k in 0..self.on_foot.len() {
            self.arrives(self.on_foot[k], dt);
        }
        let carriers = std::mem::take(&mut self.carriers);
        for &body in &carriers {
            self.arrives(body, dt);
        }
        self.carriers = carriers;
        for k in (0..self.carriers.len()).rev() {
            let one = &self.bodies[self.carriers[k] as usize];
            if !one.moving() {
                self.carriers.swap_remove(k);
            }
        }
        self.carriers.sort_unstable();
    }

    fn arrives(&mut self, body: u32, dt: f64) {
        let one = &mut self.bodies[body as usize];
        if let Some((x, q)) = one.sent.take() {
            one.x = x;
            one.q = q;
            if one.kind == Kind::Kinematic {
                one.v = DVec3::ZERO;
                one.w = DVec3::ZERO;
            }
        } else if one.kind == Kind::Kinematic {
            one.x += one.v * dt;
            one.q = unit(DQuat::from_scaled_axis(one.w * dt) * one.q);
        }
    }

    fn takes(&mut self, ties: &[usize], dt: f64, slices: usize) {
        use layout::{body as at, joint, manifold, point};
        let bodies = self.seats.len();
        for (r, &body) in self.room[HEAD..].chunks_exact(BODY).zip(&self.seats) {
            let one = &mut self.bodies[body as usize];
            if !one.awake {
                continue;
            }
            let (x, v, w) = (three(r, at::X), three(r, at::V), three(r, at::W));
            let q = DQuat::from_slice(&r[at::Q..at::Q + 4]);
            if !x.is_finite() || !q.is_finite() || !v.is_finite() || !w.is_finite() {
                one.v = DVec3::ZERO;
                one.w = DVec3::ZERO;
                continue;
            }
            one.x = x;
            one.q = q;
            one.v = v;
            one.w = w;
        }
        for touch in &self.touches {
            let pair = &mut self.pairs[touch.pair as usize];
            pair.kept.clear();
            pair.rubbed.clear();
        }
        let from = HEAD + bodies * BODY;
        let mut k = 0;
        while k < self.touches.len() {
            let slot = self.touches[k].pair;
            let (mut most, mut held, mut place, mut normal, mut close) = (0.0, 0.0, DVec3::ZERO, DVec3::ZERO, false);
            while k < self.touches.len() && self.touches[k].pair == slot {
                let touch = &self.touches[k];
                let r = &self.room[from + k * MANIFOLD..from + (k + 1) * MANIFOLD];
                let pair = &mut self.pairs[slot as usize];
                pair.rubbed.push(Rubbed { sub: touch.sub, rub: three(r, manifold::RUB), twist: r[manifold::TWIST] });
                for (n, spot) in touch.spots[..touch.count].iter().enumerate() {
                    let p = manifold::POINTS + n * POINT;
                    let (push, blow) = (r[p + point::PUSH], r[p + point::MOST]);
                    pair.kept.push(Kept { sub: touch.sub, feature: spot.feature, push });
                    most += blow;
                    let weight = blow + MATCHES;
                    held += weight;
                    place += spot.at * weight;
                    normal += touch.normal * weight;
                    close |= blow > 0.0 || spot.gap < TOUCHES;
                }
                k += 1;
            }
            let pair = &mut self.pairs[slot as usize];
            if close {
                pair.quiet = 0;
                if !pair.touching {
                    pair.touching = true;
                    let (place, normal) = (place / held, -normal.normalize_or_zero());
                    self.events.push([COLLIDED, pair.parts[0].into(), pair.parts[1].into(), place.x, place.y, place.z, normal.x, normal.y, normal.z, most]);
                }
            } else {
                pair.quiet = pair.quiet.saturating_add(1);
                if pair.quiet >= LETS_GO {
                    pair.touching = false;
                }
            }
        }
        let joints = from + self.touches.len() * MANIFOLD;
        let h = dt / (slices.max(1) * 2) as f64;
        let mut broken = Vec::new();
        for (r, &at) in self.room[joints..].chunks_exact(JOINT).zip(ties) {
            let tie = &mut self.ties[at];
            tie.on = r[joint::ON];
            let arms = [0, 1, 2, 3, 4, 5].map(|k| tie.f[k]);
            tie.f.copy_from_slice(&r[joint::NUMBERS..joint::NUMBERS + 40]);
            tie.f[..6].copy_from_slice(&arms);
            tie.bore = [tie.f[39], (three(&tie.f, 33).length() + tie.f[36].abs() + tie.f[37].abs()) / h];
            if tie.bore[0] > tie.breaks[0] || tie.bore[1] > tie.breaks[1] {
                broken.push(at);
            }
        }
        for at in broken {
            let bore = self.ties[at].bore;
            let force = bore[0] > self.ties[at].breaks[0];
            self.events.push([BROKE, at as f64, f64::from(u8::from(!force)), bore[0], bore[1], 0.0, 0.0, 0.0, 0.0, 0.0]);
            self.drop_tie(at as u32);
        }
    }

    fn doze(&mut self, dt: f64) {
        if self.awake.is_empty() {
            return;
        }
        self.island.clear();
        self.island.extend(0..self.seats.len() as u32);
        self.calm.clear();
        self.calm.resize(self.seats.len(), NEVER);
        for touch in &self.touches {
            let [a, b] = touch.bodies.map(|b| &self.bodies[b as usize]);
            if a.awake && b.awake {
                let (a, b) = (root(&mut self.island, a.seat), root(&mut self.island, b.seat));
                self.island[a.max(b) as usize] = a.min(b);
            }
        }
        for tie in self.ties.iter().filter(|t| t.live) {
            let [a, b] = tie.bodies.map(|b| &self.bodies[b as usize]);
            if a.awake && b.awake && a.seated == self.turn && b.seated == self.turn {
                let (a, b) = (root(&mut self.island, a.seat), root(&mut self.island, b.seat));
                self.island[a.max(b) as usize] = a.min(b);
            }
        }
        for touch in &self.touches {
            for (one, other) in [(0, 1), (1, 0)] {
                let (one, other) = (&self.bodies[touch.bodies[one] as usize], &self.bodies[touch.bodies[other] as usize]);
                if one.awake && !other.dynamic() && other.moving() {
                    let mine = root(&mut self.island, one.seat);
                    self.calm[mine as usize] = 0.0;
                }
            }
        }
        for k in 0..self.awake.len() {
            let one = &mut self.bodies[self.awake[k] as usize];
            if one.seated != self.turn {
                continue;
            }
            let slow = one.v.length_squared() < SLOW * SLOW && one.w.length_squared() < SLOW_TURN * SLOW_TURN && one.belt == DVec3::ZERO;
            one.still = if slow { one.still + dt } else { 0.0 };
            let (seat, still) = (one.seat, one.still);
            let mine = root(&mut self.island, seat) as usize;
            self.calm[mine] = self.calm[mine].min(still);
        }
        for k in (0..self.awake.len()).rev() {
            let body = self.awake[k];
            let one = &self.bodies[body as usize];
            if one.seated != self.turn {
                continue;
            }
            let mine = root(&mut self.island, one.seat) as usize;
            if self.calm[mine] >= DOZES {
                let one = &mut self.bodies[body as usize];
                one.awake = false;
                one.v = DVec3::ZERO;
                one.w = DVec3::ZERO;
                self.awake.remove(k);
                self.dozed.push(body);
            }
        }
    }

    pub fn moved(&self) -> impl Iterator<Item = u32> + '_ {
        self.awake.iter().chain(&self.dozed).chain(&self.on_foot).chain(&self.carriers).copied()
    }

    pub fn skip(&mut self, parts: impl Iterator<Item = u32>) {
        self.skipping = self.skipping.wrapping_add(1).max(1);
        for part in parts {
            if let Some(part) = self.parts.get_mut(part as usize) {
                part.skipped = self.skipping;
            }
        }
    }

    pub fn skips(&self, part: u32) -> bool {
        self.skipping != 0 && self.parts[part as usize].skipped == self.skipping
    }

    pub(super) fn within(&self, area: &Aabb, mut each: impl FnMut(u32)) {
        self.tree.traverse(|node| {
            if !node.aabb().intersects(area) {
                return TraversalAction::Prune;
            }
            if let Some(part) = node.leaf_data() {
                each(part);
            }
            TraversalAction::Continue
        });
    }

    pub fn save(&self, only: &[u32], out: &mut Vec<u8>) {
        let mut chosen: Vec<u32> = if only.is_empty() { (0..self.bodies.len() as u32).collect() } else { only.to_vec() };
        chosen.retain(|&b| self.bodies.get(b as usize).is_some_and(|b| b.live));
        chosen.sort_unstable();
        chosen.dedup();
        let mut put = |n: f64| out.extend(n.to_le_bytes());
        put(chosen.len() as f64);
        for &body in &chosen {
            let one = &self.bodies[body as usize];
            put(body.into());
            for v in [one.x, one.v, one.w, one.force, one.torque] {
                v.to_array().into_iter().for_each(&mut put);
            }
            one.q.to_array().into_iter().for_each(&mut put);
            put(if one.awake { 1.0 } else { 0.0 });
            put(one.still);
            put(one.parts.len() as f64);
            for &part in &one.parts {
                let fat = &self.parts[part as usize].fat;
                put(part.into());
                fat.mins.to_array().into_iter().chain(fat.maxs.to_array()).for_each(|n| put(n.into()));
            }
            let Some(walk) = &self.walkers[body as usize] else {
                put(0.0);
                continue;
            };
            put(1.0);
            for v in [walk.wish, walk.last, walk.end] {
                v.to_array().into_iter().for_each(&mut put);
            }
            for n in [walk.flags, u32::from(walk.asleep), u32::from(walk.rests), u32::from(walk.clean), walk.age.into(), u32::from(walk.ground.is_some())] {
                put(n.into());
            }
            if let Some(ground) = walk.ground {
                put(ground.part.into());
                put(ground.share);
                ground.normal.to_array().into_iter().chain(ground.place.to_array()).for_each(&mut put);
            }
            put(walk.hits.len() as f64);
            for hit in &walk.hits {
                put(hit.0.into());
                put(hit.1.into());
            }
        }
        let mut pairs: Vec<u32> = chosen.iter().flat_map(|&b| self.bodies[b as usize].pairs.iter().copied()).collect();
        pairs.sort_unstable_by_key(|&p| self.pairs[p as usize].parts);
        pairs.dedup();
        put(pairs.len() as f64);
        for pair in pairs {
            let pair = &self.pairs[pair as usize];
            for n in [pair.parts[0].into(), pair.parts[1].into(), f64::from(u8::from(pair.touching)), pair.quiet.into(), pair.kept.len() as f64, pair.rubbed.len() as f64] {
                put(n);
            }
            for kept in &pair.kept {
                for n in [kept.sub[0].into(), kept.sub[1].into(), kept.feature[0].into(), kept.feature[1].into(), kept.push] {
                    put(n);
                }
            }
            for rub in &pair.rubbed {
                for n in [rub.sub[0].into(), rub.sub[1].into(), rub.rub.x, rub.rub.y, rub.rub.z, rub.twist] {
                    put(n);
                }
            }
        }
        let ties: Vec<usize> = (0..self.ties.len()).filter(|&t| self.ties[t].live && self.ties[t].bodies.iter().any(|b| chosen.binary_search(b).is_ok())).collect();
        put(ties.len() as f64);
        for tie in ties {
            put(tie as f64);
            put(self.ties[tie].on);
            self.ties[tie].f[24..].iter().copied().for_each(&mut put);
        }
    }

    pub fn restore(&mut self, bytes: &[u8], only: &[u32]) -> bool {
        let mut numbers = bytes.chunks_exact(8).map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]));
        self.reads(&mut numbers, only).is_some()
    }

    fn reads(&mut self, from: &mut impl Iterator<Item = f64>, only: &[u32]) -> Option<()> {
        fn three(from: &mut impl Iterator<Item = f64>) -> Option<DVec3> {
            Some(DVec3::new(from.next()?, from.next()?, from.next()?))
        }
        let count = from.next()? as usize;
        let mut taken = Vec::with_capacity(count);
        for _ in 0..count {
            let body = from.next()? as u32;
            let x = three(from)?;
            let v = three(from)?;
            let w = three(from)?;
            let force = three(from)?;
            let torque = three(from)?;
            let q = DQuat::from_xyzw(from.next()?, from.next()?, from.next()?, from.next()?);
            let awake = from.next()? != 0.0;
            let still = from.next()?;
            let parts = from.next()? as usize;
            let known = self.bodies.get(body as usize).is_some_and(|b| b.live) && (only.is_empty() || only.contains(&body));
            if known {
                taken.push(body);
                for pair in self.bodies[body as usize].pairs.clone() {
                    self.pairs[pair as usize].touching &= !self.pairs[pair as usize].sensor;
                    self.drop_pair(pair);
                }
            }
            for _ in 0..parts {
                let part = from.next()? as u32;
                let (mins, maxs) = (three(from)?.as_vec3(), three(from)?.as_vec3());
                if known && self.parts.get(part as usize).is_some_and(|p| p.live && p.body == body) {
                    self.parts[part as usize].fat = Aabb::new(mins, maxs);
                    self.tree.remove(part);
                    self.tree.insert(self.parts[part as usize].fat, part);
                    self.fresh.retain(|&p| p != part);
                }
            }
            if from.next()? != 0.0 {
                let (wish, last, end) = (three(from)?, three(from)?, three(from)?);
                let flags = from.next()? as u32;
                let (asleep, rests, clean) = (from.next()? != 0.0, from.next()? != 0.0, from.next()? != 0.0);
                let age = from.next()? as u8;
                let ground = if from.next()? != 0.0 { Some(super::walk::Bump { part: from.next()? as u32, share: from.next()?, normal: three(from)?, place: three(from)? }) } else { None };
                let count = from.next()? as usize;
                let mut hits = Vec::with_capacity(count.min(64));
                for _ in 0..count {
                    hits.push((from.next()? as u32, from.next()? as u8));
                }
                if known {
                    self.rouse(body);
                    if let Some(walk) = &mut self.walkers[body as usize] {
                        (walk.wish, walk.last, walk.end, walk.flags, walk.rests, walk.clean, walk.age, walk.hits) = (wish, last, end, flags, rests, clean, age, hits);
                        walk.ground = ground.filter(|ground| self.parts.get(ground.part as usize).is_some_and(|part| part.live));
                        walk.asleep = asleep;
                    }
                    if asleep {
                        self.on_foot.retain(|&b| b != body);
                    }
                }
            }
            if !known {
                continue;
            }
            drops(&mut self.awake, body);
            let one = &mut self.bodies[body as usize];
            (one.x, one.q, one.v, one.w, one.force, one.torque) = (x, q, v, w, force, torque);
            one.awake = awake && one.dynamic();
            one.still = still;
            one.sent = None;
            if one.awake {
                self.awake.push(body);
            } else if one.kind == Kind::Kinematic && one.moving() {
                self.carries(body);
            }
        }
        let pairs = from.next()? as usize;
        for _ in 0..pairs {
            let parts = [from.next()? as u32, from.next()? as u32];
            let (touching, quiet) = (from.next()? != 0.0, from.next()? as u8);
            let (kept, rubbed) = (from.next()? as usize, from.next()? as usize);
            let fits = parts.iter().all(|&p| self.parts.get(p as usize).is_some_and(|p| p.live)) && parts.iter().any(|&p| taken.contains(&self.parts[p as usize].body)) && self.may_touch(parts[0], parts[1]);
            let slot = fits.then(|| self.add_pair(parts));
            for _ in 0..kept {
                let one = Kept {
                    sub: [from.next()? as u32, from.next()? as u32],
                    feature: [from.next()? as u32, from.next()? as u32],
                    push: from.next()?,
                };
                if let Some(slot) = slot {
                    self.pairs[slot as usize].kept.push(one);
                }
            }
            for _ in 0..rubbed {
                let one = Rubbed { sub: [from.next()? as u32, from.next()? as u32], rub: three(from)?, twist: from.next()? };
                if let Some(slot) = slot {
                    self.pairs[slot as usize].rubbed.push(one);
                }
            }
            if let Some(slot) = slot {
                self.pairs[slot as usize].touching = touching;
                self.pairs[slot as usize].quiet = quiet;
            }
        }
        let ties = from.next()? as usize;
        for _ in 0..ties {
            let (at, on) = (from.next()? as usize, from.next()?);
            for k in 24..40 {
                let n = from.next()?;
                if let Some(tie) = self.ties.get_mut(at).filter(|t| t.live) {
                    tie.f[k] = n;
                }
            }
            if let Some(tie) = self.ties.get_mut(at).filter(|t| t.live) {
                tie.on = on;
            }
        }
        self.awake.sort_unstable();
        self.events.clear();
        Some(())
    }
}
