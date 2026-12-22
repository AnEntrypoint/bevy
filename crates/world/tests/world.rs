use std::collections::BTreeMap;

use jayzee_world::event::{Act, WorldEvent};
use jayzee_world::material::{HARDWOOD, PINE};
use jayzee_world::place::{BodyKey, Ground, Place, Shape, Shapes, Spot, Triangle};
use jayzee_world::state::{Happening, LivingWorld, Part, Refusal};
use jayzee_world::weather::{self, Front};
use jayzee_world::walk::edge;
use jayzee_world::wind;

const HERE: Place = Place { face: 1, u: 5_008_000, v: 5_008_000 };
const DRY_MM: i32 = 9_000;

struct Flat(i32);

impl Ground for Flat {
    fn height_mm(&self, _: Place) -> i32 {
        self.0
    }
}

#[derive(Default)]
struct Grove(BTreeMap<BodyKey, Shape>);

impl Shapes for Grove {
    fn shape(&self, body: BodyKey) -> Option<Shape> {
        self.0.get(&body).cloned()
    }

    fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
        let reach = i64::from(radius_mm) + 200;
        self.0.iter().rev().filter(|(_, shape)| shape.root.place.distance2(&at) <= reach * reach).map(|(body, _)| *body).collect()
    }
}

impl Grove {
    fn with(mut self, body: u64, material: u8, place: Place, height_mm: i32) -> Grove {
        self.0.insert(BodyKey(body), Shape { material, root: Spot { place, height_mm }, yaw_q16: 0, triangles: trunk().into() });
        self
    }
}

fn trunk() -> Vec<Triangle> {
    tube(6_000, 20)
}

fn tube(height: i32, rows: i32) -> Vec<Triangle> {
    let (radius, around) = (150.0, 24);
    let at = |i: i32, y: i32| {
        let angle = f64::from(i % around) / f64::from(around) * std::f64::consts::TAU;
        [(radius * libm::cos(angle)).round() as i32, y, (radius * libm::sin(angle)).round() as i32]
    };
    let mut out = Vec::new();
    for j in 0..rows {
        let (low, high) = (j * height / rows, (j + 1) * height / rows);
        for i in 0..around {
            out.push(Triangle { corners: [at(i, low), at(i + 1, low), at(i + 1, high)], leaf: false });
            out.push(Triangle { corners: [at(i, low), at(i + 1, high), at(i, high)], leaf: false });
        }
    }
    out
}

fn torch(place: Place, ground_mm: i32, power: u8) -> Act {
    Act::Ignite { at: Spot { place, height_mm: ground_mm + 600 }, radius_mm: 550, power }
}

fn chop(body: u64, blow: i16) -> Act {
    let point = [((blow * 7) % 5 - 2) * 8, 1000 + ((blow * 3) % 5 - 2) * 8, -150];
    Act::Strike { body: BodyKey(body), point, direction: [0, 0, 127], energy: 60 }
}

fn dig(at: Place, radius_mm: u16, depth_mm: i16) -> Act {
    Act::Dig { at, radius_mm, depth_mm }
}

fn grove() -> Grove {
    Grove::default().with(11, PINE, HERE, DRY_MM).with(12, PINE, HERE.moved(1_300, 200), DRY_MM).with(13, HARDWOOD, HERE.moved(-9_000, 0), DRY_MM)
}

fn log() -> Vec<WorldEvent> {
    let corner = Place { u: 5_024_000, v: 5_024_000, ..HERE };
    let mut acts = vec![
        (2, 1, torch(HERE, DRY_MM, 255)),
        (3, 2, dig(corner, 700, 900)),
        (3, 1, dig(corner.moved(400, 100), 500, -400)),
        (3, 3, dig(corner.moved(-300, 0), 600, 1300)),
        (30, 2, Act::Douse { at: Spot { place: HERE, height_mm: DRY_MM + 3_000 }, radius_mm: 500 }),
        (38, 2, dig(corner, 900, 1300)),
        (90, 1, Act::Front { kind: 3 }),
        (120, 3, dig(corner.moved(100, 900), 600, 700)),
    ];
    acts.extend((0..24).map(|n| (4 + n * 5, 4 + (n % 2) as u16, chop(13, n as i16))));
    acts.push((9, 1, chop(13, 90)));
    acts.into_iter().enumerate().map(|(seq, (tick, actor, act))| WorldEvent { tick, actor, seq: seq as u32, act }).collect()
}

