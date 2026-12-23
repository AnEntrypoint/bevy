use super::context::{ChunkFrame, PlacementContext};
use super::gpu::buffers::{EncodedRecords, GpuRecord, GrassRecord, RecordEncoder, RockRecord, TreeRecord, VegGpuConfig, VegKind, tint_rgb8};
use super::gpu::draw::{FrozenAnimation, VegCamera, VegEnvironment};
use super::gpu::store::{ChunkRef, VegStore};
use super::grass::{GrassBlade, grass_rank, place_grass_chunk_with};
use super::grass_render::GrassLook;
use super::rock::{RockInstance, place_rock_chunk_sliced};
use super::shore::{SHORE_KEY, fits, is_shore, place_shore_chunk_sliced, plain_key};
use super::tree::{self, TreeInstance, place_tree_chunk_sliced};
use crate::height::placement::PlacementLattice;
use crate::height::planet_frame::anchor_basis;
use crate::height::{HashVersion, Planet, Plot};
use crate::planet_lod::origin::{FloatingOrigin, StreamHold};
use crate::planet_lod::yield_slice::{background, sliced};
use crate::planet_water::world_clock::{WorldClockNow, WorldClockPlugin};
use bevy::math::{DMat3, DVec2, DVec3};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use jayzee_world::wind;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

const CHUNK_M: f64 = 32.0;
const RING_MARGIN_M: f64 = 40.0;
const DROP_MARGIN_M: f64 = 64.0;
const ROCK_RENDER_DISTANCE_M: f64 = 320.0;
const GRASS_RENDER_DISTANCE_M: f64 = 88.0;
const GRASS_DROP_MARGIN_M: f64 = 16.0;
const TASKS_PER_THREAD: usize = 4;
const MAX_VEG_TASKS_IN_FLIGHT: usize = 48;
pub const SPAWNS_PER_FRAME: usize = 16;
pub const DROPS_PER_FRAME: usize = 128;
pub const FINISHES_PER_FRAME: usize = 16;
pub const STREAM_SLICE: Duration = Duration::from_micros(1500);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub load_m: f64,
    pub drop_m: f64,
}

const fn reference_ring(render_distance_m: f64) -> Ring {
    let load_m = render_distance_m + RING_MARGIN_M;
    Ring { load_m, drop_m: load_m + DROP_MARGIN_M }
}

pub const RINGS: [Ring; 3] = [
    reference_ring(tree::RENDER_DISTANCE_M),
    reference_ring(ROCK_RENDER_DISTANCE_M),
    Ring { load_m: GRASS_RENDER_DISTANCE_M, drop_m: GRASS_RENDER_DISTANCE_M + GRASS_DROP_MARGIN_M },
];

#[derive(Clone)]
pub struct VegSource {
    pub planet: Arc<Planet>,
    pub seed: u32,
    pub radius: f64,
    pub hash: HashVersion,
    pub mask: Option<VegMask>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VegMask {
    pub plot: Plot,
    pub margin_m: f64,
}

impl VegMask {
    pub fn covers(&self, direction: DVec3, planet_radius: f64) -> bool {
        self.plot.outside_m(direction.to_array(), planet_radius) <= self.margin_m
    }

