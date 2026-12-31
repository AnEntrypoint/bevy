use super::collider::{Bed, open_block};
use super::draw::{Patches, SandPatch, draw_sand};
use super::lids::{LID_ENTRIES, LidLook, LidMaterialPlugin, lid_cells, lid_source, wear_lids};
use super::material::{SPLICES, SandArrivals, SandFrame, SandLook, SandMaterial, SandMaterialPlugin, SandWarm, dress, mesh_asset};
use super::pools::PoolSurface;
use super::relief::{Rect, Relief, Sheet};
use super::surface::{Plot, SandMesh, kept_divisions, sand_mesh, wanted_divisions};
use super::*;
use crate::height::climate::HpfFaces;
use crate::offscreen::{FOV_Y, Frame, HEIGHT, SKY_COLOUR, SKY_TEXEL, WIDTH, add_target, capture, headless_app, mean_change, render_lock, spawn_view, texel, write_png};
use crate::planet_living::chart::Fine;
use crate::planet_living::ground::PlanetGround;
use crate::planet_living::tools::{Aim, Tool};
use crate::planet_lod::atlas::{InstanceTable, NO_LAYER, TEXELS_PER_CORNER};
use crate::planet_lod::collider::{Lattice, finish_collider, sample_field};
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_lod::patch::{CORNER_COUNT, PatchRow, SIDE, build_patch_sliced, mesh_from_row, patch_indices};
use crate::planet_lod::quadtree::select_leaves;
use crate::planet_lod::stream::shipped_climate;
use crate::planet_lod::atlas_render::AIR_BINDING;
use crate::planet_material::layers::{Layers, build_images, decode_layers};
use crate::planet_material::terrain::{TerrainFrame, TerrainMaterial, TerrainMaterialHandle, TerrainPipelinePlugin, terrain_text};
use crate::planet_sky::light::Sun;
use crate::planet_water::surface::{WaterFrame, WaterMaterialHandle, WaterParams, WaterParamsBuffer, WaterPipelinePlugin, build_water, framed, water_mesh_asset};
use crate::planet_water::world_clock::WorldClockNow;
use avian3d::prelude::Collider;
use bevy::asset::RenderAssetUsages;
use bevy::asset::uuid::Uuid;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::DVec3;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{ShaderType, TextureFormat};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::{Shader, ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal, ValidateShader};
use bevy::tasks::block_on;
use jayzee_world::sand::{CELL_MM, CHUNK_CELLS};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use std::path::{Path, PathBuf};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::OnceLock;

const RADIUS: f64 = 63_600.0;
const CHART: Chart = Chart { centre: DVec3::ZERO, radius_m: RADIUS };
const HERE: Place = Place { face: 0, u: 40_003_000, v: 52_001_000 };

struct Level(i32);

impl Ground for Level {
    fn height_mm(&self, _: Place) -> i32 {
        self.0
    }
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as i32
    }
}

fn dug_at(ground: &dyn Ground, places: &[Place]) -> Sand {
    let mut sand = Sand::new();
    for place in places {
        sand.dig(ground, *place, 900, 700);
    }
    sand
}

fn sheets(sand: &Sand) -> Vec<(ChunkKey, Option<Sheet>)> {
    sand.chunks().map(|(key, chunk)| (*key, Sheet::of(chunk))).collect()
}

fn settled(sand: &Sand) -> Relief {
    let mut relief = Relief::default();
    relief.aim(sheets(sand), 0.1);
    relief.land(0.0);
    relief.finish(1.0);
    relief
}

fn key_at(place: Place, level: u8) -> NodeKey {
    let cell = |mm: i32| (f64::from(mm) / (std::f64::consts::FRAC_PI_2 * RADIUS * 1000.0) * f64::from(1u32 << level)) as u32;
    NodeKey { face: place.face, level, x: cell(place.u), y: cell(place.v) }
}

fn made_up_row(key: NodeKey) -> PatchRow {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let origin = key.centre_dir() * RADIUS;
    let mut row = Vec::with_capacity(CORNER_COUNT * TEXELS_PER_CORNER);
    for corner in 0..CORNER_COUNT {
        let dir = key.dir((corner % 10) as f64 / 9.0, (corner / 10) as f64 / 9.0);
        let height = f64::from(dice.below(900)) / 1000.0;
        let at = |height: f64| (dir * (RADIUS + height) - origin).as_vec3().to_array();
        let tilt = DVec3::new(f64::from(dice.below(200)) / 1000.0, f64::from(dice.below(200)) / 1000.0, 0.1);
        let normal = (dir + tilt).normalize().as_vec3().to_array();
        let four = |[x, y, z]: [f32; 3], w: f32| [x, y, z, w];
        row.extend([four(at(height), height as f32), four(at(height - 3.0), 0.4), four(normal, 0.6), four(dir.as_vec3().to_array(), 0.02)]);
    }
    PatchRow { origin, row, min_elevation: 0.0, max_elevation: 1.0 }
}

fn middle_of(key: NodeKey) -> Place {
    let rect = Plot::of(key, RADIUS).rect();
    let half = |axis: usize| ((rect.low[axis] + rect.high[axis]) / 2.0) as i32;
    Place { face: key.face, u: half(0), v: half(1) }
}

#[test]
fn the_drawn_sand_equals_the_authoritative_sand_everywhere_also_across_chunk_and_face_edges() {
    let edge = Place { u: 1_250 * CHUNK_MM, v: 1_625 * CHUNK_MM, ..HERE };
    let face_edge = Place { u: 300, ..HERE };
    let sand = dug_at(&Level(2_000), &[edge, face_edge]);
    assert!(sand.chunks().count() >= 5, "the first hole lies in four chunks");
    let relief = settled(&sand);
    let mut dice = Dice(77);
    let mut moved = 0;
    for around in [edge, face_edge] {
        for _ in 0..20_000 {
            let place = around.moved(dice.below(5_000) - 2_500, dice.below(5_000) - 2_500);
            let drawn = relief.after().delta_mm(place.face, f64::from(place.u), f64::from(place.v));
            assert_eq!((drawn + 0.5).floor() as i32, sand.delta_mm(place), "{place:?}");
            moved += usize::from(sand.delta_mm(place) != 0);
        }
    }
    assert!(moved > 5_000, "{moved} places had moved sand");
}

#[test]
fn moved_within_never_misses_moved_sand() {
    let sand = dug_at(&Level(2_000), &[HERE]);
    let relief = settled(&sand);
    let mut dice = Dice(5);
    let mut found = 0;
    for _ in 0..4_000 {
        let place = HERE.moved(dice.below(6_000) - 3_000, dice.below(6_000) - 3_000);
        let at = [f64::from(place.u), f64::from(place.v)];
        let rect = Rect { face: place.face, low: at, high: at }.grown(125.0);
        if sand.delta_mm(place) != 0 {
            assert!(relief.after().moved_within(&rect), "{place:?}");
            found += 1;
        }
    }
    let far = HERE.moved(20_000, 0);
    let at = [f64::from(far.u), f64::from(far.v)];
    assert!(found > 100 && !relief.after().moved_within(&Rect { face: far.face, low: at, high: at }.grown(500.0)));
}

