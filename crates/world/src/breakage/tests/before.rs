mod fall;

use crate::breakage::{fixed, pack};
pub use fall::{Fall, PieceQ};

use crate::fire::Burn;
use crate::hash::mix3;
use crate::material::{self, Material};
use crate::place::{BodyKey, Ground, Shape, Triangle};
use crate::wind::WindQ;
use fixed::{along, cross, div_ceil, div_round, stepped, unit, unit_of, unturned};
use pack::{
    Guess, put_grid, put_int, put_ints, put_mask, put_uint, take_byte, take_grid, take_int, take_ints, take_mask, take_uint,
};

pub const BOLE_DIMS: [usize; 3] = [24, 48, 24];
pub const LUMP_DIMS: [usize; 3] = [32, 24, 32];
pub const REGIONS_MAX: usize = 3;
pub const PIECES_MAX: usize = 4;
pub const CLIPS_MAX: usize = 3;
pub const EMPTY: i16 = -2000;

const NOTCHES_MAX: usize = 64;
const CRACKS_MAX: usize = 32;
const DEPTH_MAX: i32 = 900;
const OUTSIDE: i32 = -200;
const FAR: i32 = 1 << 22;
const SHEAR_MAX: i32 = 1 << 14;
const SPAN_SCALE: i64 = 8;
const GAP_MM: i32 = 50;
const SNAP_MM: i32 = 120;
const WIND_LEAN_MM: i64 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipKind {
    Splinter,
    Conchoidal,
    Cleft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub normal: [i32; 3],
    pub offset: i32,
    pub side: i32,
    pub amplitude: i32,
    pub kind: ClipKind,
    pub seed: i32,
    pub at: [i32; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub clips: Vec<Clip>,
    pub anchored: bool,
    pub fell_tick: Option<u64>,
    pub towards: [i32; 3],
    pub fall: Option<Fall>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    pub under: u8,
    pub over: u8,
    pub towards: [i32; 3],
    pub clip: Clip,
    pub tick: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlowKind {
    Chip,
    Crack,
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blow {
    pub kind: BlowKind,
    pub material: u8,
    pub point: [i32; 3],
    pub direction: [i32; 3],
    pub piece: u8,
    pub removed: u32,
    pub split: Option<Split>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Crack {
    piece: u8,
    normal: [i32; 3],
    offset: i32,
    depth: i32,
    origin: [i32; 3],
    ahead: [i32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Notch {
    piece: u8,
    at: [i32; 3],
    count: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Spans {
    low: Vec<i32>,
    high: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub lo: [i32; 3],
    pub cell: [i32; 3],
    pub dims: [usize; 3],
    pub shear: [i32; 2],
    pub radius: i32,
    pub axis: [[i32; 3]; 2],
    pub depth: Vec<i16>,
    pub carve: Vec<i16>,
    spans: [Spans; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    key: BodyKey,
    material: u8,
    yaw_q16: i32,
    top_mm: i32,
    strikes: u32,
    regions: Vec<Region>,
    pieces: Vec<Piece>,
    cracks: Vec<Crack>,
    notches: Vec<Notch>,
}

struct Frame {
    dims: [usize; 3],
    lo: [i32; 3],
    hi: [i32; 3],
    shear: [i32; 2],
    radius: i32,
    axis: [[i32; 3]; 2],
    within: Option<i32>,
}

struct Failure {
    load: i64,
    y: i32,
    towards: [i32; 3],
    centre: [i32; 2],
    radius: i32,
}

struct Cleave {
    normal: [i32; 3],
    advance: i32,
    hit: [i32; 3],
    dir: [i32; 3],
}

#[derive(Clone, Copy)]
struct Gust {
    push: [i32; 3],
    speed: i32,
}

#[derive(Clone, Copy)]
struct Bit {
    at: [i32; 2],
    whole: i64,
    left: i64,
}

pub(crate) struct Section {
    pub centre: [i32; 2],
    pub radius: i32,
}

pub(crate) fn woody(triangles: &[Triangle]) -> impl Iterator<Item = &Triangle> {
    let any = triangles.iter().any(|t| !t.leaf);
    triangles.iter().filter(move |t| !any || !t.leaf)
}

pub(crate) fn section(triangles: &[Triangle], height: i32, near: Option<([i32; 2], i32)>) -> Option<Section> {
    let h = i64::from(height);
    let mut cuts: Vec<[i64; 3]> = Vec::new();
    for t in woody(triangles) {
        let mut ends = [[0_i64; 2]; 2];
        let mut found = 0;
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let (p, q) = (t.corners[a].map(i64::from), t.corners[b].map(i64::from));
            let (low, high) = if p[1] <= q[1] { (p, q) } else { (q, p) };
            if low[1] > h || high[1] <= h || found == 2 {
                continue;
            }
            ends[found] = [0, 2].map(|k| low[k] + div_round((high[k] - low[k]) * (h - low[1]), high[1] - low[1]));
            found += 1;
        }
        if found < 2 {
            continue;
        }
        let doubled = [ends[0][0] + ends[1][0], ends[0][1] + ends[1][1]];
        if let Some((centre, reach)) = near {
            let (dx, dz) = (doubled[0] / 2 - i64::from(centre[0]), doubled[1] / 2 - i64::from(centre[1]));
            if dx * dx + dz * dz > i64::from(reach) * i64::from(reach) {
                continue;
            }
        }
        let (dx, dz) = (ends[0][0] - ends[1][0], ends[0][1] - ends[1][1]);
        cuts.push([doubled[0], doubled[1], (dx * dx + dz * dz).isqrt() + 1]);
    }
    let weight: i64 = cuts.iter().map(|c| c[2]).sum();
    if weight == 0 {
        return None;
    }
    let centre = [0, 1].map(|k| div_round(cuts.iter().map(|c| c[k] * c[2]).sum(), 2 * weight));
    let spread: i64 = cuts
        .iter()
        .map(|c| {
            let (dx, dz) = (c[0] - 2 * centre[0], c[1] - 2 * centre[1]);
            (dx * dx + dz * dz).isqrt() * c[2]
        })
        .sum();
    Some(Section { centre: centre.map(|c| c as i32), radius: div_round(spread * 11, 20 * weight).clamp(40, 900) as i32 })
}

pub(crate) fn extent<'a>(triangles: impl Iterator<Item = &'a Triangle>) -> Option<([i32; 3], [i32; 3])> {
    triangles.flat_map(|t| t.corners).fold(None, |found, p| {
        let (lo, hi) = found.unwrap_or((p, p));
        Some(([0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))))
    })
}

fn slid(shear: i32, rise: i32) -> i32 {
    (i64::from(shear) * i64::from(rise) / 4096) as i32
}

fn across(axis: [[i32; 3]; 2], y: i32) -> [i32; 2] {
    let [a, b] = axis;
    let (rise, whole) = (i64::from(y - a[1]), i64::from((b[1] - a[1]).max(1)));
    [0, 2].map(|k| a[k] + (i64::from(b[k] - a[k]) * rise / whole) as i32)
}

impl Frame {
    fn bole(triangles: &[Triangle], point: [i32; 3]) -> Option<Frame> {
        let around = Some(([point[0], point[2]], 700));
        let here = [0, -40, 40].iter().find_map(|d| section(triangles, point[1] + d, around))?;
        let y0 = (point[1] - 750).max(-300);
        let y1 = y0 + 1800;
        let reach = (here.radius * 2).max(220);
        let (low, high) = ((y0 + 120).max(60), y1 - 200);
        let nearby = |h: i32| section(triangles, h, Some((here.centre, reach + 250))).map_or(here.centre, |s| s.centre);
        let (under, over) = (nearby(low), nearby(high));
        let half = (here.radius * 17 / 10).clamp(130, 900);
        let shear = [0, 1].map(|k| ((i64::from(over[k]) - i64::from(under[k])) * 4096 / i64::from(high - low)) as i32);
        let middle = [0, 1].map(|k| under[k] - slid(shear[k], low - y0));
        Some(Frame {
            dims: BOLE_DIMS,
            lo: [middle[0] - half, y0, middle[1] - half],
            hi: [middle[0] + half, y1, middle[1] + half],
            shear,
            radius: here.radius,
            axis: [[under[0], low, under[1]], [over[0], high, over[1]]],
            within: Some(reach),
        })
    }

    fn lump(triangles: &[Triangle], point: [i32; 3], fine: bool) -> Option<Frame> {
        let (lo, hi) = extent(woody(triangles))?;
        let (mut lo, mut hi) = (lo.map(|v| v - 60), hi.map(|v| v + 60));
        if fine {
            let half = ((hi[0] - lo[0]) >> 3).clamp(320, 560);
            (lo, hi) = (point.map(|v| v - half), point.map(|v| v + half));
        }
        let (x, z) = ((lo[0] + hi[0]) >> 1, (lo[2] + hi[2]) >> 1);
        Some(Frame {
            dims: LUMP_DIMS,
            lo,
            hi,
            shear: [0; 2],
            radius: (hi[0] - lo[0]).min(hi[2] - lo[2]) >> 1,
            axis: [[x, lo[1], z], [x, hi[1], z]],
            within: None,
        })
    }

    fn takes(&self, t: &Triangle) -> bool {
        let Some(reach) = self.within else { return true };
        t.corners.iter().all(|p| {
            let centre = across(self.axis, p[1]);
            let (dx, dz) = (i64::from(p[0] - centre[0]), i64::from(p[2] - centre[1]));
            dx * dx + dz * dz <= i64::from(reach) * i64::from(reach)
        })
    }
}

impl Spans {
    fn of(triangles: &[Triangle], frame: &Frame, cell: [i32; 3], axis: usize) -> Spans {
        let side = 2 - axis;
        let columns = frame.dims[side];
        let mut low = vec![i32::MAX; columns * frame.dims[1]];
        let mut high = vec![i32::MIN; low.len()];
        let base = frame.lo[1];
        let origin = [frame.lo[side], base].map(|v| i64::from(v) * SPAN_SCALE);
        let pitch = [cell[side], cell[1]].map(|v| i64::from(v) * SPAN_SCALE);
        let first = [origin[0] + pitch[0] / 2 + 1, origin[1] + pitch[1] / 2 + 3];
        for t in woody(triangles).filter(|t| frame.takes(t)) {
            let flat = t.corners.map(|p| {
                let straight = |k: usize| i64::from(p[k]) - i64::from(slid(frame.shear[k / 2], p[1] - base));
                [straight(side) * SPAN_SCALE, i64::from(p[1]) * SPAN_SCALE, straight(axis)]
            });
            let [a, b, c] = flat;
            let twice = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if twice == 0 {
                continue;
            }
            let (sign, area) = (twice.signum(), twice.abs());
            let least = |k: usize| a[k].min(b[k]).min(c[k]);
            let most = |k: usize| a[k].max(b[k]).max(c[k]);
            let from = |k: usize| div_ceil(least(k) - first[k], pitch[k]).max(0);
            let to = |k: usize, count: usize| (most(k) - first[k]).div_euclid(pitch[k]).min(count as i64 - 1);
            for j in from(1)..=to(1, frame.dims[1]) {
                let v = first[1] + j * pitch[1];
                for i in from(0)..=to(0, columns) {
                    let u = first[0] + i * pitch[0];
                    let at_b = sign * ((u - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (v - a[1]));
                    let at_c = sign * ((b[0] - a[0]) * (v - a[1]) - (u - a[0]) * (b[1] - a[1]));
                    if at_b < 0 || at_c < 0 || at_b + at_c > area {
                        continue;
                    }
                    let w = (a[2] * area + at_b * (b[2] - a[2]) + at_c * (c[2] - a[2])).div_euclid(area) as i32;
                    let row = j as usize * columns + i as usize;
                    low[row] = low[row].min(w);
                    high[row] = high[row].max(w);
                }
            }
        }
        for (low, high) in low.iter_mut().zip(&mut high) {
            if *low > *high {
                (*low, *high) = (0, -1);
            }
        }
        Spans { low, high }
    }

    fn filled(&self, row: usize) -> bool {
        self.low[row] <= self.high[row]
    }

    fn encode(&self, columns: usize, out: &mut Vec<u8>) {
        let mask: Vec<bool> = (0..self.low.len()).map(|row| self.filled(row)).collect();
        let width: Vec<i32> = self.low.iter().zip(&self.high).map(|(low, high)| high - low).collect();
        put_mask(out, &mask);
        put_grid(out, &self.low, &mask, columns, Guess::Plane);
        put_grid(out, &width, &mask, columns, Guess::Plane);
    }

    fn decode(columns: usize, rows: usize, input: &mut &[u8]) -> Option<Spans> {
        let mask = take_mask(input, columns * rows)?;
        let mut low = take_grid(input, &mask, columns, Guess::Plane, -FAR..=FAR)?;
        let mut high = take_grid(input, &mask, columns, Guess::Plane, 0..=2 * FAR)?;
        for at in 0..mask.len() {
            if mask[at] {
                high[at] += low[at];
            } else {
                (low[at], high[at]) = (0, -1);
            }
        }
        Some(Spans { low, high })
    }
}

fn depths(lo: [i32; 3], cell: [i32; 3], dims: [usize; 3], spans: &[Spans; 2]) -> Vec<i16> {
    let [nx, ny, nz] = dims;
    let doubled = |k: usize, n: usize| 2 * lo[k] + (2 * n as i32 + 1) * cell[k];
    let mut depth = Vec::with_capacity(nx * ny * nz);
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let (a, b) = (j * nz + k, j * nx + i);
                if !spans[0].filled(a) || !spans[1].filled(b) {
                    depth.push(OUTSIDE as i16);
                    continue;
                }
                let (x, z) = (doubled(0, i), doubled(2, k));
                let along_x = (x - 2 * spans[0].low[a]).min(2 * spans[0].high[a] - x);
                let along_z = (z - 2 * spans[1].low[b]).min(2 * spans[1].high[b] - z);
                depth.push((along_x.min(along_z).div_euclid(2)).clamp(OUTSIDE, DEPTH_MAX) as i16);
            }
        }
    }
    depth
}

impl Region {
    fn build(triangles: &[Triangle], frame: &Frame, others: &[Region]) -> Option<Region> {
        let cell = [0, 1, 2].map(|k| {
            let count = frame.dims[k] as i64;
            (div_ceil(i64::from(frame.hi[k]) - i64::from(frame.lo[k]), count) as i32).max(8)
        });
        let spans = [0, 2].map(|axis| Spans::of(triangles, frame, cell, axis));
        let depth = depths(frame.lo, cell, frame.dims, &spans);
        if !depth.iter().any(|&d| d > 0) {
            return None;
        }
        let mut region = Region {
            lo: frame.lo,
            cell,
            dims: frame.dims,
            shear: frame.shear,
            radius: frame.radius,
            axis: frame.axis,
            carve: vec![EMPTY; depth.len()],
            depth,
            spans,
        };
        for at in 0..region.carve.len() {
            let p = region.point(at);
            let known = others.iter().filter_map(|r| r.cell_at(p).map(|n| r.carve[n])).max();
            region.carve[at] = known.unwrap_or(EMPTY);
        }
        Some(region)
    }

    fn offset(&self, y: i32) -> [i32; 2] {
        self.shear.map(|s| slid(s, y - self.lo[1]))
    }

    pub fn centre(&self, axis: usize, n: usize) -> i32 {
        self.lo[axis] + ((2 * n as i32 + 1) * self.cell[axis] + 1) / 2
    }

    pub fn point(&self, at: usize) -> [i32; 3] {
        let [nx, ny, _] = self.dims;
        let y = self.centre(1, at / nx % ny);
        let [ox, oz] = self.offset(y);
        [self.centre(0, at % nx) + ox, y, self.centre(2, at / (nx * ny)) + oz]
    }

    pub fn cell_at(&self, p: [i32; 3]) -> Option<usize> {
        let [ox, oz] = self.offset(p[1]);
        let q = [p[0] - ox, p[1], p[2] - oz];
        let n = [0, 1, 2].map(|k| (q[k] - self.lo[k]).div_euclid(self.cell[k]));
        if (0..3).any(|k| n[k] < 0 || n[k] >= self.dims[k] as i32) {
            return None;
        }
        Some(n[0] as usize + self.dims[0] * (n[1] as usize + self.dims[1] * n[2] as usize))
    }

    fn holds(&self, p: [i32; 3], inset: i32) -> bool {
        let [ox, oz] = self.offset(p[1]);
        let q = [p[0] - ox, p[1], p[2] - oz];
        (0..3).all(|k| q[k] >= self.lo[k] + inset && q[k] < self.lo[k] + self.cell[k] * self.dims[k] as i32 - inset)
    }

    fn cut(&mut self, centre: [i32; 3], reach: i32, shape: &impl Fn([i32; 3]) -> i32) -> u32 {
        let band = self.cell.iter().sum::<i32>();
        let (below, above) = (self.offset(centre[1] - reach), self.offset(centre[1] + reach));
        let range = [0, 1, 2].map(|k| {
            let (least, most) = match k {
                1 => (0, 0),
                _ => (below[k / 2].min(above[k / 2]), below[k / 2].max(above[k / 2])),
            };
            let index = |v: i32| (v - self.lo[k]).div_euclid(self.cell[k]).clamp(0, self.dims[k] as i32 - 1) as usize;
            index(centre[k] - reach - most)..=index(centre[k] + reach - least)
        });
        let [xs, ys, zs] = range;
        let mut removed = 0;
        for k in zs {
            for j in ys.clone() {
                let y = self.centre(1, j);
                let [ox, oz] = self.offset(y);
                let z = self.centre(2, k) + oz;
                for i in xs.clone() {
                    let at = i + self.dims[0] * (j + self.dims[1] * k);
                    if i32::from(self.depth[at]) <= -band {
                        continue;
                    }
                    let d = shape([self.centre(0, i) + ox, y, z]).min(DEPTH_MAX);
                    if d <= -band || d <= i32::from(self.carve[at]) {
                        continue;
                    }
                    if d > 0 && self.carve[at] <= 0 && self.depth[at] > 0 {
                        removed += 1;
                    }
                    self.carve[at] = d as i16;
                }
            }
        }
        removed
    }

    fn slice(&self, j: usize, piece: &Piece, fire: Option<&Burn>, bits: &mut Vec<Bit>) {
        let y = self.centre(1, j);
        let [ox, oz] = self.offset(y);
        let [nx, ny, nz] = self.dims;
        bits.clear();
        let (mut soot, mut fuelled) = (0_i64, 0_i64);
        for k in 0..nz {
            let z = self.centre(2, k) + oz;
            for i in 0..nx {
                let at = i + nx * (j + ny * k);
                if self.depth[at] <= 0 {
                    continue;
                }
                let p = [self.centre(0, i) + ox, y, z];
                if !piece.keeps(p) {
                    continue;
                }
                let whole = self.carve[at] <= 0;
                if whole && let Some(burnt) = fire.and_then(|f| f.burnt(p)) {
                    soot += i64::from(burnt);
                    fuelled += 1;
                }
                bits.push(Bit { at: [p[0], z], whole: 512, left: if whole { 512 } else { 0 } });
            }
        }
        let weak = if fuelled > 0 { div_round(soot * 2, fuelled) } else { 0 };
        for bit in bits.iter_mut().filter(|b| b.left > 0) {
            bit.left -= weak;
        }
    }

    fn encode(&self, out: &mut Vec<u8>) {
        put_ints(out, &self.lo);
        put_ints(out, &self.cell);
        put_ints(out, &self.shear);
        put_int(out, self.radius);
        put_ints(out, &self.axis[0]);
        put_ints(out, &self.axis[1]);
        self.spans[0].encode(self.dims[2], out);
        self.spans[1].encode(self.dims[0], out);
        let mask: Vec<bool> = self.carve.iter().map(|&d| d > EMPTY).collect();
        let carve: Vec<i32> = self.carve.iter().map(|&d| i32::from(d)).collect();
        put_mask(out, &mask);
        put_grid(out, &carve, &mask, self.dims[0], Guess::Line);
    }

    fn decode(dims: [usize; 3], input: &mut &[u8]) -> Option<Region> {
        let lo = take_ints(input, -FAR..=FAR)?;
        let cell = take_ints(input, 1..=1 << 16)?;
        let shear = take_ints(input, -SHEAR_MAX..=SHEAR_MAX)?;
        let radius = take_int(input, 0..=FAR)?;
        let axis = [take_ints(input, -FAR..=FAR)?, take_ints(input, -FAR..=FAR)?];
        let spans = [Spans::decode(dims[2], dims[1], input)?, Spans::decode(dims[0], dims[1], input)?];
        let mask = take_mask(input, dims.iter().product())?;
        let carved = take_grid(input, &mask, dims[0], Guess::Line, i32::from(EMPTY) + 1..=DEPTH_MAX)?;
        let carve = carved.iter().zip(&mask).map(|(&d, &m)| if m { d as i16 } else { EMPTY }).collect();
        let depth = depths(lo, cell, dims, &spans);
        Some(Region { lo, cell, dims, shear, radius, axis, depth, carve, spans })
    }
}

impl Clip {
    fn encode(&self, out: &mut Vec<u8>) {
        put_ints(out, &self.normal);
        put_ints(out, &[self.offset, self.side, self.amplitude, self.kind as i32, self.seed]);
        put_ints(out, &self.at);
    }

    fn decode(input: &mut &[u8]) -> Option<Clip> {
        Some(Clip {
            normal: take_ints(input, -1024..=1024)?,
            offset: take_int(input, -FAR..=FAR)?,
            side: take_int(input, -1..=1).filter(|&s| s != 0)?,
            amplitude: take_int(input, 0..=FAR)?,
            kind: [ClipKind::Splinter, ClipKind::Conchoidal, ClipKind::Cleft][take_int(input, 0..=2)? as usize],
            seed: take_int(input, 0..=4095)?,
            at: take_ints(input, -FAR..=FAR)?,
        })
    }
}

impl Piece {
    pub fn keeps(&self, p: [i32; 3]) -> bool {
        self.clips.iter().all(|c| c.side * (along(c.normal, p) - c.offset) >= 0)
    }

    pub fn pose_at(&self, tick: u64) -> PieceQ {
        match (&self.fall, self.fell_tick) {
            (Some(fall), Some(fell)) => fall.pose(fell, tick),
            _ => PieceQ::STILL,
        }
    }

    fn ends_near(&self, y: i32, reach: i32) -> bool {
        self.clips.iter().any(|c| c.normal[1].abs() > 1000 && (y - c.offset).abs() < reach)
    }

    fn top(&self, whole: i32) -> i32 {
        self.clips.iter().filter(|c| c.normal[1] > 1000 && c.side < 0).map(|c| c.offset).fold(whole, i32::min)
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(u8::from(self.anchored) | u8::from(self.fell_tick.is_some()) << 1);
        if let Some(tick) = self.fell_tick {
            put_uint(out, tick);
        }
        put_ints(out, &self.towards);
        fall::put_fall(out, &self.fall);
        out.push(self.clips.len() as u8);
        for clip in &self.clips {
            clip.encode(out);
        }
    }

    fn decode(input: &mut &[u8]) -> Option<Piece> {
        let flags = take_byte(input).filter(|&f| f < 4)?;
        let fell_tick = if flags & 2 != 0 { Some(take_uint(input)?) } else { None };
        let towards = take_ints(input, -1024..=1024)?;
        let fall = fall::take_fall(input)?;
        let count = usize::from(take_byte(input)?);
        if count > CLIPS_MAX {
            return None;
        }
        let clips = (0..count).map(|_| Clip::decode(input)).collect::<Option<Vec<_>>>()?;
        Some(Piece { clips, anchored: flags & 1 != 0, fell_tick, towards, fall })
    }
}

impl Gust {
    fn of(wind: &WindQ, yaw_q16: i32) -> Gust {
        let [x, z] = unturned(yaw_q16, [wind.x, wind.z]);
        Gust { push: [x, 0, z], speed: wind.speed }
    }
}

fn modulus(bits: &[Bit], u: [i32; 3], amount: impl Fn(&Bit) -> i64) -> i64 {
    let total: i64 = bits.iter().map(&amount).sum();
    if total == 0 {
        return 0;
    }
    let centre = [0, 1].map(|k| div_round(bits.iter().map(|b| i64::from(b.at[k]) * amount(b)).sum(), total));
    let (mut spread, mut most) = (0_i64, 1_i64);
    for bit in bits {
        let part = amount(bit);
        if part == 0 {
            continue;
        }
        let (dx, dz) = (i64::from(bit.at[0]) - centre[0], i64::from(bit.at[1]) - centre[1]);
        let s = (dx * i64::from(u[0]) + dz * i64::from(u[2])) / 1024;
        spread += s * s * part;
        most = most.max(s.abs());
    }
    spread / most
}

fn missing_side(bits: &[Bit], gust: Gust) -> [i32; 3] {
    let whole: i64 = bits.iter().map(|b| b.whole).sum();
    let left: i64 = bits.iter().map(|b| b.left).sum();
    let towards = if whole > 0 && left > 0 {
        let mean = |k: usize, amount: &dyn Fn(&Bit) -> i64, total: i64| {
            div_round(bits.iter().map(|b| i64::from(b.at[k]) * amount(b)).sum::<i64>() * 16, total)
        };
        let gap = |k: usize| mean(k, &|b| b.whole, whole) - mean(k, &|b| b.left, left);
        let blown = |k: usize| i64::from(gust.push[k]) * i64::from(gust.speed) * WIND_LEAN_MM * 16 / (1024 * 1024);
        unit_of([gap(0) + blown(0), 0, gap(1) + blown(2)], 1024)
    } else {
        [0; 3]
    };
    if towards != [0; 3] {
        return towards;
    }
    let blown = unit(gust.push);
    if blown == [0; 3] { [1024, 0, 0] } else { blown }
}

fn judge(bits: &[Bit], hold: i32, gust: Gust) -> (i64, [i32; 3]) {
    let u = missing_side(bits, gust);
    let stiff = modulus(bits, u, |b| b.whole).max(1);
    let ratio = modulus(bits, u, |b| b.left) * 1024 / stiff;
    let whole: i64 = bits.iter().map(|b| b.whole).sum();
    let area = bits.iter().map(|b| b.left).sum::<i64>() * 1024 / whole.max(1);
    let push = i64::from(along(u, gust.push).max(0)) * i64::from(gust.speed) >> 10;
    (ratio.min(area) - i64::from(hold) * (1024 + push) / 1024, u)
}

fn sideways(dir: [i32; 3]) -> [i32; 3] {
    let across = cross(dir, [0, 1024, 0]);
    if dir[1].abs() > 900 || across == [0; 3] { cross(dir, [1024, 0, 0]) } else { across }
}

impl Broken {
    pub fn new(key: BodyKey, material: u8) -> Broken {
        let whole = Piece { clips: Vec::new(), anchored: true, fell_tick: None, towards: [0; 3], fall: None };
        Broken {
            key,
            material,
            yaw_q16: 0,
            top_mm: 0,
            strikes: 0,
            regions: Vec::new(),
            pieces: vec![whole],
            cracks: Vec::new(),
            notches: Vec::new(),
        }
    }

    pub fn key(&self) -> BodyKey {
        self.key
    }

    pub fn material(&self) -> u8 {
        self.material
    }

    pub fn strikes(&self) -> u32 {
        self.strikes
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    pub fn pose(piece: &Piece, _shape: &Shape, tick: u64) -> PieceQ {
        piece.pose_at(tick)
    }

    pub fn poses(&self, tick: u64) -> Vec<PieceQ> {
        self.pieces.iter().map(|p| p.pose_at(tick)).collect()
    }

    pub fn moving(&self, tick: u64) -> bool {
        self.pieces.iter().any(|p| p.fall.is_some() && p.pose_at(tick).moving)
    }

    pub fn piece_at(&self, point: [i32; 3]) -> usize {
        self.pieces.iter().position(|p| p.keeps(point)).unwrap_or(0)
    }

    pub fn carved_at(&self, point: [i32; 3]) -> bool {
        self.regions.iter().any(|r| r.cell_at(point).is_some_and(|at| r.carve[at] > 0))
    }

    pub fn solid_at(&self, point: [i32; 3]) -> bool {
        let mut found = false;
        for region in &self.regions {
            let Some(at) = region.cell_at(point) else { continue };
            if region.carve[at] > 0 {
                return false;
            }
            found |= region.depth[at] > 0;
        }
        found
    }

    fn matter(&self) -> Material {
        material::of(self.material)
    }

    fn seed(&self) -> i32 {
        (self.key.0 ^ self.key.0 >> 32) as i32
    }

    fn region_for(&mut self, shape: &Shape, point: [i32; 3]) -> Option<usize> {
        let bole = self.matter().bole;
        if !bole && self.regions.is_empty() {
            let frame = Frame::lump(&shape.triangles, point, false)?;
            self.regions.push(Region::build(&shape.triangles, &frame, &[])?);
        }
        let first = if bole { 0 } else { 1 };
        if let Some(n) = (first..self.regions.len()).find(|&n| self.regions[n].holds(point, 40)) {
            return Some(n);
        }
        if self.regions.len() >= REGIONS_MAX {
            return self.regions.iter().rposition(|r| r.holds(point, 0));
        }
        let frame = if bole { Frame::bole(&shape.triangles, point) } else { Frame::lump(&shape.triangles, point, true) }?;
        self.regions.push(Region::build(&shape.triangles, &frame, &self.regions)?);
        Some(self.regions.len() - 1)
    }

    fn carve(&mut self, centre: [i32; 3], reach: i32, shape: impl Fn([i32; 3]) -> i32) -> u32 {
        let coarse = usize::from(!self.matter().bole && self.regions.len() > 1);
        self.regions.iter_mut().skip(coarse).map(|r| r.cut(centre, reach, &shape)).sum()
    }

    fn nearest(&self, point: [i32; 3]) -> Option<(usize, [i32; 3])> {
        let away = |p: [i32; 3]| (0..3).map(|k| i64::from(p[k] - point[k]).pow(2)).sum::<i64>();
        let solid = |r: &Region, at: usize| (r.depth[at] > 0 && r.carve[at] <= 0).then(|| r.point(at));
        let cells = self.regions.iter().flat_map(|r| (0..r.carve.len()).filter_map(move |at| solid(r, at)));
        let near = cells.map(|p| (away(p), p)).filter(|&(d, _)| d <= i64::from(SNAP_MM).pow(2));
        let (_, hit) = near.filter(|&(_, p)| self.solid_at(p)).min()?;
        Some((self.piece_at(hit), hit))
    }

    fn surface(&self, point: [i32; 3], dir: [i32; 3]) -> Option<(usize, [i32; 3])> {
        let from = stepped(point, dir, -70);
        let first = self.piece_at(point);
        std::iter::once(first).chain((0..self.pieces.len()).filter(|&n| n != first)).find_map(|n| {
            let inside = |&p: &[i32; 3]| self.solid_at(p) && self.pieces[n].keeps(p);
            (0..=900).step_by(4).map(|s| stepped(from, dir, s)).find(inside).map(|p| (n, p))
        })
    }

    fn thickness(&self, piece: usize, from: [i32; 3], dir: [i32; 3]) -> i32 {
        let whole = |p: [i32; 3]| self.regions.iter().any(|r| r.cell_at(p).is_some_and(|at| r.depth[at] > 0));
        (0..=4000)
            .step_by(12)
            .filter(|&s| {
                let p = stepped(from, dir, s);
                whole(p) && self.pieces[piece].keeps(p)
            })
            .last()
            .unwrap_or(0)
    }

    fn split(&mut self, index: usize, clip: Clip, towards: [i32; 3], tick: u64) -> Option<Split> {
        let piece = &self.pieces[index];
        if self.pieces.len() >= PIECES_MAX || piece.clips.len() >= CLIPS_MAX {
            return None;
        }
        let mut over = Piece { anchored: false, ..piece.clone() };
        over.clips.push(Clip { side: 1, ..clip });
        self.pieces[index].clips.push(Clip { side: -1, ..clip });
        self.pieces.push(over);
        Some(Split { under: index as u8, over: self.pieces.len() as u8 - 1, towards, clip, tick })
    }

    fn launch(&mut self, split: &Split, centre: [i32; 2], radius: i32) {
        let bole = self.matter().bole;
        let (under, over) = (usize::from(split.under), usize::from(split.over));
        if let Some(fall) = &mut self.pieces[over].fall {
            fall.part(split.clip.normal, GAP_MM, split.tick);
            return;
        }
        let top = self.pieces[over].top(self.top_mm);
        let towards = [split.towards[0], split.towards[2]];
        let mut start = |index: usize, fall: Fall, towards: [i32; 3]| {
            let piece = &mut self.pieces[index];
            piece.fell_tick = Some(split.tick);
            piece.towards = towards;
            piece.fall = Some(fall);
        };
        if bole {
            let ahead = unit([towards[0], 0, towards[1]]);
            let lift = split.clip.normal[1].abs() > 700;
            let edge = [centre[0] + ahead[0] * radius / 1280, centre[1] + ahead[2] * radius / 1280];
            let height = if lift { split.clip.offset } else { 0 };
            start(over, Fall::hinge([edge[0], height, edge[1]], towards, radius, top), split.towards);
            return;
        }
        let n = split.clip.normal;
        let ahead = if n[0].abs().max(n[2].abs()) > 205 { [n[0], n[2]] } else { [1024, 0] };
        let base = self.regions.first().map_or(0, |r| (r.lo[1] + 60).max(0));
        let pivot = [centre[0], base, centre[1]];
        start(over, Fall::tip(pivot, ahead, radius, true), n);
        start(under, Fall::tip(pivot, ahead.map(|v| -v), radius, false), n.map(|v| -v));
    }

    pub fn land(&mut self, split: &Split, shape: &Shape, ground: &dyn Ground) {
        self.fit(split, shape, Some(ground));
    }

    fn fit(&mut self, split: &Split, shape: &Shape, ground: Option<&dyn Ground>) {
        for index in [split.under, split.over].map(usize::from) {
            let Some(piece) = self.pieces.get_mut(index) else { continue };
            if piece.fell_tick != Some(split.tick) {
                continue;
            }
            if let Some(mut fall) = piece.fall {
                fall.fit(shape, ground, |p| piece.keeps(p));
                piece.fall = Some(fall);
            }
        }
    }

    fn weakest(&self, piece: &Piece, fire: Option<&Burn>, gust: Gust) -> Option<Failure> {
        let hold = if piece.anchored { self.matter().hold } else { self.matter().hold * 3 / 4 };
        let mut worst: Option<Failure> = None;
        let mut keep = |found: Failure| {
            if found.load < 0 && worst.as_ref().is_none_or(|w| found.load < w.load) {
                worst = Some(found);
            }
        };
        let mut bits: Vec<Bit> = Vec::new();
        for region in &self.regions {
            for j in 2..region.dims[1] - 2 {
                let y = region.centre(1, j);
                if piece.ends_near(y, region.radius) {
                    continue;
                }
                region.slice(j, piece, fire, &mut bits);
                if bits.len() < 16 || bits.iter().all(|b| b.left > 492) {
                    continue;
                }
                let (load, towards) = judge(&bits, hold, gust);
                keep(Failure { load, y, towards, centre: across(region.axis, y), radius: region.radius });
            }
        }
        let Some(fire) = fire else { return worst };
        for (y, cells) in fire.wood_levels() {
            let covered = |r: &Region| y >= r.lo[1] && y < r.lo[1] + r.cell[1] * r.dims[1] as i32;
            if self.regions.iter().any(covered) {
                continue;
            }
            bits.clear();
            bits.extend(
                cells
                    .iter()
                    .filter(|c| piece.keeps([c.at[0], y, c.at[1]]))
                    .map(|c| Bit { at: c.at, whole: 512 * c.area, left: (512 - 2 * i64::from(c.burnt)) * c.area }),
            );
            let whole: i64 = bits.iter().map(|b| b.whole).sum();
            if whole == 0 || bits.iter().map(|b| b.left).sum::<i64>() * 512 > whole * 492 {
                continue;
            }
            let centre = [0, 1].map(|k| div_round(bits.iter().map(|b| i64::from(b.at[k]) * b.whole).sum(), whole) as i32);
            let spread: i64 = bits
                .iter()
                .map(|b| {
                    let (dx, dz) = (i64::from(b.at[0] - centre[0]), i64::from(b.at[1] - centre[1]));
                    (dx * dx + dz * dz).isqrt() * b.whole
                })
                .sum();
            let radius = (spread / whole).clamp(40, 900) as i32;
            if piece.ends_near(y, radius) {
                continue;
            }
            let (load, towards) = judge(&bits, hold, gust);
            keep(Failure { load, y, towards, centre, radius });
        }
        worst
    }

    pub fn support(&mut self, fire: Option<&Burn>, wind: WindQ, tick: u64) -> Option<Split> {
        let m = self.matter();
        if !m.bole || (self.regions.is_empty() && fire.is_none()) {
            return None;
        }
        let gust = Gust::of(&wind, fire.map_or(self.yaw_q16, Burn::yaw_q16));
        if self.top_mm == 0 {
            self.top_mm = fire.map_or(0, Burn::top_mm);
        }
        for index in 0..self.pieces.len() {
            let piece = &self.pieces[index];
            if piece.fall.is_some() && piece.pose_at(tick).moving {
                continue;
            }
            let Some(found) = self.weakest(piece, fire, gust) else { continue };
            let ragged = i64::from(found.radius * m.fibrous) * i64::from(150 - (m.brittle >> 1).min(100));
            let clip = Clip {
                normal: [0, 1024, 0],
                offset: found.y,
                side: 1,
                amplitude: div_round(ragged, 255 * 270) as i32,
                kind: ClipKind::Splinter,
                seed: (mix3(self.seed(), tick as i32, found.y) & 4095) as i32,
                at: [0, found.y, 0],
            };
            if let Some(made) = self.split(index, clip, found.towards, tick) {
                self.launch(&made, found.centre, found.radius);
                return Some(made);
            }
        }
        None
    }

    fn hew(&mut self, m: &Material, piece: usize, hit: [i32; 3], dir: [i32; 3], power: i32, tick: u64) -> (u32, Option<Cleave>) {
        let depth = div_round(i64::from(power) * 2, 5).clamp(4, 110) as i32;
        let edge = if dir[1].abs() > 900 { cross([1024, 0, 0], dir) } else { cross([0, 1024, 0], dir) };
        let normal = cross(dir, edge);
        let up = if normal[1] < 0 { normal.map(|v| -v) } else { normal };
        let near = |n: &Notch| {
            let (dx, dy, dz) = (n.at[0] - hit[0], n.at[1] - hit[1], n.at[2] - hit[2]);
            usize::from(n.piece) == piece && dy.abs() < 150 && dx.abs() < 280 && dz.abs() < 280 && dx * dx + dz * dz < 280 * 280
        };
        let slot = self.notches.iter().position(near).unwrap_or_else(|| {
            if self.notches.len() >= NOTCHES_MAX {
                self.notches.remove(0);
            }
            self.notches.push(Notch { piece: piece as u8, at: hit, count: 0 });
            self.notches.len() - 1
        });
        let notch = &mut self.notches[slot];
        notch.count = (notch.count + 1).min(1 << 20);
        let (count, level) = (notch.count, notch.at[1]);
        let mouth = (18 + count * 13).min(150);
        let (half, tip) = (120, depth + 6);
        let lean = (mix3(self.seed(), self.strikes as i32, tick as i32) % 141) as i32 - 70;
        let tilt = lean + if count % 2 == 1 { -25 } else { 25 };
        let start = [hit[0], div_round(i64::from(hit[1]) + i64::from(level) * 3, 4) as i32, hit[2]];
        let wedge = |start: [i32; 3], tip: i32, p: [i32; 3]| {
            let r = [p[0] - start[0], p[1] - start[1], p[2] - start[2]];
            let (s, a, b) = (along(dir, r), along(up, r), along(edge, r));
            let open = mouth * (tip - s).clamp(0, tip) / tip + 9;
            let slot = open - (a - s * tilt / 1024).abs();
            let blade = half - b.abs() + ((tip - s) >> 1).min(0);
            slot.min(blade).min(tip - s)
        };
        let reach = |tip: i32| mouth.max(half * 2).max(tip) + 90;
        let mut removed = self.carve(start, reach(tip), |p| wedge(start, tip, p));
        if removed == 0 {
            let struck: Vec<[i32; 3]> = self.regions.iter().filter_map(|r| r.cell_at(hit).map(|at| r.point(at))).collect();
            let tip = struck.iter().map(|c| 2 * along(dir, [0, 1, 2].map(|k| c[k] - hit[k]))).fold(tip, i32::max);
            removed = self.carve(hit, reach(tip), |p| {
                let bite = wedge(hit, tip, p);
                if struck.contains(&p) { bite.max(1) } else { bite }
            });
        }
        let cleave = (dir[1].abs() > 600).then(|| Cleave {
            normal: edge,
            advance: div_round(i64::from(power * (256 - m.across * 16).max(40)), 160) as i32 + 20,
            hit,
            dir,
        });
        (removed, cleave)
    }

    fn chip(&mut self, m: &Material, hit: [i32; 3], dir: [i32; 3], power: i32) -> (u32, Cleave) {
        let radius = (75 + div_round(i64::from(power * m.brittle), 100)).clamp(40, 240) as i32;
        let side = sideways(dir);
        let up = cross(side, dir);
        let key = self.seed();
        let removed = self.carve(hit, radius + 90, |p| {
            let r = [p[0] - hit[0], p[1] - hit[1], p[2] - hit[2]];
            let (s, a, b) = (along(dir, r) * 2, along(up, r), along(side, r));
            let far = (i64::from(s) * i64::from(s) + i64::from(a) * i64::from(a) + i64::from(b) * i64::from(b)).isqrt() as i32;
            radius - far + (mix3(p[0] >> 5, p[1] >> 5, p[2] >> 5 ^ key) % 41) as i32 - 20
        });
        let lean = (mix3(key, hit[0] >> 7, hit[2] >> 7) % 601) as i32 - 300;
        let plane = if m.grain > 128 { [1024, lean >> 1, lean] } else { [side[0] + (lean >> 1), side[1] + lean, side[2]] };
        let advance = div_round(i64::from(power * m.brittle), 90) as i32 + 30;
        (removed, Cleave { normal: unit(plane), advance, hit, dir })
    }

    fn fissure(&mut self, m: &Material, piece: usize, region: usize, cleave: Cleave, tick: u64) -> Option<Split> {
        let Cleave { hit, dir, .. } = cleave;
        let near = |c: &Crack| usize::from(c.piece) == piece && (along(c.normal, hit) - c.offset).abs() < 220;
        let slot = self.cracks.iter().position(near).unwrap_or_else(|| {
            if self.cracks.len() >= CRACKS_MAX {
                self.cracks.remove(0);
            }
            let offset = along(cleave.normal, hit);
            self.cracks.push(Crack { piece: piece as u8, normal: cleave.normal, offset, depth: 0, origin: hit, ahead: dir });
            self.cracks.len() - 1
        });
        self.cracks[slot].depth = (self.cracks[slot].depth + cleave.advance).min(1 << 16);
        let Crack { normal, offset, depth, origin, ahead, .. } = self.cracks[slot];
        let straight = cross(normal, ahead);
        let side = if straight == [0; 3] { sideways(ahead) } else { straight };
        let gape = (self.regions[region].cell[0] >> 1).max(9);
        self.carve(hit, depth + 60, |p| {
            let r = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
            let (s, b) = (along(ahead, r), along(side, r).abs());
            (gape - (along(normal, p) - offset).abs()).min(depth - s).min(s + 40).min(depth - b)
        });
        if depth < self.thickness(piece, origin, ahead) * 3 / 4 {
            return None;
        }
        let (amplitude, kind) = if m.fibre {
            (22, ClipKind::Cleft)
        } else {
            (div_round(i64::from(28 * m.brittle), 255) as i32 + 10, ClipKind::Conchoidal)
        };
        let seed = (mix3(self.seed(), tick as i32, offset) & 4095) as i32;
        let clip = Clip { normal, offset, side: 1, amplitude, kind, seed, at: hit };
        let made = self.split(piece, clip, normal, tick)?;
        self.cracks.remove(slot);
        let whole = &self.regions[if m.bole { region } else { 0 }];
        let (centre, radius) = (across(whole.axis, if m.bole { whole.axis[0][1] } else { whole.lo[1] }), whole.radius);
        self.launch(&made, centre, radius);
        Some(made)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn strike(
        &mut self,
        shape: &Shape,
        fire: Option<&Burn>,
        point: [i32; 3],
        direction: [i32; 3],
        energy: i32,
        tick: u64,
        wind: WindQ,
    ) -> Option<Blow> {
        let m = self.matter();
        let dir = unit(direction);
        if dir == [0; 3] || energy <= 0 {
            return None;
        }
        self.yaw_q16 = shape.yaw_q16;
        if self.top_mm == 0 {
            self.top_mm = extent(shape.triangles.iter())?.1[1];
        }
        let region = self.region_for(shape, point)?;
        let (piece, hit) = self.surface(point, dir).or_else(|| self.nearest(point))?;
        self.strikes += 1;
        let tough = i64::from(m.toughness) * i64::from(600 + m.moisture) * i64::from(1024 + dir[1].abs());
        let power = div_round(i64::from(energy.min(1000)) * 100 * 600 * 1024, tough).max(1) as i32;
        let (removed, cleave) = if m.fibre {
            self.hew(&m, piece, hit, dir, power, tick)
        } else {
            let (removed, cleave) = self.chip(&m, hit, dir, power);
            (removed, Some(cleave))
        };
        let cracked = cleave.is_some();
        let mut split = cleave.and_then(|c| self.fissure(&m, piece, region, c, tick));
        if split.is_none() {
            split = self.support(fire, wind, tick);
        }
        if let Some(made) = &split {
            self.fit(made, shape, None);
        }
        let kind = match (split.is_some(), cracked) {
            (true, _) => BlowKind::Break,
            (false, true) => BlowKind::Crack,
            (false, false) => BlowKind::Chip,
        };
        Some(Blow { kind, material: self.material, point: hit, direction: dir, piece: piece as u8, removed, split })
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.key.0.to_le_bytes());
        out.push(self.material);
        put_ints(out, &[self.yaw_q16, self.top_mm]);
        put_uint(out, u64::from(self.strikes));
        out.push(self.regions.len() as u8);
        for region in &self.regions {
            region.encode(out);
        }
        out.push(self.pieces.len() as u8);
        for piece in &self.pieces {
            piece.encode(out);
        }
        out.push(self.cracks.len() as u8);
        for c in &self.cracks {
            out.push(c.piece);
            put_ints(out, &c.normal);
            put_ints(out, &[c.offset, c.depth]);
            put_ints(out, &c.origin);
            put_ints(out, &c.ahead);
        }
        out.push(self.notches.len() as u8);
        for n in &self.notches {
            out.push(n.piece);
            put_ints(out, &n.at);
            put_int(out, n.count);
        }
    }

    pub fn decode(input: &mut &[u8]) -> Option<Broken> {
        let (key, rest) = input.split_first_chunk::<8>()?;
        *input = rest;
        let key = BodyKey(u64::from_le_bytes(*key));
        let material = take_byte(input)?;
        let dims = if material::of(material).bole { BOLE_DIMS } else { LUMP_DIMS };
        let yaw_q16 = take_int(input, i32::MIN..=i32::MAX)?;
        let top_mm = take_int(input, -FAR..=FAR)?;
        let strikes = u32::try_from(take_uint(input)?).ok()?;
        let counted = |input: &mut &[u8], most: usize| take_byte(input).map(usize::from).filter(|&n| n <= most);
        let count = counted(input, REGIONS_MAX)?;
        let regions = (0..count).map(|_| Region::decode(dims, input)).collect::<Option<Vec<_>>>()?;
        let count = counted(input, PIECES_MAX).filter(|&n| n > 0)?;
        let pieces = (0..count).map(|_| Piece::decode(input)).collect::<Option<Vec<_>>>()?;
        let known = |piece: u8| usize::from(piece) < count;
        let cracks = (0..counted(input, CRACKS_MAX)?)
            .map(|_| {
                Some(Crack {
                    piece: take_byte(input).filter(|&p| known(p))?,
                    normal: take_ints(input, -1024..=1024)?,
                    offset: take_int(input, -FAR..=FAR)?,
                    depth: take_int(input, 0..=1 << 16)?,
                    origin: take_ints(input, -FAR..=FAR)?,
                    ahead: take_ints(input, -1024..=1024)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let notches = (0..counted(input, NOTCHES_MAX)?)
            .map(|_| {
                Some(Notch {
                    piece: take_byte(input).filter(|&p| known(p))?,
                    at: take_ints(input, -FAR..=FAR)?,
                    count: take_int(input, 0..=1 << 20)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Broken { key, material, yaw_q16, top_mm, strikes, regions, pieces, cracks, notches })
    }
}
