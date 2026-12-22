use super::tests::{CHART, calm, placed_one};
use super::*;
use crate::globe::GlobeWorld;
use crate::planet_living::player::{Steer, Stride};
use crate::planet_living::tools::{Aim, REACH_M, Tool, aim};
use crate::planet_poses::COAST;
use crate::planet_veg::gpu::buffers::{GpuRecord, RockRecord, TreeRecord};
use crate::planet_veg::species::load_species;
use bevy::tasks::block_on;
use jayzee_world::clock::TICK_MS;
use jayzee_world::clock::WorldClock;
use jayzee_world::event::{Act, WorldEvent};
use jayzee_world::hash::mix3;
use jayzee_world::place::Ground;
use jayzee_world::state::LivingWorld;
use jayzee_world::weather::{FRONTS, Front};
use std::f64::consts::TAU;
use std::sync::OnceLock;

const HERE: Place = Place { face: 4, u: 48_000_000, v: 52_000_000 };
const FLOOR_MM: i32 = 2_000;
const UPRIGHT_PALM: u32 = shore::PALM + 1;
const STRIKE_TICKS: u64 = 8;
const BLOWS_MAX: u64 = 400;

struct Flat;

impl Ground for Flat {
    fn height_mm(&self, _: Place) -> i32 {
        FLOOR_MM
    }
}

fn moulds() -> Vec<Mould> {
    static MOULDS: OnceLock<Vec<Mould>> = OnceLock::new();
    MOULDS.get_or_init(|| block_on(rock_moulds())).clone()
}

fn cast(chart: Chart) -> PlanetShapes {
    let shapes = PlanetShapes::new(chart);
    let moulds = moulds();
    shapes.cast(vec![moulds[0].clone()], moulds);
    shapes
}

fn shore_plot(shapes: &PlanetShapes, at: Place) -> Plot {
    shapes.plots(at, 1 - REACH_MAX_MM).into_iter().find(|plot| plot.chunk & SHORE_KEY != 0).expect("the planet has shore plots")
}

fn one(class: u32, scale: f32) -> (PlanetShapes, BodyKey) {
    let shapes = cast(CHART);
    for plot in shapes.plots(HERE, 100_000) {
        shapes.stock().plots.insert(plot, Vec::new());
    }
    let record = RockRecord { local_position: [0.0; 3], scale, rotation: [0.0, 0.0, 0.0, 1.0], squash: 1.0, variant: 0.3, kind: FIRST_CLASS + class };
    let mut bytes = Vec::new();
    record.write(&mut bytes);
    let plot = shore_plot(&shapes, HERE);
    shapes.plant(plot, &placed_one(HERE, FLOOR_MM, VegKind::Rock, &bytes));
    (shapes, plot.body(0))
}

fn trunk_at(shape: &Shape, level_mm: i32) -> Place {
    let wood = shape.triangles.iter().filter(|triangle| !triangle.leaf).flat_map(|triangle| triangle.corners);
    let ring: Vec<[i32; 3]> = wood.filter(|corner| (corner[1] - level_mm).abs() < 350).collect();
    assert!(!ring.is_empty(), "no wood at {level_mm} mm");
    let mean = |axis: usize| (ring.iter().map(|corner| i64::from(corner[axis])).sum::<i64>() / ring.len() as i64) as i32;
    shape.root.place.moved(mean(0), mean(2))
}

fn look(world: &LivingWorld, shapes: &PlanetShapes, from: Place, toward: Place, drop_mm: i32) -> Option<Aim> {
    let eye = Fine::of(Spot { place: from, height_mm: FLOOR_MM + 1_550 });
    let gaze = CHART.world_offset(eye, [f64::from(toward.u - from.u), f64::from(-drop_mm), f64::from(toward.v - from.v)]).normalize();
    aim(&CHART, world, &Flat, shapes, &calm(), eye, gaze, REACH_M)
}