#[test]
fn a_new_shape_takes_over_from_the_end_of_the_last_one_without_a_step() {
    let at = |sampler: super::relief::Sampler| sampler.delta_mm(HERE.face, f64::from(HERE.u), f64::from(HERE.v));
    let mut sand = dug_at(&Level(2_000), &[HERE]);
    let mut relief = settled(&sand);
    let first = at(relief.after());
    sand.dig(&Level(2_000), HERE, 900, 400);
    relief.aim(sheets(&sand), 0.1);
    assert!(relief.waiting() && relief.ripe(2.0) && relief.share(2.0) == 1.0, "what is on screen stays at its end until the new shape lands");
    relief.land(2.0);
    assert!(relief.share(2.0) == 0.0 && at(relief.before()) == first && at(relief.after()) < first);
    let second = at(relief.after());
    sand.dig(&Level(2_000), HERE, 900, -600);
    relief.aim(sheets(&sand), 0.1);
    assert!((relief.share(2.05) - 0.5).abs() < 0.001 && !relief.ripe(2.05), "the running change ends before the next one starts");
    assert!(at(relief.before()) == second && !relief.finish(2.2) && relief.ripe(2.2));
    relief.land(2.2);
    assert!(relief.share(2.2) == 0.0 && !relief.finish(2.25) && relief.finish(2.31) && !relief.moving());
    assert!((at(relief.after()) - f64::from(sand.delta_mm(HERE))).abs() < 1.0);
}

fn corner_bits(mesh: &SandMesh, index: u32) -> [u32; 4] {
    let n = index as usize;
    let [x, y, z] = mesh.positions[n];
    [x, y, z, mesh.after_and_fresh[n][0] + 0.0].map(f32::to_bits)
}

type Edges = HashMap<([u32; 4], [u32; 4]), i32>;

fn open_edges(corner: impl Fn(u32) -> [u32; 4], indices: &[u32]) -> Edges {
    let mut edges = Edges::new();
    for triangle in indices.chunks_exact(3) {
        for (from, to) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (corner(triangle[from]), corner(triangle[to]));
            let (edge, way) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
            *edges.entry(edge).or_default() += way;
        }
    }
    edges.retain(|_, count| *count != 0);
    edges
}

#[test]
fn the_detail_meets_the_base_terrain_vertex_for_vertex_at_every_division() {
    let key = key_at(HERE, 13);
    let row = made_up_row(key);
    let base = mesh_from_row(&row);
    let bare = |index: u32| {
        let [x, y, z] = base.positions[index as usize];
        [x, y, z, 0.0f32].map(f32::to_bits)
    };
    let outline = open_edges(bare, &base.indices);
    let sand = dug_at(&Level(2_000), &[middle_of(key)]);
    let relief = settled(&sand);
    let plot = Plot::of(key, RADIUS);
    let mean_m = |[u, v]: [f64; 2], width: f64| {
        let along = |middle: f64, n: i32| (middle + ((f64::from(n) + 0.5) / 64.0 - 0.5) * width).round() as i32;
        let sum: i32 = (0..64 * 64).map(|n| sand.delta_mm(Place { face: key.face, u: along(u, n % 64), v: along(v, n / 64) })).sum();
        f64::from(sum) / (64.0 * 64.0 * 1000.0)
    };
    let deepest_mean_m = |divisions: usize| {
        let (step, side) = (plot.cell_mm / divisions as f64, 9 * divisions + 1);
        let low = plot.rect().low;
        (0..side * side).map(|n| mean_m([low[0] + (n % side) as f64 * step, low[1] + (n / side) as f64 * step], step)).fold(0.0, f64::min)
    };
    for divisions in [1, 2, 4, 8, 16, 32] {
        let touched = Plot::of(key, RADIUS).touched(&relief, divisions);
        assert!((1..81).contains(&touched.count()), "{divisions}: {} cells", touched.count());
        let mesh = sand_mesh(&row, key, divisions, &relief, &CHART, &touched);
        assert_eq!(open_edges(|index| corner_bits(&mesh, index), &mesh.indices), outline, "{divisions}: an open edge inside the patch is a crack");
        for n in 0..SIDE * SIDE {
            assert_eq!((mesh.positions[n], mesh.normals[n], mesh.facing_after[n]), (base.positions[n], base.normals[n], base.normals[n]));
        }
        let deepest = mesh.after_and_fresh.iter().map(|vertex| vertex[0]).fold(0.0, f32::min);
        assert!(divisions == 1 || deepest < -0.5, "{divisions}: the hole is {deepest} m deep");
        if divisions <= 2 {
            let mean = deepest_mean_m(divisions);
            assert!(mean < -0.005 && (f64::from(deepest) - mean).abs() < 0.002, "{divisions}: the deepest vertex is at {deepest} m, the sand around it at {mean} m");
        }
        assert!(mesh.positions.len() * super::surface::VERTEX_BYTES <= touched.mesh_bytes(divisions) + SIDE * divisions * 8 * super::surface::VERTEX_BYTES);
    }
}

#[test]
fn a_hole_across_two_patches_has_the_same_rim_on_both_sides() {
    let left = key_at(HERE, 13);
    let right = NodeKey { x: left.x + 1, ..left };
    let shared_mm = Plot::of(left, RADIUS).rect().high[0];
    let hole = Place { u: shared_mm as i32, ..middle_of(left) };
    let relief = settled(&dug_at(&Level(2_000), &[hole]));
    let rim = |key: NodeKey| {
        let touched = Plot::of(key, RADIUS).touched(&relief, 8);
        let mesh = sand_mesh(&made_up_row(key), key, 8, &relief, &CHART, &touched);
        let middle = key.centre_dir() * RADIUS;
        let along = |by_mm: f64| CHART.dir(key.face, shared_mm, f64::from(hole.v) + by_mm);
        let normal = along(-3_000_000.0).cross(along(3_000_000.0)).normalize();
        let mut lifts: Vec<i32> = (0..mesh.positions.len())
            .filter(|n| (DVec3::from_array(mesh.positions[*n].map(f64::from)) + middle).normalize().dot(normal).abs() * RADIUS < 0.002)
            .map(|n| (mesh.after_and_fresh[n][0] * 10_000.0).round() as i32)
            .collect();
        lifts.sort_unstable();
        lifts.dedup();
        lifts
    };
    let (a, b) = (rim(left), rim(right));
    assert!(a.len() > 5, "{a:?}");
    assert_eq!(a, b);
}

#[test]
fn undug_ground_keeps_its_normal_and_a_wall_faces_away_from_the_climb() {
    let key = key_at(HERE, 13);
    let row = made_up_row(key);
    let relief = settled(&dug_at(&Level(2_000), &[middle_of(key)]));
    let touched = Plot::of(key, RADIUS).touched(&relief, 16);
    let mesh = sand_mesh(&row, key, 16, &relief, &CHART, &touched);
    let centre = CHART.world(Fine { face: key.face, u: f64::from(middle_of(key).u), v: f64::from(middle_of(key).v), height: 0.0 }) - row.origin;
    let up = key.centre_dir().as_vec3();
    let level = |offset: Vec3| offset - up * offset.dot(up);
    let mut walls = 0;
    for n in SIDE * SIDE..mesh.positions.len() {
        let (normal, facing) = (mesh.normals[n], mesh.facing_after[n]);
        if mesh.after_and_fresh[n][1] == 0.0 {
            assert_eq!(normal, facing);
        }
        let inward = level(centre.as_vec3() - Vec3::from_array(mesh.positions[n]));
        if (0.35..0.6).contains(&inward.length()) {
            let lean = Vec3::from_array(facing) - Vec3::from_array(normal);
            assert!(lean.dot(inward) > 0.0, "a wall of the hole faces its middle");
            walls += 1;
        }
    }
    assert!(walls > 20, "{walls}");
}

