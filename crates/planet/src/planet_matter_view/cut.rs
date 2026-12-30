use super::field::{Bounds, Field};
use super::marks::Stem;
use crate::planet_lod::yield_slice::yield_slice;
use crate::planet_veg::shore::THICKET;
use crate::planet_veg::shore_mesh::{BARK, DRIFT, FIBRE, SPLIT};
use bevy::math::{DAffine3, DVec3, Vec2, Vec3};
use bevy::mesh::{Indices, Mesh, MeshVertexAttribute, VertexAttributeValues};
use jayzee_world::breakage::{Broken, ClipKind, Piece};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const CUT_UV: f32 = 16.0;
pub const SHORE_CUT_UV: f32 = 48.0;
const BARK_UV_LIMIT: f32 = -0.5;
const BLOCK: usize = 6;
const WORK_PER_SLICE: usize = 400;
pub const PART_VERTICES_MAX: usize = 8192;
const LATTICE_MAX: usize = 1 << 12;
const TRIANGLES_MAX: usize = 1 << 17;
const TETS: [[usize; 4]; 6] = [[0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7], [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7]];
const LATTICE_SKEW: Vec3 = Vec3::new(0.371_3, 0.413_7, 0.437_9);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    Tree,
    Rock,
    Shore(u32),
}

pub fn shore_kind(uv: [f32; 2]) -> u32 {
    ((uv[0] + 0.5) * 0.5).floor() as u32
}

impl Look {
    pub fn is_leaf(self, uv: [f32; 2]) -> bool {
        match self {
            Look::Tree => uv[0] > BARK_UV_LIMIT,
            Look::Rock => false,
            Look::Shore(class) => match shore_kind(uv) {
                BARK | DRIFT | SPLIT => false,
                FIBRE => class < THICKET,
                _ => true,
            },
        }
    }

    fn cut_uv(self) -> f32 {
        if matches!(self, Look::Shore(_)) { SHORE_CUT_UV } else { CUT_UV }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CutPiece {
    pub piece: usize,
    pub stem: Option<Stem>,
    pub geometry: Geometry,
    pub centre: Vec3,
    pub radius: f32,
}

impl Geometry {
    pub fn of(mesh: &Mesh) -> Option<Geometry> {
        let floats = |id: MeshVertexAttribute| Some(mesh.try_attribute(id).ok()?.as_float3()?.to_vec());
        let VertexAttributeValues::Float32x2(uvs) = mesh.try_attribute(Mesh::ATTRIBUTE_UV_0).ok()? else { return None };
        let Indices::U32(indices) = mesh.try_indices().ok()? else { return None };
        Some(Geometry { positions: floats(Mesh::ATTRIBUTE_POSITION)?, normals: floats(Mesh::ATTRIBUTE_NORMAL)?, uvs: uvs.clone(), indices: indices.clone() })
    }
}

pub(super) type Key = [u32; 3];

pub(super) fn key(p: Vec3) -> Key {
    p.to_array().map(|v| (v + 0.0).to_bits())
}

#[derive(Default)]
pub(super) struct Pace(usize);

impl Pace {
    pub(super) async fn spend(&mut self, work: usize) {
        self.0 += work;
        if self.0 >= WORK_PER_SLICE {
            self.0 = 0;
            yield_slice().await;
        }
    }
}

#[derive(Clone, Copy)]
struct Corner {
    position: Vec3,
    normal: Vec3,
    uv: Vec2,
    solid: f64,
    away: f64,
    source: Option<u32>,
}

fn canonical(a: Corner, b: Corner) -> (Corner, Corner) {
    let order = |p: Vec3| p.to_array().map(|v| (v + 0.0).to_bits());
    if order(a.position) <= order(b.position) { (a, b) } else { (b, a) }
}

#[derive(Default)]
struct Out {
    geometry: Geometry,
    kept: HashMap<u32, u32>,
    made: HashMap<[u32; 8], u32>,
}

impl Out {
    fn push(&mut self, position: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        let index = self.geometry.positions.len() as u32;
        self.geometry.positions.push(position.to_array());
        self.geometry.normals.push(normal.to_array());
        self.geometry.uvs.push(uv.to_array());
        index
    }

    fn corner(&mut self, corner: &Corner) -> u32 {
        if let Some(source) = corner.source {
            if let Some(index) = self.kept.get(&source) {
                return *index;
            }
            let index = self.push(corner.position, corner.normal, corner.uv);
            self.kept.insert(source, index);
            return index;
        }
        let [px, py, pz] = key(corner.position);
        let [nx, ny, nz] = key(corner.normal);
        let name = [px, py, pz, nx, ny, nz, corner.uv.x.to_bits(), corner.uv.y.to_bits()];
        if let Some(index) = self.made.get(&name) {
            return *index;
        }
        let index = self.push(corner.position, corner.normal, corner.uv);
        self.made.insert(name, index);
        index
    }

    fn triangle(&mut self, corners: [u32; 3]) {
        let [a, b, c] = corners.map(|corner| key(Vec3::from_array(self.geometry.positions[corner as usize])));
        if a != b && b != c && c != a {
            self.geometry.indices.extend(corners);
        }
    }
}

struct Cutter<'a> {
    look: Look,
    field: Field<'a>,
    piece: &'a Piece,
    out: Out,
    rim: Vec<[Vec3; 2]>,
    step_mm: f64,
    most: usize,
    added: usize,
}

struct TooFine;

impl Cutter<'_> {
    fn solid(&self, p: Vec3) -> f64 {
        self.field.solid(self.piece, self.field.body(p))
    }

