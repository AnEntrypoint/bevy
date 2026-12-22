use super::chart::{Chart, Fine};
use super::lying::LYING_MAX_MM;
use super::session::{Need, Stand};
use crate::height::placement::PlacementLattice;
use crate::planet_lod::yield_slice::{background, sliced, yield_slice};
use crate::planet_veg::gpu::bands::{SHORE_BANDS, tree_stiffness};
use crate::planet_veg::gpu::buffers::VegKind;
use crate::planet_veg::rock_render::build_rock_meshes;
use crate::planet_veg::shore::{self, FIRST_CLASS, SHORE_KEY};
use crate::planet_veg::shore_mesh::{BARK, DRIFT, FIBRE, SPLIT};
use crate::planet_veg::shore_render::build_shore_mesh;
use crate::planet_veg::stream::{VegSource, encode_placed, place_chunk};
use crate::planet_veg::tree::{CHUNK_M, GRID};
use crate::planet_veg::trees_render::TreeAssets;
use crate::planet_water::world_clock::WorldClockNow;
use bevy::math::{DQuat, DVec3};
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use jayzee_world::material::{DRIFTWOOD, GRANITE, HARDWOOD, PALM, PINE, STALK};
use jayzee_world::place::{BodyKey, Place, Shape, Shapes, Spot, Triangle};
use jayzee_world::walk::edge;
use jayzee_world::{sway, wind};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::sync::{Arc, Mutex, MutexGuard};

pub const REACH_MAX_MM: i32 = 14_000;
const TREE_TAG: u64 = 1;
const ROCK_TAG: u64 = 2;
const TREE_RECORD: usize = 64;
const ROCK_RECORD: usize = 48;
const RECORDS_AT: usize = 24 + 16 + 1 + 4;
const BARK_UV_LIMIT: f32 = -0.5;
const BARK_TIER: usize = 1;
const DRAWN_TIER: usize = 0;
const LEAF_TIER: usize = 2;
const SKEW_ALLOWANCE: f64 = 1.45;
const GIRTH_TOP_M: f64 = 2.5;
const FOOT_TOP_M: f64 = 0.7;
const SLIDE_MM: f64 = 1_500.0;
const BAKED_SHAPES: usize = 192;
const RESIDENT_PLOTS: usize = 768;
const TASKS_IN_FLIGHT: usize = 9;
const HARDWOODS: [u32; 9] = [0, 2, 3, 5, 6, 7, 8, 11, 12];
const SOFTWOODS: [u32; 3] = [1, 13, 14];
const FOOT_PER_METRE: f64 = 1.2;
const STILL_SWAY: f64 = 0.06;
const STILL_CROSS: f64 = 0.6;
const STILL_RATE: f64 = 0.8;
const CULL_SLACK_M: f64 = 0.05;
const SHORE_WOOD: [u32; 4] = [BARK, FIBRE, DRIFT, SPLIT];
const METRES: Heights = Heights { girth: GIRTH_TOP_M, foot: FOOT_TOP_M };

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Plot {
    tag: u64,
    chunk: u64,
}

impl Plot {
    pub fn of(body: BodyKey) -> Option<Plot> {
        let tag = body.0 >> 56;
        matches!(tag, TREE_TAG | ROCK_TAG).then_some(Plot { tag, chunk: body.0 >> 16 & 0xff_ffff_ffff })
    }

    fn body(&self, index: usize) -> BodyKey {
        BodyKey(self.tag << 56 | self.chunk << 16 | index as u64)
    }

    fn kind(&self) -> VegKind {
        if self.tag == TREE_TAG { VegKind::Tree } else { VegKind::Rock }
    }
}

#[derive(Clone, Copy, Debug)]
struct Heights {
    girth: f64,
    foot: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Mould {
    points: Vec<DVec3>,
    triangles: Vec<([u32; 3], bool)>,
    girth_m: f64,
    foot_m: f64,
    top_m: f64,
}

impl Mould {
    pub fn add(&mut self, positions: &[[f32; 3]], indices: &[u32], leaf_of: impl Fn(u32) -> bool, wanted: impl Fn(bool) -> bool) {
        self.add_below(METRES, positions, indices, |_, corner| leaf_of(corner), wanted);
    }

