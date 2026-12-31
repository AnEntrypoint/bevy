use super::cut::{CutPiece, Geometry, Look, PART_VERTICES_MAX, SHORE_CUT_UV, cut, cut_within, parted, shore_kind, walled};
use super::field::Field;
use super::fire_gpu::{self, FIRE_SOURCE, FireFrame, VIEW_VEC4S, msaa_source};
use super::gpu::{self, PIECE_BYTES};
use super::marks::{MARK_BYTES, MARK_SIDE, MARK_VERTICES};
use super::round::rounded;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_veg::shore::{DRIFTWOOD, PALM as PALM_CLASS, THICKET, TUSSOCK};
use crate::planet_veg::shore_render::build_shore_mesh;
use bevy::math::{DAffine3, DVec3, Vec3};
use jayzee_world::breakage::Broken;
use jayzee_world::material::{DRIFTWOOD as DRIFTED, GRANITE, HARDWOOD, PALM};
use jayzee_world::place::{BodyKey, Place, Shape, Spot, Triangle};
use jayzee_world::wind::WindQ;
use std::collections::HashMap;
use std::sync::Arc;

fn checked(source: &str) -> naga::Module {
    crate::wgsl_check::assert_browser_accepts("matter", source);
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|error| panic!("{error:?}"));
    module
}

fn has_entries(module: &naga::Module, names: &[&str]) {
    for name in names {
        assert!(module.entry_points.iter().any(|entry| entry.name == *name), "{name} is missing");
    }
}

