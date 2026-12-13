use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy_jayzee::engine::grid::Grid;
use bevy_jayzee::engine::heightfield::Heightfield;

#[derive(Resource, Clone)]
pub struct GroundField(pub Heightfield);

impl GroundField {
    pub fn from_grid(grid: &Grid) -> Self {
        Self(Heightfield::from_grid(grid))
    }
}

pub fn mesh(field: &Heightfield) -> Mesh {
    let cols = field.w + 1;
    let mut positions = Vec::with_capacity(cols * (field.h + 1));
    let mut uvs = Vec::with_capacity(cols * (field.h + 1));
    for cy in 0..=field.h {
        for cx in 0..=field.w {
            positions.push([cx as f32, field.corner(cx, cy), cy as f32]);
            uvs.push([cx as f32 / field.w as f32, cy as f32 / field.h as f32]);
        }
    }
    let mut indices: Vec<u32> = Vec::with_capacity(field.w * field.h * 6);
    for y in 0..field.h {
        for x in 0..field.w {
            let a = y * cols + x;
            let c = a + cols;
            let steep_main = (positions[a][1] - positions[c + 1][1]).abs();
            let steep_anti = (positions[a + 1][1] - positions[c][1]).abs();
            let quad: [u32; 6] = if steep_main > steep_anti {
                [a as u32, c as u32, (c + 1) as u32, a as u32, (c + 1) as u32, (a + 1) as u32]
            } else {
                [a as u32, c as u32, (a + 1) as u32, (a + 1) as u32, c as u32, (c + 1) as u32]
            };
            indices.extend_from_slice(&quad);
        }
    }
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (p0, p1, p2) = (Vec3::from(positions[tri[0] as usize]), Vec3::from(positions[tri[1] as usize]), Vec3::from(positions[tri[2] as usize]));
        let n = (p1 - p0).cross(p2 - p0);
        for &v in tri {
            normals[v as usize] += n;
        }
    }
    let normals: Vec<[f32; 3]> = normals.into_iter().map(|n| n.normalize_or_zero().to_array()).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}
