use std::cell::RefCell;

use avian3d::parry::{
    math::Vector,
    shape::{HeightFieldFlags, SharedShape, TriMeshFlags},
    utils::Array2,
};
use bevy::math::{DQuat, DVec3};
use wasm_bindgen::prelude::wasm_bindgen;

use super::{
    asks::{Filter, Hit},
    yard::{Blend, Body, Kind, Tie, Yard},
};

#[derive(Default)]
struct Desk {
    numbers: Vec<f64>,
    bytes: Vec<u8>,
    yards: Vec<Option<Yard>>,
    shapes: Vec<Option<SharedShape>>,
    free: Vec<u32>,
    hits: Vec<Hit>,
    parts: Vec<u32>,
    filter: Filter,
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::new(Desk::default());
}

fn at<T>(work: impl FnOnce(&mut Desk) -> T) -> T {
    DESK.with_borrow_mut(work)
}

fn on<T: Default>(yard: u32, work: impl FnOnce(&mut Yard, &mut Vec<f64>) -> T) -> T {
    at(|desk| match desk.yards.get_mut(yard as usize) {
        Some(Some(yard)) => work(yard, &mut desk.numbers),
        _ => T::default(),
    })
}

fn three(n: &[f64], k: usize) -> DVec3 {
    DVec3::new(n[k], n[k + 1], n[k + 2])
}

fn four(n: &[f64], k: usize) -> DQuat {
    DQuat::from_xyzw(n[k], n[k + 1], n[k + 2], n[k + 3]).normalize()
}

fn kept(desk: &mut Desk, shape: SharedShape) -> u32 {
    let slot = desk.free.pop().unwrap_or(desk.shapes.len() as u32);
    if slot as usize == desk.shapes.len() {
        desk.shapes.push(Some(shape));
    } else {
        desk.shapes[slot as usize] = Some(shape);
    }
    slot + 1
}

fn points(n: &[f64], from: usize, count: usize) -> Vec<Vector> {
    (0..count).map(|k| three(n, from + k * 3).as_vec3()).collect()
}

#[wasm_bindgen]
pub fn yard_numbers(count: u32) -> u32 {
    at(|desk| {
        if desk.numbers.len() < count as usize {
            desk.numbers.resize((count as usize).next_power_of_two().max(256), 0.0);
        }
        desk.numbers.as_mut_ptr() as u32
    })
}

#[wasm_bindgen]
pub fn yard_bytes(count: u32) -> u32 {
    at(|desk| {
        desk.bytes.resize(count as usize, 0);
        desk.bytes.as_mut_ptr() as u32
    })
}

#[wasm_bindgen]
pub fn yard_new(x: f64, y: f64, z: f64) -> u32 {
    at(|desk| {
        let yard = Yard::new(DVec3::new(x, y, z));
        if let Some(slot) = desk.yards.iter().position(Option::is_none) {
            desk.yards[slot] = Some(yard);
            slot as u32
        } else {
            desk.yards.push(Some(yard));
            desk.yards.len() as u32 - 1
        }
    })
}

#[wasm_bindgen]
pub fn yard_drop(yard: u32) {
    at(|desk| {
        if let Some(yard) = desk.yards.get_mut(yard as usize) {
            *yard = None;
        }
    });
}

#[wasm_bindgen]
pub fn yard_gravity(yard: u32, x: f64, y: f64, z: f64) {
    on(yard, |yard, _| {
        yard.gravity = DVec3::new(x, y, z);
        for body in 0..yard.bodies.len() as u32 {
            yard.wake(body);
        }
    });
}

#[wasm_bindgen]
pub fn yard_layers(yard: u32) {
    on(yard, |yard, n| {
        for (k, layer) in yard.layers.iter_mut().enumerate() {
            *layer = n[k] as u32;
        }
        for body in 0..yard.bodies.len() as u32 {
            yard.rouse(body);
        }
    });
}

