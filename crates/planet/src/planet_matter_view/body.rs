use super::cut::{CutPiece, Geometry, Look, cut, walled};
use super::debris::{Burst, Debris, linear};
use super::field::grain_of;
use super::gpu::{CharGrid, Item, PIECE_BYTES, Ready};
use super::hearth::{Fires, Torches};
use super::marks::{MARK_SEEN_M, MARKS_MAX, Mark, POSTS_PER_FRAME, SCORCH_LEAST, Stem, marks_of};
use super::placement::{Planted, Seat, breaks, rows, shade_beside};
use super::pose::{Posed, in_world, turn_rate};
use super::round::{rounded, whole};
use super::sound::Cue;
use crate::planet_living::messages::BodyChanged;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_lod::yield_slice::{background, sliced, yield_slice};
use crate::planet_veg::gpu::bands::{BAND_FADE_M, FAR_FADE_SHARE, tree_stiffness};
use crate::planet_veg::gpu::buffers::{Packer, VegKind};
use crate::planet_veg::gpu::draw::veg_mesh;
use crate::planet_veg::shore_render::stands_round;
use crate::planet_veg::rock_render::{ROCK_BASE_SEED, ROCK_MESH_RES, ROCK_TYPES};
use crate::planet_veg::stream::{VegSource, encode_placed, place_chunk};
use crate::planet_veg::trees_render::TreeAssets;
use crate::cave_sdf::polygonize_cave_sdf;
use crate::rock_shapes::make_rock_sdf;
use bevy::asset::AssetId;
use bevy::math::{DAffine3, DVec3, Vec3, Vec4};
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use jayzee_world::breakage::{Blow, BlowKind, Broken, Piece, PieceQ};
use jayzee_world::fire::Burn;
use jayzee_world::material::{self, Material};
use jayzee_world::place::{BodyKey, Shape, Triangle};
use jayzee_world::state::Happening;
use jayzee_world::sway;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

const TIER_M: [f64; 2] = [14.0, 35.0];
const TIER_HYSTERESIS: f64 = 0.12;
const RETURN_M: f64 = 79.5;
const RETURN_HYSTERESIS: f64 = 1.06;
const DRAWN_MOST_M: f64 = 900.0;
const TASKS_MOST: usize = 2;
const PLACED_KEPT: usize = 32;
const SHAKE_S: f64 = 1.4;
const SHAKE_DAMP: f64 = 4.2;
const SHAKE_RATE: f64 = 31.0;
const SHAKE_LEAST: f64 = 0.000_4;
const LAG_S: f32 = 0.11;
const FLAG_MOVING: u32 = 1;
const FLAG_SHAKEN: u32 = 2;
const FLAG_BURNT: u32 = 4;
const ROCK_SEED_STEP: i32 = 7919;
const ROCK_REACH: f64 = 1.5;
const FRAME_TRIANGLES: usize = 512;
const GRID_LOOKUPS: usize = 128;
const QUENCHED_FROM: u32 = 300;
const DRIED_AT: u32 = 380;
const MARKS_STEP_M: f64 = 3.0;
const SWAY_REACH: f32 = 1.6;
const BARE_FOOT_MM: f64 = 150.0;
const GROUND_DUST: [f32; 3] = [0.44, 0.36, 0.26];
pub const CHAR_ACROSS: usize = 8;
pub const CHAR_LEVELS: usize = 24;
pub const CHAR_HEAD: usize = CHAR_LEVELS * 2;
pub const CHAR_WORDS: usize = CHAR_HEAD + CHAR_ACROSS * CHAR_ACROSS * CHAR_LEVELS;

pub struct Tick {
    pub tick: u64,
    pub fraction: f64,
    pub seconds: f64,
    pub eye: DVec3,
}

pub struct Plants {
    pub source: VegSource,
    pub centre: DVec3,
    pub species: u32,
    pub trees: Option<Arc<TreeAssets>>,
}

pub struct Meshes<'a> {
    pub assets: &'a mut Assets<Mesh>,
    pub whole: &'a dyn Fn(VegKind, u32, usize) -> Option<Handle<Mesh>>,
}

#[derive(Clone)]
struct Drawable {
    piece: usize,
    mesh: Handle<Mesh>,
    centre: Vec3,
    radius: f32,
}

struct Drawn {
    tier: usize,
    version: u64,
    pieces: Vec<Drawable>,
    stems: Vec<(usize, Stem)>,
}

struct Next {
    drawn: Drawn,
    left: VecDeque<CutPiece>,
}

struct Making {
    tier: usize,
    version: u64,
    task: Task<Vec<CutPiece>>,
}

struct Strike {
    at_s: f64,
    towards: Vec3,
    reach: f64,
}

#[derive(Debug, PartialEq)]
struct CharFrame {
    lo: DVec3,
    level_mm: f64,
    reach: [f64; 2],
    middles: [[f64; 2]; CHAR_LEVELS],
}

impl CharFrame {
    async fn of(shape: &Shape) -> CharFrame {
        let corners = |triangle: &Triangle| triangle.corners.map(|corner| DVec3::from_array(corner.map(f64::from)));
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for part in shape.triangles.chunks(FRAME_TRIANGLES) {
            part.iter().flat_map(corners).for_each(|p| (lo, hi) = (lo.min(p), hi.max(p)));
            yield_slice().await;
        }
        if lo.x > hi.x {
            (lo, hi) = (DVec3::ZERO, DVec3::ONE);
        }
        let level_mm = ((hi.y - lo.y) / CHAR_LEVELS as f64).max(1.0);
        let level_of = |p: DVec3| (((p.y - lo.y) / level_mm) as usize).min(CHAR_LEVELS - 1);
        let mut sums = [[0.0f64; 3]; CHAR_LEVELS];
        for part in shape.triangles.chunks(FRAME_TRIANGLES) {
            for p in part.iter().filter(|triangle| !triangle.leaf).flat_map(corners) {
                let sum = &mut sums[level_of(p)];
                *sum = [sum[0] + p.x, sum[1] + p.z, sum[2] + 1.0];
            }
            yield_slice().await;
        }
        let bare = [(lo.x + hi.x) * 0.5, (lo.z + hi.z) * 0.5];
        let mut held = sums.iter().find(|sum| sum[2] > 0.0).map_or(bare, |sum| [sum[0] / sum[2], sum[1] / sum[2]]);
        let middles = sums.map(|sum| {
            if sum[2] > 0.0 {
                held = [sum[0] / sum[2], sum[1] / sum[2]];
            }
            held
        });
        let mut reach = [1.0f64; 2];
        for part in shape.triangles.chunks(FRAME_TRIANGLES) {
            for p in part.iter().flat_map(corners) {
                let middle = middles[level_of(p)];
                reach = [reach[0].max((p.x - middle[0]).abs()), reach[1].max((p.z - middle[1]).abs())];
            }
            yield_slice().await;
        }
        CharFrame { lo, level_mm, reach, middles }
    }

