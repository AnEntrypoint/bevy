use super::bed::*;
use super::chart::{Anchor, CellRect, HALF_M, SPAN_M, Seat, exposed};
use super::gpu::*;
use super::material::{CUT_ENTRIES, SHEET_ENTRIES, SPRAY_ENTRIES, sheet_mesh, spray_mesh};
use super::source::{LOOK_WGSL, SHEET_WGSL, SIM_WGSL, SPLICES, far_text, sources, spliced};
use super::touch::{BED_WINDOWS_WAITING, ShoreBedWindow, ShoreInbox, ShoreTouch, TOUCHES_PER_FRAME, TOUCHES_WAITING, Touch, chosen};
use super::twin::{CONSTANTS, smoothstep};
use super::window::{bed_writes, eased};
use crate::height::{HashVersion, Planet, PlanetConfig};
use crate::planet_lod::patch::GRID_CELLS;
use crate::planet_lod::quadtree::NodeKey;
use crate::planet_water::leaves::{LATTICE, LandCache, WATER_MAX_LEVEL, land_heights, lattice_dir};
use crate::planet_water::mesh::instance_indices;
use bevy::math::{DVec2, DVec3, IVec2};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::tasks::block_on;
use jayzee_world::place::{ChunkKey, Ground, Place};
use jayzee_world::sand::Sand;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use std::collections::HashSet;
use std::sync::Arc;

const RADIUS: f64 = 63_600.0;

pub(super) fn constant(source: &str, name: &str) -> f64 {
    let line = source.lines().find(|line| line.starts_with(&format!("const {name}:"))).unwrap_or_else(|| panic!("no constant {name}"));
    let value = line.split('=').nth(1).unwrap().trim().trim_end_matches(';').trim_end_matches('u');
    value.parse().unwrap_or_else(|_| panic!("{name} is {value}"))
}

fn checked(name: &str, source: &str, entries: &[&str]) -> naga::Module {
    crate::wgsl_check::assert_browser_accepts(name, source);
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap_or_else(|error| panic!("{name}: {error:?}"));
    for entry in entries {
        assert!(module.entry_points.iter().any(|point| point.name == *entry), "{name} has no entry point {entry}");
    }
    module
}

#[test]
fn every_shader_is_valid_and_has_the_entry_points_the_pipelines_name() {
    let sources = sources(&far_text()).unwrap();
    checked("cut", &sources.cut, &CUT_ENTRIES);
    checked("sheet", &sources.sheet, &SHEET_ENTRIES);
    checked("spray", &sources.spray, &SPRAY_ENTRIES);
    checked("drive", &sources.drive, &DRIVE_ENTRIES);
    let sim = checked("sim", &sources.sim, &SIM_ENTRIES);
    for point in &sim.entry_points {
        let wanted = if point.name == "fling" { [SPRAY_WORKGROUP, 1, 1] } else { [GRID_WORKGROUP, GRID_WORKGROUP, 1] };
        assert_eq!(point.workgroup_size, wanted, "{}", point.name);
    }
}

#[test]
fn the_far_water_is_hooked_everywhere_or_not_at_all() {
    let far = far_text();
    for (anchor, _) in SPLICES {
        assert_eq!(far.matches(anchor).count(), 1, "{anchor}");
        assert!(spliced(&far.replacen(anchor, "", 1)).is_err(), "a lost hook has to turn the shore off: {anchor}");
    }
    let hooked = spliced(&far).unwrap();
    assert!(!hooked.contains("fn water_fragment(") && hooked.contains("fn far_water("));
}

#[test]
fn the_params_have_the_layout_the_shader_reads() {
    let module = checked("sim", &sources(&far_text()).unwrap().sim, &[]);
    let (_, shore) = module.types.iter().find(|(_, held)| held.name.as_deref() == Some("Shore")).unwrap();
    let naga::TypeInner::Struct { span, members } = &shore.inner else { panic!("Shore is a struct") };
    let bytes = shore_params_bytes(&ShoreParams { covers: 7.0, seed: 0x1234_5678, tide: 3.5, ..default() });
    assert_eq!(bytes.len(), *span as usize);
    let word = |name: &str| {
        let offset = members.iter().find(|member| member.name.as_deref() == Some(name)).unwrap().offset as usize;
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    };
    assert_eq!((f32::from_bits(word("covers")), f32::from_bits(word("tide")), word("seed")), (7.0, 3.5, 0x1234_5678));
}

