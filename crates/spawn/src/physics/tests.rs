use super::{
    Solver,
    joints::{BALL, FIXED, HINGE, ROPE, SLIDER, SPRING, WHEEL},
    layout::{self, BODY, DYNAMIC, FLAT, HEAD, JOINT, KINEMATIC, MANIFOLD, POINT, STATIC, UPRIGHT},
    solver::Refused,
};
use bevy::math::{DQuat, DVec3};

const DT: f64 = 1.0 / 60.0;
const G: f64 = 9.8;
const SINK: f64 = 0.002;

#[derive(Clone, Copy)]
enum Form {
    Box(DVec3),
    Ball(f64),
}

#[derive(Clone)]
struct Touch {
    under: usize,
    over: usize,
    top: f64,
    form: Form,
    push: [f64; 4],
    rub: DVec3,
    twist: f64,
}

struct Stage {
    bodies: Vec<[f64; BODY]>,
    joints: Vec<[f64; JOINT]>,
    touches: Vec<Touch>,
    gravity: DVec3,
    solver: Solver,
}

fn three(r: &[f64], at: usize) -> DVec3 {
    DVec3::new(r[at], r[at + 1], r[at + 2])
}

fn lay(r: &mut [f64], at: usize, v: DVec3) {
    r[at..at + 3].copy_from_slice(&v.to_array());
}

impl Stage {
    fn new() -> Self {
        Self { bodies: Vec::new(), joints: Vec::new(), touches: Vec::new(), gravity: DVec3::NEG_Y * G, solver: Solver::default() }
    }

    fn body(&mut self, kind: u8, x: DVec3, mass: f64, half: DVec3) -> usize {
        use layout::body as at;
        let mut b = [0.0; BODY];
        lay(&mut b, at::X, x);
        b[at::Q + 3] = 1.0;
        b[at::KIND] = kind.into();
        b[at::FRICTION] = 0.5;
        if kind == DYNAMIC {
            let d = half * 2.0;
            b[at::INVERSE_MASS] = 1.0 / mass;
            b[at::INVERSE_INERTIA] = 12.0 / (mass * (d.y * d.y + d.z * d.z));
            b[at::INVERSE_INERTIA + 3] = 12.0 / (mass * (d.x * d.x + d.z * d.z));
            b[at::INVERSE_INERTIA + 5] = 12.0 / (mass * (d.x * d.x + d.y * d.y));
        }
        self.bodies.push(b);
        self.bodies.len() - 1
    }

    fn crate_at(&mut self, x: DVec3, mass: f64) -> usize {
        self.body(DYNAMIC, x, mass, DVec3::splat(0.5))
    }

    fn lies(&mut self, under: usize, over: usize, top: f64, form: Form) {
        self.touches.push(Touch { under, over, top, form, push: [0.0; 4], rub: DVec3::ZERO, twist: 0.0 });
    }

    fn joint(&mut self, kind: u8, a: usize, b: usize, at: DVec3, axis: DVec3) -> &mut [f64] {
        let mut j = [0.0; JOINT];
        j[layout::joint::A] = a as f64;
        j[layout::joint::B] = b as f64;
        j[layout::joint::KIND] = kind.into();
        let side = if axis.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let n = layout::joint::NUMBERS;
        lay(&mut j, n, at - self.x(a));
        lay(&mut j, n + 3, at - self.x(b));
        lay(&mut j, n + 6, axis);
        lay(&mut j, n + 9, axis);
        lay(&mut j, n + 12, side);
        lay(&mut j, n + 15, side);
        j[n + 21] = 1.0;
        self.joints.push(j);
        let last = self.joints.len() - 1;
        &mut self.joints[last][n..n + 40]
    }

    fn number(&self, joint: usize, k: usize) -> f64 {
        self.joints[joint][layout::joint::NUMBERS + k]
    }

    fn x(&self, i: usize) -> DVec3 {
        three(&self.bodies[i], layout::body::X)
    }

    fn v(&self, i: usize) -> DVec3 {
        three(&self.bodies[i], layout::body::V)
    }

    fn w(&self, i: usize) -> DVec3 {
        three(&self.bodies[i], layout::body::W)
    }

    fn q(&self, i: usize) -> DQuat {
        let q = layout::body::Q;
        DQuat::from_slice(&self.bodies[i][q..q + 4])
    }

