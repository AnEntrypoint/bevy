use crate::globe::{GlobeWorld, default_planet_config};
use crate::height::{CarveConfig, Planet, PlanetConfig, Plot};
use crate::planet_sky::light::Quality;
use crate::planet_veg::stream::VegMask;
use bevy::asset::RenderAssetUsages;
use bevy::math::{DMat3, DVec3};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::{Mesh, Quat, Transform, Vec2, Vec3};
use std::sync::Arc;

pub const MAP_SIDE_M: f64 = 327.0;
pub const GROUND_LEVEL_M: f64 = 2.6;
pub const MAP_LIFT_M: f64 = 0.08;
pub const DETAIL_WITHIN_M: f64 = 170.0;
const BORDER_M: f64 = 4.0;
const SHORE_FALLOFF_M: f64 = 44.0;
const PLANTS_FROM_EDGE_M: f64 = 1.5;
const BANK_RINGS: [(f32, f32); 4] = [(0.0, 0.0), (0.5, 0.18), (1.1, 0.68), (1.6, 1.0)];
const GROUND_CELL_M: f32 = 1.0;
const BANK_BURIED_M: f32 = 0.15;
const CAPE: DVec3 = DVec3::new(-0.520_942_472_047_722_5, 0.369_694_727_021_437_24, 0.769_379_457_504_132_4);
const CAPE_TOWARD_SEA: DVec3 = DVec3::new(-0.820_744_024, -0.464_576_638, -0.332_487_286);

struct Axes {
    right: DVec3,
    up: DVec3,
    back: DVec3,
}

fn axes() -> Axes {
    let up = CAPE.normalize();
    let back = -(CAPE_TOWARD_SEA - up * CAPE_TOWARD_SEA.dot(up)).normalize();
    Axes { right: up.cross(back), up, back }
}

fn plot(border_m: f64) -> Plot {
    let Axes { right, up, back } = axes();
    Plot { up: up.to_array(), right: right.to_array(), back: back.to_array(), half_m: [MAP_SIDE_M / 2.0 + border_m; 2] }
}

pub fn globe() -> GlobeWorld {
    let carves = vec![CarveConfig::Plot { plot: plot(BORDER_M), falloff_m: SHORE_FALLOFF_M, level_m: GROUND_LEVEL_M }];
    let planet = Arc::new(Planet::new(&PlanetConfig { carves: carves.clone(), ..default_planet_config() }));
    GlobeWorld { name: "map".into(), quality: Quality::Medium, bodies: Vec::new(), carves, veg_mask: Some(VegMask { plot: plot(0.0), margin_m: PLANTS_FROM_EDGE_M }), grows_inland: false, detail_within_m: Some(DETAIL_WITHIN_M), planet, ..GlobeWorld::default() }
}

pub fn origin(globe: &GlobeWorld) -> DVec3 {
    globe.center.as_dvec3() + axes().up * (f64::from(globe.radius) + GROUND_LEVEL_M + MAP_LIFT_M)
}

pub fn map_to_origin(map_side: [f32; 2]) -> Transform {
    let Axes { right, up, back } = axes();
    let rotation = Quat::from_mat3(&DMat3::from_cols(right, up, back).as_mat3()).normalize();
    let centre = Vec3::new(map_side[0] / 2.0, 0.0, map_side[1] / 2.0);
    Transform { translation: rotation * -centre, rotation, ..Transform::IDENTITY }
}

struct Rim {
    at: Vec2,
    outward: Vec2,
}

fn rim(side: Vec2) -> Vec<Rim> {
    let corners = [(Vec2::ZERO, Vec2::NEG_ONE), (Vec2::new(side.x, 0.0), Vec2::new(1.0, -1.0)), (side, Vec2::ONE), (Vec2::new(0.0, side.y), Vec2::new(-1.0, 1.0))];
    let mut points = Vec::new();
    for (index, (from, outward)) in corners.into_iter().enumerate() {
        let to = corners[(index + 1) % corners.len()].0;
        let along = (to - from).normalize();
        let steps = ((to - from).length() / GROUND_CELL_M).ceil().max(1.0) as usize;
        points.push(Rim { at: from, outward });
        points.extend((1..steps).map(|step| Rim { at: from + along * (step as f32 * GROUND_CELL_M), outward: Vec2::new(along.y, -along.x) }));
    }
    points
}

