use bevy::math::{DMat3, DQuat, DVec3};

use super::{
    layout::{JOINT, joint as at},
    small::{Block, EMPTY, NONE, Six, across, add, dot, gives, inverse, line, six, times, turn},
};

pub const BALL: u8 = 0;
pub const HINGE: u8 = 1;
pub const FIXED: u8 = 2;
pub const ROPE: u8 = 3;
pub const SPRING: u8 = 4;
pub const WHEEL: u8 = 5;
pub const SLIDER: u8 = 6;

const NUMBERS: usize = 40;
const ARM: usize = 0;
const AXIS: usize = 6;
const SIDE: usize = 12;
const FRAME: usize = 18;
const MIN: usize = 22;
const MAX: usize = 23;
const SPEED: usize = 24;
const FORCE: usize = 25;
const STIFFNESS: usize = 26;
const DAMPING: usize = 27;
const STEER: usize = 29;
const PUSH: usize = 30;
const TURN: usize = 33;
const MOTOR: usize = 36;
const LIMIT: usize = 37;
const ALONG: usize = 38;
const BORE: usize = 39;

const DRAWN: f64 = 0.2;
const STILL_GIVES: f64 = 0.405;
const PAST: f64 = 1e-9;
const JUDGED: usize = 3;
const ROUNDS: usize = 3;
const NO_END: f64 = 1e30;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Axis {
    #[default]
    Free,
    Motor,
    Least,
    Most,
}