#[wasm_bindgen]
pub fn yard_shape(kind: u32, a: f64, b: f64, c: f64) -> u32 {
    let (a, b, c) = (a as f32, b as f32, c as f32);
    let fits = |n: f32| n.is_finite() && n > 0.0;
    let shape = match kind {
        0 if fits(a) && fits(b) && fits(c) => SharedShape::cuboid(a, b, c),
        1 if fits(a) => SharedShape::ball(a),
        2 if fits(b) && a.is_finite() && a >= 0.0 => SharedShape::capsule_y(a, b),
        3 if fits(a) && fits(b) => SharedShape::cylinder(a, b),
        4 if fits(a) && fits(b) => SharedShape::cone(a, b),
        _ => return 0,
    };
    at(|desk| kept(desk, shape))
}

#[wasm_bindgen]
pub fn yard_hull(count: u32) -> u32 {
    at(|desk| {
        let points = points(&desk.numbers, 0, count as usize);
        SharedShape::convex_hull(&points).map_or(0, |shape| kept(desk, shape))
    })
}

#[wasm_bindgen]
pub fn yard_mesh(vertices: u32, triangles: u32) -> u32 {
    at(|desk| {
        let points = points(&desk.numbers, 0, vertices as usize);
        let from = vertices as usize * 3;
        let of = desk.numbers[from..from + triangles as usize * 3].chunks_exact(3).map(|t| [t[0] as u32, t[1] as u32, t[2] as u32]);
        let flags = TriMeshFlags::FIX_INTERNAL_EDGES_TWO_SIDED | TriMeshFlags::DELETE_DEGENERATE_TRIANGLES | TriMeshFlags::DELETE_DUPLICATE_TRIANGLES;
        let of: Vec<[u32; 3]> = of.filter(|t| t.iter().all(|&v| v < vertices)).collect();
        SharedShape::trimesh_with_flags(points, of, flags).map_or(0, |shape| kept(desk, shape))
    })
}

#[wasm_bindgen]
pub fn yard_field(rows: u32, columns: u32, wide: f64, deep: f64) -> u32 {
    if rows < 2 || columns < 2 {
        return 0;
    }
    at(|desk| {
        let count = (rows * columns) as usize;
        let mut heights: Vec<f32> = desk.numbers[..count].iter().map(|&n| n as f32).collect();
        let holes: Vec<usize> = (0..count).filter(|&k| !heights[k].is_finite()).collect();
        for &k in &holes {
            heights[k] = 0.0;
        }
        let field = Array2::new(rows as usize, columns as usize, heights);
        let mut field = avian3d::parry::shape::HeightField::with_flags(field, Vector::new(wide as f32, 1.0, deep as f32), HeightFieldFlags::FIX_INTERNAL_EDGES);
        for k in holes {
            let (i, j) = (k % rows as usize, k / rows as usize);
            for (i, j) in [(i, j), (i.wrapping_sub(1), j), (i, j.wrapping_sub(1)), (i.wrapping_sub(1), j.wrapping_sub(1))] {
                if i < rows as usize - 1 && j < columns as usize - 1 {
                    field.set_cell_status(i, j, avian3d::parry::shape::HeightFieldCellStatus::CELL_REMOVED);
                }
            }
        }
        kept(desk, SharedShape::new(field))
    })
}

#[wasm_bindgen]
pub fn yard_shape_drop(shape: u32) {
    at(|desk| {
        if let Some(slot) = desk.shapes.get_mut((shape as usize).wrapping_sub(1)) {
            if slot.take().is_some() {
                desk.free.push(shape - 1);
            }
        }
    });
}

#[wasm_bindgen]
pub fn yard_body(yard: u32, kind: u32) -> u32 {
    on(yard, |yard, n| {
        let body = Body { kind: Kind::of(kind), x: three(n, 0), q: four(n, 3), ..Body::default() };
        yard.add_body(body)
    })
}

