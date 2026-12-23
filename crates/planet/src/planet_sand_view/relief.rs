use bevy::platform::hash::FixedHasher;
use jayzee_world::place::{CHUNK_MM, ChunkKey};
use jayzee_world::sand::{CELL_MM, CHUNK_CELLS, SandChunk};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

pub const TILE_CELLS: i32 = 16;
pub const TILE_MM: i32 = TILE_CELLS * CELL_MM;
const TILES: i32 = CHUNK_CELLS / TILE_CELLS;
const SIDE: usize = CHUNK_CELLS as usize;
const AVERAGED_MAX: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub face: u8,
    pub low: [f64; 2],
    pub high: [f64; 2],
}

impl Rect {
    pub fn grown(self, by: f64) -> Rect {
        Rect { low: self.low.map(|c| c - by), high: self.high.map(|c| c + by), ..self }
    }

    pub fn meets(&self, other: &Rect) -> bool {
        self.face == other.face && (0..2).all(|axis| self.low[axis] <= other.high[axis] && other.low[axis] <= self.high[axis])
    }

    pub fn of_chunk(key: ChunkKey) -> Rect {
        let corner = key.origin();
        let low = [f64::from(corner.u), f64::from(corner.v)];
        Rect { face: key.face, low, high: low.map(|c| c + f64::from(CHUNK_MM)) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    mm: Vec<f32>,
    tiles: [u16; TILES as usize],
}

impl Sheet {
    fn new(mm: Vec<f32>) -> Sheet {
        let mut tiles = [0; TILES as usize];
        for (index, _) in mm.iter().enumerate().filter(|(_, delta)| **delta != 0.0) {
            tiles[index / SIDE / TILE_CELLS as usize] |= 1 << (index % SIDE / TILE_CELLS as usize);
        }
        Sheet { mm, tiles }
    }

    fn flat() -> Sheet {
        Sheet { mm: vec![0.0; SIDE * SIDE], tiles: [0; TILES as usize] }
    }

    pub fn of(chunk: &SandChunk) -> Option<Sheet> {
        let deltas = chunk.deltas();
        deltas.iter().any(|delta| *delta != 0).then(|| Sheet::new(deltas.into_iter().map(f32::from).collect()))
    }

    fn at(&self, i: i32, j: i32) -> f32 {
        self.mm[(j * CHUNK_CELLS + i) as usize]
    }

    fn marked(&self, ti: i32, tj: i32) -> bool {
        self.tiles[tj as usize] >> ti & 1 == 1
    }

    pub fn dug_tiles(&self) -> impl Iterator<Item = [i32; 2]> + '_ {
        (0..TILES).flat_map(move |tj| (0..TILES).filter(move |ti| self.marked(*ti, tj)).map(move |ti| [ti, tj]))
    }
}

pub type Sheets = HashMap<ChunkKey, Arc<Sheet>, FixedHasher>;

pub fn tile_rect(key: ChunkKey, [ti, tj]: [i32; 2]) -> Rect {
    let corner = key.origin();
    let low = [f64::from(corner.u + ti * TILE_MM), f64::from(corner.v + tj * TILE_MM)];
    Rect { face: key.face, low, high: low.map(|c| c + f64::from(TILE_MM)) }
}

pub struct Sampler<'a> {
    over: Option<&'a Sheets>,
    under: &'a Sheets,
    last: Cell<Option<(ChunkKey, Option<&'a Sheet>)>>,
}

impl<'a> Sampler<'a> {
    pub fn new(over: Option<&'a Sheets>, under: &'a Sheets) -> Sampler<'a> {
        Sampler { over, under, last: Cell::new(None) }
    }