fn due(log: &[WorldEvent], tick: u64) -> Vec<WorldEvent> {
    log.iter().filter(|event| event.tick == tick).copied().collect()
}

fn play(world: &mut LivingWorld, log: &[WorldEvent], until: u64) -> Vec<(u64, Happening)> {
    let grove = grove();
    let mut happened = Vec::new();
    while world.clock.tick < until {
        let tick = world.clock.tick;
        happened.extend(world.step(&due(log, tick), &Flat(DRY_MM), &grove).into_iter().map(|h| (tick, h)));
    }
    happened
}

fn differing(one: &LivingWorld, two: &LivingWorld) -> Vec<Part> {
    let (one, two): (BTreeMap<Part, u64>, BTreeMap<Part, u64>) = (one.chunk_hashes().into_iter().collect(), two.chunk_hashes().into_iter().collect());
    let mut parts: Vec<Part> = one.keys().chain(two.keys()).filter(|part| one.get(*part) != two.get(*part)).copied().collect();
    parts.sort_unstable();
    parts.dedup();
    parts
}

#[test]
fn one_log_gives_one_hash_whatever_the_arrival_order_and_repeats() {
    let (log, grove, ground) = (log(), grove(), Flat(DRY_MM));
    let (mut calm, mut shaken) = (LivingWorld::new(5), LivingWorld::new(5));
    for tick in 0..260 {
        let events = due(&log, tick);
        let mut arrived: Vec<WorldEvent> = events.iter().rev().chain(&events).copied().collect();
        arrived.rotate_left(events.len() / 2);
        let first = calm.step(&events, &ground, &grove);
        assert_eq!(first, shaken.step(&arrived, &ground, &grove), "tick {tick}");
        assert_eq!(calm.hash(), shaken.hash(), "tick {tick}: {:?}", differing(&calm, &shaken));
    }
    assert!(calm.is_broken(BodyKey(13)) && calm.is_burnt(BodyKey(11)) && calm.sand.chunks().count() == 4);
    assert_ne!(calm.hash(), LivingWorld::new(5).hash());
}

#[test]
fn the_order_numbers_decide_when_two_strikes_share_a_tick() {
    let (grove, ground) = (grove(), Flat(DRY_MM));
    let run = |first: i16, second: i16| {
        let mut world = LivingWorld::new(5);
        let event = |seq, blow| WorldEvent { tick: 0, actor: 1, seq, act: chop(13, blow) };
        world.step(&[event(1, first), event(2, second)], &ground, &grove);
        world.hash()
    };
    assert_ne!(run(0, 1), run(1, 0));
}

#[test]
fn a_snapshot_and_the_later_events_equal_the_full_log() {
    let log = log();
    let mut whole = LivingWorld::new(5);
    play(&mut whole, &log, 40);
    assert!(!whole.sand.at_rest() && whole.fires().any(|(_, burn)| burn.burning() > 0) && whole.is_broken(BodyKey(13)));
    let bytes = whole.snapshot();
    let mut joined = LivingWorld::restore(&bytes).expect("the snapshot reads back");
    assert_eq!(joined.snapshot(), bytes);
    assert_eq!(joined.chunk_hashes(), whole.chunk_hashes());
    while whole.clock.tick < 400 {
        let next = whole.clock.tick + 1;
        play(&mut whole, &log, next);
        play(&mut joined, &log, next);
        assert_eq!(whole.hash(), joined.hash(), "tick {next}: {:?}", differing(&whole, &joined));
    }
    for length in (0..bytes.len()).step_by(37) {
        assert!(LivingWorld::restore(&bytes[..length]).is_none(), "{length} of {} bytes", bytes.len());
    }
}

