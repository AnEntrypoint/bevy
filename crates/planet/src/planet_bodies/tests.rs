use super::dress::{Detail, Form, Skin, VARIANTS, forms, grain};
use super::host::{Changes, Field, Host, gap_m};
use super::marks::Dampness;
use super::yard::{Loose, Solver, WORLDS_BUILT, Yard};
use super::{DRAWN_M, FADED_M, Litter, chunks_around, gather_solids, grown, seen_between, soft_pushers};
use crate::planet_living::chart::{Chart, Fine};
use crate::planet_living::ground::PlanetGround;
use crate::planet_living::shapes::PlanetShapes;
use bevy::math::{DVec3, Quat, Vec3};
use jayzee_world::bodies::turn::{self, Vec3 as Point, add, dot, length, scaled, sub, unit};
use jayzee_world::bodies::{Drawn, Entry, Id, KINDS, Kind, Level, Mode, Motion, Post, Pusher, Receiver, State, Walked, laid, litter as litter_of, point_of};
use jayzee_world::clock::TICK_MS;
use jayzee_world::place::{ChunkKey, Ground, Place, Spot};
use jayzee_world::state::LivingWorld;
use std::collections::BTreeSet;

const CHART: Chart = Chart { centre: DVec3::ZERO, radius_m: 63_600.0 };
const HERE: Place = Place { face: 4, u: 30_010_000, v: 52_010_000 };
const SIDEWAYS: u32 = 16_384;

struct Stage {
    world: LivingWorld,
    ground: PlanetGround,
    shapes: PlanetShapes,
    host: Host,
    litter: Vec<(Id, Kind, State)>,
}

impl Stage {
    fn new(height_m: f64) -> Stage {
        Stage::over(move |_, _, _| height_m)
    }

    fn over(height_m: impl Fn(u8, f64, f64) -> f64 + Send + Sync + 'static) -> Stage {
        let mut world = LivingWorld::new(3);
        world.clock.tick = 100;
        Stage { world, ground: PlanetGround::sampled(height_m), shapes: PlanetShapes::new(CHART), host: Host::new(5), litter: Vec::new() }
    }

    fn with(mut self, kind: Kind, state: State) -> Stage {
        let id = Id::new(state.spot.place.chunk(), self.litter.len() as u32).unwrap();
        self.litter.push((id, kind, state));
        self
    }

    fn lying(self, kind: Kind) -> Stage {
        let state = laid(kind, HERE, SIDEWAYS, &self.ground);
        self.with(kind, state)
    }

    fn tick(&mut self, own: Pusher, changes: &Changes) {
        self.world.clock.tick += 1;
        let field = Field { world: &self.world, ground: &self.ground, shapes: &self.shapes, chart: &CHART };
        self.host.advance(&field, own, &self.litter, changes);
    }

    fn state(&self) -> State {
        let (id, _, state) = self.litter[0];
        self.host.moved().get(id).map_or(state, |entry: &Entry| entry.state)
    }

    fn gap(&self) -> f64 {
        let field = Field { world: &self.world, ground: &self.ground, shapes: &self.shapes, chart: &CHART };
        gap_m(self.litter[0].1, &self.state().motion(), &field.scene(self.world.clock.tick as f64))
    }

    fn stands(&self, x: f64) -> Spot {
        self.stands_by(HERE, x)
    }

    fn stands_by(&self, middle: Place, x: f64) -> Spot {
        let [du, dv] = Level::at(middle).chart([x, 0.0]).map(|m| (m * 1000.0) as i32);
        let place = middle.moved(du, dv);
        Spot { place, height_mm: self.ground.height_mm(place) }
    }

    fn walker(&self, x: f64, speed: f64) -> Pusher {
        Pusher { feet: point_of(self.stands(x)), velocity: Level::at(HERE).world([speed, 0.0, 0.0]) }
    }
}

fn away() -> Pusher {
    Pusher { feet: scaled(point_of(Spot { place: HERE, height_mm: 0 }), -1.0), velocity: [0.0; 3] }
}

fn moved_m(stage: &Stage) -> f64 {
    length(sub(point_of(stage.state().spot), point_of(stage.litter[0].2.spot)))
}