    fn set(&mut self, i: usize, at: usize, v: DVec3) {
        lay(&mut self.bodies[i], at, v);
    }

    fn anchors_apart(&self, joint: usize) -> f64 {
        let j = &self.joints[joint];
        let (a, b, n) = (j[0] as usize, j[1] as usize, layout::joint::NUMBERS);
        (self.x(a) + self.q(a) * three(j, n) - self.x(b) - self.q(b) * three(j, n + 3)).length()
    }

    fn points(&self, touch: &Touch) -> (DVec3, Vec<(usize, DVec3, f64)>) {
        let (xa, qa, xb, qb) = (self.x(touch.under), self.q(touch.under), self.x(touch.over), self.q(touch.over));
        let up = qa * DVec3::Y;
        let near = 0.02 + (self.v(touch.over) - self.v(touch.under)).length() * DT;
        let height = |p: DVec3| (p - xa).dot(up) - touch.top;
        let laid = |k: usize, p: DVec3| (k, p - up * (height(p) * 0.5), height(p));
        let all: Vec<_> = match touch.form {
            Form::Ball(r) => vec![laid(0, xb - up * r)],
            Form::Box(h) => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .into_iter()
                .enumerate()
                .map(|(k, (sx, sz))| laid(k, xb + qb * DVec3::new(sx * h.x, -h.y, sz * h.z)))
                .collect(),
        };
        (up, all.into_iter().filter(|p| p.2 < near).collect())
    }

    fn step(&mut self) {
        use layout::{head, manifold as at, point};
        let laid: Vec<_> = self.touches.iter().map(|t| self.points(t)).collect();
        let shown: Vec<usize> = (0..laid.len()).filter(|&t| !laid[t].1.is_empty()).collect();
        let mut room = vec![0.0; layout::room(self.bodies.len(), shown.len(), self.joints.len())];
        room[head::VERSION] = layout::VERSION;
        room[head::BODIES] = self.bodies.len() as f64;
        room[head::MANIFOLDS] = shown.len() as f64;
        room[head::JOINTS] = self.joints.len() as f64;
        room[head::DT] = DT;
        room[head::PARTS] = 2.0;
        lay(&mut room, head::GRAVITY, self.gravity);
        room[head::BOUNCE] = 1.0;
        for (i, b) in self.bodies.iter().enumerate() {
            room[HEAD + i * BODY..][..BODY].copy_from_slice(b);
        }
        let manifolds = HEAD + self.bodies.len() * BODY;
        for (m, &t) in shown.iter().enumerate() {
            let (touch, (up, points)) = (&self.touches[t], &laid[t]);
            let r = &mut room[manifolds + m * MANIFOLD..][..MANIFOLD];
            r[at::A] = touch.under as f64;
            r[at::B] = touch.over as f64;
            r[at::COUNT] = points.len() as f64;
            lay(r, at::NORMAL, *up);
            lay(r, at::RUB, touch.rub);
            r[at::TWIST] = touch.twist;
            for (k, (id, place, gap)) in points.iter().enumerate() {
                let p = at::POINTS + k * POINT;
                lay(r, p + point::AT, *place);
                r[p + point::GAP] = *gap;
                r[p + point::PUSH] = touch.push[*id];
            }
        }
        let joints = manifolds + shown.len() * MANIFOLD;
        for (j, r) in self.joints.iter().enumerate() {
            room[joints + j * JOINT..][..JOINT].copy_from_slice(r);
        }
        assert_eq!(self.solver.solve(&mut room), Ok(()));
        for (i, b) in self.bodies.iter_mut().enumerate() {
            let was = *b;
            b.copy_from_slice(&room[HEAD + i * BODY..][..BODY]);
            b[13..].copy_from_slice(&was[13..]);
        }
        for touch in &mut self.touches {
            touch.push = [0.0; 4];
            touch.rub = DVec3::ZERO;
            touch.twist = 0.0;
        }
        for (m, &t) in shown.iter().enumerate() {
            let r = &room[manifolds + m * MANIFOLD..][..MANIFOLD];
            let touch = &mut self.touches[t];
            touch.rub = three(r, at::RUB);
            touch.twist = r[at::TWIST];
            for (k, (id, ..)) in laid[t].1.iter().enumerate() {
                touch.push[*id] = r[at::POINTS + k * POINT + point::PUSH];
            }
        }
        for (j, r) in self.joints.iter_mut().enumerate() {
            r.copy_from_slice(&room[joints + j * JOINT..][..JOINT]);
        }
    }

    fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            self.step();
        }
    }
}

fn floor(stage: &mut Stage) -> usize {
    stage.body(STATIC, DVec3::ZERO, 0.0, DVec3::ONE)
}

const CRATE: Form = Form::Box(DVec3::splat(0.5));

#[track_caller]
fn near(is: f64, wants: f64, within: f64) {
    assert!((is - wants).abs() <= within, "{is} is not {wants} within {within}");
}

fn pile(from: DVec3, high: usize) -> Stage {
    let mut s = Stage::new();
    let mut under = s.body(STATIC, from, 0.0, DVec3::ONE);
    for k in 0..high {
        let over = s.crate_at(from + DVec3::Y * (k as f64 + 0.5), 10.0);
        s.lies(under, over, if k == 0 { 0.0 } else { 0.5 }, CRATE);
        under = over;
    }
    s
}

#[test]
fn a_crate_rests_within_two_millimeters_of_the_floor() {
    let mut s = pile(DVec3::ZERO, 1);
    s.run(300);
    assert!(s.x(1).y > 0.5 - SINK - 1e-3 && s.x(1).y <= 0.5 + 1e-3, "{}", s.x(1));
    assert!(s.v(1).length() < 1e-3 && s.w(1).length() < 1e-3);
}

#[test]
fn a_pile_of_ten_stands() {
    let mut s = pile(DVec3::ZERO, 10);
    s.run(600);
    let top = s.x(10);
    near(top.y, 9.5, 0.04);
    assert!(top.x.abs() < 0.02 && top.z.abs() < 0.02, "{top}");
    assert!(s.v(10).length() < 0.02, "{}", s.v(10));
}

#[test]
fn a_pile_far_from_the_middle_of_the_place_stands_as_well() {
    let from = DVec3::new(100_000.3, 5_000.7, -80_000.1);
    let mut s = pile(from, 5);
    s.run(300);
    let top = s.x(5) - from;
    near(top.y, 4.5, 0.05);
    assert!(top.x.abs() < 0.02 && top.z.abs() < 0.02, "{top}");
}

#[test]
fn a_ball_that_gives_all_back_leaves_as_fast_as_it_came() {
    let mut s = Stage::new();
    let ground = floor(&mut s);
    let ball = s.body(DYNAMIC, DVec3::Y, 1.0, DVec3::splat(0.5));
    s.bodies[ball][layout::body::RESTITUTION] = 1.0;
    s.bodies[ball][layout::body::ROUND] = 1.0;
    s.set(ball, layout::body::V, DVec3::NEG_Y * 5.0);
    s.gravity = DVec3::ZERO;
    s.lies(ground, ball, 0.0, Form::Ball(0.5));
    s.run(30);
    near(s.v(ball).y, 5.0, 0.05);
}

#[test]
fn a_crate_holds_on_a_slope_its_rub_can_bear_and_slides_on_a_steeper_one() {
    for (lean, goes) in [(0.3f64, 0.0), (0.6, G * (0.6f64.sin() - 0.5 * 0.6f64.cos()))] {
        let mut s = pile(DVec3::ZERO, 1);
        s.gravity = DVec3::new(lean.sin(), -lean.cos(), 0.0) * G;
        s.run(60);
        near(s.v(1).x, goes, 0.05 + goes * 0.05);
    }
}

#[test]
fn what_a_line_moves_carries_what_lies_on_it() {
    let mut s = pile(DVec3::ZERO, 1);
    s.bodies[0][layout::body::KIND] = KINEMATIC.into();
    s.set(0, layout::body::V, DVec3::X * 2.0);
    s.run(120);
    near(s.v(1).x, 2.0, 0.02);
    near(s.x(0).x, 4.0, 1e-6);
    near(s.w(1).length(), 0.0, 0.05);
}

#[test]
fn an_upright_foot_stops_the_side_of_a_crate() {
    let mut s = pile(DVec3::ZERO, 1);
    s.bodies[0][layout::body::KIND] = KINEMATIC.into();
    s.bodies[0][layout::body::LOCK] = UPRIGHT.into();
    s.run(120);
    near(s.x(1).y, 0.5, SINK + 1e-3);
}