    fn point(&self, cell: [usize; 3]) -> [i32; 3] {
        let across = |n: usize, axis: usize| {
            let u = (2 * n + 1) as f64 / CHAR_ACROSS as f64 - 1.0;
            self.middles[cell[1]][axis] + u * u.abs() * self.reach[axis]
        };
        [across(cell[0], 0), self.lo.y + (cell[1] as f64 + 0.5) * self.level_mm, across(cell[2], 1)].map(|v| v.round() as i32)
    }

    async fn words(&self, burn: &Burn, before: Option<&[u32]>) -> Vec<u32> {
        let mut words = Vec::with_capacity(CHAR_WORDS);
        words.extend(self.middles.iter().flatten().map(|v| (*v as f32).to_bits()));
        for cell in 0..CHAR_WORDS - CHAR_HEAD {
            let p = self.point([cell % CHAR_ACROSS, cell / CHAR_ACROSS % CHAR_LEVELS, cell / (CHAR_ACROSS * CHAR_LEVELS)]);
            let heat = burn.heat_at(p).clamp(0, 0xffff) as u32;
            let held = before.and_then(|words| words.get(CHAR_HEAD + cell)).copied().unwrap_or(0);
            words.push(burn.char_at(p).clamp(0, 0xff) as u32 | soaked(held, heat) << 8 | heat << 16);
            if cell % GRID_LOOKUPS == GRID_LOOKUPS - 1 {
                yield_slice().await;
            }
        }
        words
    }
}

fn soaked(held: u32, heat: u32) -> u32 {
    let (was_hot, was_wet) = (held >> 16 >= QUENCHED_FROM, held >> 8 & 0xff);
    if heat >= DRIED_AT {
        0
    } else if was_hot && heat == 0 {
        0xff
    } else {
        was_wet
    }
}

struct Charred {
    frame: Arc<CharFrame>,
    words: Vec<u32>,
    scorch: f32,
}

async fn charred(shape: Shape, held: Option<Arc<CharFrame>>, burn: Arc<Burn>, before: Option<Arc<CharGrid>>) -> Charred {
    let frame = match held {
        Some(frame) => frame,
        None => Arc::new(CharFrame::of(&shape).await),
    };
    let words = frame.words(&burn, before.as_ref().map(|grid| grid.words.as_slice())).await;
    let low = CHAR_ACROSS * 3;
    let base = (0..CHAR_ACROSS).flat_map(|z| &words[CHAR_HEAD + z * CHAR_ACROSS * CHAR_LEVELS..][..low]);
    let scorch = base.map(|word| (word & 0xff) as f32 / 255.0).fold(0.0, f32::max);
    Charred { frame, words, scorch }
}

pub(super) async fn rock_geometry(kind: usize) -> Geometry {
    let sdf = make_rock_sdf(ROCK_BASE_SEED + kind as i32 * ROCK_SEED_STEP);
    let step = 2.0 * ROCK_REACH / (ROCK_MESH_RES as f64 - 1.0);
    let at = |n: usize| n as f64 * step - ROCK_REACH;
    let mut field = Vec::with_capacity(ROCK_MESH_RES.pow(3));
    for k in 0..ROCK_MESH_RES {
        for j in 0..ROCK_MESH_RES {
            field.extend((0..ROCK_MESH_RES).map(|i| sdf(at(i), at(j), at(k))));
        }
        yield_slice().await;
    }
    let hull = {
        let read = Cell::new(0usize);
        polygonize_cave_sdf(|_, _, _| field[read.replace(read.get() + 1)], ROCK_MESH_RES)
    };
    yield_slice().await;
    let points: Vec<Vec3> = hull.positions.chunks_exact(3).map(|p| Vec3::new(p[0], p[1], p[2])).collect();
    let mut sums = vec![Vec3::ZERO; points.len()];
    for triangle in hull.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|corner| points[triangle[corner] as usize]);
        let area_weighted = (c - b).cross(a - b);
        triangle.iter().for_each(|vertex| sums[*vertex as usize] += area_weighted);
    }
    Geometry {
        positions: points.iter().map(|point| point.to_array()).collect(),
        normals: sums.into_iter().map(|sum| sum.normalize_or_zero().to_array()).collect(),
        uvs: vec![[0.0, 0.0]; points.len()],
        indices: hull.indices,
    }
}

struct Body {
    seat: Seat,
    shape: Shape,
    to_world: DAffine3,
    broken: Option<Arc<Broken>>,
    burn: Option<Arc<Burn>>,
    version: u64,
    planted: Option<Planted>,
    shade: Option<Seat>,
    shade_hidden: bool,
    making: Option<Making>,
    next: Option<Next>,
    drawn: Option<Drawn>,
    hidden: bool,
    tier: usize,
    char_slot: Option<u32>,
    char_frame: Option<Arc<CharFrame>>,
    grid: Option<Arc<CharGrid>>,
    grid_due: bool,
    scorch: f32,
    strike: Option<Strike>,
    marks: Vec<Mark>,
    surveyed: Vec<Mark>,
    marks_for: u64,
}

impl Body {
    fn made_of(&self) -> Material {
        material::of(self.shape.material)
    }

    fn root(&self) -> DVec3 {
        self.to_world.translation
    }

    fn up(&self) -> Vec3 {
        self.to_world.matrix3.y_axis.normalize_or(DVec3::Y).as_vec3()
    }

    fn is_cut(&self) -> bool {
        self.broken.as_ref().is_some_and(|broken| !broken.regions().is_empty() || broken.pieces().iter().any(|piece| !piece.clips.is_empty()))
    }

    fn lasts(&self) -> bool {
        self.burn.as_ref().is_some_and(|burn| burn.charred()) || self.broken.as_ref().is_some_and(|broken| broken.pieces().len() > 1)
    }

    fn pieces(&self) -> &[Piece] {
        self.broken.as_ref().map_or(&[][..], |broken| broken.pieces())
    }

    fn survey(&mut self, rise: &dyn Fn(DVec3) -> Option<f32>, budget: &mut usize) -> bool {
        let Some(drawn) = self.drawn.as_ref().filter(|drawn| drawn.version == self.version) else { return false };
        if self.marks_for != drawn.version {
            self.marks_for = drawn.version;
            let radius = self.broken.as_deref().map_or(self.foot_radius_mm(), |broken| grain_of(broken).2);
            self.surveyed = marks_of(&self.to_world, self.pieces(), &drawn.stems, radius);
        }
        if self.surveyed.is_empty() {
            return false;
        }
        for mark in &mut self.surveyed {
            mark.survey(rise, budget);
        }
        let done = self.surveyed.iter().all(Mark::is_ready);
        if done {
            self.marks = std::mem::take(&mut self.surveyed);
        }
        done
    }

    fn shade_change(&mut self) -> Option<(Seat, bool)> {
        let felled = self.hidden && self.pieces().len() > 1;
        let shade = self.shade.filter(|_| felled != self.shade_hidden)?;
        self.shade_hidden = felled;
        Some((shade, felled))
    }

