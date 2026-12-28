use std::collections::{BTreeMap, BTreeSet};

use crate::hash::Fnv;
use crate::place::{CHUNK_MM, ChunkKey, Ground, Place};

pub const CELL_MM: i32 = 125;
pub const CHUNK_CELLS: i32 = CHUNK_MM / CELL_MM;
pub const DEPTH_MAX_MM: i32 = 1300;
pub const HEAP_MAX_MM: i32 = 1450;
pub const RADIUS_MIN_MM: i32 = 190;
pub const RADIUS_MAX_MM: i32 = 1600;
pub const OFF_FACE_MM: i32 = i32::MIN;
pub const DRY_REPOSE_MM: i32 = 66;
pub const WET_REPOSE_MM: i32 = 38;
pub const DAMP_REPOSE_MM: i32 = 145;
const CRUST_MM: i32 = 20;
const CRUST_BAND_MM: i32 = 60;
pub const HIGH_WATER_MM: i32 = 380;
const DAMP_BAND_MM: i32 = 128;
const SLOPE_GRIP_MM: i32 = 16;
pub const TILES_PER_SETTLE: usize = 96;
const PASSES: usize = 3;
const FLOOR_TILES_MAX: usize = 4096;
const FACE_MAX_MM: i32 = 2_000_000_000;
const DECODED_MAX_MM: i32 = 8000;
const TILE: i32 = 16;
const TILE_CELLS: usize = 256;
const WINDOW: usize = 18;
const UNKNOWN: i32 = i32::MAX;
const AROUND: [(i32, i32); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    pub face: u8,
    pub j: i32,
    pub i: i32,
}

impl Cell {
    pub fn of(at: Place) -> Cell {
        Cell { face: at.face, j: at.v.div_euclid(CELL_MM), i: at.u.div_euclid(CELL_MM) }
    }

    pub fn centre(&self) -> Place {
        Place { face: self.face, u: self.i * CELL_MM + CELL_MM / 2, v: self.j * CELL_MM + CELL_MM / 2 }
    }

    pub fn moved(&self, di: i32, dj: i32) -> Cell {
        Cell { face: self.face, j: self.j + dj, i: self.i + di }
    }

    pub fn on_face(&self) -> bool {
        let last = FACE_MAX_MM / CELL_MM;
        (0..last).contains(&self.i) && (0..last).contains(&self.j)
    }

    fn chunk(&self) -> ChunkKey {
        ChunkKey { face: self.face, i: self.i.div_euclid(CHUNK_CELLS), j: self.j.div_euclid(CHUNK_CELLS) }
    }

