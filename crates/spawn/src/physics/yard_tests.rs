use avian3d::parry::shape::SharedShape;
use bevy::math::{DQuat, DVec3, Vec3};

use super::{
    asks::Filter,
    joints::{BALL, HINGE},
    walk::{CEILING, GROUNDED, WALL_LEFT, WALL_RIGHT},
    yard::{BROKE, Body, COLLIDED, ENTERED, Kind, Tie, WENT_OUT, Yard},
};

const DT: f64 = 1.0 / 60.0;

fn yard() -> Yard {
    Yard::new(DVec3::NEG_Y * 9.81)
}

fn put(yard: &mut Yard, kind: Kind, x: DVec3, shape: SharedShape) -> u32 {
    let body = yard.add_body(Body { kind, x, ..Body::default() });
    yard.add_part(body, shape, DVec3::ZERO, DQuat::IDENTITY);
    yard.weigh(body, None, 1000.0, None);
    body
}

fn cube(yard: &mut Yard, x: DVec3) -> u32 {
    put(yard, Kind::Dynamic, x, SharedShape::cuboid(0.5, 0.5, 0.5))
}

fn ground(yard: &mut Yard) -> u32 {
    put(yard, Kind::Static, DVec3::NEG_Y, SharedShape::cuboid(100.0, 1.0, 100.0))
}

fn run(yard: &mut Yard, steps: usize) {
    for _ in 0..steps {
        yard.step(DT, 2);
    }
}

fn person(yard: &mut Yard, x: DVec3) -> u32 {
    let body = yard.add_body(Body { kind: Kind::Walker, x, ..Body::default() });
    yard.add_part(body, SharedShape::capsule_y(0.6, 0.35), DVec3::Y * 0.95, DQuat::IDENTITY);
    yard.weigh(body, Some(70.0), 1000.0, None);
    body
}

fn wish(yard: &mut Yard, body: u32, v: DVec3) {
    yard.set_speed(body, v, DVec3::ZERO);
}

fn flags(yard: &Yard, body: u32) -> u32 {
    yard.walkers[body as usize].as_ref().unwrap().flags
}

#[track_caller]
fn near(is: f64, wants: f64, within: f64) {
    assert!((is - wants).abs() <= within, "{is} is not {wants} within {within}");
}

fn tie(yard: &mut Yard, kind: u8, a: u32, b: u32, at: DVec3, axis: DVec3) -> u32 {
    let mut f = [0.0; 40];
    let side = axis.any_orthonormal_vector();
    let (qa, qb) = (yard.bodies[a as usize].q.conjugate(), yard.bodies[b as usize].q.conjugate());
    let arms = [qa * (at - yard.bodies[a as usize].feet()), qb * (at - yard.bodies[b as usize].feet())];
    f[6..9].copy_from_slice(&(qa * axis).to_array());
    f[9..12].copy_from_slice(&(qb * axis).to_array());
    f[12..15].copy_from_slice(&(qa * side).to_array());
    f[15..18].copy_from_slice(&(qb * side).to_array());
    f[18..22].copy_from_slice(&(qa * qb.conjugate()).to_array());
    let breaks = [f64::INFINITY; 2];
    yard.add_tie(Tie { live: true, bodies: [a, b], kind, on: 0.0, f, arms, contacts: false, goal: None, goal_along: None, strength: 0.0, twist: None, breaks, bore: [0.0; 2] })
}

#[test]
fn a_tower_stands_tells_of_its_landing_once_and_goes_to_sleep() {
    let mut y = yard();
    ground(&mut y);
    let tower: Vec<u32> = (0..6).map(|k| cube(&mut y, DVec3::Y * (0.5 + 1.01 * f64::from(k)))).collect();
    let mut told = 0;
    for _ in 0..240 {
        y.events.clear();
        run(&mut y, 1);
        told += y.events.iter().filter(|e| e[0] == COLLIDED).count();
    }
    assert_eq!(told, 6);
    near(y.bodies[tower[5] as usize].x.y, 5.5, 0.03);
    assert!(tower.iter().all(|&b| !y.bodies[b as usize].awake));
    y.push(tower[0], DVec3::X * 100.0, None, DVec3::ZERO);
    assert!(tower.iter().all(|&b| y.bodies[b as usize].awake));
}

#[test]
fn sleepers_wake_when_what_they_lie_on_goes() {
    let mut y = yard();
    let floor = ground(&mut y);
    let one = cube(&mut y, DVec3::Y * 0.5);
    run(&mut y, 120);
    assert!(!y.bodies[one as usize].awake);
    y.drop_body(floor);
    run(&mut y, 30);
    assert!(y.bodies[one as usize].x.y < 0.0);
}