#[test]
fn the_crates_points_and_axes_are_the_charts() {
    for face in 0..6 {
        let spot = Spot { place: Place { face, u: 21_000_000, v: 83_000_000 }, height_mm: 4_321 };
        assert!((DVec3::from_array(point_of(spot)) - CHART.world(Fine::of(spot))).length() < 1e-6);
        let (level, frame) = (Level::at(spot.place), CHART.tangents(Fine::of(spot)));
        assert!(DVec3::from_array(level.up).distance(frame.up) < 1e-9);
        for chart in [[1.0, 0.0], [0.0, 1.0]] {
            let [x, z] = level.metres(chart);
            let along = (frame.along_u * chart[0] + frame.along_v * chart[1]) * 1000.0;
            assert!(DVec3::from_array(level.world([x, 0.0, z])).distance(along) < 1e-3);
        }
    }
}

#[test]
fn a_field_at_rest_takes_no_step_and_tells_nothing_even_beside_a_standing_walker() {
    let mut stage = Stage::new(1.0).lying(Kind::Barrel);
    let mut post = Post { opened: vec![7], ..Post::default() };
    for _ in 0..200 {
        let now_ms = stage.world.clock.tick as f64 * TICK_MS;
        stage.host.hear(&mut post, now_ms);
        stage.tick(stage.walker(2.0, 0.0), &Changes::default());
        stage.host.tell(&mut post, now_ms);
    }
    assert_eq!((stage.host.steps(), stage.host.awake()), (0, 0));
    assert!(post.leaving.is_empty() && stage.host.moved().iter().next().is_none());
}

#[test]
fn a_walker_rolls_a_barrel_ahead_and_it_comes_to_rest_on_the_ground() {
    let mut stage = Stage::new(1.0).lying(Kind::Barrel);
    for tick in 0..48 {
        stage.tick(stage.walker(-1.5 + 1.5 * f64::from(tick) / 16.0, 1.5), &Changes::default());
        assert!(length(stage.state().motion().velocity) < 4.0);
    }
    assert!(stage.host.steps() > 0);
    for _ in 0..240 {
        stage.tick(stage.walker(-8.0, 0.0), &Changes::default());
    }
    let state = stage.state();
    assert!(moved_m(&stage) > 0.8, "{}", moved_m(&stage));
    assert_eq!((state.mode, stage.host.awake()), (Mode::Rest, 0));
    assert!(stage.gap().abs() < 0.06, "{}", stage.gap());
    let steps = stage.host.steps();
    stage.tick(stage.walker(-8.0, 0.0), &Changes::default());
    assert_eq!(stage.host.steps(), steps);
}

#[test]
fn a_resting_body_stays_solid_every_frame_until_the_walker_leaves_it() {
    let stage = Stage::new(1.0).lying(Kind::Barrel);
    let field = Field { world: &stage.world, ground: &stage.ground, shapes: &stage.shapes, chart: &CHART };
    let (id, kind, state) = stage.litter[0];
    let (mut receiver, mut solids) = (Receiver::default(), Vec::new());
    receiver.expect(id, kind, state);
    for frame in 0..5 {
        let scene = field.scene(100.0 + f64::from(frame) * 0.25);
        gather_solids(&mut receiver, &scene, &stage.walker(1.0, 0.0), &mut solids);
        assert_eq!(solids.len(), 1);
        assert!(solids[0].0 == kind && length(sub(solids[0].1.at, point_of(state.spot))) < 0.01);
    }
    assert!(receiver.still(id).is_some());
    gather_solids(&mut receiver, &field.scene(102.0), &stage.walker(20.0, 0.0), &mut solids);
    assert!(solids.is_empty());
}

#[test]
fn a_body_handed_to_another_yard_keeps_its_place_turn_and_speeds() {
    let here = point_of(Spot { place: HERE, height_mm: 1_000 });
    let mut solver = Solver::default();
    let (mut from, mut to) = (Yard::new(1, add(here, [3.0, -7.0, 5.0])), Yard::new(0, add(here, [310.0, 170.0, -240.0])));
    let loose = Loose { at: here, turn: Quat::from_xyzw(0.1, 0.7, -0.3, 0.6).normalize(), velocity: Vec3::new(1.3, -0.2, 2.1), spin: Vec3::new(0.4, 5.1, -0.9) };
    from.put(&mut solver, Id(9), Kind::Buoy, loose);
    let left = from.take(&mut solver, Id(9)).unwrap();
    to.put(&mut solver, Id(9), Kind::Buoy, left);
    assert!(from.is_idle() && !to.is_idle());
    let found = to.take(&mut solver, Id(9)).unwrap();
    assert_eq!((found.turn, found.velocity, found.spin), (loose.turn, loose.velocity, loose.spin));
    assert!(length(sub(found.at, here)) < 1e-4);
}

