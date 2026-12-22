use super::*;
use crate::globe::{GlobeWorld, equip_camera};
use crate::planet_scene::add_vegetation;
use crate::height::PlanetConfig;
use crate::offscreen::{Frame, SKY_COLOUR, add_target, headless_app, pump, render_lock, spawn_view};
use crate::planet_lod::guard;
use crate::planet_sky::light::Quality;
use crate::planet_sky::sky::SkySun;
use crate::planet_veg::context::fixture;
use crate::planet_veg::grass;
use crate::planet_veg::grass::place_grass_chunk;
use crate::planet_veg::rock::place_rock_chunk;
use crate::planet_veg::tree::place_tree_chunk;
use crate::planet_veg::gpu::buffers::{GRASS_SLOTS, VegBounds, VegGpuConfig};
use crate::planet_veg::gpu::cull::{CullStats, CullView, GrassCullSettings, VegCullSettings, VegWitness, frustum_planes};
use crate::planet_veg::gpu::draw::VegDrawSet;
use crate::planet_veg::gpu::twin::{TwinBlade, TwinRock, TwinTree, cull_grass, cull_rocks, cull_trees};
use crate::planet_veg::trees_render::TreesWitness;
use crate::testkit::{cases, parse};
use bevy::render::render_resource::TextureFormat;
use jayzee_world::clock::WorldClock;
use jayzee_world::weather::Front;
use serde_json::Value;
use bevy::tasks::TaskPool;
use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;

const PUMP_LIMIT: usize = 4000;
const STABLE_FRAMES: usize = 4;
const TREE_RING_CHUNKS: usize = 1863;
const TREE_RING_PLACED: u32 = 9888;
const TREE_RING_RESIDENT: u32 = 4982;
const ROCK_RING_CHUNKS: usize = 416;
const ROCK_RING_PLACED: u32 = 103;
const GRASS_RING_CHUNKS: usize = 32;
const GRASS_RING_PLACED: u32 = 182_552;
const MESH_TIERS: u32 = 3;
const SECOND_POSE_M: f64 = 100.0;
const REFERENCE_TREE_RING_M: f64 = 680.0;
const REFERENCE_TREE_DROP_M: f64 = 744.0;
const PITCH_DOWN_DEG: f64 = 6.0;
const PLANE_NORMAL_TOLERANCE: f32 = 1e-4;
const PLANE_OFFSET_TOLERANCE_M: f32 = 0.05;
const GRASS_ROUNDING_M: f32 = 1e-3;
const MASK_ROUNDING_M: f64 = 0.01;

fn fixture_json(text: &'static str, cell: &'static OnceLock<Value>) -> &'static Value {
    cell.get_or_init(|| parse(text))
}

fn trees_fixture() -> &'static Value {
    static CELL: OnceLock<Value> = OnceLock::new();
    fixture_json(include_str!("../../../../../testdata/parity/spoint-planet-veg-placement.json"), &CELL)
}

fn rocks_fixture() -> &'static Value {
    static CELL: OnceLock<Value> = OnceLock::new();
    fixture_json(include_str!("../../../../../testdata/parity/spoint-planet-rock-placement.json"), &CELL)
}

fn grass_fixture() -> &'static Value {
    static CELL: OnceLock<Value> = OnceLock::new();
    fixture_json(include_str!("../../../../../testdata/parity/spoint-planet-grass-placement.json"), &CELL)
}

fn ring_keys(fixture: &Value) -> BTreeSet<u64> {
    cases(&fixture["ring"], "chunks").iter().map(|row| row[0].as_u64().unwrap()).collect()
}

fn v3(value: &Value) -> DVec3 {
    DVec3::from_slice(&value.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>())
}

fn player_world() -> DVec3 {
    v3(&trees_fixture()["thinning"]["playerWorld"])
}

fn planet() -> Arc<Planet> {
    static PLANET: OnceLock<Arc<Planet>> = OnceLock::new();
    PLANET.get_or_init(|| Arc::new(Planet::new(&fixture::planet_config()))).clone()
}

fn source() -> VegSource {
    VegSource { planet: planet(), seed: fixture::SEED, radius: fixture::RADIUS, hash: HashVersion::Integer, mask: None }
}

fn preset_globe() -> GlobeWorld {
    let config: PlanetConfig = fixture::planet_config();
    GlobeWorld { planet: planet(), seed: u64::from(fixture::SEED), radius: config.radius as f32, relief_scale: config.relief_scale, hash_version: config.hash, ..GlobeWorld::default() }
}

fn bare_stream() -> VegStream {
    VegStream::new(&VegStreamPlugin { source: source(), centre: DVec3::ZERO, anchor_dir: [0.0, 1.0, 0.0] })
}