    fn covers_record(&self, frame: &ChunkFrame, local: [f32; 3]) -> bool {
        let [east, up, north] = local.map(f64::from);
        let at = DVec3::from(frame.basis.east) * east + DVec3::from(frame.basis.up) * (up + frame.surface_base()) + DVec3::from(frame.basis.north) * north;
        self.covers(at, frame.radius)
    }
}

pub struct PlacedChunk {
    anchor: DVec3,
    rotation: Quat,
    records: EncodedRecords,
}

fn tree_record(tree: &TreeInstance) -> TreeRecord {
    TreeRecord {
        local_position: tree.pos,
        scale: tree.scale,
        tilt: tree.tilt_quat,
        yaw: tree.yaw,
        wind_phase: tree.wind_phase,
        tint_rgb8: tint_rgb8(tree.tint),
        trunk_id: tree.trunk_id,
        species: tree.species,
        shape: tree.shape,
    }
}

fn rock_record(rock: &RockInstance) -> RockRecord {
    let rotation = Quat::from_array(rock.tilt_quat) * Quat::from_rotation_y(rock.yaw);
    RockRecord { local_position: rock.pos, scale: rock.scale, rotation: rotation.to_array(), squash: rock.squash, variant: rock.variant, kind: u32::from(rock.rock_type) }
}

fn grass_record(blade: &GrassBlade) -> GrassRecord {
    let rotation = Quat::from_rotation_arc(Vec3::Y, Vec3::from(blade.normal)) * Quat::from_rotation_y(blade.yaw);
    GrassRecord {
        local_position: blade.pos,
        scale: blade.scale,
        rotation: rotation.to_array(),
        ground_rgb: blade.ground,
        tint: blade.tint,
        rank: grass_rank(blade.q) as f32,
        wind_phase: blade.wind_phase,
        shadow: blade.shadow,
    }
}

fn encode<I, R: GpuRecord>(instances: Vec<I>, record: fn(&I) -> R, kept: impl Fn(&R) -> bool) -> EncodedRecords {
    let mut encoder = RecordEncoder::with_capacity(instances.len());
    instances.iter().map(record).filter(|record| kept(record)).for_each(|record| encoder.push(&record));
    encoder.finish()
}

pub fn encode_placed(chunk: &PlacedChunk) -> Vec<u8> {
    let records = &chunk.records;
    let mut bytes = Vec::with_capacity(64 + records.bytes.len() + records.classes.len() * 8 + records.extents.len() * 28);
    for value in chunk.anchor.to_array() {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in chunk.rotation.to_array() {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.push(records.kind.index() as u8);
    bytes.extend_from_slice(&(records.bytes.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&records.bytes);
    bytes.extend_from_slice(&(records.classes.len() as u32).to_le_bytes());
    for (class, count) in &records.classes {
        bytes.extend_from_slice(&class.to_le_bytes());
        bytes.extend_from_slice(&count.to_le_bytes());
    }
    bytes.extend_from_slice(&(records.extents.len() as u32).to_le_bytes());
    for (class, extent) in &records.extents {
        bytes.extend_from_slice(&class.to_le_bytes());
        for value in [extent.centre.x, extent.centre.y, extent.centre.z, extent.radius, extent.max_scale, extent.max_width_key] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

pub fn decode_placed(bytes: &[u8]) -> Option<PlacedChunk> {
    let mut at = 0usize;
    let mut take = |count: usize| -> Option<&[u8]> {
        let slice = bytes.get(at..at + count)?;
        at += count;
        Some(slice)
    };
    let mut f64s = [0.0f64; 3];
    for value in &mut f64s {
        *value = f64::from_le_bytes(take(8)?.try_into().ok()?);
    }
    let mut f32s = [0.0f32; 4];
    for value in &mut f32s {
        *value = f32::from_le_bytes(take(4)?.try_into().ok()?);
    }
    let kind = *VegKind::ALL.get(usize::from(take(1)?[0]))?;
    let u32_of = |slice: &[u8]| u32::from_le_bytes(slice.try_into().expect("four bytes"));
    let record_len = u32_of(take(4)?) as usize;
    let record_bytes = take(record_len)?.to_vec();
    let class_count = u32_of(take(4)?) as usize;
    let mut classes = Vec::with_capacity(class_count);
    for _ in 0..class_count {
        let class = u32_of(take(4)?);
        classes.push((class, u32_of(take(4)?)));
    }
    let extent_count = u32_of(take(4)?) as usize;
    let mut extents = Vec::with_capacity(extent_count);
    for _ in 0..extent_count {
        let class = u32_of(take(4)?);
        let mut values = [0.0f32; 6];
        for value in &mut values {
            *value = f32::from_le_bytes(take(4)?.try_into().ok()?);
        }
        extents.push((class, super::gpu::buffers::LocalExtent { centre: Vec3::new(values[0], values[1], values[2]), radius: values[3], max_scale: values[4], max_width_key: values[5] }));
    }
    (at == bytes.len()).then(|| PlacedChunk { anchor: DVec3::from_array(f64s), rotation: Quat::from_array(f32s), records: EncodedRecords { kind, bytes: record_bytes, classes, extents } })
}

pub async fn place_chunk(source: &VegSource, kind: VegKind, key: u64) -> PlacedChunk {
    let ctx = PlacementContext::new(&source.planet, source.seed, source.radius, source.hash);
    let lattice = ctx.lattice(CHUNK_M, tree::GRID);
    let shore = kind == VegKind::Rock && is_shore(key) && fits(&lattice);
    let frame = ctx.chunk_frame(&lattice, if shore { plain_key(key) } else { key });
    let kept = |local: [f32; 3]| source.mask.is_none_or(|mask| !mask.covers_record(&frame, local));
    let records = match kind {
        VegKind::Tree => encode(place_tree_chunk_sliced(&ctx, key).await, tree_record, |record| kept(record.local_position)),
        VegKind::Rock if shore => encode(place_shore_chunk_sliced(&ctx, key).await, |record| *record, |record| kept(record.local_position)),
        VegKind::Rock => encode(place_rock_chunk_sliced(&ctx, key).await, rock_record, |record| kept(record.local_position)),
        VegKind::Grass => {
            let mut encoder = RecordEncoder::with_capacity(0);
            place_grass_chunk_with(&ctx, key, |blade| {
                if kept(blade.pos) {
                    encoder.push(&grass_record(blade));
                }
            })
            .await;
            encoder.finish()
        }
    };
    let axes = [frame.basis.east, frame.basis.up, frame.basis.north].map(DVec3::from);
    let rotation = Quat::from_mat3(&DMat3::from_cols(axes[0], axes[1], axes[2]).as_mat3());
    PlacedChunk { anchor: axes[1] * frame.surface_base(), rotation, records }
}

fn chord_sq_within(radius_m: f64, planet_radius: f64) -> f64 {
    4.0 * (radius_m / planet_radius / 2.0).sin().powi(2)
}

#[derive(Resource)]
pub struct StreamBudget {
    pub scale: usize,
}

impl Default for StreamBudget {
    fn default() -> Self {
        Self { scale: 1 }
    }
}

const STILL_FRAMES: u32 = 30;
const STILL_SCALE: usize = 8;

pub fn update_stream_budget(camera: Query<&Transform, With<VegCamera>>, mut budget: ResMut<StreamBudget>, mut last: Local<Option<(Vec3, Quat, u32)>>) {
    let Ok(transform) = camera.single() else { return };
    let still = match *last {
        Some((translation, rotation, frames)) if translation == transform.translation && rotation == transform.rotation => frames.saturating_add(1),
        _ => 0,
    };
    *last = Some((transform.translation, transform.rotation, still));
    budget.scale = if still >= STILL_FRAMES { STILL_SCALE } else { 1 };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamWork {
    pub spawned: usize,
    pub dropped: usize,
    pub finished: usize,
}

impl StreamWork {
    pub const fn caps(scale: usize) -> Self {
        Self { spawned: SPAWNS_PER_FRAME * scale, dropped: DROPS_PER_FRAME, finished: FINISHES_PER_FRAME * scale }
    }

    pub const fn within(&self, caps: &StreamWork) -> bool {
        self.spawned <= caps.spawned && self.dropped <= caps.dropped && self.finished <= caps.finished
    }
}

struct WorkSlice {
    start: Instant,
    length: Duration,
    frame: Option<Instant>,
    caps: StreamWork,
}

impl WorkSlice {
    fn open(scale: usize, length: Duration) -> Self {
        Self { start: Instant::now(), length, frame: crate::frame_clock::budget_start(), caps: StreamWork::caps(scale) }
    }

    fn allows(&self, done: usize, cap: usize) -> bool {
        done < cap && (done == 0 || (self.start.elapsed() < self.length && crate::frame_clock::within_budget(self.frame)))
    }
}

struct RingPlan {
    ring: Vec<u64>,
    dropped: Vec<u64>,
}

fn plan_shore(lattice: &PlacementLattice, dir: [f64; 3], streamed: Vec<u64>) -> RingPlan {
    let plan = plan_ring(lattice, dir, RINGS[VegKind::Rock.index()], streamed.into_iter().map(plain_key));
    let shore = |keys: Vec<u64>| keys.into_iter().map(|key| key | SHORE_KEY).collect();
    RingPlan { ring: shore(plan.ring), dropped: shore(plan.dropped) }
}

fn plan_ring(lattice: &PlacementLattice, dir: [f64; 3], ring: Ring, streamed: impl Iterator<Item = u64>) -> RingPlan {
    let drop_chord_sq = chord_sq_within(ring.drop_m, lattice.radius);
    let beyond = |key: &u64| {
        let centre = lattice.chunk_centre_dir(*key as f64);
        (0..3).map(|axis| (centre[axis] - dir[axis]).powi(2)).sum::<f64>() > drop_chord_sq
    };
    RingPlan { ring: lattice.ring_around_dir(dir, ring.load_m).into_iter().map(|key| key as u64).collect(), dropped: streamed.filter(beyond).collect() }
}

fn plan_rings(lattice: &PlacementLattice, dir: [f64; 3], streamed: [Vec<u64>; 3]) -> [RingPlan; 3] {
    let mut streamed = streamed.into_iter();
    RINGS.map(|ring| plan_ring(lattice, dir, ring, streamed.next().into_iter().flatten()))
}

fn no_rings() -> [RingPlan; 3] {
    std::array::from_fn(|_| RingPlan { ring: Vec::new(), dropped: Vec::new() })
}

struct KindStream {
    kind: VegKind,
    ring: Vec<u64>,
    cursor: usize,
    loaded: HashMap<u64, Option<ChunkRef>>,
    building: HashMap<u64, Task<PlacedChunk>>,
    dropping: Vec<u64>,
    hidden: HashMap<u64, BTreeSet<u32>>,
    refused: usize,
}

impl KindStream {
    fn new(kind: VegKind) -> Self {
        Self { kind, ring: Vec::new(), cursor: 0, loaded: HashMap::new(), building: HashMap::new(), dropping: Vec::new(), hidden: HashMap::new(), refused: 0 }
    }

    fn is_streamed(&self, key: u64) -> bool {
        self.loaded.contains_key(&key) || self.building.contains_key(&key)
    }

    fn streamed_keys(&self) -> Vec<u64> {
        self.loaded.keys().chain(self.building.keys()).copied().collect()
    }

    fn replan(&mut self, plan: RingPlan) {
        self.ring = plan.ring;
        self.cursor = 0;
        self.dropping = plan.dropped;
    }

    fn drop_some(&mut self, work: &mut StreamWork, store: &mut VegStore, slice: &WorkSlice) {
        while slice.allows(work.dropped, slice.caps.dropped) {
            let Some(key) = self.dropping.pop() else { return };
            let building = self.building.remove(&key).is_some();
            let loaded = self.loaded.remove(&key);
            if let Some(Some(chunk)) = loaded {
                store.remove_chunk(chunk);
            }
            work.dropped += usize::from(building || loaded.is_some());
        }
    }

    fn finish(&mut self, work: &mut StreamWork, store: &mut VegStore, centre: DVec3, eye: DVec3, slice: &WorkSlice) {
        let mut ready = Vec::new();
        for (key, task) in self.building.iter_mut() {
            if !slice.allows(work.finished + ready.len(), slice.caps.finished) {
                break;
            }
            if let Some(placed) = check_ready(task) {
                ready.push((*key, placed));
            }
        }
        for (key, placed) in ready {
            self.building.remove(&key);
            work.finished += 1;
            let chunk = (placed.records.len() > 0).then(|| {
                let anchor = centre + placed.anchor;
                let chunk = store.add_chunk(self.kind, anchor, placed.rotation)?;
                match store.upload(chunk, (anchor - centre - eye).length() as f32, placed.records) {
                    Ok(()) => Some(chunk),
                    Err(_) => {
                        store.remove_chunk(chunk);
                        None
                    }
                }
            });
            self.refused += usize::from(matches!(chunk, Some(None)));
            let chunk = chunk.flatten();
            if let (Some(chunk), Some(hidden)) = (chunk, self.hidden.get(&key)) {
                hidden.iter().for_each(|index| {
                    store.set_hidden(chunk, *index, true);
                });
            }
            self.loaded.insert(key, chunk);
        }
    }
}

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VegStreamStats {
    pub resident_chunks: [usize; 3],
    pub queued_chunks: [usize; 3],
    pub refused_chunks: usize,
    pub tasks_in_flight: usize,
    pub ring_work: usize,
    pub work: StreamWork,
    pub caps: StreamWork,
}

struct WindChart {
    point: DVec3,
    east: DVec3,
    north: DVec3,
}

impl WindChart {
    fn look(&self, eye_world: DVec3, look: GrassLook) -> GrassLook {
        let offset = eye_world - self.point;
        GrassLook { wind_origin: DVec2::new(offset.dot(self.east), offset.dot(self.north)).as_vec2(), wind_axis_x: self.east.as_vec3(), wind_axis_z: self.north.as_vec3(), ..look }
    }
}

#[derive(Resource)]
pub struct VegStream {
    source: VegSource,
    centre: DVec3,
    lattice: PlacementLattice,
    wind: WindChart,
    focus: Option<f64>,
    planning: Option<Task<([RingPlan; 3], Option<RingPlan>)>>,
    kinds: [KindStream; 3],
    shore: Option<KindStream>,
    inland: bool,
    slice: Duration,
}

impl VegStream {
    fn new(plugin: &VegStreamPlugin) -> Self {
        let source = plugin.source.clone();
        let basis = anchor_basis(plugin.anchor_dir);
        let wind = WindChart { point: plugin.centre + DVec3::from(basis.up) * source.radius, east: DVec3::from(basis.east), north: DVec3::from(basis.north) };
        let lattice = PlacementLattice::new(source.radius, CHUNK_M, tree::GRID).expect("a placement lattice over a finite planet radius always builds");
        Self { source, centre: plugin.centre, lattice, wind, focus: None, planning: None, kinds: VegKind::ALL.map(KindStream::new), shore: None, inland: true, slice: STREAM_SLICE }
    }

    fn with_shore(self) -> Self {
        Self { shore: Some(KindStream::new(VegKind::Rock)), ..self }
    }

    fn streams(&self) -> impl Iterator<Item = &KindStream> {
        self.kinds.iter().chain(&self.shore)
    }

    fn streams_of(&self, kind: VegKind) -> impl Iterator<Item = &KindStream> {
        self.streams().filter(move |stream| stream.kind == kind)
    }

    pub fn centre(&self) -> DVec3 {
        self.centre
    }

    pub fn source(&self) -> &VegSource {
        &self.source
    }

    pub fn set_hidden(&mut self, store: &mut VegStore, kind: VegKind, key: u64, index: u32, hidden: bool) {
        let shore = self.shore.as_mut().filter(|_| kind == VegKind::Rock && is_shore(key));
        let stream = shore.unwrap_or(&mut self.kinds[kind.index()]);
        let records = stream.hidden.entry(key).or_default();
        let changed = if hidden { records.insert(index) } else { records.remove(&index) };
        if records.is_empty() {
            stream.hidden.remove(&key);
        }
        if let (true, Some(Some(chunk))) = (changed, stream.loaded.get(&key)) {
            store.set_hidden(*chunk, index, hidden);
        }
    }

    fn advance(&mut self, eye: DVec3, store: &mut VegStore, scale: usize) -> (StreamWork, StreamWork) {
        let dir = eye.normalize().to_array();
        let focus = self.lattice.chunk_key_of_dir(dir);
        if self.planning.is_none() && self.focus != Some(focus) {
            self.focus = Some(focus);
            let (lattice, streamed) = (self.lattice.clone(), self.kinds.each_ref().map(KindStream::streamed_keys));
            let shore = self.shore.as_ref().map(KindStream::streamed_keys);
            let inland = self.inland;
            self.planning = Some(AsyncComputeTaskPool::get().spawn(background(sliced(async move { (if inland { plan_rings(&lattice, dir, streamed) } else { no_rings() }, shore.map(|streamed| plan_shore(&lattice, dir, streamed))) }))));
        }
        if let Some((plans, shore_plan)) = self.planning.as_mut().and_then(check_ready) {
            self.planning = None;
            self.kinds.iter_mut().zip(plans).for_each(|(kind, plan)| kind.replan(plan));
            self.shore.iter_mut().zip(shore_plan).for_each(|(shore, plan)| shore.replan(plan));
        }
        let slice = WorkSlice::open(scale, self.slice);
        let mut work = StreamWork::default();
        self.drop_due(&mut work, store, &slice);
        let centre = self.centre;
        for kind in self.kinds.iter_mut().chain(&mut self.shore) {
            kind.finish(&mut work, store, centre, eye, &slice);
        }
        if self.planning.is_none() {
            self.spawn(&mut work, &slice, scale);
        }
        (work, slice.caps)
    }

    fn drop_due(&mut self, work: &mut StreamWork, store: &mut VegStore, slice: &WorkSlice) {
        for kind in self.kinds.iter_mut().chain(&mut self.shore) {
            kind.drop_some(work, store, slice);
        }
    }

    fn task_room(&self, scale: usize) -> usize {
        (AsyncComputeTaskPool::get().thread_num() * TASKS_PER_THREAD * scale).min(MAX_VEG_TASKS_IN_FLIGHT)
    }

    fn spawn(&mut self, work: &mut StreamWork, slice: &WorkSlice, scale: usize) {
        let pool = AsyncComputeTaskPool::get();
        let mut room = self.task_room(scale).saturating_sub(self.streams().map(|kind| kind.building.len()).sum());
        let [trees, rocks, grass] = &mut self.kinds;
        for stream in [Some(grass), Some(rocks), self.shore.as_mut(), Some(trees)].into_iter().flatten() {
            let kind = stream.kind;
            while room > 0 && slice.allows(work.spawned, slice.caps.spawned) && stream.cursor < stream.ring.len() {
                let key = stream.ring[stream.cursor];
                stream.cursor += 1;
                if stream.is_streamed(key) {
                    continue;
                }
                let source = self.source.clone();
                #[cfg(target_arch = "wasm32")]
                let task = if crate::planet_lod::offload::available() {
                    pool.spawn(async move {
                        match crate::planet_lod::offload::place_chunk(kind, key).await {
                            Some(chunk) => chunk,
                            None => background(sliced(place_chunk(&source, kind, key))).await,
                        }
                    })
                } else {
                    pool.spawn(background(sliced(async move { place_chunk(&source, kind, key).await })))
                };
                #[cfg(not(target_arch = "wasm32"))]
                let task = pool.spawn(background(sliced(async move { place_chunk(&source, kind, key).await })));
                stream.building.insert(key, task);
                room -= 1;
                work.spawned += 1;
            }
        }
    }

    fn stats(&self, (work, caps): (StreamWork, StreamWork)) -> VegStreamStats {
        VegStreamStats {
            resident_chunks: VegKind::ALL.map(|kind| self.streams_of(kind).map(|stream| stream.loaded.values().filter(|chunk| chunk.is_some()).count()).sum()),
            queued_chunks: VegKind::ALL.map(|kind| self.streams_of(kind).map(|stream| stream.ring.len() - stream.cursor).sum()),
            refused_chunks: self.streams().map(|kind| kind.refused).sum(),
            tasks_in_flight: self.streams().map(|kind| kind.building.len()).sum::<usize>() + usize::from(self.planning.is_some()),
            ring_work: work.spawned + work.dropped,
            work,
            caps,
        }
    }
}

fn stream_vegetation(
    mut stream: ResMut<VegStream>,
    mut store: ResMut<VegStore>,
    mut stats: ResMut<VegStreamStats>,
    mut look: Option<ResMut<GrassLook>>,
    origin: Res<FloatingOrigin>,
    budget: Res<StreamBudget>,
    camera: Query<&Transform, With<VegCamera>>,
) {
    crate::frame_clock::timed(8, || {
    let Ok(camera) = camera.single() else { return };
    let eye_world = origin.to_world(camera.translation);
    if let Some(look) = look.as_mut() {
        let anchored = stream.wind.look(eye_world, **look);
        look.set_if_neq(anchored);
    }
    let eye = eye_world - stream.centre;
    let done = stream.advance(eye, &mut store, budget.scale);
    stats.set_if_neq(stream.stats(done));
});
}

const WIND_STRENGTH_RANGE: [f64; 2] = [0.25, 1.5];

pub fn wind_strength(now: &WorldClockNow, eye: DVec3) -> f64 {
    let blown = wind::over(now.clock, now.fraction, now.front, eye.normalize_or(DVec3::Y).to_array());
    (DVec3::from_array(blown).length() / wind::MEAN_MPS).clamp(WIND_STRENGTH_RANGE[0], WIND_STRENGTH_RANGE[1])
}

fn follow_world_wind(
    now: Res<WorldClockNow>,
    frozen: Option<Res<FrozenAnimation>>,
    stream: Res<VegStream>,
    origin: Res<FloatingOrigin>,
    camera: Query<&Transform, With<VegCamera>>,
    mut environment: ResMut<VegEnvironment>,
) {
    let seconds = now.seconds();
    let whole_s = seconds.floor();
    let strength = match camera.single() {
        Ok(camera) if frozen.is_none() => wind_strength(&now, origin.to_world(camera.translation) - stream.centre),
        _ => 1.0,
    };
    let blown = VegEnvironment { whole_s, time_s: (seconds - whole_s) as f32, wind_strength: strength as f32, ..*environment };
    environment.set_if_neq(blown);
}

pub struct VegStreamPlugin {
    pub source: VegSource,
    pub centre: DVec3,
    pub anchor_dir: [f64; 3],
}

impl Plugin for VegStreamPlugin {
    fn build(&self, app: &mut App) {
        WorldClockPlugin::ensure(app);
        app.add_systems(PostUpdate, follow_world_wind.after(crate::globe::light_vegetation).run_if(resource_exists::<VegEnvironment>));
        let (living, inland) = app.world().get_resource::<VegGpuConfig>().map_or((false, true), |config| (config.living, config.inland));
        let stream = VegStream { inland, ..VegStream::new(self) };
        app.insert_resource(if living && fits(&stream.lattice) { stream.with_shore() } else { stream }).init_resource::<FloatingOrigin>().init_resource::<VegStreamStats>().init_resource::<StreamBudget>().add_systems(Update, (update_stream_budget, stream_vegetation.after(update_stream_budget).run_if(not(resource_exists::<StreamHold>))));
    }
}

#[cfg(test)]
mod tests;
