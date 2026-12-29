use super::chart::{CellRect, SPAN_M, Seat};
use super::coast::Coast;
use super::touch::ShoreBedWindow;
use crate::height::Planet;
use crate::height::anchor::FACE_FRAME;
use crate::height::placement::cube_face_of;
use crate::planet_lod::quadtree::NodeKey;
use crate::planet_lod::yield_slice::yield_slice;
use crate::planet_water::leaves::{LATTICE, LATTICE_POINTS, LandCache, WATER_GRID, WATER_MAX_LEVEL, land_heights};
use crate::planet_water::mesh::instance_indices;
use bevy::math::{DVec2, DVec3, IVec2};
use bevy::platform::hash::FixedHasher;
use bevy::prelude::Resource;
use jayzee_world::place::{ChunkKey, Place};
use jayzee_world::sand::{CELL_MM, CHUNK_CELLS, Sand, SandChunk};
use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::{Arc, OnceLock};

pub const BED_LEVEL: u8 = 15;
const SURVEY_LEVEL: u8 = 13;
const COAST_LEVEL: u8 = 12;
const SURVEY_SIDE: i32 = 17;
const SURVEY_REACH: f64 = 1.1;
const SURVEY_CLIP_M: f64 = 6.0;
const WATER_BELOW_TIDE_M: f64 = 0.1;
const BAR_BELOW_TIDE_M: f64 = 1.5;
const FLAT_GRADIENT: f64 = 0.002;
const KEPT_TILES: usize = 6000;
const FAR_TILE_M: f64 = 160.0;
const ROWS_PER_SLICE: i32 = 4;
#[cfg(target_arch = "wasm32")]
const TILES_PER_JOB: usize = 96;

pub type Texel = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceSpot {
    pub face: u8,
    pub share: [f64; 2],
}

impl FaceSpot {
    pub fn of(dir: DVec3) -> FaceSpot {
        let face = cube_face_of(dir.x, dir.y, dir.z) as u8;
        let [centre, along_u, along_v] = face_axes(face);
        let depth = dir.dot(centre);
        let share = [along_u, along_v].map(|axis| (((dir.dot(axis) / depth).atan() + FRAC_PI_4) / FRAC_PI_2).clamp(0.0, 1.0));
        FaceSpot { face, share }
    }

    pub fn of_place(place: Place, radius: f64) -> FaceSpot {
        FaceSpot { face: place.face, share: [place.u, place.v].map(|mm| f64::from(mm) / face_span_mm(radius)) }
    }

    pub fn dir(&self) -> DVec3 {
        let [centre, along_u, along_v] = face_axes(self.face);
        let [u, v] = self.share.map(|share| (share * FRAC_PI_2 - FRAC_PI_4).tan());
        (centre + along_u * u + along_v * v).normalize()
    }

    pub fn millimetres(&self, radius: f64) -> [f64; 2] {
        self.share.map(|share| share * face_span_mm(radius))
    }

    pub fn place(&self, radius: f64) -> Place {
        let [u, v] = self.millimetres(radius).map(|mm| mm.round() as i32);
        Place { face: self.face, u, v }
    }

    fn cell(&self, level: u8) -> TileCell {
        let cells = (1u64 << level) as f64 * WATER_GRID as f64;
        let at = self.share.map(|share| share * cells);
        let low = at.map(|c| c.floor().min(cells - 1.0));
        let index = low.map(|c| c as u64);
        let grid = WATER_GRID as u64;
        TileCell {
            key: NodeKey { face: self.face, level, x: (index[0] / grid) as u32, y: (index[1] / grid) as u32 },
            corner: (index[1] % grid) as usize * LATTICE + (index[0] % grid) as usize,
            part: [at[0] - low[0], at[1] - low[1]],
        }
    }
}

pub fn face_axes(face: u8) -> [DVec3; 3] {
    let (centre, along_u, along_v) = FACE_FRAME[usize::from(face)];
    [centre, along_u, along_v].map(DVec3::from_array)
}

fn face_span_mm(radius: f64) -> f64 {
    FRAC_PI_2 * radius * 1000.0
}

#[derive(Clone, Copy, Debug)]
struct TileCell {
    key: NodeKey,
    corner: usize,
    part: [f64; 2],
}