#[test]
fn the_cpu_twin_and_the_kernels_share_their_constants() {
    for (name, value) in CONSTANTS {
        assert_eq!(constant(SIM_WGSL, name) as f32, value, "{name}");
    }
    assert_eq!(constant(SIM_WGSL, "DRIVE_SIDE"), f64::from(DRIVE_SIDE));
    assert_eq!(constant(super::source::DRIVE_WGSL, "DRIVE_SIDE"), f64::from(DRIVE_SIDE));
}

#[test]
fn every_dispatch_covers_its_texture_and_every_buffer_holds_its_dispatch() {
    for tier in ShoreTier::ALL {
        let image = field_image(tier.cells(), TextureUsages::STORAGE_BINDING);
        let size = image.texture_descriptor.size;
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba32Float);
        assert!(grid_groups(tier.cells()) * GRID_WORKGROUP >= size.width.max(size.height));
        assert_eq!(size.width, size.height);
        assert_eq!(spray_bytes(tier), tier.droplets() as usize * DROPLET_BYTES);
        assert_eq!(TOUCH_BYTES, (TOUCHES_PER_FRAME * 32) as u64);
        assert_eq!(size_of::<Touch>(), 32);
        assert!(spray_groups(tier.droplets()) * SPRAY_WORKGROUP >= tier.droplets());
        assert_eq!(tier.cells() % super::chart::SHIFT_CELLS as u32, 0);
        assert_eq!(tier.cells() % tier.sheet_quads(), 0);
        assert!((tier.cell_m() * f64::from(tier.cells()) - SPAN_M).abs() < 1e-9);
    }
}

fn weight(reach: f64, strength: f64) -> f64 {
    let (core, rim) = (constant(LOOK_WGSL, "SHORE_CORE_SHARE"), constant(LOOK_WGSL, "SHORE_RIM_SHARE"));
    f64::from(1.0 - smoothstep(core as f32, rim as f32, reach as f32)) * eased(strength)
}

#[test]
fn the_near_water_has_faded_to_the_far_water_before_the_far_water_begins() {
    let [rim, cut, edge] = ["SHORE_RIM_SHARE", "SHORE_CUT_SHARE", "SHORE_EDGE_SHARE"].map(|name| constant(LOOK_WGSL, name));
    assert!(rim < cut && cut < edge && edge < 1.0);
    let coarsest = SPAN_M / f64::from(ShoreTier::Low.sheet_quads());
    assert!((edge - cut) * HALF_M > coarsest, "the sheet has to overlap the far water by more than one of its quads");
    assert_eq!(weight(rim, 1.0), 0.0);
    assert_eq!(weight(cut, 1.0), 0.0);
    assert_eq!(weight(0.0, 1.0), 1.0);
    assert_eq!(weight(0.0, 0.0), 0.0);
    let (tide, swell) = (0.2, 0.9);
    let level = |reach: f64| tide + (swell - tide) * weight(reach, 1.0);
    let steps: Vec<f64> = (0..=2000).map(|n| level(f64::from(n) / 2000.0)).collect();
    let rise = steps.windows(2).map(|pair| (pair[1] - pair[0]).abs() / (HALF_M / 2000.0)).fold(0.0, f64::max);
    assert!(rise < 0.12, "the blend tilts the surface by {rise}");
    let bends = steps.windows(3).map(|three| (three[2] - 2.0 * three[1] + three[0]).abs()).fold(0.0, f64::max);
    assert!(bends < 1e-4, "the blend has a crease of {bends} m");
}

#[test]
fn a_spot_finds_the_direction_it_came_from_on_every_face() {
    for face in 0..6u8 {
        for (x, y) in [(3u32, 900u32), (512, 512), (1023, 0)] {
            let dir = NodeKey { face, level: 10, x, y }.dir(0.3, 0.6);
            let spot = FaceSpot::of(dir);
            assert_eq!(spot.face, face);
            assert!((spot.dir() - dir).length() < 1e-12);
            let place = spot.place(RADIUS);
            assert!((FaceSpot::of_place(place, RADIUS).dir() - dir).length() * RADIUS < 0.002);
        }
    }
}