#[test]
fn a_corrupted_part_is_found_by_its_hash_and_repaired_alone() {
    let log = log();
    let (mut host, mut guest) = (LivingWorld::new(5), LivingWorld::new(5));
    play(&mut host, &log, 50);
    let earlier = host.encode_part(Part::Body(BodyKey(11)));
    play(&mut host, &log, 60);
    play(&mut guest, &log, 60);
    assert_eq!(host.hash(), guest.hash());

    guest.sand.dig(&Flat(DRY_MM), Place { u: 5_072_000, ..HERE }, 500, 300);
    guest.rehash();
    let wrong = differing(&host, &guest);
    assert_eq!(wrong, [Part::Sand(Place { u: 5_072_000, ..HERE }.chunk())]);
    assert_ne!(host.hash(), guest.hash());
    assert!(host.encode_part(wrong[0]).is_empty());
    assert!(guest.adopt_part(wrong[0], &host.encode_part(wrong[0])));
    assert_eq!(host.hash(), guest.hash());

    assert!(guest.adopt_part(Part::Body(BodyKey(11)), &earlier));
    assert_eq!(differing(&host, &guest), [Part::Body(BodyKey(11))]);
    let right = host.encode_part(Part::Body(BodyKey(11)));
    let before = guest.hash();
    assert!(!guest.adopt_part(Part::Body(BodyKey(11)), &right[..right.len() - 1]));
    assert!(!guest.adopt_part(Part::Body(BodyKey(12)), &host.encode_part(Part::Body(BodyKey(13)))));
    assert_eq!(guest.hash(), before);
    assert!(guest.adopt_part(Part::Body(BodyKey(11)), &right));
    assert_eq!(host.hash(), guest.hash());

    play(&mut host, &log, 200);
    play(&mut guest, &log, 200);
    assert_eq!(host.hash(), guest.hash(), "{:?}", differing(&host, &guest));
}

#[test]
fn the_changed_parts_are_told_once_and_still_parts_keep_their_hash() {
    let mut world = LivingWorld::new(5);
    let hole = WorldEvent { tick: 0, actor: 1, seq: 1, act: dig(HERE, 500, 600) };
    world.step(&[hole], &Flat(DRY_MM), &grove());
    assert_eq!(world.changed(), [Part::Sand(HERE.chunk())]);
    play(&mut world, &[], 400);
    assert!(world.sand.at_rest());
    world.changed();
    let held = world.chunk_hashes();
    play(&mut world, &[], 420);
    assert!(world.changed().is_empty());
    assert_eq!(world.chunk_hashes()[1..], held[1..]);
    let kept = world.chunk_hashes();
    world.rehash();
    assert_eq!(world.chunk_hashes(), kept);
}

#[test]
fn fire_reaches_the_neighbour_downwind_first() {
    let mut world = LivingWorld::new(9);
    let blows = wind::at(world.clock, world.front, HERE);
    let away = [blows.x, blows.z].map(|part| part * 1_500 / 1024);
    let grove = Grove::default()
        .with(1, PINE, HERE.moved(-away[0], -away[1]), DRY_MM)
        .with(2, PINE, HERE, DRY_MM)
        .with(3, PINE, HERE.moved(away[0], away[1]), DRY_MM);
    let act = Act::Ignite { at: Spot { place: HERE, height_mm: DRY_MM + 600 }, radius_mm: 400, power: 255 };
    let mut lit: BTreeMap<u64, u64> = BTreeMap::new();
    for tick in 0..1200 {
        let events = if tick == 0 { vec![WorldEvent { tick, actor: 1, seq: 1, act }] } else { Vec::new() };
        for happening in world.step(&events, &Flat(DRY_MM), &grove) {
            if let Happening::Lit { body } = happening {
                lit.entry(body.0).or_insert(tick);
            }
        }
    }
    let downwind = *lit.get(&3).unwrap_or_else(|| panic!("the fire never spread: {lit:?}"));
    assert!(lit[&2] < downwind);
    assert!(lit.get(&1).is_none_or(|upwind| *upwind > downwind), "{lit:?}");
}