fn span_of(module: &naga::Module, name: &str) -> u32 {
    module
        .types
        .iter()
        .find_map(|(_, held)| match &held.inner {
            naga::TypeInner::Struct { span, .. } if held.name.as_deref() == Some(name) => Some(*span),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{name} is missing"))
}

#[test]
fn every_shader_is_valid_and_its_records_have_the_sizes_the_page_writes() {
    for living in [false, true] {
        let modules: Vec<naga::Module> = gpu::sources(living).iter().map(|(_, source, _)| checked(source)).collect();
        let [trees, rocks, flecks, ground, shore @ ..] = &modules[..] else { panic!("a shader is missing") };
        assert_eq!(shore.len(), usize::from(living), "the shore has plants only in a living world");
        shore.iter().for_each(|shore| has_entries(shore, &["vs_matter_shore", "fs_matter_shore"]));
        has_entries(&trees, &["vs_matter_tree", "fs_matter_tree"]);
        assert_eq!(span_of(&trees, "MatterPiece") as usize, PIECE_BYTES);
        has_entries(&rocks, &["vs_matter_rock", "fs_matter_rock"]);
        has_entries(&flecks, &["vs_fleck", "fs_fleck", "fs_sand_fleck"]);
        assert_eq!(span_of(&flecks, "Fleck") as usize, super::debris::FLECK_BYTES);
        has_entries(&ground, &["vs_ground", "fs_ground"]);
        assert_eq!(span_of(&ground, "GroundMark") as usize, MARK_BYTES);
    }
    assert_ne!(msaa_source(), FIRE_SOURCE);
    for source in [FIRE_SOURCE.to_string(), msaa_source()] {
        let fire = checked(&source);
        has_entries(&fire, &["cs_fire", "cs_shade", "vs_march", "fs_march", "vs_puff", "vs_plume", "fs_cloud", "vs_ember", "fs_ember", "vs_whole", "fs_composite"]);
        assert_eq!(span_of(&fire, "FireView") as usize, VIEW_VEC4S * 16);
        assert_eq!(span_of(&fire, "Hearth") as usize, super::hearth::HEARTH_BYTES);
        assert_eq!(span_of(&fire, "Puff") as usize, super::debris::PUFF_BYTES);
    }
}

#[test]
fn every_shader_is_named_once_in_the_list_compiled_while_the_page_loads() {
    let mut shaders = bevy::asset::Assets::<bevy::shader::Shader>::default();
    fire_gpu::insert_shaders(&mut shaders);
    let mut held: Vec<String> = shaders.iter().map(|(_, shader)| format!("{}\t", shader.path)).chain(gpu::sources(true).iter().map(|(_, _, path)| format!("{path}\t"))).collect();
    let mut listed: Vec<String> = [gpu::KEYS, fire_gpu::KEYS].concat().lines().map(str::to_string).collect();
    held.sort();
    listed.sort();
    assert_eq!(held, listed);
}

#[test]
fn a_mark_draws_every_square_of_its_patch() {
    assert_eq!(MARK_VERTICES as usize, (MARK_SIDE - 1).pow(2) * 6);
    let ground = checked(&gpu::sources(false)[3].1);
    let side = ground.constants.iter().find(|(_, held)| held.name.as_deref() == Some("MARK_SIDE")).map(|(_, held)| held.init).unwrap();
    assert!(matches!(ground.global_expressions[side], naga::Expression::Literal(naga::Literal::U32(value)) if value as usize == MARK_SIDE));
}

#[test]
fn no_fire_pass_runs_when_nothing_burns_or_smokes() {
    let view = super::MatterView::default();
    assert_eq!(FireFrame::of(&view, &FloatingOrigin::default(), [DVec3::Y * 100.0, DVec3::Y], 5.0, |_| DVec3::X, 1.0), None);
}

#[test]
fn the_sea_and_the_shore_sheet_write_their_depth_before_the_fire_reads_it() {
    use crate::planet_shore::material::{CutSeaMaterial, ShoreSheetMaterial};
    use crate::planet_water::surface::WaterMaterial;
    use bevy::prelude::{AlphaMode, Handle, Material};
    let sea = WaterMaterial { params: Handle::default(), key: Default::default() };
    let cut_sea = CutSeaMaterial { water: Handle::default(), shore: Handle::default() };
    let sheet = ShoreSheetMaterial { water: Handle::default(), shore: Handle::default(), bed: Handle::default(), surface: Handle::default(), foam: Handle::default(), trail: Handle::default() };
    let refracts = [sea.reads_view_transmission_texture(), cut_sea.reads_view_transmission_texture(), sheet.reads_view_transmission_texture()];
    assert_eq!(refracts, [true; 3], "a water surface left the transmissive pass");
    assert!([sea.alpha_mode(), cut_sea.alpha_mode(), sheet.alpha_mode()].iter().all(|mode| matches!(mode, AlphaMode::Opaque)));
}

fn to_body() -> DAffine3 {
    DAffine3::from_scale(DVec3::new(1000.0, 1000.0, -1000.0))
}

fn log(radius: f32, height: f32) -> Geometry {
    tube(radius, height, 24, 32)
}

fn tube(radius: f32, height: f32, around: u32, rows: u32) -> Geometry {
    let mut made = Geometry::default();
    let mut put = |position: [f32; 3], normal: [f32; 3]| {
        made.positions.push(position);
        made.normals.push(normal);
        made.uvs.push([-1.0, 0.0]);
        made.positions.len() as u32 - 1
    };
    let mut indices = Vec::new();
    for row in 0..=rows {
        for step in 0..around {
            let (sin, cos) = (step as f32 / around as f32 * std::f32::consts::TAU).sin_cos();
            put([cos * radius, row as f32 / rows as f32 * height, sin * radius], [cos, 0.0, sin]);
        }
    }
    let ends = [put([0.0; 3], [0.0, -1.0, 0.0]), put([0.0, height, 0.0], [0.0, 1.0, 0.0])];
    for step in 0..around {
        let next = (step + 1) % around;
        for row in 0..rows {
            let (low, high) = (row * around, (row + 1) * around);
            indices.extend([low + step, high + step, high + next, low + step, high + next, low + next]);
        }
        let top = rows * around;
        indices.extend([ends[0], step, next, ends[1], top + next, top + step]);
    }
    made.indices = indices;
    made
}

fn boulder(radius: f32) -> Geometry {
    let mut faces: Vec<[Vec3; 3]> = Vec::new();
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0f32, 1.0] {
                let face = [Vec3::X * x, Vec3::Y * y, Vec3::Z * z];
                faces.push(if x * y * z > 0.0 { face } else { [face[0], face[2], face[1]] });
            }
        }
    }
    for _ in 0..3 {
        faces = faces
            .into_iter()
            .flat_map(|[a, b, c]| {
                let [ab, bc, ca] = [(a + b).normalize(), (b + c).normalize(), (c + a).normalize()];
                [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
            })
            .collect();
    }
    let mut made = Geometry::default();
    let mut known: HashMap<[i32; 3], u32> = HashMap::new();
    for corner in faces.into_iter().flatten() {
        let index = *known.entry((corner * 4096.0).round().to_array().map(|v| v as i32)).or_insert_with(|| {
            made.positions.push((corner * radius + Vec3::Y * radius).to_array());
            made.normals.push(corner.to_array());
            made.uvs.push([0.0, 0.0]);
            made.positions.len() as u32 - 1
        });
        made.indices.push(index);
    }
    made
}