#[test]
fn detail_fades_with_distance_and_does_not_flap() {
    let cell = Plot::of(key_at(HERE, 13), RADIUS).cell_mm;
    assert_eq!(wanted_divisions(cell, 5.0, 1.0), 16);
    assert_eq!(wanted_divisions(cell, 5.0, 2.0), 8);
    let mut last = 32;
    for metres in 0..2_000 {
        let now = wanted_divisions(cell, f64::from(metres), 1.0);
        assert!(now <= last && now >= 1);
        last = now;
    }
    assert_eq!(last, 1);
    let edge = (0..2_000).map(f64::from).find(|metres| wanted_divisions(cell, *metres, 1.0) == 8).unwrap();
    assert_eq!((kept_divisions(16, cell, edge + 0.5, 1.0), kept_divisions(8, cell, edge - 0.5, 1.0)), (16, 8));
}

fn planet_source() -> &'static (Arc<Planet>, QuadtreeConfig) {
    static SOURCE: OnceLock<(Arc<Planet>, QuadtreeConfig)> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let source = GlobeWorld::default().lod_plugin();
        (source.planet, source.config)
    })
}

fn view() -> SandView {
    let (planet, config) = planet_source().clone();
    SandView::new(planet, config, CHART)
}

#[test]
fn a_ghost_dig_shows_at_once_and_slumps_back_when_refused_or_turns_into_the_confirmed_sand() {
    let ground = Level(2_000);
    let ghost = GhostDig { seq: 4, at: HERE, radius_mm: 900, depth_mm: 700 };
    let depth = |view: &SandView| view.relief.after().delta_mm(HERE.face, f64::from(HERE.u), f64::from(HERE.v));
    let empty = Sand::new();
    let mut refused = view();
    refused.follow(&empty, &ground, &[], vec![ghost], 1.0);
    refused.relief.land(1.0);
    assert!(depth(&refused) < -300.0 && refused.relief.share(1.0) == 0.0 && refused.relief.share(1.0 + GHOST_APPEARS_S) == 1.0);
    refused.relief.finish(2.0);
    refused.follow(&empty, &ground, &[], Vec::new(), 2.0);
    refused.relief.land(2.0);
    assert!(depth(&refused) == 0.0 && refused.relief.share(2.0 + CONFIRMED_S) < 1.0 && refused.relief.share(2.0 + REFUSED_S) == 1.0);
    assert!(refused.relief.finish(3.0) && refused.relief.is_flat());

    let mut confirmed = view();
    confirmed.follow(&empty, &ground, &[], vec![ghost], 1.0);
    confirmed.relief.land(1.0);
    confirmed.relief.finish(2.0);
    let mut sand = dug_at(&ground, &[HERE]);
    let changed = sand.changed();
    confirmed.follow(&sand, &ground, &changed, Vec::new(), 2.0);
    assert_eq!((depth(&confirmed) + 0.5).floor() as i32, sand.delta_mm(HERE));
    assert!(!confirmed.relief.moving(), "the same sand confirmed moves nothing");
}

#[test]
fn sand_that_moves_before_the_last_change_is_drawn_waits_and_only_its_newest_shape_follows() {
    let ground = Level(2_000);
    let mut sand = dug_at(&ground, &[HERE]);
    let mut view = view();
    let tell = |view: &mut SandView, sand: &mut Sand, now_s: f64| {
        let changed = sand.changed();
        view.follow(sand, &ground, &changed, Vec::new(), now_s);
    };
    tell(&mut view, &mut sand, 1.0);
    let depth = |view: &SandView| (view.relief.after().delta_mm(HERE.face, f64::from(HERE.u), f64::from(HERE.v)) + 0.5).floor() as i32;
    let first = sand.delta_mm(HERE);
    for step in 1..4 {
        sand.dig(&ground, HERE, 900, 120);
        tell(&mut view, &mut sand, 1.0 + f64::from(step) * 0.0625);
        assert_eq!(depth(&view), first);
    }
    assert!(!view.is_idle() && view.relief.waiting());
    view.relief.land(1.3);
    view.advance(1.3);
    assert_eq!(depth(&view), sand.delta_mm(HERE));
    assert!(depth(&view) < first);
}

#[test]
fn a_chunk_without_moved_sand_draws_nothing() {
    let mut view = view();
    let mut sand = Sand::new();
    let key = ChunkKey { face: 0, i: 3, j: 4 };
    sand.adopt(key, jayzee_world::sand::SandChunk::default());
    view.follow(&sand, &Level(0), &[key], Vec::new(), 1.0);
    assert!(view.is_idle() && view.keys_over(0.0).is_empty());
}

#[test]
fn every_shader_hook_lands_once() {
    let terrain = include_str!("../../../../assets/shaders/planet/terrain_material.wesl");
    for [anchor, _] in SPLICES {
        assert_eq!(terrain.matches(anchor).count(), 1, "{anchor}");
    }
    for living in [false, true] {
        let source = super::material::fragment_source(living);
        for [_, spliced] in SPLICES {
            assert_eq!(source.matches(spliced).count(), 1, "{spliced} with living {living}");
        }
        assert_eq!(source.matches("return air_shade(in.world_position.xyz);").count(), usize::from(living));
        assert_eq!(source.contains("PlanetAir"), living);
        assert!(!source.contains("VEG_LIVING") && !source.contains("in.uv_b.y < 0.0"), "the dug depth is never read as a cloud shade");
    }
    assert!(!terrain_text(false).contains("air_") && !terrain_text(false).contains("PlanetAir"));
}

fn drawing_app() -> (App, NodeKey) {
    let key = key_at(HERE, 13);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<SandMaterial>()
        .init_asset::<ShaderBuffer>()
        .init_resource::<Patches>()
        .init_resource::<DugGround>()
        .init_resource::<InstanceTable>()
        .init_resource::<FloatingOrigin>()
        .init_resource::<SandWarm>()
        .init_resource::<SandArrivals>()
        .insert_resource(SandDetail::FULL)
        .insert_resource(TerrainFrame { centre: DVec3::ZERO, radius: RADIUS, relief_scale: 0.01 })
        .insert_resource(SandLook { material: Handle::default(), buffer: Handle::default(), frame: SandFrame::default() })
        .insert_resource(view())
        .add_systems(Update, draw_sand);
    app.world().resource::<SandArrivals>().track();
    let origin = key.centre_dir() * RADIUS;
    app.insert_resource(FloatingOrigin { position: origin });
    app.world_mut().spawn((Camera3d::default(), Transform::from_translation((key.centre_dir() * 3.0).as_vec3())));
    app.world_mut().spawn((DirectionalLight::default(), Sun, Transform::IDENTITY));
    let mut table = app.world_mut().resource_mut::<InstanceTable>();
    for x in 0..3 {
        table.insert(NodeKey { x: key.x + x, ..key }, [x as f32 * 12.0, 0.0, 0.0], x);
    }
    (app, key)
}

fn follow_time(app: &mut App) {
    let now_s = app.world().resource::<Time<Real>>().elapsed_secs_f64();
    let mut view = app.world_mut().resource_mut::<SandView>();
    view.relief.finish(now_s);
    view.advance(now_s);
    view.keys = view.keys_over(0.0);
    let (keys, rows) = (view.keys.clone(), view.keys_over(ROW_MARGIN_MM));
    let mut dug = app.world_mut().resource_mut::<DugGround>();
    dug.want(rows);
    dug.open(keys);
}