struct Tall(Grove);

impl Tall {
    fn among(others: &[(u64, Place)]) -> Tall {
        let mut grove = others.iter().fold(Grove::default(), |grove, (body, place)| grove.with(*body, PINE, *place, DRY_MM));
        let root = Spot { place: HERE, height_mm: DRY_MM };
        grove.0.insert(BodyKey(1), Shape { material: PINE, root, yaw_q16: 0, triangles: tube(16_000, 40).into() });
        Tall(grove)
    }

    fn felled(&self) -> LivingWorld {
        let mut world = LivingWorld::new(9);
        while !world.has_fallen(BodyKey(1)) {
            let tick = world.clock.tick;
            assert!(tick < 480, "the pine never fell");
            let blow = WorldEvent { tick, actor: 1, seq: tick as u32, act: chop(1, (tick / 8) as i16) };
            world.step(if tick % 8 == 0 { std::slice::from_ref(&blow) } else { &[] }, &Flat(DRY_MM), self);
        }
        for _ in 0..400 {
            world.step(&[], &Flat(DRY_MM), self);
        }
        world
    }
}

impl Shapes for Tall {
    fn shape(&self, body: BodyKey) -> Option<Shape> {
        self.0.shape(body)
    }

    fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
        let reach = i64::from(radius_mm) + 18_000;
        let mut found = self.0.near(at, radius_mm);
        if HERE.distance2(&at) <= reach * reach && !found.contains(&BodyKey(1)) {
            found.push(BodyKey(1));
        }
        found
    }
}

#[test]
fn a_pine_lit_at_the_far_end_of_its_fall_lights_what_stands_there_and_not_at_its_root() {
    let alone = Tall::among(&[]);
    let world = alone.felled();
    let (shape, broken) = (alone.shape(BodyKey(1)).unwrap(), world.broken(BodyKey(1)).unwrap());
    let end = [0, 15_500, 0];
    let tip = broken.pieces()[broken.piece_at(end)].pose_at(world.clock.tick).spot(&shape, end);
    assert!(tip.place.distance2(&HERE) > 12_000 * 12_000, "the tip lies at {tip:?}");
    let blows = wind::at(world.clock, world.front, tip.place);
    let there = tip.place.moved(blows.x * 1_000 / 1024, blows.z * 1_000 / 1024);
    let behind = HERE.moved((HERE.u - tip.place.u) / 16, (HERE.v - tip.place.v) / 16);

    let grove = Tall::among(&[(2, there), (3, behind)]);
    let mut host = grove.felled();
    let mut guest = LivingWorld::restore(&host.snapshot()).expect("the snapshot reads back");
    let start = host.clock.tick;
    let torch = WorldEvent { tick: start, actor: 1, seq: 9_000, act: Act::Ignite { at: tip, radius_mm: 500, power: 255 } };
    host.step(&[torch], &Flat(DRY_MM), &grove);
    guest.step(&[torch], &Flat(DRY_MM), &grove);
    assert!(host.is_burnt(BodyKey(1)) && !host.is_burnt(BodyKey(2)));
    let mut lit = false;
    while !lit && host.clock.tick < start + 1_600 {
        let happened = host.step(&[], &Flat(DRY_MM), &grove);
        assert_eq!(happened, guest.step(&[], &Flat(DRY_MM), &grove));
        assert_eq!(host.hash(), guest.hash(), "{:?}", differing(&host, &guest));
        lit = happened.contains(&Happening::Lit { body: BodyKey(2) });
    }
    assert!(lit, "the neighbour at the far end never caught fire");
    assert!(!host.is_burnt(BodyKey(3)), "the fire started again at the root");
}

