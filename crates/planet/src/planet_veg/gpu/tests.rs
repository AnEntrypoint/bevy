use super::buffers::{EncodedRecords, GrassRecord, RockRecord, TreeRecord, VegBounds, VegGpuConfig, VegKind, tint_rgb8};
use super::cull::{CullView, TreeCullSettings, VegCullSettings, encode_order};
use super::reach::{reach_slots, tree_tier_bands};
use super::twin::{cull_grass, cull_rocks, cull_trees, keep_probability, sphere_in_frustum, TwinBlade, TwinRock, TwinTree};
use super::store::{CHUNK_RECORD_BYTES, ChunkTable, OrderChunk, RangeAllocator, UploadError, UploadQueue, UploadWrite, VegFrame, VegStore, publish_frame};
use bevy::prelude::{App, Update};
use crate::planet_lod::origin::FloatingOrigin;
use bevy::camera::CameraProjection;
use bevy::math::{DVec3, Mat4, Quat, Vec3};
use bevy::prelude::{PerspectiveProjection, Transform};

fn tree(seed: u32) -> TreeRecord {
    TreeRecord { local_position: [seed as f32, 2.0, 3.0], scale: 1.5, tilt: [0.0, 0.0, 0.0, 1.0], yaw: 0.25, wind_phase: 0.5, tint_rgb8: 7, trunk_id: seed, species: (seed % 15) as u8, shape: (seed % 3) as u8 }
}

fn trees(count: u32, first: u32) -> EncodedRecords {
    EncodedRecords::new(&(first..first + count).map(tree).collect::<Vec<_>>())
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn apply(buffer: &mut [u8], writes: &[UploadWrite]) {
    writes.iter().for_each(|write| buffer[write.byte_offset as usize..write.byte_offset as usize + write.bytes().len()].copy_from_slice(write.bytes()));
}

#[test]
fn veg_record_sizes_and_offsets_match_the_wgsl_structs() {
    let encoded = EncodedRecords::new(&[tree(9)]);
    assert_eq!(encoded.bytes.len(), 64);
    assert_eq!(f32::from_le_bytes(encoded.bytes[12..16].try_into().unwrap()), 1.5);
    assert_eq!(word(&encoded.bytes, 40), 7);
    assert_eq!(word(&encoded.bytes, 44), 9);
    assert_eq!(word(&encoded.bytes, 48), 9 % 15 | (9 % 3) << 8);
    assert_eq!(EncodedRecords::new(&[RockRecord { kind: 4, ..Default::default() }]).bytes.len(), 48);
    assert_eq!(word(&EncodedRecords::new(&[RockRecord { kind: 4, ..Default::default() }]).bytes, 40), 4);
    let grass = EncodedRecords::new(&[GrassRecord { ground_rgb: [0.1, 0.2, 0.3], tint: 0.5, ..Default::default() }]);
    assert_eq!(grass.bytes.len(), 64);
    assert_eq!(f32::from_le_bytes(grass.bytes[32..36].try_into().unwrap()), 0.1);
    assert_eq!(f32::from_le_bytes(grass.bytes[44..48].try_into().unwrap()), 0.5);
    for kind in VegKind::ALL {
        assert_eq!(kind.chunk_word_offset() + 4 + if kind == VegKind::Tree { 8 } else { 0 }, kind.record_bytes());
    }
    assert_eq!(tint_rgb8([2.0, 1.0, 0.0]), 255 | 128 << 8);
}

#[test]
fn veg_default_slot_layout_is_the_design_table() {
    let config = VegGpuConfig::default();
    assert_eq!(config.tree_geo_count(), 45);
    assert_eq!(config.slot_count(VegKind::Tree), 181);
    assert_eq!(config.visible_len(VegKind::Tree), 205_568);
    assert_eq!(config.slot_count(VegKind::Rock), 6);
    assert_eq!(config.slot_count(VegKind::Grass), 2);
    assert_eq!([config.slot_capacity(VegKind::Tree, 0), config.slot_capacity(VegKind::Tree, 1), config.slot_capacity(VegKind::Tree, 2), config.slot_capacity(VegKind::Tree, 3)], [256, 1024, 2048, 512]);
    assert_eq!(config.slot_capacity(VegKind::Tree, config.impostor_slot()), 32768);
    let layout = config.tree_slot_layout();
    let mut end = 0;
    for [offset, capacity] in layout {
        assert_eq!(offset, end);
        end = offset + capacity;
    }
    assert_eq!(end, config.visible_len(VegKind::Tree));
}

#[test]
fn veg_chunk_table_is_fixed_size_rebased_and_generation_checked() {
    let mut table = ChunkTable::new(VegKind::Tree, 3072);
    let origin = FloatingOrigin { position: DVec3::new(6_360_000.0, 120.0, -40.0) };
    let anchor = origin.position + DVec3::new(123.456, 7.0, -80.25);
    let chunk = table.load(anchor, Quat::from_rotation_y(0.5)).unwrap();
    table.publish_chunk(chunk);
    assert!(table.is_live(chunk));
    let record = table.record(usize::from(chunk.slot), &origin);
    assert!((record.origin.as_dvec3() - DVec3::new(123.456, 7.0, -80.25)).length() < 1e-4);
    assert_eq!(record.generation, u32::from(chunk.generation));
    assert_eq!(table.encode(&origin).len(), table.table_bytes());
    assert_eq!(table.table_bytes(), 3072 * CHUNK_RECORD_BYTES);
    let moved = FloatingOrigin { position: origin.position + DVec3::new(1000.0, 0.0, 0.0) };
    assert!((table.record(usize::from(chunk.slot), &moved).origin.x + 876.544).abs() < 1e-3);
    assert!(table.unload(chunk));
    assert!(!table.is_live(chunk));
    assert!(!table.unload(chunk));
    assert_ne!(table.generation(chunk.slot), chunk.generation);
    assert_eq!(table.record(usize::from(chunk.slot), &origin).generation, u32::MAX);
}

#[test]
fn veg_chunk_generation_never_repeats_zero_after_many_reloads() {
    let mut table = ChunkTable::new(VegKind::Grass, 128);
    for _ in 0..70_000 {
        let chunk = table.load(DVec3::ZERO, Quat::IDENTITY).unwrap();
        table.publish_chunk(chunk);
        assert_ne!(chunk.generation, 0);
        table.unload(chunk);
    }
}

#[test]
fn veg_range_allocator_coalesces_and_never_overlaps() {
    let mut allocator = RangeAllocator::new(1000);
    let mut live: Vec<(u32, u32)> = Vec::new();
    let mut state = 12345u32;
    for _ in 0..400 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        if state % 3 != 0 || live.is_empty() {
            let len = 1 + (state >> 8) % 60;
            if let Some(start) = allocator.alloc(len) {
                assert!(live.iter().all(|(s, l)| start + len <= *s || *s + *l <= start));
                live.push((start, len));
            }
        } else {
            let (start, len) = live.swap_remove((state >> 8) as usize % live.len());
            allocator.release(start, len);
        }
        assert_eq!(allocator.free_total() + live.iter().map(|(_, l)| l).sum::<u32>(), 1000);
    }
    live.drain(..).for_each(|(start, len)| allocator.release(start, len));
    assert_eq!(allocator.alloc(1000), Some(0));
}

