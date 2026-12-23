use super::atlas::{Row, ROW_TEXELS, TEXELS_PER_CORNER};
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
pub const PATCH_VERTICES: usize = SIDE * SIDE;
pub const PATCH_INDICES: usize = (SIDE - 1) * (SIDE - 1) * 6;
const PROBES_PER_SLICE: usize = 8;
const CORNERS_PER_SLICE: usize = 50;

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

#[derive(Clone, Debug)]
pub struct PatchRow {
    pub origin: DVec3,
    pub row: Row,
    pub min_elevation: f32,
    pub max_elevation: f32,
}

const PATCH_HEADER_BYTES: usize = 3 * 8 + 2 * 4;
const PATCH_BYTES: usize = PATCH_HEADER_BYTES + ROW_TEXELS * 16;

pub fn encode_patch(patch: &PatchRow) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(PATCH_BYTES);
    for value in patch.origin.to_array() {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&patch.min_elevation.to_le_bytes());
    bytes.extend_from_slice(&patch.max_elevation.to_le_bytes());
    for texel in &patch.row {
        for value in texel {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

pub fn decode_patch(bytes: &[u8]) -> Option<PatchRow> {
    if bytes.len() != PATCH_BYTES {
        return None;
    }
    let f64_at = |at: usize| f64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"));
    let f32_at = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
    let row: Row = (0..ROW_TEXELS).map(|texel| std::array::from_fn(|channel| f32_at(PATCH_HEADER_BYTES + (texel * 4 + channel) * 4))).collect();
    Some(PatchRow { origin: DVec3::new(f64_at(0), f64_at(8), f64_at(16)), min_elevation: f32_at(24), max_elevation: f32_at(28), row })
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

pub async fn build_patch_sliced(planet: &Planet, source: &HpfFaces, config: &QuadtreeConfig, key: NodeKey) -> PatchRow {
    note_build();
    let mut probes = Vec::with_capacity(PROBES);
    for index in 0..PROBES {
        probes.push(probe(planet, config.radius, key, index));
        if (index + 1) % PROBES_PER_SLICE == 0 {
            yield_slice().await;
        }
    }
    let radius = config.radius;
    let mut shapes = Vec::with_capacity(CORNER_COUNT);
    let mut climate = Vec::with_capacity(CORNER_COUNT);
    for n in 0..CORNER_COUNT {
        let corner = shape(&probes, radius, n % CORNERS, n / CORNERS);
        climate.push(climate_at(source, corner.dir));
        shapes.push(corner);
        if (n + 1) % CORNERS_PER_SLICE == 0 {
            yield_slice().await;
        }
    }
    let mut coarse = Vec::with_capacity(COARSE_PROBES);
    if let Some(parent) = key.parent() {
        for index in 0..COARSE_PROBES {
            coarse.push(coarse_probe(planet, radius, key, parent, &probes, index));
            if (index + 1) % PROBES_PER_SLICE == 0 {
                yield_slice().await;
            }
        }
    }
    patch_row(key, radius, planet.relief(radius), &shapes, &climate, &coarse)
}

const COARSE_SIDE: usize = 7;
const COARSE_PROBES: usize = COARSE_SIDE * COARSE_SIDE - 1;

fn coarse_start(key: NodeKey) -> [usize; 2] {
    [key.x, key.y].map(|side| (side & 1) as usize * (GRID_CELLS / 2))
}

fn coarse_probe(planet: &Planet, radius: f64, key: NodeKey, parent: NodeKey, own: &[Probe], index: usize) -> Probe {
    let start = coarse_start(key);
    let corner = [start[0] + index % COARSE_SIDE, start[1] + index / COARSE_SIDE];
    let shared = [(corner[0], key.x), (corner[1], key.y)].map(|(at, side)| (2 * at).checked_sub((side & 1) as usize * GRID_CELLS).filter(|own| *own < CORNERS));
    if let [Some(x), Some(y)] = shared {
        return own[y * CORNERS + x];
    }
    let dir = parent.dir(corner[0] as f64 / GRID_CELLS as f64, corner[1] as f64 / GRID_CELLS as f64);
    Probe { dir, height: height_at(planet, radius, dir) }
}

fn coarse_surface(key: NodeKey, radius: f64, coarse: &[Probe], cx: usize, cy: usize) -> (DVec3, DVec3) {
    let at = |x: usize, y: usize| {
        let position = |sample: Probe| sample.dir * (radius + sample.height);
        let here = coarse[y * COARSE_SIDE + x];
        (position(here), facing_out(position(here), position(coarse[y * COARSE_SIDE + x + 1]), position(coarse[(y + 1) * COARSE_SIDE + x]), here.dir))
    };
    let between = |a: (DVec3, DVec3), b: (DVec3, DVec3)| ((a.0 + b.0) * 0.5, (a.1 + b.1).normalize());
    let halves = [cx + (key.x & 1) as usize, cy + (key.y & 1) as usize];
    let ([x, y], start) = (halves.map(|half| half / 2), coarse_start(key));
    match halves.map(|half| half % 2 == 1) {
        [false, false] => at(x, y),
        [true, false] => between(at(x, y), at(x + 1, y)),
        [false, true] => between(at(x, y), at(x, y + 1)),
        [true, true] if diagonal_flipped((start[0] + x + 1) as u32, (start[1] + y + 1) as u32) => between(at(x, y), at(x + 1, y + 1)),
        [true, true] => between(at(x + 1, y), at(x, y + 1)),
    }
}

fn patch_row(key: NodeKey, radius: f64, relief: f64, shapes: &[Shape], climate: &[[f32; 2]], coarse: &[Probe]) -> PatchRow {
    let origin = key.centre_dir() * radius;
    let drop = skirt_drop(key.size_m(radius), relief);
    let mut row = Vec::with_capacity(ROW_TEXELS);
    let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
    for (corner, (s, [temperature, humidity])) in shapes.iter().zip(climate).enumerate() {
        let (cx, cy) = (corner % CORNERS, corner / CORNERS);
        let edge = cx == 0 || cy == 0 || cx == GRID_CELLS || cy == GRID_CELLS;
        let [px, py, pz] = to_f32(s.dir * (radius + s.height) - origin);
        let [sx, sy, sz] = if edge { to_f32(s.dir * (radius + s.height - drop) - origin) } else { [px, py, pz] };
        let [nx, ny, nz] = to_f32(s.normal);
        let (rise, [mx, my, mz]) = if coarse.is_empty() {
            (0.0, [nx, ny, nz])
        } else {
            let (position, normal) = coarse_surface(key, radius, coarse, cx, cy);
            (position.length() - (radius + s.height), to_f32(normal))
        };
        row.extend([[px, py, pz, s.height as f32], [sx, sy, sz, *temperature], [nx, ny, nz, *humidity], [mx, my, mz, rise as f32]]);
        lowest = lowest.min(s.height);
        highest = highest.max(s.height);
    }
    PatchRow { origin, row, min_elevation: lowest as f32, max_elevation: highest as f32 }
}

pub fn mesh_from_row(patch: &PatchRow) -> PatchMesh {
    let mut mesh = PatchMesh {
        origin: patch.origin,
        positions: Vec::with_capacity(PATCH_VERTICES),
        normals: Vec::with_capacity(PATCH_VERTICES),
        indices: patch_indices(),
        climate: Vec::with_capacity(PATCH_VERTICES),
        height: Vec::with_capacity(PATCH_VERTICES),
        min_elevation: patch.min_elevation,
        max_elevation: patch.max_elevation,
    };
    for y in 0..SIDE {
        for x in 0..SIDE {
            let column = corner_index(x, y) * TEXELS_PER_CORNER;
            let (surface, skirt, facing) = (patch.row[column], patch.row[column + 1], patch.row[column + 2]);
            let position = if is_ring(x) || is_ring(y) { skirt } else { surface };
            mesh.positions.push([position[0], position[1], position[2]]);
            mesh.normals.push([facing[0], facing[1], facing[2]]);
            mesh.climate.push([skirt[3], facing[3]]);
            mesh.height.push(surface[3]);
        }
    }
    mesh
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
    Shape { dir: here.dir, height: here.height, normal: facing_out(position(here), position(along_u), position(along_v), here.dir) }
}

fn facing_out(here: DVec3, along_u: DVec3, along_v: DVec3, up: DVec3) -> DVec3 {
    let facing = (along_u - here).cross(along_v - here).normalize();
    if facing.dot(up) < 0.0 { -facing } else { facing }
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

#[cfg(test)]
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

    const FIXTURE: &str = include_str!("../../../../testdata/parity/spoint-planet-patch.json");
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

    #[test]
    fn a_patch_row_survives_the_worker_encoding_bit_for_bit() {
        let radius = 63_600.0;
        let config = QuadtreeConfig::reference(radius, 1080.0, FRAC_PI_3);
        let row = bevy::tasks::block_on(build_patch_sliced(&planet_of(radius), baked(), &config, NodeKey { face: 2, level: 5, x: 11, y: 7 }));
        let bytes = encode_patch(&row);
        let decoded = decode_patch(&bytes).expect("a whole patch decodes");
        assert_eq!(decoded.origin.to_array().map(f64::to_bits), row.origin.to_array().map(f64::to_bits));
        assert_eq!((decoded.min_elevation.to_bits(), decoded.max_elevation.to_bits()), (row.min_elevation.to_bits(), row.max_elevation.to_bits()));
        assert!(decoded.row.len() == row.row.len() && decoded.row.iter().zip(&row.row).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)));
        assert!(decode_patch(&bytes[1..]).is_none());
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
    fn the_sliced_row_rebuilds_the_reference_patch_bit_for_bit() {
        let fixture = parse(FIXTURE);
        for case in cases(&fixture, "cases") {
            let radius = case["radius"].as_f64().unwrap();
            let planet = planet_of(radius);
            let config = QuadtreeConfig::reference(radius, 1080.0, FRAC_PI_3);
            let key = key_of(case);
            let reference = build_patch(&planet, baked(), &config, key);
            let patch = bevy::tasks::block_on(build_patch_sliced(&planet, baked(), &config, key));
            assert_eq!(patch.row.len(), ROW_TEXELS);
            assert_eq!((patch.min_elevation, patch.max_elevation), (reference.min_elevation, reference.max_elevation));
            let mesh = mesh_from_row(&patch);
            assert_eq!(mesh.origin, reference.origin);
            assert_eq!(mesh.positions, reference.positions, "{key:?} positions");
            assert_eq!(mesh.normals, reference.normals, "{key:?} normals");
            assert_eq!(mesh.climate, reference.climate, "{key:?} climate");
            assert_eq!(mesh.height, reference.height, "{key:?} height");
            assert_eq!(mesh.indices, reference.indices);
            assert_eq!(mesh.positions.len(), PATCH_VERTICES);
            assert_eq!(mesh.indices.len(), PATCH_INDICES);
        }
    }

    #[test]
    fn a_patch_carries_the_drawn_surface_of_its_parent() {
        let radius = 63_600.0;
        let planet = planet_of(radius);
        let config = QuadtreeConfig::reference(radius, 1080.0, FRAC_PI_3);
        let row_of = |key: NodeKey| bevy::tasks::block_on(build_patch_sliced(&planet, baked(), &config, key));
        let corner_of = |patch: &PatchRow, x: usize, y: usize| {
            let at = (y * CORNERS + x) * TEXELS_PER_CORNER;
            let vector = |texel: [f32; 4]| DVec3::new(f64::from(texel[0]), f64::from(texel[1]), f64::from(texel[2]));
            (patch.origin + vector(patch.row[at]), vector(patch.row[at + 2]), vector(patch.row[at + 3]), f64::from(patch.row[at + 3][3]))
        };
        let (parent, coarse) = (0..40)
            .map(|step| NodeKey { face: 2, level: 9, x: 11 + step * 12, y: 305 })
            .map(|key| (key, row_of(key)))
            .max_by(|a, b| (a.1.max_elevation - a.1.min_elevation).total_cmp(&(b.1.max_elevation - b.1.min_elevation)))
            .unwrap();
        let mut largest: f64 = 0.0;
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let fine = row_of(NodeKey { face: 2, level: 10, x: parent.x * 2 + dx, y: parent.y * 2 + dy });
            for y in 0..CORNERS {
                for x in 0..CORNERS {
                    let (position, _, normal, rise) = corner_of(&fine, x, y);
                    let raised = position + position.normalize() * rise;
                    let halves = [x + 9 * dx as usize, y + 9 * dy as usize];
                    largest = largest.max(rise.abs());
                    let [cell_x, cell_y] = halves.map(|half| half / 2);
                    let ends = match halves.map(|half| half % 2 == 1) {
                        [false, false] => [(0, 0), (0, 0)],
                        [true, false] => [(0, 0), (1, 0)],
                        [false, true] => [(0, 0), (0, 1)],
                        [true, true] if diagonal_flipped(cell_x as u32 + 1, cell_y as u32 + 1) => [(0, 0), (1, 1)],
                        [true, true] => [(1, 0), (0, 1)],
                    };
                    let [a, b] = ends.map(|(ex, ey)| corner_of(&coarse, cell_x + ex, cell_y + ey));
                    assert!(raised.distance((a.0 + b.0) * 0.5) < 0.05, "child {dx} {dy} corner {x} {y} lies {} m off its parent's surface", raised.distance((a.0 + b.0) * 0.5));
                    assert!(normal.distance((a.1 + b.1).normalize()) < 1.0e-5, "child {dx} {dy} corner {x} {y} normal");
                }
            }
        }
        assert!(largest > 0.1, "the levels differ by {largest} m at most, so the test shows nothing");
        let root = row_of(NodeKey { face: 0, level: 0, x: 0, y: 0 });
        assert!((0..CORNER_COUNT).all(|corner| root.row[corner * TEXELS_PER_CORNER + 3][3] == 0.0));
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
