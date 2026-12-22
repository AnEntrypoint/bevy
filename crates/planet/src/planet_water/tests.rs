use super::leaves::*;
use super::mesh::*;
use super::surface::{UNDERWATER_BELOW_M, sea_faces};
use super::tiles::{CAPACITY_STEP, TileChange, WaterTiles, write_runs};
use super::waves::*;
use super::world_clock::WorldClockNow;
use crate::planet_lod::quadtree::NodeKey;
use crate::testkit::{cases, close, parse};
use bevy::math::DVec3;
use jayzee_world::clock::WorldClock;
use jayzee_world::sea;
use serde_json::Value;
use std::ops::Range;
use std::sync::OnceLock;

const EXACT: f64 = 1e-9;
const MEAN_TOLERANCE: f64 = 1e-9;
const RADIUS_TOLERANCE_M: f64 = 1e-3;
const TILE_FIRST_NODE: NodeKey = NodeKey { face: 4, level: 11, x: 1000, y: 1500 };

pub(super) fn fixture() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| parse(include_str!("../../../../testdata/parity/spoint-planet-waves.json")))
}

fn number(value: &Value, name: &str) -> f64 {
    value[name].as_f64().unwrap()
}

fn point(value: &Value) -> Point {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn octaves(case: &Value) -> Range<usize> {
    number(case, "start") as usize..number(case, "end") as usize
}

fn key(value: &Value) -> NodeKey {
    let at = |i: usize| value[i].as_u64().unwrap();
    NodeKey { face: at(0) as u8, level: at(1) as u8, x: at(2) as u32, y: at(3) as u32 }
}

#[test]
fn constants_match_the_reference_sources() {
    let constants = &fixture()["constants"];
    let (tsl, water, mean) = (&constants["tsl/sea-waves-tsl.js"], &constants["tsl/water-tsl.js"], &constants["sea-waves.js"]);
    let expected = [
        (tsl, "SEA_OCTAVES", SEA_OCTAVES as f64),
        (tsl, "SEA_FREQ", SEA_FREQ),
        (tsl, "SEA_SPEED", SEA_SPEED),
        (tsl, "SEA_AMP_M", SEA_AMP_M),
        (tsl, "SEA_OCTAVE_ANGLE", SEA_OCTAVE_ANGLE),
        (tsl, "SEA_FREQ_LF", SEA_FREQ_LF),
        (mean, "BASE_AMP_M", SEA_AMP_M),
        (mean, "OCTAVES", SEA_OCTAVES as f64),
        (water, "SLOPE_EPS_M", SLOPE_EPS_M),
        (water, "SLOPE_EPS_LF_M", SLOPE_EPS_LF_M),
        (water, "WAVE_TILE_M", WAVE_TILE_M),
        (water, "WATER_GRID", WATER_GRID as f64),
        (water, "WATER_MAX_LEVEL", f64::from(WATER_MAX_LEVEL)),
        (water, "LAND_ABOVE_SEA_DISCARD_M", LAND_ABOVE_SEA_DISCARD_M),
        (water, "UNDERWATER_BELOW_M", UNDERWATER_BELOW_M),
    ];
    for (source, name, got) in expected {
        close(got, source[name].as_f64().unwrap(), 0.0, name);
    }
    let ocean = &water["DEFAULT_OCEAN"];
    close(DEFAULT_AMPLITUDE, number(ocean, "amplitude"), 0.0, "default amplitude");
    close(DEFAULT_CHOPPINESS, number(ocean, "choppiness"), 0.0, "default choppiness");
    close(DEFAULT_FOAM, number(ocean, "foam"), 0.0, "default foam");
}

#[test]
fn noise_and_octave_match_the_reference_nodes() {
    let noise = cases(fixture(), "noise");
    let octave_cases = cases(fixture(), "octave");
    assert_eq!((noise.len(), octave_cases.len()), (7, 35));
    for case in noise {
        close(super::waves::noise(point(&case["p"])), number(case, "v"), EXACT, &format!("noise {}", case["p"]));
    }
    for case in octave_cases {
        close(octave(point(&case["p"]), number(case, "choppy")), number(case, "v"), EXACT, &format!("octave {} {}", case["p"], case["choppy"]));
    }
}

#[test]
fn sea_height_matches_the_reference_over_time_windows_and_oceans() {
    let heights = cases(fixture(), "height");
    assert_eq!(heights.len(), 6 * 4 * 3 * 5);
    for case in heights {
        let got = sea_height(point(&case["p"]), number(case, "t"), octaves(case), number(case, "amp"), number(case, "choppy"));
        close(got, number(case, "h"), EXACT, &format!("seaHeight {case}"));
    }
}

#[test]
fn low_frequency_height_and_slope_match_the_reference() {
    let lows = cases(fixture(), "heightLF");
    assert_eq!(lows.len(), 6 * 4 * 3);
    for case in lows {
        let (p, t, amp, choppy) = (point(&case["p"]), number(case, "t"), number(case, "amp"), number(case, "choppy"));
        close(sea_height_lf(p, t, amp, choppy), number(case, "h"), EXACT, &format!("seaHeightLF {case}"));
        let slope = sea_slope_lf(p, t, amp, choppy);
        for axis in 0..2 {
            close(slope[axis], case["s"][axis].as_f64().unwrap(), 1e-7, &format!("slope LF axis {axis} {case}"));
        }
    }
}

#[test]
fn high_frequency_slope_matches_the_reference_differences() {
    let slopes = cases(fixture(), "slope");
    assert_eq!(slopes.len(), 6 * 4 * 3 * 5);
    for case in slopes {
        let slope = sea_slope(point(&case["p"]), number(case, "t"), octaves(case), number(case, "amp"), number(case, "choppy"));
        for axis in 0..2 {
            close(slope[axis], case["s"][axis].as_f64().unwrap(), 1e-7, &format!("slope axis {axis} {case}"));
        }
    }
}

#[test]
fn tangent_normal_is_the_unit_normal_of_the_slope() {
    let flat = tangent_normal([0.0, 0.0]);
    assert_eq!(flat, [0.0, 0.0, 1.0]);
    let tilted = tangent_normal([0.6, -0.8]);
    close(tilted[0], -0.6 / 2f64.sqrt(), EXACT, "normal x");
    close(tilted[1], 0.8 / 2f64.sqrt(), EXACT, "normal y");
    close(tilted[2], 1.0 / 2f64.sqrt(), EXACT, "normal z");
}

#[test]
fn sea_height_mean_matches_the_reference_grid_average() {
    let means = cases(fixture(), "mean");
    assert_eq!(means.len(), 3);
    for case in means {
        close(sea_height_mean(number(case, "choppy"), number(case, "amp")), number(case, "v"), MEAN_TOLERANCE, &format!("seaHeightMean {case}"));
    }
}

#[test]
fn the_shared_sea_is_the_reference_sea_on_the_faces_of_the_quadtree() {
    assert_eq!(sea::FACES.map(|[normal, u, v]| (normal, u, v)), crate::height::anchor::FACE_FRAME);
    assert_eq!((sea::OCTAVES, sea::AMPLITUDE_M, sea::CHOPPINESS), (SEA_OCTAVES, SEA_AMP_M, DEFAULT_CHOPPINESS));
    assert_eq!(Some(sea::UNIT_MEAN_M), shipped_sea_height_mean(DEFAULT_CHOPPINESS, 1.0));
    for step in 0..500 {
        let (t, p) = (f64::from(step) * 7.31, [f64::from(step) * 13.7 - 900.0, 40_000.0 - f64::from(step) * 5.9]);
        close(sea::unit_height(t, p), sea_height(p, t, 0..SEA_OCTAVES, 1.0, DEFAULT_CHOPPINESS), 1e-6, &format!("sea at {p:?} after {t} s"));
    }
}

#[test]
fn cameras_far_apart_are_given_the_same_waves_over_the_same_place() {
    const RADIUS: f64 = 63_600.0;
    let now = WorldClockNow { clock: WorldClock { seed: 5, tick: 987_654_321 }, fraction: 0.5, ..WorldClockNow::default() };
    let place = DVec3::new(0.31, 0.22, 0.93).normalize() * RADIUS;
    let phase_over = |camera: DVec3| {
        let face = &sea_faces(camera, RADIUS, &now)[4];
        let local = |p: DVec3| [p.dot(face.axis_u.as_dvec3()), p.dot(face.axis_v.as_dvec3()), p.dot(face.axis_n.as_dvec3())];
        let (from, to) = (local(camera), local(place));
        let offset = [0, 1].map(|k| ((to[k] / to[2]).atan() - (from[k] / from[2]).atan()) * RADIUS * SEA_FREQ);
        let phase = face.phases[0];
        [0, 1].map(|k| f64::from(phase.cell[k]) + f64::from(phase.part[k]) + offset[k])
    };
    let here = phase_over(place + DVec3::Y * 3.0);
    for away in [DVec3::X * 900.0, DVec3::Y * -2500.0, DVec3::new(1500.0, 1500.0, -700.0)] {
        let there = phase_over(place + away);
        for axis in 0..2 {
            close(there[axis], here[axis], 1e-6, &format!("lattice point {axis} from {away}"));
        }
    }
}

#[test]
fn lattice_and_indices_match_the_reference_grid_geometry() {
    let grid = &fixture()["grid"];
    let vertices = grid["vertices"].as_array().unwrap();
    assert_eq!(vertices.len(), LATTICE_POINTS * 3);
    for point in 0..LATTICE_POINTS {
        let [u, v] = lattice_coordinate(point);
        close(u, vertices[point * 3].as_f64().unwrap(), 1e-7, &format!("u {point}"));
        close(v, vertices[point * 3 + 1].as_f64().unwrap(), 1e-7, &format!("v {point}"));
    }
    let wanted: Vec<u32> = grid["indices"].as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as u32).collect();
    assert_eq!(instance_indices(), wanted);
}