    fn add_below(&mut self, heights: Heights, positions: &[[f32; 3]], indices: &[u32], leaf_of: impl Fn(usize, u32) -> bool, wanted: impl Fn(bool) -> bool) {
        let mut moved: HashMap<u32, u32> = HashMap::new();
        for (index, corners) in indices.chunks_exact(3).enumerate() {
            let leaf = leaf_of(index, corners[0]);
            if !wanted(leaf) {
                continue;
            }
            let triangle = [0, 1, 2].map(|corner| {
                *moved.entry(corners[corner]).or_insert_with(|| {
                    let point = DVec3::from_array(positions[corners[corner] as usize].map(f64::from));
                    if !leaf && point.y < heights.girth {
                        self.girth_m = self.girth_m.max(libm::hypot(point.x, point.z));
                    }
                    if !leaf && point.y < heights.foot {
                        self.foot_m = self.foot_m.max(libm::hypot(point.x, point.z));
                    }
                    self.top_m = self.top_m.max(point.y);
                    self.points.push(point);
                    self.points.len() as u32 - 1
                })
            });
            self.triangles.push((triangle, leaf));
        }
    }

    fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    fn mean_half_width(&self) -> f64 {
        let half = |of: fn(&DVec3) -> f64| self.points.iter().map(of).fold(0.0, |most: f64, at| most.max(at.abs()));
        libm::sqrt(half(|point| point.x) * half(|point| point.z))
    }
}

fn shore_sizes_m(class: u32) -> Option<[f64; 2]> {
    match class {
        shore::PALM..shore::THICKET => Some([5.0, 9.4]),
        shore::THICKET..shore::TUSSOCK => Some([1.5, 3.4]),
        shore::DRIFTWOOD => Some([1.0, 2.6]),
        _ => None,
    }
}

fn shore_mould(class: u32) -> Mould {
    let mut mould = Mould::default();
    let Some([least, most]) = shore_sizes_m(class) else { return mould };
    let mesh = build_shore_mesh(class, false);
    let heights = Heights { girth: GIRTH_TOP_M / least, foot: FOOT_TOP_M / most };
    mould.add_below(heights, &mesh.positions, &mesh.indices, |triangle, _| !SHORE_WOOD.contains(&mesh.triangle_kinds[triangle]), |_| true);
    if class == shore::DRIFTWOOD {
        mould.foot_m = mould.mean_half_width();
    }
    mould
}

pub async fn rock_moulds() -> Vec<Mould> {
    let mut moulds: Vec<Mould> = build_rock_meshes()
        .iter()
        .map(|rock| {
            let mut mould = Mould::default();
            mould.add(&rock.positions, &rock.indices, |_| false, |_| true);
            mould
        })
        .collect();
    moulds.resize(FIRST_CLASS as usize, Mould::default());
    for class in 0..SHORE_BANDS.len() as u32 {
        yield_slice().await;
        moulds.push(shore_mould(class));
    }
    moulds
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub body: BodyKey,
    pub root: Spot,
    pub radius_m: f64,
    pub top_m: f64,
}

#[derive(Clone, Copy, Debug)]
struct Planted {
    class: u32,
    root: DVec3,
    turn: DQuat,
    scale: DVec3,
    at: Fine,
    up: DVec3,
    still_lean: DVec3,
    phase: f32,
    stiffness: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Breeze {
    pub now: WorldClockNow,
    pub is_still: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Sight {
    pub from: DVec3,
    pub along: DVec3,
    pub reach_m: f64,
}

#[derive(Clone, Debug)]
pub struct WoodFace {
    pub corners: [[f64; 3]; 3],
    pub heights_m: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct Drawn {
    pub wood: Vec<WoodFace>,
    pub push_mm_per_m: [f64; 3],
}

pub fn carried_m(height_m: f64) -> f64 {
    let height = height_m.max(0.0);
    height * (1.0 - libm::exp(-FOOT_PER_METRE * height))
}

impl Planted {
    fn push(&self, breeze: &Breeze) -> DVec3 {
        let level = if self.stiffness <= 0.0 {
            DVec3::ZERO
        } else if breeze.is_still {
            self.still_lean
        } else {
            let (now, place) = (&breeze.now, self.at.spot().place);
            DVec3::from_array(wind::in_world(place, sway::bend(now.clock, now.fraction, now.front, place, self.phase, self.stiffness)))
        };
        level - self.up * (0.5 * level.length_squared())
    }
}

#[derive(Default)]
struct Stock {
    trees: Vec<Mould>,
    drawn_trees: Vec<Mould>,
    rocks: Vec<Mould>,
    plots: HashMap<Plot, Vec<Planted>>,
    baked: HashMap<BodyKey, (Shape, u64)>,
    asked: u64,
}

impl Stock {
    fn mould(&self, plot: Plot, class: u32) -> Option<&Mould> {
        let moulds = if plot.tag == TREE_TAG { &self.trees } else { &self.rocks };
        moulds.get(class as usize).filter(|mould| !mould.is_empty())
    }

    fn drawn_mould(&self, plot: Plot, class: u32) -> Option<&Mould> {
        let finest = self.drawn_trees.get(class as usize).filter(|mould| plot.tag == TREE_TAG && !mould.is_empty());
        finest.or_else(|| self.mould(plot, class))
    }

    fn moulded(&self) -> bool {
        !self.trees.is_empty() && !self.rocks.is_empty()
    }
}

#[derive(Clone)]
pub struct PlanetShapes {
    chart: Chart,
    lattice: Arc<PlacementLattice>,
    has_shore: bool,
    stock: Arc<Mutex<Stock>>,
}

fn material_of(plot: Plot, class: u32) -> u8 {
    if plot.tag == ROCK_TAG {
        return match class.checked_sub(FIRST_CLASS) {
            None => GRANITE,
            Some(shore::PALM..shore::THICKET) => PALM,
            Some(shore::DRIFTWOOD) => DRIFTWOOD,
            Some(_) => STALK,
        };
    }
    if SOFTWOODS.contains(&class) {
        PINE
    } else if HARDWOODS.contains(&class) {
        HARDWOOD
    } else {
        STALK
    }
}

fn float(bytes: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?)))
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn vector(bytes: &[u8], at: usize) -> Option<DVec3> {
    Some(DVec3::new(float(bytes, at)?, float(bytes, at + 4)?, float(bytes, at + 8)?))
}

fn turn(bytes: &[u8], at: usize) -> Option<DQuat> {
    Some(DQuat::from_xyzw(float(bytes, at)?, float(bytes, at + 4)?, float(bytes, at + 8)?, float(bytes, at + 12)?).normalize())
}

fn still_lean(yaw: f64, phase: f64) -> DVec3 {
    let own = [libm::sin(phase) * STILL_SWAY, STILL_CROSS * libm::cos(phase * STILL_RATE) * STILL_SWAY];
    let (sin, cos) = (libm::sin(yaw), libm::cos(yaw));
    DVec3::new(cos * own[0] + sin * own[1], 0.0, cos * own[1] - sin * own[0])
}

fn planted(chart: &Chart, placed: &[u8]) -> Option<Vec<Planted>> {
    let mut anchor = [0.0; 3];
    for (axis, value) in anchor.iter_mut().enumerate() {
        *value = f64::from_le_bytes(placed.get(axis * 8..axis * 8 + 8)?.try_into().ok()?);
    }
    let anchor = DVec3::from_array(anchor) + chart.centre;
    let chunk_turn = turn(placed, 24)?;
    let tree = *placed.get(40)? == VegKind::Tree.index() as u8;
    let length = word(placed, 41)? as usize;
    let records = placed.get(RECORDS_AT..RECORDS_AT + length)?;
    records
        .chunks_exact(if tree { TREE_RECORD } else { ROCK_RECORD })
        .map(|record| {
            let root = anchor + chunk_turn * vector(record, 0)?;
            let scale = float(record, 12)?;
            let own = turn(record, 16)?;
            let (at, up) = (chart.locate(root), chunk_turn * DVec3::Y);
            Some(if tree {
                let (yaw, phase) = (float(record, 32)?, float(record, 36)?);
                let spin = DQuat::from_xyzw(0.0, libm::sin(yaw * 0.5), 0.0, libm::cos(yaw * 0.5));
                let class = word(record, 48)? & 0xff;
                let still_lean = chunk_turn * still_lean(yaw, phase);
                Planted { class, root, turn: chunk_turn * own * spin, scale: DVec3::splat(scale), at, up, still_lean, phase: phase as f32, stiffness: tree_stiffness(class) }
            } else {
                let class = word(record, 40)?;
                let stiffness = class.checked_sub(FIRST_CLASS).and_then(|shore| SHORE_BANDS.get(shore as usize)).map_or(0.0, |band| band.stiffness);
                let phase = (float(record, 36)? * TAU) as f32;
                Planted { class, root, turn: chunk_turn * own, scale: DVec3::new(scale, scale * float(record, 32)?, scale), at, up, still_lean: DVec3::ZERO, phase, stiffness }
            })
        })
        .collect()
}

fn bake(chart: &Chart, body: &Planted, mould: &Mould, material: u8) -> Shape {
    let root = body.at.spot();
    let corners: Vec<[i32; 3]> = mould
        .points
        .iter()
        .map(|point| {
            let at = chart.locate_on(root.place.face, body.root + body.turn * (*point * body.scale)).spot();
            [at.place.u - root.place.u, at.height_mm - root.height_mm, at.place.v - root.place.v]
        })
        .collect();
    let triangles = mould.triangles.iter().map(|&([a, b, c], leaf)| Triangle { corners: [a, c, b].map(|corner| corners[corner as usize]), leaf }).collect();
    Shape { material, root, yaw_q16: 0, triangles }
}

impl PlanetShapes {
    pub fn new(chart: Chart) -> PlanetShapes {
        let lattice = PlacementLattice::new(chart.radius_m, CHUNK_M, GRID).expect("a planet with a finite radius has a placement lattice");
        PlanetShapes { chart, has_shore: shore::fits(&lattice), lattice: Arc::new(lattice), stock: Arc::default() }
    }

