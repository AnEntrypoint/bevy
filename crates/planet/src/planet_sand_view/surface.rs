use super::relief::{Rect, Relief, Sampler};
use crate::planet_living::chart::{Chart, Fine, Tangents};
use crate::planet_lod::atlas::TEXELS_PER_CORNER;
use crate::planet_lod::patch::{GRID_CELLS, PatchRow, SIDE, corner_index, patch_indices};
use crate::planet_lod::quadtree::NodeKey;
use bevy::math::DVec3;
use jayzee_world::sand::CELL_MM;

const RECORD: usize = 4 * TEXELS_PER_CORNER;
const MM_PER_M: f64 = 1000.0;
const FRESH_FULL_MM: f64 = 40.0;
const FRESH_SLOPE_REACH_MM: f64 = 250.0;
const FACING_UP_MIN: f64 = 0.05;
pub const VERTEX_BYTES: usize = 88;
pub const FINEST_SPACING_MM: f64 = 85.0;
const FULL_DETAIL_M: f64 = 25.0;
const MOST_DIVISIONS: usize = 32;
const DIVISION_HYSTERESIS: f64 = 0.15;

type Record = [f32; RECORD];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SandMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub climate: Vec<[f32; 2]>,
    pub height_and_before: Vec<[f32; 2]>,
    pub coarse: Vec<[f32; 4]>,
    pub facing_before: Vec<[f32; 3]>,
    pub facing_after: Vec<[f32; 3]>,
    pub after_and_fresh: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub moving: bool,
    pub flat_after: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Lift {
    delta_mm: f64,
    slope: [f64; 2],
}

impl Lift {
    fn fresh(&self) -> f64 {
        let slope = libm::hypot(self.slope[0], self.slope[1]);
        let share = (self.delta_mm.abs().max(slope * FRESH_SLOPE_REACH_MM) / FRESH_FULL_MM).clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    }
}

pub fn wanted_divisions(cell_mm: f64, distance_m: f64, coarseness: f64) -> usize {
    let spacing = FINEST_SPACING_MM * coarseness * (distance_m / FULL_DETAIL_M).max(1.0);
    let needed = (cell_mm / spacing).ceil().clamp(1.0, MOST_DIVISIONS as f64) as usize;
    needed.next_power_of_two().min(MOST_DIVISIONS)
}

pub fn kept_divisions(current: usize, cell_mm: f64, distance_m: f64, coarseness: f64) -> usize {
    let near = wanted_divisions(cell_mm, distance_m * (1.0 - DIVISION_HYSTERESIS), coarseness);
    let far = wanted_divisions(cell_mm, distance_m * (1.0 + DIVISION_HYSTERESIS), coarseness);
    if (far..=near).contains(&current) { current } else { wanted_divisions(cell_mm, distance_m, coarseness) }
}

#[derive(Clone, Copy, Debug)]
pub struct Plot {
    pub key: NodeKey,
    pub cell_mm: f64,
}

impl Plot {
    pub fn of(key: NodeKey, radius_m: f64) -> Plot {
        let span_mm = std::f64::consts::FRAC_PI_2 * radius_m * MM_PER_M;
        Plot { key, cell_mm: span_mm / (1u64 << key.level) as f64 / GRID_CELLS as f64 }
    }

    fn lattice_mm(&self, axis: u32, step: i64, divisions: usize) -> f64 {
        (i64::from(axis) * (GRID_CELLS * divisions) as i64 + step) as f64 * (self.cell_mm / divisions as f64)
    }

    pub fn rect(&self) -> Rect {
        let across = |axis: u32, step: i64| self.lattice_mm(axis, step, 1);
        let cells = GRID_CELLS as i64;
        Rect { face: self.key.face, low: [across(self.key.x, 0), across(self.key.y, 0)], high: [across(self.key.x, cells), across(self.key.y, cells)] }
    }

    fn cell_rect(&self, cx: i64, cy: i64) -> Rect {
        let across = |axis: u32, step: i64| self.lattice_mm(axis, step, 1);
        Rect { face: self.key.face, low: [across(self.key.x, cx), across(self.key.y, cy)], high: [across(self.key.x, cx + 1), across(self.key.y, cy + 1)] }
    }

