use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use jayzee_engine::heightfield::Heightfield;

const LEVEL_AFTER_CELLS: f32 = 12.0;
const REACH_CELLS: f32 = 160.0;
const RINGS: [(f32, f32); 3] = [(0.0, 0.0), (LEVEL_AFTER_CELLS, 1.0), (REACH_CELLS, 1.0)];

struct Rim {
    at: Vec2,
    outward: Vec2,
    height: f32,
}

fn rim(field: &Heightfield) -> Vec<Rim> {
    let (w, h) = (field.w, field.h);
    let away = |at: usize, side: usize| match at {
        0 => -1.0,
        at if at == side => 1.0,
        _ => 0.0,
    };
    let point = |x: usize, y: usize| Rim { at: Vec2::new(x as f32, y as f32), outward: Vec2::new(away(x, w), away(y, h)), height: field.corner(x, y) };
    let north = (0..w).map(|x| point(x, 0));
    let east = (0..h).map(|y| point(w, y));
    let south = (1..=w).rev().map(|x| point(x, h));
    let west = (1..=h).rev().map(|y| point(0, y));
    north.chain(east).chain(south).chain(west).collect()
}

pub fn land_beyond(field: &Heightfield) -> Mesh {
    let rim = rim(field);
    let size = Vec2::new(field.w as f32, field.h as f32);
    let level = rim.iter().map(|point| point.height).sum::<f32>() / rim.len() as f32;
    let mut positions = Vec::with_capacity(rim.len() * RINGS.len());
    let mut uvs = Vec::with_capacity(positions.capacity());
    for (out, levelled) in RINGS {
        for point in &rim {
            let at = point.at + point.outward * out;
            positions.push([at.x, point.height + (level - point.height) * levelled, at.y]);
            uvs.push(((point.at - point.outward * out) / size).to_array());
        }
    }
    let around = rim.len() as u32;
    let mut indices = Vec::with_capacity(rim.len() * (RINGS.len() - 1) * 6);
    for ring in 0..RINGS.len() as u32 - 1 {
        for point in 0..around {
            let next = (point + 1) % around;
            let (inner, inner_next) = (ring * around + point, ring * around + next);
            let (outer, outer_next) = (inner + around, inner_next + around);
            indices.extend_from_slice(&[inner, inner_next, outer, inner_next, outer_next, outer]);
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use bevy::mesh::VertexAttributeValues;

    use super::*;
    use crate::shell::scene_math::{camera_eye, camera_rotation, CAMERA_FOV_Y, CAMERA_MAX_DISTANCE};

    const WIDEST_SCREEN: f32 = 32.0 / 9.0;

    fn bumpy() -> Heightfield {
        let (w, h) = (6, 4);
        let corners = (0..(w + 1) * (h + 1)).map(|i| (i * 7 % 5) as f32 * 0.5).collect();
        Heightfield { w, h, corners }
    }

    fn corners_of(mesh: &Mesh) -> (Vec<Vec3>, Vec<Vec2>, Vec<usize>) {
        let Some(VertexAttributeValues::Float32x3(at)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no positions") };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!("no uvs") };
        (at.iter().map(|&at| Vec3::from(at)).collect(), uv.iter().map(|&uv| Vec2::from(uv)).collect(), mesh.indices().expect("indices").iter().collect())
    }

    #[test]
    fn the_land_beyond_meets_every_rim_corner_of_the_map_with_its_height_and_paint() {
        let field = bumpy();
        let (at, uv, _) = corners_of(&land_beyond(&field));
        let on_the_rim: Vec<(usize, usize)> = (0..=field.h).flat_map(|y| (0..=field.w).map(move |x| (x, y))).filter(|&(x, y)| x == 0 || y == 0 || x == field.w || y == field.h).collect();
        assert_eq!(at.len(), on_the_rim.len() * RINGS.len());
        for (x, y) in on_the_rim {
            let wanted = Vec3::new(x as f32, field.corner(x, y), y as f32);
            let held = at.iter().position(|&at| at == wanted).unwrap_or_else(|| panic!("no vertex at {wanted}"));
            assert_eq!(uv[held], Vec2::new(x as f32 / field.w as f32, y as f32 / field.h as f32));
        }
    }

    #[test]
    fn the_land_beyond_faces_up_and_leaves_no_gap_around_the_map() {
        let field = bumpy();
        let (at, _, indices) = corners_of(&land_beyond(&field));
        let mut area = 0.0;
        for corner in indices.chunks_exact(3) {
            let [a, b, c] = [corner[0], corner[1], corner[2]].map(|index| at[index]);
            let up = (b - a).cross(c - a).y;
            assert!(up > 0.0, "the triangle {a} {b} {c} faces down");
            area += up / 2.0;
        }
        let (w, h) = (field.w as f32, field.h as f32);
        let wanted = (w + 2.0 * REACH_CELLS) * (h + 2.0 * REACH_CELLS) - w * h;
        assert!((area - wanted).abs() < wanted * 1e-4, "{area} cells are covered, not {wanted}");
    }

    #[test]
    fn a_camera_over_the_rim_never_sees_past_the_land_beyond() {
        let eye = camera_eye(Vec3::ZERO, CAMERA_MAX_DISTANCE);
        let up = (CAMERA_FOV_Y / 2.0).tan();
        for side in [-WIDEST_SCREEN, 0.0, WIDEST_SCREEN] {
            let ray = camera_rotation() * Vec3::new(side * up, up, -1.0);
            assert!(ray.y < 0.0, "the sky is in view");
            let hit = eye + ray * (eye.y / -ray.y);
            assert!(hit.x.abs().max(hit.z.abs()) < REACH_CELLS, "the view reaches {hit}");
        }
    }
}