    fn foot_radius_mm(&self) -> f64 {
        self.char_frame.as_ref().map_or(BARE_FOOT_MM, |frame| (frame.level_mm * 0.5).clamp(80.0, 400.0))
    }

    fn is_current(&self) -> bool {
        let fits = |drawn: &Drawn| drawn.version == self.version && drawn.tier == self.tier;
        self.next.as_ref().map(|next| fits(&next.drawn)).or_else(|| self.drawn.as_ref().map(fits)).unwrap_or(false)
    }
}

enum Placed {
    Growing(Task<Vec<u8>>),
    Here(Arc<Vec<u8>>),
}

enum Rocks {
    Unasked,
    Making(Task<Vec<Arc<Geometry>>>),
    Here(Vec<Arc<Geometry>>),
}

enum Shore {
    Drawn(Arc<Geometry>),
    Walling(Task<Geometry>),
    Here(Arc<Geometry>),
}

pub struct DrawnBodies {
    pub items: Arc<Vec<Item>>,
    pub wanted: Arc<Vec<(AssetId<Mesh>, Look)>>,
    pub pieces: Arc<Vec<u8>>,
    pub chars: Arc<Vec<Arc<CharGrid>>>,
    pub marks: Arc<Vec<u8>>,
}

#[derive(Resource)]
pub struct MatterView {
    pub(super) awake: bool,
    pub(super) debris: Debris,
    pub(super) fires: Fires,
    pub(super) torches: Torches,
    bodies: BTreeMap<BodyKey, Body>,
    placed: HashMap<(VegKind, u64), Placed>,
    trees: HashMap<(u32, usize), Arc<Geometry>>,
    rounding: HashMap<u32, Task<Geometry>>,
    rocks: Rocks,
    shores: HashMap<(u32, bool), Shore>,
    charring: Option<(BodyKey, Task<Charred>)>,
    marked_from: DVec3,
    stamp: u64,
    slots: Vec<bool>,
    dirty: bool,
    composed_for: Option<DVec3>,
    composed: DrawnBodies,
}

impl Default for MatterView {
    fn default() -> Self {
        MatterView {
            awake: false,
            debris: Debris::default(),
            fires: Fires::default(),
            torches: Torches::default(),
            bodies: BTreeMap::new(),
            placed: HashMap::new(),
            trees: HashMap::new(),
            rounding: HashMap::new(),
            rocks: Rocks::Unasked,
            shores: HashMap::new(),
            charring: None,
            marked_from: DVec3::ZERO,
            stamp: 0,
            slots: Vec::new(),
            dirty: false,
            composed_for: None,
            composed: DrawnBodies { items: Arc::default(), wanted: Arc::default(), pieces: Arc::default(), chars: Arc::default(), marks: Arc::default() },
        }
    }
}

pub(super) fn tier_at(metres: f64, held: usize) -> usize {
    let edge = |n: usize| TIER_M[n] * if held > n { 1.0 - TIER_HYSTERESIS } else { 1.0 + TIER_HYSTERESIS };
    if metres >= edge(1) {
        2
    } else if metres >= edge(0) {
        1
    } else {
        0
    }
}

pub(super) fn shore_tier(metres: f64, near_end_m: f32, held: usize) -> usize {
    usize::from(metres >= f64::from(near_end_m - if held == 1 { BAND_FADE_M } else { 0.0 }))
}

async fn shore_to_cut(class: u32, far: bool, drawn: Arc<Geometry>) -> Geometry {
    let made = walled(class, drawn).await;
    if far || stands_round(class) { made } else { rounded(&made, Look::Shore(class)).await }
}

fn grown(plants: &Plants, seat: Seat) -> Task<Vec<u8>> {
    let source = plants.source.clone();
    let (kind, chunk) = (seat.kind, seat.chunk);
    let local = async move { encode_placed(&place_chunk(&source, kind, chunk).await) };
    #[cfg(target_arch = "wasm32")]
    if crate::planet_lod::offload::available() {
        return AsyncComputeTaskPool::get().spawn(async move {
            match crate::planet_lod::offload::place_chunk(kind, chunk).await {
                Some(placed) => encode_placed(&placed),
                None => background(sliced(local)).await,
            }
        });
    }
    AsyncComputeTaskPool::get().spawn(background(sliced(local)))
}

impl MatterView {
    pub(super) fn keep_shore(&mut self, class: u32, far: bool, geometry: Geometry) {
        self.shores.insert((class, far), Shore::Drawn(Arc::new(geometry)));
    }

    pub fn has_bodies(&self) -> bool {
        !self.bodies.is_empty()
    }

    pub fn take(&mut self, change: &BodyChanged, broken: Option<Arc<Broken>>, burn: Option<Arc<Burn>>, now: f64, wind: Vec3) {
        let Some(seat) = Seat::of(change.body) else { return };
        self.stamp += 1;
        let stamp = self.stamp;
        self.dirty = true;
        let body = self.bodies.entry(change.body).or_insert_with(|| Body {
            seat,
            shape: change.shape.clone(),
            to_world: change.left_handed_body_to_world,
            broken: None,
            burn: None,
            version: stamp,
            planted: None,
            shade: None,
            shade_hidden: false,
            making: None,
            next: None,
            drawn: None,
            hidden: false,
            tier: 0,
            char_slot: None,
            char_frame: None,
            grid: None,
            grid_due: false,
            scorch: 0.0,
            strike: None,
            marks: Vec::new(),
            surveyed: Vec::new(),
            marks_for: 0,
        });
        if body.broken != broken {
            body.version = stamp;
            body.broken = broken;
        }
        let (was, is) = (body.burn.as_ref().map_or(0, |burn| burn.burning()), burn.as_ref().map_or(0, |burn| burn.burning()));
        let doused = was >= 2 && is * 2 <= was && burn.as_ref().is_some_and(|burn| !burn.burnt_out() || is == 0);
        if doused && let (Some(old), Some(frame)) = (body.burn.clone(), body.char_frame.clone()) {
            let hot = (0..CHAR_LEVELS).step_by(4).filter_map(|level| {
                let at = frame.point([CHAR_ACROSS / 2, level, CHAR_ACROSS / 2]);
                (old.heat_at(at) > 300).then_some(at)
            });
            let up = body.to_world.matrix3.y_axis.normalize_or(DVec3::Y).as_vec3();
            let spots: Vec<DVec3> = hot.map(|at| body.to_world.transform_point3(DVec3::from_array(at.map(f64::from)))).collect();
            for (n, at) in spots.into_iter().enumerate() {
                self.debris.steam(at, up, 0.35, wind, (stamp as i32) << 4 | n as i32, now);
            }
        }
        body.grid_due |= burn.is_some();
        body.burn = burn;
    }

    fn pose_now(body: &Body, piece: usize, tick: u64) -> PieceQ {
        body.broken.as_ref().and_then(|broken| broken.pieces().get(piece).map(|piece| piece.pose_at(tick))).unwrap_or(PieceQ::STILL)
    }