    fn needs_split(&self, a: &Corner, b: &Corner) -> bool {
        let length = f64::from((a.position - b.position).length()) * self.field.mm_per_unit;
        length > self.step_mm && a.away.min(b.away) < length * 1.25
    }

    fn middle(&self, a: &Corner, b: &Corner) -> Corner {
        let position = (a.position + b.position) * 0.5;
        let away = self.field.away(self.piece, self.field.body(position));
        Corner { position, normal: (a.normal + b.normal).normalize_or(a.normal), uv: (a.uv + b.uv) * 0.5, solid: self.solid(position), away, source: None }
    }

    fn crossing(a: Corner, b: Corner) -> Corner {
        let (lo, hi) = canonical(a, b);
        let t = (lo.solid / (lo.solid - hi.solid)) as f32;
        Corner { position: lo.position + (hi.position - lo.position) * t, normal: lo.normal.lerp(hi.normal, t).normalize_or(lo.normal), uv: lo.uv.lerp(hi.uv, t), solid: 0.0, away: 0.0, source: None }
    }

    async fn skin(&mut self, triangle: [Corner; 3], pace: &mut Pace) -> Result<(), TooFine> {
        let mut waiting = vec![triangle];
        while let Some(corners) = waiting.pop() {
            let marks = [0, 1, 2].map(|at| self.needs_split(&corners[at], &corners[(at + 1) % 3]));
            let splits = marks.iter().filter(|mark| **mark).count();
            self.added += splits;
            if self.added > self.most {
                return Err(TooFine);
            }
            pace.spend(1 + splits * 3).await;
            match splits {
                0 => self.clip(corners),
                1 => {
                    let at = marks.iter().position(|mark| *mark).unwrap_or(0);
                    let [a, b, c] = [0, 1, 2].map(|k| corners[(at + k) % 3]);
                    let m = self.middle(&a, &b);
                    waiting.extend([[a, m, c], [m, b, c]]);
                }
                2 => {
                    let whole = marks.iter().position(|mark| !*mark).unwrap_or(0);
                    let [c, a, b] = [0, 1, 2].map(|k| corners[(whole + k) % 3]);
                    let (m, n) = (self.middle(&a, &b), self.middle(&b, &c));
                    waiting.extend([[m, b, n], [a, m, n], [a, n, c]]);
                }
                _ => {
                    let [a, b, c] = corners;
                    let (m, n, o) = (self.middle(&a, &b), self.middle(&b, &c), self.middle(&c, &a));
                    waiting.extend([[a, m, o], [m, b, n], [o, n, c], [m, n, o]]);
                }
            }
        }
        Ok(())
    }

    fn clip(&mut self, corners: [Corner; 3]) {
        let mut ring: Vec<Corner> = Vec::with_capacity(4);
        let (mut leaves, mut enters) = (None, None);
        for at in 0..3 {
            let (a, b) = (corners[at], corners[(at + 1) % 3]);
            if a.solid >= 0.0 {
                ring.push(a);
            }
            if (a.solid >= 0.0) != (b.solid >= 0.0) {
                let cut = Self::crossing(a, b);
                if a.solid >= 0.0 {
                    leaves = Some(cut.position);
                } else {
                    enters = Some(cut.position);
                }
                ring.push(cut);
            }
        }
        if let (Some(from), Some(to)) = (leaves, enters)
            && key(from) != key(to)
        {
            self.rim.push([from, to]);
        }
        let ring: Vec<u32> = ring.iter().map(|corner| self.out.corner(corner)).collect();
        for at in 2..ring.len() {
            self.out.triangle([ring[0], ring[at - 1], ring[at]]);
        }
    }