fn along_north(position: DVec3, metres: f64) -> DVec3 {
    let up = position.normalize();
    let east = DVec3::Y.cross(up).normalize();
    let north = up.cross(east);
    let angle = metres / position.length();
    (up * angle.cos() + north * angle.sin()) * position.length()
}

fn ring_around(position: DVec3, radius_m: f64) -> BTreeSet<u64> {
    bare_stream().lattice.ring_around_dir(position.normalize().to_array(), radius_m).into_iter().map(|key| key as u64).collect()
}

fn within(position: DVec3, radius_m: f64, keys: &BTreeSet<u64>) -> BTreeSet<u64> {
    let stream = bare_stream();
    let (dir, limit) = (position.normalize(), chord_sq_within(radius_m, fixture::RADIUS));
    keys.iter().copied().filter(|key| (DVec3::from(stream.lattice.chunk_centre_dir(*key as f64)) - dir).length_squared() <= limit).collect()
}

fn refocus_now(stream: &mut VegStream, position: DVec3, store: &mut VegStore) {
    let plans = plan_rings(&stream.lattice, position.normalize().to_array(), stream.kinds.each_ref().map(KindStream::streamed_keys));
    stream.kinds.iter_mut().zip(plans).for_each(|(kind, plan)| kind.replan(plan));
    while stream.kinds.iter().any(|kind| !kind.dropping.is_empty()) {
        let mut work = StreamWork::default();
        stream.drop_due(&mut work, store, &WorkSlice::open(1, STREAM_SLICE));
        assert!(work.dropped <= DROPS_PER_FRAME);
    }
}

#[test]
fn the_shore_ring_streams_beside_the_rocks_and_hides_its_own_records() {
    let mut stream = bare_stream().with_shore();
    let position = player_world();
    let dir = position.normalize().to_array();
    let plan = plan_shore(&stream.lattice, dir, Vec::new());
    let rocks = plan_ring(&stream.lattice, dir, RINGS[VegKind::Rock.index()], std::iter::empty());
    assert_eq!(plan.ring.iter().map(|key| plain_key(*key)).collect::<Vec<_>>(), rocks.ring);
    assert!(plan.ring.iter().all(|key| is_shore(*key)));
    let moved = plan_shore(&stream.lattice, along_north(position, 2000.0).normalize().to_array(), plan.ring.clone());
    assert_eq!(moved.dropped.iter().collect::<BTreeSet<_>>(), plan.ring.iter().collect::<BTreeSet<_>>());
    let mut store = VegStore::new(&VegGpuConfig::default().with_life());
    let key = plan.ring[0];
    stream.set_hidden(&mut store, VegKind::Rock, key, 3, true);
    stream.set_hidden(&mut store, VegKind::Rock, plain_key(key), 5, true);
    assert_eq!(stream.shore.as_ref().unwrap().hidden.get(&key), Some(&BTreeSet::from([3])));
    assert_eq!(stream.kinds[VegKind::Rock.index()].hidden.get(&plain_key(key)), Some(&BTreeSet::from([5])));
    assert!(bare_stream().shore.is_none());
}

fn loaded_keys(stream: &VegStream, kind: VegKind) -> BTreeSet<u64> {
    stream.kinds[kind.index()].loaded.keys().copied().collect()
}

#[test]
fn the_rings_are_the_reference_load_and_drop_radii() {
    assert_eq!(RINGS, [Ring { load_m: 680.0, drop_m: 744.0 }, Ring { load_m: 360.0, drop_m: 424.0 }, Ring { load_m: 88.0, drop_m: 104.0 }]);
    assert_eq!(RINGS[VegKind::Tree.index()].load_m, trees_fixture()["ring"]["radiusM"].as_f64().unwrap());
    assert_eq!(RINGS[VegKind::Grass.index()].load_m, grass_fixture()["ring"]["radiusM"].as_f64().unwrap());
    assert_eq!(RINGS[VegKind::Rock.index()].load_m - RING_MARGIN_M, rocks_fixture()["ring"]["radiusM"].as_f64().unwrap());
}

#[test]
fn chunks_stay_until_they_pass_the_drop_radius() {
    let mut stream = bare_stream();
    let mut store = VegStore::new(&VegGpuConfig::default());
    let first = player_world();
    refocus_now(&mut stream, first, &mut store);
    let trees = &mut stream.kinds[VegKind::Tree.index()];
    let first_ring: BTreeSet<u64> = trees.ring.iter().copied().collect();
    first_ring.iter().for_each(|key| {
        trees.loaded.insert(*key, None);
    });
    let near = along_north(first, 2.0 * CHUNK_M);
    refocus_now(&mut stream, near, &mut store);
    let kept = loaded_keys(&stream, VegKind::Tree);
    let beyond_ring: BTreeSet<u64> = first_ring.difference(&ring_around(near, RINGS[0].load_m)).copied().collect();
    assert!(!beyond_ring.is_empty());
    assert_eq!(kept, within(near, RINGS[0].drop_m, &first_ring));
    assert!(beyond_ring.is_subset(&kept), "chunks past the ring but inside the drop radius stay loaded");
    let far = along_north(first, 4.0 * DROP_MARGIN_M);
    refocus_now(&mut stream, far, &mut store);
    assert_eq!(loaded_keys(&stream, VegKind::Tree), within(far, RINGS[0].drop_m, &first_ring));
    assert!(loaded_keys(&stream, VegKind::Tree).len() < kept.len());
}