#[test]
fn veg_upload_budget_is_never_exceeded_and_nothing_is_lost() {
    let mut store = VegStore::new(&VegGpuConfig::default());
    let origin = FloatingOrigin::default();
    let mut expected = vec![0u8; 32768 * 64];
    let mut chunks = Vec::new();
    for index in 0..60u32 {
        let chunk = store.add_chunk(VegKind::Tree, DVec3::new(f64::from(index), 0.0, 0.0), Quat::IDENTITY).unwrap();
        let encoded = trees(1 + index * 7 % 300, index * 1000);
        let (first, _) = {
            store.upload(chunk, (index * 37 % 91) as f32, encoded.clone()).unwrap();
            store.chunk_range(chunk).unwrap()
        };
        let mut bytes = encoded.bytes.clone();
        bytes.chunks_exact_mut(64).for_each(|record| record[52..56].copy_from_slice(&chunk.packed().to_le_bytes()));
        expected[first as usize * 64..first as usize * 64 + bytes.len()].copy_from_slice(&bytes);
        chunks.push(chunk);
    }
    let mut gpu = vec![0u8; 32768 * 64];
    let mut frames = 0;
    while store.pending_bytes(VegKind::Tree) > 0 {
        let frame = store.frame(&origin);
        let written: usize = frame.writes[0].iter().map(|write| write.bytes().len()).sum();
        assert!(written <= 64 * 1024);
        assert!(frame.chunk_tables[0].iter().all(|write| write.bytes().len() % CHUNK_RECORD_BYTES == 0 && write.byte_offset % CHUNK_RECORD_BYTES as u64 == 0));
        apply(&mut gpu, &frame.writes[0]);
        frames += 1;
    }
    assert!(frames > 1);
    assert_eq!(gpu, expected);
    assert_eq!(store.frame(&origin).writes[0], Vec::new());
}

#[test]
fn veg_uploads_drain_nearest_chunk_first() {
    let mut store = VegStore::new(&VegGpuConfig::default());
    let origin = FloatingOrigin::default();
    let distances = [500.0f32, 20.0, 300.0, 5.0, 650.0, 90.0];
    let chunks: Vec<_> = distances
        .iter()
        .enumerate()
        .map(|(index, distance)| {
            let chunk = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
            store.upload(chunk, *distance, trees(800, index as u32 * 1000)).unwrap();
            chunk
        })
        .collect();
    let mut order = Vec::new();
    while store.pending_bytes(VegKind::Tree) > 0 {
        for write in &store.frame(&origin).writes[0] {
            for record in write.bytes().chunks_exact(64) {
                let packed = word(record, 52);
                let chunk = chunks.iter().position(|chunk| chunk.packed() == packed).unwrap();
                if order.last() != Some(&chunk) {
                    order.push(chunk);
                }
            }
        }
    }
    let mut by_distance: Vec<usize> = (0..distances.len()).collect();
    by_distance.sort_by(|a, b| distances[*a].total_cmp(&distances[*b]));
    assert_eq!(order, by_distance);
}

#[test]
fn veg_large_grass_chunk_is_split_across_frames_by_sub_ranges() {
    let mut queue = UploadQueue::new(VegKind::Grass, VegKind::Grass.upload_budget_bytes());
    let chunk = super::store::ChunkRef { kind: VegKind::Grass, slot: 3, generation: 1 };
    let records = vec![GrassRecord { scale: 1.0, ..Default::default() }; 20224];
    let encoded = EncodedRecords::new(&records);
    queue.push(chunk, 10.0, 100, encoded.bytes.clone());
    let mut frames = 0;
    let mut gpu = vec![0u8; (100 + 20224) * 64];
    loop {
        let writes = queue.drain();
        if writes.is_empty() {
            break;
        }
        assert!(writes.iter().map(|write| write.bytes().len()).sum::<usize>() <= 512 * 1024);
        assert!(writes.iter().all(|write| write.bytes().len() % 64 == 0 && write.byte_offset % 64 == 0));
        apply(&mut gpu, &writes);
        frames += 1;
    }
    assert_eq!(frames, (20224usize * 64).div_ceil(512 * 1024));
    assert!(gpu[100 * 64..].chunks_exact(64).all(|record| word(record, 60) == chunk.packed() && f32::from_le_bytes(record[12..16].try_into().unwrap()) == 1.0));
}

#[test]
fn veg_unload_bumps_the_generation_drops_pending_uploads_and_frees_the_range() {
    let mut store = VegStore::new(&VegGpuConfig::default());
    let origin = FloatingOrigin::default();
    let chunk = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    store.upload(chunk, 1.0, trees(3000, 0)).unwrap();
    let first_frame = store.frame(&origin);
    assert!(!first_frame.writes[0].is_empty());
    assert!(store.pending_bytes(VegKind::Tree) > 0);
    assert_eq!(store.resident_records(VegKind::Tree), 3000);
    assert!(store.remove_chunk(chunk));
    assert!(!store.is_live(chunk));
    assert!(!store.remove_chunk(chunk));
    assert_eq!(store.pending_bytes(VegKind::Tree), 0);
    assert_eq!(store.resident_records(VegKind::Tree), 0);
    assert_eq!(store.frame(&origin).writes[0], Vec::new());
    assert_eq!(store.upload(chunk, 1.0, trees(1, 0)), Err(UploadError::StaleChunk));
    let next = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    assert_ne!(next.packed(), chunk.packed());
    assert_eq!(store.frame(&origin).instance_counts[0], 0);
}

