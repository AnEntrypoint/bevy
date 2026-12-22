use super::chart::{Chart, Fine};
use super::ground::GroundPastEdges;
use super::wire::Pose;
use jayzee_world::bodies::{Kind, Level, Motion, relief};
use jayzee_world::clock::{TICK_MS, TICKS_PER_SECOND};
use jayzee_world::place::{Ground, Shapes, Spot};
use jayzee_world::state::LivingWorld;
use jayzee_world::walk::edge::{Lens, rehomed};
use jayzee_world::walk::{self, Walker, Wish};
use std::collections::VecDeque;
use std::f64::consts::TAU;

pub const EXTRAPOLATE_MS: f64 = 300.0;
pub const FADE_AFTER_MS: f64 = 8_000.0;
pub const FORGET_AFTER_MS: f64 = 30_000.0;
const FADE_MS: f64 = 1_500.0;
const OWED_MAX_MS: f64 = 4.0 * TICK_MS;
const PITCH_LIMIT: f64 = 1.5;
const TRANSITS: usize = 32;
const SAMPLES: usize = 96;
const CUSHION_MS: f64 = 130.0;
const DELAY_MAX_MS: f64 = 8_000.0;
const DELAY_SLEW: f64 = 0.1;
const DELAY_STEP_MS: f64 = 2_500.0;
const JUMP_MM: f64 = 12_000.0;
const POSE_MOVING_MS: f64 = 100.0;
const POSE_STILL_MS: f64 = 1_000.0;
const STILL_MM_S: i32 = 60;
const LEAN_MM: f64 = 20.0;
const LEAN_SHARE: f64 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steer {
    pub right: f64,
    pub ahead: f64,
    pub jump: bool,
}

#[derive(Clone, Debug)]
pub struct Stride {
    walker: Walker,
    before: Walker,
    owed_ms: f64,
    shoved: [i32; 2],
    jump: bool,
    pub yaw: f64,
    pub pitch: f64,
    told_ms: f64,
    told: Option<Pose>,
}

pub fn yaw_q16(yaw: f64) -> i32 {
    (libm::floor(yaw / TAU * 65_536.0 + 0.5) as i64).rem_euclid(65_536) as i32
}

pub fn yaw_of(q16: u16) -> f64 {
    f64::from(q16) * TAU / 65_536.0
}

pub fn wish(chart: &Chart, at: Fine, yaw: f64, steer: Steer) -> Wish {
    let ahead = chart.gaze(at, yaw, 0.0);
    let right = ahead.cross(chart.tangents(at).up);
    let [du, _, dv] = chart.chart_offset(at, ahead * steer.ahead + right * steer.right);
    let long = libm::hypot(du, dv);
    let strength = libm::hypot(steer.right, steer.ahead).min(1.0) * 1024.0;
    let share = if long > 0.0 { strength / long } else { 0.0 };
    Wish { along: [(du * share) as i32, (dv * share) as i32], yaw_q16: yaw_q16(yaw), jump: steer.jump }
}

fn yaw_across(lens: &Lens, yaw: f64) -> f64 {
    let [u, v] = lens.carry([(libm::sin(yaw) * 1e6) as i32, (libm::cos(yaw) * 1e6) as i32]);
    libm::atan2(f64::from(u), f64::from(v)).rem_euclid(TAU)
}

fn across(pose: &Pose, face: u8) -> Option<Pose> {
    if pose.spot.place.face == face {
        return Some(*pose);
    }
    let lens = Lens::new(pose.spot.place, face)?;
    let [u, v] = lens.carry([i32::from(pose.velocity[0]), i32::from(pose.velocity[2])]);
    Some(Pose { spot: Spot { place: lens.at, ..pose.spot }, velocity: [u as i16, pose.velocity[1], v as i16], yaw_q16: yaw_q16(yaw_across(&lens, yaw_of(pose.yaw_q16))) as u16, ..*pose })
}