fn gate_height(dir: DVec3) -> f64 {
    let gate = &fixture()["surface"]["gate"];
    number(gate, "amplitude") * (number(gate, "kx") * dir.x + number(gate, "phase")).sin() * (number(gate, "ky") * dir.y).cos() + number(gate, "tilt") * dir.z + number(gate, "base")
}

#[test]
fn leaf_set_clamps_dedupes_and_drops_dry_instances_like_setquads() {
    let surface = &fixture()["surface"];
    let leaves: Vec<NodeKey> = surface["input"].as_array().unwrap().iter().map(key).collect();
    let wanted: Vec<NodeKey> = surface["kept"].as_array().unwrap().iter().map(key).collect();
    assert_eq!((leaves.len(), wanted.len()), (21, 8));
    let got: Vec<NodeKey> = water_instances(&leaves, gate_height).iter().map(|instance| instance.key).collect();
    assert_eq!(got, wanted);
}

#[test]
fn instances_carry_the_land_height_of_every_lattice_point() {
    let instances = water_instances(&[TILE_FIRST_NODE], |dir| dir.x * 100.0 - 50.0);
    assert_eq!(instances.len(), 1);
    for point in 0..LATTICE_POINTS {
        let want = lattice_dir(TILE_FIRST_NODE, point).x * 100.0 - 50.0;
        close(f64::from(instances[0].land[point]), want, 1e-4, &format!("land {point}"));
    }
}

