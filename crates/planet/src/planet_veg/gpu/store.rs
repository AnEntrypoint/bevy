use super::buffers::{ChunkRecord, EncodedRecords, LocalExtent, Packer, VegGpuConfig, VegKind};
use crate::planet_lod::origin::FloatingOrigin;
use bevy::math::{DVec3, Quat};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ops::Range;
use std::sync::Arc;

pub const CHUNK_RECORD_BYTES: usize = 32;
pub const RANGE_RECORD_BYTES: usize = 32;
const FREE_SLOT_GENERATION: u32 = u32::MAX;
const GENERATION_MASK: u32 = 0xFFFF;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChunkRef {
    pub kind: VegKind,
    pub slot: u16,
    pub generation: u16,
}

impl ChunkRef {
    pub fn packed(self) -> u32 {
        u32::from(self.slot) | u32::from(self.generation) << 16
    }
}

pub struct ChunkTable {
    kind: VegKind,
    anchors: Vec<DVec3>,
    rotations: Vec<Quat>,
    live: Vec<bool>,
    published: Vec<bool>,
    generations: Vec<u16>,
    free: VecDeque<u16>,
    dirty: Vec<u16>,
    marked: Vec<bool>,
}

fn next_generation(generation: u16) -> u16 {
    match (u32::from(generation) + 1) & GENERATION_MASK {
        0 => 1,
        next => next as u16,
    }
}

impl ChunkTable {
    pub fn new(kind: VegKind, slots: usize) -> Self {
        Self {
            kind,
            anchors: vec![DVec3::ZERO; slots],
            rotations: vec![Quat::IDENTITY; slots],
            live: vec![false; slots],
            published: vec![false; slots],
            generations: vec![1; slots],
            free: (0..slots as u16).collect(),
            dirty: Vec::new(),
            marked: vec![false; slots],
        }
    }

    pub fn slots(&self) -> usize {
        self.live.len()
    }

    pub fn table_bytes(&self) -> usize {
        self.slots() * CHUNK_RECORD_BYTES
    }

    fn mark(&mut self, slot: u16) {
        if !std::mem::replace(&mut self.marked[usize::from(slot)], true) {
            self.dirty.push(slot);
        }
    }

    pub fn load(&mut self, anchor: DVec3, rotation: Quat) -> Option<ChunkRef> {
        let slot = self.free.pop_front()?;
        let at = usize::from(slot);
        (self.anchors[at], self.rotations[at], self.live[at], self.published[at]) = (anchor, rotation, true, false);
        self.mark(slot);
        Some(ChunkRef { kind: self.kind, slot, generation: self.generations[at] })
    }

    pub fn is_live(&self, chunk: ChunkRef) -> bool {
        let at = usize::from(chunk.slot);
        chunk.kind == self.kind && self.live.get(at).copied().unwrap_or(false) && self.generations[at] == chunk.generation
    }

    pub fn unload(&mut self, chunk: ChunkRef) -> bool {
        if !self.is_live(chunk) {
            return false;
        }
        let at = usize::from(chunk.slot);
        (self.live[at], self.published[at]) = (false, false);
        self.generations[at] = next_generation(self.generations[at]);
        self.free.push_back(chunk.slot);
        self.mark(chunk.slot);
        true
    }

    #[cfg(test)]
    pub fn generation(&self, slot: u16) -> u16 {
        self.generations[usize::from(slot)]
    }

    pub fn publish_chunk(&mut self, chunk: ChunkRef) {
        if self.is_live(chunk) {
            self.published[usize::from(chunk.slot)] = true;
            self.mark(chunk.slot);
        }
    }

    pub fn record(&self, slot: usize, origin: &FloatingOrigin) -> ChunkRecord {
        match (self.live[slot], self.published[slot]) {
            (true, true) => ChunkRecord { origin: origin.to_local(self.anchors[slot]), generation: u32::from(self.generations[slot]), rotation: self.rotations[slot] },
            (true, false) => ChunkRecord { origin: origin.to_local(self.anchors[slot]), generation: FREE_SLOT_GENERATION, rotation: self.rotations[slot] },
            _ => ChunkRecord { origin: Vec3::ZERO, generation: FREE_SLOT_GENERATION, rotation: Quat::IDENTITY },
        }
    }