    fn sheet(&self, key: ChunkKey) -> Option<&'a Sheet> {
        if let Some((_, sheet)) = self.last.get().filter(|(last, _)| *last == key) {
            return sheet;
        }
        let sheet = self.over.and_then(|over| over.get(&key)).or_else(|| self.under.get(&key)).map(|sheet| &**sheet);
        self.last.set(Some((key, sheet)));
        sheet
    }

    fn cell(&self, face: u8, i: i32, j: i32) -> f64 {
        let key = ChunkKey { face, i: i.div_euclid(CHUNK_CELLS), j: j.div_euclid(CHUNK_CELLS) };
        self.sheet(key).map_or(0.0, |sheet| f64::from(sheet.at(i.rem_euclid(CHUNK_CELLS), j.rem_euclid(CHUNK_CELLS))))
    }

    pub fn delta_mm(&self, face: u8, u: f64, v: f64) -> f64 {
        let cell_mm = f64::from(CELL_MM);
        let span = 2.0 * cell_mm;
        let twice = [u, v].map(|mm| 2.0 * mm - cell_mm);
        let low = twice.map(|at| (at / span).floor());
        let [right, up] = [twice[0] - low[0] * span, twice[1] - low[1] * span];
        let (i, j) = (low[0] as i32, low[1] as i32);
        let corners = [self.cell(face, i, j), self.cell(face, i + 1, j), self.cell(face, i, j + 1), self.cell(face, i + 1, j + 1)];
        if corners == [0.0; 4] {
            return 0.0;
        }
        let near = corners[0] * (span - right) + corners[1] * right;
        let far = corners[2] * (span - right) + corners[3] * right;
        (near * (span - up) + far * up) / (span * span)
    }

    pub fn averaged_mm(&self, face: u8, u: f64, v: f64, width_mm: f64) -> f64 {
        let count = ((width_mm / f64::from(CELL_MM)).ceil() as i32).clamp(1, AVERAGED_MAX);
        if count == 1 {
            return self.delta_mm(face, u, v);
        }
        let step = width_mm / f64::from(count);
        let away = |n: i32| (f64::from(n) + 0.5) * step - width_mm / 2.0;
        let sum: f64 = (0..count).flat_map(|b| (0..count).map(move |a| (a, b))).map(|(a, b)| self.delta_mm(face, u + away(a), v + away(b))).sum();
        sum / f64::from(count * count)
    }

    pub fn moved_within(&self, rect: &Rect) -> bool {
        let cell_mm = f64::from(CELL_MM);
        let low = rect.low.map(|mm| (mm / cell_mm - 0.5).ceil() as i32);
        let high = rect.high.map(|mm| (mm / cell_mm - 0.5).floor() as i32);
        let tiles = |axis: usize| low[axis].div_euclid(TILE_CELLS)..=high[axis].div_euclid(TILE_CELLS);
        tiles(1).any(|tj| {
            tiles(0).any(|ti| {
                let key = ChunkKey { face: rect.face, i: ti.div_euclid(TILES), j: tj.div_euclid(TILES) };
                let (inside_i, inside_j) = (ti.rem_euclid(TILES), tj.rem_euclid(TILES));
                let Some(sheet) = self.sheet(key).filter(|sheet| sheet.marked(inside_i, inside_j)) else { return false };
                let span = |tile: i32, inside: i32, axis: usize| {
                    let first = tile * TILE_CELLS;
                    let clip = |cell: i32| cell - first + inside * TILE_CELLS;
                    clip(low[axis].max(first))..=clip(high[axis].min(first + TILE_CELLS - 1))
                };
                span(tj, inside_j, 1).any(|j| span(ti, inside_i, 0).any(|i| sheet.at(i, j) != 0.0))
            })
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Blend {
    start_s: f64,
    duration_s: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Relief {
    to: Sheets,
    from: Sheets,
    blend: Blend,
    coming_s: Option<f64>,
}

impl Relief {
    pub fn waiting(&self) -> bool {
        self.coming_s.is_some()
    }

    pub fn ripe(&self, now_s: f64) -> bool {
        self.waiting() && self.share(now_s) >= 1.0
    }

    pub fn land(&mut self, now_s: f64) {
        if let Some(duration_s) = self.coming_s.take() {
            self.blend = Blend { start_s: now_s, duration_s };
        }
    }

    pub fn hollow_mm(&self, face: u8, i: i32, j: i32) -> f32 {
        let key = ChunkKey { face, i: i.div_euclid(CHUNK_CELLS), j: j.div_euclid(CHUNK_CELLS) };
        let (i, j) = (i.rem_euclid(CHUNK_CELLS), j.rem_euclid(CHUNK_CELLS));
        [&self.to, &self.from].into_iter().filter_map(|sheets| sheets.get(&key)).map(|sheet| sheet.at(i, j)).fold(0.0, f32::min)
    }

    pub fn hollows(&self, key: ChunkKey) -> Vec<([i32; 2], f32)> {
        let tiles: BTreeSet<[i32; 2]> = [&self.to, &self.from].into_iter().filter_map(|sheets| sheets.get(&key)).flat_map(|sheet| sheet.dug_tiles()).collect();
        tiles
            .into_iter()
            .flat_map(|[ti, tj]| (0..TILE_CELLS * TILE_CELLS).map(move |n| [ti * TILE_CELLS + n % TILE_CELLS, tj * TILE_CELLS + n / TILE_CELLS]))
            .map(|[i, j]| ([i, j], self.hollow_mm(key.face, key.i * CHUNK_CELLS + i, key.j * CHUNK_CELLS + j)))
            .filter(|(_, hollow)| *hollow < 0.0)
            .collect()
    }

    pub fn share(&self, now_s: f64) -> f32 {
        if self.blend.duration_s <= 0.0 {
            return 1.0;
        }
        ((now_s - self.blend.start_s) / self.blend.duration_s).clamp(0.0, 1.0) as f32
    }

    pub fn moving(&self) -> bool {
        !self.from.is_empty()
    }

    pub fn is_flat(&self) -> bool {
        self.to.is_empty() && self.from.is_empty()
    }

    pub fn before(&self) -> Sampler<'_> {
        Sampler::new(Some(&self.from), &self.to)
    }

    pub fn after(&self) -> Sampler<'_> {
        Sampler::new(None, &self.to)
    }

    pub fn dug_rects(&self) -> impl Iterator<Item = Rect> + '_ {
        self.to.iter().chain(&self.from).flat_map(|(key, sheet)| sheet.dug_tiles().map(|tile| tile_rect(*key, tile)))
    }

    pub fn finish(&mut self, now_s: f64) -> bool {
        let done = self.moving() && !self.waiting() && self.share(now_s) >= 1.0;
        if done {
            self.from.clear();
        }
        done
    }

    pub fn aim(&mut self, targets: Vec<(ChunkKey, Option<Sheet>)>, duration_s: f64) -> Vec<ChunkKey> {
        assert!(!self.waiting(), "the relief is aimed again before the last aim was drawn");
        let fresh: Vec<_> = targets.into_iter().filter(|(key, sheet)| self.to.get(key).map(|old| &**old) != sheet.as_ref()).collect();
        if fresh.is_empty() {
            return Vec::new();
        }
        self.from.clear();
        let mut changed = Vec::with_capacity(fresh.len());
        for (key, sheet) in fresh {
            let old = match sheet {
                Some(sheet) => self.to.insert(key, Arc::new(sheet)),
                None => self.to.remove(&key),
            };
            self.from.insert(key, old.unwrap_or_else(|| Arc::new(Sheet::flat())));
            changed.push(key);
        }
        self.coming_s = Some(duration_s);
        changed
    }
}