fn closest_mm(shapes: &PlanetShapes, middle: Place) -> i64 {
    let world = LivingWorld::new(1);
    let mut stride = Stride::new(Spot { place: middle.moved(-2_000, 0), height_mm: FLOOR_MM }, TAU / 4.0);
    let mut closest = i64::MAX;
    for _ in 0..40 {
        stride.advance(TICK_MS, Steer { ahead: 1.0, ..Steer::default() }, &CHART, &world, &Flat, shapes, &[]);
        closest = closest.min(stride.spot().place.distance2(&middle));
    }
    closest.isqrt()
}

#[test]
fn a_walker_is_stopped_by_a_palm_where_its_leaning_trunk_stands() {
    let (shapes, palm) = one(UPRIGHT_PALM, 7.0);
    let middle = trunk_at(&shapes.shape(palm).unwrap(), 1_000);
    let past = closest_mm(&shapes, middle);
    assert!((230..900).contains(&past), "{past} mm from the trunk");
    let bare = cast(CHART);
    assert!(closest_mm(&bare, middle) < 200);
}

#[test]
fn a_palm_is_chopped_down_with_the_tool_a_player_holds() {
    let (shapes, palm) = one(UPRIGHT_PALM, 7.0);
    let mut world = LivingWorld::new(5);
    let middle = trunk_at(&shapes.shape(palm).unwrap(), 1_000);
    let stands = middle.moved(-1_500, 0);
    let mut landed = 0;
    for tick in 0..BLOWS_MAX * STRIKE_TICKS {
        if world.has_fallen(palm) {
            break;
        }
        let aside = ((tick / STRIKE_TICKS * 7) % 5) as i32 - 2;
        let blow = (tick % STRIKE_TICKS == 0).then(|| look(&world, &shapes, stands, middle.moved(0, aside * 60), 550)).flatten().filter(|seen| seen.contact.is_some_and(|contact| contact.body == palm));
        let act = blow.and_then(|seen| Tool::Chop.act(&seen, false));
        landed += u32::from(act.is_some());
        let events: Vec<WorldEvent> = act.into_iter().map(|act| WorldEvent { tick, actor: 1, seq: tick as u32, act }).collect();
        world.step(&events, &Flat, &shapes);
    }
    assert!(world.has_fallen(palm), "the palm stands after {landed} blows");
    assert!(landed > 3, "the palm fell after {landed} blows");
}

#[test]
fn a_palm_and_a_driftwood_log_are_lit_with_the_torch() {
    for (class, scale, level_mm) in [(UPRIGHT_PALM, 7.0, 1_000), (shore::DRIFTWOOD, 2.4, 230)] {
        let (shapes, body) = one(class, scale);
        let middle = trunk_at(&shapes.shape(body).unwrap(), level_mm);
        let mut world = LivingWorld::new(5);
        let seen = look(&world, &shapes, middle.moved(0, -1_400), middle, 1_550 - level_mm).expect("something in reach");
        assert_eq!(seen.contact.map(|contact| contact.body), Some(body), "class {class}");
        let act = Tool::Light.act(&seen, false).unwrap();
        world.step(&[WorldEvent { tick: 0, actor: 1, seq: 1, act }], &Flat, &shapes);
        assert_eq!(world.fires().map(|(lit, _)| lit).collect::<Vec<_>>(), vec![body], "class {class}");
    }
}

#[test]
fn only_palms_thickets_and_driftwood_have_a_shape() {
    for class in 0..SHORE_BANDS.len() as u32 {
        let (shapes, body) = one(class, 2.0);
        let breakable = class < shore::TUSSOCK || class == shore::DRIFTWOOD;
        assert_eq!(shapes.shape(body).is_some(), breakable, "class {class}");
        assert_eq!(shapes.near(HERE, 1_000).contains(&body), breakable, "class {class}");
        assert_eq!(shapes.length_mm(body).is_some(), breakable, "class {class}");
        let is_hard = class < shore::THICKET || class == shore::DRIFTWOOD;
        assert_eq!(shapes.standing(HERE, 5_000).iter().any(|standing| standing.body == body), is_hard, "class {class}");
        if let Some(shape) = shapes.shape(body) {
            let leaves = shape.triangles.iter().filter(|triangle| triangle.leaf).count();
            assert!(leaves < shape.triangles.len(), "class {class} has no wood");
            assert_eq!(leaves == 0, class == shore::DRIFTWOOD, "class {class}: {leaves} leaves");
        }
    }
}