#[test]
fn a_fast_ball_does_not_pass_a_thin_wall() {
    let mut y = yard();
    put(&mut y, Kind::Static, DVec3::ZERO, SharedShape::cuboid(0.02, 5.0, 5.0));
    let ball = put(&mut y, Kind::Dynamic, DVec3::NEG_X * 5.0, SharedShape::ball(0.05));
    y.bodies[ball as usize].falls = 0.0;
    y.set_speed(ball, DVec3::X * 300.0, DVec3::ZERO);
    run(&mut y, 30);
    assert!(y.bodies[ball as usize].x.x < 0.0, "{}", y.bodies[ball as usize].x);
}

#[test]
fn every_shape_comes_to_rest_on_a_field_and_on_a_mesh() {
    use avian3d::parry::{shape::HeightField, utils::Array2};
    let field = HeightField::new(Array2::new(9, 9, vec![0.0; 81]), Vec3::new(40.0, 1.0, 40.0));
    let (points, triangles) = field.to_trimesh();
    let meshes = [SharedShape::new(field), SharedShape::trimesh(points, triangles).unwrap()];
    for floor in meshes {
        let mut y = yard();
        put(&mut y, Kind::Static, DVec3::ZERO, floor);
        let hull: Vec<Vec3> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().flat_map(|&(x, z)| [Vec3::new(x, 0.4, z) * 0.5, Vec3::new(x, -0.4, z) * 0.5]).collect();
        let shapes = [
            (SharedShape::cuboid(0.5, 0.5, 0.5), 0.5),
            (SharedShape::ball(0.4), 0.4),
            (SharedShape::cylinder(0.5, 0.3), 0.5),
            (SharedShape::convex_hull(&hull).unwrap(), 0.2),
        ];
        let laid: Vec<(u32, f64)> = shapes.into_iter().enumerate().map(|(k, (shape, high))| (put(&mut y, Kind::Dynamic, DVec3::new(k as f64 * 3.0 - 5.0, 1.0, 0.3), shape), high)).collect();
        run(&mut y, 240);
        for (body, high) in laid {
            near(y.bodies[body as usize].x.y, high, 0.02);
        }
    }
}

#[test]
fn a_trigger_tells_who_comes_and_who_goes() {
    let mut y = yard();
    let zone = y.add_body(Body::default());
    let part = y.add_part(zone, SharedShape::cuboid(1.0, 1.0, 1.0), DVec3::ZERO, DQuat::IDENTITY);
    y.parts[part as usize].sensor = true;
    let who = person(&mut y, DVec3::new(-3.0, -0.5, 0.0));
    wish(&mut y, who, DVec3::X * 3.0);
    let mut told = Vec::new();
    for _ in 0..150 {
        y.events.clear();
        run(&mut y, 1);
        told.extend(y.events.iter().map(|e| (e[0], e[1])));
    }
    assert_eq!(told, [(ENTERED, f64::from(part)), (WENT_OUT, f64::from(part))]);
}

#[test]
fn a_person_walks_climbs_steps_and_is_stopped_by_a_wall() {
    let mut y = yard();
    ground(&mut y);
    put(&mut y, Kind::Static, DVec3::new(3.0, 0.0, 0.0), SharedShape::cuboid(1.0, 0.25, 5.0));
    put(&mut y, Kind::Static, DVec3::new(8.0, 0.0, 0.0), SharedShape::cuboid(0.5, 5.0, 5.0));
    let who = person(&mut y, DVec3::new(0.0, 0.05, 0.0));
    let mut top = 0.0f64;
    for _ in 0..240 {
        let grounded = flags(&y, who) & GROUNDED != 0;
        wish(&mut y, who, DVec3::new(4.0, if grounded { 0.0 } else { -3.0 }, 0.0));
        run(&mut y, 1);
        top = top.max(y.bodies[who as usize].feet().y);
    }
    let feet = y.bodies[who as usize].feet();
    near(top, 0.27, 0.03);
    near(feet.x, 7.5 - 0.35, 0.04);
    near(feet.y, 0.02, 0.03);
    assert!(flags(&y, who) & GROUNDED != 0 && flags(&y, who) & WALL_RIGHT != 0 && flags(&y, who) & WALL_LEFT == 0, "{}", flags(&y, who));
}

