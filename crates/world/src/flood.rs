use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::clock::WorldClock;
use crate::place::{ChunkKey, Ground, Place};
use crate::sand::{CHUNK_CELLS, Cell, OFF_FACE_MM, Sand};
use crate::state::LivingWorld;
use crate::{sea, tide};

pub const SEARCH_CELLS: usize = 4096;
const BESIDE: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Joined,
    Closed,
    TooFar,
}

fn search(sand: &Sand, ground: &dyn Ground, level: i32, from: Cell) -> (Verdict, Vec<Cell>) {
    let bed = |cell: Cell| if cell.on_face() { ground.height_mm(cell.centre()) } else { OFF_FACE_MM };
    let start = bed(from);
    let mut wet = vec![from];
    if start == OFF_FACE_MM {
        return (Verdict::Closed, wet);
    }
    if start < level {
        return (Verdict::Joined, wet);
    }
    let mut seen = BTreeSet::from([from]);
    let mut open = BinaryHeap::from([Reverse((start, from))]);
    let mut visited = 0;
    while let Some(Reverse((_, cell))) = open.pop() {
        if visited == SEARCH_CELLS {
            return (Verdict::TooFar, wet);
        }
        visited += 1;
        for (di, dj) in BESIDE {
            let next = cell.moved(di, dj);
            if !seen.insert(next) {
                continue;
            }
            let floor = bed(next);
            if floor == OFF_FACE_MM || floor + sand.cell_delta_mm(next) >= level {
                continue;
            }
            if floor < level {
                return (Verdict::Joined, wet);
            }
            wet.push(next);
            open.push(Reverse((floor, next)));
        }
    }
    (Verdict::Closed, wet)
}

pub fn water_mm(sand: &Sand, ground: &dyn Ground, clock: WorldClock, at: Place) -> Option<i32> {
    let level = tide::level_mm(clock);
    let floor = ground.height_mm(at);
    if floor == OFF_FACE_MM || floor + sand.delta_mm(at) >= level {
        return None;
    }
    let joined = floor < level || search(sand, ground, level, Cell::of(at)).0 == Verdict::Joined;
    joined.then_some(level)
}

pub fn surface_mm(world: &LivingWorld, ground: &dyn Ground, at: Place) -> Option<i32> {
    let floor = ground.height_mm(at);
    if floor != OFF_FACE_MM && floor < tide::level_mm(world.clock) {
        return Some(sea::height_mm(world.clock, world.front, at));
    }
    water_mm(&world.sand, ground, world.clock, at)
}

pub fn pools(sand: &Sand, ground: &dyn Ground, clock: WorldClock, key: ChunkKey) -> Vec<(u8, u8)> {
    let Some(chunk) = sand.chunk(key) else { return Vec::new() };
    let level = tide::level_mm(clock);
    let mut known: BTreeMap<Cell, bool> = BTreeMap::new();
    let mut pools = Vec::new();
    for (index, &delta) in chunk.deltas().iter().enumerate() {
        if delta >= 0 {
            continue;
        }
        let (i, j) = (index as i32 % CHUNK_CELLS, index as i32 / CHUNK_CELLS);
        let cell = Cell { face: key.face, j: key.j * CHUNK_CELLS + j, i: key.i * CHUNK_CELLS + i };
        let joined = match known.get(&cell) {
            Some(&joined) => joined,
            None => {
                let floor = ground.height_mm(cell.centre());
                if floor < level || floor + i32::from(delta) >= level {
                    continue;
                }
                let (verdict, wet) = search(sand, ground, level, cell);
                if verdict == Verdict::TooFar {
                    known.insert(cell, false);
                } else {
                    known.extend(wet.into_iter().map(|c| (c, verdict == Verdict::Joined)));
                }
                verdict == Verdict::Joined
            }
        };
        if joined {
            pools.push((i as u8, j as u8));
        }
    }
    pools
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Beach(i32);

    impl Ground for Beach {
        fn height_mm(&self, at: Place) -> i32 {
            self.0 + (at.u - 10_000) / 20
        }
    }

    fn at(u: i32) -> Place {
        Place { face: 0, u, v: 10_000 }
    }

    fn deepen(sand: &mut Sand, ground: &dyn Ground, u: i32) {
        for _ in 0..4 {
            sand.dig(ground, at(u), 500, 900);
        }
    }

    #[test]
    fn a_hole_fills_only_when_a_trench_joins_it_to_the_sea() {
        let clock = WorldClock { seed: 3, tick: 100 };
        let level = tide::level_mm(clock);
        let beach = Beach(level);
        let mut sand = Sand::new();
        assert_eq!(water_mm(&sand, &beach, clock, at(9_000)), Some(level));
        assert_eq!(water_mm(&sand, &beach, clock, at(13_000)), None);
        deepen(&mut sand, &beach, 13_000);
        assert!(sand.height_mm(&beach, at(13_000)) < level);
        assert_eq!(water_mm(&sand, &beach, clock, at(13_000)), None);
        assert!(pools(&sand, &beach, clock, at(13_000).chunk()).is_empty());
        for u in (9_700..13_000).step_by(300) {
            deepen(&mut sand, &beach, u);
        }
        assert_eq!(water_mm(&sand, &beach, clock, at(13_000)), Some(level));
        let cell = Cell::of(at(13_000));
        assert!(pools(&sand, &beach, clock, at(13_000).chunk()).contains(&(cell.i as u8, cell.j as u8)));
    }

    #[test]
    fn the_drawn_pools_are_the_places_where_a_walker_finds_water() {
        let clock = WorldClock { seed: 3, tick: 100 };
        let level = tide::level_mm(clock);
        let beach = Beach(level);
        let mut sand = Sand::new();
        for u in (9_700..13_300).step_by(300) {
            deepen(&mut sand, &beach, u);
        }
        deepen(&mut sand, &beach, 20_000);
        let drawn = pools(&sand, &beach, clock, at(13_000).chunk());
        assert!(!drawn.is_empty());
        let mut compared = 0;
        for j in 60..100 {
            for i in 80..190 {
                let cell = Cell { face: 0, j, i };
                let floor = beach.height_mm(cell.centre());
                if floor < level || sand.cell_delta_mm(cell) >= 0 || (floor + sand.cell_delta_mm(cell) - level).abs() < 20 {
                    continue;
                }
                compared += 1;
                let wet = water_mm(&sand, &beach, clock, cell.centre()).is_some();
                assert_eq!(wet, drawn.contains(&(i as u8, j as u8)), "{cell:?}");
            }
        }
        assert!(compared > 100, "{compared}");
    }

    #[test]
    fn an_endless_trench_costs_a_bounded_search() {
        struct Plain(std::cell::Cell<usize>, i32);
        impl Ground for Plain {
            fn height_mm(&self, _: Place) -> i32 {
                self.0.set(self.0.get() + 1);
                self.1
            }
        }
        let clock = WorldClock { seed: 3, tick: 100 };
        let plain = Plain(std::cell::Cell::new(0), tide::level_mm(clock) + 50);
        let mut sand = Sand::new();
        for u in (2_000..90_000).step_by(400) {
            for v in [9_200, 10_000, 10_800] {
                sand.dig(&plain, Place { face: 0, u, v }, 800, 900);
            }
        }
        plain.0.set(0);
        assert_eq!(water_mm(&sand, &plain, clock, at(45_000)), None);
        let probes = plain.0.get();
        assert!(probes <= SEARCH_CELLS * 4 + 2, "{probes}");
    }
}