#[test]
fn a_refocus_spreads_its_ring_work_over_frames_under_the_budgets() {
    AsyncComputeTaskPool::get_or_init(TaskPool::new);
    let mut stream = bare_stream();
    let mut store = VegStore::new(&VegGpuConfig::default());
    let (first, near) = (player_world(), along_north(player_world(), 2.0 * CHUNK_M));
    let streamed = RINGS.map(|ring| ring_around(first, ring.drop_m + DROP_MARGIN_M).union(&ring_around(near, ring.load_m)).copied().collect::<BTreeSet<u64>>());
    for (kind, keys) in stream.kinds.iter_mut().zip(&streamed) {
        kind.loaded.extend(keys.iter().map(|key| (*key, None)));
    }
    let kept: usize = RINGS.iter().zip(&streamed).map(|(ring, keys)| within(near, ring.drop_m, keys).len()).sum();
    let dropped_total = streamed.iter().map(BTreeSet::len).sum::<usize>() - kept;
    let settled = |stream: &VegStream| stream.focus.is_some() && stream.stats(Default::default()).tasks_in_flight == 0 && stream.stats(Default::default()).queued_chunks == [0; 3] && stream.kinds.iter().all(|kind| kind.dropping.is_empty());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut busy = Vec::new();
    while !settled(&stream) {
        assert!(std::time::Instant::now() < deadline, "the refocus did not finish");
        busy.extend(Some(stream.advance(near, &mut store, 1).0).filter(|work| *work != StreamWork::default()));
    }
    assert!(busy.iter().all(|work| work.spawned <= SPAWNS_PER_FRAME && work.dropped <= DROPS_PER_FRAME && work.finished <= FINISHES_PER_FRAME), "{busy:?}");
    assert_eq!(busy.iter().map(|work| work.dropped).sum::<usize>(), dropped_total);
    assert!(dropped_total > DROPS_PER_FRAME && busy.iter().filter(|work| work.dropped > 0).count() >= dropped_total.div_ceil(DROPS_PER_FRAME));
    assert_eq!(busy.iter().map(|work| work.spawned).sum::<usize>(), busy.iter().map(|work| work.finished).sum::<usize>());
    assert_eq!(stream.kinds.iter().map(|kind| kind.loaded.len()).sum::<usize>(), kept + busy.iter().map(|work| work.spawned).sum::<usize>());
}

#[test]
fn a_still_camera_fills_the_rings_with_more_tasks_in_flight_under_scaled_caps() {
    AsyncComputeTaskPool::get_or_init(TaskPool::new);
    let first_spawn = |scale: usize| {
        let mut stream = bare_stream();
        stream.slice = std::time::Duration::MAX;
        let mut store = VegStore::new(&VegGpuConfig::default());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            assert!(std::time::Instant::now() < deadline, "the first ring plan never arrived");
            let (work, caps) = stream.advance(player_world(), &mut store, scale);
            assert_eq!(caps, StreamWork::caps(scale));
            assert!(work.within(&caps), "{work:?} under {caps:?}");
            if work.spawned > 0 {
                return (work.spawned, stream.task_room(scale));
            }
        }
    };
    let (moving, moving_room) = first_spawn(1);
    let (still, still_room) = first_spawn(STILL_SCALE);
    assert_eq!(moving, SPAWNS_PER_FRAME.min(moving_room));
    assert_eq!(still, StreamWork::caps(STILL_SCALE).spawned.min(still_room));
    assert!(still > moving && still_room <= MAX_VEG_TASKS_IN_FLIGHT, "still camera spawned {still} (room {still_room}), moving {moving} (room {moving_room})");
}

#[test]
fn the_chunk_tables_hold_every_chunk_inside_the_drop_rings() {
    let config = VegGpuConfig::default();
    for (kind, ring) in VegKind::ALL.into_iter().zip(RINGS) {
        let inside = ring_around(player_world(), ring.drop_m + CHUNK_M).len();
        assert!(inside <= config.chunk_slots[kind.index()] as usize, "{kind:?}: {inside} chunks within {} m, {} slots", ring.drop_m + CHUNK_M, config.chunk_slots[kind.index()]);
    }
}