#[test]
fn a_shore_scene_culls_rocks_alone_and_keeps_their_numbering_and_room() {
    let (whole, shore) = (VegGpuConfig::default().with_life(), VegGpuConfig::default().shore_only().with_life());
    let rock = VegKind::Rock.index();
    assert_eq!(whole.kinds(), VegKind::ALL);
    assert_eq!(shore.kinds(), [VegKind::Rock]);
    assert_eq!((shore.rock_base(), shore.rock_kinds, shore.slot_count(VegKind::Rock), shore.visible_len(VegKind::Rock)), (whole.rock_base(), whole.rock_kinds, whole.slot_count(VegKind::Rock), whole.visible_len(VegKind::Rock)));
    assert_eq!((shore.instance_capacity[rock], shore.chunk_slots[rock]), (whole.instance_capacity[rock], whole.chunk_slots[rock]));
    let bytes = |config: &VegGpuConfig| [VegKind::Tree, VegKind::Grass].map(|kind| config.instance_capacity[kind.index()] as usize * kind.record_bytes() + config.visible_len(kind) as usize * 4).iter().sum::<usize>();
    assert!(bytes(&whole) > 40_000_000 && bytes(&shore) < 1024, "{} bytes against {}", bytes(&shore), bytes(&whole));
}

#[test]
fn veg_store_refuses_double_upload_and_overflow() {
    let config = VegGpuConfig { instance_capacity: [100, 100, 100], ..Default::default() };
    let mut store = VegStore::new(&config);
    let chunk = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    assert_eq!(store.upload(chunk, 1.0, trees(60, 0)), Ok(()));
    assert_eq!(store.upload(chunk, 1.0, trees(1, 0)), Err(UploadError::AlreadyUploaded));
    let second = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    assert_eq!(store.upload(second, 1.0, trees(60, 0)), Err(UploadError::NoRoom));
    assert_eq!(store.upload(second, 1.0, trees(40, 0)), Ok(()));
}

fn near(value: f32, want: f32) {
    assert!((value - want).abs() < 1e-3, "{value} != {want}");
}

fn wide_projection() -> Mat4 {
    PerspectiveProjection { fov: std::f32::consts::FRAC_PI_2, aspect_ratio: 1.0, near: 0.1, far: 1000.0, ..Default::default() }.get_clip_from_view()
}

#[test]
fn veg_tree_tier_distances_match_the_reference_table() {
    let at_640 = TreeCullSettings::reference(640.0);
    near(at_640.d1_m, 14.0);
    near(at_640.d2_m, 35.0);
    near(at_640.impostor_start_m, 73.544);
    near(at_640.mesh_far_m, 79.544);
    near(at_640.mesh_reentry_m, 77.044);
    near(at_640.hysteresis, 0.12);
    near(at_640.ring_enter_m, 680.0);
    near(at_640.ring_drop_m, 744.0);
    near(at_640.falloff_near_m, 96.0);
    near(at_640.falloff_floor, 0.15);
    near(at_640.shadow_distance_m, 35.0);
    let at_100 = TreeCullSettings::reference(100.0);
    near(at_100.d1_m, 4.5);
    near(at_100.d2_m, 11.0);
    near(at_100.impostor_start_m, 18.16);
    near(at_100.mesh_far_m, 24.16);
}

#[test]
fn veg_thinning_keeps_everything_near_and_fifteen_percent_at_the_render_distance() {
    let settings = TreeCullSettings::reference(640.0);
    near(keep_probability(&settings, 50.0), 1.0);
    near(keep_probability(&settings, 96.0), 1.0);
    near(keep_probability(&settings, 368.0), 0.575);
    near(keep_probability(&settings, 640.0), 0.15);
    near(keep_probability(&settings, 900.0), 0.15);
}

#[test]
fn veg_frustum_planes_accept_inside_and_reject_each_side() {
    let view = CullView::new(Vec3::ZERO, wide_projection());

    let inside = |point: Vec3| sphere_in_frustum(&view.planes, point, 0.0);
    assert!(inside(Vec3::new(0.0, 0.0, -10.0)));
    assert!(inside(Vec3::new(9.0, -9.0, -10.0)));
    assert!(!inside(Vec3::new(11.0, 0.0, -10.0)));
    assert!(!inside(Vec3::new(-11.0, 0.0, -10.0)));
    assert!(!inside(Vec3::new(0.0, 11.0, -10.0)));
    assert!(!inside(Vec3::new(0.0, -11.0, -10.0)));
    assert!(!inside(Vec3::new(0.0, 0.0, 5.0)));
    assert!(sphere_in_frustum(&view.planes, Vec3::new(12.0, 0.0, -10.0), 3.0));
}

#[test]
fn veg_frustum_planes_follow_the_eye_away_from_the_render_origin() {
    for eye in [Vec3::new(0.0, 0.0, -180.0), Vec3::new(6.0e4, -3.0e3, 2.5e4)] {
        let view = CullView::new(eye, wide_projection() * Mat4::from_translation(-eye));
        let inside = |offset: Vec3| sphere_in_frustum(&view.planes, offset, 0.0);
        assert!(inside(Vec3::new(0.0, 0.0, -20.0)), "20 m ahead of {eye:?} is culled");
        assert!(inside(Vec3::new(9.0, -9.0, -10.0)), "inside corner of {eye:?} is culled");
        assert!(!inside(Vec3::new(11.0, 0.0, -10.0)), "right of {eye:?} is kept");
        assert!(!inside(Vec3::new(0.0, 0.0, 5.0)), "behind {eye:?} is kept");
    }
}