#[test]
fn shore_keys_differ_from_the_keys_of_trees_and_rocks_in_the_same_chunk() {
    let shapes = cast(CHART);
    let plots = shapes.plots(HERE, 1 - REACH_MAX_MM);
    assert_eq!(plots.len(), 3);
    let keys: HashSet<BodyKey> = plots.iter().map(|plot| plot.body(7)).collect();
    assert_eq!(keys.len(), 3);
    assert!(plots.iter().all(|plot| Plot::of(plot.body(7)) == Some(*plot)));
}

#[test]
fn two_peers_grow_the_same_bodies_on_a_real_coast() {
    let globe = GlobeWorld::default();
    let chart = Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
    let source = globe.veg_stream_plugin().source;
    let (host, guest) = (cast(chart), cast(chart));
    let ring = host.lattice.ring_around_dir((COAST.position - chart.centre).normalize().to_array(), 600.0);
    let mut solid = 0;
    for key in ring {
        let plot = Plot { tag: ROCK_TAG, chunk: key as u64 | SHORE_KEY };
        let grow = || encode_placed(&block_on(place_chunk(&source, plot.kind(), plot.chunk)));
        host.plant(plot, &grow());
        let count = host.stock().plots[&plot].len();
        if count == 0 {
            continue;
        }
        guest.plant(plot, &grow());
        for body in (0..count).map(|index| plot.body(index)) {
            let (own, other) = (host.shape(body), guest.shape(body));
            assert_eq!(own.is_some(), other.is_some());
            let Some((own, other)) = own.zip(other) else { continue };
            assert_eq!((own.material, own.root, &own.triangles), (other.material, other.root, &other.triangles));
            assert!(host.plots(own.root.place, 0).contains(&plot), "{body:?} is not found from where it stands");
            solid += 1;
        }
        if solid > 6 {
            break;
        }
    }
    assert!(solid > 0, "nothing solid grows on this coast");
}

const AIR_SHADER: &str = include_str!("../../../../../assets/shaders/planet/planet_air.wgsl");
const CULL_SHADER: &str = include_str!("../../../../../assets/shaders/planet/cull_vegetation.wgsl");
const SEEDS: i32 = 24;
const LOOKS: i32 = 12;

#[test]
fn a_plant_is_carried_by_the_wind_as_far_as_the_shader_carries_it() {
    assert!(AIR_SHADER.contains(&format!("const AIR_FOOT_PER_METRE: f32 = {FOOT_PER_METRE:?};")));
    assert!(AIR_SHADER.contains("let carried = height * (1.0 - exp(-AIR_FOOT_PER_METRE * height));"));
    assert!(AIR_SHADER.contains("return vec3<f32>(lean.x, -0.5 * dot(lean, lean), lean.y) * carried;"));
    for (name, value) in [("STILL_SWAY", STILL_SWAY), ("STILL_CROSS", STILL_CROSS), ("STILL_RATE", STILL_RATE)] {
        assert!(CULL_SHADER.contains(&format!("const {name}: f32 = {value:?};")), "{name}");
    }
}

#[derive(Clone)]
struct Specimen {
    kind: VegKind,
    bytes: Vec<u8>,
    wood: Vec<[DVec3; 3]>,
    turn: DQuat,
    scale: DVec3,
    phase: f64,
    stiffness: f32,
}

#[derive(Default, Debug)]
struct Tally {
    looks: u32,
    strays: u32,
    missed_by_the_unbent: u32,
}

fn roll(seed: i32, index: i32) -> f64 {
    f64::from(mix3(seed, index, 0x5eed)) / 4_294_967_296.0
}