#[test]
fn a_person_does_not_climb_a_steep_slope_and_walks_a_mild_one() {
    for (lean, climbs) in [(30.0f64, true), (60.0, false)] {
        let mut y = yard();
        ground(&mut y);
        let slope = put(&mut y, Kind::Static, DVec3::ZERO, SharedShape::cuboid(10.0, 0.5, 5.0));
        let turn = DQuat::from_rotation_z(lean.to_radians());
        y.place(slope, DVec3::new(4.0, 0.0, 0.0) + turn * DVec3::new(6.0, -0.5, 0.0), turn);
        let who = person(&mut y, DVec3::new(0.0, 0.05, 0.0));
        let mut fall = 0.0;
        for _ in 0..180 {
            fall = if flags(&y, who) & GROUNDED != 0 { 0.0 } else { fall - 9.81 * DT };
            let v = DVec3::new(3.0, fall, 0.0);
            wish(&mut y, who, v);
            run(&mut y, 1);
        }
        let high = y.bodies[who as usize].feet().y;
        assert_eq!(high > 1.0, climbs, "{lean}: {high}");
    }
}

#[test]
fn a_person_rides_a_lift_and_bumps_a_ceiling() {
    let mut y = yard();
    let lift = put(&mut y, Kind::Kinematic, DVec3::NEG_Y * 0.5, SharedShape::cuboid(2.0, 0.5, 2.0));
    put(&mut y, Kind::Static, DVec3::Y * 6.0, SharedShape::cuboid(5.0, 0.5, 5.0));
    let who = person(&mut y, DVec3::Y * 0.02);
    for k in 0..60 {
        let feet = DVec3::new(f64::from(k) * 0.02, f64::from(k) * 0.02 - 0.5, 0.0);
        y.send(lift, feet, DQuat::IDENTITY);
        run(&mut y, 1);
    }
    let feet = y.bodies[who as usize].feet();
    near(feet.x, 59.0 * 0.02, 0.1);
    near(feet.y, 59.0 * 0.02, 0.1);
    wish(&mut y, who, DVec3::Y * 10.0);
    run(&mut y, 60);
    assert!(flags(&y, who) & CEILING != 0);
    assert!(y.bodies[who as usize].feet().y + 1.9 < 5.5);
}

#[test]
fn a_person_pushes_a_crate_along() {
    let mut y = yard();
    ground(&mut y);
    let load = cube(&mut y, DVec3::new(1.5, 0.5, 0.0));
    y.weigh(load, Some(20.0), 0.0, None);
    let who = person(&mut y, DVec3::Y * 0.02);
    wish(&mut y, who, DVec3::X * 2.0);
    run(&mut y, 120);
    assert!(y.bodies[load as usize].x.x > 2.5, "{}", y.bodies[load as usize].x);
}

#[test]
fn a_row_of_links_hangs_and_a_weak_one_breaks() {
    let mut y = yard();
    let post = put(&mut y, Kind::Static, DVec3::Y * 10.0, SharedShape::ball(0.1));
    let mut from = post;
    let mut ties = Vec::new();
    for k in 0..5 {
        let link = put(&mut y, Kind::Dynamic, DVec3::new(0.5 + f64::from(k), 10.0, 0.0), SharedShape::cuboid(0.45, 0.1, 0.1));
        ties.push(tie(&mut y, if k % 2 == 0 { BALL } else { HINGE }, from, link, DVec3::new(f64::from(k), 10.0, 0.0), DVec3::Z));
        from = link;
    }
    run(&mut y, 60);
    for &tie in &ties {
        let tie = &y.ties[tie as usize];
        let ends = [0, 1].map(|k| y.bodies[tie.bodies[k] as usize].feet() + y.bodies[tie.bodies[k] as usize].q * tie.arms[k]);
        near(ends[0].distance(ends[1]), 0.0, 0.01);
    }
    y.ties[ties[0] as usize].breaks[0] = 1.0;
    y.events.clear();
    run(&mut y, 1);
    assert!(y.events.iter().any(|e| e[0] == BROKE));
    run(&mut y, 60);
    assert!(y.bodies[from as usize].x.y < 6.0);
}

#[test]
fn layers_that_pass_do_not_touch() {
    let mut y = yard();
    let floor = ground(&mut y);
    let one = cube(&mut y, DVec3::Y * 0.6);
    let part = y.bodies[one as usize].parts[0];
    y.parts[part as usize].layer = 3;
    y.layers[0] &= !(1 << 3);
    y.layers[3] &= !1;
    run(&mut y, 60);
    assert!(y.bodies[one as usize].x.y < -1.0);
    let _ = floor;
}