    fn beyond_the_face(&self, cx: i64, cy: i64) -> bool {
        let last = GRID_CELLS as i64 * (1i64 << self.key.level);
        [(self.key.x, cx), (self.key.y, cy)].iter().any(|(axis, cell)| !(0..last).contains(&(i64::from(*axis) * GRID_CELLS as i64 + cell)))
    }

    pub fn reach_mm(&self, divisions: usize) -> f64 {
        f64::from(CELL_MM) + 1.5 * self.cell_mm / divisions as f64
    }

    pub fn touched(&self, relief: &Relief, divisions: usize) -> Touched {
        let reach = self.reach_mm(divisions);
        let (before, after) = (relief.before(), relief.after());
        let any = {
            let whole = self.rect().grown(reach + self.cell_mm);
            before.moved_within(&whole) || after.moved_within(&whole)
        };
        let mut cells = [[false; GRID_CELLS + 2]; GRID_CELLS + 2];
        if any {
            for (row, line) in cells.iter_mut().enumerate() {
                for (column, cell) in line.iter_mut().enumerate() {
                    let rect = self.cell_rect(column as i64 - 1, row as i64 - 1).grown(reach);
                    *cell = before.moved_within(&rect) || after.moved_within(&rect);
                }
            }
        }
        Touched(cells)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touched([[bool; GRID_CELLS + 2]; GRID_CELLS + 2]);

impl Touched {
    pub fn at(&self, cx: i64, cy: i64) -> bool {
        self.0[(cy + 1) as usize][(cx + 1) as usize]
    }

    pub fn count(&self) -> usize {
        (0..GRID_CELLS as i64).flat_map(|cy| (0..GRID_CELLS as i64).map(move |cx| (cx, cy))).filter(|(cx, cy)| self.at(*cx, *cy)).count()
    }

    pub fn mesh_bytes(&self, divisions: usize) -> usize {
        (SIDE * SIDE + self.count() * (divisions + 1) * (divisions + 1)) * VERTEX_BYTES
    }
}

fn record(patch: &PatchRow, corner: usize) -> Record {
    std::array::from_fn(|channel| patch.row[corner * TEXELS_PER_CORNER + channel / 4][channel % 4])
}

fn toward(from: &Record, to: &Record, share: f32) -> Record {
    std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * share)
}

fn planar(corner: &Record, across: &Record, along: &Record, s: f32, t: f32) -> Record {
    std::array::from_fn(|channel| corner[channel] + (across[channel] - corner[channel]) * s + (along[channel] - corner[channel]) * t)
}

struct BaseCell {
    corners: [Record; 4],
    flipped: bool,
}

impl BaseCell {
    fn point(&self, i: usize, j: usize, divisions: usize) -> Record {
        let [a, b, c, d] = &self.corners;
        let (s, t) = (i as f32 / divisions as f32, j as f32 / divisions as f32);
        match (i == 0, i == divisions, j == 0, j == divisions) {
            (true, _, true, _) => *a,
            (_, true, true, _) => *b,
            (true, _, _, true) => *c,
            (_, true, _, true) => *d,
            (true, ..) => toward(a, c, t),
            (_, true, ..) => toward(b, d, t),
            (_, _, true, _) => toward(a, b, s),
            (.., true) => toward(c, d, s),
            _ if self.flipped && j >= i => planar(c, d, a, s, 1.0 - t),
            _ if self.flipped => planar(b, a, d, 1.0 - s, t),
            _ if i + j <= divisions => planar(a, b, c, s, t),
            _ => planar(d, c, b, 1.0 - s, 1.0 - t),
        }
    }
}

struct Frame {
    origin: DVec3,
    tangents: Tangents,
}

impl Frame {
    fn climb(&self, slope: [f64; 2]) -> DVec3 {
        let Tangents { along_u, along_v, .. } = self.tangents;
        let [du, dv] = slope.map(|rise| rise / MM_PER_M);
        let (uu, uv, vv) = (along_u.dot(along_u), along_u.dot(along_v), along_v.dot(along_v));
        let determinant = uu * vv - uv * uv;
        along_u * ((du * vv - dv * uv) / determinant) + along_v * ((dv * uu - du * uv) / determinant)
    }