#[test]
fn veg_upload_budgets_are_the_design_numbers() {
    assert_eq!(VegKind::Tree.upload_budget_bytes(), 64 * 1024);
    assert_eq!(VegKind::Rock.upload_budget_bytes(), 64 * 1024);
    assert_eq!(VegKind::Grass.upload_budget_bytes(), 512 * 1024);
}

struct Probe {
    config: VegGpuConfig,
    settings: TreeCullSettings,
    chunks: Vec<super::buffers::ChunkRecord>,
    packed: u32,
    view: CullView,
}

fn probe() -> Probe {
    let mut table = ChunkTable::new(VegKind::Tree, 16);
    let chunk = table.load(DVec3::ZERO, Quat::IDENTITY).unwrap();
    table.publish_chunk(chunk);
    let origin = FloatingOrigin::default();
    let view_from_world = Transform::IDENTITY.looking_to(Vec3::X, Vec3::Y).to_matrix().inverse();
    Probe {
        config: VegGpuConfig::default(),
        settings: TreeCullSettings::reference(640.0),
        chunks: table.records(&origin),
        packed: chunk.packed(),
        view: CullView::new(Vec3::ZERO, wide_projection() * view_from_world),
    }
}

impl Probe {
    fn walk(&self, distances: &[f32]) -> Vec<(Option<u32>, bool)> {
        let mut states = vec![0u32];
        let mut seen = Vec::new();
        for distance in distances {
            let tree = TwinTree { record: TreeRecord { local_position: [*distance, 0.0, 0.0], scale: 1.0, tilt: [0.0, 0.0, 0.0, 1.0], trunk_id: 0, ..Default::default() }, chunk: self.packed };
            let outcome = cull_trees(&[tree], &self.chunks, &[[0.0, 0.0, 0.0, 1.0]; 45], &self.config, &self.settings, &[], &self.view, &states);
            let tier = (0..3).find(|tier| !outcome.lists[self.config.tree_slot(0, *tier) as usize].is_empty());
            seen.push((tier, !outcome.lists[self.config.impostor_slot() as usize].is_empty()));
            states = outcome.states;
        }
        seen
    }
}

#[test]
fn veg_twin_applies_tier_hysteresis_in_both_directions() {
    let tiers: Vec<_> = probe().walk(&[10.0, 15.0, 16.0, 13.0, 12.0, 40.0, 36.0, 30.0]).into_iter().map(|(tier, _)| tier).collect();
    assert_eq!(tiers, [Some(0), Some(0), Some(1), Some(1), Some(0), Some(2), Some(2), Some(1)]);
}

#[test]
fn veg_twin_swaps_mesh_for_impostor_with_its_own_overlap_and_reentry() {
    let walked = probe().walk(&[75.0, 80.0, 78.0, 77.0, 60.0]);
    assert_eq!(walked, [(Some(2), true), (None, true), (None, true), (Some(2), true), (Some(2), false)]);
}

#[test]
fn an_idle_store_publishes_nothing_until_a_chunk_an_upload_or_the_origin_changes() {
    let mut store = VegStore::new(&VegGpuConfig::default());
    let origin = FloatingOrigin::default();
    assert!(store.publish(&origin).is_some(), "the first frame carries the chunk table");
    assert!(store.publish(&origin).is_none(), "an idle frame publishes nothing");
    let chunk = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    assert!(store.publish(&origin).is_some(), "a new chunk is published");
    store.upload(chunk, 1.0, trees(3, 0)).unwrap();
    assert!(store.publish(&origin).is_some(), "an upload is published");
    assert!(store.publish(&origin).is_none(), "the upload is not published twice");
    let moved = FloatingOrigin { position: DVec3::new(1.0, 0.0, 0.0) };
    assert!(store.publish(&moved).is_some(), "a moved origin re-encodes the table");
    assert!(store.publish(&moved).is_none());
}

#[test]
fn the_main_world_frame_drops_its_writes_once_they_are_published() {
    let mut store = VegStore::new(&VegGpuConfig::default());
    let chunk = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    store.upload(chunk, 1.0, trees(3, 0)).unwrap();
    let mut app = App::new();
    app.insert_resource(store).init_resource::<VegFrame>().insert_resource(FloatingOrigin::default()).add_systems(Update, publish_frame);
    app.update();
    assert!(!app.world().resource::<VegFrame>().writes[0].is_empty(), "the upload is published");
    app.update();
    assert!(app.world().resource::<VegFrame>().writes.iter().all(Vec::is_empty), "an idle frame carries no writes, so the bench settles");
}

#[test]
fn a_hidden_record_takes_a_generation_no_chunk_has_and_comes_back_whole() {
    let mut store = VegStore::new(&VegGpuConfig::default());
    let origin = FloatingOrigin::default();
    let chunk = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    store.upload(chunk, 1.0, trees(3, 0)).unwrap();
    assert!(store.set_hidden(chunk, 1, true), "a record may be hidden before its chunk has reached the gpu");
    assert!(!store.set_hidden(chunk, 3, true), "a record past the chunk's end is refused");
    let mut buffer = vec![0u8; 3 * 64];
    apply(&mut buffer, &store.publish(&origin).unwrap().writes[0]);
    let words = |buffer: &[u8]| [0, 1, 2].map(|at| word(buffer, at * 64 + VegKind::Tree.chunk_word_offset()));
    assert_eq!(words(&buffer), [chunk.packed(), u32::from(chunk.slot), chunk.packed()]);
    assert_ne!(u32::from(chunk.slot) >> 16, u32::from(chunk.generation));
    assert!(store.publish(&origin).is_none(), "a hidden record costs nothing afterwards");
    let whole = buffer.clone();
    assert!(store.set_hidden(chunk, 1, false));
    let shown = store.publish(&origin).expect("a word alone publishes a frame");
    assert_eq!(shown.writes[0].iter().map(|write| write.bytes().len()).sum::<usize>(), 4);
    apply(&mut buffer, &shown.writes[0]);
    assert_eq!(words(&buffer), [chunk.packed(); 3]);
    let changed = buffer.iter().zip(&whole).filter(|(a, b)| a != b).count();
    assert!(changed > 0 && changed <= 4, "{changed}");
    assert!(store.set_hidden(chunk, 0, true));
    store.remove_chunk(chunk);
    let next = store.publish(&origin).unwrap();
    assert!(next.writes[0].is_empty(), "a word of an unloaded chunk is dropped");
}