#[test]
fn rays_and_shapes_find_what_lies_there() {
    let mut y = yard();
    let floor = ground(&mut y);
    let one = cube(&mut y, DVec3::new(0.0, 0.5, 5.0));
    let all = Filter::default();
    let hit = y.ray(DVec3::new(0.0, 0.5, 0.0), DVec3::Z, 100.0, &all, None).unwrap();
    assert_eq!(y.parts[hit.part as usize].body, one);
    near(hit.distance, 4.5, 1e-4);
    assert!(hit.normal.distance(DVec3::NEG_Z) < 1e-4);
    let down = y.ray(DVec3::new(20.0, 3.0, 0.0), DVec3::NEG_Y, 100.0, &all, None).unwrap();
    assert_eq!(y.parts[down.part as usize].body, floor);
    let ball = SharedShape::ball(0.25);
    let hit = y.shape_ray(&ball, DQuat::IDENTITY, DVec3::new(0.6, 0.5, 0.0), DVec3::Z, 100.0, &all, None).unwrap();
    assert_eq!(y.parts[hit.part as usize].body, one);
    let moving = Filter { bodies: 2, ..all };
    assert!(y.ray(DVec3::new(20.0, 3.0, 0.0), DVec3::NEG_Y, 100.0, &moving, None).is_none());
    let mut found = Vec::new();
    y.overlaps(&SharedShape::ball(1.0), DQuat::IDENTITY, DVec3::new(0.0, 0.5, 4.0), &all, &mut found);
    assert_eq!(found.len(), 2);
    let part = y.bodies[one as usize].parts[0];
    y.skip([part].into_iter());
    assert!(y.ray(DVec3::new(0.0, 0.5, 0.0), DVec3::Z, 100.0, &all, None).is_none());
}

#[test]
fn a_kept_moment_plays_again_bit_for_bit() {
    let mut y = yard();
    ground(&mut y);
    let all: Vec<u32> = (0..12).map(|k| cube(&mut y, DVec3::new(f64::from(k % 3) * 0.9, 0.6 + f64::from(k / 3) * 1.1, 0.0))).collect();
    let post = put(&mut y, Kind::Static, DVec3::new(10.0, 5.0, 0.0), SharedShape::ball(0.1));
    let bob = put(&mut y, Kind::Dynamic, DVec3::new(11.0, 5.0, 0.0), SharedShape::ball(0.2));
    tie(&mut y, BALL, post, bob, DVec3::new(10.0, 5.0, 0.0), DVec3::Y);
    run(&mut y, 25);
    let mut kept = Vec::new();
    y.save(&[], &mut kept);
    let play = |y: &mut Yard| {
        let mut out = Vec::new();
        for _ in 0..90 {
            run(y, 1);
            for &body in all.iter().chain([&bob]) {
                let one = &y.bodies[body as usize];
                out.extend([one.x, one.v, one.w].iter().flat_map(|v| v.to_array()).chain(one.q.to_array()).map(f64::to_bits));
            }
        }
        out
    };
    let first = play(&mut y);
    assert!(y.restore(&kept, &[]));
    assert!(play(&mut y) == first);
    let mut again = Vec::new();
    assert!(y.restore(&kept, &[]));
    y.save(&[], &mut again);
    assert!(again == kept);
}

#[test]
fn strangers_pass_through_each_other_until_they_are_met() {
    let mut y = yard();
    ground(&mut y);
    let (low, high) = (cube(&mut y, DVec3::Y * 0.5), cube(&mut y, DVec3::Y * 1.5));
    run(&mut y, 30);
    near(y.bodies[high as usize].x.y, 1.5, 0.02);
    y.estrange(high, vec![low]);
    run(&mut y, 90);
    near(y.bodies[high as usize].x.y, 0.5, 0.02);
    near(y.bodies[low as usize].x.y, 0.5, 0.02);
    y.estrange(high, Vec::new());
    run(&mut y, 60);
    let apart = (y.bodies[high as usize].x - y.bodies[low as usize].x).abs().max_element();
    assert!(apart > 0.95, "{apart}");
}

#[test]
fn some_bodies_go_back_and_the_others_stay() {
    let mut y = yard();
    ground(&mut y);
    let (one, two) = (cube(&mut y, DVec3::Y * 3.0), cube(&mut y, DVec3::new(5.0, 3.0, 0.0)));
    let mut kept = Vec::new();
    y.save(&[], &mut kept);
    run(&mut y, 60);
    let stays = y.bodies[two as usize].x;
    assert!(y.restore(&kept, &[one]));
    near(y.bodies[one as usize].x.y, 3.0, 1e-12);
    assert!(y.bodies[two as usize].x == stays);
}