#[test]
fn the_wind_chart_is_fixed_to_the_planet() {
    let stream = bare_stream();
    let blade = DVec3::new(120.0, fixture::RADIUS + 40.0, -75.0);
    let wind_at = |eye: DVec3| {
        let look = stream.wind.look(eye, GrassLook::default());
        let to_blade = (blade - eye).as_vec3();
        look.wind_origin + Vec2::new(to_blade.dot(look.wind_axis_x), to_blade.dot(look.wind_axis_z))
    };
    let expected = stream.wind.look(blade, GrassLook::default()).wind_origin;
    assert!(expected.length() > 100.0);
    for eye in [DVec3::new(100.0, fixture::RADIUS + 2.0, -60.0), DVec3::new(-300.0, fixture::RADIUS + 1.0, 250.0)] {
        let got = wind_at(eye);
        assert!((got - expected).length() < 1e-2, "wind position {got} for eye {eye}, expected {expected}");
    }
}

fn wind_app(now: WorldClockNow) -> App {
    let mut app = App::new();
    app.init_resource::<Time>().init_resource::<VegEnvironment>().insert_resource(FloatingOrigin { position: player_world() }).insert_resource(bare_stream()).insert_resource(now);
    app.world_mut().spawn((Transform::IDENTITY, VegCamera));
    app.add_systems(Update, follow_world_wind);
    app
}

#[test]
fn the_plants_follow_the_world_clock_and_stand_at_its_start_when_frozen() {
    let now = WorldClockNow { clock: WorldClock { seed: 3, tick: 16 * 3600 * 1000 + 8 }, fraction: 0.5, front: Front::steady(3) };
    let mut app = wind_app(now);
    app.update();
    let blown = *app.world().resource::<VegEnvironment>();
    assert_eq!((blown.whole_s, blown.time_s), (3_600_000.0, 0.53125));
    assert_eq!(blown.wind_strength, wind_strength(&now, player_world()) as f32);
    let mut still = wind_app(WorldClockNow::default());
    still.insert_resource(FrozenAnimation);
    still.update();
    assert_eq!(*still.world().resource::<VegEnvironment>(), VegEnvironment::default());
}

#[test]
fn a_storm_blows_the_plants_harder_and_gusts_change_the_strength() {
    let strengths = |front: u8| -> Vec<f64> { (0..200).map(|n| wind_strength(&WorldClockNow { clock: WorldClock { seed: 3, tick: n * 40 }, fraction: 0.0, front: Front::steady(front) }, player_world())).collect() };
    let (fair, storm) = (strengths(0), strengths(3));
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
    assert!((mean(&fair) - 1.0).abs() < 0.25 && mean(&storm) > mean(&fair) * 1.2, "fair {} storm {}", mean(&fair), mean(&storm));
    let (low, high) = fair.iter().fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(*v), high.max(*v)));
    assert!(high - low > 0.2, "no gusts: {low} to {high}");
}

#[test]
fn records_keep_the_reference_rank_and_rotation_order() {
    for q in [0.05_f32, 0.3, 1.0] {
        let record = grass_record(&GrassBlade { q, pos: [0.0; 3], scale: 1.0, yaw: 0.0, normal: [0.0, 1.0, 0.0], tint: 0.0, wind_phase: 0.0, shadow: 1.0, ground: [0.0; 3] });
        assert!((grass::FULL_R_M as f32 / record.rank + grass::FADE_M as f32 - grass::grass_blade_edge_m(q)).abs() < 1e-4);
    }
    let tilt = Quat::from_rotation_x(0.3);
    let rock = RockInstance { pos: [0.0; 3], rock_type: 2, scale: 1.0, yaw: 1.1, squash: 1.0, variant: 0.0, normal: [0.0, 1.0, 0.0], tilt_quat: tilt.to_array(), rock_id: 0 };
    let rotation = Quat::from_array(rock_record(&rock).rotation);
    assert!(rotation.mul_vec3(Vec3::X).distance(tilt.mul_vec3(Quat::from_rotation_y(1.1).mul_vec3(Vec3::X))) < 1e-6);
}

struct Census {
    app: App,
    camera: Entity,
    peak: StreamWork,
}

impl Census {
    fn new() -> Self {
        guard::mark_main_thread();
        let mut app = headless_app();
        add_vegetation(&mut app, &preset_globe());
        app.insert_resource(Quality::default()).init_resource::<SkySun>().add_systems(Update, equip_camera);
        app.finish();
        app.cleanup();
        let target = add_target(&mut app, TextureFormat::Rgba8UnormSrgb);
        let player = player_world();
        let frame = Frame::above(player.normalize(), player.length(), 0.0, PITCH_DOWN_DEG);
        spawn_view(&mut app, &target, SKY_COLOUR, &frame, 1.0);
        let camera = app.world_mut().query_filtered::<Entity, With<Camera3d>>().single(app.world()).unwrap();
        app.world().resource::<VegWitness>().readback.store(true, Ordering::SeqCst);
        let mut census = Self { app, camera, peak: StreamWork::default() };
        census.place(player);
        census
    }