    pub fn is_published(&self, slot: usize) -> bool {
        self.live[slot] && self.published[slot]
    }

    pub fn placement(&self, slot: usize, origin: &FloatingOrigin) -> Option<(Vec3, Quat)> {
        self.live[slot].then(|| (origin.to_local(self.anchors[slot]), self.rotations[slot]))
    }

    #[cfg(test)]
    pub fn records(&self, origin: &FloatingOrigin) -> Vec<ChunkRecord> {
        (0..self.slots()).map(|slot| self.record(slot, origin)).collect()
    }

    pub fn encode(&self, origin: &FloatingOrigin) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.table_bytes());
        (0..self.slots()).for_each(|slot| self.record(slot, origin).write(&mut bytes));
        bytes
    }

    fn take_dirty(&mut self) -> Vec<u16> {
        let mut dirty = std::mem::take(&mut self.dirty);
        dirty.iter().for_each(|slot| self.marked[usize::from(*slot)] = false);
        dirty.sort_unstable();
        dirty
    }
}

fn runs(slots: &[u16]) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for slot in slots.iter().map(|slot| usize::from(*slot)) {
        match runs.last_mut() {
            Some(run) if run.end == slot => run.end += 1,
            _ => runs.push(slot..slot + 1),
        }
    }
    runs
}

fn slot_writes(slots: &[u16], record_bytes: usize, write: impl Fn(usize, &mut Vec<u8>)) -> Vec<UploadWrite> {
    let mut bytes = Vec::with_capacity(slots.len() * record_bytes);
    let mut spans = Vec::new();
    for run in runs(slots) {
        let start = bytes.len();
        run.clone().for_each(|slot| write(slot, &mut bytes));
        spans.push(((run.start * record_bytes) as u64, start..bytes.len()));
    }
    let data = Arc::new(bytes);
    spans.into_iter().map(|(byte_offset, range)| UploadWrite { byte_offset, data: data.clone(), range }).collect()
}

#[derive(Debug)]
pub struct RangeAllocator {
    capacity: u32,
    free: BTreeMap<u32, u32>,
}

impl RangeAllocator {
    pub fn new(capacity: u32) -> Self {
        Self { capacity, free: BTreeMap::from([(0, capacity)]) }
    }

    pub fn alloc(&mut self, len: u32) -> Option<u32> {
        let (&start, &available) = self.free.iter().find(|(_, available)| **available >= len)?;
        self.free.remove(&start);
        if available > len {
            self.free.insert(start + len, available - len);
        }
        Some(start)
    }

    pub fn release(&mut self, start: u32, len: u32) {
        let mut start = start;
        let mut len = len;
        if let Some((&before, &before_len)) = self.free.range(..start).next_back()
            && before + before_len == start
        {
            self.free.remove(&before);
            start = before;
            len += before_len;
        }
        if let Some(after_len) = self.free.remove(&(start + len)) {
            len += after_len;
        }
        self.free.insert(start, len);
    }

    pub fn used_end(&self) -> u32 {
        match self.free.iter().next_back() {
            Some((&start, &len)) if start + len == self.capacity => start,
            _ => self.capacity,
        }
    }