#[test]
fn barrels_from_two_yards_merge_into_the_lower_lane_and_collide() {
    let mut stage = Stage::new(1.0).lying(Kind::Barrel);
    let other = laid(Kind::Barrel, stage.stands(5.0).place, SIDEWAYS, &stage.ground);
    stage = stage.with(Kind::Barrel, other);
    let across = |stage: &Stage, index: usize| {
        let (id, _, laid) = stage.litter[index];
        let spot = stage.host.moved().get(id).map_or(laid.spot, |entry| entry.state.spot);
        Level::at(HERE).local(sub(point_of(spot), point_of(stage.stands(0.0))))[0]
    };
    let mut post = Post { opened: vec![7], ..Post::default() };
    let (mut parted, mut merged, mut closest) = (false, false, f64::INFINITY);
    for tick in 0..160 {
        let walked = 1.5 * f64::from(tick) / 16.0 - 1.5;
        let (left, right) = (walked.min(1.7), (5.0 - walked).max(3.3));
        let room_ms = stage.world.clock.tick as f64 * TICK_MS;
        post.walked.push(Walked { peer: 7, room_ms, spot: stage.stands(right) });
        stage.host.hear(&mut post, room_ms);
        stage.tick(stage.walker(left, if left < 1.7 { 1.5 } else { 0.0 }), &Changes::default());
        if !parted && stage.host.awake() == 2 {
            stage.host.part_yards();
            assert_eq!(stage.host.lanes(), BTreeSet::from([0, 1]));
            parted = true;
        } else if parted && stage.host.awake() == 2 && stage.host.lanes().len() == 1 {
            assert_eq!(stage.host.lanes(), BTreeSet::from([0]));
            merged = true;
        }
        closest = closest.min(across(&stage, 1) - across(&stage, 0));
    }
    assert!(parted && merged);
    assert!((0.5..0.65).contains(&closest), "{closest}");
}

#[test]
fn a_crate_pushed_down_a_slope_rests_on_the_slope() {
    let mut stage = Stage::over(|_, u, _| 1.0 + 0.2 * (u - f64::from(HERE.u)) / 1000.0).lying(Kind::Crate);
    for tick in 0..48 {
        stage.tick(stage.walker(1.5 - 1.5 * f64::from(tick) / 16.0, -1.5), &Changes::default());
    }
    for _ in 0..240 {
        stage.tick(stage.walker(8.0, 0.0), &Changes::default());
    }
    assert!(moved_m(&stage) > 0.6, "{}", moved_m(&stage));
    assert_eq!((stage.state().mode, stage.host.awake()), (Mode::Rest, 0));
    assert!(stage.gap().abs() < 0.06, "{}", stage.gap());
}

#[test]
fn bodies_pushed_far_apart_share_one_world_built_with_the_host_and_never_touch() {
    let there = HERE.moved(2_000_000, 0);
    let mut stage = Stage::new(1.0).lying(Kind::Barrel);
    let far = laid(Kind::Barrel, there, SIDEWAYS, &stage.ground);
    stage = stage.with(Kind::Barrel, far);
    let built = WORLDS_BUILT.get();
    let mut post = Post { opened: vec![7], ..Post::default() };
    let mut most_awake = 0;
    for tick in 0..320 {
        let x = (-1.5 + 1.5 * f64::from(tick) / 16.0).min(1.0);
        let room_ms = stage.world.clock.tick as f64 * TICK_MS;
        post.walked.push(Walked { peer: 7, room_ms, spot: stage.stands_by(there, x) });
        stage.host.hear(&mut post, room_ms);
        stage.tick(stage.walker(x, if x < 1.0 { 1.5 } else { 0.0 }), &Changes::default());
        most_awake = most_awake.max(stage.host.awake());
    }
    assert_eq!((most_awake, WORLDS_BUILT.get()), (2, built));
    let mut alone = Stage::new(1.0).lying(Kind::Barrel);
    for tick in 0..320 {
        let x = (-1.5 + 1.5 * f64::from(tick) / 16.0).min(1.0);
        alone.tick(alone.walker(x, if x < 1.0 { 1.5 } else { 0.0 }), &Changes::default());
    }
    assert!(moved_m(&alone) > 0.5);
    let apart = length(sub(point_of(stage.state().spot), point_of(alone.state().spot)));
    assert!(apart < 0.1, "the far barrel moved the near one by {apart}");
    let (id, _, laid_far) = stage.litter[1];
    let rolled = stage.host.moved().get(id).unwrap().state;
    let away = length(sub(point_of(rolled.spot), point_of(laid_far.spot)));
    assert!((0.5..20.0).contains(&away), "{away}");
}

