use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
};

use bevy::math::{DQuat, DVec3};

const SIDES: [f64; 6] = [4.0, 16.0, 64.0, 256.0, 1024.0, 4096.0];
const HUGE: u8 = SIDES.len() as u8;
const AWAY: u8 = u8::MAX;
const FARTHEST: f64 = 1e9;

#[derive(Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u32(u32::from(*byte));
        }
    }

    fn write_u32(&mut self, word: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(word)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_i32(&mut self, word: i32) {
        self.write_u32(word as u32);
    }
}

type Cells = HashMap<(u32, i32, i32), Vec<u32>, BuildHasherDefault<Quick>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub space: u32,
    pub at: DVec3,
    pub turn: DQuat,
    pub half: DVec3,
}

#[derive(Clone, Copy, Debug)]
struct Kept {
    body: Body,
    radius: f64,
    level: u8,
    cell: (u32, i32, i32),
    slot: u32,
}

const NOWHERE: Kept = Kept {
    body: Body { space: 0, at: DVec3::ZERO, turn: DQuat::IDENTITY, half: DVec3::ZERO },
    radius: 0.0,
    level: AWAY,
    cell: (0, 0, 0),
    slot: 0,
};

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Centers { at: DVec3, reach: f64 },
    Capsule { from: DVec3, to: DVec3, reach: f64 },
    Cube { low: DVec3, side: f64 },
}

impl Shape {
    fn bounds(&self) -> (DVec3, DVec3) {
        match *self {
            Shape::Centers { at, reach } => (at - DVec3::splat(reach), at + DVec3::splat(reach)),
            Shape::Capsule { from, to, reach } => (from.min(to) - DVec3::splat(reach), from.max(to) + DVec3::splat(reach)),
            Shape::Cube { low, side } => (low, low + DVec3::splat(side)),
        }
    }

    fn grows(&self) -> bool {
        !matches!(self, Shape::Centers { .. })
    }

    pub fn touches(&self, at: DVec3, radius: f64) -> bool {
        match *self {
            Shape::Centers { .. } => false,
            Shape::Capsule { from, to, reach } => {
                let way = to - from;
                let along = if way == DVec3::ZERO { 0.0 } else { ((at - from).dot(way) / way.length_squared()).clamp(0.0, 1.0) };
                at.distance(from + way * along) <= reach + radius
            }
            Shape::Cube { low, side } => at.distance(at.clamp(low, low + DVec3::splat(side))) <= radius,
        }
    }

    pub fn meets(&self, body: &Body) -> bool {
        match *self {
            Shape::Centers { at, reach } => body.at.distance_squared(at) <= reach * reach,
            Shape::Capsule { from, to, reach } => {
                let back = body.turn.inverse();
                line_to_box(back * (from - body.at), back * (to - body.at), body.half) <= reach * reach
            }
            Shape::Cube { low, side } => {
                let half = DVec3::splat(side * 0.5);
                boxes_meet(low + half - body.at, half, body)
            }
        }
    }
}

pub fn line_to_box(from: DVec3, to: DVec3, half: DVec3) -> f64 {
    let way = to - from;
    let past = |t: f64| {
        let p = from + way * t;
        p - p.clamp(-half, half)
    };
    let slope = |t: f64| past(t).dot(way);
    if way == DVec3::ZERO || slope(0.0) >= 0.0 {
        return past(0.0).length_squared();
    }
    if slope(1.0) <= 0.0 {
        return past(1.0).length_squared();
    }
    let (mut low, mut high) = (0.0, 1.0);
    for axis in 0..3 {
        if way[axis] == 0.0 {
            continue;
        }
        for face in [-half[axis], half[axis]] {
            let t = (face - from[axis]) / way[axis];
            if t > low && t < high {
                if slope(t) < 0.0 {
                    low = t;
                } else {
                    high = t;
                }
            }
        }
    }
    let (a, b) = (slope(low), slope(high));
    let t = if b > a { low - a * (high - low) / (b - a) } else { low };
    past(t).length_squared()
}