fn planet() -> Arc<Planet> {
    static PLANET: std::sync::OnceLock<Arc<Planet>> = std::sync::OnceLock::new();
    PLANET
        .get_or_init(|| {
            let config = PlanetConfig { seed: 1337, hpf_res: 128, hash: HashVersion::Integer, relief_scale: None, anchor_dir: [0.0, 1.0, 0.0], radius: RADIUS, carves: Vec::new() };
            Arc::new(Planet::new(&config))
        })
        .clone()
}

fn job(seat: Seat, tide_m: f64) -> BedJob {
    let rects = vec![CellRect { low: seat.origin, high: seat.origin + IVec2::new(48, 40) }];
    BedJob { seat, rects, radius: RADIUS, tide_m, sand: SandChunks::default(), obstacles: Arc::default() }
}

fn level_of(planet: &Planet, seat: &Seat) -> f64 {
    planet.height(seat.anchor.up.to_array(), RADIUS)
}

fn only_fill(outcome: BedOutcome) -> BedFill {
    match outcome {
        BedOutcome::Filled { mut fills, .. } => fills.remove(0),
        BedOutcome::Inland => panic!("the tide was put at the ground, so there is a coast"),
    }
}

fn sloping_seat(planet: &Planet) -> Seat {
    (0..400)
        .map(|n| Seat::at(DVec3::new((f64::from(n) * 0.7).sin(), (f64::from(n) * 0.31).cos(), (f64::from(n) * 1.3).cos()), 256))
        .find(|seat| {
            let heights: Vec<f64> = survey_points(seat).iter().map(|at| planet.height(seat.anchor.dir(*at, RADIUS).to_array(), RADIUS)).collect();
            let survey = surveyed(&survey_points(seat), &heights, level_of(planet, seat));
            survey.highest - survey.lowest > 2.0 && survey.holds_a_coast(level_of(planet, seat))
        })
        .expect("some of four hundred places slopes")
}

#[test]
fn the_bed_is_the_ground_and_its_far_land_is_what_the_sea_mesh_interpolates() {
    let planet = planet();
    let seat = sloping_seat(&planet);
    let tide = level_of(&planet, &seat);
    let (outcome, tiles) = block_on(build_bed(planet.clone(), job(seat, tide), LandCache::default()));
    let fill = only_fill(outcome);
    let mut worst = 0.0f64;
    for (cell, texel) in fill.rect.cells().zip(&fill.texels) {
        let dir = seat.anchor.dir(seat.cell_centre_m(cell), RADIUS);
        worst = worst.max((f64::from(texel[2]) - planet.height(dir.to_array(), RADIUS)).abs());
        assert_eq!(texel[0], texel[2]);
    }
    assert!(worst < 0.25, "the bed misses the ground by {worst} m");
    let key = tiles.keys().copied().find(|key| key.level == WATER_MAX_LEVEL).unwrap();
    let land = land_heights(key, &|dir: DVec3| planet.height(dir.to_array(), RADIUS));
    for triangle in instance_indices().chunks_exact(3) {
        let corners: Vec<usize> = triangle.iter().map(|index| *index as usize).collect();
        let dir = corners.iter().map(|point| lattice_dir(key, *point)).sum::<DVec3>().normalize();
        let want = corners.iter().map(|point| land[*point]).sum::<f64>() / 3.0;
        let got = far_land_m(&tiles, dir);
        let relief = corners.iter().map(|point| (land[*point] - want).abs()).fold(0.0, f64::max);
        assert!((got - want).abs() < 1e-3 + relief * 1e-3, "{got} against {want}");
    }
    assert_eq!(LATTICE * LATTICE, land.len());
}

#[test]
fn high_ground_and_deep_water_have_no_coast() {
    let planet = planet();
    let seat = sloping_seat(&planet);
    for tide in [level_of(&planet, &seat) - 400.0, level_of(&planet, &seat) + 400.0] {
        let (outcome, _) = block_on(build_bed(planet.clone(), job(seat, tide), LandCache::default()));
        assert!(matches!(outcome, BedOutcome::Inland), "tide {tide}");
    }
}

#[test]
fn the_waves_are_sent_up_the_slope() {
    let points = survey_points(&Seat::at(DVec3::Z, 256));
    let uphill = DVec2::new(0.6, -0.8);
    let heights: Vec<f64> = points.iter().map(|at| at.dot(uphill) * 0.05 + 0.3).collect();
    let survey = surveyed(&points, &heights, 0.3);
    assert!((survey.inward - uphill).length() < 1e-6, "{:?}", survey.inward);
    assert!(survey.holds_a_coast(0.3) && !survey.holds_a_coast(-20.0) && !survey.holds_a_coast(20.0));
}

