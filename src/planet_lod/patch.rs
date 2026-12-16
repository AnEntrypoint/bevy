use super::guard::note_build;
use super::yield_slice::yield_slice;
use super::quadtree::{NodeKey, QuadtreeConfig};
use crate::height::Planet;
use crate::height::climate::HpfFaces;
use bevy::math::DVec3;

pub const GRID_CELLS: usize = 9;
pub const SIDE: usize = GRID_CELLS + 3;
const CORNERS: usize = GRID_CELLS + 1;
const SKIRT_PATCH_FRAC: f64 = 0.06;
const SKIRT_MIN_M: f64 = 30.0;
const HASH_MULTIPLIER: u32 = 0x45d9f3b;
const FLIP_BIT: u32 = 17;
pub const CORNER_COUNT: usize = CORNERS * CORNERS;
pub const PROBES: usize = CORNER_COUNT + 2 * CORNERS;
const PROBES_PER_SLICE: usize = 8;

#[derive(Clone, Debug)]
pub struct PatchMesh {
    pub origin: DVec3,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub climate: Vec<[f32; 2]>,
    pub height: Vec<f32>,
    pub min_elevation: f32,
    pub max_elevation: f32,
}


#[derive(Clone, Copy)]
struct Probe {
    dir: DVec3,
    height: f64,
}

fn skirt_drop(size_m: f64, relief: f64) -> f64 {
    let relief_or_one = if relief > 0.0 { relief } else { 1.0 };
    (size_m * SKIRT_PATCH_FRAC).max(relief_or_one * SKIRT_MIN_M)
}

fn grid_coordinate(vertex_index: usize) -> f64 {
    let corner = vertex_index.saturating_sub(1).min(GRID_CELLS);
    (corner as f64 * (1.0 / GRID_CELLS as f64)).clamp(0.0, 1.0)
}

fn is_ring(vertex_index: usize) -> bool {
    vertex_index == 0 || vertex_index == SIDE - 1
}

fn diagonal_flipped(x: u32, y: u32) -> bool {
    let mix = |h: u32| (h ^ (h >> 16)).wrapping_mul(HASH_MULTIPLIER);
    let hashed = mix(mix(x | (y << 16)));
    ((hashed ^ (hashed >> 16)) >> FLIP_BIT) & 1 == 1
}

pub fn patch_indices() -> Vec<u32> {
    let cells = SIDE - 1;
    let mut indices = Vec::with_capacity(cells * cells * 6);
    for y in 0..cells {
        for x in 0..cells {
            let a = (y * SIDE + x) as u32;
            let (b, c, d) = (a + 1, a + SIDE as u32, a + SIDE as u32 + 1);
            let triangles = if diagonal_flipped(x as u32, y as u32) { [a, c, d, a, d, b] } else { [a, c, b, b, c, d] };
            indices.extend(triangles);
        }
    }
    indices
}

fn height_at(planet: &Planet, radius: f64, dir: DVec3) -> f64 {
    planet.height(dir.to_array(), radius)
}

fn climate_at(source: &HpfFaces, dir: DVec3) -> [f32; 2] {
    let [_, _, temperature, humidity] = source.at_dir(dir.to_array());
    [temperature as f32, humidity as f32]
}

fn probe_coordinates(index: usize) -> (f64, f64) {
    let beyond = grid_coordinate(CORNERS) + 1.0 / GRID_CELLS as f64;
    if index < CORNER_COUNT {
        (grid_coordinate(index % CORNERS + 1), grid_coordinate(index / CORNERS + 1))
    } else if index < CORNER_COUNT + CORNERS {
        (beyond, grid_coordinate(index - CORNER_COUNT + 1))
    } else {
        (grid_coordinate(index - CORNER_COUNT - CORNERS + 1), beyond)
    }
}

fn probe(planet: &Planet, radius: f64, key: NodeKey, index: usize) -> Probe {
    let (u, v) = probe_coordinates(index);
    let dir = key.dir(u, v);
    Probe { dir, height: height_at(planet, radius, dir) }
}