    fn facing(&self, base: &Record, lift: &Lift) -> [f32; 3] {
        let normal = [base[8], base[9], base[10]];
        if lift.slope == [0.0; 2] {
            return normal;
        }
        let up = (self.origin + DVec3::new(base[0].into(), base[1].into(), base[2].into())).normalize();
        let level = DVec3::from_array(normal.map(f64::from)).normalize_or(up);
        (level / level.dot(up).max(FACING_UP_MIN) - self.climb(lift.slope)).normalize().as_vec3().to_array()
    }
}

impl SandMesh {
    fn push(&mut self, base: &Record, skirt: bool, frame: &Frame, before: Lift, after: Lift) -> u32 {
        let index = self.positions.len() as u32;
        let position = if skirt { [base[4], base[5], base[6]] } else { [base[0], base[1], base[2]] };
        self.positions.push(position);
        self.normals.push([base[8], base[9], base[10]]);
        self.climate.push([base[7], base[11]]);
        self.height_and_before.push([base[3], (before.delta_mm / MM_PER_M) as f32]);
        self.coarse.push([base[12], base[13], base[14], base[15]]);
        self.facing_before.push(frame.facing(base, &before));
        self.facing_after.push(frame.facing(base, &after));
        self.after_and_fresh.push([(after.delta_mm / MM_PER_M) as f32, before.fresh().max(after.fresh()) as f32]);
        self.moving |= before != after;
        self.flat_after &= after == Lift::default();
        index
    }

    fn quad(&mut self, flipped: bool, [a, b, c, d]: [u32; 4]) {
        let triangles = if flipped { [[a, c, d], [a, d, b]] } else { [[a, c, b], [b, c, d]] };
        for triangle in triangles {
            let [x, y, z] = triangle;
            if x != y && y != z && z != x {
                self.indices.extend(triangle);
            }
        }
    }
}

struct Lifts<'a> {
    plot: &'a Plot,
    sampler: Sampler<'a>,
    divisions: usize,
}

impl Lifts<'_> {
    fn over_cell(&self, cx: usize, cy: usize) -> Vec<Lift> {
        let side = self.divisions + 3;
        let step_mm = self.plot.cell_mm / self.divisions as f64;
        let at = |axis: u32, cell: usize, step: usize| self.plot.lattice_mm(axis, (cell * self.divisions + step) as i64 - 1, self.divisions);
        let raw: Vec<f64> = (0..side * side)
            .map(|n| self.sampler.averaged_mm(self.plot.key.face, at(self.plot.key.x, cx, n % side), at(self.plot.key.y, cy, n / side), step_mm))
            .collect();
        let points = self.divisions + 1;
        (0..points * points)
            .map(|n| {
                let here = (n / points + 1) * side + n % points + 1;
                let slope = [raw[here + 1] - raw[here - 1], raw[here + side] - raw[here - side]].map(|rise| rise / (2.0 * step_mm));
                Lift { delta_mm: raw[here], slope }
            })
            .collect()
    }
}