#[test]
fn every_kind_floats_in_the_solver_where_its_density_says() {
    for kind in KINDS.into_iter().filter(|kind| *kind != Kind::Buoy) {
        let mut stage = Stage::new(-4.0).lying(kind);
        let state = State { mode: Mode::Afloat, spot: Spot { place: HERE, height_mm: 100 }, ..stage.litter[0].2 };
        stage.litter[0].2 = state;
        let (mut sum, mut count) = (0.0, 0.0);
        for tick in 0..480 {
            let body = stage.state();
            stage.tick(Pusher { feet: add(point_of(body.spot), [0.0, 0.0, 12.0]), velocity: [0.0; 3] }, &Changes::default());
            let now = stage.state();
            assert_eq!(stage.host.awake(), 1, "{kind:?}");
            if tick > 160 {
                let field = Field { world: &stage.world, ground: &stage.ground, shapes: &stage.shapes, chart: &CHART };
                let ticks = stage.world.clock.tick as f64;
                let water = field.scene(ticks).swell(now.spot.place, ticks).unwrap().height_m;
                let up = turn::turned_back(now.motion().turn, unit(now.motion().at));
                sum += f64::from(now.spot.height_mm) / 1000.0 - water - kind.float_offset_m(up);
                count += 1.0;
            }
        }
        assert!((sum / count).abs() < 0.09, "{kind:?} is off by {}", sum / count);
    }
}

#[test]
fn a_moored_buoy_stays_by_its_mooring() {
    let mut stage = Stage::new(-4.0).lying(Kind::Buoy);
    let spot = Spot { place: HERE, height_mm: 146 };
    stage.litter[0].2 = State { mode: Mode::Moored, spot, turn: turn::pack(turn::NONE), ..stage.litter[0].2 };
    for _ in 0..960 {
        stage.tick(stage.walker(5.0, 0.0), &Changes::default());
        assert!(moved_m(&stage) < 5.0, "{}", moved_m(&stage));
    }
    let up = turn::turned(stage.state().motion().turn, [0.0, 1.0, 0.0]);
    assert!(dot(up, unit(stage.state().motion().at)) > 0.6);
}

#[test]
fn a_buoy_that_sleeps_and_wakes_keeps_the_mooring_it_was_laid_at() {
    let mut stage = Stage::new(-4.0).lying(Kind::Buoy);
    stage.litter[0].2 = State { mode: Mode::Moored, spot: Spot { place: HERE, height_mm: 146 }, turn: turn::pack(turn::NONE), ..stage.litter[0].2 };
    for round in 0..12 {
        for tick in 0..96 {
            let stands = if tick < 80 { 6.0 } else { 40.0 };
            stage.tick(stage.walker(stands, 0.0), &Changes::default());
        }
        assert_eq!(stage.host.awake(), 0, "{round}");
        assert!(moved_m(&stage) < 5.0, "{round}: {}", moved_m(&stage));
    }
}