fn shape_of(geometry: &Geometry, look: Look, material: u8) -> Shape {
    let corner = |index: u32| to_body().transform_point3(Vec3::from_array(geometry.positions[index as usize]).as_dvec3()).to_array().map(|v| v.round() as i32);
    let triangles: Vec<Triangle> = geometry.indices.chunks_exact(3).map(|t| Triangle { corners: [corner(t[0]), corner(t[1]), corner(t[2])], leaf: look.is_leaf(geometry.uvs[t[0] as usize]) }).collect();
    Shape { material, root: Spot { place: Place { face: 0, u: 0, v: 0 }, height_mm: 0 }, yaw_q16: 0, triangles: triangles.into() }
}

fn volume(geometry: &Geometry) -> f64 {
    let at = |index: u32| Vec3::from_array(geometry.positions[index as usize]).as_dvec3();
    geometry.indices.chunks_exact(3).map(|t| at(t[0]).dot(at(t[1]).cross(at(t[2]))) / 6.0).sum()
}

fn open_edges(geometry: &Geometry) -> usize {
    let key = |index: u32| geometry.positions[index as usize].map(|v| (f64::from(v) * 50_000.0).round() as i64);
    let mut edges: HashMap<[[i64; 3]; 2], i32> = HashMap::new();
    for triangle in geometry.indices.chunks_exact(3) {
        for n in 0..3 {
            let (from, to) = (key(triangle[n]), key(triangle[(n + 1) % 3]));
            if from != to {
                *edges.entry([from, to]).or_default() += 1;
                *edges.entry([to, from]).or_default() -= 1;
            }
        }
    }
    edges.values().filter(|balance| **balance != 0).count()
}

fn struck(geometry: &Geometry, material: u8, point: [i32; 3], blows: usize) -> Broken {
    struck_as(geometry, Look::Rock, material, (point, [-127, 0, 0]), blows)
}

fn struck_as(geometry: &Geometry, look: Look, material: u8, aim: ([i32; 3], [i32; 3]), blows: usize) -> Broken {
    struck_body(BodyKey(7), &shape_of(geometry, look, material), aim, blows)
}

fn struck_body(key: BodyKey, shape: &Shape, (point, towards): ([i32; 3], [i32; 3]), blows: usize) -> Broken {
    let material = shape.material;
    let mut broken = Broken::new(key, material);
    let mut removed = 0;
    for n in 0..blows {
        let from = [point[0], point[1] + [0, 40, -40][n % 3], point[2]];
        if let Some(blow) = broken.strike(shape, None, from, towards, 60, n as u64 * 8, WindQ::default()) {
            removed += blow.removed;
        }
    }
    assert!(removed > 0, "nothing was carved out of material {material}");
    broken
}

fn cut_now(geometry: &Geometry, broken: &Broken) -> Vec<CutPiece> {
    bevy::tasks::block_on(cut(Arc::new(geometry.clone()), Look::Rock, Arc::new(broken.clone()), to_body()))
}

fn carved(broken: &Broken, extent_mm: f64, inside: impl Fn(DVec3) -> bool, lo: DVec3, hi: DVec3) -> f64 {
    const STEP_MM: f64 = 12.0;
    let field = Field::new(broken, to_body(), extent_mm);
    let counts = ((hi - lo) / STEP_MM).ceil();
    let mut gone = 0usize;
    for x in 0..counts.x as i32 {
        for y in 0..counts.y as i32 {
            for z in 0..counts.z as i32 {
                let p = lo + (DVec3::new(f64::from(x), f64::from(y), f64::from(z)) + 0.5) * STEP_MM;
                gone += usize::from(inside(p) && broken.pieces().iter().all(|piece| field.solid(piece, p) < 0.0));
            }
        }
    }
    gone as f64 * (STEP_MM / 1000.0).powi(3)
}

fn joined(pieces: &[CutPiece], count: usize) -> Vec<Geometry> {
    let mut whole: Vec<Geometry> = vec![Geometry::default(); count];
    for part in pieces {
        assert!(part.geometry.positions.len() <= PART_VERTICES_MAX);
        assert!(part.geometry.positions.iter().flatten().all(|v| v.is_finite()));
        let joined = &mut whole[part.piece];
        let base = joined.positions.len() as u32;
        joined.positions.extend(&part.geometry.positions);
        joined.indices.extend(part.geometry.indices.iter().map(|index| index + base));
    }
    whole
}

