use super::*;
use crate::planet_veg::gpu::bands::SHORE_BANDS;
use crate::planet_veg::shore::{CONTACT_SHADE, PALM, THICKET};
use crate::planet_veg::shore_render::build_shore_mesh;

const FAR_TRIANGLE_SHARE: f32 = 0.5;

fn every_mesh() -> impl Iterator<Item = (u32, bool, ShoreMesh)> {
    (0..SHORE_BANDS.len() as u32).flat_map(|class| [false, true].into_iter().filter(move |far| !far || SHORE_BANDS[class as usize].far).map(move |far| (class, far, build_shore_mesh(class, far))))
}

fn height(mesh: &ShoreMesh) -> f32 {
    mesh.positions.iter().map(|position| position[1]).fold(0.0, f32::max)
}

#[test]
fn every_shore_mesh_is_whole_and_lies_inside_its_bounds() {
    for (class, far, mesh) in every_mesh() {
        let count = mesh.positions.len();
        assert!(count > 0 && mesh.normals.len() == count && mesh.uvs.len() == count, "class {class} far {far}");
        assert_eq!(mesh.indices.len(), mesh.triangle_kinds.len() * 3, "class {class} far {far}");
        assert!(mesh.indices.iter().all(|index| (*index as usize) < count), "class {class} far {far}");
        let [x, y, z, radius] = mesh.bounds;
        for position in &mesh.positions {
            assert!(Vec3::from(*position).distance(Vec3::new(x, y, z)) <= radius * 1.001 + 1.0e-4, "class {class} far {far}: {position:?} outside {:?}", mesh.bounds);
        }
        assert!(mesh.normals.iter().all(|normal| (Vec3::from(*normal).length() - 1.0).abs() < 1.0e-3), "class {class} far {far}: a normal is not a unit vector");
    }
}

#[test]
fn every_vertex_names_the_kind_of_its_triangle() {
    for (class, far, mesh) in every_mesh() {
        for (corners, kind) in mesh.indices.chunks_exact(3).zip(&mesh.triangle_kinds) {
            for corner in corners {
                let [u, v] = mesh.uvs[*corner as usize];
                assert_eq!(((u + 0.5) * 0.5).floor() as u32, *kind, "class {class} far {far}: u {u}");
                let tone = ((v + 0.5) / TONE_STRIDE as f32).floor();
                assert!((0.0..=ALONG_MAX as f32 + 0.01).contains(&(v - tone * TONE_STRIDE as f32)), "class {class} far {far}: v {v}");
            }
        }
    }
}

#[test]
fn a_far_plant_is_the_near_one_with_fewer_triangles() {
    for (class, band) in SHORE_BANDS.iter().enumerate().filter(|(_, band)| band.far) {
        let (near, far) = (build_shore_mesh(class as u32, false), build_shore_mesh(class as u32, true));
        assert!((far.indices.len() as f32) < near.indices.len() as f32 * FAR_TRIANGLE_SHARE, "class {class}: {} of {} indices", far.indices.len(), near.indices.len());
        let near_centre = Vec3::new(near.bounds[0], near.bounds[1], near.bounds[2]);
        for position in &far.positions {
            assert!(Vec3::from(*position).distance(near_centre) <= near.bounds[3], "class {class}: the cull would drop a visible far part at {position:?}, band {band:?}");
        }
        assert!((height(&near) - height(&far)).abs() < 0.12 * height(&near), "class {class}: {} against {}", height(&near), height(&far));
    }
}

#[test]
fn palms_lean_along_their_own_axis_and_thickets_stand_one_unit_tall() {
    for class in PALM..PALM + 3 {
        let mesh = build_shore_mesh(class, false);
        let bark = mesh.indices.chunks_exact(3).zip(&mesh.triangle_kinds).filter(|(_, kind)| **kind == BARK).flat_map(|(corners, _)| corners);
        let top = bark.map(|corner| mesh.positions[*corner as usize]).max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
        assert!(top[0] > 0.08 && top[0] > top[2].abs() * 1.5, "class {class}: the crown sits at {top:?}");
    }
    for class in THICKET..THICKET + 3 {
        assert!((height(&build_shore_mesh(class, false)) - 1.0).abs() < 1.0e-3, "class {class}");
    }
    assert!(build_shore_mesh(CONTACT_SHADE, false).normals.iter().all(|normal| normal[1] > 0.99), "the contact disc faces up");
}