fn rock(kind: u32) -> RockRecord {
    RockRecord { local_position: [0.0; 3], scale: 1.0, rotation: [0.0, 0.0, 0.0, 1.0], squash: 1.0, variant: 0.0, kind }
}

#[test]
fn veg_occupancy_counts_resident_records_per_tree_geometry_and_rock_kind() {
    let config = VegGpuConfig::default();
    let mut store = VegStore::new(&config);
    let origin = FloatingOrigin::default();
    let empty = store.frame(&origin).occupied;
    assert_eq!((empty[0].len(), empty[1].len(), empty[2].len()), (config.tree_geo_count() as usize, config.rock_kinds as usize, 0));
    assert!(empty.iter().flat_map(|counts| counts.iter()).all(|count| *count == 0));
    let first = store.add_chunk(VegKind::Tree, DVec3::ZERO, Quat::IDENTITY).unwrap();
    let second = store.add_chunk(VegKind::Tree, DVec3::X, Quat::IDENTITY).unwrap();
    let stones = store.add_chunk(VegKind::Rock, DVec3::ZERO, Quat::IDENTITY).unwrap();
    let pine = TreeRecord { species: 4, shape: 2, ..tree(0) };
    store.upload(first, 1.0, EncodedRecords::new(&[pine, pine, TreeRecord { species: 1, shape: 0, ..tree(0) }])).unwrap();
    store.upload(second, 1.0, EncodedRecords::new(&[pine])).unwrap();
    store.upload(stones, 1.0, EncodedRecords::new(&[rock(5), rock(5), rock(0)])).unwrap();
    assert_eq!(store.upload(first, 1.0, EncodedRecords::new(&[rock(1)])), Err(UploadError::StaleChunk), "a tree chunk holds only trees");
    let pine_geo = (2 * config.tree_species + 4) as usize;
    let occupied = store.frame(&origin).occupied;
    assert_eq!(occupied[0][pine_geo], 3);
    assert_eq!(occupied[0][1], 1);
    assert_eq!(occupied[0].iter().sum::<u32>(), 4);
    assert_eq!((occupied[1][5], occupied[1][0], occupied[1].iter().sum::<u32>()), (2, 1, 3));
    assert!(store.remove_chunk(first));
    assert!(store.remove_chunk(stones));
    let occupied = store.frame(&origin).occupied;
    assert_eq!((occupied[0][pine_geo], occupied[0][1], occupied[1].iter().sum::<u32>()), (1, 0, 0));
}

#[test]
fn veg_a_slot_is_drawn_unless_its_geometry_or_rock_kind_has_no_resident_record() {
    let config = VegGpuConfig::default();
    let mut trees_occupied = vec![0; config.tree_geo_count() as usize];
    trees_occupied[7] = 3;
    let rocks_occupied = vec![0, 0, 4, 0, 0, 0];
    for tier in 0..3 {
        assert!(config.slot_may_draw(VegKind::Tree, config.tree_slot(7, tier), 10, &trees_occupied));
        assert!(!config.slot_may_draw(VegKind::Tree, config.tree_slot(6, tier), 10, &trees_occupied));
        assert!(!config.slot_may_draw(VegKind::Tree, config.tree_slot(7, tier), 0, &trees_occupied), "no allocated tree record means every slot is empty");
    }
    assert!(config.slot_may_draw(VegKind::Tree, config.impostor_slot(), 10, &trees_occupied));
    assert!(config.slot_may_draw(VegKind::Rock, 2, 4, &rocks_occupied));
    assert!(!config.slot_may_draw(VegKind::Rock, 3, 4, &rocks_occupied));
    assert!(config.slot_may_draw(VegKind::Grass, 0, 1, &[]));
    assert!(!config.slot_may_draw(VegKind::Grass, 1, 0, &[]));
    assert!(config.slot_may_draw(VegKind::Tree, config.tree_slot(6, 0), 10, &[]), "no occupancy published draws everything");
}

#[test]
fn veg_occupancy_change_alone_publishes_a_frame() {
    let mut app = App::new();
    let config = VegGpuConfig::default();
    app.insert_resource(VegStore::new(&config)).insert_resource(FloatingOrigin::default()).init_resource::<VegFrame>().add_systems(Update, publish_frame);
    app.update();
    let chunk = app.world_mut().resource_mut::<VegStore>().add_chunk(VegKind::Rock, DVec3::ZERO, Quat::IDENTITY).unwrap();
    app.world_mut().resource_mut::<VegStore>().upload(chunk, 1.0, EncodedRecords::new(&[rock(3)])).unwrap();
    app.update();
    assert_eq!(app.world().resource::<VegFrame>().occupied[1][3], 1);
}

struct ReachScene {
    store: VegStore,
    origin: FloatingOrigin,
    trees: Vec<TwinTree>,
    rocks: Vec<TwinRock>,
    blades: Vec<TwinBlade>,
    bounds: VegBounds,
}

struct Lcg(u64);

impl Lcg {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    fn below(&mut self, n: u32) -> u32 {
        ((self.unit() * n as f32) as u32).min(n - 1)
    }
}