fn holds_together(geometry: &Geometry, broken: &Broken, carved_m3: f64) {
    let pieces = cut_now(geometry, broken);
    for piece in &joined(&pieces, broken.pieces().len()) {
        assert!(!piece.indices.is_empty(), "a piece has no mesh");
        assert_eq!(open_edges(piece), 0, "a cut mesh has open edges");
    }
    let left: f64 = pieces.iter().map(|piece| volume(&piece.geometry)).sum();
    let gone = volume(geometry) - left;
    assert!(carved_m3 > 0.0001, "the blows carved only {carved_m3} m3");
    assert!((gone - carved_m3).abs() < carved_m3 * 0.3 + 0.0002, "the mesh lost {gone} m3 and the cells {carved_m3} m3");
}

#[test]
fn a_chopped_log_is_closed_and_loses_the_volume_its_cells_lost() {
    let geometry = log(0.16, 4.0);
    assert_eq!(open_edges(&geometry), 0);
    assert!(volume(&geometry) > 0.0);
    for material in [PALM, HARDWOOD] {
        let broken = struck(&geometry, material, [160, 1000, 0], 14);
        let inside = |p: DVec3| p.x * p.x + p.z * p.z < 158.0 * 158.0;
        let gone = carved(&broken, 4000.0, inside, DVec3::new(-160.0, 300.0, -160.0), DVec3::new(160.0, 1900.0, 160.0));
        holds_together(&geometry, &broken, gone);
    }
}

#[test]
fn no_seed_of_the_break_makes_a_cut_mesh_grow_without_end() {
    let geometry = log(0.16, 4.0);
    let shape = shape_of(&geometry, Look::Rock, PALM);
    for key in 0..12 {
        let broken = struck_body(BodyKey(key), &shape, ([160, 1000, 0], [-127, 0, 0]), 9);
        for piece in joined(&cut_now(&geometry, &broken), broken.pieces().len()) {
            let triangles = piece.indices.len() / 3;
            assert!(triangles < 40_000, "seed {key}: {triangles} triangles");
            assert_eq!(open_edges(&piece), 0, "seed {key}: a cut mesh has open edges");
        }
    }
}

#[test]
fn a_cut_that_would_need_too_many_triangles_is_made_coarser_and_stays_closed() {
    const MOST: usize = 1500;
    let geometry = log(0.16, 4.0);
    let broken = struck(&geometry, HARDWOOD, [160, 1000, 0], 5);
    let made = bevy::tasks::block_on(cut_within(Arc::new(geometry.clone()), Look::Rock, Arc::new(broken.clone()), to_body(), MOST));
    let count = |pieces: &[CutPiece]| pieces.iter().map(|piece| piece.geometry.indices.len() / 3).sum::<usize>();
    let source = geometry.indices.len() / 3;
    let most = 2 * (source + 4 * MOST) * broken.pieces().len();
    assert!(count(&made) < most, "{} of {most}", count(&made));
    assert!(count(&made) < count(&cut_now(&geometry, &broken)));
    for piece in joined(&made, broken.pieces().len()) {
        assert!(!piece.indices.is_empty());
        assert_eq!(open_edges(&piece), 0, "a coarser cut mesh has open edges");
    }
}

#[test]
fn a_chipped_boulder_is_closed_and_loses_the_volume_its_cells_lost() {
    let geometry = boulder(0.8);
    assert_eq!(open_edges(&geometry), 0);
    let broken = struck(&geometry, GRANITE, [800, 800, 0], 16);
    let inside = |p: DVec3| (p - DVec3::Y * 800.0).length() < 796.0;
    let gone = carved(&broken, 1600.0, inside, DVec3::new(-800.0, 0.0, -800.0), DVec3::new(800.0, 1600.0, 800.0));
    holds_together(&geometry, &broken, gone);
}

#[test]
fn a_mesh_split_into_parts_keeps_every_triangle_in_order() {
    let whole = log(0.16, 4.0);
    let corners = |geometry: &Geometry| geometry.indices.iter().map(|index| (geometry.positions[*index as usize], geometry.normals[*index as usize], geometry.uvs[*index as usize])).collect::<Vec<_>>();
    let parts = bevy::tasks::block_on(parted(whole.clone(), 100));
    assert!(parts.len() > 5 && parts.iter().all(|part| part.positions.len() <= 100 && part.indices.len() <= 300));
    assert!(parts.iter().flat_map(corners).eq(corners(&whole)));
    assert_eq!(bevy::tasks::block_on(parted(whole.clone(), PART_VERTICES_MAX)), vec![whole]);
}