fn aim(app: &mut App, targets: Vec<(ChunkKey, Option<Sheet>)>) {
    let now_s = app.world().resource::<Time<Real>>().elapsed_secs_f64();
    app.world_mut().resource_mut::<SandView>().aim(targets, now_s, 0.05);
    follow_time(app);
}

fn come_to_rest(app: &mut App) {
    std::thread::sleep(std::time::Duration::from_millis(80));
    app.update();
    follow_time(app);
    app.update();
}

fn arrive(app: &mut App) {
    app.world().resource::<SandArrivals>().pretend_all();
    app.update();
}

fn versions(app: &App, key: NodeKey) -> [Option<AssetId<Mesh>>; 2] {
    app.world().resource::<Patches>().shown_and_next(&key)
}

fn visible_sand(app: &mut App) -> usize {
    app.world_mut().query_filtered::<&Visibility, With<SandPatch>>().iter(app.world()).filter(|visibility| **visibility == Visibility::Visible).count()
}

#[test]
fn filling_every_hole_in_restores_the_untouched_draw_lists() {
    let (mut app, key) = drawing_app();
    let untouched = app.world().resource::<InstanceTable>().order();
    let sand = dug_at(&Level(2_000), &[middle_of(key)]);
    aim(&mut app, sheets(&sand));
    app.world_mut().resource_mut::<DugGround>().keep(key, &made_up_row(key));
    app.update();
    arrive(&mut app);
    assert_eq!(app.world().resource::<Patches>().count(), 1);
    assert!(app.world().resource::<InstanceTable>().order() == untouched && visible_sand(&mut app) == 0, "the base stays until the pipelines are ready");
    app.world().resource::<SandWarm>().pretend();
    app.update();
    assert_eq!(visible_sand(&mut app), 1);
    let table = app.world().resource::<InstanceTable>();
    assert!(table.is_replaced(&key) && table.level_count(13) == 2);
    come_to_rest(&mut app);
    aim(&mut app, sheets(&sand).into_iter().map(|(key, _)| (key, None)).collect());
    app.update();
    assert!(app.world().resource::<InstanceTable>().is_replaced(&key) && visible_sand(&mut app) == 1);
    arrive(&mut app);
    assert!(app.world().resource::<InstanceTable>().is_replaced(&key) && visible_sand(&mut app) == 1, "the hole fills on screen before the ground takes over");
    come_to_rest(&mut app);
    assert_eq!(app.world().resource::<InstanceTable>().order(), untouched);
    assert_eq!(app.world_mut().query::<&SandPatch>().iter(app.world()).count(), 0);
    assert!(app.world().resource::<Patches>().is_empty() && app.world().resource::<SandView>().is_idle());
}

#[test]
fn a_hole_keeps_its_drawing_until_every_new_mesh_is_uploaded_and_then_changes_in_one_frame() {
    let (mut app, left) = drawing_app();
    let right = NodeKey { x: left.x + 1, ..left };
    let hole = Place { u: Plot::of(left, RADIUS).rect().high[0] as i32, ..middle_of(left) };
    let mut sand = dug_at(&Level(2_000), &[hole]);
    app.world().resource::<SandWarm>().pretend();
    aim(&mut app, sheets(&sand));
    for key in [left, right] {
        app.world_mut().resource_mut::<DugGround>().keep(key, &made_up_row(key));
    }
    app.update();
    arrive(&mut app);
    come_to_rest(&mut app);
    let both = |app: &App| [left, right].map(|key| versions(app, key));
    let [[old_left, None], [old_right, None]] = both(&app) else { panic!("both sides are drawn and at rest") };
    assert!(old_left.is_some() && old_right.is_some());
    sand.dig(&Level(2_000), hole, 900, 300);
    aim(&mut app, sheets(&sand));
    app.update();
    let [[_, Some(new_left)], [_, Some(new_right)]] = both(&app) else { panic!("both sides are built again") };
    app.world().resource::<SandArrivals>().pretend_one(new_left);
    for _ in 0..12 {
        app.update();
        let [[shown_left, _], [shown_right, _]] = both(&app);
        assert_eq!((shown_left, shown_right), (old_left, old_right), "one side changed before the other was uploaded");
        assert!(visible_sand(&mut app) == 2 && app.world().resource::<SandLook>().frame.share == 1.0);
    }
    app.world().resource::<SandArrivals>().pretend_one(new_right);
    app.update();
    assert_eq!(both(&app), [[Some(new_left), None], [Some(new_right), None]]);
    assert!(visible_sand(&mut app) == 2 && app.world().resource::<SandLook>().frame.share == 0.0, "the new meshes start on the old shape");
    let table = app.world().resource::<InstanceTable>();
    assert!(table.is_replaced(&left) && table.is_replaced(&right));
}

#[test]
fn a_level_of_detail_that_is_not_drawn_yet_is_held_back_until_its_sand_is_uploaded() {
    let (mut app, key) = drawing_app();
    let coarse = NodeKey { level: key.level - 1, x: key.x / 2, y: key.y / 2, ..key };
    app.world_mut().resource_mut::<InstanceTable>().insert_drawn(coarse, [0.0; 3], 7, false);
    app.world().resource::<SandWarm>().pretend();
    aim(&mut app, sheets(&dug_at(&Level(2_000), &[middle_of(key)])));
    for key in [key, coarse] {
        app.world_mut().resource_mut::<DugGround>().keep(key, &made_up_row(key));
    }
    app.update();
    assert!(app.world().resource::<DugGround>().holds(&coarse));
    arrive(&mut app);
    assert!(!app.world().resource::<DugGround>().holds(&coarse) && versions(&app, coarse)[0].is_some());
    assert_eq!(visible_sand(&mut app), 1);
}

#[test]
fn a_lid_covers_a_dry_hole_below_the_tide_and_never_water_that_belongs_there() {
    let level_mm = 380;
    let ground = Level(500);
    let sand = dug_at(&ground, &[HERE]);
    let relief = settled(&sand);
    let cell = |[i, j]: [i32; 2]| jayzee_world::sand::Cell { face: HERE.face, i: HERE_CHUNK.i * CHUNK_CELLS + i, j: HERE_CHUNK.j * CHUNK_CELLS + j };
    let below: Vec<[i32; 2]> = (0..CHUNK_CELLS * CHUNK_CELLS).map(|n| [n % CHUNK_CELLS, n / CHUNK_CELLS]).filter(|at| 500 + sand.cell_delta_mm(cell(*at)) < level_mm).collect();
    assert!(below.len() > 20, "{}", below.len());
    let lid = lid_cells(&relief, &ground, level_mm, HERE_CHUNK, &[]);
    assert!(below.iter().all(|at| lid.contains(at)) && lid.len() > below.len());
    let middle = below[below.len() / 2][0];
    let joined: Vec<(u8, u8)> = below.iter().filter(|[i, _]| *i >= middle).map(|[i, j]| (*i as u8, *j as u8)).collect();
    let half = lid_cells(&relief, &ground, level_mm, HERE_CHUNK, &joined);
    assert!(!half.is_empty() && joined.iter().all(|(i, j)| !half.contains(&[i32::from(*i), i32::from(*j)])));
    assert!(lid_cells(&relief, &Level(level_mm - 1), level_mm, HERE_CHUNK, &[]).is_empty(), "the open sea is never covered");
}