    fn face_vertex(&mut self, position: Vec3, on_skin: bool) -> u32 {
        let outward = self.field.outward(self.piece, position);
        let open = self.field.open_sky(self.piece, position, outward);
        let body = self.field.body(position);
        let depth = if on_skin { 0.0 } else { self.field.depth(body).unwrap_or(self.field.radius_mm) };
        self.out.push(position, outward, Vec2::new(self.look.cut_uv() + open, depth.max(0.0) as f32))
    }

    fn needle(&mut self, foot: Vec3, lean: Vec3, length: f32, width: f32) {
        let side = lean.any_orthonormal_vector();
        let other = lean.cross(side) * 0.35;
        let ring = [0.0f32, 2.1, 4.2].map(|turn| foot + (side * turn.cos() + other * turn.sin()) * width - lean * width * 2.0);
        let tip = foot + lean * length;
        for corners in [[ring[0], ring[1], tip], [ring[1], ring[2], tip], [ring[2], ring[0], tip], [ring[2], ring[1], ring[0]]] {
            let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or(lean);
            let indices = corners.map(|corner| self.out.push(corner, normal, Vec2::new(self.look.cut_uv() + 1.0, self.field.radius_mm as f32 * 0.6)));
            self.out.triangle(indices);
        }
    }
}

fn chained<T: Copy>(links: &[[T; 2]], name: impl Fn(T) -> Key) -> Vec<Vec<T>> {
    let mut from: HashMap<Key, Vec<usize>> = HashMap::new();
    links.iter().enumerate().rev().for_each(|(at, link)| from.entry(name(link[0])).or_default().push(at));
    let mut used = vec![false; links.len()];
    let mut loops = Vec::new();
    for start in 0..links.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let (home, mut at) = (name(links[start][0]), links[start][1]);
        let mut ring = vec![links[start][0]];
        while name(at) != home {
            ring.push(at);
            let next = from.get_mut(&name(at)).and_then(|outs| {
                while let Some(link) = outs.pop() {
                    if !used[link] {
                        return Some(link);
                    }
                }
                None
            });
            let Some(link) = next else { break };
            used[link] = true;
            at = links[link][1];
        }
        if ring.len() > 1 {
            loops.push(ring);
        }
    }
    loops
}

struct Skin<'a> {
    triangles: &'a [[Vec3; 3]],
    slabs: Vec<Vec<u32>>,
    extents: Vec<[Vec3; 2]>,
    origin: Vec3,
    step: f32,
    rays: HashMap<(bool, u32, u32), Vec<(f32, i32)>>,
    inside: HashMap<[usize; 3], f32>,
}

impl<'a> Skin<'a> {
    fn new(triangles: &'a [[Vec3; 3]], step: f32) -> Option<(Skin<'a>, [usize; 3])> {
        let mut lo = Vec3::INFINITY;
        let mut hi = Vec3::NEG_INFINITY;
        triangles.iter().flatten().for_each(|p| (lo, hi) = (lo.min(*p), hi.max(*p)));
        if triangles.is_empty() || !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        let origin = lo - LATTICE_SKEW * step;
        let dims = ((hi - origin) / step).to_array().map(|cells| cells.ceil() as usize + 1);
        if dims.iter().any(|cells| *cells > LATTICE_MAX) {
            return None;
        }
        let count = dims[1].div_ceil(BLOCK);
        let mut slabs = vec![Vec::new(); count];
        let mut extents = vec![[Vec3::INFINITY, Vec3::NEG_INFINITY]; count];
        for (at, corners) in triangles.iter().enumerate() {
            let low = corners.iter().fold(Vec3::INFINITY, |low, p| low.min(*p));
            let high = corners.iter().fold(Vec3::NEG_INFINITY, |high, p| high.max(*p));
            let slab = |y: f32| (((y - origin.y) / (step * BLOCK as f32)) as usize).min(count - 1);
            for index in slab(low.y)..=slab(high.y) {
                slabs[index].push(at as u32);
                extents[index] = [extents[index][0].min(low), extents[index][1].max(high)];
            }
        }
        Some((Skin { triangles, slabs, extents, origin, step, rays: HashMap::new(), inside: HashMap::new() }, dims))
    }

    fn point(&self, at: [usize; 3]) -> Vec3 {
        self.origin + Vec3::from_array(at.map(|n| n as f32)) * self.step
    }