struct Level;

impl Ground for Level {
    fn height_mm(&self, _: Place) -> i32 {
        1000
    }
}

#[test]
fn dug_sand_moves_the_bed_and_disturbs_only_the_cells_around_it() {
    let seat = Seat::at(DVec3::new(0.4, 0.5, 0.77), 256);
    let hole = FaceSpot::of(seat.anchor.dir(DVec2::new(6.0, -9.0), RADIUS)).place(RADIUS);
    let mut sand = Sand::new();
    sand.dig(&Level, hole, 600, 300);
    let mut shown = ShoreSand::default();
    let changed: Vec<ChunkKey> = sand.changed();
    shown.follow(&sand, &changed);
    let chunks = shown.chunks();
    for (du, dv) in [(0, 0), (70, -40), (400, 333), (-555, 201), (9000, 0)] {
        let at = hole.moved(du, dv);
        let got = sand_delta_m(&chunks, at.face, [f64::from(at.u), f64::from(at.v)]) * 1000.0;
        assert!((got - f64::from(sand.delta_mm(at))).abs() <= 1.0, "{got} against {}", sand.delta_mm(at));
    }
    assert!(sand_delta_m(&chunks, hole.face, [f64::from(hole.u), f64::from(hole.v)]) < -0.05);
    let rects: Vec<CellRect> = shown.disturbed.iter().filter_map(|disturbed| disturbed_cells(disturbed, &seat, RADIUS)).collect();
    let cell = (DVec2::new(6.0, -9.0) / seat.cell_m()).floor().as_ivec2();
    assert!(rects.iter().any(|rect| rect.cells().any(|at| at == cell)));
    assert!(rects.iter().map(|rect| rect.cells().count()).sum::<usize>() < 2500);
    shown.disturbed.clear();
    shown.follow(&sand, &changed);
    assert!(shown.disturbed.is_empty(), "the same sand disturbs nothing");
}

#[test]
fn a_rock_stands_in_the_way_of_the_water_and_not_in_the_drawn_sand() {
    let planet = planet();
    let seat = sloping_seat(&planet);
    let middle = seat.cell_centre_m(seat.origin + IVec2::new(20, 20));
    let place = FaceSpot::of(seat.anchor.dir(middle, RADIUS)).place(RADIUS);
    let mut obstacles = ShoreObstacles::default();
    obstacles.set(vec![ShoreObstacle { place, radius_m: 1.5, top_m: 0.8 }]);
    assert_eq!(obstacles.disturbed.len(), 1);
    let mut work = job(seat, level_of(&planet, &seat));
    work.obstacles = obstacles.standing();
    let fill = only_fill(block_on(build_bed(planet, work, LandCache::default())).0);
    let raised = |x: usize, y: usize| fill.texels[y * 48 + x][0] - fill.texels[y * 48 + x][2];
    assert!((raised(20, 20) - 0.8).abs() < 0.02 && raised(30, 20) == 0.0);
}

#[test]
fn a_trunk_thinner_than_a_cell_still_stands_in_the_way_of_the_water() {
    let planet = planet();
    let seat = sloping_seat(&planet);
    for aside in [0.0, 0.25, 0.49] {
        let middle = seat.cell_centre_m(seat.origin + IVec2::new(20, 20)) + DVec2::splat(aside * seat.cell_m());
        let place = FaceSpot::of(seat.anchor.dir(middle, RADIUS)).place(RADIUS);
        let mut obstacles = ShoreObstacles::default();
        obstacles.set(vec![ShoreObstacle { place, radius_m: 0.06, top_m: 4.0 }]);
        let mut work = job(seat, level_of(&planet, &seat));
        work.obstacles = obstacles.standing();
        let fill = only_fill(block_on(build_bed(planet.clone(), work, LandCache::default())).0);
        let highest = fill.texels.iter().map(|texel| texel[3]).fold(0.0, f32::max);
        assert!(highest > 0.3, "a trunk {aside} cells off the middle raises the bed by only {highest} m");
    }
}

fn blurred_mark([x, y]: [i32; 2], mark: [i32; 2]) -> f64 {
    let share = |a: i32, b: i32| f64::from((2 - (a - b).abs()).max(0));
    share(x, mark[0]) * share(y, mark[1]) / 16.0
}