    fn tile(&self) -> TileKey {
        TileKey { face: self.face, j: self.j.div_euclid(TILE), i: self.i.div_euclid(TILE) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TileKey {
    face: u8,
    j: i32,
    i: i32,
}

impl TileKey {
    fn corner(&self) -> Cell {
        Cell { face: self.face, j: self.j * TILE, i: self.i * TILE }
    }

    fn of(key: ChunkKey, index: u8) -> TileKey {
        TileKey { face: key.face, j: key.j * TILE + i32::from(index >> 4), i: key.i * TILE + i32::from(index & 15) }
    }

    fn home(&self) -> (ChunkKey, u8) {
        let corner = self.corner();
        (corner.chunk(), place_in(corner.i.rem_euclid(CHUNK_CELLS), corner.j.rem_euclid(CHUNK_CELLS)).0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Marks([u64; 4]);

impl Marks {
    fn any(&self) -> bool {
        self.0 != [0; 4]
    }

    fn has(&self, index: u8) -> bool {
        (self.0[usize::from(index >> 6)] >> (index & 63)) & 1 == 1
    }

    fn put(&mut self, index: u8) {
        self.0[usize::from(index >> 6)] |= 1 << (index & 63);
    }

    fn pop(&mut self) -> Option<u8> {
        let (n, word) = self.0.iter_mut().enumerate().find(|(_, word)| **word != 0)?;
        let bit = word.trailing_zeros();
        *word &= *word - 1;
        Some((n as u32 * 64 + bit) as u8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Tile {
    cells: [i16; TILE_CELLS],
    used: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SandChunk {
    tiles: BTreeMap<u8, Box<Tile>>,
    due: Marks,
    next: Marks,
}

fn place_in(i: i32, j: i32) -> (u8, usize) {
    ((((j >> 4) << 4) | (i >> 4)) as u8, (((j & 15) << 4) | (i & 15)) as usize)
}

impl SandChunk {
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && !self.awake()
    }

    pub fn awake(&self) -> bool {
        self.due.any() || self.next.any()
    }

    pub fn delta(&self, i: i32, j: i32) -> i32 {
        let (tile, cell) = place_in(i, j);
        self.tiles.get(&tile).map_or(0, |t| i32::from(t.cells[cell]))
    }

    pub fn deltas(&self) -> Vec<i16> {
        let mut all = vec![0; (CHUNK_CELLS * CHUNK_CELLS) as usize];
        for (&index, tile) in &self.tiles {
            let (left, top) = (usize::from(index & 15) * 16, usize::from(index >> 4) * 16);
            for (row, cells) in tile.cells.chunks_exact(16).enumerate() {
                let start = (top + row) * CHUNK_CELLS as usize + left;
                all[start..start + 16].copy_from_slice(cells);
            }
        }
        all
    }

    pub fn volume_mm(&self) -> i64 {
        self.tiles.values().flat_map(|t| t.cells.iter()).map(|&d| i64::from(d)).sum()
    }

    pub fn hash(&self) -> u64 {
        let mut hash = Fnv::default();
        for (&index, tile) in &self.tiles {
            hash.bytes(&[index]);
            for cell in tile.cells {
                hash.bytes(&cell.to_le_bytes());
            }
        }
        for word in self.due.0.into_iter().chain(self.next.0) {
            hash.u64(word);
        }
        hash.0
    }

    fn set(&mut self, i: i32, j: i32, value: i16) {
        let (index, cell) = place_in(i, j);
        if value == 0 && !self.tiles.contains_key(&index) {
            return;
        }
        let tile = self.tiles.entry(index).or_insert_with(|| Box::new(Tile { cells: [0; TILE_CELLS], used: 0 }));
        tile.used = tile.used + u16::from(value != 0) - u16::from(tile.cells[cell] != 0);
        tile.cells[cell] = value;
        if tile.used == 0 {
            self.tiles.remove(&index);
        }
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.push(u8::from(self.due.any()) | (u8::from(self.next.any()) << 1));
        for marks in [self.due, self.next].iter().filter(|marks| marks.any()) {
            out.extend(marks.0.iter().flat_map(|word| word.to_le_bytes()));
        }
        out.extend_from_slice(&(self.tiles.len() as u16).to_le_bytes());
        for (&index, tile) in &self.tiles {
            out.push(index);
            let mut still = 0;
            for k in 0..TILE_CELLS {
                let change = i32::from(tile.cells[k]) - guess(&tile.cells, k);
                if change == 0 {
                    still += 1;
                    continue;
                }
                put_run(out, &mut still);
                put_number(out, ((change << 1) ^ (change >> 31)) as u32);
            }
            put_run(out, &mut still);
        }
    }

    pub fn decode(input: &mut &[u8]) -> Option<SandChunk> {
        let flags = take_byte(input).filter(|&flags| flags < 4)?;
        let due = take_marks(input, flags & 1 == 1)?;
        let next = take_marks(input, flags & 2 == 2)?;
        let count = u16::from_le_bytes([take_byte(input)?, take_byte(input)?]);
        let mut tiles = BTreeMap::new();
        let mut last = -1;
        for _ in 0..count {
            let index = take_byte(input)?;
            if i32::from(index) <= last {
                return None;
            }
            last = i32::from(index);
            let mut cells = [0; TILE_CELLS];
            let mut k = 0;
            while k < TILE_CELLS {
                let code = take_number(input)?;
                if code == 0 {
                    let end = k + usize::from(take_byte(input)?) + 1;
                    if end > TILE_CELLS {
                        return None;
                    }
                    while k < end {
                        cells[k] = guess(&cells, k) as i16;
                        k += 1;
                    }
                    continue;
                }
                let value = guess(&cells, k) + ((code >> 1) as i32 ^ -((code & 1) as i32));
                if !(-DEPTH_MAX_MM..=DECODED_MAX_MM).contains(&value) {
                    return None;
                }
                cells[k] = value as i16;
                k += 1;
            }
            let used = cells.iter().filter(|&&c| c != 0).count() as u16;
            if used == 0 {
                return None;
            }
            tiles.insert(index, Box::new(Tile { cells, used }));
        }
        Some(SandChunk { tiles, due, next })
    }
}

fn guess(cells: &[i16; TILE_CELLS], k: usize) -> i32 {
    match k {
        0 => 0,
        _ if k % 16 == 0 => i32::from(cells[k - 16]),
        _ => i32::from(cells[k - 1]),
    }
}

fn put_run(out: &mut Vec<u8>, still: &mut usize) {
    if *still > 0 {
        out.extend_from_slice(&[0, (*still - 1) as u8]);
        *still = 0;
    }
}

fn put_number(out: &mut Vec<u8>, mut value: u32) {
    while value > 127 {
        out.push(value as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}

fn take_byte(input: &mut &[u8]) -> Option<u8> {
    let (&head, tail) = input.split_first()?;
    *input = tail;
    Some(head)
}

fn take_marks(input: &mut &[u8], held: bool) -> Option<Marks> {
    let mut marks = Marks::default();
    if held {
        for word in &mut marks.0 {
            let (bytes, tail) = input.split_first_chunk::<8>()?;
            *word = u64::from_le_bytes(*bytes);
            *input = tail;
        }
    }
    (marks.any() == held).then_some(marks)
}

fn take_number(input: &mut &[u8]) -> Option<u32> {
    let mut value = 0;
    for shift in [0, 7, 14] {
        let byte = take_byte(input)?;
        value |= u32::from(byte & 127) << shift;
        if byte < 128 {
            return Some(value);
        }
    }
    None
}

#[derive(Clone, Debug, Default)]
struct Floors(BTreeMap<TileKey, Box<[i32; TILE_CELLS]>>);

impl Floors {
    fn at(&mut self, ground: &dyn Ground, cell: Cell) -> i32 {
        if !cell.on_face() {
            return OFF_FACE_MM;
        }
        let known = self.0.entry(cell.tile()).or_insert_with(|| Box::new([UNKNOWN; TILE_CELLS]));
        let slot = &mut known[(((cell.j & 15) << 4) | (cell.i & 15)) as usize];
        if *slot == UNKNOWN {
            *slot = ground.height_mm(cell.centre());
        }
        *slot
    }
}

pub fn repose_mm(top_mm: i32, moved_mm: i32, diagonal: bool) -> i32 {
    let above = top_mm.saturating_sub(HIGH_WATER_MM).clamp(0, DAMP_BAND_MM);
    let under_the_crust = (-moved_mm - CRUST_MM).clamp(0, CRUST_BAND_MM);
    let drained = DRY_REPOSE_MM + (DAMP_REPOSE_MM - DRY_REPOSE_MM) * under_the_crust / CRUST_BAND_MM;
    let beside = WET_REPOSE_MM + (drained - WET_REPOSE_MM) * above / DAMP_BAND_MM;
    if diagonal { beside * 362 / 256 } else { beside }
}

pub fn dig_reach_mm(radius_mm: i32) -> i32 {
    radius_mm.clamp(RADIUS_MIN_MM, RADIUS_MAX_MM) * 9 / 4
}

fn pace(excess: i32) -> i32 {
    ((excess + 11) / 12).max(((excess + 1) / 2).min(4))
}

fn room(delta: i32, upward: bool) -> i32 {
    if upward { (HEAP_MAX_MM - delta).max(0) } else { (delta + DEPTH_MAX_MM).max(0) }
}

fn slot(x: i32, y: i32) -> usize {
    (y + 1) as usize * WINDOW + (x + 1) as usize
}

#[derive(Clone, Debug, Default)]
pub struct Sand {
    chunks: BTreeMap<ChunkKey, SandChunk>,
    awake: BTreeSet<ChunkKey>,
    touched: BTreeSet<ChunkKey>,
    floors: Floors,
}

impl PartialEq for Sand {
    fn eq(&self, other: &Sand) -> bool {
        self.chunks == other.chunks
    }
}

impl Eq for Sand {}

impl Sand {
    pub fn new() -> Sand {
        Sand::default()
    }

    pub fn chunk(&self, key: ChunkKey) -> Option<&SandChunk> {
        self.chunks.get(&key)
    }

    pub fn chunks(&self) -> impl Iterator<Item = (&ChunkKey, &SandChunk)> {
        self.chunks.iter()
    }

    pub fn adopt(&mut self, key: ChunkKey, chunk: SandChunk) {
        if chunk.awake() {
            self.awake.insert(key);
        } else {
            self.awake.remove(&key);
        }
        if chunk.is_empty() {
            self.chunks.remove(&key);
        } else {
            self.chunks.insert(key, chunk);
        }
        self.touched.insert(key);
    }

    pub fn changed(&mut self) -> Vec<ChunkKey> {
        std::mem::take(&mut self.touched).into_iter().collect()
    }

    pub fn at_rest(&self) -> bool {
        self.awake.is_empty()
    }

    pub fn volume_mm(&self) -> i64 {
        self.chunks.values().map(SandChunk::volume_mm).sum()
    }

    pub fn hash(&self) -> u64 {
        let mut hash = Fnv::default();
        for (key, chunk) in &self.chunks {
            hash.bytes(&[key.face]).i32(key.i).i32(key.j).u64(chunk.hash());
        }
        hash.0
    }

    pub fn cell_delta_mm(&self, cell: Cell) -> i32 {
        self.chunks.get(&cell.chunk()).map_or(0, |c| c.delta(cell.i.rem_euclid(CHUNK_CELLS), cell.j.rem_euclid(CHUNK_CELLS)))
    }

    pub fn delta_mm(&self, at: Place) -> i32 {
        if self.chunks.is_empty() {
            return 0;
        }
        let across = |mm: i32| {
            let twice = 2 * i64::from(mm) - i64::from(CELL_MM);
            let span = 2 * i64::from(CELL_MM);
            (twice.div_euclid(span) as i32, twice.rem_euclid(span))
        };
        let ((i, right), (j, up)) = (across(at.u), across(at.v));
        let span = 2 * i64::from(CELL_MM);
        let mut sum = 0;
        for (dj, tall) in [(0, span - up), (1, up)] {
            for (di, wide) in [(0, span - right), (1, right)] {
                let cell = Cell { face: at.face, j: j + dj, i: i + di };
                sum += i64::from(self.cell_delta_mm(cell)) * wide * tall;
            }
        }
        (sum + span * span / 2).div_euclid(span * span) as i32
    }

    pub fn height_mm(&self, ground: &dyn Ground, at: Place) -> i32 {
        match ground.height_mm(at) {
            OFF_FACE_MM => OFF_FACE_MM,
            floor => floor + self.delta_mm(at),
        }
    }

    pub fn dig(&mut self, ground: &dyn Ground, at: Place, radius_mm: i32, depth_mm: i32) {
        if depth_mm == 0 || !Cell::of(at).on_face() {
            return;
        }
        let radius = radius_mm.clamp(RADIUS_MIN_MM, RADIUS_MAX_MM);
        let depth = i64::from(depth_mm.clamp(-DEPTH_MAX_MM, DEPTH_MAX_MM).abs());
        let down = depth_mm > 0;
        let outside = dig_reach_mm(radius);
        let (inner, outer) = (i64::from(radius) * i64::from(radius), i64::from(outside) * i64::from(outside));
        let reach = outside / CELL_MM + 1;
        let middle = Cell::of(at);
        let mut core: Vec<(Cell, i64)> = Vec::new();
        let mut rim: Vec<(Cell, i64, i64)> = Vec::new();
        for dj in -reach..=reach {
            for di in -reach..=reach {
                let cell = middle.moved(di, dj);
                if !cell.on_face() {
                    continue;
                }
                let away = cell.centre().distance2(&at);
                if away > outer || self.floors.at(ground, cell) == OFF_FACE_MM {
                    continue;
                }
                let delta = self.cell_delta_mm(cell);
                if away <= inner {
                    let out = away * 1024 / inner;
                    let bowl = 1024 - ((out * out) >> 10);
                    let share = ((depth * bowl) >> 10).min(i64::from(room(delta, !down)));
                    if share > 0 {
                        core.push((cell, share));
                    }
                } else {
                    let near = 1024 - (away - inner) * 1024 / (outer - inner);
                    let heaped = (((near * near) >> 10) * near) >> 10;
                    rim.push((cell, ((heaped * (1024 - near)) >> 8) + 1, i64::from(room(delta, down))));
                }
            }
        }
        let total: i64 = core.iter().map(|c| c.1).sum();
        let weights: i64 = rim.iter().map(|r| r.1).sum();
        let (mut left, mut seen, mut before) = (total, 0, 0);
        let mut gifts: Vec<i64> = Vec::with_capacity(rim.len());
        for &(_, weight, space) in &rim {
            seen += weight;
            let until = total * seen / weights;
            let gift = (until - before).min(space);
            before = until;
            left -= gift;
            gifts.push(gift);
        }
        for (gift, &(_, _, space)) in gifts.iter_mut().zip(&rim) {
            let more = (space - *gift).min(left);
            *gift += more;
            left -= more;
        }
        for (_, share) in core.iter_mut().rev() {
            let back = (*share).min(left);
            *share -= back;
            left -= back;
        }
        let sign = if down { 1 } else { -1 };
        for (cell, share) in core {
            self.add(cell, -sign * share as i32);
        }
        for (&(cell, _, _), gift) in rim.iter().zip(gifts) {
            self.add(cell, sign * gift as i32);
        }
    }

    pub fn settle(&mut self, ground: &dyn Ground) -> usize {
        self.settle_tiles(ground).0
    }

    fn settle_tiles(&mut self, ground: &dyn Ground) -> (usize, usize) {
        let (mut moved, mut visited, mut rounds) = (0, 0, 0);
        let mut flows: Vec<(Cell, i32)> = Vec::new();
        while visited < TILES_PER_SETTLE {
            if !self.awake.iter().any(|key| self.chunks.get(key).is_some_and(|chunk| chunk.due.any())) {
                if rounds == PASSES || self.awake.is_empty() {
                    break;
                }
                self.begin_round();
                rounds += 1;
            }
            let batch = self.batch(TILES_PER_SETTLE - visited);
            visited += batch.len();
            for tile in batch {
                moved += self.spill(ground, tile, &mut flows);
            }
            for (cell, by) in flows.drain(..) {
                self.add(cell, by);
            }
        }
        if self.awake.is_empty() || self.floors.0.len() > FLOOR_TILES_MAX {
            self.floors.0.clear();
        }
        (moved, visited)
    }

    fn begin_round(&mut self) {
        for key in &self.awake {
            if let Some(chunk) = self.chunks.get_mut(key) {
                chunk.due = std::mem::take(&mut chunk.next);
                self.touched.insert(*key);
            }
        }
    }

    fn batch(&mut self, most: usize) -> Vec<TileKey> {
        let mut batch = Vec::new();
        let awake: Vec<ChunkKey> = self.awake.iter().copied().collect();
        for key in awake {
            if batch.len() == most {
                break;
            }
            let Some(chunk) = self.chunks.get_mut(&key) else {
                self.awake.remove(&key);
                continue;
            };
            while batch.len() < most {
                let Some(index) = chunk.due.pop() else { break };
                batch.push(TileKey::of(key, index));
                self.touched.insert(key);
            }
            if !chunk.awake() {
                self.awake.remove(&key);
            }
            if chunk.is_empty() {
                self.chunks.remove(&key);
            }
        }
        batch
    }

    fn wake(&mut self, tile: TileKey) {
        if !tile.corner().on_face() {
            return;
        }
        let (key, index) = tile.home();
        let chunk = self.chunks.entry(key).or_default();
        if !chunk.due.has(index) {
            chunk.next.put(index);
        }
        self.awake.insert(key);
        self.touched.insert(key);
    }

    fn add(&mut self, cell: Cell, by: i32) {
        if by == 0 {
            return;
        }
        let key = cell.chunk();
        let (i, j) = (cell.i.rem_euclid(CHUNK_CELLS), cell.j.rem_euclid(CHUNK_CELLS));
        let chunk = self.chunks.entry(key).or_default();
        let value = chunk.delta(i, j) + by;
        chunk.set(i, j, value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
        for dj in [-1, 1] {
            for di in [-1, 1] {
                self.wake(cell.moved(di, dj).tile());
            }
        }
    }

    fn window(&self, tile: TileKey) -> Option<[i32; WINDOW * WINDOW]> {
        let span = |side: i32| match side {
            -1 => (15, 1, -1),
            0 => (0, 16, 0),
            _ => (0, 1, 16),
        };
        let mut deltas = [0; WINDOW * WINDOW];
        let mut any = false;
        for dj in -1..=1 {
            for di in -1..=1 {
                let (key, index) = TileKey { face: tile.face, j: tile.j + dj, i: tile.i + di }.home();
                let Some(near) = self.chunks.get(&key).and_then(|c| c.tiles.get(&index)) else { continue };
                any = true;
                let ((x0, wide, x_to), (y0, tall, y_to)) = (span(di), span(dj));
                for y in 0..tall {
                    for x in 0..wide {
                        deltas[slot(x_to + x, y_to + y)] = i32::from(near.cells[((y0 + y) * TILE + x0 + x) as usize]);
                    }
                }
            }
        }
        any.then_some(deltas)
    }

    fn spill(&mut self, ground: &dyn Ground, tile: TileKey, flows: &mut Vec<(Cell, i32)>) -> usize {
        let Some(deltas) = self.window(tile) else { return 0 };
        let corner = tile.corner();
        let floors = &mut self.floors;
        let mut heights = [UNKNOWN; WINDOW * WINDOW];
        let mut floor = |x: i32, y: i32| {
            let known = &mut heights[slot(x, y)];
            if *known == UNKNOWN {
                *known = floors.at(ground, corner.moved(x, y));
            }
            *known
        };
        let mut givers = 0;
        for y in 0..TILE {
            for x in 0..TILE {
                let own = deltas[slot(x, y)];
                let spare = own + DEPTH_MAX_MM;
                let mut given = 0;
                for (dx, dy) in AROUND {
                    let other = deltas[slot(x + dx, y + dy)];
                    if other >= own || given >= spare {
                        continue;
                    }
                    let (here, there) = (floor(x, y), floor(x + dx, y + dy));
                    if here == OFF_FACE_MM || there == OFF_FACE_MM {
                        continue;
                    }
                    let fall = here - there;
                    let steepest = repose_mm(here + own, own, dx * dy != 0).max(fall + SLOPE_GRIP_MM);
                    let excess = fall + own - other - steepest;
                    if excess > 0 {
                        let flow = pace(excess).min(spare - given);
                        given += flow;
                        flows.push((corner.moved(x + dx, y + dy), flow));
                    }
                }
                if given > 0 {
                    givers += 1;
                    flows.push((corner.moved(x, y), -given));
                }
            }
        }
        givers
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell as Counter;

    use super::*;

    struct Flat(i32);

    impl Ground for Flat {
        fn height_mm(&self, _: Place) -> i32 {
            self.0
        }
    }

    struct Dune;

    impl Ground for Dune {
        fn height_mm(&self, at: Place) -> i32 {
            1000 + at.u
        }
    }

    struct Counted(Counter<usize>);

    impl Ground for Counted {
        fn height_mm(&self, _: Place) -> i32 {
            self.0.set(self.0.get() + 1);
            1000
        }
    }

    fn at(u: i32, v: i32) -> Place {
        Place { face: 1, u, v }
    }

    fn rest(sand: &mut Sand, ground: &dyn Ground) {
        for _ in 0..20_000 {
            if sand.settle(ground) == 0 && sand.at_rest() {
                return;
            }
        }
        panic!("the sand never came to rest");
    }

    fn restored(sand: &Sand) -> Sand {
        let mut copy = Sand::new();
        let parts: Vec<(ChunkKey, &SandChunk)> = sand.chunks().map(|(&key, chunk)| (key, chunk)).collect();
        for (key, chunk) in parts.into_iter().rev() {
            let mut bytes = Vec::new();
            chunk.encode(&mut bytes);
            let mut input = bytes.as_slice();
            copy.adopt(key, SandChunk::decode(&mut input).unwrap());
            assert!(input.is_empty());
        }
        copy
    }

    fn steepest(sand: &Sand, ground: &dyn Ground, middle: Place, reach: i32) -> (i32, i32) {
        let middle = Cell::of(middle);
        let height = |c: Cell| ground.height_mm(c.centre()) + sand.cell_delta_mm(c);
        let (mut beside, mut over) = (0, 0);
        for j in -reach..=reach {
            for i in -reach..=reach {
                let cell = middle.moved(i, j);
                for (di, dj) in AROUND {
                    let fall = height(cell) - height(cell.moved(di, dj));
                    over = over.max(fall - repose_mm(height(cell), sand.cell_delta_mm(cell), di * dj != 0));
                    if di * dj == 0 {
                        beside = beside.max(fall);
                    }
                }
            }
        }
        (beside, over)
    }

    #[test]
    fn dug_sand_becomes_a_rim_and_no_millimetre_is_lost_across_a_chunk_corner() {
        let ground = Flat(900);
        let mut sand = Sand::new();
        let corner = at(CHUNK_MM, CHUNK_MM);
        for depth in [700, 900, -400, 1300, 1300, 1300] {
            sand.dig(&ground, corner, 630, depth);
            assert_eq!(sand.volume_mm(), 0);
            sand.settle(&ground);
            assert_eq!(sand.volume_mm(), 0);
        }
        assert_eq!(sand.chunks().count(), 4);
        assert!(sand.delta_mm(corner) < -300);
        assert!(sand.delta_mm(corner.moved(900, 0)) > 50);
        rest(&mut sand, &ground);
        assert_eq!(sand.volume_mm(), 0);
        for (_, chunk) in sand.chunks() {
            assert!(chunk.deltas().iter().all(|&d| i32::from(d) >= -DEPTH_MAX_MM));
        }
    }

    #[test]
    fn walls_settle_to_the_damp_and_the_wet_angle_and_no_flatter() {
        for (floor, angle) in [(3000, DAMP_REPOSE_MM), (-3000, WET_REPOSE_MM)] {
            let ground = Flat(floor);
            let mut sand = Sand::new();
            let middle = at(50_000, 50_000);
            for _ in 0..3 {
                sand.dig(&ground, middle, 800, 1300);
            }
            assert!(steepest(&sand, &ground, middle, 40).1 > 100);
            rest(&mut sand, &ground);
            let (beside, over) = steepest(&sand, &ground, middle, 40);
            assert!(over <= 0, "{over} mm over the angle");
            assert!(beside <= angle && beside >= angle * 3 / 4, "{beside} against {angle}");
        }
    }

    #[test]
    fn every_stroke_deepens_a_dry_pit_whose_walls_can_be_climbed_and_leaves_a_heap_beside_it() {
        let ground = Flat(3000);
        let middle = at(50_000, 50_000);
        let mut sand = Sand::new();
        let mut depths = vec![0];
        for _ in 0..6 {
            sand.dig(&ground, middle, 420, 160);
            rest(&mut sand, &ground);
            depths.push(-sand.delta_mm(middle));
        }
        assert!(depths.windows(2).all(|pair| pair[1] > pair[0]), "{depths:?}");
        assert!(depths[6] > 400, "{depths:?}");
        let heap = (0..12).map(|k| sand.delta_mm(middle.moved(k * CELL_MM, 0))).max().unwrap();
        assert!(heap > 60, "{heap} mm");
        assert!(DAMP_REPOSE_MM * 10 < CELL_MM * 12);
    }

    #[test]
    fn a_settled_pit_is_round() {
        let ground = Flat(3000);
        let mut sand = Sand::new();
        let middle = Cell { face: 1, j: 400, i: 400 };
        for _ in 0..3 {
            sand.dig(&ground, middle.centre(), 800, 1300);
        }
        rest(&mut sand, &ground);
        let edge = |di: i32, dj: i32| (0..40).find(|&k| sand.cell_delta_mm(middle.moved(di * k, dj * k)) >= 0).unwrap();
        let (straight, slanted) = (edge(1, 0) * 1000, edge(1, 1) * 1414);
        assert!((straight - slanted).abs() < straight / 4, "{straight} against {slanted}");
    }

    #[test]
    fn two_orders_of_chunk_creation_give_one_hash() {
        let ground = Flat(700);
        let digs = [at(31_900, 5_000), at(5_000, 40_000), at(70_000, 31_990)];
        let run = |order: [usize; 3]| {
            let mut sand = Sand::new();
            for k in order {
                sand.dig(&ground, digs[k], 600, 900);
            }
            for _ in 0..10 {
                sand.settle(&ground);
            }
            sand
        };
        let (one, two) = (run([0, 1, 2]), run([2, 0, 1]));
        assert_eq!(one.hash(), two.hash());
        assert_eq!(one, two);
        assert_ne!(one.hash(), Sand::new().hash());
    }

    #[test]
    fn a_snapshot_taken_while_sand_slides_goes_on_like_the_original() {
        let ground = Flat(700);
        let mut sand = Sand::new();
        sand.dig(&ground, at(32_000, 9_000), 800, 1300);
        sand.settle(&ground);
        assert!(!sand.at_rest());
        for (_, chunk) in sand.chunks() {
            let mut bytes = Vec::new();
            chunk.encode(&mut bytes);
            assert!(bytes.len() < 2000, "{} bytes", bytes.len());
            assert_eq!(SandChunk::decode(&mut &bytes[..bytes.len() - 1]), None);
        }
        let mut copy = restored(&sand);
        for _ in 0..200 {
            assert_eq!(sand, copy);
            assert_eq!(sand.settle(&ground), copy.settle(&ground));
        }
        assert_eq!(sand.hash(), copy.hash());
    }

    #[test]
    fn mass_digging_keeps_to_the_tile_budget_starves_no_hole_and_survives_a_snapshot() {
        let ground = Flat(3000);
        let site = |k: i32| at(29_000 + k % 4 * 5_000, 29_000 + k / 4 * 5_000);
        let mut sand = Sand::new();
        for k in 0..16 {
            sand.dig(&ground, site(k), 900, 1300);
        }
        let last = steepest(&sand, &ground, site(15), 14).1;
        let mut full = 0;
        for tick in 0..12 {
            sand.dig(&ground, site(0), 900, if tick % 2 == 0 { -700 } else { 700 });
            let (_, visited) = sand.settle_tiles(&ground);
            assert!(visited <= TILES_PER_SETTLE, "{visited} tiles");
            full += usize::from(visited == TILES_PER_SETTLE);
            assert_eq!(sand.volume_mm(), 0);
        }
        assert!(full >= 10, "the digging filled the budget only {full} times");
        assert!(steepest(&sand, &ground, site(15), 14).1 < last, "the last hole never moved");
        let inside_a_round = |sand: &Sand| sand.chunks().any(|(_, chunk)| chunk.due.any());
        for _ in 0..8 {
            if !inside_a_round(&sand) {
                sand.settle(&ground);
            }
        }
        assert!(inside_a_round(&sand), "the snapshot is not inside a round");
        let mut copy = restored(&sand);
        assert_eq!(copy.hash(), sand.hash());
        let mut ticks = 0;
        while !sand.at_rest() {
            assert_eq!(sand.settle_tiles(&ground), copy.settle_tiles(&ground));
            assert_eq!(sand.hash(), copy.hash(), "tick {ticks}");
            ticks += 1;
            assert!(ticks < 20_000, "the sand never came to rest");
        }
        assert!(copy.at_rest());
        assert_eq!(sand.volume_mm(), 0);
        for k in 0..16 {
            assert!(steepest(&sand, &ground, site(k), 20).1 <= 0, "hole {k}");
        }
    }

    #[test]
    fn the_place_in_the_round_is_part_of_the_hash() {
        let mut sand = Sand::new();
        sand.dig(&Flat(3000), at(9_000, 9_000), 900, 1300);
        let mut later = sand.clone();
        later.begin_round();
        assert_eq!(later.volume_mm(), sand.volume_mm());
        assert_ne!(later.hash(), sand.hash());
        assert_ne!(later, sand);
    }

    #[test]
    fn a_steep_natural_dune_stands_and_a_hole_in_it_stays_local() {
        let mut sand = Sand::new();
        let middle = at(20_000, 20_000);
        sand.dig(&Dune, middle, 500, 300);
        rest(&mut sand, &Dune);
        assert_eq!(sand.volume_mm(), 0);
        assert_eq!(sand.delta_mm(middle.moved(9_000, 0)), 0);
        assert_eq!(sand.delta_mm(middle.moved(-9_000, 0)), 0);
    }

    #[test]
    fn a_face_edge_is_a_wall() {
        let ground = Flat(900);
        let mut sand = Sand::new();
        sand.dig(&ground, at(60, 60), 600, 1000);
        rest(&mut sand, &ground);
        assert_eq!(sand.volume_mm(), 0);
        assert!(sand.chunks().all(|(key, _)| key.i >= 0 && key.j >= 0));
        assert!(sand.delta_mm(at(62, 62)) < 0);
    }

    #[test]
    fn sand_at_rest_costs_no_ground_probe_and_filled_in_sand_leaves_nothing() {
        let ground = Counted(Counter::new(0));
        let mut sand = Sand::new();
        sand.dig(&ground, at(9_000, 9_000), 600, 60);
        rest(&mut sand, &ground);
        let probes = ground.0.get();
        assert!(probes < 2000, "{probes}");
        assert_eq!(sand.settle(&ground), 0);
        assert_eq!(ground.0.get(), probes);
        assert_eq!(sand.changed(), vec![at(9_000, 9_000).chunk()]);
        assert!(sand.changed().is_empty());
        let cells: Vec<(Cell, i32)> = (0..5000).map(|k| Cell { face: 1, j: 40 + k / 70, i: 40 + k % 70 }).map(|c| (c, sand.cell_delta_mm(c))).collect();
        for (cell, delta) in cells {
            sand.add(cell, -delta);
        }
        rest(&mut sand, &ground);
        assert_eq!(sand.chunks().count(), 0);
        assert_eq!(sand, Sand::new());
    }

    #[test]
    fn sand_is_wet_up_to_the_highest_tide() {
        let highest: f64 = crate::tide::CONSTITUENTS.iter().map(|part| part.amplitude_m).sum();
        assert_eq!(HIGH_WATER_MM, (highest * 1000.0).round() as i32);
        assert_eq!(repose_mm(HIGH_WATER_MM, -500, false), WET_REPOSE_MM);
        assert_eq!(repose_mm(HIGH_WATER_MM + 500, 0, false), DRY_REPOSE_MM);
        assert_eq!(repose_mm(HIGH_WATER_MM + 500, -500, false), DAMP_REPOSE_MM);
    }

    #[test]
    fn the_surface_between_cells_is_even() {
        let mut sand = Sand::new();
        let cell = Cell { face: 1, j: 9, i: 9 };
        sand.add(cell, -400);
        assert_eq!(sand.delta_mm(cell.centre()), -397);
        assert_eq!(sand.delta_mm(cell.centre().moved(CELL_MM, 0)), -2);
        let half = sand.delta_mm(cell.centre().moved(CELL_MM / 2, 0));
        assert!((-205..=-195).contains(&half), "{half}");
    }
}