#[test]
fn water_mesh_has_the_reference_grid_and_sits_exactly_on_the_sea_radius() {
    const RADIUS: f64 = 6_360_000.0;
    let reference = &fixture()["grid"];
    let (points, indices) = (reference["vertices"].as_array().unwrap().len() / 3, reference["indices"].as_array().unwrap().len());
    let keys = [TILE_FIRST_NODE, NodeKey { face: 2, level: 11, x: 1024, y: 1024 }];
    let instances = water_instances(&keys, |_| -10.0);
    let origin = TILE_FIRST_NODE.centre_dir() * RADIUS;
    let mesh = build_water_mesh(&instances, RADIUS, origin);
    assert_eq!((mesh.positions.len(), mesh.indices.len()), (points * 2, indices * 2));
    assert_eq!(mesh.indices[indices..indices + 6], mesh.indices[..6].iter().map(|index| index + points as u32).collect::<Vec<_>>()[..]);
    for position in &mesh.positions[..points] {
        let world = DVec3::new(f64::from(position[0]), f64::from(position[1]), f64::from(position[2])) + origin;
        close(world.length(), RADIUS, RADIUS_TOLERANCE_M, "vertex radius");
    }
    assert!(mesh.land.iter().all(|land| land[0] == -10.0));
}

#[test]
fn leaves_deeper_than_the_water_maximum_collapse_onto_their_level_eleven_ancestor() {
    let deep = NodeKey { face: 1, level: 14, x: 8000, y: 12000 };
    let ancestor = clamp_level(deep);
    assert_eq!(ancestor, NodeKey { face: 1, level: WATER_MAX_LEVEL, x: 1000, y: 1500 });
    assert_eq!(clamp_level(ancestor), ancestor);
    let shallow = NodeKey { face: 1, level: 6, x: 3, y: 5 };
    assert_eq!(clamp_level(shallow), shallow);
}