fn reach_scene(config: &VegGpuConfig) -> ReachScene {
    let origin = FloatingOrigin { position: DVec3::new(6_360_000.0, 345.0, -2_100.0) };
    let store = VegStore::new(config);
    let mut rng = Lcg(0x7eac);
    let cell = 32.0;
    let mut cells: std::collections::BTreeMap<(i32, i32), (Vec<TreeRecord>, Vec<RockRecord>, Vec<GrassRecord>)> = std::collections::BTreeMap::new();
    let local = |x: f32, z: f32| {
        let key = ((x / cell).floor() as i32, (z / cell).floor() as i32);
        (key, Vec3::new(x - (key.0 as f32 + 0.5) * cell, 0.0, z - (key.1 as f32 + 0.5) * cell))
    };
    for index in 0..12000 {
        let (key, at) = local(rng.range(-700.0, 700.0), rng.range(-700.0, 700.0));
        let record = TreeRecord {
            local_position: [at.x, rng.range(0.0, 5.0), at.z],
            scale: rng.range(0.7, 1.6),
            tilt: [0.0, 0.0, 0.0, 1.0],
            trunk_id: index * 7919 + 13,
            species: rng.below(config.tree_species) as u8,
            shape: rng.below(config.tree_shapes) as u8,
            ..TreeRecord::default()
        };
        cells.entry(key).or_default().0.push(record);
    }
    for _ in 0..1500 {
        let (key, at) = local(rng.range(-480.0, 480.0), rng.range(-480.0, 480.0));
        let record = RockRecord { local_position: [at.x, rng.range(0.0, 2.0), at.z], scale: rng.range(0.5, 4.0), rotation: [0.0, 0.0, 0.0, 1.0], squash: rng.range(0.55, 1.4), variant: 0.0, kind: rng.below(config.rock_kinds) };
        cells.entry(key).or_default().1.push(record);
    }
    for _ in 0..8000 {
        let (key, at) = local(rng.range(-90.0, 90.0), rng.range(-90.0, 90.0));
        let record = GrassRecord { local_position: [at.x, 0.0, at.z], scale: rng.range(0.5, 1.5), rotation: [0.0, 0.0, 0.0, 1.0], tint: rng.unit(), rank: rng.range(0.05, 1.0), ..GrassRecord::default() };
        cells.entry(key).or_default().2.push(record);
    }
    let mut scene = ReachScene { store, origin, trees: Vec::new(), rocks: Vec::new(), blades: Vec::new(), bounds: VegBounds::default() };
    for ((x, z), (trees, rocks, blades)) in &cells {
        let rotation = Quat::from_rotation_y(rng.range(-0.2, 0.2)) * Quat::from_rotation_x(rng.range(-0.1, 0.1));
        let centre = DVec3::new((f64::from(*x) + 0.5) * f64::from(cell), 3.0, (f64::from(*z) + 0.5) * f64::from(cell));
        let anchor = origin.position + centre;
        if !trees.is_empty() {
            let chunk = scene.store.add_chunk(VegKind::Tree, anchor, rotation).unwrap();
            let packed = chunk.packed();
            scene.store.upload(chunk, 1.0, EncodedRecords::new(trees)).unwrap();
            let first = scene.store.chunk_range(chunk).unwrap().0 as usize;
            scene.trees.resize(scene.trees.len().max(first + trees.len()), TwinTree { record: TreeRecord::default(), chunk: u32::MAX });
            trees.iter().enumerate().for_each(|(at, record)| scene.trees[first + at] = TwinTree { record: *record, chunk: packed });
        }
        if !rocks.is_empty() {
            let chunk = scene.store.add_chunk(VegKind::Rock, anchor, rotation).unwrap();
            let packed = chunk.packed();
            scene.store.upload(chunk, 1.0, EncodedRecords::new(rocks)).unwrap();
            let first = scene.store.chunk_range(chunk).unwrap().0 as usize;
            scene.rocks.resize(scene.rocks.len().max(first + rocks.len()), TwinRock { record: RockRecord::default(), chunk: u32::MAX });
            rocks.iter().enumerate().for_each(|(at, record)| scene.rocks[first + at] = TwinRock { record: *record, chunk: packed });
        }
        if !blades.is_empty() {
            let chunk = scene.store.add_chunk(VegKind::Grass, anchor, rotation).unwrap();
            let packed = chunk.packed();
            scene.store.upload(chunk, 1.0, EncodedRecords::new(blades)).unwrap();
            let first = scene.store.chunk_range(chunk).unwrap().0 as usize;
            scene.blades.resize(scene.blades.len().max(first + blades.len()), TwinBlade { record: GrassRecord::default(), chunk: u32::MAX });
            blades.iter().enumerate().for_each(|(at, record)| scene.blades[first + at] = TwinBlade { record: *record, chunk: packed });
        }
    }
    while VegKind::ALL.iter().any(|kind| scene.store.pending_bytes(*kind) > 0) {
        scene.store.frame(&origin);
    }
    scene.bounds = VegBounds {
        tree_geometry: (0..config.tree_geo_count()).map(|geo| [0.3, 4.0, -0.4, 3.0 + 0.1 * geo as f32]).collect(),
        rock_kind: (0..config.rock_kinds).map(|kind| [0.1, 0.2, 0.0, 1.0 + 0.3 * kind as f32]).collect(),
        impostor_dims: Vec::new(),
        tree_tier_edges: Vec::new(),
    };
    scene
}

fn reach_path() -> Vec<(Vec3, Vec3)> {
    let mut path = Vec::new();
    for step in 0..120 {
        let t = step as f32;
        let swing = (t * 0.21).sin() * 45.0;
        path.push((Vec3::new(swing, 2.0 + (t * 0.05).sin(), -30.0 + 0.5 * t), Vec3::new((t * 0.13).sin(), -0.05, -(t * 0.13).cos())));
    }
    path
}

#[test]
fn veg_reach_covers_every_slot_the_cull_fills_and_skips_the_rest() {
    reach_covers_what_the_cull_fills(VegGpuConfig::default());
}

#[test]
fn veg_reach_covers_the_near_and_far_slots_of_the_shore_kinds() {
    let config = VegGpuConfig::default().with_life();
    let filled = reach_covers_what_the_cull_fills(config.clone());
    let far: Vec<u32> = (config.rock_base()..config.rock_kinds).filter_map(|class| config.far_slot(class)).collect();
    assert_eq!(far, (config.rock_kinds..config.slot_count(VegKind::Rock)).collect::<Vec<_>>(), "the far slots follow the kinds without a gap");
    assert!(far.iter().any(|slot| filled.contains(slot)), "no far shore slot was ever filled: {filled:?}");
    assert!((config.rock_base()..config.rock_kinds).any(|slot| filled.contains(&slot)), "no near shore slot was ever filled: {filled:?}");
}