    fn winding(&mut self, across: bool, at: [usize; 3]) -> i32 {
        let (row, along) = if across { (at[0], 2) } else { (at[2], 0) };
        let p = self.point(at);
        let side = 2 - along;
        let (triangles, slabs) = (self.triangles, &self.slabs);
        let ray = self.rays.entry((across, row as u32, at[1] as u32)).or_insert_with(|| {
            let (u, v) = (f64::from(p[side]), f64::from(p.y));
            let mut hits = Vec::new();
            for index in slabs.get(at[1] / BLOCK).into_iter().flatten() {
                let corners = triangles[*index as usize].map(|corner| [f64::from(corner[side]), f64::from(corner.y), f64::from(corner[along])]);
                let area = |a: [f64; 3], b: [f64; 3]| (a[0] - u) * (b[1] - v) - (b[0] - u) * (a[1] - v);
                let [a, b, c] = corners;
                let (wa, wb, wc) = (area(b, c), area(c, a), area(a, b));
                let facing = if wa > 0.0 && wb > 0.0 && wc > 0.0 {
                    1
                } else if wa < 0.0 && wb < 0.0 && wc < 0.0 {
                    -1
                } else {
                    continue;
                };
                hits.push((((a[2] * wa + b[2] * wb + c[2] * wc) / (wa + wb + wc)) as f32, facing));
            }
            hits
        });
        ray.iter().filter(|(reach, _)| *reach < p[along]).map(|(_, facing)| facing).sum()
    }

    fn holds(&mut self, at: [usize; 3]) -> bool {
        self.winding(false, at) != 0 && self.winding(true, at) != 0
    }

    fn within(&mut self, at: [usize; 3]) -> f32 {
        if let Some(held) = self.inside.get(&at) {
            return *held;
        }
        let p = self.point(at);
        let reach = self.step * 2.0;
        let slab = at[1] / BLOCK;
        let near = self.slabs.iter().enumerate().skip(slab.saturating_sub(1)).take(3).flat_map(|(_, held)| held);
        let mut best = reach * reach;
        for index in near {
            let [a, b, c] = self.triangles[*index as usize];
            if p.cmplt(a.min(b).min(c) - reach).any() || p.cmpgt(a.max(b).max(c) + reach).any() {
                continue;
            }
            best = best.min(closest(p, [a, b, c]).distance_squared(p));
        }
        let away = best.sqrt().max(self.step * 0.001);
        let signed = if self.holds(at) { away } else { -away };
        self.inside.insert(at, signed);
        signed
    }
}

fn closest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let share = 1.0 / (va + vb + vc);
    a + ab * (vb * share) + ac * (vc * share)
}

#[derive(Default)]
struct Cap {
    points: Vec<Vec3>,
    inside: Vec<f32>,
    triangles: Vec<[u32; 3]>,
    named: HashMap<(u64, u64), u32>,
}

impl Cap {
    fn edge(&mut self, a: (u64, Vec3, f64, f32), b: (u64, Vec3, f64, f32)) -> u32 {
        let (lo, hi) = if a.0 < b.0 { (a, b) } else { (b, a) };
        *self.named.entry((lo.0, hi.0)).or_insert_with(|| {
            let t = (lo.2 / (lo.2 - hi.2)) as f32;
            self.points.push(lo.1 + (hi.1 - lo.1) * t);
            self.inside.push(lo.3 + (hi.3 - lo.3) * t);
            self.points.len() as u32 - 1
        })
    }

    fn tet(&mut self, corners: [(u64, Vec3, f64, f32); 4]) {
        let (within, without): (Vec<_>, Vec<_>) = corners.into_iter().partition(|corner| corner.2 >= 0.0);
        if within.is_empty() || without.is_empty() {
            return;
        }
        let mean = |group: &[(u64, Vec3, f64, f32)]| group.iter().map(|corner| corner.1).sum::<Vec3>() / group.len() as f32;
        let away = mean(&without) - mean(&within);
        let edges: Vec<_> = match (within.len(), without.len()) {
            (1, _) => without.iter().map(|other| (within[0], *other)).collect(),
            (_, 1) => within.iter().map(|other| (*other, without[0])).collect(),
            _ => vec![(within[0], without[0]), (within[0], without[1]), (within[1], without[1]), (within[1], without[0])],
        };
        let halves: Vec<Vec3> = edges.iter().map(|(a, b)| (a.1 + b.1) * 0.5).collect();
        let mut ring: Vec<u32> = edges.into_iter().map(|(a, b)| self.edge(a, b)).collect();
        if (halves[1] - halves[0]).cross(halves[2] - halves[0]).dot(away) < 0.0 {
            ring.reverse();
        }
        for at in 2..ring.len() {
            self.triangles.push([ring[0], ring[at - 1], ring[at]]);
        }
    }