#[test]
fn a_hand_bears_no_more_than_it_can() {
    let mut s = Stage::new();
    let hand = s.body(KINEMATIC, DVec3::ZERO, 0.0, DVec3::ONE);
    let load = s.crate_at(DVec3::Y * 0.5, 100.0);
    s.bodies[hand][layout::body::BEAR] = 100.0;
    s.lies(hand, load, 0.0, CRATE);
    s.run(6);
    near(s.v(load).y, -(G - 1.0) * 0.1, 0.05);
}

#[test]
fn a_belt_brings_what_lies_on_it_to_its_speed() {
    let mut s = pile(DVec3::ZERO, 1);
    s.set(0, layout::body::BELT, DVec3::X * 3.0);
    s.run(180);
    near(s.v(1).x, 3.0, 0.02);
    near(s.x(0).x, 0.0, 0.0);
}

#[test]
fn a_ball_that_rolls_with_loss_comes_to_a_stop() {
    let mut s = Stage::new();
    let ground = floor(&mut s);
    let ball = s.body(DYNAMIC, DVec3::Y * 0.5, 1.0, DVec3::splat(0.5));
    s.bodies[ball][layout::body::ROUND] = 1.0;
    s.bodies[ball][layout::body::ROLL] = 0.1;
    s.set(ball, layout::body::V, DVec3::X * 2.0);
    s.set(ball, layout::body::W, DVec3::NEG_Z * 4.0);
    s.lies(ground, ball, 0.0, Form::Ball(0.5));
    s.run(30);
    let going = s.v(ball).x;
    assert!(going > 0.5 && going < 1.99, "{going}");
    s.run(600);
    near(s.v(ball).length(), 0.0, 0.01);
}

#[test]
fn a_flat_body_stays_in_its_plane() {
    let mut s = Stage::new();
    let flat = s.crate_at(DVec3::Z * 2.0, 1.0);
    s.bodies[flat][layout::body::LOCK] = FLAT.into();
    s.set(flat, layout::body::V, DVec3::new(1.0, 0.0, 5.0));
    s.set(flat, layout::body::W, DVec3::new(3.0, 3.0, 1.0));
    s.run(60);
    near(s.x(flat).z, 2.0, 0.0);
    near(s.x(flat).x, 1.0, 1e-3);
    near(s.w(flat).z, 1.0, 1e-3);
    near(s.w(flat).x + s.w(flat).y, 0.0, 0.0);
}

fn hung(kind: u8, arm: DVec3, axis: DVec3) -> Stage {
    let mut s = Stage::new();
    let post = floor(&mut s);
    let bar = s.crate_at(arm, 10.0);
    s.joint(kind, post, bar, DVec3::ZERO, axis);
    s
}

#[test]
fn a_hinge_with_a_motor_turns_at_its_speed_and_stops_at_its_end() {
    let mut s = hung(HINGE, DVec3::ZERO, DVec3::Z);
    s.gravity = DVec3::ZERO;
    let n = layout::joint::NUMBERS;
    s.joints[0][n + 24] = 2.0;
    s.joints[0][n + 25] = 100.0;
    s.run(30);
    near(s.w(1).z, 2.0, 0.01);
    s.joints[0][n + 22] = -1.5;
    s.joints[0][n + 23] = 1.5;
    s.run(120);
    let angle = 2.0 * s.q(1).z.atan2(s.q(1).w);
    near(angle, 1.5, 0.01);
    near(s.w(1).z, 0.0, 0.01);
}

#[test]
fn a_weak_motor_lifts_nothing_it_cannot_and_a_strong_one_holds() {
    for (force, holds) in [(20.0, false), (200.0, true)] {
        let mut s = hung(HINGE, DVec3::X, DVec3::Z);
        s.joints[0][layout::joint::NUMBERS + 25] = force;
        s.run(30);
        assert_eq!(s.x(1).y > -0.01, holds, "{}", s.x(1));
    }
}

#[test]
fn a_pendulum_keeps_its_arm_and_gains_nothing() {
    let mut s = hung(BALL, DVec3::X * 2.0, DVec3::Y);
    let most = G * 10.0 * 0.02;
    for _ in 0..600 {
        s.step();
        assert!(s.anchors_apart(0) < 3e-3, "{}", s.anchors_apart(0));
        let turns = s.w(1).length_squared() / s.bodies[1][layout::body::INVERSE_INERTIA] * 0.5;
        let energy = 5.0 * s.v(1).length_squared() + turns + 10.0 * G * s.x(1).y;
        assert!(energy < most, "{energy}");
    }
}