    #[cfg(test)]
    pub fn free_total(&self) -> u32 {
        self.free.values().sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadWrite {
    pub byte_offset: u64,
    pub data: Arc<Vec<u8>>,
    pub range: Range<usize>,
}

impl UploadWrite {
    pub fn whole(byte_offset: u64, bytes: Vec<u8>) -> Self {
        let range = 0..bytes.len();
        Self { byte_offset, data: Arc::new(bytes), range }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data[self.range.clone()]
    }
}

struct PendingUpload {
    chunk: ChunkRef,
    first_record: u32,
    bytes: Arc<Vec<u8>>,
    sent: usize,
}

pub struct UploadQueue {
    kind: VegKind,
    budget_bytes: usize,
    pending: BTreeMap<(u32, u64), PendingUpload>,
    index: HashMap<ChunkRef, (u32, u64)>,
    next_sequence: u64,
    completed: Vec<ChunkRef>,
}

impl UploadQueue {
    pub fn new(kind: VegKind, budget_bytes: usize) -> Self {
        Self { kind, budget_bytes, pending: BTreeMap::new(), index: HashMap::new(), next_sequence: 0, completed: Vec::new() }
    }

    pub fn push(&mut self, chunk: ChunkRef, distance_m: f32, first_record: u32, mut bytes: Vec<u8>) {
        let (record_bytes, chunk_word) = (self.kind.record_bytes(), self.kind.chunk_word_offset());
        let packed = chunk.packed().to_le_bytes();
        bytes.chunks_exact_mut(record_bytes).for_each(|record| record[chunk_word..chunk_word + 4].copy_from_slice(&packed));
        let key = (distance_m.max(0.0).to_bits(), self.next_sequence);
        self.next_sequence += 1;
        self.index.insert(chunk, key);
        self.pending.insert(key, PendingUpload { chunk, first_record, bytes: Arc::new(bytes), sent: 0 });
    }

    pub fn take_completed(&mut self) -> Vec<ChunkRef> {
        std::mem::take(&mut self.completed)
    }

    pub fn drop_chunk(&mut self, chunk: ChunkRef) {
        if let Some(key) = self.index.remove(&chunk) {
            self.pending.remove(&key);
        }
    }

    #[cfg(test)]
    pub fn pending_bytes(&self) -> usize {
        self.pending.values().map(|upload| upload.bytes.len() - upload.sent).sum()
    }

    pub fn drain(&mut self) -> Vec<UploadWrite> {
        let record_bytes = self.kind.record_bytes();
        let mut remaining = self.budget_bytes / record_bytes * record_bytes;
        let mut writes = Vec::new();
        while remaining > 0 {
            let Some(mut entry) = self.pending.first_entry() else { break };
            let upload = entry.get_mut();
            let take = remaining.min(upload.bytes.len() - upload.sent);
            writes.push(UploadWrite { byte_offset: (upload.first_record as usize * record_bytes + upload.sent) as u64, data: upload.bytes.clone(), range: upload.sent..upload.sent + take });
            upload.sent += take;
            remaining -= take;
            if upload.sent == upload.bytes.len() {
                let chunk = upload.chunk;
                entry.remove();
                self.index.remove(&chunk);
                self.completed.push(chunk);
            }
        }
        writes
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum UploadError {
    StaleChunk,
    AlreadyUploaded,
    NoRoom,
}

pub fn rotate_like_gpu(rotation: Quat, v: Vec3) -> Vec3 {
    let axis = Vec3::new(rotation.x, rotation.y, rotation.z);
    let t = 2.0 * axis.cross(v);
    v + rotation.w * t + axis.cross(t)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VegExtent {
    pub class: u32,
    pub centre: Vec3,
    pub radius: f32,
    pub max_scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChunkReach {
    pub bound: VegExtent,
    pub classes: Vec<VegExtent>,
}

const BOUND_PAD: f32 = 1.0e-3;
const BOUND_PAD_PER_M: f32 = 1.0e-5;

impl ChunkReach {
    fn enclosing(classes: Vec<VegExtent>) -> Option<Self> {
        let first = classes.first()?;
        let (low, high) = classes.iter().fold((first.centre, first.centre), |(low, high), extent| (low.min(extent.centre - extent.radius), high.max(extent.centre + extent.radius)));
        let centre = (low + high) * 0.5;
        let radius = classes.iter().map(|extent| extent.centre.distance(centre) + extent.radius).fold(0.0, f32::max);
        let max_scale = classes.iter().map(|extent| extent.max_scale).fold(0.0, f32::max);
        let bound = VegExtent { class: u32::MAX, centre, radius: radius + BOUND_PAD + BOUND_PAD_PER_M * (radius + centre.length()), max_scale };
        Some(Self { bound, classes })
    }
}

pub const UNLISTED_CLASSES: u64 = u64::MAX;

#[derive(Clone, Copy, Debug)]
pub struct ReachRow {
    pub centre: Vec3,
    pub radius: f32,
    pub max_scale: f32,
    pub classes: u64,
}

impl ReachRow {
    const EMPTY: Self = Self { centre: Vec3::ZERO, radius: f32::NEG_INFINITY, max_scale: 0.0, classes: 0 };

    fn of(chunk: Option<&ChunkReach>) -> Self {
        chunk.map_or(Self::EMPTY, |chunk| Self {
            centre: chunk.bound.centre,
            radius: chunk.bound.radius,
            max_scale: chunk.bound.max_scale,
            classes: chunk.classes.iter().fold(0, |listed, extent| listed | 1u64.checked_shl(extent.class).unwrap_or(UNLISTED_CLASSES)),
        })
    }
}

#[derive(Clone, Debug)]
pub struct ReachTable {
    pub rows: Vec<ReachRow>,
    pub chunks: Vec<Option<Arc<ChunkReach>>>,
}

impl ReachTable {
    fn new(slots: usize) -> Self {
        Self { rows: vec![ReachRow::EMPTY; slots], chunks: vec![None; slots] }
    }

    fn set(&mut self, slot: usize, chunk: Option<Arc<ChunkReach>>) {
        self.rows[slot] = ReachRow::of(chunk.as_deref());
        self.chunks[slot] = chunk;
    }
}

pub type KindReach = Arc<ReachTable>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrderChunk {
    pub centre: Vec3,
    pub first: u32,
    pub count: u32,
    pub slot: u16,
}

struct KindStore {
    table: ChunkTable,
    allocator: RangeAllocator,
    queue: UploadQueue,
    ranges: Vec<(u32, u32)>,
    classes: Vec<Vec<(usize, u32)>>,
    local: Vec<Vec<(u32, LocalExtent)>>,
    bounds: Vec<Option<LocalExtent>>,
    reach: KindReach,
    reach_dirty: Vec<u16>,
    words: Vec<(ChunkRef, u32, bool)>,
    occupied: Vec<u32>,
    occupancy_dirty: bool,
    full_table: bool,
    order: Arc<Vec<OrderChunk>>,
}

impl KindStore {
    fn new(kind: VegKind, config: &VegGpuConfig) -> Self {
        let slots = config.chunk_slots[kind.index()] as usize;
        Self {
            table: ChunkTable::new(kind, slots),
            allocator: RangeAllocator::new(config.instance_capacity[kind.index()]),
            queue: UploadQueue::new(kind, kind.upload_budget_bytes()),
            ranges: vec![(0, 0); slots],
            classes: vec![Vec::new(); slots],
            local: vec![Vec::new(); slots],
            bounds: vec![None; slots],
            reach: Arc::new(ReachTable::new(slots)),
            reach_dirty: Vec::new(),
            words: Vec::new(),
            occupied: vec![0; config.class_count(kind)],
            occupancy_dirty: true,
            full_table: true,
            order: Arc::new(Vec::new()),
        }
    }

    fn order_chunks(&self, origin: &FloatingOrigin) -> Vec<OrderChunk> {
        (0..self.table.slots())
            .filter_map(|slot| {
                let (first, count) = self.ranges[slot];
                if count == 0 || !self.table.is_published(slot) {
                    return None;
                }
                let centre = self.reach.chunks[slot].as_ref().map(|reach| reach.bound.centre).or_else(|| self.table.placement(slot, origin).map(|(chunk_origin, _)| chunk_origin))?;
                Some(OrderChunk { centre, first, count, slot: slot as u16 })
            })
            .collect()
    }

    fn place(&self, slot: usize, origin: &FloatingOrigin) -> Option<Arc<ChunkReach>> {
        let (chunk_origin, rotation) = self.table.placement(slot, origin)?;
        let classes = self.local[slot]
            .iter()
            .map(|(class, extent)| VegExtent {
                class: *class,
                centre: chunk_origin + rotate_like_gpu(rotation, extent.centre),
                radius: extent.radius * rotation.length_squared().max(1.0),
                max_scale: extent.max_scale,
            })
            .collect();
        ChunkReach::enclosing(classes).map(Arc::new)
    }

    fn refresh_reach(&mut self, origin: &FloatingOrigin, all: bool) -> bool {
        let slots: Vec<u16> = if all { (0..self.table.slots() as u16).collect() } else { std::mem::take(&mut self.reach_dirty) };
        self.reach_dirty.clear();
        if slots.is_empty() {
            return false;
        }
        let placed: Vec<(usize, Option<Arc<ChunkReach>>)> = slots.iter().map(|slot| (usize::from(*slot), self.place(usize::from(*slot), origin))).collect();
        let reach = Arc::make_mut(&mut self.reach);
        placed.into_iter().for_each(|(slot, extent)| reach.set(slot, extent));
        true
    }

    fn word_writes(&mut self, writes: &mut Vec<UploadWrite>) {
        let kind = self.table.kind;
        for (chunk, index, hidden) in std::mem::take(&mut self.words) {
            let slot = usize::from(chunk.slot);
            if !self.table.is_live(chunk) {
                continue;
            }
            if !self.table.is_published(slot) {
                self.words.push((chunk, index, hidden));
                continue;
            }
            let at = (self.ranges[slot].0 + index) as usize * kind.record_bytes() + kind.chunk_word_offset();
            let word = if hidden { u32::from(chunk.slot) } else { chunk.packed() };
            writes.push(UploadWrite::whole(at as u64, word.to_le_bytes().to_vec()));
        }
    }

    fn range_record(&self, slot: usize, out: &mut Vec<u8>) {
        let (first, count) = self.ranges[slot];
        let bound = self.bounds[slot].unwrap_or(LocalExtent { centre: Vec3::ZERO, radius: 0.0, max_scale: 0.0, max_width_key: 0.0 });
        Packer(out).u32s(&[first, count]).f32s(&[bound.max_scale, bound.max_width_key]).f32s(&bound.centre.to_array()).f32s(&[bound.radius]);
    }

    fn table_writes(&mut self, origin: &FloatingOrigin, moved: bool) -> (Vec<UploadWrite>, Vec<UploadWrite>) {
        let dirty = self.table.take_dirty();
        if moved || self.full_table {
            let full = std::mem::take(&mut self.full_table);
            let table = vec![UploadWrite::whole(0, self.table.encode(origin))];
            let ranges = if full {
                let mut bytes = Vec::with_capacity(self.table.slots() * RANGE_RECORD_BYTES);
                (0..self.table.slots()).for_each(|slot| self.range_record(slot, &mut bytes));
                vec![UploadWrite::whole(0, bytes)]
            } else {
                slot_writes(&dirty, RANGE_RECORD_BYTES, |slot, out| self.range_record(slot, out))
            };
            return (table, ranges);
        }
        let table = slot_writes(&dirty, CHUNK_RECORD_BYTES, |slot, out| self.table.record(slot, origin).write(out));
        let ranges = slot_writes(&dirty, RANGE_RECORD_BYTES, |slot, out| self.range_record(slot, out));
        (table, ranges)
    }
}

#[derive(Resource)]
pub struct VegStore {
    kinds: [KindStore; 3],
    encoded_origin: Option<DVec3>,
    published_counts: [u32; 3],
    config: VegGpuConfig,
}

#[derive(Resource, ExtractResource, Clone, Default, Debug)]
#[extract_app(RenderApp)]
pub struct VegFrame {
    pub chunk_tables: [Vec<UploadWrite>; 3],
    pub range_tables: [Vec<UploadWrite>; 3],
    pub writes: [Vec<UploadWrite>; 3],
    pub instance_counts: [u32; 3],
    pub occupied: [Arc<Vec<u32>>; 3],
    pub extents: Option<[KindReach; 3]>,
    pub order: Option<[Arc<Vec<OrderChunk>>; 3]>,
}

impl VegStore {
    pub fn new(config: &VegGpuConfig) -> Self {
        Self { kinds: VegKind::ALL.map(|kind| KindStore::new(kind, config)), encoded_origin: None, published_counts: [0; 3], config: config.clone() }
    }

    pub fn add_chunk(&mut self, kind: VegKind, anchor: DVec3, rotation: Quat) -> Option<ChunkRef> {
        self.kinds[kind.index()].table.load(anchor, rotation)
    }

    #[cfg(test)]
    pub fn is_live(&self, chunk: ChunkRef) -> bool {
        self.kinds[chunk.kind.index()].table.is_live(chunk)
    }

    pub fn upload(&mut self, chunk: ChunkRef, distance_m: f32, records: EncodedRecords) -> Result<(), UploadError> {
        let config = &self.config;
        let store = &mut self.kinds[chunk.kind.index()];
        if records.kind != chunk.kind || !store.table.is_live(chunk) {
            return Err(UploadError::StaleChunk);
        }
        let slot = usize::from(chunk.slot);
        if store.ranges[slot].1 > 0 {
            return Err(UploadError::AlreadyUploaded);
        }
        let count = records.len();
        let first = store.allocator.alloc(count).ok_or(UploadError::NoRoom)?;
        store.ranges[slot] = (first, count);
        let classes: Vec<(usize, u32)> = records.classes.iter().filter_map(|(class, n)| config.draw_class_slot(records.kind, *class).map(|slot| (slot, *n))).collect();
        for (class, n) in &classes {
            if let Some(occupied) = store.occupied.get_mut(*class) {
                *occupied += n;
            }
        }
        store.occupancy_dirty |= !classes.is_empty();
        store.classes[slot] = classes;
        store.bounds[slot] = records.extents.iter().map(|(_, extent)| *extent).reduce(|a, b| LocalExtent {
            centre: a.centre,
            radius: a.radius.max(b.radius + b.centre.distance(a.centre)),
            max_scale: a.max_scale.max(b.max_scale),
            max_width_key: a.max_width_key.max(b.max_width_key),
        });
        store.local[slot] = records.extents.iter().map(|(class, extent)| (config.draw_class_slot(records.kind, *class).map_or(0, |slot| slot as u32), *extent)).collect();
        store.reach_dirty.push(chunk.slot);
        store.table.mark(chunk.slot);
        store.queue.push(chunk, distance_m, first, records.bytes);
        Ok(())
    }

    pub fn set_hidden(&mut self, chunk: ChunkRef, index: u32, hidden: bool) -> bool {
        let store = &mut self.kinds[chunk.kind.index()];
        let known = store.table.is_live(chunk) && index < store.ranges[usize::from(chunk.slot)].1;
        if known {
            store.words.push((chunk, index, hidden));
        }
        known
    }

    pub fn remove_chunk(&mut self, chunk: ChunkRef) -> bool {
        let store = &mut self.kinds[chunk.kind.index()];
        if !store.table.unload(chunk) {
            return false;
        }
        let slot = usize::from(chunk.slot);
        let (start, len) = std::mem::take(&mut store.ranges[slot]);
        if len > 0 {
            store.allocator.release(start, len);
        }
        for (class, n) in std::mem::take(&mut store.classes[slot]) {
            if let Some(occupied) = store.occupied.get_mut(class) {
                *occupied -= n;
            }
            store.occupancy_dirty = true;
        }
        store.local[slot].clear();
        store.bounds[slot] = None;
        store.reach_dirty.push(chunk.slot);
        store.queue.drop_chunk(chunk);
        true
    }

    #[cfg(test)]
    pub fn resident_records(&self, kind: VegKind) -> u32 {
        self.kinds[kind.index()].ranges.iter().map(|(_, len)| len).sum()
    }

    #[cfg(test)]
    pub fn pending_bytes(&self, kind: VegKind) -> usize {
        self.kinds[kind.index()].queue.pending_bytes()
    }

    #[cfg(test)]
    pub fn chunk_range(&self, chunk: ChunkRef) -> Option<(u32, u32)> {
        Some(self.kinds[chunk.kind.index()].ranges[usize::from(chunk.slot)]).filter(|(_, len)| *len > 0)
    }

    #[cfg(test)]
    pub fn table(&self, kind: VegKind) -> &ChunkTable {
        &self.kinds[kind.index()].table
    }

    #[cfg(test)]
    pub fn extents(&self, origin: &FloatingOrigin) -> [Vec<VegExtent>; 3] {
        VegKind::ALL.map(|kind| {
            let store = &self.kinds[kind.index()];
            (0..store.table.slots()).filter_map(|slot| store.place(slot, origin)).flat_map(|reach| reach.classes.clone()).collect()
        })
    }

    fn occupied(&self) -> [Arc<Vec<u32>>; 3] {
        VegKind::ALL.map(|kind| Arc::new(self.kinds[kind.index()].occupied.clone()))
    }

    pub fn publish(&mut self, origin: &FloatingOrigin) -> Option<VegFrame> {
        let mut writes = VegKind::ALL.map(|kind| self.kinds[kind.index()].queue.drain());
        for (store, writes) in self.kinds.iter_mut().zip(&mut writes) {
            for chunk in store.queue.take_completed() {
                store.table.publish_chunk(chunk);
            }
            store.word_writes(writes);
        }
        let moved = self.encoded_origin != Some(origin.position);
        self.encoded_origin = Some(origin.position);
        let mut chunk_tables: [Vec<UploadWrite>; 3] = Default::default();
        let mut range_tables: [Vec<UploadWrite>; 3] = Default::default();
        let mut reach_changed = false;
        let mut occupancy_changed = false;
        for kind in VegKind::ALL {
            let store = &mut self.kinds[kind.index()];
            (chunk_tables[kind.index()], range_tables[kind.index()]) = store.table_writes(origin, moved);
            let kind_reach_changed = store.refresh_reach(origin, moved);
            reach_changed |= kind_reach_changed;
            if kind_reach_changed || !chunk_tables[kind.index()].is_empty() {
                store.order = Arc::new(store.order_chunks(origin));
            }
            occupancy_changed |= std::mem::take(&mut store.occupancy_dirty);
        }
        let instance_counts = VegKind::ALL.map(|kind| self.kinds[kind.index()].allocator.used_end());
        let tables_changed = chunk_tables.iter().chain(&range_tables).any(|writes| !writes.is_empty());
        if !tables_changed && !reach_changed && !occupancy_changed && instance_counts == self.published_counts && writes.iter().all(Vec::is_empty) {
            return None;
        }
        self.published_counts = instance_counts;
        Some(VegFrame { chunk_tables, range_tables, writes, instance_counts, occupied: self.occupied(), extents: Some(VegKind::ALL.map(|kind| self.kinds[kind.index()].reach.clone())), order: Some(self.order()) })
    }

    #[cfg(test)]
    pub fn frame(&mut self, origin: &FloatingOrigin) -> VegFrame {
        self.publish(origin).unwrap_or_else(|| VegFrame {
            instance_counts: self.published_counts,
            occupied: self.occupied(),
            extents: Some(VegKind::ALL.map(|kind| self.kinds[kind.index()].reach.clone())),
            order: Some(self.order()),
            ..Default::default()
        })
    }

    fn order(&self) -> [Arc<Vec<OrderChunk>>; 3] {
        VegKind::ALL.map(|kind| self.kinds[kind.index()].order.clone())
    }
}

pub fn publish_frame(mut store: ResMut<VegStore>, origin: Res<FloatingOrigin>, mut frame: ResMut<VegFrame>) {
    match store.publish(&origin) {
        Some(published) => *frame = published,
        None => {
            let frame = frame.bypass_change_detection();
            frame.writes = Default::default();
            frame.chunk_tables = Default::default();
            frame.range_tables = Default::default();
        }
    }
}