fn held_back([u, v]: [i32; 2], [nu, nv]: [f64; 2], allowed: f64) -> [i32; 2] {
    let excess = (-(f64::from(u) * nu + f64::from(v) * nv) - allowed).max(0.0);
    [u + (nu * excess) as i32, v + (nv * excess) as i32]
}

fn give_way(walker: &mut Walker, wish: &mut Wish, solids: &[(Kind, Motion)]) -> [i32; 2] {
    let level = Level::at(walker.spot.place);
    for &(kind, motion) in solids {
        let [u, v] = relief(walker.spot, [(kind, motion)]).map(f64::from);
        let out_mm = libm::hypot(u, v);
        if out_mm == 0.0 {
            continue;
        }
        let away = [u / out_mm, v / out_mm];
        let [x, _, z] = level.local(motion.velocity);
        let [mu, mv] = level.chart([x, z]);
        let flees = (-(mu * away[0] + mv * away[1]) * 1000.0).max(0.0);
        let allowed = flees + (out_mm + (LEAN_MM - out_mm) * LEAN_SHARE) * f64::from(TICKS_PER_SECOND);
        let [vu, rise, vv] = walker.velocity;
        let [vu, vv] = held_back([vu, vv], away, allowed);
        walker.velocity = [vu, rise, vv];
        wish.along = held_back(wish.along, away, allowed * 1024.0 / f64::from(walk::WALK_MM_S));
    }
    let shift = relief(walker.spot, solids.iter().copied());
    walker.spot.place = walker.spot.place.moved(shift[0], shift[1]);
    shift.map(|mm| mm * TICKS_PER_SECOND as i32)
}

impl Stride {
    pub fn new(spot: Spot, yaw: f64) -> Stride {
        let walker = Walker { spot, velocity: [0; 3], yaw_q16: yaw_q16(yaw), grounded: false };
        Stride { walker, before: walker, owed_ms: 0.0, shoved: [0; 2], jump: false, yaw, pitch: 0.0, told_ms: f64::NEG_INFINITY, told: None }
    }