fn read_between(at: [f64; 2], field: &impl Fn([i32; 2]) -> f64) -> f64 {
    let low = at.map(|c| c.floor() as i32);
    let part = [at[0] - f64::from(low[0]), at[1] - f64::from(low[1])];
    let row = |dy: i32| field([low[0], low[1] + dy]) * (1.0 - part[0]) + field([low[0] + 1, low[1] + dy]) * part[0];
    row(0) * (1.0 - part[1]) + row(1) * part[1]
}

#[test]
fn every_quad_that_shows_a_wet_mark_keeps_its_four_corners_on_the_sand() {
    assert!(SHEET_WGSL.contains("corners(across).low + SEARCH_FROM") && SHEET_WGSL.contains("vec2<i32>(i, j) * SEARCH_STEP"));
    let [from, step, side] = ["SEARCH_FROM", "SEARCH_STEP", "SEARCH_SIDE"].map(|name| constant(SHEET_WGSL, name) as i32);
    let (wet, ragged) = (constant(SHEET_WGSL, "SEARCH_WET"), constant(SHEET_WGSL, "RAGGED_M") / 2.0);
    for tier in ShoreTier::ALL {
        assert_eq!(tier.cells() / tier.sheet_quads(), 2);
        let stray = ragged / tier.cell_m();
        let mut shown = 0;
        for mark in [[0, 0], [1, 0], [0, 1], [1, 1]] {
            for strength in [1.0, 0.02] {
                let field = |cell: [i32; 2]| blurred_mark(cell, mark) * strength;
                let raised = |corner: [i32; 2]| (0..side * side).any(|n: i32| field([2 * corner[0] - 1 + from + step * (n % side), 2 * corner[1] - 1 + from + step * (n / side)]) > wet);
                for quad in (-5..=5).flat_map(|y| (-5..=5).map(move |x| [x, y])) {
                    let is_shown = (0..81 * 9).any(|n: i32| {
                        let (spot, shift) = (n / 9, n % 9);
                        let at = [(spot % 9, shift % 3, quad[0]), (spot / 9, shift / 3, quad[1])].map(|(part, shift, quad)| f64::from(2 * quad) - 0.5 + f64::from(part) / 4.0 + f64::from(shift - 1) * stray);
                        read_between(at, &field) > 0.004
                    });
                    if is_shown {
                        shown += 1;
                        let up = [[0, 0], [1, 0], [0, 1], [1, 1]].iter().all(|step| raised([quad[0] + step[0], quad[1] + step[1]]));
                        assert!(up, "{tier:?}: quad {quad:?} shows the mark at {mark:?} and one of its corners is buried");
                    }
                }
            }
        }
        assert!(shown > 20, "{tier:?} showed only {shown} quads");
    }
}

#[test]
fn both_the_sheet_and_the_cut_sea_know_when_they_are_seen_from_below() {
    let sources = sources(&far_text()).unwrap();
    for (name, text) in [("cut", &sources.cut), ("sheet", &sources.sheet)] {
        assert!(text.contains("shored.below = select("), "{name}");
        let (below, above) = (text.find("if (shored.below > 0.5) {").unwrap(), text.find("else if (water.underwater > 0.5) {").unwrap());
        assert!(below < above, "{name} asks first how deep the camera is");
    }
}

#[test]
fn a_move_exposes_each_new_cell_once_and_no_old_cell() {
    for (dx, dy) in [(8, 0), (-16, 8), (0, -24), (24, 40), (300, 0)] {
        let (from, to) = (IVec2::new(-13, 77), IVec2::new(-13 + dx, 77 + dy));
        let old: HashSet<IVec2> = CellRect::window(from, 64).cells().collect();
        let cells: Vec<IVec2> = exposed(from, to, 64).iter().flat_map(CellRect::cells).collect();
        let once: HashSet<IVec2> = cells.iter().copied().collect();
        let wanted: HashSet<IVec2> = CellRect::window(to, 64).cells().filter(|cell| !old.contains(cell)).collect();
        assert_eq!(cells.len(), once.len());
        assert_eq!(once, wanted, "move by {dx} {dy}");
    }
}