#[test]
fn a_torch_and_water_reach_the_trees_across_a_face_edge_and_a_corner() {
    let middle = Place { face: 1, u: 40_000_000, v: 200 };
    let corner = Place { face: 1, u: 200, v: 200 };
    for (at, sides) in [(middle, vec![[0, -400]]), (corner, vec![[0, -400], [-400, 0]])] {
        let across: Vec<Place> = sides.iter().map(|[u, v]| edge::neighbours(at.moved(*u, *v), 0)[0]).collect();
        let mut faces: Vec<u8> = across.iter().map(|place| place.face).chain([at.face]).collect();
        faces.sort_unstable();
        faces.dedup();
        assert_eq!(faces.len(), sides.len() + 1, "{across:?}");
        let home = Grove::default().with(0, PINE, at.moved(300, 300), DRY_MM);
        let grove = across.iter().zip(1..).fold(home, |grove, (place, body)| grove.with(body, PINE, *place, DRY_MM));
        let spot = Spot { place: at, height_mm: DRY_MM + 600 };
        let event = |tick, act| WorldEvent { tick, actor: 1, seq: tick as u32, act };
        let burning = |world: &LivingWorld| (0..=across.len() as u64).map(|body| world.burn_of(BodyKey(body)).map_or(0, |burn| burn.burning())).collect::<Vec<u32>>();

        let mut host = LivingWorld::new(5);
        host.step(&[event(0, Act::Ignite { at: spot, radius_mm: 1_200, power: 255 })], &Flat(DRY_MM), &grove);
        let mut guest = LivingWorld::restore(&host.snapshot()).expect("the snapshot reads back");
        let mut lit = Vec::new();
        for tick in 1..=12 {
            let events = if tick == 12 { vec![event(tick, Act::Douse { at: spot, radius_mm: 1_600 })] } else { Vec::new() };
            lit = if tick == 12 { burning(&host) } else { lit };
            assert_eq!(host.step(&events, &Flat(DRY_MM), &grove), guest.step(&events, &Flat(DRY_MM), &grove));
            assert_eq!(host.hash(), guest.hash(), "tick {tick}: {:?}", differing(&host, &guest));
        }
        assert!(lit.iter().all(|cells| *cells > 0), "{at:?}: {lit:?}");
        let left = burning(&host);
        assert!(left.iter().zip(&lit).all(|(left, lit)| left * 4 < *lit), "{at:?}: {lit:?} then {left:?}");
    }
}

fn burning_after(front: u8, start: u64, ground_mm: i32, ticks: u64) -> u32 {
    let mut world = LivingWorld::new(4);
    world.clock.tick = start;
    world.front = Front::steady(front);
    let grove = Grove::default().with(1, PINE, HERE, ground_mm);
    for tick in start..start + ticks {
        let events = if tick == start { vec![WorldEvent { tick, actor: 1, seq: 1, act: torch(HERE, ground_mm, 255) }] } else { Vec::new() };
        world.step(&events, &Flat(ground_mm), &grove);
    }
    world.burn_of(BodyKey(1)).map_or(0, |burn| burn.burning())
}

#[test]
fn a_storm_puts_a_fire_out_that_burns_on_in_fair_weather() {
    let pours = |tick: u64| (0..=20).all(|n| weather::at(jayzee_world::clock::WorldClock { seed: 4, tick: tick + n * 16 }, Front::steady(3), HERE).rain > 0.6);
    let start = (0..4000).map(|n| n * 160).find(|tick| pours(*tick)).expect("a storm that pours for twenty seconds");
    assert!(burning_after(0, start, DRY_MM, 320) > 0);
    assert_eq!(burning_after(3, start, DRY_MM, 320), 0);
}