    fn stock(&self) -> MutexGuard<'_, Stock> {
        self.stock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn moulded(&self) -> bool {
        self.stock().moulded()
    }

    pub fn cast(&self, trees: Vec<Mould>, rocks: Vec<Mould>) {
        let mut stock = self.stock();
        stock.trees = trees;
        stock.drawn_trees.clear();
        stock.rocks = rocks;
        stock.baked.clear();
    }

    pub fn cast_from(&self, assets: &TreeAssets, rocks: Vec<Mould>) {
        let trees = assets
            .tiers
            .iter()
            .map(|tiers| {
                let mut mould = Mould::default();
                for (tier, leaves) in [(BARK_TIER, false), (LEAF_TIER, true)] {
                    let geometry = &tiers[tier];
                    mould.add(&geometry.positions, &geometry.indices, |corner| geometry.uvs[corner as usize][0] > BARK_UV_LIMIT, |leaf| leaf == leaves);
                }
                mould
            })
            .collect();
        self.cast(trees, rocks);
        self.draw_with(assets.tiers.iter().map(|tiers| {
            let (geometry, mut mould) = (&tiers[DRAWN_TIER], Mould::default());
            mould.add(&geometry.positions, &geometry.indices, |corner| geometry.uvs[corner as usize][0] > BARK_UV_LIMIT, |leaf| !leaf);
            mould
        }).collect());
    }