fn faces_of(positions: &[[f32; 3]], indices: &[u32], is_wood: impl Fn(usize) -> bool) -> Vec<[DVec3; 3]> {
    let point = |corner: u32| DVec3::from_array(positions[corner as usize].map(f64::from));
    indices.chunks_exact(3).enumerate().filter(|(index, _)| is_wood(*index)).map(|(_, corners)| [point(corners[0]), point(corners[1]), point(corners[2])]).collect()
}

fn quat(turn: DQuat) -> [f32; 4] {
    turn.to_array().map(|part| part as f32)
}

fn leaning(seed: i32, most: f64) -> DQuat {
    let heading = roll(seed, 1) * TAU;
    DQuat::from_axis_angle(DVec3::new(heading.cos(), 0.0, heading.sin()), roll(seed, 2) * most) * DQuat::from_rotation_y(roll(seed, 3) * TAU)
}

fn rock_or_shore(kind: u32, seed: i32) -> Specimen {
    let shore = kind.checked_sub(FIRST_CLASS);
    let [least, most] = shore.map_or([0.5, 1.6], |class| shore_sizes_m(class).unwrap());
    let scale = least + (most - least) * roll(seed, 0);
    let squash = if shore.is_some() { 1.0 } else { 0.7 + 0.5 * roll(seed, 4) };
    let turn = leaning(seed, if shore.is_some() { 0.08 } else { 1.0 });
    let variant = roll(seed, 5);
    let wood = match shore {
        Some(class) => {
            let mesh = build_shore_mesh(class, false);
            faces_of(&mesh.positions, &mesh.indices, |triangle| SHORE_WOOD.contains(&mesh.triangle_kinds[triangle]))
        }
        None => {
            let mesh = &build_rock_meshes()[kind as usize];
            faces_of(&mesh.positions, &mesh.indices, |_| true)
        }
    };
    let record = RockRecord { local_position: [0.0; 3], scale: scale as f32, rotation: quat(turn), squash: squash as f32, variant: variant as f32, kind };
    let mut bytes = Vec::new();
    record.write(&mut bytes);
    let stiffness = shore.map_or(0.0, |class| SHORE_BANDS[class as usize].stiffness);
    Specimen { kind: VegKind::Rock, bytes, wood, turn, scale: DVec3::new(scale, scale * squash, scale), phase: variant * TAU, stiffness }
}

fn planted_alone(shapes: &PlanetShapes, at: Place, specimen: &Specimen, is_shore: bool) -> BodyKey {
    for plot in shapes.plots(at, 100_000) {
        shapes.stock().plots.insert(plot, Vec::new());
    }
    let tag = if specimen.kind == VegKind::Tree { TREE_TAG } else { ROCK_TAG };
    let plot = shapes.plots(at, 1 - REACH_MAX_MM).into_iter().find(|plot| plot.tag == tag && (plot.chunk & SHORE_KEY != 0) == is_shore).unwrap();
    shapes.plant(plot, &placed_one(at, FLOOR_MM, specimen.kind, &specimen.bytes));
    plot.body(0)
}

fn drawn_by_the_shader(specimen: &Specimen, at: Place, breeze: &Breeze) -> [Vec<[DVec3; 3]>; 2] {
    let base = CHART.world(Fine::of(Spot { place: at, height_mm: FLOOR_MM }));
    let chunk_turn = DQuat::from_rotation_arc(DVec3::Y, base.normalize());
    let blown = if specimen.stiffness > 0.0 {
        sway::bend(breeze.now.clock, breeze.now.fraction, breeze.now.front, at, specimen.phase as f32, specimen.stiffness)
    } else {
        [0.0; 2]
    };
    let lean = chunk_turn.inverse() * DVec3::from_array(wind::in_world(at, blown));
    [1.0, 0.0].map(|share| {
        let place = |point: DVec3| {
            let own = point * specimen.scale;
            let height = own.y.max(0.0);
            let carried = height * (1.0 - (-1.2 * height).exp()) * share;
            base + chunk_turn * (specimen.turn * own) + chunk_turn * (DVec3::new(lean.x, -0.5 * (lean.x * lean.x + lean.z * lean.z), lean.z) * carried)
        };
        specimen.wood.iter().map(|corners| corners.map(place)).collect()
    })
}