#[test]
fn the_same_blows_cut_the_same_mesh_twice() {
    let geometry = log(0.16, 4.0);
    let broken = struck(&geometry, HARDWOOD, [160, 1000, 0], 5);
    let [first, second] = [0, 1].map(|_| cut_now(&geometry, &broken));
    assert!(first.iter().zip(&second).all(|(a, b)| a.geometry == b.geometry));
}

fn shore_plant(class: u32, far: bool, size: f32) -> Geometry {
    let mesh = build_shore_mesh(class, far);
    let positions = mesh.positions.iter().map(|p| p.map(|v| v * size)).collect();
    bevy::tasks::block_on(walled(class, Arc::new(Geometry { positions, normals: mesh.normals, uvs: mesh.uvs, indices: mesh.indices })))
}

#[test]
fn a_ten_sided_trunk_is_drawn_round_and_stays_closed() {
    let (radius, height) = (0.16, 4.0);
    let bare = tube(radius, height, 10, 8);
    let made = bevy::tasks::block_on(rounded(&bare, Look::Rock));
    assert_eq!(open_edges(&made), 0, "a side was split on one triangle only");
    let round = f64::from(std::f32::consts::PI * radius * radius * height);
    assert!(volume(&bare) < round * 0.94 && volume(&made) > round * 0.98 && volume(&made) < round * 1.01, "{} and {} of {round}", volume(&bare), volume(&made));
    let at = |index: u32| Vec3::from_array(made.positions[index as usize]);
    for triangle in made.indices.chunks_exact(3) {
        let middle = (at(triangle[0]) + at(triangle[1])) * 0.5;
        if middle.y > 0.01 && middle.y < height - 0.01 {
            let away = Vec3::new(middle.x, 0.0, middle.z).length() / radius;
            assert!((0.965..1.01).contains(&away), "the side is flat: {away}");
        }
    }
    let struck = struck(&made, PALM, [160, 1000, 0], 9);
    joined(&cut_now(&made, &struck), struck.pieces().len()).iter().for_each(|piece| assert_eq!(open_edges(piece), 0, "a cut round trunk has open edges"));
}

#[test]
fn every_shore_plant_is_rounded_without_losing_a_leaf_or_opening_a_limb() {
    for class in (PALM_CLASS..TUSSOCK).chain([DRIFTWOOD]) {
        let look = Look::Shore(class);
        let plant = shore_plant(class, false, 1.0);
        let made = bevy::tasks::block_on(rounded(&plant, look));
        let leaves = |geometry: &Geometry| geometry.indices.chunks_exact(3).filter(|t| look.is_leaf(geometry.uvs[t[0] as usize])).count();
        assert_eq!(leaves(&made), leaves(&plant), "class {class}");
        assert!(made.indices.len() / 3 < 40_000 && made.positions.iter().flatten().all(|v| v.is_finite()), "class {class}");
        let (before, after) = (volume(&wood_of(&plant, look)), volume(&wood_of(&made, look)));
        assert!(after >= before * 0.99 && after < before * 1.35, "class {class}: {before} became {after}");
        if class < THICKET {
            assert!(made.indices.len() > plant.indices.len() + 1000, "class {class}: the trunk kept its few sides");
        }
        if class == DRIFTWOOD {
            assert_eq!(open_edges(&wood_of(&made, look)), 0);
        }
    }
}