    fn draw_with(&self, trees: Vec<Mould>) {
        self.stock().drawn_trees = trees;
    }

    pub fn drawn(&self, body: BodyKey, breeze: &Breeze, seen: Option<Sight>) -> Option<Drawn> {
        let plot = Plot::of(body)?;
        let stock = self.stock();
        let planted = stock.plots.get(&plot)?.get((body.0 & 0xffff) as usize)?;
        let mould = stock.drawn_mould(plot, planted.class)?;
        let (push, root) = (planted.push(breeze), Fine::of(planted.at.spot()));
        let within = seen.map(|sight| {
            let back = planted.turn.inverse();
            let ends = [0.0, sight.reach_m].map(|metres| back * (sight.from + sight.along * metres - planted.root) / planted.scale);
            let slack = DVec3::splat((push.length() * carried_m(mould.top_m * planted.scale.y) + CULL_SLACK_M) / planted.scale.min_element());
            (ends[0].min(ends[1]) - slack, ends[0].max(ends[1]) + slack)
        });
        let corners = mould.triangles.iter().filter(|(_, leaf)| !leaf).map(|(corners, _)| corners.map(|corner| mould.points[corner as usize]));
        let met = corners.filter(|[a, b, c]| within.is_none_or(|(low, high)| a.min(*b).min(*c).cmple(high).all() && a.max(*b).max(*c).cmpge(low).all()));
        let wood = met
            .map(|corners| WoodFace {
                corners: corners.map(|point| {
                    let at = self.chart.locate_on(root.face, planted.root + planted.turn * (point * planted.scale));
                    [at.u - root.u, at.height - root.height, at.v - root.v]
                }),
                heights_m: corners.map(|point| point.y * planted.scale.y),
            })
            .collect();
        Some(Drawn { wood, push_mm_per_m: self.chart.chart_offset(root, push) })
    }

