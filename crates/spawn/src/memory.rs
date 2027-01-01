use std::{cell::RefCell, collections::HashMap, ops::Range};

use bevy::math::{DQuat, DVec3, EulerRot, Quat};

pub use crate::layout::{Field, Kind, Many, Prop, PropId};
use crate::{
    layout::{BLOCK_BITS, CELL, Layout, ROW_MASK, ROWS, mark, side},
    near::{Body, Near, Shape},
};

pub const PHYSICS: u8 = mark::PHYSICS;
pub const DRAW: u8 = mark::DRAW;
const DEEPEST_RIDE: usize = 32;
const TOLD_AT_ONCE: usize = ROWS as usize / 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub space: u32,
    pub at: [f64; 3],
    pub turn: [f32; 4],
}

#[derive(Clone, Copy, Debug, Default)]
struct Known {
    at: Option<PropId>,
    rotation: Option<PropId>,
    size: Option<PropId>,
    velocity: Option<PropId>,
    rest: Option<PropId>,
}

#[derive(Default)]
pub struct Memory {
    arena: Vec<u32>,
    dirty: Vec<u8>,
    side: Vec<u64>,
    layout: Layout,
    known: Known,
    near: Near,
    riders: HashMap<u32, Vec<u32>>,
    carrier: Vec<u32>,
    told: Vec<u32>,
    stirred: Vec<u32>,
    found: Vec<u32>,
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::new(Memory::default());
}

pub fn with<T>(run: impl FnOnce(&mut Memory) -> T) -> T {
    MEMORY.with_borrow_mut(run)
}

impl Memory {
    pub fn begin(&mut self, words: u32) {
        *self = Memory::default();
        self.side = vec![0; side::WORDS.div_ceil(2)];
        self.grow(words);
    }

    pub fn grow(&mut self, words: u32) {
        let words = (words as usize).next_multiple_of(1 << BLOCK_BITS);
        if words > self.arena.len() {
            self.arena.resize(words, 0);
            self.dirty.resize(words >> BLOCK_BITS, 0);
        }
    }

    pub fn define(&mut self, words: &[u32], names: &str) -> bool {
        let Some(layout) = Layout::read(words, names) else { return false };
        self.known = Known {
            at: layout.prop("at"),
            rotation: layout.prop("rotation"),
            size: layout.prop("size"),
            velocity: layout.prop("velocity"),
            rest: layout.prop("bone/rest"),
        };
        self.layout = layout;
        true
    }

    pub fn arena_at(&self) -> *const u32 {
        self.arena.as_ptr()
    }

    pub fn arena_words(&self) -> u32 {
        self.arena.len() as u32
    }

    pub fn dirty_at(&self) -> *const u8 {
        self.dirty.as_ptr()
    }

    pub fn side_at(&self) -> *const u64 {
        self.side.as_ptr()
    }

    pub fn gpu_words(&self) -> &[u32] {
        &self.arena
    }