#[wasm_bindgen]
pub fn yard_body_drop(yard: u32, body: u32) {
    on(yard, |yard, _| yard.drop_body(body));
}

#[wasm_bindgen]
pub fn yard_body_kind(yard: u32, body: u32, kind: u32) {
    on(yard, |yard, _| yard.change_kind(body, Kind::of(kind)));
}

#[wasm_bindgen]
pub fn yard_body_facts(yard: u32, body: u32, lock: u32) {
    on(yard, |yard, n| {
        let one = &mut yard.bodies[body as usize];
        one.damp = [n[0], n[1]];
        one.falls = n[2];
        one.roll = n[3];
        one.belt = three(n, 4);
        one.lock = lock as u16;
        yard.wake(body);
        yard.wake_standing(body);
    });
}

#[wasm_bindgen]
pub fn yard_part(yard: u32, body: u32, shape: u32, layer: u32, sensor: bool) -> u32 {
    at(|desk| {
        let Some(Some(shape)) = desk.shapes.get((shape as usize).wrapping_sub(1)) else {
            return 0;
        };
        let Some(Some(yard)) = desk.yards.get_mut(yard as usize) else {
            return 0;
        };
        let n = &desk.numbers;
        let part = yard.add_part(body, shape.clone(), three(n, 0), four(n, 3));
        let one = &mut yard.parts[part as usize];
        one.layer = layer;
        one.sensor = sensor;
        one.friction = n[7];
        one.restitution = n[8];
        one.blends = [Blend::of(n[9]), Blend::of(n[10])];
        part + 1
    })
}

#[wasm_bindgen]
pub fn yard_part_drop(yard: u32, part: u32) {
    on(yard, |yard, _| yard.drop_part(part - 1));
}

#[wasm_bindgen]
pub fn yard_weigh(yard: u32, body: u32, mass: f64, density: f64, middle: bool) {
    on(yard, |yard, n| {
        yard.weigh(body, (mass > 0.0).then_some(mass), density, middle.then(|| three(n, 0)));
        let one = &yard.bodies[body as usize];
        n[0] = one.volume;
        n[1] = one.mass;
        n[2..5].copy_from_slice(&one.com.to_array());
        n[5..11].copy_from_slice(&one.inertia);
    });
}

#[wasm_bindgen]
pub fn yard_place(yard: u32, body: u32) {
    on(yard, |yard, n| yard.place(body, three(n, 0), four(n, 3)));
}

#[wasm_bindgen]
pub fn yard_face(yard: u32, body: u32) {
    on(yard, |yard, n| yard.face(body, four(n, 0)));
}

#[wasm_bindgen]
pub fn yard_strangers(yard: u32, body: u32, count: u32) {
    on(yard, |yard, n| {
        let from = n[..count as usize].iter().map(|&n| n as u32).collect();
        yard.estrange(body, from);
    });
}

#[wasm_bindgen]
pub fn yard_send(yard: u32, body: u32) {
    on(yard, |yard, n| yard.send(body, three(n, 0), four(n, 3)));
}

#[wasm_bindgen]
pub fn yard_speed(yard: u32, body: u32) {
    on(yard, |yard, n| yard.set_speed(body, three(n, 0), three(n, 3)));
}

#[wasm_bindgen]
pub fn yard_push(yard: u32, body: u32, at_place: bool) {
    on(yard, |yard, n| yard.push(body, three(n, 0), at_place.then(|| three(n, 3)), three(n, 6)));
}

#[wasm_bindgen]
pub fn yard_force(yard: u32, body: u32) {
    on(yard, |yard, n| {
        let one = &mut yard.bodies[body as usize];
        one.force = three(n, 0);
        one.torque = three(n, 3);
        if one.force != DVec3::ZERO || one.torque != DVec3::ZERO {
            yard.wake(body);
        }
    });
}