#[test]
fn a_fill_across_the_wrap_is_split_and_loses_no_texel() {
    let rect = CellRect { low: IVec2::new(-5, 60), high: IVec2::new(9, 70) };
    let fill = BedFill { rect, texels: rect.cells().map(|cell| [cell.x as f32, cell.y as f32, 0.0, 0.0]).collect() };
    let writes = bed_writes(&fill, 64);
    assert_eq!(writes.len(), 4);
    for write in &writes {
        assert_eq!(write.texels.len() as u32, write.size.x * write.size.y);
        assert!(write.at.x + write.size.x <= 64 && write.at.y + write.size.y <= 64);
        for (index, texel) in write.texels.iter().enumerate() {
            let at = write.at + UVec2::new(index as u32 % write.size.x, index as u32 / write.size.x);
            assert_eq!([(texel[0] as i32).rem_euclid(64), (texel[1] as i32).rem_euclid(64)], [at.x as i32, at.y as i32]);
        }
    }
}

#[test]
fn the_sheet_covers_the_round_window_without_a_gap() {
    for tier in ShoreTier::ALL {
        let mesh = sheet_mesh(tier.sheet_quads());
        let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("positions") };
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        let area: f64 = indices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|index| positions[index]);
                let doubled = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                assert!(doubled > 0.0, "a triangle is turned over");
                f64::from(doubled) * 0.5
            })
            .sum();
        assert!(area > std::f64::consts::PI && area < 3.3, "{tier:?} covers {area}");
    }
    let droplets = spray_mesh(64);
    assert_eq!((droplets.count_vertices(), droplets.indices().unwrap().len()), (256, 384));
}

#[test]
fn an_anchor_measures_metres_on_the_ground() {
    let anchor = Anchor::at(DVec3::new(-0.2, 0.9, 0.4));
    assert!((anchor.east.cross(anchor.north) - anchor.up).length() < 1e-12);
    let at = DVec2::new(31.0, -22.0);
    assert!((anchor.metres(anchor.dir(at, RADIUS), RADIUS).unwrap() - at).length() < 1e-6);
    assert!(anchor.metres(-anchor.up, RADIUS).is_none());
    assert!(((anchor.dir(at, RADIUS) - anchor.up).length() * RADIUS - at.length()).abs() < 1e-3);
}

#[test]
fn the_foam_pattern_repeats_exactly_where_its_coordinates_wrap() {
    let period = super::window::PATTERN_M;
    for call in ["shore_noise(p * 0.5, 512)", "shore_noise(p * 2.0 + 17.0, 2048)", "shore_noise(p + 31.0, 1024)", "shore_noise(base * 4.0, 4096)", "shore_noise(base * 2.0 + 11.0, 2048)", "shore_noise(base * 8.0 + 7.0, 8192)", "shore_noise(torn_at * 5.0, 5120)", "shore_noise(torn_at * 16.0 + 5.0, 16384)"] {
        assert!(SHEET_WGSL.contains(call), "{call}");
        let cells: f64 = call.trim_end_matches(')').rsplit(", ").next().unwrap().parse().unwrap();
        let scale: f64 = call.split_once("* ").map_or(1.0, |(_, rest)| rest.split([' ', ',']).next().unwrap().parse().unwrap());
        assert_eq!(period * scale, cells, "{call}");
    }
    for name in ["FOAM_CLUMP", "FOAM_LUMP", "FOAM_SMALL", "FOAM_TINY"] {
        assert!(SHEET_WGSL.contains(&format!(", {name}), 1024)")), "{name}");
        let line = SHEET_WGSL.lines().find(|line| line.starts_with(&format!("const {name}:"))).unwrap();
        let sides = line.rsplit_once('(').unwrap().1.trim_end_matches(");");
        assert!(sides.split(", ").all(|side| period * side.parse::<f64>().unwrap() % 1024.0 == 0.0), "{line}");
    }
    let lace_m = constant(SHEET_WGSL, "LACE_CELLS_M");
    for (call, cell_m) in [("cell_walls(bent / LACE_CELLS_M, 16384)", lace_m)] {
        assert!(SHEET_WGSL.contains(call), "{call}");
        let cells: f64 = call.trim_end_matches(')').rsplit(", ").next().unwrap().parse().unwrap();
        assert_eq!(period / cell_m, cells, "{call}");
    }
}

#[test]
fn foam_of_any_strength_keeps_its_holes_and_lets_the_water_through() {
    assert!(SHEET_WGSL.contains("let bar = mix(FOAM_NO_BAR, FOAM_FULL_BAR, amount);"));
    let [bar, thin, thick, close] = ["FOAM_FULL_BAR", "FOAM_THIN_COVER", "FOAM_THICK_COVER", "FOAM_CLOSE_COVER"].map(|name| constant(SHEET_WGSL, name));
    assert!(bar > 0.1, "the middle of a foam cell is covered at full strength");
    assert!(thin < thick && thick < 0.9 && close * thick < 0.5, "foam at the eye hides the water behind it");
}