    pub fn plots(&self, at: Place, radius_mm: i32) -> Vec<Plot> {
        let chunk_mm = self.lattice.chunk_angle * self.chart.radius_m * 1000.0;
        let last = self.lattice.chunks_per_face - 1.0;
        let reach = f64::from(radius_mm) + f64::from(REACH_MAX_MM);
        let span = |middle: i32| {
            let edge = |mm: f64| libm::floor(mm / chunk_mm).clamp(0.0, last) as u32;
            edge(f64::from(middle) - reach)..=edge(f64::from(middle) + reach)
        };
        let mut found = Vec::new();
        for i in span(at.u) {
            for j in span(at.v) {
                let chunk = self.lattice.chunk_key(f64::from(at.face), f64::from(i), f64::from(j)) as u64;
                found.extend([TREE_TAG, ROCK_TAG].map(|tag| Plot { tag, chunk }));
                if self.has_shore {
                    found.push(Plot { tag: ROCK_TAG, chunk: chunk | SHORE_KEY });
                }
            }
        }
        found
    }

    pub fn ready(&self, plots: &[Plot]) -> bool {
        let stock = self.stock();
        stock.moulded() && plots.iter().all(|plot| stock.plots.contains_key(plot))
    }

    pub fn plant(&self, plot: Plot, placed: &[u8]) {
        let bodies = planted(&self.chart, placed).unwrap_or_default();
        self.stock().plots.insert(plot, bodies);
    }

    fn forget_all_but(&self, wanted: &HashSet<Plot>) {
        let mut stock = self.stock();
        if stock.plots.len() > RESIDENT_PLOTS {
            stock.plots.retain(|plot, _| wanted.contains(plot));
        }
    }

    fn missing(&self, wanted: &[Plot]) -> Vec<Plot> {
        let stock = self.stock();
        wanted.iter().filter(|plot| !stock.plots.contains_key(plot)).copied().collect()
    }
}

impl Shapes for PlanetShapes {
    fn shape(&self, body: BodyKey) -> Option<Shape> {
        let plot = Plot::of(body)?;
        let mut guard = self.stock();
        let stock = &mut *guard;
        stock.asked += 1;
        let asked = stock.asked;
        if let Some((shape, last)) = stock.baked.get_mut(&body) {
            *last = asked;
            return Some(shape.clone());
        }
        let planted = *stock.plots.get(&plot)?.get((body.0 & 0xffff) as usize)?;
        let shape = bake(&self.chart, &planted, stock.mould(plot, planted.class)?, material_of(plot, planted.class));
        if stock.baked.len() >= BAKED_SHAPES {
            let oldest = stock.baked.iter().min_by_key(|(_, (_, last))| *last).map(|(key, _)| *key);
            if let Some(oldest) = oldest {
                stock.baked.remove(&oldest);
            }
        }
        stock.baked.insert(body, (shape.clone(), asked));
        Some(shape)
    }

    fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
        let stock = self.stock();
        let mut found = Vec::new();
        for plot in self.plots(at, radius_mm) {
            for (index, body) in stock.plots.get(&plot).into_iter().flatten().enumerate() {
                let Some(mould) = stock.mould(plot, body.class) else { continue };
                let reach = f64::from(radius_mm) + (mould.girth_m * body.scale.x * 1000.0 * SKEW_ALLOWANCE).min(f64::from(REACH_MAX_MM));
                let distance2 = body.at.spot().place.distance2(&at);
                if distance2 != i64::MAX && distance2 as f64 <= reach * reach {
                    found.push(plot.body(index));
                }
            }
        }
        found.sort_unstable();
        found
    }
}

impl PlanetShapes {
    pub fn standing(&self, at: Place, radius_mm: i32) -> Vec<Standing> {
        let stock = self.stock();
        let mut found = Vec::new();
        for around in std::iter::once(at).chain(edge::neighbours(at, radius_mm)) {
            for plot in self.plots(around, radius_mm - REACH_MAX_MM) {
                for (index, body) in stock.plots.get(&plot).into_iter().flatten().enumerate() {
                    let Some(mould) = stock.mould(plot, body.class) else { continue };
                    let root = body.at.spot();
                    let grows_soft = material_of(plot, body.class) == STALK;
                    let away2 = root.place.distance2(&around);
                    let top_m = mould.top_m * body.scale.y;
                    if !grows_soft && top_m > 0.0 && away2 <= i64::from(radius_mm) * i64::from(radius_mm) {
                        found.push(Standing { body: plot.body(index), root, radius_m: mould.foot_m * body.scale.x, top_m });
                    }
                }
            }
        }
        found.sort_unstable_by_key(|standing| standing.body);
        found.dedup_by_key(|standing| standing.body);
        found
    }