    fn clipped(self) -> Cap {
        let mut made = Cap::default();
        let mut names: HashMap<(u32, u32), u32> = HashMap::new();
        for triangle in &self.triangles {
            let mut ring = Vec::with_capacity(4);
            for at in 0..3 {
                let (a, b) = (triangle[at], triangle[(at + 1) % 3]);
                let (first, second) = (self.inside[a as usize], self.inside[b as usize]);
                if first >= 0.0 {
                    ring.push(*names.entry((a, a)).or_insert_with(|| {
                        made.points.push(self.points[a as usize]);
                        made.points.len() as u32 - 1
                    }));
                }
                if (first >= 0.0) != (second >= 0.0) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    ring.push(*names.entry((lo, hi)).or_insert_with(|| {
                        let (from, to) = (self.inside[lo as usize], self.inside[hi as usize]);
                        made.points.push(self.points[lo as usize].lerp(self.points[hi as usize], from / (from - to)));
                        made.points.len() as u32 - 1
                    }));
                }
            }
            for at in 2..ring.len() {
                made.triangles.push([ring[0], ring[at - 1], ring[at]]);
            }
        }
        made
    }

    fn rims(&self) -> Vec<Vec<u32>> {
        let sides = |triangle: &[u32; 3]| [0, 1, 2].map(|at| [triangle[at], triangle[(at + 1) % 3]]);
        let all: HashSet<[u32; 2]> = self.triangles.iter().flat_map(sides).collect();
        let open: Vec<[u32; 2]> = self.triangles.iter().flat_map(sides).filter(|[a, b]| !all.contains(&[*b, *a])).collect();
        chained(&open, |index| [index, 0, 0])
    }
}

async fn capped(cutter: &Cutter<'_>, wood: &[[Vec3; 3]], pace: &mut Pace) -> Result<Cap, TooFine> {
    let mut cap = Cap::default();
    let field = &cutter.field;
    let step = (cutter.step_mm / field.mm_per_unit) as f32;
    let Some((mut skin, dims)) = Skin::new(wood, step) else { return Ok(cap) };
    let blocks = dims.map(|cells| cells.div_ceil(BLOCK));
    let reach = cutter.step_mm * BLOCK as f64 * 0.9;
    let side = BLOCK + 1;
    for by in 0..blocks[1] {
        let [low, high] = skin.extents[by];
        if low.x > high.x {
            continue;
        }
        let span = |axis: usize| {
            let block = |v: f32| (((v - skin.origin[axis]) / (step * BLOCK as f32)).max(0.0) as usize).min(blocks[axis] - 1);
            block(low[axis])..=block(high[axis])
        };
        let (across, away) = (span(0), span(2));
        for bz in away {
            for bx in across.clone() {
                let first = [bx * BLOCK, by * BLOCK, bz * BLOCK];
                let centre = skin.point(first) + Vec3::splat(step * BLOCK as f32 * 0.5);
                pace.spend(1).await;
                if !field.may_cut(cutter.piece, field.body(centre), reach) {
                    continue;
                }
                let mut values = Vec::with_capacity(side * side * side);
                for k in 0..side {
                    for j in 0..side {
                        for i in 0..side {
                            values.push(cutter.solid(skin.point([first[0] + i, first[1] + j, first[2] + k])));
                        }
                    }
                }
                pace.spend(WORK_PER_SLICE / 4).await;
                for cell in 0..BLOCK * BLOCK * BLOCK {
                    let at = [cell % BLOCK, cell / BLOCK % BLOCK, cell / (BLOCK * BLOCK)];
                    let corner = |n: usize| [at[0] + (n & 1), at[1] + (n >> 1 & 1), at[2] + (n >> 2)];
                    let solid = |n: usize| {
                        let [i, j, k] = corner(n);
                        values[i + side * (j + side * k)]
                    };
                    let signs = (0..8).filter(|n| solid(*n) >= 0.0).count();
                    if signs == 0 || signs == 8 {
                        continue;
                    }
                    let place = |n: usize| {
                        let [i, j, k] = corner(n);
                        [first[0] + i, first[1] + j, first[2] + k]
                    };
                    if !(0..8).any(|n| skin.holds(place(n))) {
                        continue;
                    }
                    let corners: Vec<(u64, Vec3, f64, f32)> = (0..8)
                        .map(|n| {
                            let at = place(n);
                            (at[0] as u64 | (at[1] as u64) << 16 | (at[2] as u64) << 32, skin.point(at), solid(n), skin.within(at))
                        })
                        .collect();
                    pace.spend(4).await;
                    TETS.iter().for_each(|tet| cap.tet(tet.map(|n| corners[n])));
                }
                if cap.triangles.len() > cutter.most {
                    return Err(TooFine);
                }
                pace.spend(WORK_PER_SLICE / 4).await;
            }
        }
    }
    pace.spend(WORK_PER_SLICE).await;
    Ok(cap.clipped())
}