pub fn sand_mesh(patch: &PatchRow, key: NodeKey, divisions: usize, relief: &Relief, chart: &Chart, touched: &Touched) -> SandMesh {
    let plot = Plot::of(key, chart.radius_m);
    let rect = plot.rect();
    let middle = Fine { face: key.face, u: (rect.low[0] + rect.high[0]) / 2.0, v: (rect.low[1] + rect.high[1]) / 2.0, height: 0.0 };
    let frame = Frame { origin: patch.origin, tangents: chart.tangents(middle) };
    let base_indices = patch_indices();
    let flipped = |x: usize, y: usize| {
        let first = (y * (SIDE - 1) + x) * 6;
        base_indices[first + 2] == base_indices[first + 1] + 1
    };
    let mut mesh = SandMesh { flat_after: true, ..SandMesh::default() };
    for y in 0..SIDE {
        for x in 0..SIDE {
            let ring = [x, y].iter().any(|line| *line == 0 || *line == SIDE - 1);
            mesh.push(&record(patch, corner_index(x, y)), ring, &frame, Lift::default(), Lift::default());
        }
    }
    let before = Lifts { plot: &plot, sampler: relief.before(), divisions };
    let after = Lifts { plot: &plot, sampler: relief.after(), divisions };
    let base_corners = |x: usize, y: usize| [y * SIDE + x, y * SIDE + x + 1, (y + 1) * SIDE + x, (y + 1) * SIDE + x + 1].map(|n| n as u32);
    let mut dressed = [[false; SIDE - 1]; SIDE - 1];
    let points = divisions + 1;
    for cy in 0..GRID_CELLS {
        for cx in 0..GRID_CELLS {
            if !touched.at(cx as i64, cy as i64) {
                continue;
            }
            dressed[cy + 1][cx + 1] = true;
            let cell = BaseCell { corners: base_corners(cx + 1, cy + 1).map(|n| record(patch, corner_index(n as usize % SIDE, n as usize / SIDE))), flipped: flipped(cx + 1, cy + 1) };
            let (lifts_before, lifts_after) = (before.over_cell(cx, cy), after.over_cell(cx, cy));
            let bases: Vec<Record> = (0..points * points).map(|n| cell.point(n % points, n / points, divisions)).collect();
            let first = mesh.positions.len() as u32;
            for (n, base) in bases.iter().enumerate() {
                mesh.push(base, false, &frame, lifts_before[n], lifts_after[n]);
            }
            let detailed = |dx: i64, dy: i64| {
                let (nx, ny) = (cx as i64 + dx, cy as i64 + dy);
                touched.at(nx, ny) || plot.beyond_the_face(nx, ny)
            };
            let [left, right, low, high] = [detailed(-1, 0), detailed(1, 0), detailed(0, -1), detailed(0, 1)];
            let nearest = |step: usize| if step * 2 <= divisions { 0 } else { divisions };
            let vertex = |i: usize, j: usize| {
                let plain_side = (i == 0 && !left) || (i == divisions && !right);
                let plain_end = (j == 0 && !low) || (j == divisions && !high);
                let (i, j) = (if plain_end { nearest(i) } else { i }, if plain_side { nearest(j) } else { j });
                first + (j * points + i) as u32
            };
            for j in 0..divisions {
                for i in 0..divisions {
                    mesh.quad(cell.flipped, [vertex(i, j), vertex(i + 1, j), vertex(i, j + 1), vertex(i + 1, j + 1)]);
                }
            }
            let edges = [
                (cx == 0 && left, (0, cy + 1), Side::Left),
                (cx + 1 == GRID_CELLS && right, (SIDE - 2, cy + 1), Side::Right),
                (cy == 0 && low, (cx + 1, 0), Side::Low),
                (cy + 1 == GRID_CELLS && high, (cx + 1, SIDE - 2), Side::High),
            ];
            for (_, (x, y), side) in edges.into_iter().filter(|(open, ..)| *open) {
                dressed[y][x] = true;
                let surface = |step: usize| match side {
                    Side::Left => step * points,
                    Side::Right => step * points + divisions,
                    Side::Low => step,
                    Side::High => divisions * points + step,
                };
                let hem: Vec<u32> = (0..points).map(|step| surface(step)).map(|n| mesh.push(&bases[n], true, &frame, lifts_before[n], lifts_after[n])).collect();
                for step in 0..divisions {
                    let top = [step, step + 1].map(|step| first + surface(step) as u32);
                    let low = [hem[step], hem[step + 1]];
                    let corners = match side {
                        Side::Left => [low[0], top[0], low[1], top[1]],
                        Side::Right => [top[0], low[0], top[1], low[1]],
                        Side::Low => [low[0], low[1], top[0], top[1]],
                        Side::High => [top[0], top[1], low[0], low[1]],
                    };
                    mesh.quad(flipped(x, y), corners);
                }
            }
        }
    }
    for y in 0..SIDE - 1 {
        for x in 0..SIDE - 1 {
            if !dressed[y][x] {
                mesh.quad(flipped(x, y), base_corners(x, y));
            }
        }
    }
    mesh
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
    Low,
    High,
}