fn to_f32(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

#[cfg(test)]
pub fn build_patch(planet: &Planet, source: &HpfFaces, config: &QuadtreeConfig, key: NodeKey) -> PatchMesh {
    note_build();
    let probes: Vec<Probe> = (0..PROBES).map(|index| probe(planet, config.radius, key, index)).collect();
    assemble(planet, source, config, key, &probes)
}

pub async fn build_patch_sliced(planet: &Planet, source: &HpfFaces, config: &QuadtreeConfig, key: NodeKey) -> PatchMesh {
    note_build();
    let mut probes = Vec::with_capacity(PROBES);
    for index in 0..PROBES {
        probes.push(probe(planet, config.radius, key, index));
        if (index + 1) % PROBES_PER_SLICE == 0 {
            yield_slice().await;
        }
    }
    assemble(planet, source, config, key, &probes)
}

#[derive(Clone, Copy)]
struct Shape {
    dir: DVec3,
    height: f64,
    normal: DVec3,
}

fn shape(probes: &[Probe], radius: f64, x: usize, y: usize) -> Shape {
    let n = y * CORNERS + x;
    let here = probes[n];
    let along_u = if x + 1 < CORNERS { probes[n + 1] } else { probes[CORNER_COUNT + y] };
    let along_v = if y + 1 < CORNERS { probes[n + CORNERS] } else { probes[CORNER_COUNT + CORNERS + x] };
    let position = |sample: Probe| sample.dir * (radius + sample.height);
    let facing = (position(along_u) - position(here)).cross(position(along_v) - position(here)).normalize();
    let normal = if facing.dot(here.dir) < 0.0 { -facing } else { facing };
    Shape { dir: here.dir, height: here.height, normal }
}

pub fn corner_index(x: usize, y: usize) -> usize {
    y.saturating_sub(1).min(GRID_CELLS) * CORNERS + x.saturating_sub(1).min(GRID_CELLS)
}

fn vertices(origin: DVec3, radius: f64, drop: f64, shapes: &[Shape]) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let mut positions = Vec::with_capacity(SIDE * SIDE);
    let mut normals = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let s = shapes[corner_index(x, y)];
            let skirt = if is_ring(x) || is_ring(y) { drop } else { 0.0 };
            positions.push(to_f32(s.dir * (radius + s.height - skirt) - origin));
            normals.push(to_f32(s.normal));
        }
    }
    (positions, normals)
}

fn assemble(planet: &Planet, source: &HpfFaces, config: &QuadtreeConfig, key: NodeKey, probes: &[Probe]) -> PatchMesh {
    let radius = config.radius;
    let origin = key.centre_dir() * radius;
    let drop = skirt_drop(key.size_m(radius), planet.relief(radius));
    let shapes: Vec<Shape> = (0..CORNER_COUNT).map(|n| shape(probes, radius, n % CORNERS, n / CORNERS)).collect();
    let corner_climate: Vec<[f32; 2]> = shapes.iter().map(|s| climate_at(source, s.dir)).collect();
    let (positions, normals) = vertices(origin, radius, drop, &shapes);
    let mut climate = Vec::with_capacity(SIDE * SIDE);
    let mut height = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let index = corner_index(x, y);
            climate.push(corner_climate[index]);
            height.push(shapes[index].height as f32);
        }
    }
    let heights = shapes.iter().map(|s| s.height);
    PatchMesh {
        origin,
        positions,
        normals,
        indices: patch_indices(),
        climate,
        height,
        min_elevation: heights.clone().fold(f64::INFINITY, f64::min) as f32,
        max_elevation: heights.fold(f64::NEG_INFINITY, f64::max) as f32,
    }
}