impl TileCell {
    fn corners(&self, land: &[f64; LATTICE_POINTS]) -> [f64; 4] {
        [0, 1, LATTICE, LATTICE + 1].map(|step| land[self.corner + step])
    }

    fn level_between(&self, land: &[f64; LATTICE_POINTS]) -> f64 {
        let [a, b, c, d] = self.corners(land);
        let [x, y] = self.part;
        let (low, high) = (a + (b - a) * x, c + (d - c) * x);
        low + (high - low) * y
    }

    fn on_sea_mesh(&self, land: &[f64; LATTICE_POINTS]) -> f64 {
        let [a, b, c, d] = self.corners(land);
        let [x, y] = self.part;
        let quad = self.corner / LATTICE * WATER_GRID + self.corner % LATTICE;
        if flipped_quads()[quad] {
            if y > x { a + (c - a) * y + (d - c) * x } else { a + (b - a) * x + (d - b) * y }
        } else if x + y <= 1.0 {
            a + (b - a) * x + (c - a) * y
        } else {
            d + (c - d) * (1.0 - x) + (b - d) * (1.0 - y)
        }
    }
}

fn flipped_quads() -> &'static [bool] {
    static FLIPPED: OnceLock<Vec<bool>> = OnceLock::new();
    FLIPPED.get_or_init(|| instance_indices().chunks_exact(6).map(|quad| quad[2] == quad[1] + 1).collect())
}