    pub fn take_dirty(&mut self, out: &mut Vec<Range<u32>>) {
        out.clear();
        let blocks = &mut self.dirty;
        let mut block = 0;
        while block < blocks.len() {
            if block % 8 == 0 && blocks.len() - block >= 8 && blocks[block..block + 8] == [0; 8] {
                block += 8;
                continue;
            }
            if blocks[block] != 0 {
                blocks[block] = 0;
                let from = (block as u32) << BLOCK_BITS;
                let to = from + (1 << BLOCK_BITS);
                match out.last_mut() {
                    Some(last) if last.end == from => last.end = to,
                    _ => out.push(from..to),
                }
            }
            block += 1;
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn prop(&self, name: &str) -> Option<PropId> {
        self.layout.prop(name)
    }

    pub fn props(&self) -> &[Prop] {
        &self.layout.props
    }

    pub fn field(&self, prop: PropId, name: &str) -> Option<&Field> {
        self.layout.props.get(prop.0 as usize)?.fields.iter().find(|field| field.name == name)
    }

    fn side(&self, at: usize) -> u32 {
        let pair = self.side.get(at / 2).copied().unwrap_or(0);
        if at % 2 == 0 { pair as u32 } else { (pair >> 32) as u32 }
    }

    fn put_side(&mut self, at: usize, word: u32) {
        let Some(pair) = self.side.get_mut(at / 2) else { return };
        *pair = if at % 2 == 0 {
            (*pair & 0xffff_ffff_0000_0000) | u64::from(word)
        } else {
            (*pair & 0xffff_ffff) | (u64::from(word) << 32)
        };
    }

    fn number(&self, at: usize) -> f64 {
        f64::from_bits(self.side.get(side::NUMBERS / 2 + at).copied().unwrap_or(0))
    }

    pub fn rows(&self) -> u32 {
        self.side(side::HIGH)
    }

    pub fn alive(&self, row: u32) -> bool {
        row != 0 && row < ROWS && self.word(self.layout.handles + row) != 0
    }

    pub fn row_of(&self, handle: u32) -> Option<u32> {
        let row = handle & ROW_MASK;
        (handle != 0 && self.word(self.layout.handles + row) == handle).then_some(row)
    }

    pub fn handle_of(&self, row: u32) -> u32 {
        self.word(self.layout.handles + row)
    }

    fn word(&self, at: u32) -> u32 {
        self.arena.get(at as usize).copied().unwrap_or(0)
    }

    pub fn has(&self, prop: PropId, row: u32) -> bool {
        self.address(prop, row).is_some()
    }

    pub fn address(&self, prop: PropId, row: u32) -> Option<u32> {
        let its = self.layout.props.get(prop.0 as usize)?;
        let page = self.word(its.table + (row >> its.shift));
        if page == 0 || row >= ROWS {
            return None;
        }
        let nth = row & ((1 << its.shift) - 1);
        let there = self.word(page + (nth >> 5)) >> (nth & 31) & 1 != 0;
        there.then_some(page + its.head + nth * its.stride)
    }

    pub fn version(&self, prop: PropId) -> u32 {
        self.side(side::VERSIONS + prop.0 as usize)
    }

    pub fn rows_into(&self, prop: PropId, out: &mut Vec<u32>) {
        out.clear();
        let Some(its) = self.layout.props.get(prop.0 as usize) else { return };
        let high = self.rows();
        let mut first = 0;
        while first < high {
            let page = self.word(its.table + (first >> its.shift));
            if page != 0 {
                for word in 0..(1u32 << its.shift).div_ceil(32) {
                    let mut bits = self.word(page + word);
                    while bits != 0 {
                        out.push(first + word * 32 + bits.trailing_zeros());
                        bits &= bits - 1;
                    }
                }
            }
            first += 1 << its.shift;
        }
    }

    pub fn u32_at(&self, prop: PropId, row: u32, offset: u32) -> u32 {
        self.address(prop, row).map_or(0, |at| self.word(at + offset))
    }

    pub fn f32_at(&self, prop: PropId, row: u32, offset: u32) -> f32 {
        f32::from_bits(self.u32_at(prop, row, offset))
    }

    fn mark_at(&self, prop: PropId, row: u32) -> Option<(usize, u32)> {
        let its = self.layout.props.get(prop.0 as usize)?;
        let page = self.word(its.table + (row >> its.shift));
        if page == 0 {
            return None;
        }
        let nth = row & ((1 << its.shift) - 1);
        Some(((page + its.marks + (nth >> 2)) as usize, (nth & 3) * 8))
    }

    pub fn wrote_since(&mut self, prop: PropId, reader: u8, out: &mut Vec<u32>) {
        out.clear();
        let Some(its) = self.layout.props.get(prop.0 as usize) else { return };
        let (table, shift, marks) = (its.table, its.shift, its.marks);
        let bits = u32::from(reader) * 0x0101_0101;
        let high = self.side(side::HIGH);
        let mut first = 0;
        while first < high {
            let page = self.word(table + (first >> shift));
            if page != 0 {
                for word in 0..(1u32 << shift).div_ceil(4) {
                    let Some(four) = self.arena.get_mut((page + marks + word) as usize) else { break };
                    let mut set = *four & bits;
                    if set == 0 {
                        continue;
                    }
                    *four &= !bits;
                    while set != 0 {
                        let byte = set.trailing_zeros() / 8;
                        out.push(first + word * 4 + byte);
                        set &= !(0xff << (byte * 8));
                    }
                }
            }
            first += 1 << shift;
        }
    }

    pub fn write(&mut self, prop: PropId, row: u32, offset: u32, words: &[u32]) -> bool {
        let Some(at) = self.address(prop, row) else { return false };
        let at = at + offset;
        let mut same = true;
        for (k, word) in words.iter().enumerate() {
            let Some(own) = self.arena.get_mut(at as usize + k) else { return false };
            same &= *own == *word;
            *own = *word;
        }
        if same || words.is_empty() {
            return true;
        }
        for block in at >> BLOCK_BITS..=(at + words.len() as u32 - 1) >> BLOCK_BITS {
            self.dirty[block as usize] = 1;
        }
        if let Some((word, shift)) = self.mark_at(prop, row) {
            let marks = (self.arena[word] >> shift) as u8;
            if marks & mark::TOLD == 0 {
                self.told.extend([prop.0, row]);
            }
            self.arena[word] |= u32::from((mark::EVERY & !mark::PHYSICS) | mark::TOLD) << shift;
        }
        if [self.known.at, self.known.rotation, self.known.size].contains(&Some(prop)) {
            self.stir(row);
        }
        true
    }

    fn stir(&mut self, row: u32) {
        let at = side::STIRRED + (row >> 5) as usize;
        let word = self.side(at);
        if word >> (row & 31) & 1 == 0 {
            self.put_side(at, word | 1 << (row & 31));
            let queued = self.side(side::QUEUED);
            self.put_side(side::QUEUE + queued as usize, row);
            self.put_side(side::QUEUED, queued + 1);
        }
    }

    pub fn set_f32(&mut self, prop: PropId, row: u32, offset: u32, values: &[f32]) -> bool {
        let mut words = [0; 16];
        if values.len() > words.len() {
            return false;
        }
        for (word, value) in words.iter_mut().zip(values) {
            *word = value.to_bits();
        }
        self.write(prop, row, offset, &words[..values.len()])
    }

    pub fn set_at(&mut self, row: u32, at: [f64; 3]) -> bool {
        let Some(prop) = self.known.at else { return false };
        let mut words = [0; 6];
        for axis in 0..3 {
            let cell = (at[axis] / CELL).floor();
            words[axis] = (cell as i32) as u32;
            words[axis + 3] = ((at[axis] - cell * CELL) as f32).to_bits();
        }
        self.write(prop, row, 2, &words)
    }

    pub fn set_rotation(&mut self, row: u32, turn: [f32; 4]) -> bool {
        let Some(prop) = self.known.rotation else { return false };
        let (y, x, z) = Quat::from_array(turn).to_euler(EulerRot::YXZ);
        self.set_f32(prop, row, 0, &[x, y, z, turn[0], turn[1], turn[2], turn[3]])
    }

    pub fn set_velocity(&mut self, row: u32, velocity: [f32; 3]) -> bool {
        self.known.velocity.is_some_and(|prop| self.set_f32(prop, row, 0, &velocity))
    }

    fn own_place(&self, row: u32) -> Option<(u32, u32, DVec3, DQuat)> {
        let at = self.address(self.known.at?, row)?;
        let mut spot = DVec3::ZERO;
        for axis in 0..3 {
            let cell = self.word(at + 2 + axis) as i32;
            spot[axis as usize] = f64::from(cell) * CELL + f64::from(f32::from_bits(self.word(at + 5 + axis)));
        }
        if let Some(rest) = self.known.rest.and_then(|prop| self.address(prop, row)) {
            for axis in 0..3 {
                spot[axis as usize] += f64::from(f32::from_bits(self.word(rest + axis)));
            }
        }
        let turn = self.known.rotation.and_then(|prop| self.address(prop, row)).map_or(DQuat::IDENTITY, |at| {
            let part = |k| f64::from(f32::from_bits(self.word(at + 3 + k)));
            DQuat::from_xyzw(part(0), part(1), part(2), part(3))
        });
        Some((self.word(at), self.word(at + 1), spot, turn))
    }

    fn placed(&self, row: u32) -> Option<(u32, DVec3, DQuat)> {
        let (mut space, mut parent, mut spot, mut turn) = self.own_place(row)?;
        for _ in 0..DEEPEST_RIDE {
            if parent == 0 {
                return Some((space, spot, turn));
            }
            let (its_space, its_parent, its_spot, its_turn) = self.own_place(self.row_of(parent)?)?;
            spot = its_spot + its_turn * spot;
            turn = its_turn * turn;
            space = its_space;
            parent = its_parent;
        }
        None
    }

    pub fn place(&self, row: u32) -> Option<Place> {
        let (space, at, turn) = self.placed(row)?;
        Some(Place { space, at: at.to_array(), turn: turn.as_quat().to_array() })
    }

    pub fn size(&self, row: u32) -> [f32; 3] {
        self.known.size.and_then(|prop| self.address(prop, row)).map_or([1.0; 3], |at| {
            [0, 1, 2].map(|k| f32::from_bits(self.word(at + k)))
        })
    }

    fn settle_near(&mut self) {
        let queued = self.side(side::QUEUED);
        if queued == 0 {
            return;
        }
        let mut stirred = std::mem::take(&mut self.stirred);
        stirred.clear();
        for k in 0..queued as usize {
            let row = self.side(side::QUEUE + k);
            self.put_side(side::STIRRED + (row >> 5) as usize, 0);
            stirred.push(row);
        }
        self.put_side(side::QUEUED, 0);
        let mut next = 0;
        while next < stirred.len() {
            let row = stirred[next];
            next += 1;
            self.ride(row);
            match self.placed(row) {
                Some((space, at, turn)) => {
                    let half = DVec3::from_array(self.size(row).map(|side| f64::from(side.abs()) * 0.5));
                    self.near.put(row, Body { space, at, turn, half });
                }
                None => self.near.take(row),
            }
            if stirred.len() < ROWS as usize * 2
                && let Some(riders) = self.riders.get(&row)
            {
                stirred.extend_from_slice(riders);
            }
        }
        self.stirred = stirred;
    }

    fn ride(&mut self, row: u32) {
        let parent = self
            .known
            .at
            .and_then(|prop| self.address(prop, row))
            .and_then(|at| self.row_of(self.word(at + 1)))
            .unwrap_or(0);
        if self.carrier.len() <= row as usize {
            self.carrier.resize((row as usize + 1).next_power_of_two(), 0);
        }
        let was = self.carrier[row as usize];
        if was == parent {
            return;
        }
        self.carrier[row as usize] = parent;
        if was != 0 && let Some(riders) = self.riders.get_mut(&was) {
            riders.retain(|rider| *rider != row);
            if riders.is_empty() {
                self.riders.remove(&was);
            }
        }
        if parent != 0 {
            self.riders.entry(parent).or_default().push(row);
        }
    }

    pub fn find(&mut self, space: u32, shape: &Shape, with: &[PropId], without: &[PropId], out: &mut Vec<u32>) {
        self.settle_near();
        let wanted = |row| with.iter().all(|prop| self.has(*prop, row)) && !without.iter().any(|prop| self.has(*prop, row));
        let width = with.first().copied().filter(|_| !matches!(shape, Shape::Centers { .. })).and_then(|prop| Some((prop, self.number_kind(prop)?)));
        let Some((first, kind)) = width else {
            self.near.find(space, shape, wanted, out);
            return;
        };
        self.rows_into(first, out);
        out.retain(|&row| {
            wanted(row) && self.placed(row).is_some_and(|(its, at, _)| its == space && shape.touches(at, self.number_at(first, row, kind).abs() * 0.5))
        });
    }

    fn number_kind(&self, prop: PropId) -> Option<Kind> {
        match self.layout.props.get(prop.0 as usize)?.fields.as_slice() {
            [field] if field.name.is_empty() && field.many == Many::One => matches!(field.kind, Kind::F32 | Kind::U32 | Kind::I32).then_some(field.kind),
            _ => None,
        }
    }

    fn number_at(&self, prop: PropId, row: u32, kind: Kind) -> f64 {
        match kind {
            Kind::U32 => f64::from(self.u32_at(prop, row, 0)),
            Kind::I32 => f64::from(self.u32_at(prop, row, 0) as i32),
            _ => f64::from(self.f32_at(prop, row, 0)),
        }
    }

    pub fn find_asked(&mut self, shape: u32, with: u32, without: u32) -> u32 {
        let n = |k| self.number(k);
        let at = DVec3::new(n(1), n(2), n(3));
        let asked = match shape {
            0 => Shape::Centers { at, reach: n(4) },
            1 => Shape::Capsule { from: at, to: DVec3::new(n(4), n(5), n(6)), reach: n(7) },
            _ => Shape::Cube { low: at, side: n(4) },
        };
        let space = n(0) as u32;
        let (with, without) = (with as usize, without as usize);
        let mut names = [PropId(0); side::NAMES_MOST];
        if with + without > names.len() {
            return 0;
        }
        for (k, name) in names.iter_mut().enumerate().take(with + without) {
            *name = PropId(self.side(side::NAMES + k));
        }
        let mut found = std::mem::take(&mut self.found);
        self.find(space, &asked, &names[..with], &names[with..with + without], &mut found);
        for (k, row) in found.iter().enumerate() {
            self.put_side(side::FOUND + k, *row);
        }
        let count = found.len() as u32;
        self.found = found;
        count
    }

    pub fn tell(&mut self) -> u32 {
        let pairs = (self.told.len() / 2).min(TOLD_AT_ONCE);
        let from = self.told.len() - pairs * 2;
        let told: Vec<u32> = self.told.drain(from..).collect();
        for (k, pair) in told.chunks_exact(2).enumerate() {
            self.put_side(side::FOUND + k * 2, pair[0]);
            self.put_side(side::FOUND + k * 2 + 1, pair[1]);
            if let Some((word, shift)) = self.mark_at(PropId(pair[0]), pair[1]) {
                self.arena[word] &= !(u32::from(mark::TOLD) << shift);
            }
        }
        pairs as u32
    }
}

#[cfg(test)]
pub mod testing {
    use super::*;

    pub const HANDLES: u32 = 1024;
    pub const LISTS: u32 = HANDLES + ROWS;
    const TABLES: u32 = LISTS + 64;
    const SHIFT: u32 = 5;

    pub fn memory(props: &[(&str, &[(&str, Kind, Many)])]) -> Memory {
        let mut words = vec![HANDLES, LISTS, props.len() as u32];
        let mut names = Vec::new();
        for (id, (name, fields)) in props.iter().enumerate() {
            let mut offset = 0;
            let mut own = Vec::new();
            names.push(*name);
            for (name, kind, many) in *fields {
                let (size, count) = match many {
                    Many::One => (kind.words(), 0),
                    Many::Fixed(n) => (kind.words() * n, *n),
                    Many::Growing => (3, u32::MAX),
                };
                own.extend([kind.number(), offset, size, count]);
                names.push(name);
                offset += size;
            }
            words.extend([TABLES + id as u32 * (ROWS >> SHIFT), SHIFT, offset, 1, 1 + (offset << SHIFT), 0, fields.len() as u32]);
            words.extend(own);
        }
        let mut memory = Memory::default();
        memory.begin(TABLES + props.len() as u32 * (ROWS >> SHIFT));
        assert!(memory.define(&words, &names.join("\n")));
        memory
    }

    pub fn world() -> Memory {
        memory(&[
            ("at", &[("", Kind::Position, Many::One)]),
            ("rotation", &[("", Kind::Rotation, Many::One)]),
            ("size", &[("", Kind::Vec3, Many::One)]),
            ("velocity", &[("", Kind::Vec3, Many::One)]),
            ("way/walks", &[("speed", Kind::F32, Many::One), ("to", Kind::Thing, Many::One), ("steps", Kind::U8, Many::Fixed(4)), ("list", Kind::F32, Many::Growing)]),
            ("physics/wide", &[("", Kind::F32, Many::One)]),
        ])
    }

    impl Memory {
        pub fn make(&mut self, row: u32) -> u32 {
            let handle = row | 1 << 17;
            let at = (self.layout.handles + row) as usize;
            self.arena[at] = handle;
            let high = self.rows().max(row + 1);
            self.put_side(side::HIGH, high);
            handle
        }

        pub fn end(&mut self, row: u32) {
            let at = (self.layout.handles + row) as usize;
            self.arena[at] = 0;
            for id in 0..self.layout.props.len() {
                let its = &self.layout.props[id];
                let page = self.word(its.table + (row >> its.shift));
                if page != 0 {
                    let nth = row & ((1 << its.shift) - 1);
                    self.arena[(page + (nth >> 5)) as usize] &= !(1 << (nth & 31));
                }
            }
            self.stir(row);
        }

        pub fn give(&mut self, prop: &str, row: u32) -> PropId {
            let id = self.prop(prop).unwrap();
            let its = self.layout.props[id.0 as usize].clone();
            let entry = (its.table + (row >> its.shift)) as usize;
            if self.arena[entry] == 0 {
                let page = self.arena_words();
                self.grow(page + its.marks + (1 << its.shift) / 4);
                self.arena[entry] = page;
            }
            let nth = row & ((1 << its.shift) - 1);
            let page = self.arena[entry];
            self.arena[(page + (nth >> 5)) as usize] |= 1 << (nth & 31);
            let version = self.version(id) + 1;
            self.put_side(side::VERSIONS + id.0 as usize, version);
            self.stir(row);
            id
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{testing::world, *};

    fn stand(memory: &mut Memory, row: u32, space: u32, parent: u32, at: [f64; 3], turn: Quat) {
        memory.make(row);
        let id = memory.give("at", row);
        memory.write(id, row, 0, &[space, parent]);
        memory.set_at(row, at);
        memory.give("rotation", row);
        memory.set_rotation(row, turn.to_array());
    }

    #[test]
    fn a_number_named_first_bounds_a_thing_by_a_ball_of_that_width() {
        let mut memory = world();
        stand(&mut memory, 7, 1, 0, [0.0, 2.0, 39.0], Quat::IDENTITY);
        let wide = memory.give("physics/wide", 7);
        memory.set_f32(wide, 7, 0, &[80.0]);
        let (size, at) = (memory.give("size", 7), memory.prop("at").unwrap());
        memory.set_f32(size, 7, 0, &[1.0; 3]);
        let mut out = Vec::new();
        let mut asked = |shape: Shape, first: PropId, space: u32| {
            memory.find(space, &shape, &[first], &[], &mut out);
            out.clone()
        };
        let line = |x: f64| Shape::Capsule { from: DVec3::new(x, 0.0, 39.0), to: DVec3::new(x, 1.0, 39.0), reach: 0.3 };
        let cube = |low: f64| Shape::Cube { low: DVec3::new(low, 2.0, 39.0), side: 1.0 };
        assert_eq!(asked(line(40.2), wide, 1), [7]);
        assert!(asked(line(40.4), wide, 1).is_empty());
        assert_eq!(asked(cube(39.9), wide, 1), [7]);
        assert!(asked(cube(40.1), wide, 1).is_empty());
        assert!(asked(line(0.0), wide, 2).is_empty());
        assert!(asked(line(5.0), size, 1).is_empty());
        assert!(asked(line(5.0), at, 1).is_empty());
        assert!(asked(Shape::Centers { at: DVec3::new(5.0, 2.0, 39.0), reach: 4.0 }, wide, 1).is_empty());
        assert_eq!(asked(Shape::Centers { at: DVec3::new(5.0, 2.0, 39.0), reach: 6.0 }, wide, 1), [7]);
    }

    #[test]
    fn a_rider_stands_where_its_carrier_takes_it() {
        let mut memory = world();
        stand(&mut memory, 5, 3, 0, [100.0, 2.0, -40.0], Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let carrier = memory.handle_of(5);
        stand(&mut memory, 9, 0, carrier, [0.0, 1.0, -2.0], Quat::IDENTITY);
        let place = memory.place(9).unwrap();
        assert_eq!(place.space, 3);
        for (is, was) in place.at.iter().zip([98.0, 3.0, -40.0]) {
            assert!((is - was).abs() < 1e-5, "{place:?}");
        }
        let at = memory.prop("at").unwrap();
        let mut found = Vec::new();
        let round = |x: f64, z: f64| Shape::Centers { at: DVec3::new(x, 3.0, z), reach: 0.5 };
        memory.find(3, &round(98.0, -40.0), &[at], &[], &mut found);
        assert_eq!(found, [9]);
        memory.set_at(5, [500.0, 2.0, 40.0]);
        memory.find(3, &round(498.0, 40.0), &[at], &[], &mut found);
        assert_eq!(found, [9]);
        memory.end(5);
        memory.find(3, &round(498.0, 40.0), &[at], &[], &mut found);
        assert!(found.is_empty());
        assert!(memory.place(9).is_none());
    }

    #[test]
    fn writes_are_told_once_and_physics_does_not_hear_its_own() {
        let mut memory = world();
        stand(&mut memory, 40, 1, 0, [1.0, 2.0, 3.0], Quat::IDENTITY);
        while memory.tell() > 0 {}
        let at = memory.prop("at").unwrap();
        let mut rows = Vec::new();
        memory.wrote_since(at, PHYSICS, &mut rows);
        assert!(rows.is_empty());
        memory.set_at(40, [-1.0, 2.0, 3.0]);
        memory.set_at(40, [-2.0, 2.0, 3.0]);
        assert_eq!(memory.tell(), 1);
        assert_eq!((memory.side(side::FOUND), memory.side(side::FOUND + 1)), (at.0, 40));
        assert_eq!(memory.tell(), 0);
        memory.wrote_since(at, PHYSICS, &mut rows);
        assert!(rows.is_empty());
        memory.wrote_since(at, DRAW, &mut rows);
        assert_eq!(rows, [40]);
        let (word, shift) = memory.mark_at(at, 40).unwrap();
        memory.arena[word] |= u32::from(mark::EVERY) << shift;
        memory.wrote_since(at, PHYSICS, &mut rows);
        assert_eq!(rows, [40]);
        assert_eq!(memory.place(40).unwrap().at, [-2.0, 2.0, 3.0]);
    }

    #[test]
    fn dirty_ranges_cover_each_write_and_join() {
        let mut memory = world();
        stand(&mut memory, 1, 1, 0, [0.0; 3], Quat::IDENTITY);
        let mut ranges = Vec::new();
        memory.take_dirty(&mut ranges);
        memory.take_dirty(&mut ranges);
        assert!(ranges.is_empty());
        memory.set_at(1, [9.0, 0.0, 0.0]);
        memory.take_dirty(&mut ranges);
        let at = memory.address(memory.prop("at").unwrap(), 1).unwrap();
        assert!(ranges.iter().any(|range| range.contains(&(at + 2)) && range.contains(&(at + 5))), "{ranges:?}");
    }

    #[test]
    fn rows_come_in_order_and_ended_things_leave() {
        let mut memory = world();
        for row in [70, 3, 33, 31] {
            stand(&mut memory, row, 1, 0, [f64::from(row), 0.0, 0.0], Quat::IDENTITY);
        }
        let at = memory.prop("at").unwrap();
        let mut rows = Vec::new();
        memory.rows_into(at, &mut rows);
        assert_eq!(rows, [3, 31, 33, 70]);
        memory.end(31);
        memory.rows_into(at, &mut rows);
        assert_eq!(rows, [3, 33, 70]);
        assert!(!memory.alive(31) && memory.alive(33));
    }

    #[test]
    fn the_page_and_the_engine_find_the_same_things_in_the_page_s_memory() {
        let text = include_str!("../tests/world.txt");
        let mut lines = text.lines();
        let mut numbers = || lines.next().unwrap().split(' ').map(|word| word.parse::<f64>().unwrap()).collect::<Vec<_>>();
        let sides = [side::NUMBERS, side::NAMES, side::VERSIONS, side::LISTED, side::STIRRED, side::QUEUE, side::FOUND, side::WORDS];
        assert_eq!(numbers(), sides.map(|at| at as f64));
        let words = numbers()[0] as u32;
        let told: Vec<u32> = numbers().into_iter().map(|word| word as u32).collect();
        let names = text.lines().nth(3).unwrap().replace(' ', "\n");
        let mut lines = text.lines().skip(4);
        let mut memory = Memory::default();
        memory.begin(words);
        assert!(memory.define(&told, &names));
        let pairs = |line: &str| {
            let words: Vec<u32> = line.split(' ').map(|word| word.parse().unwrap()).collect();
            words.chunks_exact(2).map(|pair| (pair[0] as usize, pair[1])).collect::<Vec<_>>()
        };
        for (at, word) in pairs(lines.next().unwrap()) {
            memory.put_side(at, word);
        }
        for (at, word) in pairs(lines.next().unwrap()) {
            memory.arena[at] = word;
        }
        let mut met = 0;
        for line in lines {
            let asked: Vec<f64> = line.split(' ').map(|word| word.parse().unwrap()).collect();
            let mut at = 1;
            let mut take = || {
                let count = asked[at] as usize;
                at += count + 1;
                asked[at - count..at].to_vec()
            };
            let (of, with, without, wanted) = (take(), take(), take(), take());
            let spot = |k: usize| DVec3::new(of[k], of[k + 1], of[k + 2]);
            let shape = match asked[0] as u32 {
                0 => Shape::Centers { at: spot(1), reach: of[4] },
                1 => Shape::Capsule { from: spot(1), to: spot(4), reach: of[7] },
                _ => Shape::Cube { low: spot(1), side: of[4] },
            };
            let ids = |of: Vec<f64>| of.into_iter().map(|id| PropId(id as u32)).collect::<Vec<_>>();
            let mut found = Vec::new();
            memory.find(of[0] as u32, &shape, &ids(with), &ids(without), &mut found);
            found.sort_unstable();
            let wanted: Vec<u32> = wanted.into_iter().map(|row| row as u32).collect();
            assert_eq!(found, wanted, "{line}");
            met += found.len();
        }
        assert!(met > 100);
    }
}
