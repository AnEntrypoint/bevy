use super::*;
use crate::planet_sky::air::tests::validate;
use crate::planet_veg::gpu::bands::SHORE_BANDS;

#[test]
fn the_shore_shader_validates_and_has_every_entry_its_materials_name() {
    let config = VegGpuConfig::default().with_life();
    let module = validate("shore", &shore_source(&config));
    let entries: Vec<&str> = module.entry_points.iter().map(|entry| entry.name.as_str()).collect();
    for class in 0..SHORE_BANDS.len() as u32 {
        for far in [false, true] {
            let material = material(class, far);
            assert!(entries.contains(&material.vertex_entry) && entries.contains(&material.fragment_entry), "class {class} far {far}: {entries:?}");
        }
    }
}

#[test]
fn the_shore_classes_and_the_bands_line_up() {
    assert_eq!(CONTACT_SHADE as usize + 1, SHORE_BANDS.len());
    assert_eq!(VegGpuConfig::default().rock_base(), super::super::shore::FIRST_CLASS);
    let tiered: Vec<u32> = (0..SHORE_BANDS.len() as u32).filter(|class| SHORE_BANDS[*class as usize].far).collect();
    assert_eq!(tiered, (PALM..CREEPER).collect::<Vec<_>>());
}

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
const KELP_DARKEST_LUMA: f32 = 0.05;

fn shader_colour(name: &str) -> [f32; 3] {
    let (_, after) = SHORE_SOURCE.split_once(&format!("const {name}: vec3<f32> = vec3<f32>(")).unwrap_or_else(|| panic!("no {name}"));
    let parts: Vec<f32> = after.split(')').next().unwrap().split(',').map(|part| part.trim().parse().unwrap()).collect();
    [parts[0], parts[1], parts[2]]
}

#[test]
fn wet_kelp_is_olive_brown_with_bright_edges_and_never_black() {
    let [dark, light, edge] = ["KELP_DARK", "KELP_LIGHT", "KELP_EDGE"].map(shader_colour);
    let luma = |colour: [f32; 3]| (0..3).map(|c| colour[c] * LUMA[c]).sum::<f32>();
    for [red, green, blue] in [dark, light, edge] {
        assert!(red > green && green > 0.6 * red && blue < 0.4 * red, "{red} {green} {blue} is no olive brown");
    }
    assert!(luma(dark) > KELP_DARKEST_LUMA && luma(light) > 2.0 * luma(dark) && luma(edge) > 1.3 * luma(light));
    assert!(SHORE_SOURCE.contains("select(in.soaked, 0.0, is_kelp)"), "the kelp colours are those of wet kelp and are not wetted again");
}

#[cfg(feature = "living")]
mod standing_palms {
    use super::super::*;
    use crate::planet_veg::shore_mesh::BARK;
    use std::collections::HashMap;

    const AIM_OFF_MOST_M: f32 = 0.01;
    const NEAR_TRIANGLES_MOST: usize = 9000;

    fn wood(mesh: &ShoreMesh) -> Vec<[Vec3; 3]> {
        let bark = mesh.indices.chunks_exact(3).zip(&mesh.triangle_kinds).filter(|(_, kind)| **kind == BARK);
        bark.map(|(corners, _)| [0, 1, 2].map(|at| Vec3::from(mesh.positions[corners[at] as usize]))).collect()
    }

    fn away_from_edge(p: Vec3, a: Vec3, b: Vec3) -> f32 {
        let along = b - a;
        let share = ((p - a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
        p.distance(a + along * share)
    }

    fn away_from([a, b, c]: [Vec3; 3], p: Vec3) -> f32 {
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let is_over = [(a, b), (b, c), (c, a)].iter().all(|(from, to)| (*to - *from).cross(p - *from).dot(normal) >= 0.0);
        if is_over && normal != Vec3::ZERO { (p - a).dot(normal).abs() } else { away_from_edge(p, a, b).min(away_from_edge(p, b, c)).min(away_from_edge(p, c, a)) }
    }

    fn turns_around_the_stem(faces: &[[Vec3; 3]]) -> Vec<f32> {
        let name = |p: Vec3| p.to_array().map(f32::to_bits);
        let mut sides: HashMap<[[u32; 3]; 2], Vec<Vec3>> = HashMap::new();
        for [a, b, c] in faces.iter().copied() {
            let normal = (b - a).cross(c - a).normalize_or_zero();
            for (from, to) in [(a, b), (b, c), (c, a)] {
                let middle = (from.y + to.y) * 0.5;
                if (0.1..0.9).contains(&middle) && (to.y - from.y).abs() > 0.7 * from.distance(to) {
                    let mut ends = [name(from), name(to)];
                    ends.sort_unstable();
                    sides.entry(ends).or_default().push(normal);
                }
            }
        }
        let mut turns: Vec<f32> = sides.values().filter(|normals| normals.len() == 2).map(|normals| normals[0].dot(normals[1]).clamp(-1.0, 1.0).acos().to_degrees()).collect();
        turns.sort_by(f32::total_cmp);
        turns
    }

    #[test]
    fn a_near_palm_is_drawn_round_within_a_centimetre_of_the_bark_the_aim_meets() {
        let placed = include_str!("../shore.rs");
        assert!(placed.contains(&format!("let tall = span(5.0, {PALM_TALLEST_M:?}, size);")), "palms grow to another height than the rounding is limited for");
        for class in PALM..THICKET {
            let (aimed, drawn) = (build_shore_mesh(class, false), bevy::tasks::block_on(build_near(class)));
            let (flat, round) = (wood(&aimed), wood(&drawn));
            let off = |from: &[[Vec3; 3]], to: &[[Vec3; 3]]| {
                let points = from.iter().flat_map(|[a, b, c]| [*a, *b, *c, (*a + *b + *c) / 3.0]);
                points.map(|p| to.iter().map(|face| away_from(*face, p)).fold(f32::MAX, f32::min)).fold(0.0, f32::max) * PALM_TALLEST_M
            };
            let most = off(&round, &flat).max(off(&flat, &round));
            assert!(most < AIM_OFF_MOST_M, "class {class}: the drawn bark lies {most} m from the bark the aim meets");
            let widest = |faces: &[[Vec3; 3]]| { let turns = turns_around_the_stem(faces); turns[turns.len() * 9 / 10] };
            let (before, after) = (widest(&flat), widest(&round));
            assert!(before > 40.0 && after < 15.0, "class {class}: neighbouring panels turn by {before} degrees, and {after} once rounded");
            assert_eq!(drawn.triangle_kinds.iter().filter(|kind| **kind != BARK).count(), aimed.triangle_kinds.iter().filter(|kind| **kind != BARK).count(), "class {class}");
            assert!(drawn.triangle_kinds.len() < NEAR_TRIANGLES_MOST, "class {class}: {} triangles", drawn.triangle_kinds.len());
            let [x, y, z, radius] = drawn.bounds;
            assert!(drawn.positions.iter().all(|p| Vec3::from(*p).distance(Vec3::new(x, y, z)) <= radius), "class {class}: the cull would drop bark in view");
        }
    }

    #[test]
    fn only_the_near_palms_are_rounded() {
        for class in THICKET..SHORE_CLASSES {
            let (plain, near) = (build_shore_mesh(class, false), bevy::tasks::block_on(build_near(class)));
            assert!(plain.positions == near.positions && plain.indices == near.indices, "class {class}");
        }
    }

    const SHORE_CLASSES: u32 = CONTACT_SHADE + 1;
}