fn stitched(cutter: &mut Cutter<'_>, wall: &[(Vec3, u32)], cap: &[(Vec3, u32)]) {
    let gap = |a: &(Vec3, u32), b: &(Vec3, u32)| (a.0 - b.0).length_squared();
    let mut start = (0, 0);
    let mut best = f32::INFINITY;
    for (i, a) in wall.iter().enumerate() {
        for (j, b) in cap.iter().enumerate() {
            if gap(a, b) < best {
                (best, start) = (gap(a, b), (i, j));
            }
        }
    }
    let on_wall = |i: usize| wall[(start.0 + i) % wall.len()];
    let on_cap = |j: usize| cap[(start.1 + j) % cap.len()];
    let (mut i, mut j) = (0, 0);
    while i < wall.len() || j < cap.len() {
        let wall_next = j == cap.len() || (i < wall.len() && gap(&on_wall(i + 1), &on_cap(j)) <= gap(&on_wall(i), &on_cap(j + 1)));
        if wall_next {
            cutter.out.triangle([on_wall(i).1, on_wall(i + 1).1, on_cap(j).1]);
            i += 1;
        } else {
            cutter.out.triangle([on_wall(i).1, on_cap(j + 1).1, on_cap(j).1]);
            j += 1;
        }
    }
}

fn fanned(cutter: &mut Cutter<'_>, ring: &[(Vec3, u32)]) {
    if ring.len() < 3 {
        return;
    }
    let middle = ring.iter().map(|(p, _)| *p).sum::<Vec3>() / ring.len() as f32;
    let centre = cutter.face_vertex(middle, false);
    for at in 0..ring.len() {
        cutter.out.triangle([ring[at].1, ring[(at + 1) % ring.len()].1, centre]);
    }
}

fn apart(cap: &[(Vec3, u32)], wall: &[Vec3]) -> f32 {
    let stride = (cap.len() / 16).max(1);
    let near = |p: Vec3| wall.iter().map(|q| (p - *q).length_squared()).fold(f32::INFINITY, f32::min).sqrt();
    let picked: Vec<f32> = cap.iter().step_by(stride).map(|(p, _)| near(*p)).collect();
    picked.iter().sum::<f32>() / picked.len() as f32
}

async fn faced(cutter: &mut Cutter<'_>, cap: Cap, pace: &mut Pace) {
    let mut indices = Vec::with_capacity(cap.points.len());
    for point in &cap.points {
        indices.push(cutter.face_vertex(*point, false));
        pace.spend(12).await;
    }
    for triangle in &cap.triangles {
        cutter.out.triangle(triangle.map(|corner| indices[corner as usize]));
    }
    pace.spend(WORK_PER_SLICE).await;
    let caps: Vec<Vec<(Vec3, u32)>> = cap.rims().into_iter().map(|ring| ring.into_iter().map(|at| (cap.points[at as usize], indices[at as usize])).collect()).collect();
    let rim = std::mem::take(&mut cutter.rim);
    pace.spend(WORK_PER_SLICE).await;
    let walls = chained(&rim, key);
    pace.spend(WORK_PER_SLICE).await;
    let mut taken: Vec<Option<usize>> = vec![None; walls.len()];
    for (at, ring) in caps.iter().enumerate() {
        let nearest = walls.iter().enumerate().map(|(wall, points)| (apart(ring, points), wall)).min_by(|a, b| a.0.total_cmp(&b.0));
        pace.spend(ring.len()).await;
        if let Some((_, wall)) = nearest
            && taken[wall].is_none_or(|held| caps[held].len() < ring.len())
        {
            taken[wall] = Some(at);
        }
    }
    for (at, ring) in caps.iter().enumerate() {
        if !taken.contains(&Some(at)) {
            let back: Vec<_> = ring.iter().rev().copied().collect();
            fanned(cutter, &back);
        }
    }
    for (wall, held) in walls.iter().zip(&taken) {
        let mut back = Vec::with_capacity(wall.len());
        for point in wall.iter().rev() {
            back.push((*point, cutter.face_vertex(*point, true)));
            pace.spend(12).await;
        }
        match held {
            Some(at) => stitched(cutter, &back, &caps[*at]),
            None => fanned(cutter, &back),
        }
        pace.spend(back.len()).await;
    }
    pace.spend(WORK_PER_SLICE).await;
    splintered(cutter, &cap.points);
    pace.spend(WORK_PER_SLICE).await;
}