fn first_met(faces: &[[DVec3; 3]], eye: DVec3, gaze: DVec3) -> Option<f64> {
    let met = |[a, b, c]: &[DVec3; 3]| {
        let (ab, ac, from) = (*b - *a, *c - *a, eye - *a);
        let across = gaze.cross(ac);
        let determinant = ab.dot(across);
        let (u, q) = (from.dot(across) / determinant, from.cross(ab));
        let (v, metres) = (gaze.dot(q) / determinant, ac.dot(q) / determinant);
        (determinant.abs() > 1e-12 && u >= 0.0 && v >= 0.0 && u + v <= 1.0 && metres > 0.0).then_some(metres)
    };
    faces.iter().filter_map(met).min_by(f64::total_cmp)
}

fn look_all_over(shapes: &PlanetShapes, specimen: &Specimen, is_shore: bool, seed: i32, tally: &mut Tally) -> Option<Aim> {
    let at = [HERE, Place { face: 1, u: 9_000_000, v: 88_000_000 }, Place { face: 3, u: 91_000_000, v: 30_000_000 }][seed.rem_euclid(3) as usize];
    let body = planted_alone(shapes, at, specimen, is_shore);
    let clock = WorldClock { seed: 1337, tick: (roll(seed, 6) * 200_000.0) as u64 };
    let now = WorldClockNow { clock, fraction: roll(seed, 7), front: Front::steady((seed.rem_euclid(FRONTS.len() as i32)) as u8) };
    let breeze = Breeze { now, is_still: false };
    let [bent, unbent] = drawn_by_the_shader(specimen, at, &breeze);
    let height = |point: DVec3| CHART.locate_on(at.face, point).height - f64::from(FLOOR_MM);
    let facing: Vec<&[DVec3; 3]> = bent.iter().filter(|corners| corners.iter().all(|corner| (120.0..2_700.0).contains(&height(*corner)))).collect();
    if facing.is_empty() {
        return None;
    }
    let world = LivingWorld::new(5);
    let mut last = None;
    for step in 0..LOOKS {
        let own = |index: i32| roll(seed * 1_000 + step, 20 + index);
        let [a, b, c] = *facing[(own(0) * facing.len() as f64) as usize];
        let shares = [own(1) + 0.1, own(2) + 0.1, own(3) + 0.1];
        let target = (a * shares[0] + b * shares[1] + c * shares[2]) / shares.iter().sum::<f64>();
        let (heading, away) = (own(4) * TAU, 900.0 + 1_600.0 * own(5));
        let eye = Fine { height: f64::from(FLOOR_MM + 1_550), ..CHART.locate_on(at.face, target).moved(heading.cos() * away, heading.sin() * away) };
        let from = CHART.world(eye);
        let gaze = (target - from).normalize();
        let Some(metres) = first_met(&bent, from, gaze).filter(|metres| *metres < REACH_M - 0.05) else { continue };
        let seen = aim(&CHART, &world, &Flat, shapes, &breeze, eye, gaze, REACH_M);
        let struck = seen.filter(|seen| seen.contact.is_some_and(|contact| contact.body == body));
        let struck = struck.unwrap_or_else(|| panic!("seed {seed} look {step}: the wood under the crosshair {metres} m away is not aimed at, but {seen:?}"));
        assert!(matches!(Tool::Chop.act(&struck, false), Some(Act::Strike { body: hit, .. }) if hit == body), "seed {seed} look {step}");
        assert!(matches!(Tool::Light.act(&struck, false), Some(Act::Ignite { .. })) && matches!(Tool::Douse.act(&struck, false), Some(Act::Douse { .. })), "seed {seed} look {step}");
        tally.looks += 1;
        tally.strays += u32::from((struck.metres - metres).abs() > 0.01);
        tally.missed_by_the_unbent += u32::from(first_met(&unbent, from, gaze).is_none_or(|unbent| unbent > REACH_M));
        last = Some(struck);
    }
    last
}