    fn place(&mut self, position: DVec3) {
        let mut transform = self.app.world_mut().get_mut::<Transform>(self.camera).unwrap();
        transform.translation = position.as_vec3();
    }

    fn entities(&mut self) -> usize {
        self.app.world_mut().query::<Entity>().iter(self.app.world()).count()
    }

    fn assets_ready(&mut self) -> bool {
        let witness = self.app.world().resource::<TreesWitness>().clone();
        assert!(witness.refusal.lock().unwrap().is_none(), "{:?}", witness.refusal.lock().unwrap());
        let draw_sets = self.app.world_mut().query::<&VegDrawSet>().iter(self.app.world()).count();
        witness.loaded.load(Ordering::SeqCst) && witness.baked.load(Ordering::SeqCst) && draw_sets == expected_draw_sets(self.app.world().resource::<VegGpuConfig>())
    }

    fn streamed(&self) -> bool {
        let stats = self.app.world().resource::<VegStreamStats>();
        let store = self.app.world().resource::<VegStore>();
        self.app.world().resource::<VegStream>().focus.is_some() && stats.tasks_in_flight == 0 && stats.queued_chunks == [0; 3] && VegKind::ALL.iter().all(|kind| store.pending_bytes(*kind) == 0)
    }

    fn pump(&mut self) {
        pump(&mut self.app);
        let VegStreamStats { work, caps, .. } = *self.app.world().resource::<VegStreamStats>();
        assert!(work.within(&caps) && caps.within(&StreamWork::caps(STILL_SCALE)), "{work:?} in one frame under {caps:?}");
        self.peak = StreamWork { spawned: self.peak.spawned.max(work.spawned), dropped: self.peak.dropped.max(work.dropped), finished: self.peak.finished.max(work.finished) };
    }

    fn settle(&mut self, label: &str) -> CullStats {
        let entities = (0..PUMP_LIMIT).find_map(|_| {
            self.pump();
            self.assets_ready().then(|| self.entities())
        });
        let entities = entities.unwrap_or_else(|| panic!("{label}: the vegetation assets did not load in {PUMP_LIMIT} frames"));
        let mut seen = Vec::new();
        for _ in 0..PUMP_LIMIT {
            self.pump();
            assert_eq!(self.entities(), entities, "{label}: streaming changed the entity count");
            let stats = self.app.world().resource::<VegWitness>().latest_stats();
            seen.push(stats.filter(|_| self.streamed()));
            if seen.len() >= STABLE_FRAMES && seen[seen.len() - STABLE_FRAMES..].windows(2).all(|pair| pair[0].is_some() && pair[0] == pair[1]) {
                return seen.last().unwrap().unwrap();
            }
        }
        panic!("{label}: streaming did not settle in {PUMP_LIMIT} frames: {:?}", self.app.world().resource::<VegStreamStats>());
    }

    fn stream(&self) -> &VegStream {
        self.app.world().resource::<VegStream>()
    }

    fn twin(&self) -> Twin {
        let world = self.app.world();
        let (store, config, settings, bounds) = (world.resource::<VegStore>(), world.resource::<VegGpuConfig>(), world.resource::<VegCullSettings>(), world.resource::<VegBounds>());
        let view = world.resource::<VegWitness>().latest_view().expect("the cull saw a view");
        let origin = world.resource::<FloatingOrigin>();
        let chunks = VegKind::ALL.map(|kind| store.table(kind).records(origin));
        let planet = planet();
        let ctx = PlacementContext::new(&planet, fixture::SEED, fixture::RADIUS, HashVersion::Integer);
        let resident = |kind: VegKind| self.stream().kinds[kind.index()].loaded.iter().filter_map(|(key, chunk)| chunk.map(|chunk| (*key, chunk.packed()))).collect::<Vec<_>>();
        let trees: Vec<_> = resident(VegKind::Tree).into_iter().flat_map(|(key, chunk)| place_tree_chunk(&ctx, key).iter().map(move |tree| TwinTree { record: tree_record(tree), chunk }).collect::<Vec<_>>()).collect();
        let rocks: Vec<_> = resident(VegKind::Rock).into_iter().flat_map(|(key, chunk)| place_rock_chunk(&ctx, key).iter().map(move |rock| TwinRock { record: rock_record(rock), chunk }).collect::<Vec<_>>()).collect();
        let blades: Vec<_> = resident(VegKind::Grass).into_iter().flat_map(|(key, chunk)| place_grass_chunk(&ctx, key).iter().map(move |blade| TwinBlade { record: grass_record(blade), chunk }).collect::<Vec<_>>()).collect();
        let lod = self.app.get_sub_app(bevy::render::RenderApp).and_then(|render| render.world().get_resource::<crate::planet_veg::gpu::buffers::VegGpu>()).map_or_else(Vec::new, |gpu| gpu.tree_lod_table.clone());
        let first = cull_trees(&trees, &chunks[0], &bounds.tree_geometry, config, &settings.tree, &lod, &view, &vec![0; trees.len()]);
        let trees = cull_trees(&trees, &chunks[0], &bounds.tree_geometry, config, &settings.tree, &lod, &view, &first.states);
        let first_rocks = cull_rocks(&rocks, &chunks[1], &bounds.rock_kind, config, &settings.rock, &view, &vec![0; rocks.len()]);
        let rocks = cull_rocks(&rocks, &chunks[1], &bounds.rock_kind, config, &settings.rock, &view, &first_rocks.states);
        let grass_with = |nudge_m: f32| {
            let grass = GrassCullSettings { near_m: settings.grass.near_m + nudge_m, fade_m: settings.grass.fade_m + nudge_m, edge_cap_m: settings.grass.edge_cap_m + nudge_m, ..settings.grass };
            let view = CullView { planes: view.planes.map(|plane| plane + Vec4::W * nudge_m), ..view };
            cull_grass(&blades, &chunks[2], &grass, &view)
        };
        let grass = grass_with(0.0);
        let overflow = trees.overflow_for(config, VegKind::Tree) + rocks.overflow_for(config, VegKind::Rock) + grass.overflow_for(config, VegKind::Grass);
        let exact = CullStats { overflow, rock_visible: rocks.stats.rock_visible, grass_near: grass.stats.grass_near, grass_mid: grass.stats.grass_mid, ..trees.stats };
        Twin { exact, grass_low: grass_with(-GRASS_ROUNDING_M).stats, grass_high: grass_with(GRASS_ROUNDING_M).stats }
    }