const OBSTACLE_LEAST_CELLS: f64 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoreObstacle {
    pub place: Place,
    pub radius_m: f32,
    pub top_m: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disturbed {
    pub face: u8,
    pub low_mm: [f64; 2],
    pub high_mm: [f64; 2],
}

#[derive(Resource, Clone, Debug, Default)]
pub struct ShoreObstacles {
    standing: Arc<Vec<ShoreObstacle>>,
    pub(super) disturbed: Vec<Disturbed>,
}

impl ShoreObstacle {
    fn disturbed(&self) -> Disturbed {
        let reach = f64::from(self.radius_m) * 1500.0;
        let at = [self.place.u, self.place.v].map(f64::from);
        Disturbed { face: self.place.face, low_mm: at.map(|c| c - reach), high_mm: at.map(|c| c + reach) }
    }
}

impl ShoreObstacles {
    pub fn set(&mut self, standing: Vec<ShoreObstacle>) {
        let gone = self.standing.iter().filter(|old| !standing.contains(old));
        let new = standing.iter().filter(|new| !self.standing.contains(new));
        let changed: Vec<Disturbed> = gone.chain(new).map(ShoreObstacle::disturbed).collect();
        self.disturbed.extend(changed);
        self.standing = Arc::new(standing);
    }

    pub fn standing(&self) -> Arc<Vec<ShoreObstacle>> {
        self.standing.clone()
    }
}

#[cfg(test)]
pub fn far_land_m(tiles: &LandCache, dir: DVec3) -> f64 {
    let cell = FaceSpot::of(dir).cell(WATER_MAX_LEVEL);
    cell.on_sea_mesh(&tiles[&cell.key])
}

pub const TILE_CELLS: i32 = 16;
const TILE_AREA: usize = (TILE_CELLS * TILE_CELLS) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SandTile {
    pub face: u8,
    pub i: i32,
    pub j: i32,
}

pub type SandChunks = HashMap<SandTile, Arc<[i16; TILE_AREA]>, FixedHasher>;

#[derive(Resource, Clone, Debug, Default)]
pub struct ShoreSand {
    chunks: SandChunks,
    pub(super) disturbed: Vec<Disturbed>,
}

impl ShoreSand {
    pub fn follow(&mut self, sand: &Sand, changed: &[ChunkKey]) {
        for key in changed {
            self.put(*key, sand.chunk(*key));
        }
    }

    pub fn put(&mut self, key: ChunkKey, chunk: Option<&SandChunk>) {
        let side = CHUNK_CELLS as u32;
        let deltas = chunk.map_or_else(|| vec![0; (side * side) as usize], SandChunk::deltas);
        self.lay(&ShoreBedWindow { face: key.face, low: [key.i * CHUNK_CELLS, key.j * CHUNK_CELLS], size: [side, side], deltas_mm: Arc::new(deltas) });
    }

    pub fn lay(&mut self, window: &ShoreBedWindow) {
        if window.deltas_mm.len() != (window.size[0] * window.size[1]) as usize || window.deltas_mm.is_empty() {
            return;
        }
        let ([left, bottom], [wide, tall]) = (window.low, window.size.map(|side| side as i32));
        let (right, top) = (left + wide, bottom + tall);
        let mut bounds: Option<[i32; 4]> = None;
        for tile_j in bottom.div_euclid(TILE_CELLS)..=(top - 1).div_euclid(TILE_CELLS) {
            for tile_i in left.div_euclid(TILE_CELLS)..=(right - 1).div_euclid(TILE_CELLS) {
                let key = SandTile { face: window.face, i: tile_i, j: tile_j };
                let (from_i, from_j) = (tile_i * TILE_CELLS, tile_j * TILE_CELLS);
                let mut cells = self.chunks.get(&key).map_or([0i16; TILE_AREA], |held| **held);
                let mut changed = false;
                for j in bottom.max(from_j)..top.min(from_j + TILE_CELLS) {
                    for i in left.max(from_i)..right.min(from_i + TILE_CELLS) {
                        let new = window.deltas_mm[((j - bottom) * wide + i - left) as usize];
                        let held = &mut cells[((j - from_j) * TILE_CELLS + i - from_i) as usize];
                        if *held != new {
                            *held = new;
                            changed = true;
                            bounds = Some(bounds.map_or([i, j, i, j], |[a, b, c, d]| [a.min(i), b.min(j), c.max(i), d.max(j)]));
                        }
                    }
                }
                if !changed {
                    continue;
                }
                if cells.iter().all(|cell| *cell == 0) {
                    self.chunks.remove(&key);
                } else {
                    self.chunks.insert(key, Arc::new(cells));
                }
            }
        }
        let Some([low_i, low_j, high_i, high_j]) = bounds else { return };
        let edge = |cell: i32, beyond: f64| (f64::from(cell) + beyond) * f64::from(CELL_MM);
        self.disturbed.push(Disturbed { face: window.face, low_mm: [edge(low_i, -1.0), edge(low_j, -1.0)], high_mm: [edge(high_i, 2.0), edge(high_j, 2.0)] });
    }

    pub fn chunks(&self) -> SandChunks {
        self.chunks.clone()
    }
}

pub fn sand_delta_m(chunks: &SandChunks, face: u8, at_mm: [f64; 2]) -> f64 {
    if chunks.is_empty() {
        return 0.0;
    }
    let at = at_mm.map(|mm| mm / f64::from(CELL_MM) - 0.5);
    let low = at.map(f64::floor);
    let part = [at[0] - low[0], at[1] - low[1]];
    let cell = |di: i32, dj: i32| {
        let (i, j) = (low[0] as i32 + di, low[1] as i32 + dj);
        let key = SandTile { face, i: i.div_euclid(TILE_CELLS), j: j.div_euclid(TILE_CELLS) };
        chunks.get(&key).map_or(0.0, |cells| f64::from(cells[(j.rem_euclid(TILE_CELLS) * TILE_CELLS + i.rem_euclid(TILE_CELLS)) as usize]))
    };
    let near = cell(0, 0) + (cell(1, 0) - cell(0, 0)) * part[0];
    let far = cell(0, 1) + (cell(1, 1) - cell(0, 1)) * part[0];
    (near + (far - near) * part[1]) / 1000.0
}

pub fn disturbed_cells(disturbed: &Disturbed, seat: &Seat, radius: f64) -> Option<CellRect> {
    let span = face_span_mm(radius);
    let mut bounds: Option<(DVec2, DVec2)> = None;
    for corner in 0..4 {
        let u = if corner & 1 == 0 { disturbed.low_mm[0] } else { disturbed.high_mm[0] };
        let v = if corner & 2 == 0 { disturbed.low_mm[1] } else { disturbed.high_mm[1] };
        let at = seat.anchor.metres(FaceSpot { face: disturbed.face, share: [u / span, v / span] }.dir(), radius)?;
        bounds = Some(bounds.map_or((at, at), |(low, high)| (low.min(at), high.max(at))));
    }
    let (low, high) = bounds?;
    let cell = |at: DVec2| (at / seat.cell_m()).floor().as_ivec2();
    let rect = CellRect { low: cell(low) - 1, high: cell(high) + 2 }.within(&CellRect::window(seat.origin, seat.size));
    (!rect.is_empty()).then_some(rect)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Survey {
    pub lowest: f64,
    pub highest: f64,
    pub inward: DVec2,
}

impl Survey {
    pub fn holds_a_coast(&self, tide_m: f64) -> bool {
        self.lowest < tide_m - WATER_BELOW_TIDE_M && self.highest > tide_m - BAR_BELOW_TIDE_M
    }
}

#[derive(Clone, Debug)]
pub struct BedFill {
    pub rect: CellRect,
    pub texels: Vec<Texel>,
}

#[derive(Clone, Debug)]
pub struct BedJob {
    pub seat: Seat,
    pub rects: Vec<CellRect>,
    pub radius: f64,
    pub tide_m: f64,
    pub sand: SandChunks,
    pub obstacles: Arc<Vec<ShoreObstacle>>,
    pub coast: Option<Coast>,
}

#[derive(Clone, Debug)]
pub enum BedOutcome {
    Inland,
    Filled { fills: Vec<BedFill>, inward: DVec2, coast: Coast },
}

pub fn survey_points(seat: &Seat) -> Vec<DVec2> {
    let step = SPAN_M * SURVEY_REACH / f64::from(SURVEY_SIDE - 1);
    let middle = f64::from(SURVEY_SIDE - 1) / 2.0;
    CellRect::window(IVec2::ZERO, SURVEY_SIDE).cells().map(|at| (at.as_dvec2() - middle) * step).collect()
}

pub fn surveyed(points: &[DVec2], heights: &[f64], tide_m: f64) -> Survey {
    let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut climb = DVec2::ZERO;
    let mut spread = 0.0;
    for (at, height) in points.iter().zip(heights) {
        climb += *at * (height - tide_m).clamp(-SURVEY_CLIP_M, SURVEY_CLIP_M);
        spread += at.x * at.x;
    }
    let gradient = climb / spread.max(1.0);
    let inward = if gradient.length() > FLAT_GRADIENT { gradient.normalize() } else { DVec2::ZERO };
    Survey { lowest, highest, inward }
}

async fn gather(planet: &Planet, radius: f64, wanted: HashSet<NodeKey, FixedHasher>, tiles: &mut LandCache) {
    let mut missing: Vec<NodeKey> = wanted.into_iter().filter(|key| !tiles.contains_key(key)).collect();
    missing.sort_unstable();
    #[cfg(target_arch = "wasm32")]
    while !missing.is_empty() && crate::planet_lod::offload::available() {
        let batch = missing.split_off(missing.len().saturating_sub(TILES_PER_JOB));
        match crate::planet_lod::offload::land_heights(&batch).await {
            Some(filled) => tiles.extend(batch.into_iter().zip(filled)),
            None => {
                missing.extend(batch);
                break;
            }
        }
    }
    for key in missing {
        tiles.insert(key, land_heights(key, &|dir: DVec3| planet.height(dir.to_array(), radius)));
        yield_slice().await;
    }
}

async fn filled(planet: &Planet, job: &BedJob, rect: CellRect, tiles: &mut LandCache) -> BedFill {
    let (seat, radius) = (&job.seat, job.radius);
    let mut spots = Vec::with_capacity((rect.width() * (rect.high.y - rect.low.y).max(0)) as usize);
    let mut wanted: HashSet<NodeKey, FixedHasher> = HashSet::default();
    let mut asked = [None; 2];
    for y in rect.low.y..rect.high.y {
        for x in rect.low.x..rect.high.x {
            let spot = FaceSpot::of(seat.anchor.dir(seat.cell_centre_m(IVec2::new(x, y)), radius));
            for (last, level) in asked.iter_mut().zip([BED_LEVEL, WATER_MAX_LEVEL]) {
                let key = spot.cell(level).key;
                if last.replace(key) != Some(key) {
                    wanted.insert(key);
                }
            }
            spots.push(spot);
        }
        if (y - rect.low.y) % ROWS_PER_SLICE == ROWS_PER_SLICE - 1 {
            yield_slice().await;
        }
    }
    gather(planet, radius, wanted, tiles).await;
    let window = (rect.low.as_dvec2() * seat.cell_m(), rect.high.as_dvec2() * seat.cell_m());
    let near: Vec<(DVec2, f64, f64)> = job
        .obstacles
        .iter()
        .filter_map(|obstacle| {
            let at = seat.anchor.metres(FaceSpot::of_place(obstacle.place, radius).dir(), radius)?;
            let reach = f64::from(obstacle.radius_m).max(seat.cell_m() * OBSTACLE_LEAST_CELLS);
            let touches = at.x + reach > window.0.x && at.y + reach > window.0.y && at.x - reach < window.1.x && at.y - reach < window.1.y;
            (touches && obstacle.radius_m > 0.0).then_some((at, reach, f64::from(obstacle.top_m)))
        })
        .collect();
    let mut texels = Vec::with_capacity(spots.len());
    for (index, (spot, cell)) in spots.iter().zip(rect.cells()).enumerate() {
        let (deep, broad) = (spot.cell(BED_LEVEL), spot.cell(WATER_MAX_LEVEL));
        let sand = deep.level_between(&tiles[&deep.key]) + sand_delta_m(&job.sand, spot.face, spot.millimetres(radius));
        let at = seat.cell_centre_m(cell);
        let raised = near.iter().map(|(centre, reach, top)| top * (1.0 - at.distance_squared(*centre) / (reach * reach)).max(0.0)).fold(0.0, f64::max);
        texels.push([(sand + raised) as f32, broad.on_sea_mesh(&tiles[&broad.key]) as f32, sand as f32, raised as f32]);
        if (index as i32 + 1) % (rect.width() * ROWS_PER_SLICE) == 0 {
            yield_slice().await;
        }
    }
    BedFill { rect, texels }
}

fn pruned(tiles: &mut LandCache, centre: DVec3, radius: f64) {
    if tiles.len() > KEPT_TILES {
        tiles.retain(|key, _| (key.centre_dir() - centre).length() * radius < FAR_TILE_M);
    }
}

async fn coast_around(planet: &Planet, centre: DVec3, radius: f64, held: Option<Coast>, tiles: &mut LandCache) -> Coast {
    let (face, low) = Coast::seat(centre, radius);
    if let Some(coast) = held.filter(|coast| (coast.face, coast.low) == (face, low)) {
        return coast;
    }
    let cells: Vec<TileCell> = Coast::spots(face, low, radius).iter().map(|spot| spot.cell(COAST_LEVEL)).collect();
    gather(planet, radius, cells.iter().map(|cell| cell.key).collect(), tiles).await;
    let land: Vec<f64> = cells.iter().map(|cell| cell.level_between(&tiles[&cell.key])).collect();
    yield_slice().await;
    Coast::laid(face, low, radius, &land)
}

pub async fn build_bed(planet: Arc<Planet>, job: BedJob, mut tiles: LandCache) -> (BedOutcome, LandCache) {
    let (seat, radius) = (job.seat, job.radius);
    let centre_m = seat.centre_m();
    let centre = seat.anchor.dir(centre_m, radius);
    let points = survey_points(&seat);
    let spots: Vec<FaceSpot> = points.iter().map(|at| FaceSpot::of(seat.anchor.dir(centre_m + *at, radius))).collect();
    gather(&planet, radius, spots.iter().map(|spot| spot.cell(SURVEY_LEVEL).key).collect(), &mut tiles).await;
    let heights: Vec<f64> = spots
        .iter()
        .map(|spot| {
            let cell = spot.cell(SURVEY_LEVEL);
            cell.level_between(&tiles[&cell.key])
        })
        .collect();
    let survey = surveyed(&points, &heights, job.tide_m);
    if !survey.holds_a_coast(job.tide_m) {
        pruned(&mut tiles, centre, radius);
        return (BedOutcome::Inland, tiles);
    }
    let coast = coast_around(&planet, centre, radius, job.coast, &mut tiles).await;
    let mut fills = Vec::with_capacity(job.rects.len());
    for rect in &job.rects {
        fills.push(filled(&planet, &job, *rect, &mut tiles).await);
    }
    pruned(&mut tiles, centre, radius);
    (BedOutcome::Filled { fills, inward: survey.inward, coast }, tiles)
}