fn tiles_at(step: u32, count: u32) -> Vec<WaterInstance> {
    let keys: Vec<NodeKey> = (0..count).map(|n| NodeKey { face: 4, level: 11, x: 900 + (step + n) % 40, y: 1500 + (step + n) / 40 }).collect();
    water_instances(&keys, |dir| dir.x * 3.0 - 20.0)
}

#[test]
fn slot_writes_leave_the_buffer_equal_to_a_mesh_of_the_current_tiles() {
    const RADIUS: f64 = 63_600.0;
    let mut tiles = WaterTiles::default();
    let mut buffer: Vec<TileVertices> = Vec::new();
    let (mut rebuilds, mut moved_tiles, mut anchors) = (0, 0, std::collections::BTreeSet::new());
    for step in 0..400u32 {
        let instances = tiles_at(step, 90 + (step * 7) % 20);
        let camera = TILE_FIRST_NODE.centre_dir() * (RADIUS + 60.0) + DVec3::X * f64::from(step) * 9.0;
        match tiles.update(&instances, RADIUS, camera) {
            TileChange::None => {}
            TileChange::Rebuild => {
                rebuilds += 1;
                buffer = tiles.slots().iter().map(|slot| slot.as_ref().map_or(EMPTY_TILE, |instance| tile_vertices(instance, RADIUS, tiles.anchor()))).collect();
            }
            TileChange::Write(writes) => {
                moved_tiles += writes.len();
                for (first, run) in write_runs(writes) {
                    buffer[first as usize..first as usize + run.len()].copy_from_slice(&run);
                }
            }
        }
        anchors.insert(tiles.anchor().x.to_bits());
        let mut held: Vec<TileVertices> = buffer.iter().filter(|tile| **tile != EMPTY_TILE).copied().collect();
        let mut wanted: Vec<TileVertices> = instances.iter().map(|instance| tile_vertices(instance, RADIUS, tiles.anchor())).collect();
        let order = |a: &TileVertices, b: &TileVertices| a.as_flattened().iter().zip(b.as_flattened()).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal);
        held.sort_by(order);
        wanted.sort_by(order);
        assert!(held == wanted, "step {step}: the buffer holds other tiles than the selection");
    }
    assert_eq!(rebuilds, 1, "the sea never outgrew its slots");
    assert_eq!(anchors.len(), 4, "3.6 km of travel moves the anchor every 1024 m");
    assert!(moved_tiles < 400 * 30, "{moved_tiles} tiles written over 400 steps");
}

#[test]
fn slots_grow_and_shrink_with_the_sea_and_an_unchanged_sea_writes_nothing() {
    let camera = TILE_FIRST_NODE.centre_dir() * 63_700.0;
    let mut tiles = WaterTiles::default();
    assert!(matches!(tiles.update(&tiles_at(0, 10), 63_600.0, camera), TileChange::Rebuild));
    assert_eq!(tiles.slots().len(), CAPACITY_STEP);
    assert!(matches!(tiles.update(&tiles_at(0, 10), 63_600.0, camera), TileChange::None));
    assert!(matches!(tiles.update(&tiles_at(0, 600), 63_600.0, camera), TileChange::Rebuild));
    assert_eq!(tiles.slots().len(), 768);
    assert!(matches!(tiles.update(&tiles_at(0, 10), 63_600.0, camera), TileChange::Rebuild));
    assert_eq!(tiles.slots().len(), CAPACITY_STEP);
}