fn sea_picture(lidded: bool) -> Image {
    let _serial = render_lock();
    let (planet, _) = planet_source();
    let around = |n: i32| DVec3::new((f64::from(n) * 0.7).sin(), (f64::from(n) * 0.31).cos(), (f64::from(n) * 1.3).cos()).normalize();
    let dir = (0..20_000).map(around).find(|dir| planet.height(dir.to_array(), RADIUS) < -20.0).expect("the planet has a sea");
    let frame = Frame::above(dir, RADIUS, 5.0, 80.0);
    let origin = FloatingOrigin { position: frame.position };
    let mut app = headless_app();
    app.add_plugins((WaterPipelinePlugin, LidMaterialPlugin)).insert_resource(origin);
    app.finish();
    app.cleanup();
    app.update();
    let config = QuadtreeConfig { max_level: 13, ..QuadtreeConfig::reference(RADIUS, f64::from(HEIGHT), FOV_Y) };
    let sea = build_water(planet, RADIUS, &select_leaves(&config, frame.position, 5.0), frame.position);
    let water_frame = WaterFrame { centre: DVec3::ZERO, radius: RADIUS };
    let params = framed(WaterParams::default(), &water_frame, &origin, Vec3::ZERO, (-frame.sun_to).as_vec3(), frame.position, Vec2::new(WIDTH as f32, HEIGHT as f32), &WorldClockNow::default());
    app.world_mut().resource_mut::<WaterParamsBuffer>().write(params);
    let sea = app.world_mut().resource_mut::<Assets<Mesh>>().add(water_mesh_asset(sea));
    let material = app.world().resource::<WaterMaterialHandle>().0.clone();
    app.world_mut().spawn((Mesh3d(sea), MeshMaterial3d(material), Transform::IDENTITY, NoFrustumCulling));
    if lidded {
        app.world_mut().run_system_cached(wear_lids).expect("the lid material is made");
        let middle = CHART.locate(dir * RADIUS).spot().place;
        let key = ChunkKey { face: middle.face, i: middle.u.div_euclid(CHUNK_MM), j: middle.v.div_euclid(CHUNK_MM) };
        let corner = key.origin();
        let at = [(middle.u - corner.u) / CELL_MM, (middle.v - corner.v) / CELL_MM];
        let cells = (0..41 * 41).map(|n| [at[0] + n % 41 - 20, at[1] + n / 41 - 20]).collect();
        let anchor = dir * RADIUS;
        let lid = PoolSurface::covering(&cells, key, &CHART, |_| 0).mesh(RADIUS + 0.008, anchor);
        let lid = app.world_mut().resource_mut::<Assets<Mesh>>().add(water_mesh_asset(lid));
        let material = app.world().resource::<LidLook>().0.clone();
        app.world_mut().spawn((Mesh3d(lid), MeshMaterial3d(material), Transform::from_translation(origin.to_local(anchor)), NoFrustumCulling));
    }
    let target = add_target(&mut app, TextureFormat::Rgba8UnormSrgb);
    spawn_view(&mut app, &target, SKY_COLOUR, &frame, 1.0);
    capture(&mut app, target, "sea lid")
}

#[test]
fn no_sea_is_drawn_under_a_lid_and_the_lid_itself_is_unseen() {
    let (open, lidded) = (sea_picture(false), sea_picture(true));
    write_png(&lidded, "sand-view-sea-lid");
    let middle = [WIDTH / 2, HEIGHT / 2];
    assert_ne!(texel(&open, middle[0], middle[1]), SKY_TEXEL);
    assert_eq!(texel(&lidded, middle[0], middle[1]), SKY_TEXEL);
    assert_ne!(texel(&lidded, 2, 2), SKY_TEXEL, "the sea beside the lid stays");
}

fn shader_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
        if entry.is_dir() {
            shader_files(&entry, found);
        } else if entry.extension().is_some_and(|extension| extension == "wesl") {
            found.push(entry);
        }
    }
}

fn checked_module(_: &(), source: ShaderCacheSource, _: &ValidateShader) -> Result<naga::Module, ShaderCacheError> {
    let ShaderCacheSource::Wgsl(source) = source else { panic!("the shaders are text") };
    crate::wgsl_check::assert_browser_accepts("sand", &source);
    let module = naga::front::wgsl::parse_str(&source).map_err(|error| ShaderCacheError::CreateShaderModule(error.emit_to_string(&source)))?;
    Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).map_err(|error| ShaderCacheError::CreateShaderModule(format!("{error:?}")))?;
    Ok(module)
}

fn library() -> ShaderCache<naga::Module, ()> {
    let mut cache = ShaderCache::new((), checked_module);
    let mut count = 0;
    for name in ["bevy_pbr", "bevy_render", "bevy_core_pipeline"] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor").join(name).join("src");
        let mut files = Vec::new();
        shader_files(&root, &mut files);
        for file in files {
            let path = format!("embedded://{name}/{}", file.strip_prefix(&root).unwrap().to_string_lossy());
            cache.set_shader(AssetId::Uuid { uuid: Uuid::from_u128(1_000 + count) }, Shader::from_wesl(std::fs::read_to_string(&file).unwrap(), path));
            count += 1;
        }
    }
    assert!(count > 40, "only {count} library shaders");
    cache
}

fn listed_defs(path: &str) -> Vec<ShaderDefVal> {
    let keys = crate::pipeline_budget::parse_shader_keys(include_str!("../planet_shader_keys.txt"));
    let in_atlas = ShaderDefVal::Bool("ATLAS_FRAME".into(), true);
    let mut defs = keys.into_iter().find(|(listed, defs)| listed == path && !defs.contains(&in_atlas)).unwrap_or_else(|| panic!("{path} is not in the key list")).1;
    let counts = [("MAX_DIRECTIONAL_LIGHTS", 10), ("MAX_CASCADES_PER_LIGHT", 4), ("MAX_RECT_LIGHTS", 8), ("AVAILABLE_STORAGE_BUFFER_BINDINGS", 8)];
    defs.extend(counts.map(|(name, count)| ShaderDefVal::UInt(name.into(), count)));
    defs.extend(["AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_3", "AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_6"].map(ShaderDefVal::from));
    defs
}

#[test]
fn every_composed_shader_is_valid_and_has_the_entry_points_the_pipelines_name() {
    let main = listed_defs("shaders/planet/terrain_material.wesl");
    let coloured = [main.clone(), vec!["VERTEX_COLORS".into()]].concat();
    let shadow = listed_defs("embedded://bevy_pbr/prepass/prepass.wesl");
    let in_atlas = [main.clone(), vec![ShaderDefVal::Bool("ATLAS_FRAME".into(), true)]].concat();
    let shaders = [
        ("terrain_plain", terrain_text(false), &main, vec!["fragment"]),
        ("terrain_plain_atlas", terrain_text(false), &in_atlas, vec!["fragment"]),
        ("terrain_living", terrain_text(true), &main, vec!["fragment"]),
        ("terrain_living_atlas", terrain_text(true), &in_atlas, vec!["fragment"]),
        ("sand_fragment_living", super::material::fragment_source(true), &coloured, vec!["fragment"]),
        ("sand_fragment", super::material::fragment_source(false), &coloured, vec!["fragment"]),
        ("sand_vertex", super::material::vertex_source(), &coloured, vec!["vertex"]),
        ("sand_prepass", super::material::prepass_source(), &shadow, vec!["vertex"]),
        ("sand_lid", lid_source(), &main, LID_ENTRIES.to_vec()),
    ];
    let mut cache = library();
    for (n, (name, source, defs, entries)) in shaders.into_iter().enumerate() {
        let id = AssetId::Uuid { uuid: Uuid::from_u128(1 + n as u128) };
        cache.set_shader(id, Shader::from_wesl(source, format!("shaders/planet/{name}.wesl")));
        let module = cache.get(n, id, defs).unwrap_or_else(|error| panic!("{name}: {error}"));
        for entry in entries {
            assert!(module.entry_points.iter().any(|point| point.name == entry), "{name} has no entry point {entry}");
        }
        let binds_air = module.global_variables.iter().any(|(_, held)| held.binding.as_ref().is_some_and(|at| (at.group, at.binding) == (2, AIR_BINDING)));
        assert_eq!(binds_air, name == "terrain_living_atlas", "{name}");
        let air_at = module.types.iter().find_map(|(_, held)| match &held.inner {
            naga::TypeInner::Struct { members, .. } => members.iter().find(|member| member.name.as_deref() == Some("air")).map(|member| u64::from(member.offset)),
            _ => None,
        });
        assert_eq!(air_at, (name == "sand_fragment_living").then(|| SandFrame::min_size().get()), "{name}: write_frame puts the air right after the frame");
    }
}