    pub fn plots_of(&self, need: Need) -> Vec<Plot> {
        match need {
            Need::Around(place, radius_mm) => {
                let beyond = edge::neighbours(place, radius_mm + REACH_MAX_MM);
                std::iter::once(place).chain(beyond).flat_map(|seen| self.plots(seen, radius_mm)).collect()
            }
            Need::Body(body) => Plot::of(body).into_iter().collect(),
        }
    }
}

impl Stand for PlanetShapes {
    fn has(&self, need: Need) -> bool {
        self.ready(&self.plots_of(need))
    }

    fn allows(&self, place: Place) -> bool {
        self.chart.contains(place)
    }

    fn length_mm(&self, body: BodyKey) -> Option<i32> {
        let plot = Plot::of(body)?;
        let stock = self.stock();
        let planted = stock.plots.get(&plot)?.get((body.0 & 0xffff) as usize)?;
        let long = stock.mould(plot, planted.class)?.top_m * planted.scale.y * 1000.0 * SKEW_ALLOWANCE + SLIDE_MM;
        Some(long.min(f64::from(LYING_MAX_MM)) as i32)
    }
}

pub struct Planter {
    source: VegSource,
    growing: Vec<(Plot, Task<Vec<u8>>)>,
}

impl Planter {
    pub fn new(source: VegSource) -> Planter {
        Planter { source, growing: Vec::new() }
    }

    pub fn tend(&mut self, shapes: &PlanetShapes, wanted: &[Plot]) {
        self.growing.retain_mut(|(plot, task)| match check_ready(task) {
            Some(placed) => {
                shapes.plant(*plot, &placed);
                false
            }
            None => true,
        });
        shapes.forget_all_but(&wanted.iter().copied().collect());
        for plot in shapes.missing(wanted) {
            if self.growing.len() >= TASKS_IN_FLIGHT {
                break;
            }
            if self.growing.iter().all(|(growing, _)| *growing != plot) {
                self.growing.push((plot, self.grow(plot)));
            }
        }
    }

    fn grow(&self, plot: Plot) -> Task<Vec<u8>> {
        let source = self.source.clone();
        let local = async move { encode_placed(&place_chunk(&source, plot.kind(), plot.chunk).await) };
        #[cfg(target_arch = "wasm32")]
        if crate::planet_lod::offload::available() {
            return AsyncComputeTaskPool::get().spawn(async move {
                match crate::planet_lod::offload::place_chunk(plot.kind(), plot.chunk).await {
                    Some(chunk) => encode_placed(&chunk),
                    None => background(sliced(local)).await,
                }
            });
        }
        AsyncComputeTaskPool::get().spawn(background(sliced(local)))
    }
}

#[cfg(test)]
mod shore_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::globe::GlobeWorld;

    pub(crate) const CHART: Chart = Chart { centre: DVec3::ZERO, radius_m: 63_600.0 };
    const HERE: Place = Place { face: 4, u: 30_000_000, v: 52_000_000 };

    fn post(height: f32) -> Mould {
        let mut mould = Mould::default();
        let positions = [[-0.2, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, height, 0.0], [0.0, height, 1.0]];
        mould.add(&positions, &[0, 1, 2, 1, 3, 2], |corner| corner == 1, |_| true);
        mould
    }

    pub(crate) fn calm() -> Breeze {
        Breeze { now: WorldClockNow::default(), is_still: true }
    }

    pub(super) fn placed_one(at: Place, height_mm: i32, kind: VegKind, record: &[u8]) -> Vec<u8> {
        let root = CHART.world(Fine { face: at.face, u: f64::from(at.u), v: f64::from(at.v), height: f64::from(height_mm) });
        let upright = DQuat::from_rotation_arc(DVec3::Y, root.normalize()).as_quat();
        let mut bytes = Vec::new();
        root.to_array().iter().for_each(|value| bytes.extend_from_slice(&value.to_le_bytes()));
        upright.to_array().iter().for_each(|value| bytes.extend_from_slice(&value.to_le_bytes()));
        bytes.push(kind.index() as u8);
        bytes.extend_from_slice(&(record.len() as u32).to_le_bytes());
        bytes.extend_from_slice(record);
        bytes
    }

    fn placed_tree(at: Place, height_mm: i32, yaw: f32, scale: f32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(TREE_RECORD);
        for value in [0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 1.0, yaw, 0.0] {
            bytes.extend_from_slice(&f32::to_le_bytes(value));
        }
        [0u32, 0, 1, 0, 0, 0].iter().for_each(|value| bytes.extend_from_slice(&value.to_le_bytes()));
        placed_one(at, height_mm, VegKind::Tree, &bytes)
    }