#[test]
fn the_cells_in_old_foam_are_small_and_weak() {
    let [cell, share] = ["LACE_CELLS_M", "LACE_SHARE"].map(|name| constant(SHEET_WGSL, name));
    assert!((0.03..=0.1).contains(&cell) && share <= 0.2);
}

#[test]
fn a_foam_pattern_is_gone_before_it_is_stretched_much_past_two_times() {
    let [from, full] = ["FOAM_KEPT_FROM", "FOAM_KEPT_FULL"].map(|name| constant(SHEET_WGSL, name));
    let unstretched = |east: DVec2, north: DVec2| {
        let (a, b, c, d) = (1.0 - east.x, -north.x, -east.y, 1.0 - north.y);
        0.5 * ((a + d).hypot(c - b) - (a - d).hypot(b + c))
    };
    for times in [1.0, 1.5, 2.3, 4.0] {
        let pulled = 1.0 - 1.0 / times;
        for turn in [0.0, 0.7, 1.9] {
            let along = DVec2::from_angle(turn);
            assert!((unstretched(along * along.x * pulled, along * along.y * pulled) - 1.0 / times).abs() < 1e-9);
        }
    }
    assert!(1.0 / from <= 2.3 && 1.0 / full >= 1.5, "{from} {full}");
}

#[test]
fn spray_never_fills_the_view() {
    let [mist, drop, from, full] = ["MIST_MOST_SHARE", "DROP_MOST_SHARE", "CLOSE_FROM_M", "CLOSE_FULL_M"].map(|name| constant(super::source::SPRAY_WGSL, name));
    assert!(mist <= 0.05 && drop < mist && from >= 0.9 && full > from);
}

#[test]
fn the_earlier_sea_is_a_valid_shader_of_its_own() {
    let now = sources(&far_text()).unwrap().sim;
    let before = super::source::earlier_sea(&now).unwrap();
    checked("the earlier sim", &before, &SIM_ENTRIES);
    assert!(before.contains("0.16 * water.w *") && !before.contains("let middle = clamp"));
}

#[test]
fn the_shore_bends_its_view_of_the_floor_by_depth_and_distance_only() {
    let sources = sources(&far_text()).unwrap();
    for (name, text) in [("cut", &sources.cut), ("sheet", &sources.sheet)] {
        assert!(text.contains("clamp(screen_uv + shore_refracted("), "{name}");
        assert_eq!(text.matches("* n_o_v * 0.36").count(), 1, "{name}");
    }
    assert!(constant(LOOK_WGSL, "SHORE_SHIFT_MOST") <= 0.05);
    assert!((constant(LOOK_WGSL, "SHORE_AIR_TO_WATER") * 1.333 - 1.0).abs() < 1e-3);
}

#[test]
fn the_film_is_drawn_over_the_coarse_ground_triangles_it_wets() {
    const GROUND_LEVEL: u8 = 13;
    let planet = planet();
    let seat = sloping_seat(&planet);
    let tide = level_of(&planet, &seat);
    let mut work = job(seat, tide);
    work.rects.push(CellRect { low: IVec2::splat(-24), high: IVec2::splat(24) });
    let (_, tiles) = block_on(build_bed(planet.clone(), work, LandCache::default()));
    let finer = 1u32 << (GROUND_LEVEL - WATER_MAX_LEVEL);
    let height = |dir: DVec3| planet.height(dir.to_array(), RADIUS);
    let lift = constant(SHEET_WGSL, "LIFT_NEAR_M");
    let (mut near_the_water, mut poking_through) = (0u32, 0u32);
    for broad in tiles.keys().filter(|key| key.level == WATER_MAX_LEVEL) {
        for n in 0..finer * finer {
            let key = NodeKey { face: broad.face, level: GROUND_LEVEL, x: broad.x * finer + n % finer, y: broad.y * finer + n / finer };
            let at = |x: usize, y: usize| key.dir(x as f64 / GRID_CELLS as f64, y as f64 / GRID_CELLS as f64);
            for (x, y, half) in (0..GRID_CELLS).flat_map(|y| (0..GRID_CELLS).flat_map(move |x| [(x, y, 0), (x, y, 1)])) {
                let corners = [at(x + half, y + half), at(x + 1, y), at(x, y + 1)];
                let drawn = corners.map(height);
                let middle = drawn.iter().sum::<f64>() / 3.0;
                let relief = drawn.iter().map(|level| (level - middle).abs()).fold(0.0, f64::max);
                if (middle - tide).abs() > 0.8 || relief > 0.3 {
                    continue;
                }
                near_the_water += 1;
                poking_through += u32::from(middle - height(corners.iter().sum::<DVec3>().normalize()) > lift);
            }
        }
    }
    assert!(near_the_water > 50, "only {near_the_water} triangles at the waterline");
    assert!(poking_through * 20 < near_the_water, "{poking_through} of {near_the_water} ground triangles stand through the film");
}