#[test]
fn the_plain_cull_knows_nothing_of_the_shore_and_the_living_one_validates() {
    let config = VegGpuConfig::default().with_life();
    for stats in [false, true] {
        let plain = super::cull::cull_source(stats);
        assert!(!plain.contains("air") && !plain.contains("SHORE_"));
        crate::planet_sky::air::tests::validate("plain cull", &plain);
        crate::planet_sky::air::tests::validate("living cull", &super::cull::living_cull_source(stats, &config));
    }
    let plain = VegGpuConfig::default();
    assert_eq!(plain.slot_count(VegKind::Rock), plain.rock_kinds);
    assert_eq!(plain.rock_kinds, config.rock_base());
}

fn reach_covers_what_the_cull_fills(config: VegGpuConfig) -> std::collections::BTreeSet<u32> {
    let mut rock_slots = std::collections::BTreeSet::new();
    let settings = VegCullSettings::default();
    let mut scene = reach_scene(&config);
    let chunks = VegKind::ALL.map(|kind| scene.store.table(kind).records(&scene.origin));
    let extents = scene.store.frame(&scene.origin).extents.expect("the store publishes its reach");
    let ungated = extents.clone().map(|table| {
        let mut table = (*table).clone();
        table.rows.iter_mut().for_each(|row| (row.radius, row.classes) = (f32::INFINITY, super::store::UNLISTED_CLASSES));
        std::sync::Arc::new(table)
    });
    let projection = PerspectiveProjection { fov: 1.0, aspect_ratio: 16.0 / 9.0, near: 0.3, ..Default::default() }.get_clip_from_view();
    let (mut tree_states, mut rock_states) = (vec![0; scene.trees.len()], vec![0; scene.rocks.len()]);
    let mut filled = [0u32; 3];
    let mut issued = [0u32; 3];
    let mut tiers_seen = [false; 4];
    let shadow = |slot: usize| slot < config.impostor_slot() as usize && slot as u32 % super::buffers::TREE_SLOTS_PER_GEO == super::buffers::SHADOW_TIER;
    for (step, (eye, direction)) in reach_path().into_iter().enumerate() {
        let view = CullView::new(eye, projection * Transform::from_translation(eye).looking_to(direction, Vec3::Y).to_matrix().inverse());
        let trees = cull_trees(&scene.trees, &chunks[0], &scene.bounds.tree_geometry, &config, &settings.tree, &[], &view, &tree_states);
        let rocks = cull_rocks(&scene.rocks, &chunks[1], &scene.bounds.rock_kind, &config, &settings.rock, &view, &rock_states);
        let grass = cull_grass(&scene.blades, &chunks[2], &settings.grass, &view);
        let reach = reach_slots(&config, &settings, &view, &scene.bounds, &extents, &[]);
        assert!(reach == reach_slots(&config, &settings, &view, &scene.bounds, &ungated, &[]), "step {step}: skipping settled chunks changed the reach");
        for (kind, outcome) in [(VegKind::Tree, &trees), (VegKind::Rock, &rocks), (VegKind::Grass, &grass)] {
            for (slot, list) in outcome.lists.iter().enumerate() {
                if kind == VegKind::Tree && shadow(slot) {
                    continue;
                }
                if !list.is_empty() {
                    assert!(reach[kind.index()][slot], "step {step}: {kind:?} slot {slot} holds {} instances but reach skips it", list.len());
                    filled[kind.index()] += 1;
                    if kind == VegKind::Rock {
                        rock_slots.insert(slot as u32);
                    }
                    if kind == VegKind::Tree {
                        tiers_seen[if slot == config.impostor_slot() as usize { 3 } else { slot % 4 }] = true;
                    }
                }
            }
            issued[kind.index()] += reach[kind.index()].iter().filter(|reached| **reached).count() as u32;
        }
        tree_states = trees.states;
        rock_states = rocks.states;
    }
    assert_eq!(tiers_seen, [true; 4], "the path fills every mesh tier and the impostor");
    assert!(filled.iter().all(|count| *count > 0), "every kind drew something: {filled:?}");
    let steps = reach_path().len() as u32;
    let every_tree_tier = (config.tree_geo_count() * 3 + 1) * steps;
    assert!(issued[0] * 3 < every_tree_tier, "reach keeps {} of {every_tree_tier} tree draws", issued[0]);
    assert!(issued[0] * 2 < filled[0] * 3, "reach issues {} tree draws for {} filled slots", issued[0], filled[0]);
    rock_slots
}

#[test]
fn veg_extents_follow_the_origin_and_leave_with_their_chunk() {
    let config = VegGpuConfig::default();
    let mut store = VegStore::new(&config);
    let anchor = DVec3::new(1000.0, 0.0, 0.0);
    let chunk = store.add_chunk(VegKind::Tree, anchor, Quat::IDENTITY).unwrap();
    let pine = TreeRecord { species: 4, shape: 2, ..tree(0) };
    store.upload(chunk, 1.0, EncodedRecords::new(&[TreeRecord { local_position: [-3.0, 0.0, 0.0], ..pine }, TreeRecord { local_position: [5.0, 0.0, 0.0], ..pine }])).unwrap();
    let origin = FloatingOrigin { position: DVec3::new(990.0, 0.0, 0.0) };
    let extents = store.extents(&origin);
    assert_eq!(extents[0].len(), 1);
    let extent = extents[0][0];
    assert_eq!(extent.class, 2 * config.tree_species + 4);
    near(extent.centre.x, 11.0);
    near(extent.radius, 4.0);
    near(extent.max_scale, 1.5);
    let moved = FloatingOrigin { position: DVec3::new(1000.0, 0.0, 0.0) };
    near(store.extents(&moved)[0][0].centre.x, 1.0);
    assert!(store.publish(&moved).is_some_and(|frame| frame.extents.is_some_and(|extents| extents[0].chunks.iter().flatten().count() == 1)));
    assert!(store.remove_chunk(chunk));
    assert!(store.extents(&moved)[0].is_empty());
}

