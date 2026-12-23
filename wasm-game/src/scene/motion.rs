use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::math::{Affine3A, Quat, Vec3};
use bevy::prelude::Transform;
use bevy_jayzee::shell::plugin::TICKS_PER_SECOND;
use bevy_jayzee::shell::seam::{Casting, Swinging};

use crate::models::rig::{Clip, Pose, Rig, Timing};

pub const BLEND_S: f32 = 0.15;
pub const LINGER_S: f32 = 4.0;
pub const SINK_S: f32 = 1.2;
const RISE_S: f32 = 0.35;
const RISE_FROM: f32 = 0.3;
const MOVING_SPEED: f32 = 0.12;
const MAX_RATE: f32 = 3.0;
const GAIT_HOLD: f32 = 1.2;
const CHANNEL_RAISE_S: f32 = 0.25;
const CAST_RAISED: f32 = 0.5;
const CHANNEL_SWAY: f32 = 0.08;
const CHANNEL_SWAY_HZ: f32 = 0.7;
const TICK_S: f32 = (1.0 / TICKS_PER_SECOND) as f32;
const SHORTEST_BACK_S: f32 = 0.25;
const TOPPLE_S: f32 = 0.6;
const COLLAPSE_S: f32 = 1.6;
const NEAR_PIXELS: f32 = 90.0;
const SMALL_PIXELS: f32 = 45.0;
const CROWD: usize = 80;
const MOB: usize = 160;

pub fn spread(id: u32) -> f32 {
    (f64::from(id.wrapping_mul(2_654_435_769)) / 4_294_967_296.0) as f32
}

pub fn ease(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

fn toward(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from).clamp(-step, step)
}

fn ticks_since(tick: u32, started: u32) -> f32 {
    tick.saturating_sub(started.saturating_add(1)) as f32
}

pub fn swing_share(age: f32, point: f32, back: f32, strike: f32) -> f32 {
    if age < point { strike * (age / point.max(1e-4)).max(0.0) } else { strike + (1.0 - strike) * ((age - point) / back.max(1e-4)).min(1.0) }
}

pub fn runs(speed: f32, walk: f32, run: f32, running: bool) -> bool {
    let middle = (walk * run).sqrt();
    speed > if running { middle / GAIT_HOLD } else { middle * GAIT_HOLD }
}

pub fn stride(pixels: f32, crowd: usize, acting: bool) -> u32 {
    let far = if pixels >= NEAR_PIXELS { 1 } else if pixels >= SMALL_PIXELS { 2 } else { 3 };
    let packed = u32::from(crowd > CROWD) + u32::from(crowd > MOB);
    let every = far + packed;
    if acting { every.min(2) } else { every }
}

pub struct Eye {
    pub view: Transform,
    pub half: (f32, f32),
}

impl Eye {
    pub fn sees(&self, centre: Vec3, radius: f32, shadow: Vec3) -> bool {
        let turn = self.view.rotation.inverse();
        let (at, end) = (turn * (centre - self.view.translation), turn * (centre + shadow - self.view.translation));
        let ((across, along), (rise, dip)) = (self.half.0.sin_cos(), self.half.1.sin_cos());
        [Vec3::Z, Vec3::new(along, 0.0, across), Vec3::new(-along, 0.0, across), Vec3::new(0.0, dip, rise), Vec3::new(0.0, -dip, rise)].iter().all(|side| side.dot(at).min(side.dot(end)) <= radius)
    }