#[test]
fn pool_water_reaches_past_every_wet_cell_and_faces_up() {
    let ground = Level(100);
    let key = HERE_CHUNK;
    let sand = dug_at(&ground, &[HERE]);
    let pool = PoolSurface::over(&[(10, 10), (11, 10)], key, &CHART, &sand, &ground);
    let anchor = CHART.dir(key.face, f64::from(key.origin().u), f64::from(key.origin().v)) * RADIUS;
    let mesh = pool.mesh(RADIUS + 0.004, anchor);
    assert_eq!((mesh.positions.len(), mesh.indices.len()), (20, 72), "a 4 by 3 patch of cells around two wet ones");
    let shown = mesh_from_row(&made_up_row(key_at(HERE, 13)));
    let base = patch_indices();
    let [p, q, r] = [0, 1, 2].map(|n| Vec3::from_array(shown.positions[SIDE + 1 + base[n] as usize]));
    for triangle in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|n| Vec3::from_array(mesh.positions[triangle[n] as usize]));
        let up = Vec3::from_array(mesh.dirs[triangle[0] as usize]);
        assert_eq!((b - a).cross(c - a).dot(up) > 0.0, (q - p).cross(r - p).dot(up) > 0.0, "wound like the ground");
    }
}

const HERE_CHUNK: ChunkKey = ChunkKey { face: HERE.face, i: HERE.u.div_euclid(CHUNK_MM), j: HERE.v.div_euclid(CHUNK_MM) };

#[test]
fn the_ground_collider_holds_the_hole_and_heals_when_it_is_filled() {
    let lattice = Lattice::default();
    let ground = Level(2_000);
    let up = CHART.dir(HERE.face, f64::from(HERE.u), f64::from(HERE.v));
    let east = DVec3::Y.cross(up).normalize();
    let rotation = Quat::from_mat3(&Mat3::from_cols(east.as_vec3(), up.as_vec3(), east.cross(up).as_vec3()));
    let pose = Transform { translation: (up * (RADIUS + 2.0)).as_vec3(), rotation, scale: Vec3::ONE };
    let field = sample_field(&lattice, [0.0, 0.0], &|x, z| x * 0.02 - z * 0.01);
    let mut built = finish_collider(&lattice, field, pose);
    let sand = dug_at(&ground, &[HERE]);
    let bed = Bed { lattice, centre: built.centre, pose, chart: &CHART, sand: &sand };
    let fall = |collider: &Collider, seat: Transform, x: f64, z: f64| {
        let start = seat.compute_affine().inverse().transform_point3((pose.compute_affine()).transform_point3(Vec3::new(x as f32, 5.0, z as f32)));
        collider.cast_ray(Vec3::ZERO, Quat::IDENTITY, start, Vec3::NEG_Y, 10.0, true).map(|(distance, _)| 5.0 - f64::from(distance))
    };
    let seat = pose * Transform::from_xyz(built.centre[0] as f32, 0.0, built.centre[1] as f32);
    let blocks: BTreeSet<_> = sand.chunks().flat_map(|(key, chunk)| Sheet::of(chunk).into_iter().flat_map(|sheet| sheet.dug_tiles().collect::<Vec<_>>()).map(|tile| super::relief::tile_rect(*key, tile)).collect::<Vec<_>>()).flat_map(|rect| bed.blocks_over(&rect)).collect();
    let coarse = built.collider.shape().as_heightfield().unwrap().clone();
    let tiles: Vec<_> = blocks.iter().filter_map(|block| bed.dug_heights(&coarse, *block).map(|heights| (*block, bed.tile(heights, *block)))).collect();
    assert!(!tiles.is_empty());
    for (block, _) in &tiles {
        open_block(&mut built.collider, &lattice, *block, true);
    }
    let mut dice = Dice(31);
    let mut deepest: f64 = 0.0;
    for _ in 0..400 {
        let (x, z) = (f64::from(dice.below(4_000) - 2_000) / 1000.0 + 0.0003, f64::from(dice.below(4_000) - 2_000) / 1000.0 + 0.0007);
        let hits: Vec<f64> = tiles.iter().map(|(_, (collider, seat))| fall(collider, *seat, x, z)).chain([fall(&built.collider, seat, x, z)]).flatten().collect();
        assert!(!hits.is_empty(), "nothing holds a body at {x} {z}");
        let world = pose.translation.as_dvec3() + rotation.as_dquat() * DVec3::new(x, 0.0, z);
        let want = x * 0.02 - z * 0.01 + f64::from(sand.delta_mm(CHART.locate(world).spot().place)) / 1000.0;
        for hit in &hits {
            assert!((hit - want).abs() < 0.06, "{hit} against {want} at {x} {z}");
        }
        deepest = deepest.min(want);
    }
    assert!(deepest < -0.4, "{deepest}");
    for (block, _) in &tiles {
        open_block(&mut built.collider, &lattice, *block, false);
    }
    let healed = built.collider.shape().as_heightfield().unwrap();
    assert!(healed.cells_statuses().data().iter().eq(coarse.cells_statuses().data()) && healed.heights().data() == coarse.heights().data());
}

#[test]
fn without_a_living_world_the_sand_view_rests() {
    let _serial = render_lock();
    let mut app = headless_app();
    app.insert_resource(GlobeWorld::default()).add_plugins((TerrainPipelinePlugin, PlanetSandViewPlugin { detail: SandDetail::FULL }));
    app.finish();
    app.cleanup();
    app.update();
    app.world_mut().write_message(SandChanged { chunk: HERE_CHUNK, has_moved_sand: true });
    app.world_mut().resource_mut::<SandView>().aim(sheets(&dug_at(&Level(2_000), &[HERE])), 0.0, 0.1);
    app.update();
    app.update();
    assert!(!app.world().contains_resource::<Living>() && !app.world().resource::<SandView>().is_idle(), "there is sand to draw and no world to draw it for");
    assert!(app.world().resource::<Patches>().is_empty());
}

fn beach() -> (Place, NodeKey) {
    static BEACH: OnceLock<Place> = OnceLock::new();
    let place = *BEACH.get_or_init(|| {
        let (planet, _) = planet_source();
        let around = |n: i32| DVec3::new((f64::from(n) * 0.7).sin(), (f64::from(n) * 0.31).cos(), (f64::from(n) * 1.3).cos()).normalize();
        let dir = (0..20_000).map(around).find(|dir| (2.0..5.0).contains(&planet.height(dir.to_array(), RADIUS))).expect("the planet has a beach");
        CHART.locate(dir * RADIUS).spot().place
    });
    let key = key_at(place, 13);
    (middle_of(key), key)
}