pub(super) async fn walled(class: u32, raw: Arc<Geometry>) -> Geometry {
    let look = Look::Shore(class);
    let mut pace = Pace::default();
    let mut made = Geometry { positions: raw.positions.clone(), normals: raw.normals.clone(), uvs: raw.uvs.clone(), indices: raw.indices.clone() };
    let mut turned = vec![false; raw.positions.len()];
    let mut walls: HashSet<[Key; 2]> = HashSet::new();
    let sides = |triangle: [u32; 3]| {
        let at = triangle.map(|corner| key(Vec3::from_array(raw.positions[corner as usize])));
        [[at[0], at[1]], [at[1], at[2]], [at[2], at[0]]]
    };
    for ends in [false, true] {
        for triangle in made.indices.chunks_exact_mut(3) {
            pace.spend(1).await;
            let uv = raw.uvs[triangle[0] as usize];
            if look.is_leaf(uv) || (shore_kind(uv) == SPLIT) != ends {
                continue;
            }
            let [a, b, c] = [triangle[0], triangle[1], triangle[2]];
            if ends && !sides([a, b, c]).iter().any(|side| walls.contains(side)) {
                continue;
            }
            triangle.swap(1, 2);
            [a, b, c].iter().for_each(|corner| turned[*corner as usize] = true);
            if !ends {
                walls.extend(sides([a, c, b]));
            }
        }
    }
    made.normals.iter_mut().zip(turned).filter(|(_, turned)| *turned).for_each(|(normal, _)| *normal = normal.map(|v| -v));
    made
}

pub(super) async fn parted(geometry: Geometry, most: usize) -> Vec<Geometry> {
    if geometry.positions.len() <= most && geometry.indices.len() <= most * 3 {
        return vec![geometry];
    }
    let mut parts = Vec::new();
    let mut part = Geometry::default();
    let mut names = vec![u32::MAX; geometry.positions.len()];
    let mut held: Vec<u32> = Vec::new();
    for triangle in geometry.indices.chunks_exact(3) {
        if part.positions.len() + 3 > most || part.indices.len() + 3 > most * 3 {
            parts.push(std::mem::take(&mut part));
            held.drain(..).for_each(|corner| names[corner as usize] = u32::MAX);
            yield_slice().await;
        }
        for corner in triangle {
            let at = *corner as usize;
            if names[at] == u32::MAX {
                names[at] = part.positions.len() as u32;
                held.push(*corner);
                part.positions.push(geometry.positions[at]);
                part.normals.push(geometry.normals[at]);
                part.uvs.push(geometry.uvs[at]);
            }
            part.indices.push(names[at]);
        }
    }
    if !part.indices.is_empty() {
        parts.push(part);
    }
    parts
}