    fn assert_planes_follow_the_camera(&mut self) {
        let view = self.app.world().resource::<VegWitness>().latest_view().unwrap();
        let (transform, camera) = self.app.world_mut().query::<(&GlobalTransform, &Camera)>().get(self.app.world(), self.camera).unwrap();
        let eye_relative = frustum_planes(camera.clip_from_view() * Mat4::from_quat(transform.rotation().inverse()));
        assert_eq!(view.eye, transform.translation());
        for (got, want) in view.planes.iter().zip(eye_relative) {
            assert!((got.truncate() - want.truncate()).length() < PLANE_NORMAL_TOLERANCE && (got.w - want.w).abs() < PLANE_OFFSET_TOLERANCE_M, "cull plane {got} against the eye-relative plane {want}");
        }
    }
}

struct Twin {
    exact: CullStats,
    grass_low: CullStats,
    grass_high: CullStats,
}

impl Twin {
    fn assert_matches(&self, gpu: &CullStats) {
        let without_grass = |stats: &CullStats| CullStats { grass_near: 0, grass_mid: 0, ..*stats };
        assert_eq!(without_grass(gpu), without_grass(&self.exact), "trees and rocks against the twin");
        let total = |stats: &CullStats| stats.grass_near + stats.grass_mid;
        assert!((self.grass_low.grass_near..=self.grass_high.grass_near).contains(&gpu.grass_near), "grass near {gpu:?} outside {:?} to {:?}", self.grass_low, self.grass_high);
        assert!((total(&self.grass_low)..=total(&self.grass_high)).contains(&total(gpu)), "grass drawn {gpu:?} outside {:?} to {:?}", self.grass_low, self.grass_high);
        eprintln!("grass twin exact {:?}, within {GRASS_ROUNDING_M} m of a threshold {:?} to {:?}", self.exact, (self.grass_low.grass_near, self.grass_low.grass_mid), (self.grass_high.grass_near, self.grass_high.grass_mid));
    }
}

fn expected_draw_sets(config: &VegGpuConfig) -> usize {
    (config.tree_geo_count() + 1 + config.rock_kinds + 1) as usize
}

fn draw_slots(config: &VegGpuConfig) -> u32 {
    config.tree_geo_count() * MESH_TIERS + 1 + config.rock_kinds + GRASS_SLOTS
}