fn boxes_meet(apart: DVec3, half: DVec3, body: &Body) -> bool {
    let own = [body.turn * DVec3::X, body.turn * DVec3::Y, body.turn * DVec3::Z];
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    let parted = |axis: DVec3| {
        let a = axis.abs().dot(half);
        let b = (0..3).map(|k| (own[k].dot(axis) * body.half[k]).abs()).sum::<f64>();
        apart.dot(axis).abs() > a + b + 1e-9
    };
    if axes.iter().chain(own.iter()).any(|axis| parted(*axis)) {
        return false;
    }
    !axes.iter().any(|a| own.iter().any(|b| parted(a.cross(*b))))
}

#[derive(Default)]
pub struct Near {
    kept: Vec<Kept>,
    levels: [Cells; SIDES.len()],
    huge: Vec<u32>,
}

impl Near {
    pub fn body(&self, row: u32) -> Option<&Body> {
        self.kept.get(row as usize).filter(|kept| kept.level != AWAY).map(|kept| &kept.body)
    }

    pub fn put(&mut self, row: u32, body: Body) {
        let sound = body.at.is_finite() && body.half.is_finite() && body.turn.is_finite() && body.at.abs().max_element() < FARTHEST;
        if !sound {
            self.take(row);
            return;
        }
        if self.kept.len() <= row as usize {
            self.kept.resize((row as usize + 1).next_power_of_two(), NOWHERE);
        }
        let radius = body.half.length();
        let level = SIDES.iter().position(|side| radius <= side * 0.5).map_or(HUGE, |level| level as u8);
        let cell = if level == HUGE {
            (body.space, 0, 0)
        } else {
            let side = SIDES[level as usize];
            (body.space, (body.at.x / side).floor() as i32, (body.at.z / side).floor() as i32)
        };
        let kept = &mut self.kept[row as usize];
        kept.body = body;
        kept.radius = radius;
        if kept.level == level && kept.cell == cell {
            return;
        }
        self.take(row);
        let list = if level == HUGE { &mut self.huge } else { self.levels[level as usize].entry(cell).or_default() };
        let slot = list.len() as u32;
        list.push(row);
        self.kept[row as usize] = Kept { body, radius, level, cell, slot };
    }

    pub fn take(&mut self, row: u32) {
        let Some(kept) = self.kept.get_mut(row as usize) else { return };
        let Kept { level, cell, slot, .. } = *kept;
        kept.level = AWAY;
        if level == AWAY {
            return;
        }
        if level == HUGE {
            self.huge.swap_remove(slot as usize);
            if let Some(moved) = self.huge.get(slot as usize) {
                self.kept[*moved as usize].slot = slot;
            }
            return;
        }
        let cells = &mut self.levels[level as usize];
        let Some(list) = cells.get_mut(&cell) else { return };
        list.swap_remove(slot as usize);
        if let Some(moved) = list.get(slot as usize) {
            self.kept[*moved as usize].slot = slot;
        }
        if list.is_empty() {
            cells.remove(&cell);
        }
    }