pub(super) fn spanned(geometry: &Geometry) -> (Vec3, f32) {
    let (lo, hi) = geometry.positions.iter().map(|p| Vec3::from_array(*p)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if geometry.positions.is_empty() { (Vec3::ZERO, 0.0) } else { ((lo + hi) * 0.5, (hi - lo).length() * 0.5) }
}

fn splintered(cutter: &mut Cutter<'_>, points: &[Vec3]) {
    let field = &cutter.field;
    let mut needles = Vec::new();
    for clip in cutter.piece.clips.iter().filter(|clip| clip.kind == ClipKind::Splinter) {
        let normal = DVec3::from_array(clip.normal.map(f64::from)) / 1024.0;
        let towards = field.grain * (-f64::from(clip.side) * normal.dot(field.grain)).signum();
        let near: Vec<Vec3> = points
            .iter()
            .copied()
            .filter(|p| {
                let from = field.body(*p).dot(normal) - f64::from(clip.offset);
                from.abs() <= 1.2 * f64::from(clip.amplitude)
            })
            .collect();
        if near.is_empty() {
            continue;
        }
        let count = (field.fibrous * 120.0) as usize;
        let torn = f64::from(clip.amplitude).min(field.radius_mm * super::field::SPLINTER_MOST_OF_RADIUS);
        for n in 0..count {
            let dice = |salt: i32| super::field::noise(DVec3::new(n as f64 + 0.5, f64::from(salt) + 0.5, 0.5), clip.seed ^ (clip.side << 6));
            let foot = near[((dice(1) * near.len() as f64) as usize).min(near.len() - 1)];
            let lean = field.mould_direction(towards + (DVec3::new(dice(2), dice(3), dice(4)) - 0.5) * 0.28);
            let length = torn * (0.3 + 1.5 * dice(5) * dice(5) * dice(5)) / field.mm_per_unit;
            let width = (field.step_mm * (0.16 + 0.22 * dice(6))) / field.mm_per_unit;
            needles.push((foot, lean, length as f32, width as f32));
        }
    }
    needles.into_iter().for_each(|(foot, lean, length, width)| cutter.needle(foot, lean, length, width));
}

async fn skinned(cutter: &mut Cutter<'_>, source: &Geometry, wood: &[[Vec3; 3]], pace: &mut Pace) -> Result<Option<Stem>, TooFine> {
    let look = cutter.look;
    let mut fields = Vec::with_capacity(source.positions.len());
    let mut wooden = Vec::new();
    for (index, position) in source.positions.iter().enumerate() {
        let body = cutter.field.body(Vec3::from_array(*position));
        let solid = cutter.field.solid(cutter.piece, body);
        fields.push([solid, cutter.field.away(cutter.piece, body)]);
        if solid >= 0.0 && !look.is_leaf(source.uvs[index]) {
            wooden.push(body);
        }
        pace.spend(1).await;
    }
    let stem = Stem::of(&wooden, cutter.field.grain, if look == Look::Rock { f64::INFINITY } else { cutter.field.radius_mm * 1.2 });
    pace.spend(WORK_PER_SLICE / 4).await;
    for triangle in source.indices.chunks_exact(3) {
        let corners = [triangle[0], triangle[1], triangle[2]].map(|index| {
            let [solid, away] = fields[index as usize];
            Corner {
                position: Vec3::from_array(source.positions[index as usize]),
                normal: Vec3::from_array(source.normals[index as usize]),
                uv: source.uvs.get(index as usize).map_or(Vec2::ZERO, |uv| Vec2::from_array(*uv)),
                solid,
                away,
                source: Some(index),
            }
        });
        if look.is_leaf(source.uvs[triangle[0] as usize]) {
            let centre = corners.iter().map(|corner| corner.position).sum::<Vec3>() / 3.0;
            if cutter.field.kept(cutter.piece, cutter.field.body(centre)) >= 0.0 {
                let kept = corners.map(|corner| cutter.out.corner(&corner));
                cutter.out.triangle(kept);
            }
            pace.spend(1).await;
        } else {
            cutter.skin(corners, pace).await?;
        }
    }
    let cap = capped(cutter, wood, pace).await?;
    faced(cutter, cap, pace).await;
    Ok(stem)
}

pub async fn cut(source: Arc<Geometry>, look: Look, broken: Arc<Broken>, to_body: DAffine3) -> Vec<CutPiece> {
    cut_within(source, look, broken, to_body, TRIANGLES_MAX).await
}

pub(super) async fn cut_within(source: Arc<Geometry>, look: Look, broken: Arc<Broken>, to_body: DAffine3, most: usize) -> Vec<CutPiece> {
    let mut pace = Pace::default();
    let at = |index: u32| Vec3::from_array(source.positions[index as usize]);
    let wood: Vec<[Vec3; 3]> = source.indices.chunks_exact(3).filter(|t| !look.is_leaf(source.uvs[t[0] as usize])).map(|t| [at(t[0]), at(t[1]), at(t[2])]).collect();
    pace.spend(WORK_PER_SLICE).await;
    let mut extent = Bounds::NONE;
    wood.iter().flatten().for_each(|p| extent.take(to_body.transform_point3(p.as_dvec3())));
    let extent_mm = if extent.is_empty() { 1000.0 } else { (extent.hi - extent.lo).max_element() };
    let mut pieces = Vec::new();
    for (at_piece, piece) in broken.pieces().iter().enumerate() {
        let mut coarser = 1.0;
        let (geometry, stem) = loop {
            let field = Field::new(&broken, to_body, extent_mm);
            let step_mm = field.step_mm * coarser;
            let mut cutter = Cutter { look, field, piece, out: Out::default(), rim: Vec::new(), step_mm, most, added: 0 };
            if let Ok(stem) = skinned(&mut cutter, &source, &wood, &mut pace).await {
                break (cutter.out.geometry, stem);
            }
            coarser *= 2.0;
        };
        for geometry in parted(geometry, PART_VERTICES_MAX).await {
            let (centre, radius) = spanned(&geometry);
            pieces.push(CutPiece { piece: at_piece, stem, geometry, centre, radius });
            yield_slice().await;
        }
    }
    pieces
}