#[test]
fn the_forest_census_streams_the_reference_rings_onto_the_gpu() {
    let _serial = render_lock();
    let mut census = Census::new();
    let stats = census.settle("the anchor pose");
    assert_eq!(guard::builds_on_main_thread(), 0);
    let entities = census.entities();
    let player = player_world();
    let stream = census.stream();
    assert_eq!(loaded_keys(stream, VegKind::Tree), ring_keys(trees_fixture()));
    assert_eq!(loaded_keys(stream, VegKind::Tree).len(), TREE_RING_CHUNKS);
    assert_eq!(loaded_keys(stream, VegKind::Rock), ring_around(player, RINGS[1].load_m));
    assert!(ring_keys(rocks_fixture()).is_subset(&loaded_keys(stream, VegKind::Rock)) && ring_keys(rocks_fixture()).len() == ROCK_RING_CHUNKS);
    assert_eq!(loaded_keys(stream, VegKind::Grass), ring_keys(grass_fixture()));
    assert_eq!(loaded_keys(stream, VegKind::Grass).len(), GRASS_RING_CHUNKS);
    let store = census.app.world().resource::<VegStore>();
    let rock_kind = &stream.kinds[VegKind::Rock.index()];
    eprintln!("census: rock records in the 360 m ring {}", store.resident_records(VegKind::Rock));
    let rocks_in_fixture_ring: u32 = ring_keys(rocks_fixture()).iter().filter_map(|key| rock_kind.loaded[key]).filter_map(|chunk| store.chunk_range(chunk)).map(|(_, len)| len).sum();
    assert_eq!((store.resident_records(VegKind::Tree), rocks_in_fixture_ring, store.resident_records(VegKind::Grass)), (TREE_RING_PLACED, ROCK_RING_PLACED, GRASS_RING_PLACED));
    assert_eq!(census.app.world().resource::<VegStreamStats>().refused_chunks, 0);
    assert_eq!(stats.tree_resident, TREE_RING_RESIDENT);
    assert_eq!(stats.overflow, 0);
    census.assert_planes_follow_the_camera();
    census.twin().assert_matches(&stats);
    assert!(stats.tree_mesh + stats.tree_impostor > 0 && stats.rock_visible > 0 && stats.grass_near + stats.grass_mid > 0, "{stats:?}");
    let draws = census.app.world().resource::<VegWitness>().draws();
    assert!(draws > 0 && draws <= draw_slots(census.app.world().resource::<VegGpuConfig>()), "{draws} draws");
    let first_trees = loaded_keys(census.stream(), VegKind::Tree);
    let second = along_north(player, SECOND_POSE_M);
    census.place(second);
    let moved = census.settle("the second pose");
    assert_eq!(census.entities(), entities);
    assert_eq!(moved.overflow, 0);
    let ring = ring_around(second, REFERENCE_TREE_RING_M);
    assert_eq!(loaded_keys(census.stream(), VegKind::Tree), ring.union(&within(second, REFERENCE_TREE_DROP_M, &first_trees)).copied().collect());
    assert_ne!(moved, stats);
    let task_room = census.stream().task_room(1);
    assert!(census.peak.spawned >= SPAWNS_PER_FRAME.min(task_room), "the spawn budget was never exercised: {:?}", census.peak);
    assert!(census.peak.dropped > 0 && census.peak.finished > 0, "{:?}", census.peak);
    let store = census.app.world().resource::<VegStore>();
    let resident = VegKind::ALL.map(|kind| store.resident_records(kind));
    eprintln!("census: anchor {stats:?}, draws {draws}, entities {entities}, second pose {moved:?}, records {resident:?}, stream {:?}", census.app.world().resource::<VegStreamStats>());
}

#[test]
fn a_placed_chunk_survives_the_worker_encoding_bit_for_bit() {
    let records = [TreeRecord { local_position: [1.5, -2.25, 3.0], ..TreeRecord::default() }, TreeRecord { local_position: [-7.0, 0.5, 12.0], ..TreeRecord::default() }];
    let mut encoded = EncodedRecords::new(&records);
    encoded.classes = vec![(3, 2), (9, 1)];
    encoded.extents = vec![(3, crate::planet_veg::gpu::buffers::LocalExtent { centre: Vec3::new(0.25, 1.0, -4.0), radius: 6.5, max_scale: 1.25, max_width_key: 0.75 })];
    let chunk = PlacedChunk { anchor: DVec3::new(123_456.789, -98.5, 6.25e4), rotation: Quat::from_rotation_y(0.7), records: encoded };
    let bytes = encode_placed(&chunk);
    let decoded = decode_placed(&bytes).expect("a whole chunk decodes");
    assert_eq!(decoded.anchor.to_array().map(f64::to_bits), chunk.anchor.to_array().map(f64::to_bits));
    assert_eq!(decoded.rotation.to_array().map(f32::to_bits), chunk.rotation.to_array().map(f32::to_bits));
    assert_eq!((decoded.records.kind, &decoded.records.bytes, &decoded.records.classes), (chunk.records.kind, &chunk.records.bytes, &chunk.records.classes));
    assert_eq!(encode_placed(&decoded), bytes);
    assert!(decode_placed(&bytes[..bytes.len() - 1]).is_none());
}

fn record_positions(chunk: &PlacedChunk) -> Vec<DVec3> {
    let axes = Quat::from_array(chunk.rotation.to_array()).as_dquat();
    let stride = chunk.records.kind.record_bytes();
    chunk
        .records
        .bytes
        .chunks_exact(stride)
        .map(|record| {
            let value = |at: usize| f64::from(f32::from_le_bytes(record[at * 4..at * 4 + 4].try_into().unwrap()));
            chunk.anchor + axes * DVec3::new(value(0), value(1), value(2))
        })
        .collect()
}