#[test]
fn veg_reach_tier_bands_hold_every_tier_the_hysteresis_can_keep() {
    let settings = TreeCullSettings::reference(640.0);
    let bands = tree_tier_bands(&settings);
    let probe = probe();
    let walk = [1.0, 10.0, 15.0, 16.0, 13.0, 12.0, 20.0, 36.0, 40.0, 31.0, 30.0, 16.0, 13.0, 50.0, 79.0, 80.0, 78.0, 77.0, 60.0, 5.0];
    for (distance, (tier, _)) in walk.iter().zip(probe.walk(&walk)) {
        if let Some(tier) = tier {
            let (from, to) = bands[tier as usize];
            assert!(*distance >= from && *distance < to, "tier {tier} at {distance} m lies outside its band {from}..{to}");
        }
    }
}

#[test]
fn veg_cull_stats_compile_only_into_the_stats_variant() {
    let (plain, stats) = (super::cull::cull_source(false), super::cull::cull_source(true));
    assert!(!plain.contains('#') && !stats.contains('#'));
    assert!(!plain.contains("&stats."), "the plain cull still counts stats");
    assert!(stats.matches("&stats.").count() >= 10);
    assert!(stats.lines().count() > plain.lines().count());
}

fn order_words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap())).collect()
}

fn ordered_record(words: &[u32], j: u32) -> u32 {
    let entry = |index: u32| (words[index as usize * 2], words[index as usize * 2 + 1]);
    let (mut lo, mut hi) = (1, entry(0).0);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if entry(mid).1 > j {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let start = if lo > 1 { entry(lo - 1).1 } else { 0 };
    entry(lo).0 + (j - start)
}

#[test]
fn the_chunk_order_lists_the_nearest_chunks_first_with_running_record_ends() {
    let chunks = [
        OrderChunk { centre: Vec3::new(50.0, 0.0, 0.0), first: 0, count: 10, slot: 0 },
        OrderChunk { centre: Vec3::new(5.0, 0.0, 0.0), first: 40, count: 3, slot: 7 },
        OrderChunk { centre: Vec3::new(-20.0, 0.0, 0.0), first: 10, count: 30, slot: 2 },
    ];
    let (bytes, total) = encode_order(&chunks, Vec3::ZERO, None);
    assert_eq!(total, 43);
    assert_eq!(order_words(&bytes), [3, 43, 40, 3, 10, 33, 0, 43]);
    let (bytes, total) = encode_order(&chunks, Vec3::ZERO, Some(8));
    let words = order_words(&bytes);
    assert_eq!((total, words[0]), (0, 8));
    assert_eq!(words[2..].chunks(2).map(|pair| pair[0]).collect::<Vec<_>>(), [7, 2, 0, 1, 3, 4, 5, 6]);
    let (bytes, total) = encode_order(&[], Vec3::ZERO, None);
    assert_eq!((order_words(&bytes), total), (vec![0, 0], 0));
}

#[test]
fn the_ordered_lookup_reaches_every_listed_record_once_nearest_chunk_first() {
    let chunks: Vec<OrderChunk> = (0..40u32)
        .map(|index| OrderChunk { centre: Vec3::new(((index * 37) % 41) as f32 * 3.0 - 60.0, 0.0, (index % 7) as f32), first: index * 100 + (index % 5), count: 1 + (index * 13) % 29, slot: index as u16 })
        .collect();
    let eye = Vec3::new(4.0, 1.0, -2.0);
    let (bytes, total) = encode_order(&chunks, eye, None);
    let words = order_words(&bytes);
    let records: Vec<u32> = (0..total).map(|j| ordered_record(&words, j)).collect();
    let expected: std::collections::BTreeSet<u32> = chunks.iter().flat_map(|chunk| chunk.first..chunk.first + chunk.count).collect();
    assert_eq!(records.len(), expected.len());
    assert_eq!(records.iter().copied().collect::<std::collections::BTreeSet<_>>(), expected);
    let distance_of = |record: u32| chunks.iter().find(|chunk| (chunk.first..chunk.first + chunk.count).contains(&record)).map(|chunk| chunk.centre.distance(eye)).unwrap();
    assert!(records.windows(2).all(|pair| distance_of(pair[0]) <= distance_of(pair[1])));
}

#[test]
fn the_tree_lod_keeps_the_near_tiers_and_moves_only_transitions_whose_triangles_fall_below_the_pixel_edge() {
    let settings = TreeCullSettings::reference(640.0);
    let fine = [[0.4, 1.0, 1.8], [0.15, 0.3, 0.47]];
    let base = settings.geo_lod();
    assert_eq!(super::cull::tree_lod_table(&settings, &fine, 867.0, 0.0), vec![base; 2]);
    assert_eq!(super::cull::tree_lod_table(&settings, &fine, 0.0, 3.0), vec![base; 2]);
    let big_view = super::cull::tree_lod_table(&settings, &fine, 867.0, 3.0);
    assert_eq!(big_view, vec![base; 2], "at 718 px every tier's triangles stay above 3 px inside its band");
    let small_view = super::cull::tree_lod_table(&settings, &fine, 260.0, 3.0);
    assert_eq!(small_view[0], base);
    let [d2, far, impostor, reentry] = small_view[1];
    assert!((d2 - 0.3 * 260.0 / 3.0).abs() < 1e-3 && d2 < settings.d2_m);
    assert!((far - 0.47 * 260.0 / 3.0).abs() < 1e-3 && far < settings.mesh_far_m);
    assert!((settings.mesh_far_m - far - (settings.impostor_start_m - impostor)).abs() < 1e-4 && (settings.mesh_far_m - far - (settings.mesh_reentry_m - reentry)).abs() < 1e-4);
    let tiny_view = super::cull::tree_lod_table(&settings, &fine, 30.0, 3.0);
    let h = settings.hysteresis;
    assert!(tiny_view[1][0] >= settings.d1_m * (1.0 + h) / (1.0 - h), "tier 1 keeps a band past the near tier");
    assert!(tiny_view[1][1] > tiny_view[1][0] * (1.0 + h), "tier 2 keeps a band");
    for (geo, lod) in tiny_view.iter().enumerate() {
        let geo_settings = settings.for_geo(&tiny_view, geo);
        assert_eq!(geo_settings.d1_m, settings.d1_m);
        assert_eq!(geo_settings.with_lod(*lod), geo_settings);
    }
}