#[derive(Clone, Copy, PartialEq)]
enum Ground3 {
    Base,
    Undug,
    Dug { shadows: bool },
    Shovelled { strokes: usize, shadows: bool },
}

fn shovelled(ground: &dyn Ground, place: Place, strokes: usize) -> Sand {
    let aim = Aim { at: Fine { face: place.face, u: f64::from(place.u), v: f64::from(place.v), height: f64::from(ground.height_mm(place)) }, metres: 2.0, contact: None };
    let Some(Act::Dig { radius_mm, depth_mm, .. }) = Tool::Dig.act(&aim, false) else { panic!("the shovel does not dig") };
    let mut sand = Sand::new();
    for _ in 0..strokes {
        sand.dig(ground, place, radius_mm.into(), depth_mm.into());
        for _ in 0..20_000 {
            if sand.settle(ground) == 0 && sand.at_rest() {
                break;
            }
        }
        assert!(sand.at_rest());
    }
    sand
}

fn deltas_m(sand: &Sand) -> (f32, f32) {
    let deltas = sand.chunks().flat_map(|(_, chunk)| chunk.deltas()).map(|delta| f32::from(delta) / 1000.0);
    deltas.fold((0.0, 0.0), |(low, high), delta| (f32::max(low, -delta), f32::max(high, delta)))
}

fn dug_look(name: &str) -> f32 {
    dug_range(name)[1]
}

fn dug_range(name: &str) -> [f32; 2] {
    let source = include_str!("../../../../assets/shaders/planet/sand_dug.wesl");
    let (_, after) = source.split_once(&format!("const {name} = vec2<f32>(")).unwrap_or_else(|| panic!("no {name}"));
    let mut parts = after.split(')').next().unwrap().split(',').map(|part| part.trim().parse().unwrap());
    [parts.next().unwrap(), parts.next().unwrap()]
}

#[test]
fn three_strokes_of_the_shovel_reach_the_full_look_of_a_pit_and_a_heap() {
    for floor in [2300, 430, 200] {
        for off in [0, CELL_MM / 2] {
            let sand = shovelled(&Level(floor), HERE.moved(off, off), 3);
            let (deepest, highest) = deltas_m(&sand);
            for full in ["DAMP_BY_DEPTH_M", "HOLLOW_M"].map(dug_look) {
                assert!(deepest >= full, "ground at {floor} mm: a pit of {deepest} m never looks its full depth of {full} m");
            }
            assert!(highest >= dug_look("SPOIL_M"), "ground at {floor} mm: a heap of {highest} m");
        }
    }
}

fn terrain_mesh(row: &PatchRow) -> Mesh {
    let patch = mesh_from_row(row);
    let heights: Vec<[f32; 2]> = patch.height.iter().map(|height| [*height, NO_LAYER]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, patch.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, patch.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, patch.climate)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, heights)
        .with_inserted_indices(Indices::U32(patch.indices))
}

const SHOVEL_STROKES: usize = 12;
const SHALLOW_STROKES: usize = 2;
const PIT_RADIUS_M: f64 = 0.28;
const PIT_FLOOR_SHARE_MOST: f64 = 0.92;
const PIT_WALL_SHARE_MOST: f64 = 0.68;
const DAMP_GREEN_SHARE_MOST: f64 = 0.95;
const WALL_RINGS_M: [f64; 2] = [0.13, 0.18];
const UNDUG_RING_M: f64 = 0.9;
const FLAT_SAND_M: f64 = 1.8;
const STRIPE_STEP_M: f64 = 0.1;
const STRIPE_STEP_MOST: f64 = 0.13;
const AWAY_SHARE: f64 = 0.62;
const GRAIN_SHIFTS_M: [Vec3; 4] = [Vec3::ZERO, Vec3::new(3.1, 7.7, 2.2), Vec3::new(9.4, 1.3, 14.6), Vec3::new(17.2, 11.9, 5.8)];
const VIEW_ALTITUDE_M: f64 = 5.0;
const VIEW_PITCH_DEG: f64 = 80.0;

fn patch_luma(image: &Image, [x, y]: [u32; 2], reach: u32) -> f64 {
    let texels = (y - reach..=y + reach).flat_map(|y| (x - reach..=x + reach).map(move |x| texel(image, x, y)));
    let (sum, count) = texels.fold((0.0, 0.0), |(sum, count), t| (sum + 0.2126 * f64::from(t[0]) + 0.7152 * f64::from(t[1]) + 0.0722 * f64::from(t[2]), count + 1.0));
    sum / count
}

fn pit_middle() -> ([u32; 2], f64) {
    let pixels_per_m = f64::from(HEIGHT) / 2.0 / (FOV_Y / 2.0).tan();
    let below = (90.0 - VIEW_PITCH_DEG).to_radians().tan() * pixels_per_m;
    ([WIDTH / 2, HEIGHT / 2 + below as u32], pixels_per_m / VIEW_ALTITUDE_M)
}

fn over_the_pit() -> impl Iterator<Item = [u32; 2]> {
    let (middle, pixels_per_m) = pit_middle();
    let reach = (PIT_RADIUS_M * pixels_per_m) as u32;
    (middle[1] - reach..=middle[1] + reach).flat_map(move |y| (middle[0] - reach..=middle[0] + reach).map(move |x| [x, y]))
}

#[test]
fn a_shovelled_pit_reads_at_a_glance() {
    let base = picture(Ground3::Base);
    let pit = picture(Ground3::Shovelled { strokes: SHOVEL_STROKES, shadows: false });
    write_png(&pit, "sand-view-shovelled");
    let (middle, _) = pit_middle();
    let floor = patch_luma(&pit, middle, 3) / patch_luma(&base, middle, 3);
    assert!(floor < PIT_FLOOR_SHARE_MOST, "the damp floor of the pit shows {floor} of the light of the dry sand");
    let wall = over_the_pit().map(|at| patch_luma(&pit, at, 1) / patch_luma(&base, at, 1)).fold(f64::MAX, f64::min);
    assert!(wall < PIT_WALL_SHARE_MOST, "the wall turned from the sun shows {wall} of the light of the flat sand");
    let [dry, damp] = [&base, &pit].map(|image| {
        let [red, green, _, _] = texel(image, middle[0], middle[1]).map(f64::from);
        green / red
    });
    assert!(damp < dry * DAMP_GREEN_SHARE_MOST, "damp sand turns yellow, not brown: green over red goes from {dry} to {damp}");
}

#[test]
fn the_shadow_map_marks_neither_a_shallow_nor_a_deep_pit() {
    let base = picture(Ground3::Base);
    for strokes in [SHALLOW_STROKES, SHOVEL_STROKES] {
        let [plain, shaded] = [false, true].map(|shadows| picture(Ground3::Shovelled { strokes, shadows }));
        let most = |from: &Image, to: &Image| over_the_pit().map(|at| (patch_luma(from, at, 1) - patch_luma(to, at, 1)).abs()).fold(0.0, f64::max);
        assert!(most(&base, &plain) > 20.0, "the pit of {strokes} strokes is not in the picture");
        assert!(most(&plain, &shaded) < 1.0, "the shadow map moves a patch of the pit of {strokes} strokes by {} levels", most(&plain, &shaded));
    }
}