impl Axis {
    fn of(n: f64) -> Self {
        match n as i64 {
            1 => Self::Motor,
            2 => Self::Least,
            3 => Self::Most,
            _ => Self::Free,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Held {
    pub body: usize,
    pub x: DVec3,
    pub q: DQuat,
    pub v: DVec3,
    pub w: DVec3,
    pub inverse_mass: DVec3,
    pub inverse_inertia: DMat3,
    pub own_inertia: DMat3,
    pub drawn: DVec3,
    pub drawn_turn: DVec3,
    pulled: DVec3,
}

impl Held {
    pub fn moves(&self) -> bool {
        self.inverse_mass.x > 0.0
    }

    fn pushed(&mut self, arm: DVec3, push: DVec3, turn: DVec3) {
        self.v += self.inverse_mass * push;
        self.w += self.inverse_inertia * (arm.cross(push) + turn);
    }

    fn speed_at(&self, arm: DVec3) -> DVec3 {
        self.v + self.w.cross(arm)
    }
}

struct Joint {
    a: usize,
    b: usize,
    kind: u8,
    axis: Axis,
    twin: Option<usize>,
    f: [f64; NUMBERS],
}

impl Joint {
    fn at(&self, k: usize) -> DVec3 {
        DVec3::new(self.f[k], self.f[k + 1], self.f[k + 2])
    }

    fn set(&mut self, k: usize, v: DVec3) {
        self.f[k] = v.x;
        self.f[k + 1] = v.y;
        self.f[k + 2] = v.z;
    }

    fn cap(&self, h: f64) -> f64 {
        if self.kind == HINGE { self.f[FORCE] * h } else { 0.0 }
    }

    fn bears(&mut self, push: f64) {
        self.f[BORE] = self.f[BORE].max(push);
    }

    fn motor_share(&self, all: f64, h: f64) -> f64 {
        let cap = self.cap(h);
        match self.f[SPEED] {
            to if to > 0.0 => cap,
            to if to < 0.0 => -cap,
            _ => all.clamp(-cap, cap),
        }
    }
}

struct Edge {
    joint: usize,
    parent: usize,
    child: usize,
    way: f64,
    rows: usize,
    on_child: Block,
    on_parent: Block,
    parent_gives: Block,
    share: Block,
    target: Six,
    drift: Six,
    read: Six,
    axis_row: Option<usize>,
    limited: bool,
    axis: DVec3,
    least: f64,
    most: f64,
}

#[derive(Clone, Copy)]
struct Slot {
    held: usize,
    gives: Block,
    speed: Six,
    pushed: Six,
}

#[derive(Clone, Copy)]
struct Group {
    edges: [usize; 2],
    slots: [usize; 2],
}

#[derive(Default)]
pub struct Joints {
    joints: Vec<Joint>,
    held: Vec<Held>,
    seats: Vec<Option<usize>>,
    slots: Vec<Slot>,
    edges: Vec<Edge>,
    groups: Vec<Group>,
    loose: Vec<usize>,
    weight: f64,
}

fn root(of: &mut [usize], mut i: usize) -> usize {
    while of[i] != i {
        of[i] = of[of[i]];
        i = of[i];
    }
    i
}

fn pair(held: &mut [Held], a: usize, b: usize) -> (&mut Held, &mut Held) {
    if a < b {
        let (low, high) = held.split_at_mut(b);
        (&mut low[a], &mut high[0])
    } else {
        let (low, high) = held.split_at_mut(a);
        (&mut high[0], &mut low[b])
    }
}

fn turn_from(goal: DQuat, q: DQuat) -> DVec3 {
    let off = q * goal.conjugate();
    let sign = if off.w < 0.0 { -2.0 } else { 2.0 };
    DVec3::new(off.x, off.y, off.z) * sign
}

impl Joints {
    pub fn len(&self) -> usize {
        self.joints.len()
    }

    pub fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }

    pub fn bodies(&mut self) -> &mut [Held] {
        &mut self.held
    }

    pub fn holds(&self, body: usize) -> bool {
        self.seats.get(body).is_some_and(Option::is_some)
    }

    pub fn pairs(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.joints.iter().map(|j| (self.held[j.a].body, self.held[j.b].body))
    }

    pub fn wheels(&self, body: impl Fn(usize) -> (DQuat, f64)) -> Vec<(usize, DVec3, f64)> {
        let mut out = Vec::new();
        for j in self.joints.iter().filter(|j| j.kind == WHEEL) {
            let wheel = self.held[j.b].body;
            let ((qa, ma), (qb, mb)) = (body(self.held[j.a].body), body(wheel));
            let along = (qb * j.at(AXIS + 3)).cross(qa * j.at(AXIS));
            if mb > 0.0 && along.length() > 1e-6 {
                out.push((wheel, along.normalize(), if ma < mb { ma / mb } else { 1.0 }));
            }
        }
        out
    }

    pub fn read(&mut self, room: &[f64], moves: impl Fn(usize) -> bool) {
        self.joints.clear();
        self.held.clear();
        self.seats.clear();
        for r in room.chunks_exact(JOINT) {
            let [a, b] = [at::A, at::B].map(|k| {
                let body = r[k] as usize;
                if self.seats.len() <= body {
                    self.seats.resize(body + 1, None);
                }
                *self.seats[body].get_or_insert_with(|| {
                    self.held.push(Held { body, ..Held::default() });
                    self.held.len() - 1
                })
            });
            let mut f = [0.0; NUMBERS];
            f.copy_from_slice(&r[at::NUMBERS..at::NUMBERS + NUMBERS]);
            f[BORE] = 0.0;
            self.joints.push(Joint { a, b, kind: r[at::KIND] as u8, axis: Axis::of(r[at::ON]), twin: None, f });
        }
        let still: Vec<bool> = self.held.iter().map(|h| !moves(h.body)).collect();
        self.trees(&still);
    }

    pub fn write(&self, room: &mut [f64]) {
        for (r, j) in room.chunks_exact_mut(JOINT).zip(&self.joints) {
            r[at::ON] = j.axis as u8 as f64;
            r[at::NUMBERS..at::NUMBERS + NUMBERS].copy_from_slice(&j.f);
        }
    }

    fn trees(&mut self, still: &[bool]) {
        self.slots.clear();
        self.edges.clear();
        self.groups.clear();
        self.loose.clear();
        let bodies = self.held.len();
        let mut set: Vec<usize> = (0..bodies).collect();
        let mut near: Vec<Vec<usize>> = vec![Vec::new(); bodies];
        let mut rings = Vec::new();
        let mut banks = Vec::new();
        for j in 0..self.joints.len() {
            let (a, b, kind) = (self.joints[j].a, self.joints[j].b, self.joints[j].kind);
            if still[a] && still[b] {
                continue;
            }
            if kind > FIXED {
                self.loose.push(j);
                continue;
            }
            if still[a] || still[b] {
                banks.push(j);
                continue;
            }
            let (ra, rb) = (root(&mut set, a), root(&mut set, b));
            if ra != rb {
                set[ra] = rb;
                near[a].push(j);
                near[b].push(j);
                continue;
            }
            let first = near[a].iter().copied().find(|&i| {
                let i = &self.joints[i];
                kind == BALL && i.kind == BALL && i.twin.is_none() && (i.a == b || i.b == b)
            });
            match first {
                Some(first) => self.joints[first].twin = Some(j),
                None => rings.push(j),
            }
        }
        let mut seat: Vec<Option<usize>> = vec![None; bodies];
        let mut stack = Vec::new();
        for from in 0..bodies {
            if seat[from].is_some() || near[from].is_empty() {
                continue;
            }
            seat[from] = Some(self.slot(from));
            stack.push((from, 0));
            while let Some((body, next)) = stack.pop() {
                let Some(&j) = near[body].get(next) else {
                    continue;
                };
                stack.push((body, next + 1));
                let child = self.joints[j].a + self.joints[j].b - body;
                if seat[child].is_some() {
                    continue;
                }
                let (parent, slot) = (seat[body].unwrap_or_default(), self.slot(child));
                seat[child] = Some(slot);
                self.edge(j, parent, slot, if child == self.joints[j].b { 1.0 } else { -1.0 });
                stack.push((child, 0));
            }
        }
        for j in banks {
            let (a, b) = (self.joints[j].a, self.joints[j].b);
            let (body, bank) = if still[a] { (b, a) } else { (a, b) };
            let parent = match seat[body] {
                Some(parent) => parent,
                None => self.slot(body),
            };
            seat[body] = Some(parent);
            let slot = self.slot(bank);
            self.edge(j, parent, slot, if bank == b { 1.0 } else { -1.0 });
        }
        if !self.edges.is_empty() {
            self.groups.push(Group { edges: [0, self.edges.len()], slots: [0, self.slots.len()] });
        }
        for j in rings {
            let (edge, slot) = (self.edges.len(), self.slots.len());
            let (a, b) = (self.joints[j].a, self.joints[j].b);
            self.slot(a);
            self.slot(b);
            self.edge(j, slot, slot + 1, 1.0);
            self.groups.push(Group { edges: [edge, edge + 1], slots: [slot, slot + 2] });
        }
    }

    fn slot(&mut self, held: usize) -> usize {
        self.slots.push(Slot { held, gives: EMPTY, speed: NONE, pushed: NONE });
        self.slots.len() - 1
    }

    fn edge(&mut self, joint: usize, parent: usize, child: usize, way: f64) {
        self.edges.push(Edge {
            joint,
            parent,
            child,
            way,
            rows: 0,
            on_child: EMPTY,
            on_parent: EMPTY,
            parent_gives: EMPTY,
            share: EMPTY,
            target: NONE,
            drift: NONE,
            read: NONE,
            axis_row: None,
            limited: false,
            axis: DVec3::ZERO,
            least: f64::INFINITY,
            most: f64::INFINITY,
        });
    }

    pub fn start(&mut self, h: f64) {
        for held in &mut self.held {
            held.drawn = DVec3::ZERO;
            held.drawn_turn = DVec3::ZERO;
            held.pulled = DVec3::ZERO;
        }
        self.stiffen(h);
        self.weight = self.held.iter().filter(|b| b.moves()).map(|b| 1.0 / b.inverse_mass.x).sum();
        for e in 0..self.edges.len() {
            let joint = &mut self.joints[self.edges[e].joint];
            let was = joint.f[MOTOR];
            joint.f[PUSH..=ALONG].fill(0.0);
            if joint.axis == Axis::Motor && joint.cap(h) <= 0.0 {
                joint.axis = Axis::Free;
            }
            if joint.axis == Axis::Free && joint.cap(h) > 0.0 {
                if was == 0.0 {
                    joint.axis = Axis::Motor;
                } else {
                    let push = joint.cap(h) * was.signum();
                    joint.f[MOTOR] = push;
                    let axis = self.held[joint.a].q * joint.at(AXIS);
                    let (a, b) = pair(&mut self.held, joint.a, joint.b);
                    a.pushed(DVec3::ZERO, DVec3::ZERO, -axis * push);
                    b.pushed(DVec3::ZERO, DVec3::ZERO, axis * push);
                }
            }
        }
        for g in 0..self.groups.len() {
            self.lay_group(g, h);
            self.draw_group(g);
        }
        for k in 0..self.loose.len() {
            warm_loose(&mut self.joints[self.loose[k]], &mut self.held, h);
        }
        self.solve(h, true);
    }

    pub fn solve(&mut self, h: f64, draws: bool) {
        for _ in 0..if self.loose.len() + self.groups.len() > 1 { ROUNDS } else { 1 } {
            for k in 0..self.loose.len() {
                solve_loose(&mut self.joints[self.loose[k]], &mut self.held, h, draws);
            }
            for g in 0..self.groups.len() {
                self.solve_group(g, h);
            }
        }
        for edge in &self.edges {
            let joint = &mut self.joints[edge.joint];
            let bore = joint.at(PUSH).length() / h;
            joint.bears(bore);
            if let Some(twin) = joint.twin {
                self.joints[twin].bears(bore);
            }
        }
    }

    fn stiffen(&mut self, h: f64) {
        for edge in &self.edges {
            let joint = &self.joints[edge.joint];
            let push = joint.at(PUSH).length() * h;
            if push == 0.0 {
                continue;
            }
            for (body, arm) in [(joint.a, joint.at(ARM)), (joint.b, joint.at(ARM + 3))] {
                let far = arm.length_squared();
                if self.held[body].moves() && far > 0.0 {
                    self.held[body].pulled += (DVec3::splat(far) - arm * arm) * (push / far.sqrt());
                }
            }
        }
        for held in &mut self.held {
            let own = held.own_inertia;
            let eases = DVec3::new(own.x_axis.x, own.y_axis.y, own.z_axis.z);
            let over = held.pulled * eases;
            if over.max_element() <= 1.0 || own.x_axis.y != 0.0 || own.x_axis.z != 0.0 || own.y_axis.z != 0.0 {
                continue;
            }
            let share = DVec3::ONE / over.max(DVec3::ONE);
            let r = DMat3::from_quat(held.q);
            held.inverse_inertia = r * DMat3::from_diagonal(eases * share) * r.transpose();
            held.w = r * (share * (r.transpose() * held.w));
        }
    }

    fn lay_group(&mut self, g: usize, h: f64) {
        let Group { edges, slots } = self.groups[g];
        for slot in &mut self.slots[slots[0]..slots[1]] {
            let held = &self.held[slot.held];
            slot.gives = gives(held.inverse_mass, if held.moves() { held.inverse_inertia } else { DMat3::ZERO });
        }
        for e in (edges[0]..edges[1]).rev() {
            self.rows(e, h);
            let edge = &mut self.edges[e];
            let rows = edge.rows;
            let child = self.slots[edge.child].gives;
            let parent = self.slots[edge.parent].gives;
            let mut closes = EMPTY;
            for k in 0..rows {
                let of_child = times(&child, &edge.on_child[k]);
                edge.parent_gives[k] = times(&parent, &edge.on_parent[k]);
                for n in 0..rows {
                    closes[n][k] = dot(&edge.on_child[n], &of_child) + dot(&edge.on_parent[n], &edge.parent_gives[k]);
                }
            }
            if !self.held[self.slots[edge.child].held].moves() {
                for (k, row) in closes.iter_mut().enumerate().take(3) {
                    row[k] += STILL_GIVES / self.weight;
                }
            }
            edge.share = inverse(&closes, rows);
            let gives = &mut self.slots[edge.parent].gives;
            for k in 0..rows {
                let mut part = NONE;
                for n in 0..rows {
                    add(&mut part, &edge.parent_gives[n], edge.share[k][n]);
                }
                for r in 0..6 {
                    add(&mut gives[r], &part, -edge.parent_gives[k][r]);
                }
            }
        }
    }

    fn rows(&mut self, e: usize, h: f64) {
        let edge = &mut self.edges[e];
        let twin = self.joints[edge.joint].twin.map(|t| {
            let twin = &self.joints[t];
            let same = twin.a == self.joints[edge.joint].a;
            if same { (twin.at(ARM), twin.at(ARM + 3)) } else { (twin.at(ARM + 3), twin.at(ARM)) }
        });
        let joint = &mut self.joints[edge.joint];
        let (a, b) = (self.held[joint.a], self.held[joint.b]);
        edge.target = NONE;
        edge.drift = NONE;
        edge.axis_row = None;
        edge.limited = false;
        let drawn = edge.way * DRAWN;
        let mut holds_point = |from: usize, arms: (DVec3, DVec3)| {
            let (ra, rb) = (a.q * arms.0, b.q * arms.1);
            let (rc, rp) = if edge.way > 0.0 { (rb, ra) } else { (ra, rb) };
            let apart = (b.x - a.x) + (rb - ra);
            for (k, way) in DVec3::AXES.into_iter().enumerate() {
                edge.on_child[from + k] = six(way, rc.cross(way));
                edge.on_parent[from + k] = six(way, rp.cross(way));
                edge.drift[from + k] = drawn * apart[k];
            }
        };
        holds_point(0, (joint.at(ARM), joint.at(ARM + 3)));
        if let Some(arms) = twin {
            holds_point(3, arms);
            edge.rows = 6;
            return;
        }
        let turns = |edge: &mut Edge, k: usize, way: DVec3, off: f64| {
            edge.on_child[k] = six(DVec3::ZERO, way);
            edge.on_parent[k] = six(DVec3::ZERO, way);
            edge.drift[k] = drawn * off;
        };
        let (na, nb) = (a.q * joint.at(AXIS), b.q * joint.at(AXIS + 3));
        match joint.kind {
            FIXED => {
                let frame = DQuat::from_xyzw(joint.f[FRAME], joint.f[FRAME + 1], joint.f[FRAME + 2], joint.f[FRAME + 3]);
                let off = turn_from(a.q * frame, b.q);
                for (k, way) in DVec3::AXES.into_iter().enumerate() {
                    turns(edge, 3 + k, way, off[k]);
                }
                edge.rows = 6;
                return;
            }
            HINGE => {
                let (u, w) = across(na);
                let leans = na.cross(nb);
                turns(edge, 3, u, leans.dot(u));
                turns(edge, 4, w, leans.dot(w));
                edge.rows = 5;
                edge.axis = na;
                edge.least = f64::INFINITY;
                edge.most = f64::INFINITY;
                edge.limited = joint.f[FORCE] > 0.0;
                if joint.f[MIN] < joint.f[MAX] {
                    let (sa, sb) = (a.q * joint.at(SIDE), b.q * joint.at(SIDE + 3));
                    let angle = sa.cross(sb).dot(na).atan2(sa.dot(sb));
                    edge.least = angle - joint.f[MIN];
                    edge.most = joint.f[MAX] - angle;
                    edge.limited = true;
                }
            }
            _ => {
                edge.rows = 3;
                let swing = na.cross(nb);
                if joint.f[MAX] <= 0.0 || swing.length() < 1e-9 {
                    joint.axis = Axis::Free;
                    return;
                }
                edge.axis = swing.normalize();
                edge.least = f64::INFINITY;
                edge.most = joint.f[MAX] - swing.length().atan2(na.dot(nb));
                edge.limited = true;
            }
        }
        if !edge.limited {
            joint.axis = Axis::Free;
            return;
        }
        if joint.axis == Axis::Least && edge.least == f64::INFINITY || joint.axis == Axis::Most && edge.most == f64::INFINITY {
            joint.axis = Axis::Free;
        }
        if matches!(joint.axis, Axis::Free | Axis::Motor) {
            if edge.least < -PAST {
                joint.axis = Axis::Least;
            } else if edge.most < -PAST {
                joint.axis = Axis::Most;
            }
        }
        if joint.axis == Axis::Motor && joint.cap(h) <= 0.0 {
            joint.axis = Axis::Free;
        }
        if joint.axis == Axis::Free {
            return;
        }
        let k = edge.rows;
        let off = match joint.axis {
            Axis::Least => edge.least,
            Axis::Most => -edge.most,
            _ => 0.0,
        };
        let axis = edge.axis;
        turns(edge, k, axis, off);
        edge.target[k] = if joint.axis == Axis::Motor { edge.way * joint.f[SPEED] } else { 0.0 };
        edge.axis_row = Some(k);
        edge.rows += 1;
    }

    fn draw_group(&mut self, g: usize) {
        let Group { slots, .. } = self.groups[g];
        for slot in &mut self.slots[slots[0]..slots[1]] {
            slot.speed = NONE;
        }
        self.sweep(g, true);
        for slot in &self.slots[slots[0]..slots[1]] {
            let held = &mut self.held[slot.held];
            if held.moves() {
                let drawn = held.inverse_mass * line(&slot.pushed);
                held.drawn += drawn;
                held.x += drawn;
                let turned = held.inverse_inertia * turn(&slot.pushed);
                held.drawn_turn += turned;
            }
        }
    }

    fn sweep(&mut self, g: usize, drawn: bool) {
        let Group { edges, slots } = self.groups[g];
        for slot in &mut self.slots[slots[0]..slots[1]] {
            slot.pushed = NONE;
        }
        for edge in self.edges[edges[0]..edges[1]].iter_mut().rev() {
            let (child, parent) = (self.slots[edge.child].speed, self.slots[edge.parent].speed);
            for k in 0..edge.rows {
                let apart = dot(&edge.on_child[k], &child) - dot(&edge.on_parent[k], &parent);
                edge.read[k] = apart + if drawn { edge.drift[k] } else { -edge.target[k] };
            }
            for k in 0..edge.rows {
                let push = dot(&edge.share[k], &edge.read);
                add(&mut self.slots[edge.parent].speed, &edge.parent_gives[k], push);
            }
            edge.read[edge.rows..].fill(0.0);
        }
        for edge in &self.edges[edges[0]..edges[1]] {
            let parent = self.slots[edge.parent].pushed;
            let mut off = NONE;
            for k in 0..edge.rows {
                off[k] = edge.read[k] - dot(&edge.parent_gives[k], &parent);
            }
            let mut push = NONE;
            for k in 0..edge.rows {
                push[k] = -dot(&edge.share[k], &off);
                add(&mut self.slots[edge.child].pushed, &edge.on_child[k], push[k]);
                add(&mut self.slots[edge.parent].pushed, &edge.on_parent[k], -push[k]);
            }
            if drawn {
                continue;
            }
            let joint = &mut self.joints[edge.joint];
            joint.set(PUSH, joint.at(PUSH) + line(&push) * edge.way);
            for k in 3..edge.rows {
                let along = line(&edge.on_child[k]);
                let by = push[k] * edge.way;
                if edge.axis_row == Some(k) {
                    joint.f[MOTOR] += by;
                } else if along == DVec3::ZERO {
                    joint.set(TURN, joint.at(TURN) + turn(&edge.on_child[k]) * by);
                } else {
                    joint.set(PUSH, joint.at(PUSH) + along * by);
                }
            }
        }
    }

    fn solve_group(&mut self, g: usize, h: f64) {
        for _ in 0..JUDGED {
            let slots = self.groups[g].slots;
            for slot in &mut self.slots[slots[0]..slots[1]] {
                let held = &self.held[slot.held];
                slot.speed = six(held.v, held.w);
            }
            self.sweep(g, false);
            for slot in &self.slots[slots[0]..slots[1]] {
                let held = &mut self.held[slot.held];
                if held.moves() {
                    held.v += held.inverse_mass * line(&slot.pushed);
                    held.w += held.inverse_inertia * turn(&slot.pushed);
                }
            }
            if !self.judge(g, h) {
                break;
            }
            self.lay_group(g, h);
        }
        let edges = self.groups[g].edges;
        for edge in self.edges[edges[0]..edges[1]].iter().filter(|e| e.limited) {
            let joint = &mut self.joints[edge.joint];
            let all = joint.f[MOTOR] + joint.f[LIMIT];
            let motor = if matches!(joint.axis, Axis::Least | Axis::Most) { joint.motor_share(all, h) } else { all };
            joint.f[MOTOR] = motor;
            joint.f[LIMIT] = all - motor;
        }
    }

    fn judge(&mut self, g: usize, h: f64) -> bool {
        let edges = self.groups[g].edges;
        let mut anew = false;
        for edge in self.edges[edges[0]..edges[1]].iter().filter(|e| e.limited) {
            let joint = &mut self.joints[edge.joint];
            let cap = joint.cap(h);
            let by = edge.axis.dot(self.held[joint.b].w - self.held[joint.a].w);
            let all = joint.f[MOTOR] + joint.f[LIMIT];
            let let_go = if cap > 0.0 { Axis::Motor } else { Axis::Free };
            let passes = |room: f64, goes: f64| goes * h > room.max(0.0) + PAST;
            let to = match joint.axis {
                Axis::Least if all < joint.motor_share(all, h) - PAST => let_go,
                Axis::Most if all > joint.motor_share(all, h) + PAST => let_go,
                Axis::Least | Axis::Most => continue,
                _ if passes(edge.least, -by) => Axis::Least,
                _ if passes(edge.most, by) => Axis::Most,
                Axis::Motor if all.abs() > cap * (1.0 + PAST) => Axis::Free,
                Axis::Free if cap > 0.0 && (if all > 0.0 { by > joint.f[SPEED] + PAST } else { by < joint.f[SPEED] - PAST }) => Axis::Motor,
                as_it_is => as_it_is,
            };
            if to == joint.axis {
                continue;
            }
            joint.axis = to;
            anew = true;
            if to != Axis::Free {
                continue;
            }
            let kept = if cap > 0.0 { cap * all.signum() } else { 0.0 };
            joint.f[MOTOR] = kept;
            joint.f[LIMIT] = 0.0;
            let back = edge.axis * (kept - all);
            let (a, b) = pair(&mut self.held, joint.a, joint.b);
            a.pushed(DVec3::ZERO, DVec3::ZERO, -back);
            b.pushed(DVec3::ZERO, DVec3::ZERO, back);
        }
        anew
    }
}

struct Row {
    to: f64,
    low: f64,
    high: f64,
    give: f64,
}

impl Row {
    fn to(to: f64) -> Self {
        Self { to, low: -NO_END, high: NO_END, give: 0.0 }
    }

    fn within(self, low: f64, high: f64) -> Self {
        Self { low, high, ..self }
    }
}

fn pushes(a: &mut Held, b: &mut Held, way: DVec3, arms: [DVec3; 2], row: Row, held: &mut f64) {
    let (ta, tb) = (arms[0].cross(way), arms[1].cross(way));
    let ease = way.dot((a.inverse_mass + b.inverse_mass) * way)
        + ta.dot(a.inverse_inertia * ta)
        + tb.dot(b.inverse_inertia * tb);
    if ease <= 0.0 {
        return;
    }
    let apart = way.dot(b.speed_at(arms[1]) - a.speed_at(arms[0]));
    let now = (*held - (apart - row.to + row.give * *held) / (ease + row.give)).clamp(row.low, row.high);
    let push = way * (now - *held);
    *held = now;
    a.pushed(arms[0], -push, DVec3::ZERO);
    b.pushed(arms[1], push, DVec3::ZERO);
}

fn turns(a: &mut Held, b: &mut Held, way: DVec3, row: Row, held: &mut f64) {
    let ease = way.dot((a.inverse_inertia + b.inverse_inertia) * way);
    if ease <= 0.0 {
        return;
    }
    let now = (*held - (way.dot(b.w - a.w) - row.to) / ease).clamp(row.low, row.high);
    let push = way * (now - *held);
    *held = now;
    a.pushed(DVec3::ZERO, DVec3::ZERO, -push);
    b.pushed(DVec3::ZERO, DVec3::ZERO, push);
}

struct Laid {
    ra: DVec3,
    rb: DVec3,
    apart: DVec3,
    axis: DVec3,
    axle: DVec3,
}

fn laid(joint: &Joint, a: &Held, b: &Held) -> Laid {
    let (ra, rb) = (a.q * joint.at(ARM), b.q * joint.at(ARM + 3));
    let (k, side) = (joint.at(AXIS), joint.at(SIDE));
    let steer = joint.f[STEER];
    Laid {
        ra,
        rb,
        apart: (b.x - a.x) + (rb - ra),
        axis: a.q * k,
        axle: a.q * (side * steer.cos() + k.cross(side) * steer.sin()),
    }
}

fn warm_loose(joint: &mut Joint, held: &mut [Held], h: f64) {
    let (a, b) = pair(held, joint.a, joint.b);
    let l = laid(joint, a, b);
    if joint.kind == ROPE || joint.kind == SPRING {
        let push = l.apart.normalize_or_zero() * joint.f[ALONG];
        a.pushed(l.ra, -push, DVec3::ZERO);
        b.pushed(l.rb, push, DVec3::ZERO);
        return;
    }
    let cap = joint.f[FORCE] * h;
    joint.f[MOTOR] = joint.f[MOTOR].clamp(-cap, cap);
    let (u, w) = across(l.axis);
    let mut along = joint.f[ALONG] + joint.f[LIMIT];
    let mut turning = joint.at(TURN);
    if joint.kind == WHEEL {
        turning -= l.axle * turning.dot(l.axle);
        joint.set(TURN, turning);
        turning += l.axle * joint.f[MOTOR];
    } else {
        along += joint.f[MOTOR];
    }
    let push = u * joint.f[PUSH] + w * joint.f[PUSH + 1] + l.axis * along;
    a.pushed(l.ra + l.apart, -push, -turning);
    b.pushed(l.rb, push, turning);
}

fn solve_loose(joint: &mut Joint, held: &mut [Held], h: f64, draws: bool) {
    let (a, b) = pair(held, joint.a, joint.b);
    let l = laid(joint, a, b);
    let rate = if draws { DRAWN / h } else { 0.0 };
    let (min, max) = (joint.f[MIN], joint.f[MAX]);
    let (stiffness, damping) = (joint.f[STIFFNESS], joint.f[DAMPING]);
    let spring = |off: f64| {
        let give = 1.0 / (h * (damping + h * stiffness));
        Row { give, ..Row::to(-off * h * stiffness * give) }
    };
    let least = |room: f64| Row::to(if room > 0.0 { -room / h } else { -rate * room }).within(0.0, NO_END);
    let most = |room: f64| Row::to(if room > 0.0 { room / h } else { rate * room }).within(-NO_END, 0.0);
    if joint.kind == ROPE || joint.kind == SPRING {
        let long = l.apart.length();
        if long < 1e-9 {
            return;
        }
        let row = if joint.kind == ROPE {
            if min - long > long - max { least(long - min) } else { most(max - long) }
        } else if stiffness > 0.0 || damping > 0.0 {
            spring(if long > max { long - max } else { (long - min).min(0.0) })
        } else {
            return;
        };
        pushes(a, b, l.apart / long, [l.ra, l.rb], row, &mut joint.f[ALONG]);
        joint.bears(joint.f[ALONG].abs() / h);
        return;
    }
    let arms = [l.ra + l.apart, l.rb];
    let (u, w) = across(l.axis);
    pushes(a, b, u, arms, Row::to(-rate * l.apart.dot(u)), &mut joint.f[PUSH]);
    pushes(a, b, w, arms, Row::to(-rate * l.apart.dot(w)), &mut joint.f[PUSH + 1]);
    let along = l.apart.dot(l.axis);
    let cap = joint.f[FORCE] * h;
    if joint.kind == WHEEL {
        if stiffness > 0.0 {
            let row = spring(along);
            pushes(a, b, l.axis, arms, row, &mut joint.f[ALONG]);
        }
        let leans = l.axle.cross(b.q * joint.at(AXIS + 3));
        let (u, w) = across(l.axle);
        let turning = joint.at(TURN);
        let (mut on_u, mut on_w) = (turning.dot(u), turning.dot(w));
        turns(a, b, u, Row::to(-rate * leans.dot(u)), &mut on_u);
        turns(a, b, w, Row::to(-rate * leans.dot(w)), &mut on_w);
        joint.set(TURN, u * on_u + w * on_w);
        if cap > 0.0 {
            turns(a, b, l.axle, Row::to(joint.f[SPEED]).within(-cap, cap), &mut joint.f[MOTOR]);
        }
    } else {
        let frame = DQuat::from_xyzw(joint.f[FRAME], joint.f[FRAME + 1], joint.f[FRAME + 2], joint.f[FRAME + 3]);
        let off = turn_from(a.q * frame, b.q);
        for (k, way) in DVec3::AXES.into_iter().enumerate() {
            turns(a, b, way, Row::to(-rate * off[k]), &mut joint.f[TURN + k]);
        }
        if cap > 0.0 {
            pushes(a, b, l.axis, arms, Row::to(joint.f[SPEED]).within(-cap, cap), &mut joint.f[MOTOR]);
        }
    }
    if min < max {
        let row = if along - min < max - along { least(along - min) } else { most(max - along) };
        pushes(a, b, l.axis, arms, row, &mut joint.f[LIMIT]);
    }
    let along = joint.f[ALONG] + joint.f[LIMIT];
    joint.bears(DVec3::new(joint.f[PUSH], joint.f[PUSH + 1], along).length() / h);
}