#[test]
fn the_sea_drowns_a_fire() {
    assert!(burning_after(0, 0, DRY_MM, 40) > 0);
    assert_eq!(burning_after(0, 0, -9_000, 40), 0);
}

#[test]
fn a_body_that_only_warmed_leaves_nothing_behind() {
    let mut world = LivingWorld::new(5);
    let event = WorldEvent { tick: 0, actor: 1, seq: 1, act: torch(HERE, DRY_MM, 20) };
    world.step(&[event], &Flat(DRY_MM), &grove());
    assert!(world.is_burnt(BodyKey(11)));
    play(&mut world, &[], 200);
    assert!(!world.has_bodies());
    assert_eq!(world.chunk_hashes().len(), 1);
    let mut untouched = LivingWorld::new(5);
    untouched.clock.tick = 200;
    assert_eq!((world.hash(), world.snapshot()), (untouched.hash(), untouched.snapshot()));
}

#[test]
fn a_felled_tree_splits_once_and_then_strikes_the_ground() {
    let mut world = LivingWorld::new(5);
    let log: Vec<WorldEvent> = (0..30).map(|n| WorldEvent { tick: n * 8, actor: 1, seq: n as u32, act: chop(13, n as i16) }).collect();
    let happened = play(&mut world, &log, 240);
    let split = happened.iter().find(|(_, h)| matches!(h, Happening::Split { .. })).expect("the tree breaks").0;
    let chips = happened.iter().filter(|(tick, h)| *tick < split && matches!(h, Happening::Chipped { .. })).count();
    assert!(chips >= 2, "{chips} blows before it broke");
    let mut fresh = LivingWorld::new(5);
    let blows: Vec<WorldEvent> = log.into_iter().filter(|event| event.tick <= split).collect();
    let falls: Vec<u64> = play(&mut fresh, &blows, split + 400).into_iter().filter(|(_, h)| matches!(h, Happening::Fell { .. })).map(|(tick, _)| tick).collect();
    assert_eq!(falls.len(), 1, "{falls:?}");
    assert!((split + 8..split + 200).contains(&falls[0]), "split at {split}, fell at {}", falls[0]);
}

#[test]
fn absurd_and_misdated_events_change_nothing() {
    let (mut sent, mut quiet) = (LivingWorld::new(5), LivingWorld::new(5));
    let event = |tick, act| WorldEvent { tick, actor: 1, seq: 1, act };
    let bad = [
        event(0, dig(HERE, u16::MAX, 600)),
        event(0, dig(Place { face: 9, ..HERE }, 500, 600)),
        event(0, dig(Place { u: i32::MAX, ..HERE }, 500, 600)),
        event(0, Act::Strike { body: BodyKey(13), point: [0, 1000, -150], direction: [0; 3], energy: 60 }),
        event(0, Act::Strike { body: BodyKey(999), point: [0, 1000, -150], direction: [0, 0, 127], energy: 60 }),
        event(0, Act::Front { kind: 200 }),
        event(1, dig(HERE, 500, 600)),
    ];
    for one in bad {
        let (mut alone, grove) = (LivingWorld::new(5), grove());
        let mut untouched = LivingWorld::new(5);
        untouched.step(&[], &Flat(DRY_MM), &grove);
        let answer = match one.act {
            Act::Strike { body: BodyKey(999), .. } => vec![Happening::Refused { actor: 1, seq: 1, why: Refusal::Unknown }],
            _ => Vec::new(),
        };
        assert_eq!(alone.step(&[one], &Flat(DRY_MM), &grove), answer, "{one:?}");
        assert_eq!((alone.hash(), alone.snapshot()), (untouched.hash(), untouched.snapshot()), "{one:?}");
        assert_eq!(alone.chunk_hashes().len(), 1, "{one:?}");
        assert_eq!(alone.front, Front::default());
    }
    sent.step(&bad, &Flat(DRY_MM), &grove());
    quiet.step(&[], &Flat(DRY_MM), &grove());
    assert_eq!(sent.hash(), quiet.hash());
}