    pub fn pixels(&self, centre: Vec3, height: f32, screen: f32) -> f32 {
        height / (2.0 * centre.distance(self.view.translation).max(0.1) * self.half.1.tan()) * screen
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Swing { point: f32, back: f32 },
    Cast { point: f32, back: f32 },
    Channel,
    Death,
}

impl Act {
    fn cast(point: f32, timing: &Timing) -> Act {
        Act::Cast { point, back: timing.of(Clip::Cast) * (1.0 - CAST_RAISED) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Deed {
    started: u32,
    passed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Playing {
    act: Act,
    age: f32,
    weight: f32,
    leaving: bool,
    deed: Option<Deed>,
}

impl Playing {
    fn over(&self) -> bool {
        match self.act {
            Act::Swing { point, back } | Act::Cast { point, back } => self.deed.is_none() && self.age >= point + back,
            Act::Channel => self.deed.is_none(),
            Act::Death => false,
        }
    }

    fn layer(&self, timing: &Timing) -> Layer {
        let (clip, seconds) = match self.act {
            Act::Swing { point, back } => (Clip::Attack, swing_share(self.age, point, back, timing.strike) * timing.of(Clip::Attack)),
            Act::Cast { point, back } => (Clip::Cast, swing_share(self.age, point, back, CAST_RAISED) * timing.of(Clip::Cast)),
            Act::Channel => {
                let sway = (self.age * CHANNEL_SWAY_HZ * TAU).sin() * CHANNEL_SWAY;
                let raised = ease(self.age / CHANNEL_RAISE_S);
                (Clip::Cast, raised * (CAST_RAISED + sway) * timing.of(Clip::Cast))
            }
            Act::Death => (Clip::Death, self.age.min(timing.of(Clip::Death))),
        };
        Layer { clip, seconds, weight: ease(self.weight) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub clip: Clip,
    pub seconds: f32,
    pub weight: f32,
}

pub struct Step {
    pub dt: f32,
    pub walked: f32,
    pub speed: f32,
    pub scale: f32,
    pub since: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sway {
    pub offset: Vec3,
    pub turn: Quat,
    pub scale: Vec3,
}

#[derive(Clone, Debug)]
pub struct Motion {
    idle: f32,
    phase: f32,
    moving: f32,
    running: f32,
    walks: bool,
    runs: bool,
    risen: f32,
    act: Option<Playing>,
    last: Option<Playing>,
}

impl Motion {
    pub fn new(id: u32, risen: bool) -> Motion {
        let start = spread(id);
        Motion { idle: start, phase: start, moving: 0.0, running: 0.0, walks: false, runs: false, risen: if risen { 1.0 } else { 0.0 }, act: None, last: None }
    }

    pub fn acting(&self) -> bool {
        self.act.is_some() || self.last.is_some()
    }

    fn play(&mut self, act: Act, age: f32, deed: Option<Deed>) {
        if self.act.is_some_and(|playing| playing.act == Act::Death) {
            return;
        }
        if let Some(playing) = self.act.take() {
            if self.last.is_none_or(|last| last.weight <= playing.weight) {
                self.last = Some(Playing { leaving: true, deed: None, ..playing });
            }
        }
        self.act = Some(Playing { act, age, weight: 0.0, leaving: false, deed });
    }

    fn walk_off(&mut self) {
        if let Some(playing) = self.act.as_mut().filter(|playing| playing.act != Act::Death && playing.deed.is_none()) {
            playing.leaving = true;
        }
    }

    fn cast(&mut self, timing: &Timing) {
        self.play(Act::cast(timing.of(Clip::Cast) * CAST_RAISED, timing), 0.0, None);
    }

    pub fn die(&mut self) {
        self.play(Act::Death, 0.0, None);
    }

    fn keep(&mut self, tick: u32, act: Act, started: u32, slack: u32) -> bool {
        let kept = self.act.as_mut().filter(|playing| {
            let same_kind = std::mem::discriminant(&playing.act) == std::mem::discriminant(&act);
            same_kind && playing.deed.is_some_and(|deed| deed.started.abs_diff(started) < slack.max(1))
        });
        let Some(playing) = kept else { return false };
        playing.act = act;
        playing.deed = Some(Deed { started, passed: ticks_since(tick, started) });
        true
    }

    fn begin(&mut self, tick: u32, act: Act, started: u32) {
        let passed = ticks_since(tick, started);
        self.play(act, passed * TICK_S, Some(Deed { started, passed }));
    }

    fn let_go(&mut self, tick: u32) {
        let Some(playing) = &mut self.act else { return };
        let Some(deed) = playing.deed.take() else { return };
        let age = ticks_since(tick, deed.started) * TICK_S;
        match playing.act {
            Act::Swing { point, .. } | Act::Cast { point, .. } if age + TICK_S / 4.0 >= point => playing.age = playing.age.max(age),
            _ => playing.leaving = true,
        }
    }

    pub fn follow(&mut self, tick: u32, swinging: Option<Swinging>, casting: Option<Casting>, called: bool, timing: &Timing) {
        if let Some(cast) = casting {
            let act = if cast.channelled { Act::Channel } else { Act::cast(cast.ticks as f32 * TICK_S, timing) };
            if !self.keep(tick, act, cast.started, 1) {
                self.begin(tick, act, cast.started);
            }
            return;
        }
        let Some(swing) = swinging else {
            self.let_go(tick);
            if called {
                self.cast(timing);
            }
            return;
        };
        let released = ticks_since(tick, swing.started) > swing.windup as f32;
        if called && released {
            self.let_go(tick);
            self.cast(timing);
            return;
        }
        let act = Act::Swing { point: swing.windup as f32 * TICK_S, back: (swing.backswing as f32 * TICK_S).max(SHORTEST_BACK_S) };
        if self.keep(tick, act, swing.started, swing.windup) {
            return;
        }
        self.let_go(tick);
        if !released || self.act.is_none() {
            self.begin(tick, act, swing.started);
        }
    }

    pub fn advance(&mut self, step: &Step, timing: &Timing) {
        self.idle += step.dt / timing.of(Clip::Idle);
        self.idle = self.idle.fract();
        self.risen = (self.risen + step.dt / RISE_S).min(1.0);
        self.walks = step.speed > MOVING_SPEED;
        let blend = step.dt / BLEND_S;
        let scale = step.scale.max(1e-3);
        if self.walks {
            self.walk_off();
            self.runs = runs(step.speed / scale, timing.walk, timing.run, self.runs);
            let clip = if self.runs { Clip::Run } else { Clip::Walk };
            let length = (if self.runs { timing.run } else { timing.walk }) * timing.of(clip) * scale;
            let cycles = (step.walked / length.max(1e-3)).min(step.dt * MAX_RATE / timing.of(clip));
            self.phase = (self.phase + cycles).fract();
        }
        self.moving = toward(self.moving, f32::from(u8::from(self.walks)), blend);
        self.running = toward(self.running, f32::from(u8::from(self.runs)), blend);
        for playing in [&mut self.act, &mut self.last].into_iter().flatten() {
            playing.age = playing.deed.map_or(playing.age + step.dt, |deed| (deed.passed + step.since.clamp(0.0, 1.0)) * TICK_S);
            playing.leaving |= playing.over();
            playing.weight = toward(playing.weight, if playing.leaving { 0.0 } else { 1.0 }, blend);
        }
        let gone = |playing: &Playing| playing.leaving && playing.weight <= 0.0;
        self.act = self.act.filter(|playing| !gone(playing));
        self.last = self.last.filter(|playing| !gone(playing));
    }

    pub fn grown(&self) -> f32 {
        RISE_FROM + (1.0 - RISE_FROM) * ease(self.risen)
    }

    pub fn plan(&self, timing: &Timing) -> Plan {
        Plan {
            idle: self.idle * timing.of(Clip::Idle),
            walk: self.phase * timing.of(Clip::Walk),
            run: self.phase * timing.of(Clip::Run),
            moving: ease(self.moving),
            running: ease(self.running),
            acts: [self.last, self.act].map(|playing| playing.map(|playing| playing.layer(timing))),
        }
    }

    pub fn sway(&self, height: f32, structure: bool) -> Sway {
        let mut offset = Vec3::ZERO;
        let mut turn = Quat::IDENTITY;
        let mut scale = Vec3::ONE;
        if !structure {
            let moving = ease(self.moving);
            let beat = (self.phase * TAU).sin();
            let breath = (self.idle * TAU).sin();
            offset.y = height * (0.05 * beat.abs() * moving + 0.012 * (1.0 + breath) * (1.0 - moving));
            turn = Quat::from_rotation_x(0.12 * moving) * Quat::from_rotation_z(0.07 * beat * moving);
        }
        for playing in [self.last, self.act].into_iter().flatten() {
            let weight = ease(playing.weight);
            match playing.act {
                Act::Swing { point, back } => {
                    let push = recoil(playing.age, point, back) * weight;
                    if structure {
                        scale.y *= 1.0 - 0.04 * push.max(0.0);
                    } else {
                        turn *= Quat::from_rotation_x(0.28 * push);
                        offset.z += height * 0.1 * push;
                    }
                }
                Act::Cast { point, back } => scale.y *= 1.0 + 0.08 * (swing_share(playing.age, point, back, CAST_RAISED) * PI).sin().max(0.0) * weight,
                Act::Channel => {
                    scale.y *= 1.0 + 0.05 * weight;
                    turn *= Quat::from_rotation_z(0.03 * (playing.age * CHANNEL_SWAY_HZ * TAU).sin() * weight);
                }
                Act::Death if structure => {
                    let share = (playing.age / COLLAPSE_S).min(1.0);
                    offset.y -= height * 0.85 * share * share;
                    turn *= Quat::from_rotation_z(0.2 * share * share);
                }
                Act::Death => {
                    let share = (playing.age / TOPPLE_S).min(1.0);
                    turn *= Quat::from_rotation_x(-FRAC_PI_2 * 0.94 * share * share);
                    offset.y += height * 0.12 * share * share;
                }
            }
        }
        Sway { offset, turn, scale }
    }
}

fn recoil(age: f32, point: f32, back: f32) -> f32 {
    if age < point {
        let share = (age / point.max(1e-4)).max(0.0);
        if share < 0.7 { -0.4 * ease(share / 0.7) } else { -0.4 + 1.4 * ease((share - 0.7) / 0.3) }
    } else {
        1.0 - ease((age - point) / back.max(1e-4))
    }
}

pub fn sunk(age: f32, height: f32) -> f32 {
    height * ease((age - LINGER_S) / SINK_S)
}

pub fn buried(age: f32) -> bool {
    age >= LINGER_S + SINK_S
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub idle: f32,
    pub walk: f32,
    pub run: f32,
    pub moving: f32,
    pub running: f32,
    pub acts: [Option<Layer>; 2],
}

#[derive(Default)]
pub struct Scratch {
    pose: Pose,
    gait: Pose,
    other: Pose,
}

pub fn compose(rig: &Rig, plan: &Plan, scratch: &mut Scratch, out: &mut Vec<Affine3A>) -> f32 {
    let Scratch { pose, gait, other } = scratch;
    let bones = &rig.skeleton.bones;
    let covered = plan.acts.iter().flatten().any(|layer| layer.clip == Clip::Death && layer.weight >= 1.0);
    if plan.moving < 1.0 || covered {
        rig.pose(Clip::Idle, plan.idle, pose);
    }
    if plan.moving > 0.0 && !covered {
        let gait = if plan.moving >= 1.0 { &mut *pose } else { &mut *gait };
        if plan.running >= 1.0 {
            rig.pose(Clip::Run, plan.run, gait);
        } else {
            rig.pose(Clip::Walk, plan.walk, gait);
            if plan.running > 0.0 {
                rig.pose(Clip::Run, plan.run, other);
                gait.mix(other, bones, plan.running, plan.running);
            }
        }
    }
    if plan.moving > 0.0 && plan.moving < 1.0 && !covered {
        pose.mix(gait, bones, plan.moving, plan.moving);
    }
    for layer in plan.acts.iter().flatten() {
        rig.pose(layer.clip, layer.seconds, other);
        let lower = if layer.clip == Clip::Death { layer.weight } else { layer.weight * (1.0 - plan.moving) };
        pose.mix(other, bones, layer.weight, lower);
    }
    rig.skeleton.globals(pose, out);
    pose.lift
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::rig::tests::mannequin_rig;

    const TIMING: Timing = Timing { seconds: [2.5, 1.3, 0.9, 0.4, 0.5, 2.4], walk: 1.0, run: 5.0, strike: 0.6 };
    const DT: f32 = 1.0 / 60.0;
    const SWING: Swinging = Swinging { started: 40, windup: 8, backswing: 6 };
    const FRAMES: u32 = 4;

    fn go(motion: &mut Motion, seconds: f32, speed: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            motion.advance(&Step { dt: DT, walked: speed * DT, speed, scale: 1.0, since: 1.0 }, &TIMING);
        }
    }

    fn show(motion: &mut Motion, tick: u32, swinging: Option<Swinging>, casting: Option<Casting>) {
        motion.follow(tick, swinging, casting, false, &TIMING);
        for frame in 1..=FRAMES {
            motion.advance(&Step { dt: TICK_S / FRAMES as f32, walked: 0.0, speed: 0.0, scale: 1.0, since: frame as f32 / FRAMES as f32 }, &TIMING);
        }
    }

    fn swing_at(tick: u32, swing: Swinging) -> Option<Swinging> {
        (swing.started + 1..swing.started + 1 + swing.windup + swing.backswing).contains(&tick).then_some(swing)
    }

    fn attack_seconds(motion: &Motion) -> Option<f32> {
        motion.plan(&TIMING).acts[1].filter(|layer| layer.clip == Clip::Attack).map(|layer| layer.seconds)
    }

    #[test]
    fn the_walk_covers_exactly_the_ground_the_unit_covers() {
        let mut motion = Motion::new(0, true);
        let start = motion.phase;
        go(&mut motion, 1.0, 1.0);
        let cycles = motion.phase - start;
        assert!((cycles - 1.0 / 1.3).abs() < 1e-3, "one cell at one cell per second is one part of the {} cell stride, not {cycles}", 1.3);
        let mut big = Motion::new(0, true);
        for _ in 0..60 {
            big.advance(&Step { dt: DT, walked: DT, speed: 1.0, scale: 2.0, since: 1.0 }, &TIMING);
        }
        assert!((big.phase - start - 0.5 / 1.3).abs() < 1e-3, "a model twice as large steps half as often");
        let stood = motion.phase;
        go(&mut motion, 1.0, 0.0);
        assert_eq!(motion.phase, stood);
    }

    #[test]
    fn fast_units_run_slow_ones_walk_and_the_edge_does_not_flicker() {
        assert!(!runs(1.5, 1.0, 5.0, false));
        assert!(runs(4.0, 1.0, 5.0, false));
        let middle = 5.0_f32.sqrt();
        assert!(!runs(middle, 1.0, 5.0, false) && runs(middle, 1.0, 5.0, true));
    }

    #[test]
    fn standing_and_walking_blend_over_the_blend_time() {
        let mut motion = Motion::new(0, true);
        go(&mut motion, BLEND_S / 2.0, 1.0);
        let half = motion.plan(&TIMING).moving;
        assert!(half > 0.3 && half < 0.75, "{half}");
        go(&mut motion, BLEND_S, 1.0);
        assert_eq!(motion.plan(&TIMING).moving, 1.0);
    }

    #[test]
    fn an_army_does_not_stand_in_step() {
        let phases: Vec<f32> = (100..110).map(|id| Motion::new(id, true).idle).collect();
        for (at, a) in phases.iter().enumerate() {
            for b in &phases[at + 1..] {
                let apart = (a - b).abs();
                assert!(apart.min(1.0 - apart) > 0.03, "{phases:?}");
            }
        }
    }

    #[test]
    fn the_strike_pose_lands_on_the_release_of_the_attack() {
        assert_eq!(swing_share(0.0, 0.5, 0.4, 0.6), 0.0);
        assert!((swing_share(0.5, 0.5, 0.4, 0.6) - 0.6).abs() < 1e-6);
        assert!((swing_share(0.9, 0.5, 0.4, 0.6) - 1.0).abs() < 1e-6);
        let mut motion = Motion::new(0, true);
        let release = SWING.started + SWING.windup;
        let mut before = 0.0;
        for tick in SWING.started + 1..=release {
            show(&mut motion, tick, swing_at(tick, SWING), None);
            let at = attack_seconds(&motion).expect("the unit swings");
            assert!(at > before, "tick {tick}: {at} after {before}");
            before = at;
        }
        let strike = TIMING.strike * TIMING.of(Clip::Attack);
        assert!((before - strike).abs() < 1e-3, "{before} against {strike}");
    }

    #[test]
    fn a_swing_seen_late_is_shown_where_the_engine_has_it_and_a_stalled_engine_holds_it() {
        let mut motion = Motion::new(0, true);
        show(&mut motion, SWING.started + 5, Some(SWING), None);
        let at = attack_seconds(&motion).expect("the unit swings");
        assert!((at - 5.0 / 8.0 * TIMING.strike * TIMING.of(Clip::Attack)).abs() < 1e-3, "{at}");
        go(&mut motion, 1.0, 0.0);
        assert_eq!(attack_seconds(&motion), Some(at));
    }

    #[test]
    fn a_cancelled_swing_stops_and_a_released_one_follows_through() {
        for (seen, swings_on) in [(3, false), (SWING.windup, true)] {
            let instant = Swinging { backswing: 0, ..SWING };
            let mut motion = Motion::new(0, true);
            for tick in SWING.started + 1..=SWING.started + seen {
                show(&mut motion, tick, Some(instant), None);
            }
            motion.follow(SWING.started + seen + 1, None, None, false, &TIMING);
            go(&mut motion, BLEND_S - DT, 0.0);
            assert_eq!(motion.act.is_some_and(|playing| !playing.leaving), swings_on, "after {seen} ticks");
            go(&mut motion, SHORTEST_BACK_S + BLEND_S, 0.0);
            assert!(!motion.acting());
        }
    }

    #[test]
    fn every_swing_of_the_engine_is_one_swing_on_screen_though_its_speed_changes() {
        let mut motion = Motion::new(0, true);
        let mut begun = 0;
        for tick in 41..41 + 3 * 20 {
            let quickened = u32::from(tick % 20 > 5);
            let swing = Swinging { started: 40 + (tick - 41) / 20 * 20 + quickened, windup: 8 - quickened, backswing: 6 };
            let before = motion.act.and_then(|playing| playing.deed);
            show(&mut motion, tick, swing_at(tick, swing), None);
            begun += u32::from(before.is_none() && motion.act.is_some_and(|playing| playing.deed.is_some()));
        }
        assert_eq!(begun, 3);
    }

    #[test]
    fn a_swing_on_the_move_keeps_going_until_the_engine_ends_it() {
        let mut motion = Motion::new(0, true);
        motion.follow(SWING.started + 3, Some(SWING), None, false, &TIMING);
        go(&mut motion, 0.5, 2.0);
        assert!(motion.act.is_some_and(|playing| !playing.leaving && playing.weight == 1.0));
        motion.follow(SWING.started + 4, None, None, false, &TIMING);
        go(&mut motion, BLEND_S + DT, 2.0);
        assert!(!motion.acting());
    }

    #[test]
    fn a_channel_holds_its_pose_until_the_engine_ends_it() {
        let channel = Casting { started: 10, ticks: 160, channelled: true };
        let mut motion = Motion::new(0, true);
        for tick in 11..90 {
            show(&mut motion, tick, None, Some(channel));
        }
        let held = motion.plan(&TIMING).acts[1].expect("still channelling");
        assert!(held.clip == Clip::Cast && held.weight == 1.0 && held.seconds > 0.15 && held.seconds < 0.35, "{held:?}");
        motion.follow(90, None, None, false, &TIMING);
        go(&mut motion, BLEND_S + DT, 0.0);
        assert!(!motion.acting());
    }

    #[test]
    fn a_cast_raises_the_hands_when_the_spell_leaves_and_an_instant_one_plays_from_its_cue() {
        let cast = Casting { started: 10, ticks: 5, channelled: false };
        let mut motion = Motion::new(0, true);
        for tick in 11..=15 {
            show(&mut motion, tick, None, Some(cast));
        }
        let raised = motion.plan(&TIMING).acts[1].expect("casting");
        assert!((raised.seconds - CAST_RAISED * TIMING.of(Clip::Cast)).abs() < 1e-3, "{raised:?}");
        let mut quick = Motion::new(0, true);
        quick.follow(20, None, None, true, &TIMING);
        go(&mut quick, 0.2, 0.0);
        let layer = quick.plan(&TIMING).acts[1].expect("casting");
        assert!(layer.clip == Clip::Cast && (layer.seconds - 0.2).abs() < 1e-3, "{layer:?}");
        quick.follow(24, None, None, false, &TIMING);
        assert!(quick.act.is_some_and(|playing| !playing.leaving));
    }

    #[test]
    fn death_holds_its_last_pose_and_nothing_interrupts_it() {
        let mut motion = Motion::new(0, true);
        motion.die();
        go(&mut motion, 10.0, 0.0);
        motion.follow(SWING.started + 1, Some(SWING), None, true, &TIMING);
        go(&mut motion, 1.0, 0.0);
        let layer = motion.plan(&TIMING).acts[1].expect("dead");
        assert_eq!((layer.clip, layer.seconds, layer.weight), (Clip::Death, TIMING.of(Clip::Death), 1.0));
        assert!(!buried(LINGER_S) && buried(LINGER_S + SINK_S));
        assert_eq!((sunk(1.0, 2.0), sunk(LINGER_S + SINK_S, 2.0)), (0.0, 2.0));
    }

    #[test]
    fn a_new_unit_grows_to_its_size_and_an_old_one_has_it() {
        let mut motion = Motion::new(0, false);
        assert!(motion.grown() < 0.5);
        go(&mut motion, RISE_S + DT, 0.0);
        assert_eq!(motion.grown(), 1.0);
        assert_eq!(Motion::new(0, true).grown(), 1.0);
    }

    #[test]
    fn a_model_without_clips_bobs_recoils_and_topples_and_a_tower_does_not_walk() {
        let mut motion = Motion::new(0, true);
        go(&mut motion, 0.5, 1.0);
        assert!(motion.sway(2.0, false).turn.angle_between(Quat::IDENTITY) > 0.1);
        assert_eq!(motion.sway(2.0, true), Sway { offset: Vec3::ZERO, turn: Quat::IDENTITY, scale: Vec3::ONE });
        assert!(recoil(0.35, 0.5, 0.4) < -0.3 && recoil(0.5, 0.5, 0.4) > 0.99 && recoil(0.9, 0.5, 0.4) < 0.01);
        motion.die();
        go(&mut motion, 2.0, 0.0);
        let head = motion.sway(2.0, false).turn * Vec3::Y;
        assert!(head.y < 0.2, "{head}");
        assert!(motion.sway(2.0, true).offset.y < -1.0);
    }

    #[test]
    fn far_and_crowded_units_are_posed_less_often_but_a_swing_stays_smooth() {
        assert_eq!(stride(120.0, 20, false), 1);
        assert_eq!(stride(60.0, 20, false), 2);
        assert!(stride(30.0, 200, false) > stride(30.0, 20, false));
        assert_eq!(stride(30.0, 200, true), 2);
    }

    #[test]
    fn the_eye_sees_what_is_before_it_and_what_leans_into_view() {
        let eye = Eye { view: Transform::from_xyz(0.0, 0.0, 10.0), half: (0.6, 0.6) };
        assert!(eye.sees(Vec3::ZERO, 1.0, Vec3::ZERO));
        assert!(!eye.sees(Vec3::new(0.0, 0.0, 20.0), 1.0, Vec3::ZERO));
        assert!(!eye.sees(Vec3::new(12.0, 0.0, 0.0), 1.0, Vec3::ZERO));
        assert!(eye.sees(Vec3::new(7.5, 0.0, 0.0), 1.0, Vec3::ZERO));
    }

    #[test]
    fn the_eye_sees_the_shadow_of_what_stands_beside_the_view() {
        let eye = Eye { view: Transform::from_xyz(0.0, 0.0, 10.0), half: (0.6, 0.6) };
        for beside in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
            assert!(!eye.sees(beside * 12.0, 1.0, beside * 6.0), "the shadow of a unit at {beside} falls away from the view");
            assert!(eye.sees(beside * 12.0, 1.0, beside * -6.0), "the shadow of a unit at {beside} falls into the view");
        }
    }

    #[test]
    fn a_composed_swing_moves_the_arm_and_leaves_walking_legs_alone() {
        let rig = mannequin_rig(1.0);
        let plan = Plan { idle: 0.0, walk: 0.3, run: 0.2, moving: 1.0, running: 0.0, acts: [None, None] };
        let swing = Plan { acts: [None, Some(Layer { clip: Clip::Attack, seconds: 0.2, weight: 1.0 })], ..plan };
        let (mut scratch, mut walking, mut swinging) = (Scratch::default(), Vec::new(), Vec::new());
        let lift = compose(&rig, &plan, &mut scratch, &mut walking);
        assert_eq!(compose(&rig, &swing, &mut scratch, &mut swinging), lift);
        let (hand, foot) = (rig.skeleton.find("RightHand").unwrap(), rig.skeleton.find("LeftFoot").unwrap());
        assert!(walking[hand].translation.distance(swinging[hand].translation) > 0.05);
        assert!(walking[foot].translation.distance(swinging[foot].translation) < 1e-5);
    }
}