fn land_below(side: Vec2, at: Vec2) -> f32 {
    let away = f64::from(at.distance(side / 2.0));
    -(MAP_LIFT_M + away * away / (2.0 * f64::from(GlobeWorld::RADIUS_M))) as f32
}

pub fn bank_mesh(map_side: [f32; 2]) -> Mesh {
    let side = Vec2::from_array(map_side);
    let rim = rim(side);
    let mut positions = Vec::with_capacity(rim.len() * BANK_RINGS.len());
    let mut uvs = Vec::with_capacity(positions.capacity());
    for (out, sunk) in BANK_RINGS {
        for point in &rim {
            let at = point.at + point.outward * out;
            let foot = land_below(side, at) - BANK_BURIED_M;
            let mirrored = (point.at - point.outward * out) / side;
            positions.push(Vec3::new(at.x, foot * sunk, at.y));
            uvs.push(mirrored.to_array());
        }
    }
    let around = rim.len() as u32;
    let mut indices = Vec::with_capacity(rim.len() * (BANK_RINGS.len() - 1) * 6);
    for ring in 0..BANK_RINGS.len() as u32 - 1 {
        for point in 0..around {
            let next = (point + 1) % around;
            let (inner, inner_next) = (ring * around + point, ring * around + next);
            let (outer, outer_next) = (inner + around, inner_next + around);
            indices.extend_from_slice(&[inner, inner_next, outer, inner_next, outer_next, outer]);
        }
    }
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for corner in indices.chunks_exact(3) {
        let [a, b, c] = [corner[0], corner[1], corner[2]].map(|index| positions[index as usize]);
        for &index in corner {
            normals[index as usize] += (b - a).cross(c - a);
        }
    }
    let normals: Vec<Vec3> = normals.into_iter().enumerate().map(|(index, normal)| if index < rim.len() { Vec3::Y } else { normal.normalize_or(Vec3::Y) }).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: [f32; 2] = [MAP_SIDE_M as f32; 2];

    fn world(globe: &GlobeWorld, x: f32, z: f32) -> DVec3 {
        origin(globe) + map_to_origin(SIDE).transform_point(Vec3::new(x, 0.0, z)).as_dvec3()
    }

    fn ground(globe: &GlobeWorld, x: f32, z: f32) -> f64 {
        globe.planet.height(world(globe, x, z).normalize().to_array(), f64::from(globe.radius))
    }

    fn gap(globe: &GlobeWorld, x: f32, z: f32) -> f64 {
        world(globe, x, z).length() - f64::from(globe.radius) - ground(globe, x, z)
    }

    #[test]
    fn the_land_under_the_whole_map_lies_just_below_its_ground_plane() {
        let globe = globe();
        for ix in 0..=32 {
            for iz in 0..=32 {
                let (x, z) = (ix as f32 / 32.0 * SIDE[0], iz as f32 / 32.0 * SIDE[1]);
                let gap = gap(&globe, x, z);
                assert!((0.05..=0.55).contains(&gap), "the map floats {gap} m over the land at {x}, {z}");
            }
        }
        assert!((gap(&globe, SIDE[0] / 2.0, SIDE[1] / 2.0) - MAP_LIFT_M).abs() < 0.01);
    }

    #[test]
    fn the_sea_begins_within_sight_of_the_north_edge_and_land_goes_on_to_the_south() {
        let globe = globe();
        for x in [20.0, 90.0, 160.0, 230.0, 300.0] {
            assert!(ground(&globe, x, -36.0) < -0.5, "north of {x} is {}", ground(&globe, x, -36.0));
            assert!(ground(&globe, x, SIDE[1] + 20.0) > 0.0, "south of {x} is {}", ground(&globe, x, SIDE[1] + 20.0));
        }
    }

    #[test]
    fn the_plot_changes_no_height_beyond_its_falloff() {
        let (carved, natural) = (globe(), GlobeWorld::default());
        let reach = (BORDER_M + SHORE_FALLOFF_M + 1.0) as f32;
        let mut apart = 0;
        for i in 0..64 {
            let along = i as f32 / 63.0 * SIDE[0];
            for (x, z) in [(along, -reach), (along, SIDE[1] + reach), (-reach, along), (SIDE[0] + reach, along)] {
                assert_eq!(ground(&carved, x, z).to_bits(), natural.planet.height(world(&carved, x, z).normalize().to_array(), f64::from(natural.radius)).to_bits());
            }
            apart += usize::from((ground(&carved, along, 40.0) - natural.planet.height(world(&carved, along, 40.0).normalize().to_array(), f64::from(natural.radius))).abs() > 0.5);
        }
        assert!(apart > 20, "the plot levels the land under the map");
        assert_eq!(carved.planet.height([0.3, -0.8, 0.5], 63_600.0).to_bits(), natural.planet.height([0.3, -0.8, 0.5], 63_600.0).to_bits());
    }

    #[test]
    fn the_bank_joins_the_map_edge_to_the_land_all_the_way_round() {
        let globe = globe();
        let mesh = bank_mesh(SIDE);
        let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|values| values.as_float3()).expect("positions").to_vec();
        let around = points.len() / BANK_RINGS.len();
        assert_eq!(around, 4 * SIDE[0] as usize, "one point for every ground vertex on the edge");
        for &[x, y, z] in &points[..around] {
            let on_edge = [x, z].iter().any(|at| *at == 0.0 || *at == SIDE[0]);
            assert!(y == 0.0 && on_edge, "the first ring leaves the map edge at {x}, {y}, {z}");
            assert!(x.fract() == 0.0 && z.fract() == 0.0, "no ground vertex meets the bank at {x}, {z}");
        }
        for &[x, y, z] in &points[points.len() - around..] {
            let land = -gap(&globe, x, z);
            let buried = land - f64::from(y);
            assert!((0.05..=0.3).contains(&buried), "the foot at {x}, {z} lies {buried} m under the land");
        }
    }

    #[test]
    fn the_bank_faces_up_and_wears_the_ground_it_touches() {
        let mesh = bank_mesh(SIDE);
        let points: Vec<Vec3> = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|values| values.as_float3()).expect("positions").iter().copied().map(Vec3::from).collect();
        let indices: Vec<usize> = mesh.indices().expect("indices").iter().collect();
        for corner in indices.chunks_exact(3) {
            let [a, b, c] = [points[corner[0]], points[corner[1]], points[corner[2]]];
            assert!((b - a).cross(c - a).y > 0.0, "a face looks down at {a}");
        }
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!("texture coordinates") };
        for (uv, point) in uvs.iter().zip(&points) {
            assert!(uv.iter().all(|part| (0.0..=1.0).contains(part)), "the bank at {point} reads the ground picture at {uv:?}");
            let apart = Vec2::new(uv[0] * SIDE[0] - point.x, uv[1] * SIDE[1] - point.z).length();
            assert!(apart <= 2.0 * 2f32.sqrt() * 1.6 + 1e-2, "the bank at {point} wears ground {apart} m away");
        }
    }

    #[test]
    fn the_map_keeps_its_handedness_and_stands_upright() {
        let frame = map_to_origin(SIDE);
        assert!((frame.rotation * Vec3::Y).distance(CAPE.normalize().as_vec3()) < 1e-6);
        assert!((frame.rotation * Vec3::X).cross(frame.rotation * Vec3::Y).distance(frame.rotation * Vec3::Z) < 1e-6);
        assert!(frame.transform_point(Vec3::new(SIDE[0] / 2.0, 0.0, SIDE[1] / 2.0)).length() < 1e-4);
    }
}