    fn trunk() -> Mould {
        let (radius, height, around, rows) = (0.15f32, 6.0f32, 24u32, 20u32);
        let positions: Vec<[f32; 3]> = (0..=rows)
            .flat_map(|row| {
                (0..around).map(move |side| {
                    let turn = side as f32 / around as f32 * std::f32::consts::TAU;
                    [radius * turn.cos(), height * row as f32 / rows as f32, radius * turn.sin()]
                })
            })
            .collect();
        let quads = (0..rows).flat_map(|row| (0..around).map(move |side| (row, side)));
        let indices: Vec<u32> = quads
            .flat_map(|(row, side)| {
                let at = |row: u32, side: u32| row * around + side % around;
                [at(row, side), at(row + 1, side + 1), at(row, side + 1), at(row, side), at(row + 1, side), at(row + 1, side + 1)]
            })
            .collect();
        let mut mould = Mould::default();
        mould.add(&positions, &indices, |_| false, |_| true);
        mould
    }

    pub(crate) fn one_trunk(at: Place, height_mm: i32) -> (PlanetShapes, BodyKey) {
        one_body(at, height_mm, vec![post(3.0), trunk()], 1.0)
    }

    pub(crate) fn one_tree(at: Place, height_mm: i32) -> (PlanetShapes, BodyKey) {
        one_body(at, height_mm, vec![post(3.0), post(6.0)], 1.5)
    }

    fn one_body(at: Place, height_mm: i32, trees: Vec<Mould>, scale: f32) -> (PlanetShapes, BodyKey) {
        let shapes = PlanetShapes::new(CHART);
        shapes.cast(trees, vec![post(1.0)]);
        for plot in shapes.plots(at, 100_000) {
            shapes.stock().plots.insert(plot, Vec::new());
        }
        let plot = shapes.plots(at, 1 - REACH_MAX_MM)[0];
        shapes.plant(plot, &placed_tree(at, height_mm, 0.7, scale));
        (shapes, plot.body(0))
    }

    #[test]
    fn a_body_key_names_its_plot_and_other_keys_are_refused() {
        let plot = Plot { tag: ROCK_TAG, chunk: 6 * 3122 * 3122 - 1 };
        assert_eq!(Plot::of(plot.body(511)), Some(plot));
        assert_eq!(plot.body(511).0 & 0xffff, 511);
        assert_eq!(Plot::of(BodyKey(77)), None);
    }

    #[test]
    fn a_baked_corner_is_where_the_vertex_shader_draws_it_on_every_face() {
        for face in 0..6 {
            baked_corner_is_drawn(Place { face, ..HERE });
        }
    }

    fn baked_corner_is_drawn(here: Place) {
        let (shapes, key) = one_tree(here, 12_000);
        let shape = shapes.shape(key).unwrap();
        assert_eq!((shape.root.place, shape.root.height_mm, shape.yaw_q16), (here, 12_000, 0));
        let root = CHART.world(Fine::of(shape.root));
        let turn = DQuat::from_rotation_arc(DVec3::Y, root.normalize()) * DQuat::from_rotation_y(f64::from(0.7_f32));
        let drawn = root + turn * (DVec3::new(0.0, 6.0, 1.0) * 1.5);
        let [u, up, v] = shape.triangles[1].corners[2].map(f64::from);
        let baked = CHART.world(Fine::of(shape.root).moved(u, v).raised(up));
        assert!((drawn - baked).length() < 0.005, "{}", (drawn - baked).length());
        assert_eq!([shape.triangles[0].leaf, shape.triangles[1].leaf], [false, true]);
    }

    #[test]
    fn outward_faces_stay_outward_in_body_coordinates() {
        let shapes = PlanetShapes::new(CHART);
        let mut box_top = Mould::default();
        box_top.add(&[[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 0.0]], &[0, 1, 2], |_| false, |_| true);
        shapes.cast(vec![box_top.clone(), box_top.clone()], vec![box_top]);
        let plot = shapes.plots(HERE, 1 - REACH_MAX_MM)[0];
        shapes.plant(plot, &placed_tree(HERE, 0, 0.0, 1.0));
        let [a, b, c] = shapes.shape(plot.body(0)).unwrap().triangles[0].corners.map(|corner| DVec3::from_array(corner.map(f64::from)));
        assert!((b - a).cross(c - a).normalize().y > 0.99);
    }

