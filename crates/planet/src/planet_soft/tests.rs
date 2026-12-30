use super::gpu::{self, NODE_FLOATS, SOLVE_ENTRY, TEXELS, draw_text, frame_text, node_buffer_bytes, solve_text};
use super::grid::{self, BELL_SHARE, Frame, Pin, SLOTS, SoftTier, cast, lowest_clearance_mm};
use super::material::DRAW_ENTRIES;
use super::place::{CORNERS, SHEET_CLEAR_MM, SOFT_TAG, SoftKind, SoftThing, Support, Verdict, decide, jelly, net, soft_key};
use super::scene::{PATCH_SIDE, PUSHERS, STEP_S, STEPS_MOST, at, fill_of, patch_height, pins_now, steps_due};
use super::twin::sheet_of;
use crate::planet_living::chart::{Chart, Fine};
use crate::planet_living::ground::PlanetGround;
use crate::planet_living::session::{Need, Stand};
use bevy::math::{DVec3, Vec3};
use jayzee_world::place::{BodyKey, CHUNK_MM, ChunkKey, Ground, Place, Shape, Shapes, Spot, Triangle};
use jayzee_world::state::LivingWorld;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use std::collections::BTreeSet;

const CHART: Chart = Chart { centre: DVec3::ZERO, radius_m: 63_600.0 };
const HERE: Place = Place { face: 4, u: 30_000_000, v: 52_000_000 };
const SHORE_CHUNK: [i32; 2] = [900, 1_500];

pub(super) fn constant(source: &str, name: &str) -> f64 {
    let line = source.lines().find(|line| line.starts_with(&format!("const {name}:"))).unwrap_or_else(|| panic!("no constant {name}"));
    let value = line.split('=').nth(1).unwrap().trim().trim_end_matches(';').trim_end_matches('u');
    value.parse().unwrap_or_else(|_| panic!("{name} is {value}"))
}

fn checked(name: &str, source: &str, entries: &[&str]) {
    crate::wgsl_check::assert_browser_accepts(name, source);
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap_or_else(|error| panic!("{name}: {error:?}"));
    for entry in entries {
        assert!(module.entry_points.iter().any(|point| point.name == *entry), "{name} has no entry point {entry}");
    }
}

#[test]
fn every_shader_is_valid_at_every_tier_and_on_both_backends() {
    for tier in SoftTier::ALL {
        checked("solve", &solve_text(tier), &[SOLVE_ENTRY]);
        assert_eq!(constant(&frame_text(tier), "SIDE"), tier.side() as f64);
        for (lights, cascades) in [(10, 4), (1, 1)] {
            for living in [false, true] {
                let text = draw_text(tier, lights, cascades, living);
                checked("draw", &text, &DRAW_ENTRIES);
                assert_eq!(text.contains("texture_depth_2d_array"), cascades > 1);
                assert_eq!(text.contains("air_shade("), living);
            }
        }
    }
}

const WORKGROUP_BYTES_MOST: u32 = 16_384;

#[test]
fn the_solver_fits_the_workgroup_memory_every_adapter_has() {
    for tier in SoftTier::ALL {
        let module = naga::front::wgsl::parse_str(&solve_text(tier)).unwrap();
        let shared = module.global_variables.iter().filter(|(_, global)| global.space == naga::AddressSpace::WorkGroup);
        let bytes: u32 = shared.map(|(_, global)| module.types[global.ty].inner.size(module.to_ctx()).next_multiple_of(16)).sum();
        assert!(bytes > 0 && bytes <= WORKGROUP_BYTES_MOST, "{tier:?} asks for {bytes} bytes");
    }
}

#[test]
fn the_play_key_list_names_every_shader_once_without_defs() {
    let paths: Vec<&str> = gpu::PLAY_SHADER_KEYS.lines().map(|line| line.strip_suffix('\t').unwrap()).collect();
    assert_eq!(paths, [gpu::SOLVE_PATH, gpu::DRAW_PATH, gpu::SHADOW_PATH]);
}