#[wasm_bindgen]
pub fn yard_read(yard: u32, body: u32) -> bool {
    on(yard, |yard, n| {
        let one = &yard.bodies[body as usize];
        n[0..3].copy_from_slice(&one.feet().to_array());
        n[3..7].copy_from_slice(&one.q.to_array());
        n[7..10].copy_from_slice(&one.v.to_array());
        n[10..13].copy_from_slice(&one.w.to_array());
        n[13..16].copy_from_slice(&one.x.to_array());
        one.dynamic() && !one.awake
    })
}

#[wasm_bindgen]
pub fn yard_wake(yard: u32, body: u32) {
    on(yard, |yard, _| yard.wake(body));
}

#[wasm_bindgen]
pub fn yard_sleep(yard: u32, body: u32) {
    on(yard, |yard, _| yard.sleep(body));
}

#[wasm_bindgen]
pub fn yard_walk(yard: u32, body: u32) {
    on(yard, |yard, n| {
        if let Some(walk) = &mut yard.walkers[body as usize] {
            walk.up = three(n, 0);
            walk.right = three(n, 3);
            walk.offset = n[6];
            walk.climb = n[7];
            walk.slide = n[8];
            walk.step = (n[9] > 0.0).then(|| [n[9], n[10]]);
            walk.snap = n[11];
            walk.slides = n[12] != 0.0;
            walk.pushes = n[13] != 0.0;
            walk.mass = n[14];
        }
        yard.rouse(body);
    });
}

#[wasm_bindgen]
pub fn yard_tie(yard: u32, a: u32, b: u32, kind: u32, contacts: bool) -> u32 {
    on(yard, |yard, n| {
        let mut f = [0.0; 40];
        f.copy_from_slice(&n[..40]);
        1 + yard.add_tie(Tie {
            live: true,
            bodies: [a, b],
            kind: kind as u8,
            on: 0.0,
            arms: [three(n, 0), three(n, 3)],
            f,
            contacts,
            goal: None,
            goal_along: None,
            strength: 0.0,
            twist: (n[40] < n[41]).then(|| [n[40], n[41]]),
            breaks: [n[42], n[43]],
            bore: [0.0; 2],
        })
    })
}

#[wasm_bindgen]
pub fn yard_tie_drop(yard: u32, tie: u32) {
    on(yard, |yard, _| yard.drop_tie(tie - 1));
}

#[wasm_bindgen]
pub fn yard_tie_drive(yard: u32, tie: u32, how: u32, strength: f64, speed: f64, force: f64) {
    on(yard, |yard, n| {
        let one = &mut yard.ties[tie as usize - 1];
        one.goal = (how == 2).then(|| four(n, 0));
        one.goal_along = (how == 1).then(|| n[0]);
        one.strength = strength;
        one.f[24] = speed;
        one.f[25] = force;
        for body in one.bodies {
            yard.wake(body);
        }
    });
}

#[wasm_bindgen]
pub fn yard_tie_angle(yard: u32, tie: u32) -> f64 {
    on(yard, |yard, _| yard.angle(tie as usize - 1))
}

#[wasm_bindgen]
pub fn yard_step(yard: u32, dt: f64, slices: u32) -> u32 {
    on(yard, |yard, n| {
        yard.events.clear();
        yard.step(dt, slices as usize);
        n.clear();
        let bodies: Vec<u32> = yard.moved().collect();
        n.push(bodies.len() as f64);
        n.push(yard.events.len() as f64);
        for body in bodies {
            let one = &yard.bodies[body as usize];
            n.push(body.into());
            n.extend(one.feet().to_array());
            n.extend(one.q.to_array());
            n.extend(one.v.to_array());
            n.extend(one.w.to_array());
            let stands = yard.walkers[body as usize].as_ref().is_some_and(|walk| walk.asleep);
            n.push(f64::from(u8::from(stands || one.dynamic() && !one.awake)));
            let (flags, ground, normal) = yard.walkers[body as usize].as_ref().map_or((0, 0, DVec3::ZERO), |walk| {
                (walk.flags, walk.ground.map_or(0, |g| g.part + 1), walk.ground.map_or(DVec3::ZERO, |g| g.normal))
            });
            n.push(flags.into());
            n.push(ground.into());
            n.extend(normal.to_array());
        }
        for event in &yard.events {
            n.extend(event);
        }
        n.len() as u32
    })
}