    #[test]
    fn near_finds_a_body_from_the_next_chunk_and_not_from_far_away() {
        let (shapes, key) = one_tree(HERE, 0);
        assert_eq!(shapes.near(HERE.moved(1_100, 0), 1_000), vec![key]);
        assert_eq!(shapes.near(HERE.moved(9_000, 0), 1_000), vec![]);
        assert_eq!(shapes.near(HERE.moved(9_000, 0), 9_000), vec![key]);
        assert_eq!(shapes.near(HERE.moved(60_000, 0), 1_000), vec![]);
        assert_eq!(shapes.near(Place { face: 3, ..HERE }, 1_000), vec![]);
    }

    #[test]
    fn a_standing_trunk_is_told_with_its_foot_and_its_height() {
        let (shapes, body) = one_trunk(HERE, 2_000);
        let found = shapes.standing(HERE.moved(30_000, 0), 44_000);
        assert_eq!(found.iter().map(|standing| (standing.body, standing.root.place)).collect::<Vec<_>>(), vec![(body, HERE)]);
        assert!((found[0].radius_m - 0.15).abs() < 1e-3 && (found[0].top_m - 6.0).abs() < 1e-3);
        assert_eq!(shapes.standing(HERE.moved(50_000, 0), 44_000), vec![]);
    }

    #[test]
    fn plots_and_bodies_are_found_from_past_a_face_edge() {
        let root = Place { face: 4, u: 2_000, v: 52_000_000 };
        let (shapes, key) = one_tree(root, 0);
        assert_eq!(shapes.near(root.moved(-16_000, 0), 15_900), vec![key]);
        let across = edge::neighbours(root.moved(-5_000, 0), 0)[0];
        assert!(shapes.plots_of(Need::Around(across, 8_000)).contains(&Plot::of(key).unwrap()));
    }

    #[test]
    fn a_place_is_ready_only_with_every_plot_around_it_loaded() {
        let (shapes, _) = one_tree(HERE, 0);
        assert!(shapes.ready(&shapes.plots(HERE, 2_000)));
        assert!(!shapes.ready(&shapes.plots(HERE.moved(400_000, 0), 2_000)));
        let empty = PlanetShapes::new(CHART);
        assert!(!empty.ready(&[]));
    }

    #[test]
    fn a_shape_baked_again_after_eviction_is_the_same() {
        let (shapes, key) = one_tree(HERE, 0);
        let first = shapes.shape(key).unwrap();
        shapes.stock().baked.clear();
        assert_eq!(first.triangles, shapes.shape(key).unwrap().triangles);
    }

    #[test]
    fn every_species_and_rock_has_its_own_kind_of_material() {
        let made_of = |tag, class| material_of(Plot { tag, chunk: 0 }, class);
        assert_eq!([0, 13, 9].map(|class| made_of(TREE_TAG, class)), [HARDWOOD, PINE, STALK]);
        assert_eq!([3, FIRST_CLASS, FIRST_CLASS + shore::THICKET, FIRST_CLASS + shore::DRIFTWOOD].map(|class| made_of(ROCK_TAG, class)), [GRANITE, PALM, STALK, DRIFTWOOD]);
    }

    #[test]
    fn the_planets_own_trees_stand_in_the_plot_that_names_them() {
        let globe = GlobeWorld::default();
        let chart = Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
        let shapes = PlanetShapes::new(chart);
        shapes.cast(vec![post(2.0); 15], vec![post(1.0); 6]);
        let forest = chart.locate(crate::planet_poses::forest_dir(&globe) * chart.radius_m).spot().place;
        let source = globe.veg_stream_plugin().source;
        let plot = shapes.plots(forest, 1 - REACH_MAX_MM)[0];
        shapes.plant(plot, &encode_placed(&bevy::tasks::block_on(place_chunk(&source, VegKind::Tree, plot.chunk))));
        let count = shapes.stock().plots[&plot].len();
        assert!(count > 3, "{count} trees in the densest chunk");
        for index in 0..count {
            let shape = shapes.shape(plot.body(index)).unwrap();
            assert!(shapes.plots(shape.root.place, 0).contains(&plot));
            let ground = globe.planet.height(chart.dir(shape.root.place.face, f64::from(shape.root.place.u), f64::from(shape.root.place.v)).to_array(), chart.radius_m) * 1000.0;
            assert!((f64::from(shape.root.height_mm) - ground).abs() < 1_500.0, "tree {index} stands {} mm from the ground", f64::from(shape.root.height_mm) - ground);
        }
    }
}