#[test]
fn the_texel_columns_of_the_shader_are_the_ones_the_page_writes() {
    let frame = frame_text(SoftTier::High);
    for (name, value) in [
        ("SLOTS", SLOTS),
        ("PATCH_SIDE", PATCH_SIDE),
        ("PUSHERS", PUSHERS),
        ("PINS", CORNERS),
        ("TEXELS", TEXELS),
        ("T_ORIGIN", at::ORIGIN),
        ("T_AXIS_X", at::AXIS_X),
        ("T_AXIS_UP", at::AXIS_UP),
        ("T_AXIS_Z", at::AXIS_Z),
        ("T_GRID", at::GRID),
        ("T_WIND", at::WIND),
        ("T_GUST", at::GUST),
        ("T_SEA", at::SEA),
        ("T_SLOPE", at::SLOPE),
        ("T_MOTION", at::MOTION),
        ("T_STEP", at::STEP),
        ("T_MAP", at::MAP),
        ("T_STUFF", at::STUFF),
        ("T_KNOCK", at::KNOCK),
        ("T_KICK", at::KICK),
        ("T_LOOK", at::LOOK),
        ("T_PINS", at::PINS),
        ("T_PATCH", at::PATCH),
        ("T_PUSHERS", at::PUSHERS),
        ("KIND_FLAG", SoftKind::Flag.index()),
        ("KIND_NET", SoftKind::Net.index()),
        ("KIND_JELLY", SoftKind::Stranded.index()),
        ("KIND_AFLOAT", SoftKind::Drifting.index()),
    ] {
        assert_eq!(constant(&frame, name), value as f64, "{name}");
    }
    assert_eq!(constant(&frame, "BELL_SHARE") as f32, BELL_SHARE);
    assert!((constant(gpu::SOLVE_WGSL, "STEP_S") - STEP_S).abs() < 1e-7);
}

fn members(source: &str, name: &str) -> Vec<String> {
    let start = source.find(&format!("struct {name} {{")).unwrap_or_else(|| panic!("no struct {name}"));
    let body = &source[start..];
    let body = &body[body.find('{').unwrap() + 1..body.find('}').unwrap()];
    body.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("//")).map(|line| line.split(':').next().unwrap().to_owned()).collect()
}

#[test]
fn the_light_structs_are_the_ones_bevy_uploads() {
    let theirs = include_str!("../../../../vendor/bevy_pbr/src/render/mesh_view_types.wesl");
    for name in ["DirectionalCascade", "DirectionalLight"] {
        assert_eq!(members(gpu::DRAW_WGSL, name), members(theirs, name), "{name}");
    }
    let ours = members(gpu::DRAW_WGSL, "Lights");
    assert_eq!(ours[..], members(theirs, "Lights")[..ours.len()]);
}

fn shore() -> PlanetGround {
    let waterline = f64::from(SHORE_CHUNK[0] * CHUNK_MM);
    PlanetGround::sampled(move |_, u, v| (u - waterline) / 20_000.0 + 0.04 * (v / 9_000.0).sin())
}

struct Grove {
    trunks: Vec<Shape>,
}

impl Grove {
    fn key(index: usize) -> BodyKey {
        BodyKey(1 << 56 | index as u64)
    }

    fn trunk(ground: &dyn Ground, place: Place) -> Shape {
        let corners = [[-150, -150], [150, -150], [150, 150], [-150, 150]];
        let mut walls = Vec::new();
        for (n, [ax, az]) in corners.into_iter().enumerate() {
            let [bx, bz] = corners[(n + 1) % 4];
            walls.push(Triangle { corners: [[ax, -200, az], [bx, -200, bz], [bx, 6_000, bz]], leaf: false });
            walls.push(Triangle { corners: [[ax, -200, az], [bx, 6_000, bz], [ax, 6_000, az]], leaf: false });
        }
        Shape { material: 0, root: Spot { place, height_mm: ground.height_mm(place) }, yaw_q16: 0, triangles: walls.into() }
    }

    fn planted(ground: &dyn Ground, every_mm: i32) -> Grove {
        let start = ChunkKey { face: 4, i: SHORE_CHUNK[0], j: SHORE_CHUNK[1] }.origin();
        let trunks = (0..200)
            .flat_map(|j| (1..12).map(move |i| start.moved(i * every_mm, j * every_mm)))
            .map(|place| Grove::trunk(ground, place))
            .collect();
        Grove { trunks }
    }
}

impl Shapes for Grove {
    fn shape(&self, body: BodyKey) -> Option<Shape> {
        self.trunks.get((body.0 & 0xffff) as usize).filter(|_| body.0 >> 56 == 1).cloned()
    }

    fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
        let reach = i64::from(radius_mm).pow(2);
        self.trunks.iter().enumerate().filter(|(_, trunk)| trunk.root.place.distance2(&at) <= reach).map(|(index, _)| Grove::key(index)).collect()
    }
}

impl Stand for Grove {
    fn has(&self, _: Need) -> bool {
        true
    }

    fn allows(&self, _: Place) -> bool {
        true
    }

    fn length_mm(&self, _: BodyKey) -> Option<i32> {
        None
    }
}