#[test]
fn the_flames_are_sliced_without_noise_from_the_screen() {
    let march = FIRE_SOURCE.split("fn fs_march").nth(1).and_then(|rest| rest.split("\nstruct ").next()).unwrap();
    assert_eq!(march.matches("clip_position").count(), 2, "the march reads the pixel for its ray and its slice only");
    assert!(FIRE_SOURCE.contains("f32((odd.x ^ odd.y) * 2u + odd.y) * 0.25"));
    let share = |x: u32, y: u32| ((x ^ y) * 2 + y) as f32 * 0.25;
    let mut shares = [share(0, 0), share(1, 0), share(0, 1), share(1, 1)];
    shares.sort_by(f32::total_cmp);
    assert_eq!(shares, [0.0, 0.25, 0.5, 0.75], "four neighbours take four slices between them");
    let texel = |x: i32, y: i32| share(x.rem_euclid(2) as u32, y.rem_euclid(2) as u32);
    let bilinear = |x: f32, y: f32| {
        let (i, j, a, b) = (x.floor(), y.floor(), x - x.floor(), y - y.floor());
        let row = |k: i32| texel(i as i32, j as i32 + k) * (1.0 - a) + texel(i as i32 + 1, j as i32 + k) * a;
        row(0) * (1.0 - b) + row(1) * b
    };
    for pixel in 0..64 {
        let (x, y) = ((pixel % 8) as f32 * 0.5 - 0.25, (pixel / 8) as f32 * 0.5 - 0.25);
        let mean = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(u, v)| bilinear(x + u, y + v)).iter().sum::<f32>() / 4.0;
        assert!((mean - 0.375).abs() < 1e-5, "the slices show through the filter at {x} {y}: {mean}");
    }
}

fn wood_of(geometry: &Geometry, look: Look) -> Geometry {
    let indices = geometry.indices.chunks_exact(3).filter(|t| !look.is_leaf(geometry.uvs[t[0] as usize])).flatten().copied().collect();
    Geometry { indices, ..geometry.clone() }
}

#[test]
fn the_wood_of_every_shore_plant_faces_outward_before_it_is_cut() {
    for class in (PALM_CLASS..TUSSOCK).chain([DRIFTWOOD]) {
        for far in [false, true].into_iter().filter(|far| !far || class != DRIFTWOOD) {
            let plant = shore_plant(class, far, 1.0);
            let wood = wood_of(&plant, Look::Shore(class));
            assert!(volume(&wood) > 0.0, "class {class} far {far}: the wood is inside out");
            assert!(class >= THICKET || wood.indices.len() < plant.indices.len(), "class {class} far {far}: a palm without fronds");
        }
    }
    assert_eq!(open_edges(&wood_of(&shore_plant(DRIFTWOOD, false, 1.0), Look::Shore(DRIFTWOOD))), 0, "the ends of the driftwood do not close its limbs");
}

#[test]
fn a_chopped_palm_keeps_its_fronds_and_shows_a_face_no_plant_part_is_mistaken_for() {
    for (class, size, material, towards) in [(PALM_CLASS, 8.0, PALM, [-127, 0, 0]), (DRIFTWOOD, 2.4, DRIFTED, [0, -127, 0])] {
        let look = Look::Shore(class);
        let plant = shore_plant(class, false, size);
        let lies = class == DRIFTWOOD;
        let hit = |p: [f32; 3]| if lies { p[0].abs() < 0.25 } else { (p[1] - 1.0).abs() < 0.6 };
        let out = |p: [f32; 3]| if lies { p[1] } else { p[0] };
        let from = plant
            .positions
            .iter()
            .zip(&plant.uvs)
            .filter(|(p, uv)| !look.is_leaf(**uv) && hit(**p))
            .map(|(p, _)| *p)
            .max_by(|a, b| out(*a).total_cmp(&out(*b)))
            .unwrap();
        let point = to_body().transform_point3(Vec3::from_array(from).as_dvec3()).to_array().map(|v| v.round() as i32);
        let broken = struck_as(&plant, look, material, (point, towards), 6);
        let pieces = bevy::tasks::block_on(cut(Arc::new(plant.clone()), look, Arc::new(broken), to_body()));
        let leaves = |geometry: &Geometry| geometry.indices.chunks_exact(3).filter(|t| geometry.uvs[t[0] as usize][0] < SHORE_CUT_UV && look.is_leaf(geometry.uvs[t[0] as usize])).count();
        assert_eq!(pieces.iter().map(|piece| leaves(&piece.geometry)).sum::<usize>(), leaves(&plant), "class {class}: a frond was lost or doubled");
        let uvs = || pieces.iter().flat_map(|piece| &piece.geometry.uvs);
        assert!(uvs().any(|uv| uv[0] >= SHORE_CUT_UV), "class {class}: the wound has no face");
        assert!(uvs().all(|uv| uv[0] >= SHORE_CUT_UV || shore_kind(*uv) <= 14), "class {class}: a corner is neither plant nor face");
        assert!(pieces.iter().flat_map(|piece| piece.geometry.positions.iter().flatten()).all(|v| v.is_finite()));
    }
}