#[test]
fn a_chain_of_twenty_bears_two_hundred_times_a_link() {
    let mut s = Stage::new();
    let mut from = floor(&mut s);
    for k in 0..20 {
        let link = s.body(DYNAMIC, DVec3::NEG_Y * (0.25 + 0.5 * k as f64), 1.0, DVec3::new(0.05, 0.25, 0.05));
        s.joint(BALL, from, link, DVec3::NEG_Y * (0.5 * k as f64), DVec3::Y);
        from = link;
    }
    let load = s.crate_at(DVec3::NEG_Y * 10.5, 200.0);
    s.joint(BALL, from, load, DVec3::NEG_Y * 10.0, DVec3::Y);
    s.set(load, layout::body::V, DVec3::X * 2.0);
    for _ in 0..600 {
        s.step();
    }
    let worst = (0..21).map(|j| s.anchors_apart(j)).fold(0.0, f64::max);
    assert!(worst < 5e-3, "{worst}");
    assert!((s.x(load).length() - 10.5).abs() < 0.05, "{}", s.x(load));
}

#[test]
fn a_beam_fixed_to_a_wall_holds_and_says_what_it_bears() {
    let mut s = Stage::new();
    let mut from = floor(&mut s);
    for k in 0..5 {
        let part = s.crate_at(DVec3::X * (k as f64 + 0.5), 10.0);
        s.joint(FIXED, from, part, DVec3::X * k as f64, DVec3::Y);
        from = part;
    }
    s.run(300);
    near(s.x(5).y, 0.0, 0.01);
    near(s.number(0, 39), 50.0 * G, 25.0);
    near(s.number(4, 39), 10.0 * G, 5.0);
}

#[test]
fn a_ring_of_joints_stays_closed() {
    let mut s = Stage::new();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0), DVec3::Y];
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        s.crate_at((a + b) * 0.5, 1.0);
    }
    for k in 0..4 {
        s.joint(HINGE, k, (k + 1) % 4, corners[(k + 1) % 4], DVec3::Z);
    }
    s.gravity = DVec3::ZERO;
    s.set(0, layout::body::V, DVec3::X);
    s.run(300);
    for j in 0..4 {
        assert!(s.anchors_apart(j) < 0.01, "{j}: {}", s.anchors_apart(j));
    }
    let momentum: DVec3 = (0..4).map(|i| s.v(i)).sum();
    near((momentum - DVec3::X).length(), 0.0, 1e-3);
}

#[test]
fn a_door_on_two_balls_turns_about_both() {
    let mut s = Stage::new();
    let frame = s.crate_at(DVec3::ZERO, 1000.0);
    let door = s.crate_at(DVec3::X, 1.0);
    s.joint(BALL, frame, door, DVec3::new(0.5, 0.5, 0.0), DVec3::Y);
    s.joint(BALL, frame, door, DVec3::new(0.5, -0.5, 0.0), DVec3::Y);
    s.gravity = DVec3::ZERO;
    s.set(door, layout::body::W, DVec3::Y * 2.0);
    s.set(door, layout::body::V, DVec3::NEG_Z);
    s.run(120);
    assert!(s.anchors_apart(0) < 2e-3 && s.anchors_apart(1) < 2e-3);
    near(s.w(door).y, 2.0, 0.05);
}

#[test]
fn a_rope_stops_a_fall_at_its_length() {
    let mut s = hung(ROPE, DVec3::ZERO, DVec3::Y);
    s.joints[0][layout::joint::NUMBERS + 23] = 2.0;
    s.run(300);
    near(s.x(1).y, -2.0, 0.02);
    near(s.number(0, 39), 10.0 * G, 2.0);
}

#[test]
fn a_spring_carries_its_load_where_the_two_are_even() {
    let mut s = hung(SPRING, DVec3::NEG_Y, DVec3::Y);
    let n = layout::joint::NUMBERS;
    lay(&mut s.joints[0], n + 3, DVec3::ZERO);
    for (k, to) in [(22, 1.0), (23, 1.0), (26, 1000.0), (27, 100.0)] {
        s.joints[0][n + k] = to;
    }
    s.run(600);
    near(s.x(1).y, -1.0 - 10.0 * G / 1000.0, 0.002);
}