pub(super) fn net_between(ground: &PlanetGround, at: Place) -> SoftThing {
    let grove = Grove { trunks: [-2_500, 2_500].map(|across| Grove::trunk(ground, at.moved(across, 0))).into() };
    net(ground, &grove, soft_key(at.chunk(), 1), at, 5).expect("two trunks five metres apart hold a net")
}

struct Unplanted;

impl Shapes for Unplanted {
    fn shape(&self, _: BodyKey) -> Option<Shape> {
        None
    }

    fn near(&self, _: Place, _: i32) -> Vec<BodyKey> {
        Vec::new()
    }
}

impl Stand for Unplanted {
    fn has(&self, _: Need) -> bool {
        false
    }

    fn allows(&self, _: Place) -> bool {
        true
    }

    fn length_mm(&self, _: BodyKey) -> Option<i32> {
        None
    }
}

fn chunks() -> impl Iterator<Item = ChunkKey> {
    let [i, j] = SHORE_CHUNK;
    (i - 4..i + 6).flat_map(move |i| (j..j + 60).map(move |j| ChunkKey { face: 4, i, j }))
}

fn found(seed: u64, ground: &PlanetGround, stand: &dyn Stand) -> Vec<SoftThing> {
    chunks()
        .flat_map(|chunk| match decide(seed, chunk, ground, stand) {
            Verdict::Done(things) => things,
            Verdict::Wait(_) => panic!("everything is planted"),
        })
        .collect()
}

#[test]
fn the_same_seed_lays_out_the_same_things_on_every_peer_and_another_seed_does_not() {
    let grove = Grove::planted(&shore(), 5_000);
    let first = found(1337, &shore(), &grove);
    assert_eq!(first, found(1337, &shore(), &grove));
    assert_ne!(first, found(7, &shore(), &grove));
    let keys: BTreeSet<BodyKey> = first.iter().map(|thing| thing.key).collect();
    assert_eq!(keys.len(), first.len(), "two things share a key");
    assert!(keys.iter().all(|key| key.0 >> 56 == SOFT_TAG));
    let last = ChunkKey { face: 5, i: 62_499, j: 3 };
    assert_eq!(jayzee_world::state::soft_chunk(soft_key(last, 7)), Some(last));
}

#[test]
fn a_shore_holds_every_kind_but_only_a_few_of_each() {
    let ground = shore();
    let grove = Grove::planted(&ground, 5_000);
    let things: Vec<SoftThing> = [1337, 7, 21].into_iter().flat_map(|seed| found(seed, &ground, &grove)).collect();
    for kind in [SoftKind::Awning, SoftKind::Sail, SoftKind::Flag, SoftKind::Net, SoftKind::Stranded, SoftKind::Drifting] {
        assert!(things.iter().any(|thing| thing.kind == kind), "no {kind:?} on two kilometres of shore");
    }
    assert!(things.len() < 3 * chunks().count() / 2, "{} things in {} chunks is a shop, not a beach", things.len(), 3 * chunks().count());
}

#[test]
fn nothing_hangs_in_the_ground_or_stands_in_a_tree() {
    let ground = shore();
    let grove = Grove::planted(&ground, 5_000);
    for thing in [1337, 7, 21].into_iter().flat_map(|seed| found(seed, &ground, &grove)) {
        assert_eq!(thing.root.height_mm, ground.height_mm(thing.root.place), "{:?} does not rest on the ground", thing.kind);
        if !thing.kind.is_jelly() {
            let clear = lowest_clearance_mm(&thing, &ground);
            assert!(clear >= SHEET_CLEAR_MM / 2, "{:?} comes within {clear} mm of the ground", thing.kind);
        }
        for post in &thing.posts {
            assert_eq!(post.foot.height_mm, ground.height_mm(post.foot.place));
        }
        let tied: Vec<BodyKey> = thing.ties.iter().filter_map(|tie| if let Support::Tree(tree) = tie.support { Some(tree) } else { None }).collect();
        assert_eq!(!tied.is_empty(), thing.kind == SoftKind::Net);
        let feet = thing.posts.iter().map(|post| post.foot.place).chain([thing.root.place]);
        for foot in feet {
            for tree in grove.near(foot, 20_000).into_iter().filter(|tree| !tied.contains(tree)) {
                let away = grove.shape(tree).unwrap().root.place.distance2(&foot).isqrt();
                assert!(away > 500, "{:?} is {away} mm from a trunk", thing.kind);
            }
        }
    }
}