fn removed_and_kept(bare: &VegSource, mask: VegMask, kind: VegKind, keys: &BTreeSet<u64>) -> (usize, usize) {
    let masked = VegSource { mask: Some(mask), ..bare.clone() };
    let (mut removed, mut kept) = (0, 0);
    for &key in keys {
        let all = bevy::tasks::block_on(place_chunk(bare, kind, key));
        let left = bevy::tasks::block_on(place_chunk(&masked, kind, key));
        let mut remaining = left.records.bytes.chunks_exact(kind.record_bytes()).peekable();
        for (at, record) in record_positions(&all).iter().zip(all.records.bytes.chunks_exact(kind.record_bytes())) {
            let past = mask.plot.outside_m(at.to_array(), bare.radius) - mask.margin_m;
            if remaining.next_if(|next| *next == record).is_some() {
                assert!(past > -MASK_ROUNDING_M, "a {kind:?} of chunk {key} stands {past} m past the edge of the mask");
                kept += 1;
            } else {
                assert!(past < MASK_ROUNDING_M, "a {kind:?} of chunk {key} is gone or changed {past} m past the edge of the mask");
                removed += 1;
            }
        }
        assert!(remaining.next().is_none(), "{kind:?} chunk {key} holds a record the bare planet lacks");
    }
    (removed, kept)
}

#[test]
fn no_plant_stands_on_the_map_and_every_plant_beyond_it_is_unchanged() {
    let globe = crate::map_place::globe();
    let masked = globe.veg_stream_plugin().source;
    let mask = masked.mask.expect("the map's globe masks its plants");
    let bare = VegSource { mask: None, ..masked };
    let side = crate::map_place::MAP_SIDE_M as f32;
    let middle = crate::map_place::origin(&globe);
    let south = middle + crate::map_place::map_to_origin([side; 2]).transform_point(Vec3::new(side / 2.0, 0.0, side)).as_dvec3();
    let lattice = VegStream::new(&globe.veg_stream_plugin()).lattice;
    assert!(fits(&lattice), "the shore has no keys of its own on this planet");
    let around = |reach: f64| -> BTreeSet<u64> { [south, middle].iter().flat_map(|at| lattice.ring_around_dir(at.normalize().to_array(), reach)).map(|key| key as u64).collect() };
    for (kind, reach) in [(VegKind::Tree, 240.0), (VegKind::Rock, 240.0), (VegKind::Grass, 60.0)] {
        assert_eq!(removed_and_kept(&bare, mask, kind, &around(reach)), (0, 0), "{kind:?} grows around the map, so its globe may not leave inland plants out");
    }
    assert!(!globe.grows_inland);
    let shore = around(240.0).into_iter().map(|key| key | SHORE_KEY).collect();
    let (removed, kept) = removed_and_kept(&bare, mask, VegKind::Rock, &shore);
    assert!(removed > 0 && kept > 0, "shore plants: {removed} removed, {kept} kept");
}

#[test]
fn a_scene_without_inland_plants_plans_and_builds_shore_chunks_only() {
    AsyncComputeTaskPool::get_or_init(TaskPool::new);
    let config = VegGpuConfig::default().shore_only().with_life();
    let globe = crate::map_place::globe();
    let eye = crate::map_place::origin(&globe);
    let mut stream = VegStream { inland: false, ..VegStream::new(&globe.veg_stream_plugin()).with_shore() };
    let mut store = VegStore::new(&config);
    let planned = (0..PUMP_LIMIT).any(|_| {
        stream.advance(eye, &mut store, 1);
        std::thread::sleep(Duration::from_millis(1));
        stream.planning.is_none()
    });
    assert!(planned, "the rings were never planned");
    assert!(stream.kinds.iter().all(|kind| kind.ring.is_empty() && kind.building.is_empty() && kind.loaded.is_empty()), "an inland chunk was asked for");
    assert!(stream.shore.as_ref().is_some_and(|shore| !shore.ring.is_empty()), "the shore ring is empty");
}

#[test]
fn a_mask_in_the_forest_clears_every_kind_inside_it_and_leaves_the_rest_unchanged() {
    let player = player_world();
    let up = player.normalize();
    let right = DVec3::Y.cross(up).normalize();
    for (kind, half_m, reach) in [(VegKind::Tree, 60.0, 160.0), (VegKind::Rock, 150.0, 260.0), (VegKind::Grass, 20.0, 60.0)] {
        let plot = Plot { up: up.to_array(), right: right.to_array(), back: right.cross(up).to_array(), half_m: [half_m; 2] };
        let (removed, kept) = removed_and_kept(&source(), VegMask { plot, margin_m: 1.5 }, kind, &ring_around(player, reach));
        assert!(removed > 0 && kept > 0, "{kind:?}: {removed} removed, {kept} kept");
    }
}