    pub(super) fn react(
        &mut self,
        tick: u64,
        happening: &Happening,
        floor: &dyn Fn(DVec3) -> f32,
        wind: impl Fn(DVec3) -> Vec3,
        now: f64,
        density: f32,
    ) -> Vec<(Cue, DVec3, Material)> {
        let real = |p: [i32; 3]| DVec3::from_array(p.map(f64::from));
        match happening {
            Happening::Chipped { body: key, blow } | Happening::Cracked { body: key, blow } => {
                let Some(body) = self.bodies.get_mut(key) else { return Vec::new() };
                let Blow { kind, point, direction, piece, .. } = *blow;
                let pose = Self::pose_now(body, usize::from(piece), tick);
                let at = body.to_world.transform_point3(real(pose.apply(point)));
                let along = (body.to_world.matrix3 * real(pose.swung(direction))).normalize_or(DVec3::Y).as_vec3();
                let made_of = material::of(blow.material);
                let strength: f32 = match kind {
                    BlowKind::Chip => 1.0,
                    BlowKind::Crack => 0.7,
                    BlowKind::Break => 1.8,
                };
                let up = body.up();
                let grip = grain_of_body(body).2;
                body.strike = Some(Strike { at_s: now, towards: (along - up * along.dot(up)).normalize_or_zero(), reach: (0.35 / (grip / 100.0).max(0.4)).min(0.5) * f64::from(strength.min(1.2)) });
                let burst = Burst { at, outward: (up * 0.25 - along).normalize_or(up), up, floor: floor(at), strength, seed: seed_of(*key, tick), now, density };
                self.debris.burst(&made_of, &burst);
                let mut calls = vec![(Cue::Strike, at, made_of)];
                if kind != BlowKind::Chip {
                    calls.push((Cue::Crack, at, made_of));
                }
                calls
            }
            Happening::Split { body: key, split } => {
                let Some(body) = self.bodies.get(key) else { return Vec::new() };
                let made_of = body.made_of();
                let at = body.to_world.transform_point3(real(split.clip.at));
                let up = body.up();
                let away = (body.to_world.matrix3 * real(split.towards)).normalize_or(DVec3::Y).as_vec3();
                let burst = Burst { at, outward: (up * 0.5 - away).normalize_or(up), up, floor: floor(at), strength: 2.8, seed: seed_of(*key, tick) ^ 0x55, now, density };
                self.debris.burst(&made_of, &burst);
                if made_of.bole { vec![(Cue::Crack, at, made_of), (Cue::Creak, at, made_of)] } else { vec![(Cue::Crack, at, made_of)] }
            }
            Happening::Fell { body: key, piece } => {
                let Some(body) = self.bodies.get(key) else { return Vec::new() };
                let made_of = body.made_of();
                let pose = Self::pose_now(body, usize::from(*piece), tick);
                let foot = body.to_world.transform_point3(real(pose.apply(pose.pivot)));
                let top = body.shape.triangles.iter().flat_map(|triangle| triangle.corners).max_by_key(|corner| corner[1]).unwrap_or(pose.pivot);
                let tip = body.to_world.transform_point3(real(pose.apply(top)));
                let up = body.up();
                let reach = (tip - foot).as_vec3();
                let along = (reach - up * reach.dot(up)).normalize_or(up.any_orthonormal_vector());
                let length = (reach - up * reach.dot(up)).length().clamp(0.4, 12.0);
                self.debris.landing(&made_of, foot, along, up, length, GROUND_DUST, wind(foot), seed_of(*key, tick) ^ 0x1234, now);
                vec![(Cue::Crash, foot + (along * length * 0.5).as_dvec3(), made_of)]
            }
            Happening::BurntOut { body: key } => self.bodies.get(key).map(|body| vec![(Cue::Hiss, body.root(), body.made_of())]).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub(super) fn dug(&mut self, at: DVec3, up: Vec3, radius: f32, tick: u64, now: f64, density: f32) {
        let seed = (at.x * 977.0 + at.y * 331.0 + at.z * 131.0) as i64 as i32 ^ tick as i32;
        self.debris.spoil(at, up, radius, seed & 0x3fff_ffff, now, density);
    }

    fn source(&mut self, planted: &Planted, plants: &Plants, tier: usize) -> Option<Arc<Geometry>> {
        if planted.kind == VegKind::Tree {
            let species = planted.class & 0xff;
            if let Some(held) = self.trees.get(&(species, tier)) {
                return Some(held.clone());
            }
            if let Some(task) = self.rounding.get_mut(&species).filter(|_| tier == 0) {
                let made = Arc::new(check_ready(task)?);
                self.rounding.remove(&species);
                self.trees.insert((species, tier), made.clone());
                return Some(made);
            }
            let from = &plants.trees.as_ref()?.tiers.get(species as usize)?[tier];
            let made = Geometry { positions: from.positions.clone(), normals: from.normals.clone(), uvs: from.uvs.clone(), indices: from.indices.clone() };
            if tier == 0 {
                let task = AsyncComputeTaskPool::get().spawn(background(sliced(async move { rounded(&made, Look::Tree).await })));
                self.rounding.insert(species, task);
                return None;
            }
            let made = Arc::new(made);
            self.trees.insert((species, tier), made.clone());
            return Some(made);
        }
        if let Some(class) = planted.shore_class() {
            let held = self.shores.get_mut(&(class, tier == 1))?;
            if let Shore::Drawn(raw) = held {
                let raw = raw.clone();
                *held = Shore::Walling(AsyncComputeTaskPool::get().spawn(background(sliced(shore_to_cut(class, tier == 1, raw)))));
            }
            if let Shore::Walling(task) = held
                && let Some(made) = check_ready(task)
            {
                *held = Shore::Here(Arc::new(made));
            }
            return if let Shore::Here(made) = held { Some(made.clone()) } else { None };
        }
        if let Rocks::Making(task) = &mut self.rocks
            && let Some(made) = check_ready(task)
        {
            self.rocks = Rocks::Here(made);
        }
        match &self.rocks {
            Rocks::Unasked => {
                let made = async {
                    let mut rocks = Vec::with_capacity(ROCK_TYPES);
                    for kind in 0..ROCK_TYPES {
                        rocks.push(Arc::new(rock_geometry(kind).await));
                        yield_slice().await;
                    }
                    rocks
                };
                self.rocks = Rocks::Making(AsyncComputeTaskPool::get().spawn(background(sliced(made))));
                None
            }
            Rocks::Making(_) => None,
            Rocks::Here(rocks) => rocks.get(planted.class as usize).cloned(),
        }
    }

    fn plant(&mut self, key: BodyKey, plants: &Plants) {
        let Some(body) = self.bodies.get_mut(&key) else { return };
        let name = (body.seat.kind, body.seat.chunk);
        if self.placed.len() > PLACED_KEPT {
            self.placed.retain(|held, placed| *held == name || matches!(placed, Placed::Growing(_)));
        }
        let placed = self.placed.entry(name).or_insert_with(|| Placed::Growing(grown(plants, body.seat)));
        if let Placed::Growing(task) = placed
            && let Some(bytes) = check_ready(task)
        {
            *placed = Placed::Here(Arc::new(bytes));
        }
        if let Placed::Here(bytes) = placed {
            body.planted = Planted::read(bytes, plants.centre, body.seat);
            body.shade = shade_beside(bytes, body.seat);
        }
    }

    pub(super) fn tend(&mut self, eye: DVec3, plants: &Plants, meshes: &mut Meshes, ready: &Ready) -> Vec<(Seat, bool)> {
        let mut hides = Vec::new();
        let mut near: Vec<(f64, BodyKey)> = Vec::with_capacity(self.bodies.len());
        for (key, body) in &mut self.bodies {
            let away = (body.root() - eye).length();
            let band = body.planted.as_ref().and_then(Planted::band);
            let most = band.map_or(DRAWN_MOST_M, |band| f64::from(band.far_end_m));
            let reach = if body.lasts() { most } else { RETURN_M.min(most) };
            let held = body.hidden || body.next.is_some() || body.making.is_some();
            let idle = body.broken.is_none() && body.burn.is_none();
            let slack = if held { RETURN_HYSTERESIS } else { 1.0 };
            if idle || away > reach * slack {
                if body.hidden && !body.lasts() {
                    body.hidden = false;
                    hides.push((body.seat, false));
                }
                self.dirty |= body.drawn.is_some();
                (body.drawn, body.next, body.making) = (None, None, None);
                if let Some(slot) = body.char_slot.take() {
                    self.slots[slot as usize] = false;
                }
                (body.grid, body.grid_due) = (None, body.burn.is_some());
                hides.extend(body.shade_change());
                continue;
            }
            hides.extend(body.shade_change());
            body.tier = match band {
                _ if body.seat.kind == VegKind::Tree => tier_at(away, body.tier),
                Some(band) if band.far => shore_tier(away, band.near_end_m, body.tier),
                _ => 0,
            };
            near.push((away, *key));
        }
        self.bodies.retain(|_, body| body.hidden || body.broken.is_some() || body.burn.is_some());
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut making = near.iter().filter(|(_, key)| self.bodies.get(key).is_some_and(|body| body.making.is_some())).count();
        let mut uploaded = false;
        self.take_grid(&near);
        for (_, key) in near {
            if self.bodies.get(&key).is_some_and(|body| body.planted.is_none()) {
                self.plant(key, plants);
            }
            let Some(body) = self.bodies.get_mut(&key) else { continue };
            let Some(planted) = body.planted else { continue };
            if planted.shore_class().is_some_and(|class| !breaks(class)) {
                continue;
            }
            if body.grid_due
                && self.charring.is_none()
                && let Some(burn) = &body.burn
            {
                let made = charred(body.shape.clone(), body.char_frame.clone(), burn.clone(), body.grid.clone());
                self.charring = Some((key, AsyncComputeTaskPool::get().spawn(background(sliced(made)))));
                body.grid_due = false;
            }
            if let Some(task) = &mut body.making
                && let Some(made) = check_ready(&mut task.task)
            {
                let mut stems: Vec<(usize, Stem)> = made.iter().filter_map(|part| part.stem.map(|stem| (part.piece, stem))).collect();
                stems.dedup_by_key(|(piece, _)| *piece);
                body.next = Some(Next { drawn: Drawn { tier: task.tier, version: task.version, pieces: Vec::with_capacity(made.len()), stems }, left: made.into() });
                body.making = None;
                making -= 1;
                self.dirty = true;
            }
            if let Some(next) = &mut body.next {
                if !uploaded && let Some(part) = next.left.pop_front() {
                    uploaded = true;
                    self.dirty = true;
                    let CutPiece { piece, geometry, centre, radius, .. } = part;
                    let filled = if geometry.indices.is_empty() { Geometry { positions: vec![[0.0; 3]; 3], normals: vec![[0.0, 1.0, 0.0]; 3], uvs: vec![[0.0; 2]; 3], indices: vec![0, 1, 2] } } else { geometry };
                    let mesh = meshes.assets.add(veg_mesh(filled.positions, filled.normals, filled.uvs, filled.indices));
                    next.drawn.pieces.push(Drawable { piece, mesh, centre, radius });
                }
                if next.left.is_empty() && next.drawn.pieces.iter().all(|piece| ready.has(piece.mesh.id())) {
                    body.drawn = body.next.take().map(|next| next.drawn);
                    self.dirty = true;
                    if !body.hidden {
                        body.hidden = true;
                        hides.push((body.seat, true));
                    }
                }
            }
            if body.is_current() || body.making.is_some() {
                continue;
            }
            let (tier, version) = (body.tier, body.version);
            if !body.is_cut() && !(tier == 0 && planted.is_woody()) {
                if let Some(mesh) = (meshes.whole)(planted.kind, planted.geometry(plants.species), tier) {
                    let whole = Drawable { piece: 0, mesh, centre: Vec3::ZERO, radius: f32::INFINITY };
                    body.next = Some(Next { drawn: Drawn { tier, version, pieces: vec![whole], stems: Vec::new() }, left: VecDeque::new() });
                    self.dirty = true;
                }
                continue;
            }
            if making >= TASKS_MOST {
                continue;
            }
            let broken = body.broken.clone().filter(|_| body.is_cut());
            let to_body = body.to_world.inverse() * planted.world_from_mould();
            let Some(source) = self.source(&planted, plants, tier) else { continue };
            let made = async move {
                match broken {
                    Some(broken) => cut(source, planted.look(), broken, to_body).await,
                    None => whole(source).await,
                }
            };
            let task = AsyncComputeTaskPool::get().spawn(background(sliced(made)));
            if let Some(body) = self.bodies.get_mut(&key) {
                body.making = Some(Making { tier, version, task });
                making += 1;
            }
        }
        hides
    }

    fn take_grid(&mut self, near: &[(f64, BodyKey)]) {
        let Some((key, task)) = &mut self.charring else { return };
        let Some(Charred { frame, words, scorch }) = check_ready(task) else { return };
        let key = *key;
        self.charring = None;
        let Some(body) = self.bodies.get_mut(&key).filter(|body| body.burn.is_some()) else { return };
        body.char_frame = Some(frame);
        body.scorch = scorch;
        if !near.iter().any(|(_, held)| *held == key) {
            return;
        }
        let slot = *body.char_slot.get_or_insert_with(|| match self.slots.iter().position(|used| !used) {
            Some(free) => {
                self.slots[free] = true;
                free as u32
            }
            None => {
                self.slots.push(true);
                self.slots.len() as u32 - 1
            }
        });
        self.stamp += 1;
        body.grid = Some(Arc::new(CharGrid { slot, stamp: self.stamp, words }));
        self.dirty = true;
    }

    pub(super) fn survey(&mut self, eye: DVec3, rise: &dyn Fn(DVec3) -> Option<f32>) {
        let mut budget = POSTS_PER_FRAME;
        for body in self.bodies.values_mut() {
            let shades = body.scorch >= SCORCH_LEAST || body.pieces().len() > 1;
            if budget > 0 && shades && body.hidden && (body.root() - eye).length() < MARK_SEEN_M * 1.2 {
                self.dirty |= body.survey(rise, &mut budget);
            }
        }
    }

    fn packed_marks(&self, origin: &FloatingOrigin, now: &Tick) -> Vec<u8> {
        let mut near: Vec<(f64, &Body, &Mark)> = self
            .bodies
            .values()
            .filter(|body| body.hidden)
            .flat_map(|body| body.marks.iter().map(move |mark| (mark.away(now.eye), body, mark)))
            .filter(|(away, ..)| *away < MARK_SEEN_M)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut bytes = Vec::new();
        let mut shown = 0;
        for (_, body, mark) in near {
            if shown == MARKS_MAX {
                break;
            }
            let scorch = if body.burn.is_some() { body.scorch } else { 0.0 };
            shown += usize::from(mark.pack(origin, body.pieces(), scorch, now.tick, &mut bytes));
        }
        bytes
    }

    pub(super) fn compose(&mut self, origin: &FloatingOrigin, now: Tick) -> DrawnBodies {
        let busy = self.bodies.values().any(|body| {
            let falls = |tick: u64| body.broken.as_ref().is_some_and(|broken| broken.moving(tick));
            falls(now.tick) || falls(now.tick + 1) || falls(now.tick.saturating_sub(2)) || body.strike.is_some()
        });
        let strayed = (now.eye - self.marked_from).length() > MARKS_STEP_M && self.bodies.values().any(|body| !body.marks.is_empty());
        if busy || strayed || self.dirty || self.composed_for != Some(origin.position) {
            self.dirty = false;
            self.marked_from = now.eye;
            self.composed_for = Some(origin.position);
            let (mut items, mut wanted, mut chars) = (Vec::new(), Vec::new(), Vec::new());
            let mut bytes = Vec::new();
            for body in self.bodies.values_mut() {
                let look = body.planted.as_ref().map_or(Look::Rock, Planted::look);
                if let Some(next) = &body.next {
                    wanted.extend(next.drawn.pieces.iter().map(|piece| (piece.mesh.id(), look)));
                }
                if body.strike.as_ref().is_some_and(|strike| !(0.0..SHAKE_S).contains(&(now.seconds - strike.at_s))) {
                    body.strike = None;
                }
                if !body.hidden {
                    continue;
                }
                let (Some(drawn), Some(planted)) = (&body.drawn, &body.planted) else { continue };
                if let Some(grid) = &body.grid {
                    chars.push(grid.clone());
                }
                let mut written: Option<(usize, Packed, u32)> = None;
                for drawable in &drawn.pieces {
                    if written.as_ref().is_none_or(|(piece, ..)| *piece != drawable.piece) {
                        let packed = Packed::of(body, drawable.piece, &now);
                        let instance = (bytes.len() / PIECE_BYTES) as u32;
                        packed.write(body, planted, origin, &now, &mut bytes);
                        written = Some((drawable.piece, packed, instance));
                    }
                    let Some((_, packed, instance)) = &written else { continue };
                    let centre = packed.pose.transform_point3(planted.world_from_mould().transform_point3(drawable.centre.as_dvec3()));
                    items.push(Item { mesh: drawable.mesh.id(), look, instance: *instance, centre: origin.to_local(centre), radius: drawable.radius * planted.scale * SWAY_REACH + 0.3 });
                }
            }
            let marks = Arc::new(self.packed_marks(origin, &now));
            self.composed = DrawnBodies { items: Arc::new(items), wanted: Arc::new(wanted), pieces: Arc::new(bytes), chars: Arc::new(chars), marks };
        }
        let DrawnBodies { items, wanted, pieces, chars, marks } = &self.composed;
        DrawnBodies { items: items.clone(), wanted: wanted.clone(), pieces: pieces.clone(), chars: chars.clone(), marks: marks.clone() }
    }
}

fn seed_of(key: BodyKey, tick: u64) -> i32 {
    (key.0 ^ key.0 >> 32 ^ tick.wrapping_mul(0x9e37_79b9)) as i32 & 0x3fff_ffff
}

fn grain_of_body(body: &Body) -> (DVec3, DVec3, f64) {
    body.broken.as_deref().map_or((DVec3::ZERO, DVec3::Y, 100.0), grain_of)
}

struct Packed {
    pose: DAffine3,
    omega: Vec3,
    pivot: DVec3,
    shake: Vec3,
    flags: u32,
}

impl Packed {
    fn of(body: &Body, piece: usize, now: &Tick) -> Packed {
        let [from, to, after] = [0, 1, 2].map(|ahead| MatterView::pose_now(body, piece, now.tick + ahead));
        let from = if from == PieceQ::STILL { PieceQ { pivot: to.pivot, towards: to.towards, ..from } } else { from };
        let posed = Posed::between(&from, &to, now.fraction);
        let mut flags = 0;
        let (mut pose, mut omega) = (DAffine3::IDENTITY, Vec3::ZERO);
        let pivot = body.to_world.transform_point3(DVec3::from_array(from.pivot.map(f64::from)));
        if !posed.is_still() {
            flags |= FLAG_MOVING;
            pose = in_world(&body.to_world, &posed.matrix());
            let next = in_world(&body.to_world, &Posed::between(&to, &after, now.fraction).matrix());
            omega = turn_rate(&pose, &next);
        }
        let mut shake = Vec3::ZERO;
        if let Some(strike) = &body.strike {
            let age = now.seconds - strike.at_s;
            let size = strike.reach * 0.08 * (-age * SHAKE_DAMP).exp();
            if size > SHAKE_LEAST {
                flags |= FLAG_SHAKEN;
                shake = strike.towards * (size * libm::sin(age * SHAKE_RATE)) as f32;
            }
        }
        if body.grid.is_some() {
            flags |= FLAG_BURNT;
        }
        Packed { pose, omega, pivot, shake, flags }
    }

    fn write(&self, body: &Body, planted: &Planted, origin: &FloatingOrigin, now: &Tick, out: &mut Vec<u8>) {
        let made_of = body.made_of();
        let start = out.len();
        let root = body.root();
        let moved = origin.to_local(self.pose.transform_point3(root));
        let pose = rows(&DAffine3 { matrix3: self.pose.matrix3, translation: DVec3::ZERO });
        let to_body = rows(&(body.to_world.inverse() * planted.world_from_mould()));
        let (foot, grain, radius) = grain_of_body(body);
        let plain = |v: Vec3, w: f32| v.extend(w);
        let colour = |c: [u8; 3], w: f32| Vec3::from_array(linear(c)).extend(w);
        let share = |v: i32| v as f32 / 255.0;
        let far_end = planted.band().map_or(0.0, |band| band.far_end_m);
        let (char_lo, char_reach) = body.char_frame.as_ref().map_or((Vec4::ZERO, Vec4::ONE), |frame| (frame.lo.as_vec3().extend(0.0), Vec4::new(frame.reach[0] as f32, frame.level_mm as f32, frame.reach[1] as f32, 0.0)));
        let (char_lo, char_reach) = (char_lo.with_w(far_end), char_reach.with_w(far_end * FAR_FADE_SHARE));
        let stiffness = planted.band().map_or_else(|| tree_stiffness(planted.class & 0xff), |band| band.stiffness);
        let [along, across] = sway::cycles(stiffness).map(|count| count as f32);
        let first = [
            plain(origin.to_local(planted.anchor), planted.phase),
            Vec4::from(planted.rotation),
            Vec4::from(planted.turn),
            plain(planted.local, planted.scale),
            Vec4::new(planted.yaw, planted.squash, planted.variant, radius as f32),
        ];
        let rest = [
            pose[0].truncate().extend(moved.x),
            pose[1].truncate().extend(moved.y),
            pose[2].truncate().extend(moved.z),
            plain(origin.to_local(root), stiffness),
            plain(self.omega, LAG_S),
            plain(origin.to_local(self.pivot), super::debris::wrapped(now.seconds)),
            plain(self.shake, along),
            to_body[0],
            to_body[1],
            to_body[2],
            plain(foot.as_vec3(), made_of.ring as f32),
            plain(grain.as_vec3(), made_of.rays as f32),
            colour(made_of.face, share(made_of.bundle)),
            colour(made_of.late, share(made_of.grain)),
            colour(made_of.bark, across),
            char_lo,
            char_reach,
        ];
        let mut packer = Packer(out);
        first.iter().for_each(|v| {
            packer.f32s(&v.to_array());
        });
        packer.u32s(&[planted.tint, planted.class & 0xff, self.flags, body.char_slot.unwrap_or(0)]);
        rest.iter().for_each(|v| {
            packer.f32s(&v.to_array());
        });
        debug_assert_eq!(out.len() - start, PIECE_BYTES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_world::material::HARDWOOD;
    use jayzee_world::place::{Place, Spot};

    fn planted() -> Planted {
        Planted {
            kind: VegKind::Tree,
            anchor: DVec3::new(0.0, 100.0, 0.0),
            rotation: Quat::IDENTITY,
            local: Vec3::ZERO,
            scale: 1.0,
            turn: Quat::IDENTITY,
            yaw: 0.4,
            phase: 0.2,
            tint: 0xffffff,
            class: 3,
            squash: 1.0,
            variant: 0.0,
        }
    }

    fn view(strike: Option<Strike>) -> MatterView {
        let mut view = MatterView { awake: true, dirty: true, ..default() };
        let shape = Shape { material: HARDWOOD, root: Spot { place: Place { face: 0, u: 0, v: 0 }, height_mm: 0 }, yaw_q16: 0, triangles: Vec::new().into() };
        let mesh = Drawable { piece: 0, mesh: Handle::default(), centre: Vec3::ZERO, radius: 2.0 };
        let body = Body {
            seat: Seat { kind: VegKind::Tree, chunk: 1, index: 2 },
            shape,
            to_world: DAffine3::from_translation(DVec3::new(0.0, 100.0, 0.0)) * DAffine3::from_scale(DVec3::new(0.001, 0.001, -0.001)),
            broken: Some(Arc::new(Broken::new(BodyKey(5), HARDWOOD))),
            burn: None,
            version: 1,
            planted: Some(planted()),
            shade: None,
            shade_hidden: false,
            making: None,
            next: None,
            drawn: Some(Drawn { tier: 0, version: 1, pieces: vec![mesh.clone(), mesh], stems: Vec::new() }),
            hidden: true,
            tier: 0,
            char_slot: None,
            char_frame: None,
            grid: None,
            grid_due: false,
            scorch: 0.0,
            strike,
            marks: Vec::new(),
            surveyed: Vec::new(),
            marks_for: 0,
        };
        view.bodies.insert(BodyKey(5), body);
        view
    }

    fn at(seconds: f64) -> Tick {
        Tick { tick: 40, fraction: 0.25, seconds, eye: DVec3::new(0.0, 102.0, 0.0) }
    }

    #[test]
    fn a_frozen_clock_gives_the_same_instances_every_frame() {
        let origin = FloatingOrigin::default();
        let mut still = view(None);
        let first = still.compose(&origin, at(10.0));
        assert_eq!((first.items.len(), first.pieces.len()), (2, PIECE_BYTES), "the parts of one piece share its record");
        assert!(first.marks.is_empty(), "nothing fell or burnt");
        for _ in 0..5 {
            assert!(Arc::ptr_eq(&still.compose(&origin, at(10.0)).pieces, &first.pieces), "a body at rest is not written again");
        }
        let blow = || Some(Strike { at_s: 9.9, towards: Vec3::X, reach: 0.4 });
        let mut shaken = view(blow());
        let [one, two, later] = [10.0, 10.0, 10.05].map(|now| shaken.compose(&origin, at(now)).pieces);
        assert_eq!(one, two, "the clock stands still, so the shaken body does");
        assert_ne!(one, later, "a struck body moves when the clock does");
    }

    #[test]
    fn a_body_at_rest_is_drawn_without_the_moving_flag() {
        let origin = FloatingOrigin::default();
        let pieces = view(None).compose(&origin, at(10.0)).pieces;
        let flags = u32::from_le_bytes(pieces[5 * 16 + 8..5 * 16 + 12].try_into().unwrap());
        assert_eq!(flags & (FLAG_MOVING | FLAG_SHAKEN | FLAG_BURNT), 0);
    }

    #[test]
    fn scorched_ground_is_marked_without_any_fire_and_is_surveyed_in_shares() {
        let origin = FloatingOrigin::default();
        let mut view = view(None);
        let asked = std::cell::Cell::new(0usize);
        let rise = |_: DVec3| {
            asked.set(asked.get() + 1);
            Some(0.0)
        };
        let eye = at(10.0).eye;
        view.survey(eye, &rise);
        assert_eq!(asked.get(), 0, "an unburnt body asks nothing of the ground");
        let shape = view.bodies[&BodyKey(5)].shape.clone();
        let body = view.bodies.get_mut(&BodyKey(5)).unwrap();
        (body.burn, body.scorch) = (Some(Arc::new(Burn::new(&shape))), 0.8);
        for frame in 1..=3 {
            view.survey(eye, &rise);
            assert_eq!(asked.get(), frame * POSTS_PER_FRAME);
        }
        assert_eq!(view.compose(&origin, at(10.0)).marks.len(), crate::planet_matter_view::marks::MARK_BYTES);
        assert!(view.fires.is_out());
        view.survey(eye, &rise);
        assert_eq!(asked.get(), 3 * POSTS_PER_FRAME, "a surveyed body is not surveyed again");
    }

    #[test]
    fn a_char_grid_made_in_slices_holds_what_the_burn_holds_at_each_cell() {
        let corner = |n: i32| [(n * 37) % 160 - 80, n * 5, (n * 53) % 160 - 80];
        let triangles: Vec<Triangle> = (0..1200).map(|n| Triangle { corners: [corner(n), corner(n + 7), corner(n + 13)], leaf: n % 5 == 0 }).collect();
        let root = Spot { place: Place { face: 0, u: 0, v: 0 }, height_mm: 0 };
        let shape = Shape { material: HARDWOOD, root, yaw_q16: 0, triangles: triangles.into() };
        let mut burn = Burn::new(&shape);
        burn.heat(&shape, root, 4000, 1500);
        let burn = Arc::new(burn);
        let made = bevy::tasks::block_on(charred(shape.clone(), None, burn.clone(), None));
        assert_eq!(made.words.len(), CHAR_WORDS);
        let mut hot = 0;
        for (cell, word) in made.words[CHAR_HEAD..].iter().enumerate() {
            let at = made.frame.point([cell % CHAR_ACROSS, cell / CHAR_ACROSS % CHAR_LEVELS, cell / CHAR_ACROSS / CHAR_LEVELS]);
            assert_eq!((word & 0xff, word >> 8 & 0xff, word >> 16), (burn.char_at(at) as u32, 0, burn.heat_at(at) as u32));
            hot += usize::from(word >> 16 > 0);
        }
        assert!(hot > 0, "the fire heated nothing");
        let again = bevy::tasks::block_on(charred(shape.clone(), Some(made.frame.clone()), burn.clone(), None));
        assert_eq!(again.words, made.words);
        let mut doused = (*burn).clone();
        doused.wet(&shape, root, 4000);
        let before = Arc::new(CharGrid { slot: 0, stamp: 1, words: made.words.clone() });
        let after = bevy::tasks::block_on(charred(shape, Some(made.frame.clone()), Arc::new(doused), Some(before)));
        let mut quenched = 0;
        for (was, is) in made.words[CHAR_HEAD..].iter().zip(&after.words[CHAR_HEAD..]) {
            if was >> 16 >= QUENCHED_FROM && is >> 16 == 0 {
                assert_eq!(is >> 8 & 0xff, 0xff, "a doused cell is drawn dry");
                quenched += 1;
            }
        }
        assert!(quenched > 0, "the water reached nothing");
    }

    #[test]
    fn a_doused_cell_stays_wet_until_it_is_hot_again() {
        let word = |wet: u32, heat: u32| wet << 8 | heat << 16 | 0x40;
        assert_eq!(soaked(word(0, 1200), 0), 0xff, "water stops a hot cell at once");
        assert_eq!(soaked(word(0, 1200), 1120), 0, "a burning cell that cools is dry");
        assert_eq!(soaked(word(0, 40), 0), 0, "a cell that cooled by itself is dry");
        assert_eq!([soaked(word(0xff, 0), 0), soaked(word(0xff, 0), 90), soaked(word(0xff, 90), DRIED_AT)], [0xff, 0xff, 0]);
    }

    #[test]
    fn the_rocks_cut_here_are_the_rocks_drawn_by_the_vegetation() {
        for (kind, whole) in crate::planet_veg::rock_render::build_rock_meshes().into_iter().enumerate() {
            let made = bevy::tasks::block_on(rock_geometry(kind));
            assert!(made.positions == whole.positions && made.normals == whole.normals && made.indices == whole.indices, "rock {kind}");
        }
    }

    #[test]
    fn a_palm_keeps_its_drawn_silhouette_at_its_first_cut() {
        use crate::planet_veg::shore::{PALM, THICKET};
        use crate::planet_veg::shore_render::build_near;
        for class in PALM..THICKET {
            let standing = bevy::tasks::block_on(build_near(class));
            let drawn = Geometry { positions: standing.positions, normals: standing.normals, uvs: standing.uvs, indices: standing.indices };
            let cut = bevy::tasks::block_on(shore_to_cut(class, false, Arc::new(drawn.clone())));
            assert!(cut.positions == drawn.positions && cut.uvs == drawn.uvs, "class {class}: the first cut moves the bark");
            let corners = |geometry: &Geometry| -> Vec<[u32; 3]> {
                geometry.indices.chunks_exact(3).map(|triangle| { let mut at = [triangle[0], triangle[1], triangle[2]]; at.sort_unstable(); at }).collect()
            };
            assert_eq!(corners(&cut), corners(&drawn), "class {class}: the first cut draws other triangles");
        }
    }

    #[test]
    fn a_shore_plant_sways_and_fades_by_the_band_the_cull_reads() {
        use crate::planet_veg::gpu::bands::SHORE_BANDS;
        use crate::planet_veg::shore::{DRIFTWOOD, FIRST_CLASS, PALM};
        let origin = FloatingOrigin::default();
        for class in [PALM + 2, DRIFTWOOD] {
            let band = SHORE_BANDS[class as usize];
            let mut view = view(None);
            let body = view.bodies.get_mut(&BodyKey(5)).unwrap();
            body.planted = Some(Planted { kind: VegKind::Rock, class: FIRST_CLASS + class, ..planted() });
            let drawn = view.compose(&origin, at(10.0));
            assert!(drawn.items.iter().all(|item| item.look == Look::Shore(class)));
            let real = |vec4: usize| f32::from_le_bytes(drawn.pieces[vec4 * 16 + 12..vec4 * 16 + 16].try_into().unwrap());
            assert_eq!([real(9), real(21), real(22)], [band.stiffness, band.far_end_m, band.far_end_m * FAR_FADE_SHARE]);
        }
        assert_eq!([shore_tier(41.0, 42.0, 0), shore_tier(41.0, 42.0, 1), shore_tier(43.0, 42.0, 0), shore_tier(38.0, 42.0, 1)], [0, 1, 1, 0]);
    }

    #[test]
    fn a_felled_shore_plant_hides_its_shade_once_and_gives_it_back() {
        let mut view = view(None);
        let body = view.bodies.get_mut(&BodyKey(5)).unwrap();
        let shade = Seat { index: 9, ..body.seat };
        body.shade = Some(shade);
        assert_eq!(body.shade_change(), None, "a standing plant keeps its shade");
        body.shade_hidden = true;
        assert_eq!(body.shade_change(), Some((shade, false)));
        assert_eq!(body.shade_change(), None);
    }

    #[test]
    fn a_tier_is_held_across_its_edge() {
        assert_eq!([tier_at(5.0, 0), tier_at(20.0, 0), tier_at(60.0, 0)], [0, 1, 2]);
        assert_eq!([tier_at(14.5, 0), tier_at(14.5, 1), tier_at(33.0, 2), tier_at(33.0, 1)], [0, 1, 2, 1]);
    }
}