#[test]
fn a_body_whose_sand_is_dug_away_falls_into_the_hole_and_rests_there() {
    let mut stage = Stage::new(3.0).lying(Kind::Crate);
    for _ in 0..10 {
        stage.tick(stage.walker(6.0, 0.0), &Changes::default());
    }
    let before = stage.state().spot.height_mm;
    for _ in 0..2 {
        stage.world.sand.dig(&stage.ground, HERE, 1_300, 700);
    }
    let dug: BTreeSet<ChunkKey> = [-1_000, 1_000].into_iter().flat_map(|du| [-1_000, 1_000].map(|dv| HERE.moved(du, dv).chunk())).collect();
    stage.tick(stage.walker(6.0, 0.0), &Changes { dug: dug.into_iter().collect(), bodies: Vec::new() });
    assert_eq!(stage.host.awake(), 1);
    for _ in 0..240 {
        stage.tick(stage.walker(6.0, 0.0), &Changes::default());
    }
    assert!(stage.state().spot.height_mm < before - 150, "{} from {before}", stage.state().spot.height_mm);
    assert_eq!(stage.host.awake(), 0);
}

fn guest_walks(peer: u32, opened: Vec<u32>) -> Stage {
    let mut stage = Stage::new(1.0).lying(Kind::Barrel);
    let mut post = Post { opened, ..Post::default() };
    for tick in 0..80 {
        let room_ms = stage.world.clock.tick as f64 * TICK_MS;
        let spot = stage.stands(-1.5 + 1.5 * f64::from(tick) / 16.0);
        post.walked.push(Walked { peer, room_ms, spot });
        let mut forged = vec![jayzee_world::bodies::TAG];
        forged.extend_from_slice(&99u32.to_le_bytes());
        forged.extend_from_slice(&(stage.world.clock.tick as u32).to_le_bytes());
        forged.push(0);
        let (id, kind, state) = stage.litter[0];
        let lifted = State { tick: stage.world.clock.tick, spot: Spot { height_mm: 50_000, ..state.spot }, ..state };
        jayzee_world::bodies::encode(id, kind, &lifted, stage.world.clock.tick, &mut forged);
        post.arrived.push(forged);
        stage.host.hear(&mut post, room_ms);
        stage.tick(away(), &Changes::default());
        stage.host.tell(&mut post, room_ms);
        assert!(stage.state().spot.height_mm < 2_000);
    }
    assert!(post.arrived.is_empty());
    stage
}

#[test]
fn only_an_admitted_guests_walk_moves_the_hosts_bodies_and_a_forged_state_never_does() {
    let stranger = guest_walks(8, vec![7]);
    assert_eq!((stranger.host.steps(), moved_m(&stranger)), (0, 0.0));
    let guest = guest_walks(7, vec![7]);
    assert!(moved_m(&guest) > 0.5, "{}", moved_m(&guest));
}

#[test]
fn a_host_that_starts_again_tells_its_guests_under_the_new_epoch() {
    let mut stage = guest_walks(7, vec![7]);
    let mut post = Post { epoch: 6, ..Post::default() };
    for _ in 0..200 {
        let now_ms = stage.world.clock.tick as f64 * TICK_MS;
        stage.host.hear(&mut post, now_ms);
        stage.tick(away(), &Changes::default());
        stage.host.tell(&mut post, now_ms);
    }
    let mut receiver = Receiver::default();
    assert!(!post.leaving.is_empty());
    for parcel in &post.leaving {
        assert_eq!((parcel.to, &parcel.bytes[1..5]), (7, &6u32.to_le_bytes()[..]));
        receiver.accept(&parcel.bytes);
    }
    assert_eq!(receiver.state(stage.litter[0].0), Some((Kind::Barrel, stage.state())));
}

#[test]
fn litter_is_strewn_nearest_first_one_chunk_a_call_and_again_for_another_seed() {
    let ground = PlanetGround::sampled(|_, _, _| 1.0);
    let (mut litter, mut receiver) = (Litter::default(), Receiver::default());
    litter.tend(1, &[HERE], &ground, &mut receiver);
    let first = litter.within(&[HERE], 1);
    assert!(!first.is_empty() && first.iter().all(|(id, ..)| id.home() == Some(HERE.chunk())));
    for _ in 0..200 {
        litter.tend(1, &[HERE], &ground, &mut receiver);
    }
    let whole = litter.within(&[HERE], 90_000);
    assert!(whole.len() > first.len() && whole.iter().all(|(id, kind, state)| receiver.state(*id) == Some((*kind, *state))));
    litter.tend(2, &[HERE], &ground, &mut receiver);
    assert!(whole.iter().any(|(id, ..)| receiver.state(*id).is_none()));
    let corner = Place { face: 0, u: 10, v: 50_000_000 };
    let faces: BTreeSet<u8> = chunks_around(corner, 40_000).into_iter().map(|key| key.face).collect();
    assert_eq!(faces.len(), 2);
}