    pub fn look(&mut self, right: f64, up: f64) {
        self.yaw = (self.yaw + right).rem_euclid(TAU);
        self.pitch = (self.pitch + up).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    pub fn advance(&mut self, delta_ms: f64, steer: Steer, chart: &Chart, world: &LivingWorld, ground: &dyn Ground, shapes: &dyn Shapes, solids: &[(Kind, Motion)]) {
        self.jump |= steer.jump;
        self.owed_ms = (self.owed_ms + delta_ms.max(0.0)).min(OWED_MAX_MS);
        while self.owed_ms >= TICK_MS {
            self.owed_ms -= TICK_MS;
            self.before = self.walker;
            let mut wish = wish(chart, Fine::of(self.walker.spot), self.yaw, Steer { jump: self.jump, ..steer });
            let [u, rise, v] = self.walker.velocity;
            self.walker.velocity = [u - self.shoved[0], rise, v - self.shoved[1]];
            self.shoved = give_way(&mut self.walker, &mut wish, solids);
            walk::step(&mut self.walker, wish, world, &GroundPastEdges { ground, sand: &world.sand }, shapes);
            self.walker.velocity[0] += self.shoved[0];
            self.walker.velocity[2] += self.shoved[1];
            self.cross_edge();
            self.jump = steer.jump;
        }
    }

    fn cross_edge(&mut self) {
        let home = rehomed(self.walker);
        let face = home.spot.place.face;
        if face == self.walker.spot.place.face {
            return;
        }
        if let Some(lens) = Lens::new(self.walker.spot.place, face) {
            self.yaw = yaw_across(&lens, self.yaw);
            self.shoved = lens.carry(self.shoved);
        }
        self.walker = Walker { yaw_q16: yaw_q16(self.yaw), ..home };
        self.before = match Lens::new(self.before.spot.place, face) {
            Some(lens) => Walker { spot: Spot { place: lens.at, ..self.before.spot }, ..self.walker },
            None => self.walker,
        };
    }

    pub fn spot(&self) -> Spot {
        self.walker.spot
    }

    pub fn walker(&self) -> &Walker {
        &self.walker
    }

    pub fn at(&self) -> Fine {
        Fine::of(self.before.spot).toward(Fine::of(self.walker.spot), self.owed_ms / TICK_MS)
    }

    pub fn eye(&self) -> Fine {
        self.at().raised(f64::from(walk::EYE_MM))
    }

    pub fn pose_due(&mut self, now_ms: f64, room_ms: f64, tool: u8, works: u8) -> Option<Pose> {
        let small = |value: i32| value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        let pose = Pose {
            room_ms,
            spot: self.walker.spot,
            velocity: self.walker.velocity.map(small),
            yaw_q16: yaw_q16(self.yaw) as u16,
            pitch_deg: libm::floor(self.pitch.to_degrees() + 0.5) as i8,
            grounded: self.walker.grounded,
            tool,
            works,
        };
        let moving = self.walker.velocity.iter().any(|speed| speed.abs() > STILL_MM_S);
        let changed = self.told.is_none_or(|told| moving || Pose { room_ms: told.room_ms, ..pose } != told);
        let wait = if changed { POSE_MOVING_MS } else { POSE_STILL_MS };
        (now_ms - self.told_ms >= wait).then(|| {
            self.told_ms = now_ms;
            self.told = Some(pose);
            pose
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub at: Fine,
    pub speed_mm_s: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub grounded: bool,
    pub tool: u8,
    pub works: u8,
    pub presence: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Follow {
    samples: VecDeque<Pose>,
    transits: VecDeque<f64>,
    delay_ms: Option<f64>,
    shown_ms: Option<f64>,
    heard_ms: f64,
    newest_transit_ms: f64,
    holds: bool,
}

fn turned(from: f64, to: f64, share: f64) -> f64 {
    let gap = (to - from + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
    (from + gap * share).rem_euclid(TAU)
}

fn hermite(from: f64, from_speed: f64, to: f64, to_speed: f64, seconds: f64, share: f64) -> f64 {
    let (s2, s3) = (share * share, share * share * share);
    (2.0 * s3 - 3.0 * s2 + 1.0) * from + (s3 - 2.0 * s2 + share) * from_speed * seconds + (3.0 * s2 - 2.0 * s3) * to + (s3 - s2) * to_speed * seconds
}

fn ahead_of(pose: &Pose, ms: f64) -> Fine {
    let [u, height, v] = pose.velocity.map(|speed| f64::from(speed) * ms / 1000.0);
    let rise = if pose.grounded { 0.0 } else { height };
    pose.fine().moved(u, v).raised(rise)
}

fn between(from: &Pose, to: &Pose, share: f64) -> Fine {
    let (a, b) = (from.fine(), to.fine());
    let apart = libm::hypot(b.u - a.u, b.v - a.v);
    if a.face != b.face || apart > JUMP_MM {
        return if share < 1.0 { a } else { b };
    }
    let seconds = (to.room_ms - from.room_ms) / 1000.0;
    if seconds > 0.5 {
        return a.toward(b, share);
    }
    let [fu, _, fv] = from.velocity.map(f64::from);
    let [tu, _, tv] = to.velocity.map(f64::from);
    Fine { face: a.face, u: hermite(a.u, fu, b.u, tu, seconds, share), v: hermite(a.v, fv, b.v, tv, seconds, share), height: a.height + (b.height - a.height) * share }
}

impl Follow {
    pub fn hear(&mut self, pose: Pose, room_now_ms: f64) {
        self.heard_ms = room_now_ms;
        self.transits.push_back((room_now_ms - pose.room_ms).clamp(0.0, DELAY_MAX_MS));
        if self.transits.len() > TRANSITS {
            self.transits.pop_front();
        }
        let at = self.samples.partition_point(|sample| sample.room_ms < pose.room_ms);
        if self.samples.get(at).is_some_and(|sample| sample.room_ms == pose.room_ms) {
            return;
        }
        if at == self.samples.len() {
            self.newest_transit_ms = (room_now_ms - pose.room_ms).clamp(0.0, DELAY_MAX_MS);
        }
        self.samples.insert(at, pose);
        if self.samples.len() > SAMPLES {
            self.samples.pop_front();
        }
    }

    pub fn wanted_delay_ms(&self) -> f64 {
        let mut sorted: Vec<f64> = self.transits.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let high = sorted.len().saturating_sub(1) * 9 / 10;
        sorted.get(high).map_or(0.0, |transit| transit + CUSHION_MS).min(DELAY_MAX_MS)
    }

    pub fn lag_ms(&self) -> f64 {
        self.delay_ms.unwrap_or(0.0)
    }

    pub fn gone(&self, room_now_ms: f64) -> bool {
        room_now_ms - self.heard_ms > FORGET_AFTER_MS
    }

    pub fn show(&mut self, room_now_ms: f64) -> Option<Seen> {
        let newest = *self.samples.back()?;
        let wanted = self.wanted_delay_ms();
        let elapsed = self.shown_ms.map_or(0.0, |shown| (room_now_ms - shown).max(0.0));
        self.shown_ms = Some(room_now_ms);
        let held = self.delay_ms.unwrap_or(wanted);
        let slew = elapsed * DELAY_SLEW;
        let eased = if (wanted - held).abs() > DELAY_STEP_MS { wanted } else { held + (wanted - held).clamp(-slew, slew) };
        let rests = newest.velocity.iter().all(|speed| i32::from(*speed).abs() <= STILL_MM_S);
        let limit = newest.room_ms + EXTRAPOLATE_MS;
        let goal = wanted.max((self.newest_transit_ms + CUSHION_MS).min(DELAY_MAX_MS));
        self.holds = !rests && ((self.holds && held < goal) || room_now_ms - eased > limit);
        let holds = self.holds;
        let delay = if holds {
            (held + elapsed).min(goal.max(room_now_ms - limit)).max(held)
        } else if rests {
            eased.max(wanted.min(room_now_ms - newest.room_ms))
        } else {
            eased
        };
        self.delay_ms = Some(delay);
        let play = room_now_ms - delay;
        while self.samples.len() > 2 && self.samples[1].room_ms <= play {
            self.samples.pop_front();
        }
        let next = self.samples.partition_point(|sample| sample.room_ms <= play);
        let presence = 1.0 - ((room_now_ms - self.heard_ms - FADE_AFTER_MS) / FADE_MS).clamp(0.0, 1.0);
        let last = *self.samples.get(next.saturating_sub(1))?;
        let carried = self.samples.get(next).and_then(|to| across(&last, to.spot.place.face));
        let last = &carried.unwrap_or(last);
        let seen = |at: Fine, share: f64, to: &Pose, speed: f64| Seen {
            at,
            speed_mm_s: speed,
            yaw: turned(yaw_of(last.yaw_q16), yaw_of(to.yaw_q16), share),
            pitch: f64::from(last.pitch_deg).to_radians() * (1.0 - share) + f64::from(to.pitch_deg).to_radians() * share,
            grounded: last.grounded,
            tool: last.tool,
            works: last.works,
            presence,
        };
        let speed = |pose: &Pose| if holds { 0.0 } else { libm::hypot(f64::from(pose.velocity[0]), f64::from(pose.velocity[2])) };
        match self.samples.get(next) {
            Some(_) if next == 0 => Some(seen(last.fine(), 0.0, last, 0.0)),
            Some(to) => {
                let share = (play - last.room_ms) / (to.room_ms - last.room_ms);
                Some(seen(between(last, to, share), share, to, speed(last) * (1.0 - share) + speed(to) * share))
            }
            None => {
                let past = play - last.room_ms;
                let going = if past < EXTRAPOLATE_MS { speed(last) } else { 0.0 };
                Some(seen(ahead_of(last, past.clamp(0.0, EXTRAPOLATE_MS)), 0.0, last, going))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_living::shapes::tests::CHART;
    use jayzee_world::bodies::turn::{add, length, scaled, sub};
    use jayzee_world::bodies::{Pusher, laid, point_of, shove};
    use jayzee_world::place::Place;
    use std::collections::BTreeSet;

    const START: Place = Place { face: 2, u: 40_000_000, v: 60_000_000 };

    fn walking(room_ms: f64) -> Pose {
        let gone = room_ms * 3.0;
        Pose {
            room_ms,
            spot: Spot { place: START.moved(gone as i32, 0), height_mm: 1000 },
            velocity: [3000, 0, 0],
            yaw_q16: 16_384,
            pitch_deg: 0,
            grounded: true,
            tool: 0,
            works: 0,
        }
    }

    fn shown_u(follow: &mut Follow, room_ms: f64) -> f64 {
        follow.show(room_ms).unwrap().at.u - f64::from(START.u)
    }

    #[test]
    fn a_steady_walker_is_shown_moving_at_its_own_speed_behind_the_room() {
        let mut follow = Follow::default();
        let mut last = None;
        for frame in 0..600 {
            let now = f64::from(frame) * 16.0;
            if frame % 6 == 0 && now >= 800.0 {
                follow.hear(walking(now - 800.0), now);
            }
            if now < 3000.0 {
                follow.show(now);
                continue;
            }
            let at = shown_u(&mut follow, now);
            if let Some(before) = last {
                let speed: f64 = (at - before) / 0.016;
                assert!((speed - 3000.0).abs() < 400.0, "{speed} at {now}");
            }
            last = Some(at);
        }
        assert!((follow.lag_ms() - 800.0 - CUSHION_MS).abs() < 20.0, "{}", follow.lag_ms());
    }

    #[test]
    fn time_before_the_first_pose_does_not_count_towards_the_delay() {
        let mut follow = Follow::default();
        for step in 0..50 {
            assert_eq!(follow.show(f64::from(step) * 16.0), None);
        }
        follow.hear(walking(0.0), 800.0);
        assert_eq!(shown_u(&mut follow, 800.0), 0.0);
        assert_eq!(follow.lag_ms(), 800.0 + CUSHION_MS);
    }

    #[test]
    fn a_delay_that_steps_up_stands_the_walker_still_once_and_no_longer_than_the_step() {
        const FRAME_MS: f64 = 16.0;
        const STEP_MS: f64 = 700.0;
        let mut follow = Follow::default();
        let mut coming: VecDeque<(f64, Pose)> = (0..125)
            .map(|step| f64::from(step) * 96.0)
            .map(|sent| (sent + if sent < 4_800.0 { 200.0 } else { 200.0 + STEP_MS }, walking(sent)))
            .collect();
        let mut last = None;
        let mut speeds = Vec::new();
        for frame in 0..750 {
            let now = f64::from(frame) * FRAME_MS;
            while coming.front().is_some_and(|(arrival, _)| *arrival <= now) {
                let (arrival, pose) = coming.pop_front().unwrap();
                follow.hear(pose, arrival);
            }
            if now < 1_500.0 {
                follow.show(now);
                continue;
            }
            let at = shown_u(&mut follow, now);
            speeds.extend(last.map(|before: f64| (at - before) * 1000.0 / FRAME_MS));
            last = Some(at);
        }
        let stands: Vec<bool> = speeds.iter().map(|speed| speed.abs() < 300.0).collect();
        let pauses = stands.windows(2).filter(|pair| !pair[0] && pair[1]).count();
        let still_ms = stands.iter().filter(|still| **still).count() as f64 * FRAME_MS;
        assert!(pauses <= 1, "{pauses} pauses");
        assert!(still_ms <= STEP_MS + FRAME_MS, "still for {still_ms} ms");
        for (around, speed) in stands.windows(3).zip(&speeds[1..]) {
            assert!(around.contains(&true) || (speed - 3000.0).abs() < 400.0, "{speed}");
        }
        assert!((follow.lag_ms() - 200.0 - STEP_MS - CUSHION_MS).abs() < 1.0, "{}", follow.lag_ms());
    }

    #[test]
    fn a_player_at_rest_gathers_no_delay_between_its_rare_poses() {
        let mut follow = Follow::default();
        for frame in 0..1_250 {
            let now = f64::from(frame) * 16.0;
            if frame % 63 == 0 {
                follow.hear(Pose { velocity: [0; 3], spot: walking(0.0).spot, ..walking(now) }, now + 200.0);
            }
            follow.show(now + 200.0);
            assert!((follow.lag_ms() - 200.0 - CUSHION_MS).abs() < 1e-6, "{} at {now}", follow.lag_ms());
        }
    }

    #[test]
    fn silence_is_walked_on_for_three_hundred_milliseconds_and_then_stands_still() {
        let mut follow = Follow::default();
        for step in 0..10 {
            let now = f64::from(step) * 100.0;
            follow.hear(walking(now), now);
            follow.show(now);
        }
        let last = 900.0 * 3.0;
        let mut furthest = 0.0f64;
        for step in 0..100 {
            furthest = furthest.max(shown_u(&mut follow, 900.0 + f64::from(step) * 50.0));
        }
        assert!((furthest - last - EXTRAPOLATE_MS * 3.0).abs() < 1.0, "{furthest}");
        assert_eq!(follow.show(6000.0).unwrap().speed_mm_s, 0.0);
        assert_eq!(follow.show(900.0 + FADE_AFTER_MS + FADE_MS).unwrap().presence, 0.0);
        assert!(!follow.gone(900.0 + FORGET_AFTER_MS) && follow.gone(901.0 + FORGET_AFTER_MS));
    }

    #[test]
    fn late_and_repeated_poses_keep_their_order() {
        let mut follow = Follow::default();
        for at in [0.0, 300.0, 100.0, 300.0, 200.0] {
            follow.hear(walking(at), 400.0);
        }
        let times: Vec<f64> = follow.samples.iter().map(|sample| sample.room_ms).collect();
        assert_eq!(times, [0.0, 100.0, 200.0, 300.0]);
    }

    struct Plain;

    impl Ground for Plain {
        fn height_mm(&self, at: Place) -> i32 {
            if CHART.contains(at) { 5_000 } else { jayzee_world::sand::OFF_FACE_MM }
        }
    }

    struct Bare;

    impl Shapes for Bare {
        fn shape(&self, _: jayzee_world::place::BodyKey) -> Option<jayzee_world::place::Shape> {
            None
        }

        fn near(&self, _: Place, _: i32) -> Vec<jayzee_world::place::BodyKey> {
            Vec::new()
        }
    }

    fn walk_over(place: Place, yaw: f64) -> BTreeSet<u8> {
        let world = LivingWorld::new(1);
        let mut stride = Stride::new(Spot { place, height_mm: 5_000 }, yaw);
        let mut faces = BTreeSet::new();
        let look = |stride: &Stride| (CHART.world(stride.at()), CHART.gaze(stride.at(), stride.yaw, 0.0));
        let (start, heading) = look(&stride);
        let (mut at, mut gaze) = (start, heading);
        for frame in 0..250 {
            stride.advance(16.0, Steer { ahead: 1.0, ..Steer::default() }, &CHART, &world, &Plain, &Bare, &[]);
            let (now, looks) = look(&stride);
            assert!((now - at).length() < 0.06, "a jump of {} m in frame {frame} from {place:?}", (now - at).length());
            assert!(looks.dot(gaze) > 1.0 - 1e-6, "the view turned in frame {frame} from {place:?}");
            faces.insert(stride.spot().place.face);
            (at, gaze) = (now, looks);
        }
        assert!((at - start).length() > 5.5, "stopped after {} m from {place:?}", (at - start).length());
        faces
    }

    fn lying_ahead(kind: Kind, ahead_mm: i32) -> (Stride, Motion) {
        let quarter = TAU / 4.0;
        let stride = Stride::new(Spot { place: START, height_mm: 5_000 }, quarter);
        (stride, laid(kind, START.moved(ahead_mm, 0), 16_384, &Plain).motion())
    }

    fn ahead_m(stride: &Stride, motion: &Motion) -> f64 {
        let level = Level::at(stride.spot().place);
        level.local(sub(motion.at, point_of(stride.spot())))[0]
    }

    fn tread_on(stride: &mut Stride, steer: Steer, solids: &[(Kind, Motion)]) {
        stride.advance(TICK_MS, steer, &CHART, &LivingWorld::new(1), &Plain, &Bare, solids);
    }

    #[test]
    fn a_heavy_log_stops_a_walker_without_trembling() {
        let (mut stride, log) = lying_ahead(Kind::Log, 2_000);
        let steer = Steer { ahead: 1.0, ..Steer::default() };
        (0..80).for_each(|_| tread_on(&mut stride, steer, &[(Kind::Log, log)]));
        for _ in 0..80 {
            let before = stride.spot().place;
            tread_on(&mut stride, steer, &[(Kind::Log, log)]);
            assert!(before.distance2(&stride.spot().place) <= 9, "{before:?} {:?}", stride.spot().place);
            assert!((0.28..0.4).contains(&ahead_m(&stride, &log)), "{}", ahead_m(&stride, &log));
        }
        let (mut free, log) = lying_ahead(Kind::Log, 2_000);
        (0..40).for_each(|_| tread_on(&mut free, steer, &[]));
        assert!(ahead_m(&free, &log) < -1.0);
    }

    #[test]
    fn a_barrel_is_pushed_ahead_and_the_told_speed_is_the_speed_walked() {
        let (mut stride, mut barrel) = lying_ahead(Kind::Barrel, 2_000);
        let steer = Steer { ahead: 1.0, ..Steer::default() };
        let start = barrel.at;
        for tick in 0..80 {
            let before = stride.spot().place;
            tread_on(&mut stride, steer, &[(Kind::Barrel, barrel)]);
            let walker = *stride.walker();
            let walked = (walker.spot.place.u - before.u) * TICKS_PER_SECOND as i32;
            assert!((walked - walker.velocity[0]).abs() <= 32, "tick {tick}: walked {walked}, told {}", walker.velocity[0]);
            for _ in 0..4 {
                let seconds = 1.0 / 64.0;
                if let Some(shoved) = shove(Kind::Barrel, &barrel, [0.0; 3], &Pusher::of(walker.spot, walker.velocity), seconds) {
                    barrel.velocity = add(barrel.velocity, scaled(shoved.impulse, 1.0 / Kind::Barrel.make().mass_kg));
                }
                barrel.velocity = scaled(barrel.velocity, 0.985);
                barrel.at = add(barrel.at, scaled(barrel.velocity, seconds));
            }
            assert!(ahead_m(&stride, &barrel) > 0.25, "tick {tick}: {}", ahead_m(&stride, &barrel));
        }
        assert!(length(sub(barrel.at, start)) > 3.0);
    }

    #[test]
    fn a_walker_at_rest_is_moved_aside_by_at_most_sixty_millimetres_a_step() {
        let (mut stride, log) = lying_ahead(Kind::Log, 150);
        for _ in 0..40 {
            let before = stride.spot().place;
            tread_on(&mut stride, Steer::default(), &[(Kind::Log, log)]);
            assert!(before.distance2(&stride.spot().place) <= 90 * 90);
        }
        assert!(ahead_m(&stride, &log).abs() > 0.37, "{}", ahead_m(&stride, &log));
        assert_eq!(stride.walker().velocity, [0; 3]);
    }

    #[test]
    fn walking_over_an_edge_or_a_corner_neither_jumps_nor_stops() {
        let span = CHART.face_span_mm();
        let quarter = TAU / 4.0;
        for face in 0..6 {
            for (u, v, yaw) in [(span - 2_000, 33_000_000, quarter), (2_000, 60_000_000, 3.0 * quarter), (40_000_000, span - 2_000, 0.3), (70_000_000, 2_000, 2.0 * quarter)] {
                assert_eq!(walk_over(Place { face, u, v }, yaw).len(), 2);
            }
            for (u, v, yaw) in [(span - 1_500, span - 2_500, quarter / 2.0), (1_500, 2_500, 2.5 * quarter), (span - 1_500, 2_000, 1.5 * quarter), (2_000, span - 1_500, 3.5 * quarter)] {
                assert!(walk_over(Place { face, u, v }, yaw).len() >= 2);
            }
        }
    }

    #[test]
    fn another_walker_seen_crossing_an_edge_moves_on_evenly() {
        let past = |room_ms: f64| {
            let place = Place { face: 1, u: CHART.face_span_mm() - 1_500 + (room_ms * 3.0) as i32, v: 33_000_000 };
            let pose = Pose { spot: Spot { place, height_mm: 0 }, ..walking(room_ms) };
            let home = rehomed(Walker { spot: pose.spot, velocity: [3000, 0, 0], yaw_q16: 16_384, grounded: true });
            across(&pose, home.spot.place.face).unwrap()
        };
        let mut follow = Follow::default();
        let mut last: Option<bevy::math::DVec3> = None;
        for frame in 0..120 {
            let now = f64::from(frame) * 16.0;
            if frame % 6 == 0 {
                follow.hear(past(now), now);
            }
            let at = CHART.world(follow.show(now).unwrap().at);
            assert!(last.is_none_or(|last| (at - last).length() < 0.08), "frame {frame}");
            last = Some(at);
        }
        assert!(follow.samples.iter().any(|pose| pose.spot.place.face != 1));
    }

    #[test]
    fn a_turn_through_north_takes_the_short_way() {
        assert!((turned(TAU - 0.1, 0.1, 0.5) - 0.0).abs() < 1e-9 || (turned(TAU - 0.1, 0.1, 0.5) - TAU).abs() < 1e-9);
    }

    #[test]
    fn walking_ahead_goes_where_the_eye_looks_and_right_goes_to_its_right_on_every_face() {
        for face in 0..6 {
            let at = Fine { face, u: 30_000_000.0, v: 71_000_000.0, height: 0.0 };
            for yaw in [0.0, 1.0, 2.5, 4.0] {
                let ahead = chart_step(at, wish(&CHART, at, yaw, Steer { ahead: 1.0, ..Steer::default() }));
                let right = chart_step(at, wish(&CHART, at, yaw, Steer { right: 1.0, ..Steer::default() }));
                let gaze = CHART.gaze(at, yaw, 0.0);
                assert!(ahead.dot(gaze) > 0.999, "face {face} yaw {yaw}");
                assert!(right.dot(gaze.cross(CHART.tangents(at).up)) > 0.999, "face {face} yaw {yaw}");
            }
        }
    }

    fn chart_step(at: Fine, wish: Wish) -> bevy::math::DVec3 {
        CHART.world_offset(at, [f64::from(wish.along[0]), 0.0, f64::from(wish.along[1])]).normalize()
    }

    #[test]
    fn a_full_push_is_a_full_wish_and_half_a_push_is_half() {
        let at = Fine { face: 0, u: 50_000_000.0, v: 50_000_000.0, height: 0.0 };
        let long = |steer| {
            let [u, v] = wish(&CHART, at, 0.7, steer).along.map(f64::from);
            libm::hypot(u, v)
        };
        assert!((long(Steer { right: 1.0, ahead: 1.0, jump: false }) - 1024.0).abs() < 3.0);
        assert!((long(Steer { right: 0.0, ahead: 0.5, jump: false }) - 512.0).abs() < 3.0);
        assert_eq!(long(Steer::default()), 0.0);
    }
}