pub fn vertices_from_heights(key: NodeKey, radius: f64, relief: f64, heights: &[f64]) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let probes: Vec<Probe> = (0..PROBES)
        .map(|index| {
            let (u, v) = probe_coordinates(index);
            Probe { dir: key.dir(u, v), height: heights[index] }
        })
        .collect();
    let shapes: Vec<Shape> = (0..CORNER_COUNT).map(|n| shape(&probes, radius, n % CORNERS, n / CORNERS)).collect();
    vertices(key.centre_dir() * radius, radius, skirt_drop(key.size_m(radius), relief), &shapes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::height::{HashVersion, PlanetConfig};
    use crate::testkit::{cases, close, parse};
    use serde_json::Value;
    use std::f64::consts::FRAC_PI_3;
    use std::sync::OnceLock;

    const FIXTURE: &str = include_str!("../../testdata/parity/spoint-planet-patch.json");
    const SEED: i32 = 0x5eed1234;
    const HPF_RES: usize = 128;
    const HPF_MAX_LEVEL: u32 = 7;
    const F32_HALF_ULP: f64 = 1.2e-7;
    const LAYOUT_F32_ERROR: f64 = 6e-8;
    const POSITION_FLOOR_M: f64 = 2e-3;
    const NORMAL_TOLERANCE: f64 = 1e-4;
    const ELEVATION_FLOOR_M: f64 = 1e-3;
    const SLOPE_BOUND: f64 = 0.5;

    fn numbers(value: &Value) -> Vec<f64> {
        value.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect()
    }

    fn planet_of(radius: f64) -> Planet {
        Planet::new(&PlanetConfig { seed: SEED, hpf_res: HPF_RES, hash: HashVersion::Integer, relief_scale: None, anchor_dir: [0.0, 1.0, 0.0], radius, carves: Vec::new() })
    }

    fn baked() -> &'static HpfFaces {
        static BAKED: OnceLock<HpfFaces> = OnceLock::new();
        BAKED.get_or_init(|| HpfFaces::bake(i64::from(SEED), HPF_RES, HPF_MAX_LEVEL))
    }

    fn key_of(case: &Value) -> NodeKey {
        let field = |name: &str| case[name].as_u64().unwrap();
        NodeKey { face: field("face") as u8, level: field("level") as u8, x: field("x") as u32, y: field("y") as u32 }
    }

    fn built(case: &Value) -> PatchMesh {
        let radius = case["radius"].as_f64().unwrap();
        build_patch(&planet_of(radius), baked(), &QuadtreeConfig::reference(radius, 1080.0, FRAC_PI_3), key_of(case))
    }

    #[test]
    fn vertex_and_triangle_counts_follow_the_skirted_grid() {
        let fixture = parse(FIXTURE);
        let case = &cases(&fixture, "cases")[0];
        let mesh = built(case);
        assert_eq!(mesh.positions.len(), 144);
        assert_eq!(mesh.normals.len(), 144);
        assert_eq!(mesh.climate.len(), 144);
        assert_eq!(mesh.height.len(), 144);
        assert_eq!(mesh.indices.len() / 3, 242);
        assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
    }

    #[test]
    fn atlas_heights_rebuild_the_built_positions_and_normals() {
        let fixture = parse(FIXTURE);
        for case in cases(&fixture, "cases") {
            let radius = case["radius"].as_f64().unwrap();
            let planet = planet_of(radius);
            let key = key_of(case);
            let built = build_patch(&planet, baked(), &QuadtreeConfig::reference(radius, 1080.0, FRAC_PI_3), key);
            let heights: Vec<f64> = (0..PROBES).map(|index| probe(&planet, radius, key, index).height).collect();
            let (positions, normals) = vertices_from_heights(key, radius, planet.relief(radius), &heights);
            assert_eq!(positions.len(), built.positions.len());
            for (n, (got, want)) in positions.iter().zip(&built.positions).enumerate() {
                for axis in 0..3 {
                    close(f64::from(got[axis]), f64::from(want[axis]), POSITION_FLOOR_M, &format!("position {n} axis {axis}"));
                }
            }
            for (n, (got, want)) in normals.iter().zip(&built.normals).enumerate() {
                for axis in 0..3 {
                    close(f64::from(got[axis]), f64::from(want[axis]), NORMAL_TOLERANCE, &format!("normal {n} axis {axis}"));
                }
            }
        }
    }

    #[test]
    fn an_atlas_row_read_the_way_the_instanced_shader_reads_it_gives_back_every_vertex_exactly() {
        use crate::planet_lod::atlas::{pack_row, ROW_TEXELS, TEXELS_PER_CORNER};
        let fixture = parse(FIXTURE);
        for case in cases(&fixture, "cases") {
            let mesh = built(case);
            let row = pack_row(&mesh);
            assert_eq!(row.len(), ROW_TEXELS);
            for n in 0..SIDE * SIDE {
                let (x, y) = (n % SIDE, n / SIDE);
                let column = corner_index(x, y) * TEXELS_PER_CORNER;
                let (surface, skirt, facing) = (row[column], row[column + 1], row[column + 2]);
                let position = if is_ring(x) || is_ring(y) { &skirt[..3] } else { &surface[..3] };
                assert_eq!(position, mesh.positions[n].as_slice(), "position of vertex {n}");
                assert_eq!(&facing[..3], mesh.normals[n].as_slice(), "normal of vertex {n}");
                assert_eq!([skirt[3], facing[3]], mesh.climate[n], "climate of vertex {n}");
                assert_eq!(surface[3], mesh.height[n], "height of vertex {n}");
            }
        }
    }

    #[test]
    fn index_buffer_and_grid_layout_match_spoint() {
        let fixture = parse(FIXTURE);
        let want: Vec<u32> = numbers(&fixture["indices"]).iter().map(|&i| i as u32).collect();
        assert_eq!(patch_indices(), want);
        let layout = cases(&fixture, "layout");
        assert_eq!(layout.len(), SIDE * SIDE);
        for (n, vertex) in layout.iter().enumerate() {
            let [px, py, ring] = numbers(vertex)[..] else { panic!("layout entry {n} is not a triple") };
            let (x, y) = (n % SIDE, n / SIDE);
            close(grid_coordinate(x), px, LAYOUT_F32_ERROR, &format!("u of vertex {n}"));
            close(grid_coordinate(y), py, LAYOUT_F32_ERROR, &format!("v of vertex {n}"));
            assert_eq!(f64::from(is_ring(x) || is_ring(y)), ring, "ring flag of vertex {n}");
        }
    }

    #[test]
    fn patches_match_spoint_positions_normals_and_elevation() {
        let fixture = parse(FIXTURE);
        let all = cases(&fixture, "cases");
        assert_eq!(all.len(), 24);
        for case in all {
            let mesh = built(case);
            let name = format!("{:?} radius {}", key_of(case), case["radius"]);
            let origin = numbers(&case["origin"]);
            close(mesh.origin.distance(DVec3::from_slice(&origin)), 0.0, POSITION_FLOOR_M, &format!("{name} origin"));
            let size = case["size"].as_f64().unwrap();
            let (positions, normals) = (numbers(&case["positions"]), numbers(&case["normals"]));
            for (n, (position, normal)) in mesh.positions.iter().zip(&mesh.normals).enumerate() {
                for k in 0..3 {
                    let want = positions[3 * n + k] - origin[k];
                    let tolerance = POSITION_FLOOR_M + F32_HALF_ULP * want.abs() + LAYOUT_F32_ERROR * size;
                    close(f64::from(position[k]), want, tolerance, &format!("{name} vertex {n} position {k}"));
                    close(f64::from(normal[k]), normals[3 * n + k], NORMAL_TOLERANCE, &format!("{name} vertex {n} normal {k}"));
                }
            }
            for (got, field) in [(mesh.min_elevation, "minElevation"), (mesh.max_elevation, "maxElevation")] {
                let want = case[field].as_f64().unwrap();
                close(f64::from(got), want, ELEVATION_FLOOR_M + F32_HALF_ULP * want.abs() + SLOPE_BOUND * LAYOUT_F32_ERROR * size, &format!("{name} {field}"));
            }
        }
    }

    #[test]
    fn the_skirt_only_drops_ring_vertices() {
        let fixture = parse(FIXTURE);
        for case in cases(&fixture, "cases") {
            let mesh = built(case);
            let name = format!("{:?} radius {}", key_of(case), case["radius"]);
            let skirt = case["skirtM"].as_f64().unwrap();
            let size = case["size"].as_f64().unwrap();
            let tolerance = POSITION_FLOOR_M + 1e-6 * mesh.origin.length() + LAYOUT_F32_ERROR * size;
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let (gx, gy) = (x.saturating_sub(1).min(GRID_CELLS) + 1, y.saturating_sub(1).min(GRID_CELLS) + 1);
                    let own = mesh.positions[y * SIDE + x];
                    let inner = mesh.positions[gy * SIDE + gx];
                    let dropped = DVec3::from_array(inner.map(f64::from)).distance(DVec3::from_array(own.map(f64::from)));
                    let expected = if is_ring(x) || is_ring(y) { skirt } else { 0.0 };
                    close(dropped, expected, tolerance, &format!("{name} vertex ({x},{y}) skirt drop"));
                    assert_eq!(mesh.normals[y * SIDE + x], mesh.normals[gy * SIDE + gx], "{name} ring normal ({x},{y})");
                }
            }
        }
    }

    fn interior_vertex_source(x: usize, y: usize) -> (usize, usize) {
        (x.saturating_sub(1).min(GRID_CELLS), y.saturating_sub(1).min(GRID_CELLS))
    }

    #[test]
    fn climate_per_vertex_is_the_baked_temperature_and_humidity_at_the_undropped_direction() {
        let fixture = parse(FIXTURE);
        for case in cases(&fixture, "cases") {
            let mesh = built(case);
            let key = key_of(case);
            let name = format!("{:?} radius {}", key, case["radius"]);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let (cx, cy) = interior_vertex_source(x, y);
                    let dir = key.dir(grid_coordinate(cx + 1), grid_coordinate(cy + 1));
                    let [_, _, temperature, humidity] = baked().at_dir(dir.to_array());
                    assert_eq!(mesh.climate[y * SIDE + x], [temperature as f32, humidity as f32], "{name} vertex ({x},{y}) climate");
                }
            }
        }
    }

    #[test]
    fn climate_is_not_constant_across_a_patch() {
        let fixture = parse(FIXTURE);
        let mesh = built(&cases(&fixture, "cases")[0]);
        assert!(mesh.climate.iter().any(|c| c != &mesh.climate[0]));
    }

    #[test]
    fn skirt_vertices_carry_their_interior_neighbours_climate_and_height() {
        let fixture = parse(FIXTURE);
        for case in cases(&fixture, "cases") {
            let mesh = built(case);
            let name = format!("{:?} radius {}", key_of(case), case["radius"]);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let (cx, cy) = interior_vertex_source(x, y);
                    let neighbour = (cy + 1) * SIDE + cx + 1;
                    assert_eq!(mesh.climate[y * SIDE + x], mesh.climate[neighbour], "{name} climate ({x},{y})");
                    assert_eq!(mesh.height[y * SIDE + x], mesh.height[neighbour], "{name} height ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn height_is_the_planet_height_above_the_sphere_and_spans_the_reference_elevations() {
        let fixture = parse(FIXTURE);
        for case in cases(&fixture, "cases") {
            let mesh = built(case);
            let key = key_of(case);
            let radius = case["radius"].as_f64().unwrap();
            let planet = planet_of(radius);
            let name = format!("{:?} radius {}", key, case["radius"]);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let (cx, cy) = interior_vertex_source(x, y);
                    let dir = key.dir(grid_coordinate(cx + 1), grid_coordinate(cy + 1));
                    let want = height_at(&planet, radius, dir);
                    close(f64::from(mesh.height[y * SIDE + x]), want, F32_HALF_ULP * want.abs(), &format!("{name} vertex ({x},{y}) height"));
                }
            }
            let size = case["size"].as_f64().unwrap();
            let lowest = mesh.height.iter().copied().fold(f32::INFINITY, f32::min);
            let highest = mesh.height.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            for (got, field) in [(lowest, "minElevation"), (highest, "maxElevation")] {
                let want = case[field].as_f64().unwrap();
                close(f64::from(got), want, ELEVATION_FLOOR_M + F32_HALF_ULP * want.abs() + SLOPE_BOUND * LAYOUT_F32_ERROR * size, &format!("{name} {field} of heights"));
            }
        }
    }

    #[test]
    fn building_counts_on_the_marked_main_thread() {
        let before = crate::planet_lod::guard::builds_on_main_thread();
        crate::planet_lod::guard::mark_main_thread();
        let fixture = parse(FIXTURE);
        built(&cases(&fixture, "cases")[0]);
        assert_eq!(crate::planet_lod::guard::builds_on_main_thread(), before + 1);
    }
}
