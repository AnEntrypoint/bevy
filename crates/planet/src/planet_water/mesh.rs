use super::leaves::{LATTICE, LATTICE_POINTS, SEA_LEVEL_M, WATER_GRID, WaterInstance, lattice_dir};
use bevy::math::DVec3;

const HASH_MULTIPLIER: u32 = 0x45d9f3b;
const FLIP_BIT: u32 = 17;

#[derive(Clone, Debug)]
pub struct WaterMesh {
    pub positions: Vec<[f32; 3]>,
    pub dirs: Vec<[f32; 3]>,
    pub land: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

fn diagonal_flipped(x: u32, y: u32) -> bool {
    let mix = |h: u32| (h ^ (h >> 16)).wrapping_mul(HASH_MULTIPLIER);
    let hashed = mix(mix(x | (y << 16)));
    ((hashed ^ (hashed >> 16)) >> FLIP_BIT) & 1 == 1
}

pub fn instance_indices() -> Vec<u32> {
    let mut indices = Vec::with_capacity(WATER_GRID * WATER_GRID * 6);
    for y in 1..=WATER_GRID as u32 {
        for x in 1..=WATER_GRID as u32 {
            let a = (y - 1) * LATTICE as u32 + (x - 1);
            let (b, c, d) = (a + 1, a + LATTICE as u32, a + LATTICE as u32 + 1);
            indices.extend(if diagonal_flipped(x, y) { [a, c, d, a, d, b] } else { [a, c, b, b, c, d] });
        }
    }
    indices
}

fn to_f32(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

pub const VERTEX_FLOATS: usize = 8;
pub type TileVertices = [[f32; VERTEX_FLOATS]; LATTICE_POINTS];
pub const EMPTY_TILE: TileVertices = [[0.0; VERTEX_FLOATS]; LATTICE_POINTS];

pub fn tile_vertices(instance: &WaterInstance, radius: f64, origin: DVec3) -> TileVertices {
    std::array::from_fn(|point| {
        let dir = lattice_dir(instance.key, point);
        let ([x, y, z], [dx, dy, dz]) = (to_f32(dir * (radius + SEA_LEVEL_M) - origin), to_f32(dir));
        [x, y, z, dx, dy, dz, instance.land[point], 0.0]
    })
}

pub fn build_slot_mesh(slots: &[Option<WaterInstance>], radius: f64, origin: DVec3) -> WaterMesh {
    let local = instance_indices();
    let mut mesh = WaterMesh { positions: Vec::new(), dirs: Vec::new(), land: Vec::new(), indices: Vec::new() };
    for slot in slots {
        let base = mesh.positions.len() as u32;
        for [x, y, z, dx, dy, dz, land, pad] in slot.as_ref().map_or(EMPTY_TILE, |instance| tile_vertices(instance, radius, origin)) {
            mesh.positions.push([x, y, z]);
            mesh.dirs.push([dx, dy, dz]);
            mesh.land.push([land, pad]);
        }
        mesh.indices.extend(local.iter().map(|index| base + index));
    }
    mesh
}

#[cfg(test)]
pub fn build_water_mesh(instances: &[WaterInstance], radius: f64, origin: DVec3) -> WaterMesh {
    build_slot_mesh(&instances.iter().copied().map(Some).collect::<Vec<_>>(), radius, origin)
}
