use super::*;
use crate::lossy::{LossyLink, MEASURED, PROFILES, Profile, ReliableLink};
use crate::sand::Sand;

const HERE: Place = Place { face: 4, u: 30_000_000, v: 52_000_000 };

struct Sea;

impl Ground for Sea {
    fn height_mm(&self, _: Place) -> i32 {
        -20_000
    }
}

struct Beach;

impl Ground for Beach {
    fn height_mm(&self, at: Place) -> i32 {
        1_000 + (at.u - HERE.u) / 20
    }
}

fn scene<'a>(world: &'a LivingWorld, ground: &'a dyn Ground, ticks: f64) -> Scene<'a> {
    Scene { world, ground, front: world.front, ticks }
}

fn close(a: Vec3, b: Vec3, within: f64) -> bool {
    length(sub(a, b)) < within
}

fn afloat(tick: u64, velocity_mm_s: [i32; 3]) -> State {
    State { tick, velocity_mm_s, ..moored(Kind::Barrel, HERE, 9_000) }
}

#[test]
fn a_level_is_a_right_handed_frame_whose_metres_are_the_charts() {
    for face in 0..6 {
        for (u, v) in [(3_000_000, 90_000_000), (50_000_000, 50_000_000), (97_000_000, 12_000_000)] {
            let place = Place { face, u, v };
            let level = Level::at(place);
            assert!(close(cross(level.x, level.up), level.z, 1e-12) && dot(level.x, level.up).abs() < 1e-12);
            for away in [[4.0, 0.0], [0.0, 4.0], [-2.5, 3.5]] {
                let [du, dv] = level.chart(away).map(|m| m * 1000.0);
                let moved = point(face, [f64::from(u) + du, f64::from(v) + dv], 0.0);
                assert!(close(moved, add(point(face, [f64::from(u), f64::from(v)], 0.0), level.world([away[0], 0.0, away[1]])), 2e-3), "{place:?} {away:?}");
                let there = level.metres(level.chart(away));
                assert!((there[0] - away[0]).abs() + (there[1] - away[1]).abs() < 1e-9);
                let joined = level.joined(level.parts(away));
                assert!((joined[0] - away[0]).abs() + (joined[1] - away[1]).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn a_spot_and_a_turn_survive_the_trip_to_the_world_and_back() {
    for n in 0..400 {
        let dice = |k: i32| mix3(n, k, 5);
        let place = Place { face: (n % 6) as u8, u: (dice(1) % 99_000_000) as i32 + 400_000, v: (dice(2) % 99_000_000) as i32 + 400_000 };
        let spot = Spot { place, height_mm: (dice(3) % 9_000) as i32 - 4_000 };
        assert_eq!(spot_of(point_of(spot)), spot);
        let vector = [4, 5, 6].map(|k| f64::from(dice(k) % 6_000) / 1000.0 - 3.0);
        let turned = turn::of_vector(vector);
        assert!(turn::angle(turned, turn::unpack(turn::pack(turned))) < 0.005, "{vector:?}");
    }
}

#[test]
fn a_record_round_trips_and_a_cut_or_absurd_packet_is_refused_whole() {
    let home = HERE.chunk();
    let id = Id::new(home, 7).unwrap();
    assert_eq!(id.home(), Some(home));
    let near = State { tick: 990, mode: Mode::Ashore, velocity_mm_s: [1_200, -404, 8], spin_mrad_s: [-1_600, 8, 0], ..afloat(0, [0; 3]) };
    let away = State { spot: Spot { place: Place { face: 2, u: 77, v: 99_000_000 }, height_mm: -350 }, ..near };
    let mut bytes = begin(6, 1_000, 3);
    encode(id, Kind::Log, &near, 1_000, &mut bytes);
    encode(id, Kind::Buoy, &away, 1_000, &mut bytes);
    let mut input = &bytes[HEADER_BYTES..];
    assert_eq!(decode(&mut input, 1_000), Some((id, Kind::Log, near)));
    assert_eq!(decode(&mut input, 1_000), Some((id, Kind::Buoy, away)));
    assert!(input.is_empty());
    for cut in HEADER_BYTES + 1..bytes.len() {
        let mut receiver = Receiver::default();
        let whole_records = { let mut one = begin(6, 1_000, 3); encode(id, Kind::Log, &near, 1_000, &mut one); one.len() };
        assert_eq!(receiver.accept(&bytes[..cut]), cut == whole_records, "{cut}");
    }
    assert!(!Receiver::default().accept(&[1, 2, 3]));
}

#[test]
fn a_record_never_outgrows_its_reserve() {
    let id = Id::new(HERE.chunk(), 15).unwrap();
    let far = Spot { place: Place { face: 5, u: 99_900_000, v: 99_900_000 }, height_mm: -9_000_000 };
    let state = State { tick: 0, mode: Mode::Airborne, spot: far, turn: u32::MAX, velocity_mm_s: [-32_000; 3], spin_mrad_s: [64_000; 3] };
    let mut bytes = Vec::new();
    encode(id, Kind::Log, &state, u64::from(u32::MAX), &mut bytes);
    assert!(bytes.len() <= RECORD_BYTES_MAX, "{}", bytes.len());
}

#[test]
fn litter_is_the_same_everywhere_lies_on_its_own_ground_and_covers_the_drift_line() {
    let mut kinds = BTreeSet::new();
    let mut found = 0;
    for step in 0..60 {
        let key = ChunkKey { j: HERE.chunk().j + step, ..HERE.chunk() };
        let bodies = litter(1337, key, &Beach);
        assert_eq!(bodies, litter(1337, key, &Beach));
        for (id, kind, state) in &bodies {
            assert_eq!(id.home(), Some(key));
            assert_eq!(state.spot.place.chunk(), key);
            let over = state.spot.height_mm - Beach.height_mm(state.spot.place);
            assert!((0..450).contains(&over), "{kind:?} {over}");
            kinds.insert(*kind);
        }
        found += bodies.len();
    }
    assert!(found > 30 && kinds.len() >= 4, "{found} {kinds:?}");
    assert_ne!(litter(1337, HERE.chunk(), &Beach), litter(1338, HERE.chunk(), &Beach));
}

fn settled_height(kind: Kind) -> f64 {
    let world = LivingWorld::new(3);
    let turn = turn::unpack(moored(kind, HERE, 0).turn);
    let up = turn::turned_back(turn, [0.0, 1.0, 0.0]);
    let make = kind.make();
    let level = Level::at(HERE);
    let points: Vec<[f32; 3]> = kind
        .points()
        .into_iter()
        .map(|point| {
            let [x, y, z] = turn::turned(turn, point);
            let [u, v] = level.chart([x, z]);
            [u as f32, y as f32, v as f32]
        })
        .collect();
    let (mut height, mut speed) = (0.6f64, 0.0f64);
    let (mut sum, mut count) = (0.0, 0.0);
    let mut world = world;
    for tick in 0..960u64 {
        world.clock.tick = tick;
        for step in 0..4 {
            let hull = crate::buoyancy::Hull { anchor: Spot { place: HERE, height_mm: rounded(height * 1000.0) }, volume_m3: make.volume_m3 as f32, mass_kg: make.mass_kg as f32, column_m: kind.column_m(up) as f32 };
            let force = crate::buoyancy::lift(&points, &vec![[0.0, speed as f32, 0.0]; points.len()], &hull, &world, &Sea, f64::from(step) / 4.0);
            speed += (f64::from(force.total[1]) / make.mass_kg - GRAVITY) / 64.0;
            height += speed / 64.0;
        }
        if tick > 320 {
            sum += height - scene(&world, &Sea, tick as f64 + 1.0).swell(HERE, tick as f64 + 1.0).unwrap().height_m;
            count += 1.0;
        }
    }
    let offset = kind.float_offset_m(up);
    assert!((sum / count - offset).abs() < 0.05, "{kind:?} floats {} over the surface, not {offset}", sum / count);
    sum / count
}

#[test]
fn every_kind_floats_at_the_height_its_density_says() {
    let heights = KINDS.map(settled_height);
    assert!(heights[0] > heights[1] + 0.03, "a barrel rides higher than a log: {heights:?}");
}

#[test]
fn a_floating_body_follows_the_waves_through_a_five_second_gap() {
    let world = LivingWorld::new(3);
    let state = afloat(800, [200, 0, 0]);
    let mut track = Track::new(Kind::Barrel, State { spot: Spot { height_mm: rounded((scene(&world, &Sea, 800.0).swell(HERE, 800.0).unwrap().height_m + 0.15) * 1000.0), ..state.spot }, mode: Mode::Afloat, ..state }, &scene(&world, &Sea, 800.0));
    let up = track.up_in_body();
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for frame in 60..=300 {
        let ticks = 800.0 + f64::from(frame) * TICK_RATE / 60.0;
        let now = scene(&world, &Sea, ticks);
        let motion = track.motion(&now, &[]);
        let spot = spot_of(motion.at);
        let above = f64::from(spot.height_mm) / 1000.0 - now.swell(spot.place, ticks).unwrap().height_m;
        assert!((above - Kind::Barrel.float_offset_m(up)).abs() < 0.12, "{frame}: {above}");
        (low, high) = (low.min(length(motion.at)), high.max(length(motion.at)));
    }
    assert!(high - low > 0.02, "it bobs: {}", high - low);
}

#[test]
fn a_resting_body_stays_where_it_was_told_to_the_last_bit() {
    let world = LivingWorld::new(3);
    let state = laid(Kind::Log, HERE, 1_234, &Beach);
    let mut receiver = Receiver::default();
    let id = Id::new(HERE.chunk(), 1).unwrap();
    receiver.expect(id, Kind::Log, state);
    for frame in 0..200 {
        let drawn = receiver.draw(id, &scene(&world, &Beach, 100.0 + f64::from(frame) * 0.7)).unwrap();
        assert_eq!(drawn.motion, state.motion());
    }
    assert_eq!(receiver.still(id), Some(state));
}

struct Course {
    world: LivingWorld,
    bodies: Bodies,
    ids: Vec<Id>,
}

impl Course {
    fn new(count: u32) -> Course {
        Course { world: LivingWorld::new(3), bodies: Bodies::default(), ids: (0..count).map(|n| Id::new(HERE.chunk(), n).unwrap()).collect() }
    }

    fn step(&mut self, tick: u64, ends: u64) {
        for (n, id) in self.ids.iter().enumerate() {
            let phase = tick.min(ends) as f64 / TICK_RATE;
            let spread = n as f64 * 900.0;
            let along = 3_000.0 * libm::sin(phase * 0.5 + n as f64);
            let speed = if tick < ends { 1_500.0 * libm::cos(phase * 0.5 + n as f64) } else { 0.0 };
            let place = HERE.moved(along as i32, spread as i32);
            let state = State { tick: tick.min(ends), mode: if tick < ends { Mode::Ashore } else { Mode::Rest }, spot: Spot { place, height_mm: Beach.height_mm(place) + 285 }, velocity_mm_s: [rounded(speed / 4.0) * 4, 0, 0], ..laid(Kind::Barrel, place, 500, &Beach) };
            self.bodies.put(*id, Entry { kind: Kind::Barrel, state, settled: tick >= ends });
        }
    }
}

struct Heard {
    receiver: Receiver,
    bytes: usize,
    largest_step_m: f64,
}

fn over(profile: Profile, seed: u64, moving_ticks: u64, ticks: u64) -> (Course, Heard) {
    let mut course = Course::new(8);
    let mut sender = Sender::new(1);
    let (mut fast, mut sure) = (LossyLink::new(seed, profile), ReliableLink::new(seed + 1, profile));
    let mut heard = Heard { receiver: Receiver::default(), bytes: 0, largest_step_m: 0.0 };
    let mut before: BTreeMap<Id, Vec3> = BTreeMap::new();
    sender.open(9, &course.bodies, 0.0);
    for tick in 1..ticks {
        course.step(tick, moving_ticks);
        course.world.clock.tick = tick;
        let now_ms = tick as f64 * 62.5;
        if tick == moving_ticks {
            course.ids.iter().for_each(|id| sender.settled(*id));
        }
        for parcel in sender.packets(Listener { peer: 9, stands: Some(Spot { place: HERE, height_mm: 1_000 }), heard_ticks_ago: 0 }, now_ms, tick, &course.bodies) {
            if parcel.reliable {
                sure.send(now_ms, parcel.bytes);
            } else {
                heard.bytes += parcel.bytes.len() + DATAGRAM_OVERHEAD;
                fast.send(now_ms, parcel.bytes);
            }
        }
        for bytes in fast.arrive(now_ms).into_iter().chain(sure.arrive(now_ms)) {
            heard.receiver.accept(&bytes);
        }
        for frame in 0..4 {
            let now = scene(&course.world, &Beach, tick as f64 + f64::from(frame) / 4.0);
            for id in &course.ids {
                let Some(drawn) = heard.receiver.draw(*id, &now) else { continue };
                if let Some(old) = before.insert(*id, drawn.motion.at).filter(|_| drawn.presence >= 1.0) {
                    heard.largest_step_m = heard.largest_step_m.max(length(sub(old, drawn.motion.at)));
                }
            }
        }
    }
    (course, heard)
}

#[test]
fn every_client_ends_with_the_hosts_resting_bodies_on_every_network_and_none_jumps() {
    for (name, profile) in PROFILES {
        for seed in 1..4 {
            let (course, heard) = over(profile, seed, 480, 1_600);
            for id in &course.ids {
                let entry = course.bodies.get(*id).unwrap();
                assert_eq!(heard.receiver.state(*id), Some((entry.kind, entry.state)), "{name} {seed}");
                assert_eq!(heard.receiver.still(*id), Some(entry.state), "{name} {seed}");
            }
            assert!(heard.largest_step_m < 0.5, "{name} {seed} stepped {} m in a frame", heard.largest_step_m);
        }
    }
}

#[test]
fn the_awake_bodies_stay_within_their_bytes_and_a_world_at_rest_sends_nothing() {
    let (mut course, heard) = over(MEASURED, 5, 960, 960);
    let budget = BYTES_PER_SECOND * 60.0 + BURST_BYTES;
    assert!(heard.bytes as f64 <= budget && heard.bytes as f64 > 0.4 * budget, "{} of {budget}", heard.bytes);
    course.step(960, 960);
    let mut sender = Sender::new(1);
    sender.open(9, &course.bodies, 0.0);
    let listener = Listener { peer: 9, stands: Some(Spot { place: HERE, height_mm: 1_000 }), heard_ticks_ago: 0 };
    let sent: Vec<Parcel> = (0..600u64).flat_map(|n| sender.packets(listener, n as f64 * 62.5, 960 + n, &course.bodies)).collect();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].reliable && sent[0].bytes.len() <= RESTING_PACKET_MAX);
}

#[test]
fn a_full_resting_field_reaches_a_late_guest_in_bounded_packets() {
    let mut bodies = Bodies::default();
    for n in 0..300u32 {
        let home = ChunkKey { i: HERE.chunk().i + n as i32 / 16, ..HERE.chunk() };
        let state = State { tick: 5, ..laid(Kind::Crate, home.origin().moved(5_000, 5_000), n * 99, &Beach) };
        bodies.put(Id::new(home, n % 16).unwrap(), Entry { kind: Kind::Crate, state, settled: true });
    }
    let mut sender = Sender::new(4);
    sender.open(2, &bodies, 0.0);
    let mut receiver = Receiver::default();
    for n in 0..400u64 {
        for parcel in sender.packets(Listener { peer: 2, stands: None, heard_ticks_ago: 0 }, n as f64 * 62.5, 10 + n, &bodies) {
            assert!(parcel.reliable && parcel.bytes.len() <= RESTING_PACKET_MAX);
            assert!(receiver.accept(&parcel.bytes));
        }
    }
    assert!(bodies.iter().all(|(id, entry)| receiver.state(id) == Some((entry.kind, entry.state))));
}

#[test]
fn a_restarted_host_replaces_what_the_old_one_told_and_an_old_packet_is_ignored() {
    let id = Id::new(HERE.chunk(), 3).unwrap();
    let default = laid(Kind::Crate, HERE, 0, &Beach);
    let moved = State { tick: 900, spot: Spot { place: HERE.moved(4_000, 0), ..default.spot }, ..default };
    let packet = |epoch: u32, tick: u64, state: &State| {
        let mut bytes = begin(epoch, tick, 0);
        encode(id, Kind::Crate, state, tick, &mut bytes);
        bytes
    };
    let mut receiver = Receiver::default();
    receiver.expect(id, Kind::Crate, default);
    assert!(receiver.accept(&packet(10, 900, &moved)));
    assert_eq!(receiver.state(id), Some((Kind::Crate, moved)));
    let generation = receiver.generation();
    assert!(receiver.accept(&begin(11, 20, 0)));
    assert_ne!(receiver.generation(), generation);
    assert_eq!(receiver.state(id), None);
    receiver.expect(id, Kind::Crate, default);
    assert_eq!(receiver.state(id), Some((Kind::Crate, default)));
    assert!(!receiver.accept(&packet(10, 950, &moved)));
    assert_eq!(receiver.state(id), Some((Kind::Crate, default)));
    let again = State { tick: 21, ..moved };
    assert!(receiver.accept(&packet(11, 22, &again)));
    assert_eq!(receiver.state(id), Some((Kind::Crate, again)));
}

#[test]
fn a_guest_sees_its_own_push_at_once_and_the_hosts_word_replaces_it_without_a_jump() {
    let world = LivingWorld::new(3);
    let id = Id::new(HERE.chunk(), 3).unwrap();
    let start = laid(Kind::Barrel, HERE, 16_384, &Beach);
    let mut receiver = Receiver::default();
    receiver.expect(id, Kind::Barrel, start);
    let level = Level::at(HERE);
    let mut at = receiver.draw(id, &scene(&world, &Beach, 100.0)).unwrap().motion.at;
    let from = at;
    receiver.push(id, 100.0, level.world([1.5, 0.0, 0.0]));
    let mut largest: f64 = 0.0;
    for frame in 1..1_200 {
        let ticks = 100.0 + f64::from(frame) * TICK_RATE / 60.0;
        if frame == 300 {
            let place = HERE.moved(700, 0);
            let told = State { tick: 178, spot: Spot { place, height_mm: Beach.height_mm(place) + 285 }, ..start };
            let mut bytes = begin(1, 180, 10);
            encode(id, Kind::Barrel, &told, 180, &mut bytes);
            assert!(receiver.accept(&bytes));
        }
        let drawn = receiver.draw(id, &scene(&world, &Beach, ticks)).unwrap();
        largest = largest.max(length(sub(drawn.motion.at, at)));
        at = drawn.motion.at;
        if frame == 60 {
            assert!(length(sub(at, from)) > 0.6, "the push shows within a second: {}", length(sub(at, from)));
        }
    }
    assert!(largest < 0.05, "{largest}");
    assert_eq!(receiver.still(id).map(|state| state.tick), Some(178));
}

#[test]
fn a_push_the_host_never_answers_fades_back() {
    let world = LivingWorld::new(3);
    let id = Id::new(HERE.chunk(), 3).unwrap();
    let start = laid(Kind::Barrel, HERE, 16_384, &Beach);
    let mut receiver = Receiver::default();
    receiver.expect(id, Kind::Barrel, start);
    receiver.draw(id, &scene(&world, &Beach, 100.0));
    receiver.push(id, 100.0, Level::at(HERE).world([1.5, 0.0, 0.0]));
    let mut at = start.motion().at;
    for frame in 1..1_600 {
        let drawn = receiver.draw(id, &scene(&world, &Beach, 100.0 + f64::from(frame) * TICK_RATE / 60.0)).unwrap();
        assert!(length(sub(drawn.motion.at, at)) < 0.05);
        at = drawn.motion.at;
    }
    assert_eq!(receiver.still(id), Some(start));
}

#[test]
fn a_shove_is_bounded_level_and_only_away_from_the_walker() {
    let state = laid(Kind::Barrel, HERE, 16_384, &Beach);
    let motion = state.motion();
    let level = Level::at(HERE);
    for side in [-1.0f64, 1.0] {
        let feet = add(motion.at, level.world([side * 0.4, -0.28, 0.0]));
        let walker = Pusher { feet, velocity: level.world([-side * 90.0, 0.0, 0.0]) };
        let shoved = shove(Kind::Barrel, &motion, [0.0; 3], &walker, 1.0 / 32.0).unwrap();
        assert!(length(shoved.impulse) <= PUSH_MAX_N / 32.0 + 1e-9);
        assert!(dot(shoved.impulse, level.x) * side < 0.0 && dot(unit(shoved.impulse), level.up).abs() < 1e-3);
    }
    let far = Pusher { feet: add(motion.at, level.world([2.0, 0.0, 0.0])), velocity: [0.0; 3] };
    assert!(shove(Kind::Barrel, &motion, [0.0; 3], &far, 1.0 / 32.0).is_none());
}

#[test]
fn a_walker_between_two_bodies_is_not_thrown_and_one_beside_a_body_is_eased_out_level() {
    let level = Level::at(HERE);
    let stands = Spot { place: HERE, height_mm: Beach.height_mm(HERE) };
    let beside = |x: f64| (Kind::Barrel, Motion { at: add(point_of(stands), level.world([x, 0.4, 0.0])), turn: level.turn(), velocity: [0.0; 3] });
    let [u, v] = relief(stands, [beside(0.3), beside(-0.3)]);
    assert!(u.abs() <= 1 && v.abs() <= 1, "{u} {v}");
    let [u, v] = relief(stands, [beside(0.3)]);
    assert!((-80..-40).contains(&u) && v.abs() <= 12, "{u} {v}");
}

#[test]
fn a_guests_steps_are_played_in_order_at_a_walkers_speed_whatever_it_claims() {
    let mut playout = Playout::default();
    assert!(!playout.hear(f64::NAN, Spot::default(), 1_000.0));
    assert!(!playout.hear(9_000.0, Spot { place: HERE, height_mm: 0 }, 1_000.0));
    assert!(!playout.hear(500.0, Spot { place: Place { face: 9, ..HERE }, height_mm: 0 }, 1_000.0));
    for n in 0..20 {
        let ms = 1_000.0 + f64::from(n) * 100.0;
        assert!(playout.hear(ms, Spot { place: HERE.moved(n * 300, 0), height_mm: 0 }, ms));
        assert!(!playout.hear(ms - 50.0, Spot { place: HERE, height_mm: 0 }, ms));
        if let Some(pusher) = playout.advance(100.0) {
            assert!(length(pusher.velocity) < 3.5);
        }
    }
    let running = playout.advance(62.5).unwrap();
    assert!(length(running.velocity) > 1.5);
    assert!(playout.hear(3_000.0, Spot { place: HERE.moved(900_000, 0), height_mm: 0 }, 3_000.0));
    assert_eq!(playout.advance(62.5).unwrap().velocity, [0.0; 3]);
}

#[test]
fn a_gap_in_the_steps_stops_a_pusher_once_and_the_jitter_after_it_does_not() {
    const LATE_MS: [f64; 5] = [0.0, 50.0, 10.0, 45.0, 20.0];
    let mut playout = Playout::default();
    let steps: Vec<(f64, f64)> = (0..120)
        .map(|n| {
            let sent = 1_000.0 + f64::from(n) * 100.0;
            let gap = if (40..44).contains(&n) { 5_400.0 - sent } else { 0.0 };
            (sent, sent + LATE_MS[n as usize % LATE_MS.len()].max(gap))
        })
        .collect();
    let (mut next, mut stops, mut moving) = (0, 0, false);
    for tick in 0..720 {
        let now = 1_000.0 + f64::from(tick) * 16.0;
        while steps.get(next).is_some_and(|step| step.1 <= now) {
            playout.hear(steps[next].0, Spot { place: HERE.moved(next as i32 * 300, 0), height_mm: 0 }, now);
            next += 1;
        }
        let Some(pusher) = playout.advance(16.0) else { continue };
        let moves = length(pusher.velocity) > 1.0;
        stops += u32::from(moving && !moves);
        moving = moves;
    }
    assert!(moving, "it walks on");
    assert_eq!(stops, 1);
}

#[test]
fn a_dug_hole_is_ground_to_a_body() {
    let mut world = LivingWorld::new(3);
    let before = scene(&world, &Beach, 0.0).ground_m(HERE).unwrap();
    world.sand = Sand::new();
    world.sand.dig(&Beach, HERE, 900, 700);
    assert!(scene(&world, &Beach, 0.0).ground_m(HERE).unwrap() < before - 0.2);
}