fn along_ring(radius_m: f64) -> Vec<[u32; 2]> {
    let (middle, pixels_per_m) = pit_middle();
    let count = (TAU * radius_m / STRIPE_STEP_M).round() as u32;
    let at = |n: u32| (f64::from(n) / f64::from(count) * TAU).sin_cos();
    (0..count).map(|n| [at(n).1, at(n).0]).map(|part| [0, 1].map(|axis| (f64::from(middle[axis]) + part[axis] * radius_m * pixels_per_m).round() as u32)).collect()
}

fn worst_step(even: &Image, grained: &Image, radius_m: f64, brightest: f64) -> f64 {
    let (middle, pixels_per_m) = pit_middle();
    let flat = patch_luma(even, [middle[0] + (FLAT_SAND_M * pixels_per_m) as u32, middle[1]], 3);
    let patches: Vec<[f64; 2]> = along_ring(radius_m)
        .into_iter()
        .map(|at| {
            let smooth = patch_luma(even, at, 1) / flat;
            [smooth, patch_luma(grained, at, 1) / flat - smooth]
        })
        .collect();
    let neighbours = patches.iter().zip(patches.iter().cycle().skip(1));
    let steps: Vec<f64> = neighbours.filter(|(a, b)| a[0].max(b[0]) < brightest).map(|(a, b)| (a[1] - b[1]).abs()).collect();
    assert!(steps.len() > 2, "no stretch of the ring at {radius_m} m is under {brightest} of the light of the flat sand");
    steps.into_iter().fold(0.0, f64::max)
}

#[test]
fn a_deep_pit_has_no_stripes_on_the_walls_turned_from_the_sun() {
    let (mut on_walls, mut on_flat) = (0.0, 0.0);
    for shift in GRAIN_SHIFTS_M {
        let grained = |ripples, shadows| picture_with(Ground3::Shovelled { strokes: SHOVEL_STROKES, shadows }, Some(Grain { shift, ripples }));
        let (even, real) = (grained(false, false), grained(true, true));
        write_png(&real, &format!("sand-view-stripes-{}", shift.x));
        on_walls = WALL_RINGS_M.map(|radius_m| worst_step(&even, &real, radius_m, AWAY_SHARE)).into_iter().fold(on_walls, f64::max);
        on_flat = f64::max(on_flat, worst_step(&even, &real, UNDUG_RING_M, f64::MAX));
    }
    assert!(on_flat > 0.05, "the grain of the sand is not in the picture: {on_flat}");
    assert!(on_walls < STRIPE_STEP_MOST, "neighbouring patches along the wall differ by {on_walls} of the light of the flat sand");
}

#[derive(Clone, Copy)]
struct Grain {
    shift: Vec3,
    ripples: bool,
}

fn wear_grain(terrain: &mut TerrainMaterial, images: &mut Assets<Image>, ripples: bool) {
    static LAYERS: OnceLock<Layers> = OnceLock::new();
    let layers = LAYERS.get_or_init(|| decode_layers(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/planet/textures"))).unwrap());
    let (albedo, normals) = build_images(layers);
    let worn = &mut terrain.extension;
    worn.albedo = images.add(albedo);
    worn.normals = images.add(normals);
    worn.params.surf_ready = 1.0;
    worn.params.bc_rock = layers.rock_mean.into();
    worn.params.mean_l = layers.mean_l.into();
    if !ripples {
        worn.params.tex_nrm_k = 0.0;
    }
}

fn picture(shown: Ground3) -> Image {
    picture_with(shown, None)
}

fn picture_with(shown: Ground3, grain: Option<Grain>) -> Image {
    let _serial = render_lock();
    let (place, key) = beach();
    let (planet, config) = planet_source();
    let climate: HpfFaces = shipped_climate(1337).expect("the default globe ships its climate");
    let row = block_on(build_patch_sliced(planet, &climate, config, key));
    let dir = CHART.dir(place.face, f64::from(place.u), f64::from(place.v));
    let frame = Frame::above(dir, RADIUS + planet.height(dir.to_array(), RADIUS), VIEW_ALTITUDE_M, VIEW_PITCH_DEG);
    let origin = FloatingOrigin { position: frame.position };
    let terrain_frame = TerrainFrame { centre: DVec3::ZERO, radius: RADIUS, relief_scale: planet.relief(RADIUS) };
    let mut app = headless_app();
    app.add_plugins((TerrainPipelinePlugin, SandMaterialPlugin)).insert_resource(origin).insert_resource(terrain_frame);
    app.finish();
    app.cleanup();
    app.update();
    let target = add_target(&mut app, TextureFormat::Rgba8UnormSrgb);
    spawn_view(&mut app, &target, SKY_COLOUR, &frame, 1.0);
    app.update();
    app.update();
    let seat = Transform::from_translation((row.origin - frame.position).as_vec3());
    let handle = app.world().resource::<TerrainMaterialHandle>().0.clone();
    if shown == Ground3::Base {
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(terrain_mesh(&row));
        app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(handle), seat));
    } else {
        let ground = PlanetGround::new(planet.clone(), CHART);
        let relief = settled(&match shown {
            Ground3::Shovelled { strokes, .. } => shovelled(&ground, place, strokes),
            Ground3::Dug { .. } => dug_at(&ground, &[place]),
            _ => Sand::new(),
        });
        let touched = Plot::of(key, RADIUS).touched(&relief, 16);
        let mesh = mesh_asset(sand_mesh(&row, key, 16, &relief, &CHART, &touched));
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        let mut terrain = app.world().resource::<Assets<TerrainMaterial>>().get(&handle).unwrap().clone();
        if let Some(Grain { ripples, .. }) = grain {
            wear_grain(&mut terrain, &mut app.world_mut().resource_mut::<Assets<Image>>(), ripples);
        }
        let mut look = app.world_mut().resource_scope(|world, mut materials: Mut<Assets<SandMaterial>>| dress(None, &terrain, &mut materials, &mut world.resource_mut::<Assets<ShaderBuffer>>())).unwrap();
        look.frame = SandFrame::seen(&terrain_frame, &origin, Vec3::ZERO, (-frame.sun_to).as_vec3(), 0.0, 1.0);
        look.frame.tex_cam_frac += grain.map_or(Vec3::ZERO, |grain| grain.shift);
        let material = look.material.clone();
        app.insert_resource(look);
        app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), seat, bevy::mesh::MeshTag::new(crate::planet_lod::atlas::NEVER_MORPHED.to_bits())));
    }
    if matches!(shown, Ground3::Dug { shadows: true } | Ground3::Shovelled { shadows: true, .. }) {
        for mut light in app.world_mut().query::<&mut DirectionalLight>().iter_mut(app.world_mut()) {
            light.shadow_maps_enabled = true;
        }
    }
    capture(&mut app, target, "dug sand")
}

#[test]
fn the_sand_shaders_draw_untouched_ground_as_the_terrain_does_and_a_hole_with_shadows() {
    let base = picture(Ground3::Base);
    let undug = picture(Ground3::Undug);
    assert!(mean_change(&base, &undug) < 0.0005, "{}", mean_change(&base, &undug));
    let dug = picture(Ground3::Dug { shadows: false });
    write_png(&dug, "sand-view-dug");
    assert!(mean_change(&base, &dug) > 0.004, "{}", mean_change(&base, &dug));
    let shaded = picture(Ground3::Dug { shadows: true });
    write_png(&shaded, "sand-view-dug-shadows");
    assert!(mean_change(&base, &shaded) > 0.004);
}