fn splash_at(seat: &Seat, at_m: DVec2, radius_m: f32) -> ShoreTouch {
    ShoreTouch::splash(FaceSpot::of(seat.anchor.dir(at_m, RADIUS)).place(RADIUS), radius_m, 3.0)
}

#[test]
fn touches_are_bounded_nearest_first_and_only_inside_the_window() {
    let seat = Seat::at(DVec3::new(0.4, 0.5, 0.77), 256);
    let mut inbox = ShoreInbox::default();
    for n in 0..200 {
        inbox.touch(splash_at(&seat, DVec2::new(f64::from(n) * 0.4 - 40.0, 0.0), 0.5));
    }
    inbox.touch(ShoreTouch { push_mps: f32::NAN, ..splash_at(&seat, DVec2::ZERO, 0.5) });
    assert_eq!(inbox.touches.len(), TOUCHES_WAITING);
    let given = chosen(&inbox.touches, &seat, &seat.anchor, RADIUS);
    assert_eq!(given.len(), TOUCHES_PER_FRAME);
    assert!(given.iter().all(|touch| Vec2::from_array(touch.at).length() <= HALF_M as f32));
    assert!(given.windows(2).all(|pair| Vec2::from_array(pair[0].at).length() <= Vec2::from_array(pair[1].at).length()));
    let mut inbox = ShoreInbox::default();
    inbox.touch(ShoreTouch { push_mps: 900.0, velocity: seat.anchor.east.as_vec3() * 50.0, ..splash_at(&seat, DVec2::new(3.0, -2.0), 0.01) });
    let one = chosen(&inbox.touches, &seat, &seat.anchor, RADIUS)[0];
    assert!((Vec2::from_array(one.at) - Vec2::new(3.0, -2.0)).length() < 0.01);
    assert!(one.radius >= seat.cell_m() as f32 && one.push <= 4.0 && one.along[0] > 0.0 && one.along[0] <= 4.0 && one.along[1].abs() < 0.01);
}

#[test]
fn a_bed_window_changes_only_its_own_cells_and_a_full_queue_loses_none() {
    let mut sand = ShoreSand::default();
    let mut inbox = ShoreInbox::default();
    let window = |i: i32, depth: i16| ShoreBedWindow { face: 2, low: [i * 20 - 100, -7], size: [20, 9], deltas_mm: Arc::new(vec![depth; 180]) };
    let sent = BED_WINDOWS_WAITING as i32 + 5;
    for i in 0..sent {
        inbox.bed(window(i, -(i as i16) - 1), &mut sand);
    }
    inbox.bed(ShoreBedWindow { size: [20, 10], ..window(0, 500) }, &mut sand);
    inbox.lay(BED_WINDOWS_WAITING, &mut sand);
    let chunks = sand.chunks();
    let centre = |cell: i32| (f64::from(cell) + 0.5) * f64::from(jayzee_world::sand::CELL_MM);
    for i in 0..sent {
        let got = sand_delta_m(&chunks, 2, [centre(i * 20 - 90), centre(-3)]);
        assert!((got * 1000.0 + f64::from(i) + 1.0).abs() < 1e-6, "window {i} holds {got}");
    }
    assert_eq!(sand_delta_m(&chunks, 2, [centre(-103), centre(-3)]), 0.0);
    assert_eq!(sand_delta_m(&chunks, 2, [centre(-90), centre(4)]), 0.0);
    for i in 0..sent {
        sand.lay(&window(i, 0));
    }
    assert!(sand.chunks().is_empty(), "levelled sand keeps no memory");
}