#[test]
fn a_slider_goes_along_its_way_at_its_speed_and_no_farther_than_its_end() {
    let mut s = hung(SLIDER, DVec3::ZERO, DVec3::X);
    let n = layout::joint::NUMBERS;
    for (k, to) in [(22, 0.0), (23, 1.0), (24, 1.0), (25, 500.0)] {
        s.joints[0][n + k] = to;
    }
    s.run(30);
    near(s.v(1).x, 1.0, 0.02);
    s.run(120);
    near(s.x(1).x, 1.0, 0.01);
    near(s.x(1).y, 0.0, 0.01);
    near(s.w(1).length(), 0.0, 0.01);
}

#[test]
fn a_car_on_four_wheels_stands_on_its_springs_and_drives() {
    let mut s = Stage::new();
    let ground = floor(&mut s);
    let car = s.body(DYNAMIC, DVec3::Y, 1000.0, DVec3::new(1.0, 0.3, 2.0));
    let n = layout::joint::NUMBERS;
    for (x, z) in [(-1.0, -1.5), (1.0, -1.5), (1.0, 1.5), (-1.0, 1.5)] {
        let at = DVec3::new(x, 0.4, z);
        let wheel = s.body(DYNAMIC, at, 20.0, DVec3::splat(0.3));
        s.bodies[wheel][layout::body::ROUND] = 1.0;
        s.bodies[wheel][layout::body::FRICTION] = 1.0;
        s.lies(ground, wheel, 0.0, Form::Ball(0.4));
        s.joint(WHEEL, car, wheel, at, DVec3::Y);
        let j = s.joints.len() - 1;
        lay(&mut s.joints[j], n + 12, DVec3::X);
        lay(&mut s.joints[j], n + 9, DVec3::X);
        for (k, to) in [(22, -0.2), (23, 0.2), (24, 10.0), (25, 200.0), (26, 30_000.0), (27, 3_000.0)] {
            s.joints[j][n + k] = to;
        }
    }
    s.bodies[ground][layout::body::FRICTION] = 1.0;
    s.run(300);
    let went = s.v(car);
    near(went.z.abs(), 4.0, 0.3);
    near(went.x, 0.0, 0.1);
    assert!(s.x(car).y > 0.8 && s.x(car).y < 1.0, "{}", s.x(car));
    assert!((s.q(car) * DVec3::Y).y > 0.99);
}

#[test]
fn a_ball_that_rolls_fast_does_not_sink_into_the_floor() {
    let mut s = Stage::new();
    let ground = floor(&mut s);
    let ball = s.body(DYNAMIC, DVec3::Y * 0.5, 1.0, DVec3::splat(0.5));
    s.set(ball, layout::body::V, DVec3::X * 10.0);
    s.set(ball, layout::body::W, DVec3::NEG_Z * 20.0);
    s.lies(ground, ball, 0.0, Form::Ball(0.5));
    s.run(120);
    near(s.x(ball).y, 0.5, 1e-3);
    near(s.v(ball).x, 10.0, 0.05);
}

#[test]
fn a_speed_of_its_own_is_kept() {
    let mut s = Stage::new();
    let shot = s.crate_at(DVec3::ZERO, 1.0);
    s.gravity = DVec3::ZERO;
    s.set(shot, layout::body::V, DVec3::X * 5000.0);
    s.run(10);
    near(s.v(shot).x, 5000.0, 0.01);
}

#[test]
fn the_same_step_twice_is_the_same_to_the_bit() {
    let played = || {
        let mut s = pile(DVec3::new(3.0, 0.0, 1.0), 8);
        let hung = s.crate_at(DVec3::new(5.0, 8.0, 1.0), 3.0);
        s.joint(HINGE, 8, hung, DVec3::new(4.0, 8.0, 1.0), DVec3::Z);
        s.run(240);
        s.bodies.iter().flatten().map(|n| n.to_bits()).collect::<Vec<_>>()
    };
    assert_eq!(played(), played());
}

#[test]
fn a_room_that_is_not_one_is_refused() {
    let mut solver = Solver::default();
    assert_eq!(solver.solve(&mut [0.0; HEAD]), Err(Refused::Version));
    let mut room = [0.0; HEAD];
    room[layout::head::VERSION] = layout::VERSION;
    room[layout::head::BODIES] = 1.0;
    assert_eq!(solver.solve(&mut room), Err(Refused::Short));
}