#[test]
fn every_body_within_sight_is_known_before_the_walker_can_see_it() {
    let ground = PlanetGround::sampled(|_, _, _| 1.0);
    for place in [HERE, Place { face: 4, u: 50_010_000, v: 4_010_000 }] {
        let (mut litter, mut receiver) = (Litter::default(), Receiver::default());
        let corner = place.chunk().origin();
        for _ in 0..600 {
            litter.tend(1, &[corner.moved(100, 100)], &ground, &mut receiver);
        }
        let stands = corner.moved(31_900, 31_900);
        litter.tend(1, &[stands], &ground, &mut receiver);
        let eye = point_of(Spot { place: stands, height_mm: 1_000 });
        let bodies = chunks_around(stands, 200_000).into_iter().flat_map(|key| litter_of(1, key, &ground));
        let seen: Vec<Id> = bodies.filter(|(_, _, state)| length(sub(point_of(state.spot), eye)) < FADED_M).map(|(id, ..)| id).collect();
        assert!(seen.len() > 10);
        assert!(seen.iter().all(|id| receiver.state(*id).is_some()));
    }
}

#[test]
fn a_body_fades_in_far_away_swaps_forms_without_a_gap_and_grows_when_it_comes_late() {
    for kind in KINDS {
        let (near, far) = (seen_between(kind, Detail::Near), seen_between(kind, Detail::Far));
        assert_eq!(near.end_margin, far.start_margin);
        assert!(near.start_margin == (0.0..0.0) && !near.is_abrupt() && !far.is_abrupt());
        assert!(far.start_margin.end < far.end_margin.start && f64::from(far.end_margin.end) < DRAWN_M);
    }
    assert_eq!(grown(None, DRAWN_M, 0.016), 1.0);
    let mut size = grown(None, 10.0, 0.016);
    assert_eq!(size, 0.0);
    for _ in 0..40 {
        let next = grown(Some(size), 10.0, 0.016);
        assert!(next - size < 0.05);
        size = next;
    }
    assert_eq!(size, 1.0);
}

fn bounds(made: &[(Skin, Form)]) -> (Vec3, Vec3) {
    made.iter().flat_map(|(_, form)| &form.positions).fold((Vec3::MAX, Vec3::MIN), |(low, high), at| (low.min(*at), high.max(*at)))
}

fn triangles(made: &[(Skin, Form)]) -> usize {
    made.iter().map(|(_, form)| form.indices.len() / 3).sum()
}

fn brightness(form: &Form) -> f32 {
    let (mut light, mut area) = (0.0, 0.0);
    for face in form.indices.chunks_exact(3) {
        let [a, b, c] = [face[0], face[1], face[2]].map(|k| form.positions[k as usize]);
        let size = (b - a).cross(c - a).length();
        let shade: f32 = face.iter().map(|k| form.colours[*k as usize]).map(|[r, g, b, _]| r + g + b).sum();
        (light, area) = (light + size * shade, area + size);
    }
    light / area
}

#[test]
fn a_far_form_has_the_size_and_shade_of_the_near_one_for_a_quarter_of_its_triangles() {
    for kind in KINDS {
        for variant in 0..VARIANTS {
            let (near, far) = (forms(kind, variant, Detail::Near), forms(kind, variant, Detail::Far));
            assert!(triangles(&far) * 4 <= triangles(&near), "{kind:?} {} {}", triangles(&far), triangles(&near));
            let ((low, high), (far_low, far_high)) = (bounds(&near), bounds(&far));
            assert!((low - far_low).abs().max_element() < 0.02 && (high - far_high).abs().max_element() < 0.02, "{kind:?}");
            for (skin, form) in &far {
                let (_, fine) = near.iter().find(|(other, _)| other == skin).unwrap();
                let ratio = brightness(form) / brightness(fine);
                assert!((0.8..1.25).contains(&ratio), "{kind:?} {skin:?} {ratio}");
            }
        }
    }
}