    pub fn find(&self, space: u32, shape: &Shape, mut wanted: impl FnMut(u32) -> bool, out: &mut Vec<u32>) {
        out.clear();
        let (low, high) = shape.bounds();
        if !low.is_finite() || !high.is_finite() {
            return;
        }
        let mut look = |rows: &[u32]| {
            for &row in rows {
                let kept = &self.kept[row as usize];
                let body = &kept.body;
                if body.space != space {
                    continue;
                }
                let grown = if shape.grows() { DVec3::splat(kept.radius) } else { DVec3::ZERO };
                if (body.at + grown).cmplt(low).any() || (body.at - grown).cmpgt(high).any() {
                    continue;
                }
                if wanted(row) && shape.meets(body) {
                    out.push(row);
                }
            }
        };
        for (cells, side) in self.levels.iter().zip(SIDES) {
            if cells.is_empty() {
                continue;
            }
            let grown = if shape.grows() { side * 0.5 } else { 0.0 };
            let first = |v: f64| ((v - grown) / side).floor().max(f64::from(i32::MIN)) as i32;
            let last = |v: f64| ((v + grown) / side).floor().min(f64::from(i32::MAX)) as i32;
            let (x0, x1, z0, z1) = (first(low.x), last(high.x), first(low.z), last(high.z));
            let asked = (f64::from(x1) - f64::from(x0) + 1.0) * (f64::from(z1) - f64::from(z0) + 1.0);
            if asked > cells.len() as f64 {
                for (cell, rows) in cells {
                    if cell.0 == space && cell.1 >= x0 && cell.1 <= x1 && cell.2 >= z0 && cell.2 <= z1 {
                        look(rows);
                    }
                }
                continue;
            }
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if let Some(rows) = cells.get(&(space, x, z)) {
                        look(rows);
                    }
                }
            }
        }
        look(&self.huge);
        out.sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn within(&mut self, reach: f64) -> f64 {
            (self.next() * 2.0 - 1.0) * reach
        }

        fn point(&mut self, reach: f64) -> DVec3 {
            DVec3::new(self.within(reach), self.within(reach * 0.2), self.within(reach))
        }
    }

    fn body(dice: &mut Dice) -> Body {
        let size = if dice.next() < 0.02 { 6000.0 } else if dice.next() < 0.2 { 60.0 } else { 3.0 };
        Body {
            space: 1 + (dice.next() * 2.0) as u32,
            at: dice.point(300.0),
            turn: DQuat::from_euler(bevy::math::EulerRot::YXZ, dice.within(3.0), dice.within(1.5), dice.within(3.0)),
            half: DVec3::new(dice.next(), dice.next(), dice.next()) * size,
        }
    }

    #[test]
    fn the_grid_finds_what_a_look_at_every_body_finds() {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        let mut near = Near::default();
        let mut all: Vec<Option<Body>> = (0..3000).map(|_| Some(body(&mut dice))).collect();
        for (row, body) in all.iter().enumerate() {
            near.put(row as u32, body.unwrap());
        }
        let mut out = Vec::new();
        for turn in 0..600 {
            let row = (dice.next() * all.len() as f64) as usize;
            if dice.next() < 0.3 {
                all[row] = None;
                near.take(row as u32);
            } else {
                let next = body(&mut dice);
                all[row] = Some(next);
                near.put(row as u32, next);
            }
            let from = dice.point(300.0);
            let shape = match turn % 3 {
                0 => Shape::Centers { at: from, reach: dice.next() * 200.0 },
                1 => Shape::Capsule { from, to: from + dice.point(80.0), reach: dice.next() * 10.0 },
                _ => Shape::Cube { low: from, side: dice.next() * 60.0 },
            };
            near.find(1, &shape, |row| row % 7 != 0, &mut out);
            let plain: Vec<u32> = (0..all.len() as u32)
                .filter(|row| row % 7 != 0 && all[*row as usize].is_some_and(|body| body.space == 1 && shape.meets(&body)))
                .collect();
            assert_eq!(out, plain, "{shape:?}");
        }
    }

    #[test]
    fn the_way_from_a_line_to_a_box_is_the_least_of_many_samples() {
        let mut dice = Dice(77);
        for _ in 0..2000 {
            let (from, to) = (dice.point(8.0), dice.point(8.0));
            let half = DVec3::new(dice.next(), dice.next(), dice.next()) * 3.0;
            let exact = line_to_box(from, to, half).sqrt();
            let sampled = (0..=400)
                .map(|k| {
                    let p = from.lerp(to, f64::from(k) / 400.0);
                    p.distance(p.clamp(-half, half))
                })
                .fold(f64::INFINITY, f64::min);
            assert!(exact <= sampled + 1e-9 && sampled - exact < 0.06, "{exact} against {sampled}");
        }
    }
}