#[test]
fn the_wood_under_the_crosshair_is_aimed_at_in_every_wind_from_every_side() {
    let mut swaying = Tally::default();
    let (mut tried, mut worked) = (0, 0);
    let shore = [shore::PALM, shore::PALM + 1, shore::PALM + 2, shore::THICKET, shore::THICKET + 1, shore::THICKET + 2, shore::DRIFTWOOD].map(|class| FIRST_CLASS + class);
    let shapes = cast(CHART);
    for kind in (0..build_rock_meshes().len() as u32).chain(shore) {
        let mut tally = Tally::default();
        for index in 0..SEEDS {
            let seed = kind as i32 * 97 + index;
            let specimen = rock_or_shore(kind, seed);
            shapes.stock().baked.clear();
            let Some(struck) = look_all_over(&shapes, &specimen, kind >= FIRST_CLASS, seed, &mut tally) else { continue };
            let class = kind.checked_sub(FIRST_CLASS);
            if class.is_some_and(|class| class < shore::THICKET || class == shore::DRIFTWOOD) {
                let body = struck.contact.unwrap().body;
                let acted = |tool: Tool| {
                    let mut world = LivingWorld::new(5);
                    world.step(&[WorldEvent { tick: 0, actor: 1, seq: 1, act: tool.act(&struck, false).unwrap() }], &Flat, &shapes);
                    world
                };
                tried += 2;
                worked += u32::from(acted(Tool::Chop).is_broken(body)) + u32::from(acted(Tool::Light).fires().any(|(lit, _)| lit == body));
            }
        }
        assert!(tally.looks > 60 && tally.strays * 50 <= tally.looks, "kind {kind}: {tally:?}");
        if kind >= FIRST_CLASS && kind != FIRST_CLASS + shore::DRIFTWOOD {
            swaying.looks += tally.looks;
            swaying.missed_by_the_unbent += tally.missed_by_the_unbent;
        }
    }
    assert!(swaying.missed_by_the_unbent * 50 > swaying.looks, "no wind moved a trunk off its unbent shape: {swaying:?}");
    assert!(tried > 100 && worked * 20 >= tried * 19, "{worked} of {tried} blows and torches did something");
}

#[test]
fn the_bark_of_the_nearest_tree_mesh_is_aimed_at_for_every_species() {
    let species = load_species(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/planet/vegetation")).unwrap();
    let mould = |tier: usize| -> Vec<Mould> {
        let bark = species.iter().map(|one| {
            let mut mould = Mould::default();
            mould.add(&one.tiers[tier].branch.positions, &one.tiers[tier].branch.indices, |_| false, |_| true);
            mould
        });
        bark.collect()
    };
    let shapes = cast(CHART);
    shapes.cast(mould(BARK_TIER), moulds());
    shapes.draw_with(mould(DRAWN_TIER));
    for (class, one) in species.iter().enumerate() {
        let mut tally = Tally::default();
        for index in 0..SEEDS / 2 {
            let seed = class as i32 * 131 + index + 5_000;
            let (scale, tilt, yaw, phase) = (0.8 + 0.4 * roll(seed, 0), leaning(seed, 0.1), roll(seed, 8) * TAU, roll(seed, 9) * TAU);
            let record = TreeRecord { local_position: [0.0; 3], scale: scale as f32, tilt: quat(tilt), yaw: yaw as f32, wind_phase: phase as f32, tint_rgb8: 0, trunk_id: 0, species: class as u8, shape: 0 };
            let mut bytes = Vec::new();
            record.write(&mut bytes);
            let bark = &one.tiers[DRAWN_TIER].branch;
            let wood = faces_of(&bark.positions, &bark.indices, |_| true);
            let specimen = Specimen { kind: VegKind::Tree, bytes, wood, turn: tilt * DQuat::from_rotation_y(yaw), scale: DVec3::splat(scale), phase, stiffness: tree_stiffness(class as u32) };
            shapes.stock().baked.clear();
            look_all_over(&shapes, &specimen, false, seed, &mut tally);
        }
        assert!(tally.looks > 30 && tally.strays * 20 <= tally.looks, "{}: {tally:?}", one.name);
    }
}