#[test]
fn every_form_is_whole_faces_outward_and_fills_its_collider() {
    for kind in KINDS {
        for (variant, detail) in (0..VARIANTS).flat_map(|variant| [Detail::Near, Detail::Far].map(|detail| (variant, detail))) {
            let made = forms(kind, variant, detail);
            let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
            for (skin, form) in &made {
                assert!(form.indices.len() % 3 == 0 && !form.indices.is_empty());
                assert!(form.indices.iter().all(|k| (*k as usize) < form.positions.len()));
                assert!(form.normals.iter().all(|normal| (normal.length() - 1.0).abs() < 1e-3), "{kind:?} {skin:?}");
                form.positions.iter().for_each(|at| (low, high) = (low.min(*at), high.max(*at)));
                let volume: f32 = form.indices.chunks_exact(3).map(|face| form.positions[face[0] as usize].dot(form.positions[face[1] as usize].cross(form.positions[face[2] as usize]))).sum();
                assert!(volume > 0.0 || *skin == Skin::Iron, "{kind:?} {skin:?} is inside out");
            }
            let make = kind.make();
            let (wide, tall) = (2.0 * make.radius_m as f32, make.length_m as f32);
            let size = high - low;
            assert!((wide * 0.9..wide * 1.8).contains(&size.x) && (wide * 0.9..wide * 1.8).contains(&size.z), "{kind:?} {size:?}");
            assert!(size.y > tall * 0.95 && (kind == Kind::Buoy || size.y < tall * 1.15), "{kind:?} {size:?}");
        }
    }
}

#[test]
fn the_grain_holds_every_mip_level() {
    let image = grain();
    let texels: u32 = (0..image.texture_descriptor.mip_level_count).map(|level| (128u32 >> level).pow(2)).sum();
    assert_eq!((image.texture_descriptor.mip_level_count, image.data.unwrap().len()), (8, texels as usize * 4));
}

#[test]
fn a_moving_float_leaves_a_wake_and_a_wet_body_ashore_leaves_marks_until_it_dries() {
    let state = State { mode: Mode::Afloat, ..laid(Kind::Barrel, HERE, SIDEWAYS, &PlanetGround::sampled(|_, _, _| 1.0)) };
    let drawn = |mode: Mode, speed: f64| Drawn { kind: Kind::Barrel, mode, motion: Motion { velocity: Level::at(HERE).world([speed, 0.0, 0.0]), ..state.motion() }, presence: 1.0 };
    let mut damp = Dampness::new(Id(77), Mode::Ashore);
    assert!(damp.is_dry());
    let run = |damp: &mut Dampness, mode: Mode, speed: f64, seconds: u32| (0..seconds * 60).filter_map(|_| damp.follow(&drawn(mode, speed), 1.0 / 60.0)).collect::<Vec<_>>();
    assert!(run(&mut damp, Mode::Ashore, 1.0, 2).is_empty());
    let afloat = run(&mut damp, Mode::Afloat, 1.0, 4);
    assert!((25..=34).contains(&afloat.len()) && afloat[0].foam > 0.0 && afloat[1].velocity.length() > 0.0, "{}", afloat.len());
    assert!(run(&mut damp, Mode::Afloat, 0.0, 4).is_empty());
    let marks = run(&mut damp, Mode::Ashore, 1.0, 4);
    assert!((14..=17).contains(&marks.len()) && marks.iter().all(|mark| mark.wet > 0.9 && mark.push_mps == 0.0), "{}", marks.len());
    assert_eq!(run(&mut damp, Mode::Rest, 0.0, 100).len(), 1);
    assert!(damp.is_dry());
}

#[test]
fn a_lying_log_pushes_cloth_along_its_whole_length() {
    let ground = PlanetGround::sampled(|_, _, _| 1.0);
    let motion = laid(Kind::Log, HERE, SIDEWAYS, &ground).motion();
    let pushers = soft_pushers(Kind::Log, &motion, DVec3::ZERO);
    let ends: [Point; 2] = [pushers[0].foot.to_array(), pushers[3].foot.to_array()];
    assert!((length(sub(ends[0], ends[1])) - 1.95).abs() < 0.02);
    assert!(pushers.iter().all(|pusher| (pusher.foot.length() - 63_601.0).abs() < 0.02 && (pusher.tall_m - 0.32).abs() < 0.03));
}