#[wasm_bindgen]
pub fn yard_skip(yard: u32, count: u32) {
    on(yard, |yard, n| yard.skip(n[..count as usize].iter().map(|&part| (part as u32).wrapping_sub(1))));
}

#[wasm_bindgen]
pub fn yard_filter(bodies: u32, sensors: bool, ground: bool, least: f64) {
    at(|desk| desk.filter = Filter { bodies: bodies as u8, sensors, ground, least });
}

#[wasm_bindgen]
pub fn yard_ray(yard: u32, shape: u32, most: f64, all: bool) -> u32 {
    at(|desk| {
        let Desk { numbers: n, yards, shapes, hits, filter, .. } = desk;
        let Some(Some(yard)) = yards.get(yard as usize) else {
            return 0;
        };
        hits.clear();
        let (from, way) = (three(n, 0), three(n, 3));
        let asked = all.then_some(&mut *hits);
        let best = match shapes.get((shape as usize).wrapping_sub(1)) {
            Some(Some(shape)) => yard.shape_ray(shape, four(n, 6), from, way, most, filter, asked),
            _ => yard.ray(from, way, most, filter, asked),
        };
        if !all {
            hits.extend(best);
        }
        if n.len() < hits.len() * 9 {
            n.resize(hits.len() * 9, 0.0);
        }
        for (r, hit) in n.chunks_exact_mut(9).zip(hits.iter()) {
            r[0] = (hit.part + 1).into();
            r[1] = hit.distance;
            r[2..5].copy_from_slice(&hit.normal.to_array());
            r[5..8].copy_from_slice(&hit.place.to_array());
            r[8] = hit.face.into();
        }
        hits.len() as u32
    })
}

#[wasm_bindgen]
pub fn yard_overlap(yard: u32, shape: u32) -> u32 {
    at(|desk| {
        let Desk { numbers: n, yards, shapes, parts, filter, .. } = desk;
        let Some(Some(yard)) = yards.get(yard as usize) else {
            return 0;
        };
        parts.clear();
        match shapes.get((shape as usize).wrapping_sub(1)) {
            Some(Some(shape)) => yard.overlaps(shape, four(n, 3), three(n, 0), filter, parts),
            _ => yard.boxed(three(n, 0), three(n, 3), filter, parts),
        }
        if n.len() < parts.len() {
            n.resize(parts.len(), 0.0);
        }
        for (to, &part) in n.iter_mut().zip(parts.iter()) {
            *to = (part + 1).into();
        }
        parts.len() as u32
    })
}

#[wasm_bindgen]
pub fn yard_save(yard: u32, count: u32) -> u32 {
    at(|desk| {
        let Some(Some(yard)) = desk.yards.get(yard as usize) else {
            return 0;
        };
        let only: Vec<u32> = desk.numbers[..count as usize].iter().map(|&n| n as u32).collect();
        desk.bytes.clear();
        yard.save(&only, &mut desk.bytes);
        desk.bytes.len() as u32
    })
}

#[wasm_bindgen]
pub fn yard_restore(yard: u32, count: u32) -> bool {
    at(|desk| {
        let Some(Some(yard)) = desk.yards.get_mut(yard as usize) else {
            return false;
        };
        let only: Vec<u32> = desk.numbers[..count as usize].iter().map(|&n| n as u32).collect();
        yard.restore(&desk.bytes, &only)
    })
}