#[test]
fn a_place_whose_trees_are_unknown_waits_instead_of_guessing() {
    let ground = shore();
    let verdicts: Vec<Verdict> = chunks().map(|chunk| decide(1337, chunk, &ground, &Unplanted)).collect();
    assert!(verdicts.iter().any(|verdict| matches!(verdict, Verdict::Wait(needs) if !needs.is_empty())));
    assert!(verdicts.iter().all(|verdict| !matches!(verdict, Verdict::Done(things) if !things.is_empty())));
}

#[test]
fn digging_a_post_out_lets_its_corners_go_for_everyone() {
    let ground = PlanetGround::sampled(|_, _, _| 2.0);
    let thing = sheet_of(SoftKind::Awning, &ground, HERE);
    let hung = cast(&CHART, &Frame::at(&CHART, Fine::of(thing.root)), &thing, 20).pins;
    let mut world = LivingWorld::new(1);
    let holding = |world: &LivingWorld| pins_now(world, &thing, hung).map(|pin| pin.holds);
    assert_eq!(holding(&world), [true; CORNERS]);
    for _ in 0..4 {
        world.sand.dig(&ground, thing.posts[1].foot.place, 600, 200);
    }
    let pins = holding(&world);
    assert!(!pins[1], "the post stands in air");
    assert!(pins[2], "a post two metres away fell too");
}

#[test]
fn a_loose_corner_lies_on_the_ground_where_nothing_solves_it() {
    let ground = PlanetGround::sampled(|_, _, _| 2.0);
    let thing = sheet_of(SoftKind::Sail, &ground, HERE);
    let hung = cast(&CHART, &Frame::at(&CHART, Fine::of(thing.root)), &thing, 20);
    let pins = hung.pins.map(|pin| Pin { holds: false, ..pin });
    let fallen = grid::draped(hung.clone(), &thing, &pins, |_, _| 0.0);
    assert!(fallen.home.iter().all(|node| (0.0..0.1).contains(&node.y)));
    assert_eq!(grid::draped(hung.clone(), &thing, &hung.pins, |_, _| 0.0).home.iter().map(|node| node.x).collect::<Vec<_>>(), hung.home.iter().map(|node| node.x).collect::<Vec<_>>());
}

#[test]
fn a_long_pause_never_runs_more_than_a_few_steps() {
    assert_eq!(steps_due(0.0, 3_600.0).0, STEPS_MOST);
    let mut lag = 0.0;
    let mut steps = 0;
    for _ in 0..144 {
        let (due, left) = steps_due(lag, 1.0 / 144.0);
        assert!((0.0..STEP_S).contains(&left));
        lag = left;
        steps += due;
    }
    assert!((59..=60).contains(&steps), "a second at 144 Hz is {steps} steps");
}

#[test]
fn a_seat_fills_its_whole_slot_and_the_memory_stays_small() {
    let root = Spot { place: HERE, height_mm: 200 };
    let thing = jelly(SoftKind::Stranded, soft_key(HERE.chunk(), 2), root, 99);
    let mut most = 0;
    for tier in SoftTier::ALL {
        let side = tier.side();
        let cast = cast(&CHART, &Frame::at(&CHART, Fine::of(root)), &thing, side);
        let fill = fill_of(3, &cast);
        assert_eq!((fill.nodes.len(), fill.pose.len()), (side * side, side * side * 2));
        assert_eq!(node_buffer_bytes(side), (SLOTS * side * side * NODE_FLOATS * 4) as u64);
        most = most.max(node_buffer_bytes(side) + (SLOTS * side * side * 2 * 16 + (SLOTS + 1) * TEXELS * 16) as u64);
        let outward = cast.home.iter().zip(&cast.normals).take(side * side / 2).skip(side).filter(|(node, normal)| normal.dot(node.truncate() * Vec3::new(1.0, 0.0, 1.0)).is_finite());
        assert_eq!(outward.count(), side * side / 2 - side);
        assert!(cast.home.iter().all(|node| node.y >= 0.0), "a stranded jelly starts in the sand");
    }
    assert!(most < 4 << 20, "{most} bytes");
}

#[test]
fn the_page_reads_the_ground_patch_like_the_shader() {
    let patch = std::array::from_fn(|index| (index % PATCH_SIDE) as f32 + 10.0 * (index / PATCH_SIDE) as f32);
    for (x, z, height) in [(-2.0, -2.0, 0.0), (0.0, 0.0, 22.0), (0.5, 0.0, 22.5), (0.0, 0.5, 27.0), (-9.0, 0.0, 20.0)] {
        assert!((patch_height(&patch, 2.0, x, z) - height).abs() < 0.02, "{x} {z}");
    }
}
