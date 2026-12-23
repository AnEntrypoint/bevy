use crate::planet_shore::ShoreTouch;
use bevy::math::Vec3;
use jayzee_world::bodies::turn::{dot, length, scaled, sub, unit};
use jayzee_world::bodies::{Drawn, Id, Mode, spot_of};

pub const WETNESS_STEPS: u8 = 8;
pub const TOUCHES_PER_FRAME: usize = 6;
const DRIES_S: f64 = 90.0;
const WAKE_EVERY_S: f64 = 0.125;
const MARK_EVERY_S: f64 = 0.25;
const WAKE_LEAST_M_S: f64 = 0.12;
const PLUNGE_LEAST_M_S: f64 = 0.5;
const MARK_LEAST_M_S: f64 = 0.05;
const MARK_LEAST_WET: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dampness {
    wet: f64,
    was_afloat: bool,
    until_wake_s: f64,
    until_mark_s: f64,
    has_marked_rest: bool,
}

pub fn is_in_water(mode: Mode) -> bool {
    matches!(mode, Mode::Afloat | Mode::Moored)
}

impl Dampness {
    pub fn new(id: Id, mode: Mode) -> Dampness {
        let phase = f64::from(id.0.wrapping_mul(0x9e37_79b1) >> 24) / 256.0;
        let afloat = is_in_water(mode);
        Dampness { wet: f64::from(u8::from(afloat)), was_afloat: afloat, until_wake_s: phase * WAKE_EVERY_S, until_mark_s: phase * MARK_EVERY_S, has_marked_rest: true }
    }

    pub fn step(&self) -> u8 {
        (self.wet * f64::from(WETNESS_STEPS - 1) + 0.5) as u8
    }

    pub fn is_dry(&self) -> bool {
        self.wet <= 0.0
    }

    pub fn dry(&mut self, seconds: f64) {
        self.wet = (self.wet - seconds / DRIES_S).max(0.0);
    }

    pub fn follow(&mut self, drawn: &Drawn, seconds: f64) -> Option<ShoreTouch> {
        self.until_wake_s = (self.until_wake_s - seconds).max(0.0);
        self.until_mark_s = (self.until_mark_s - seconds).max(0.0);
        let up = unit(drawn.motion.at);
        let rise = dot(drawn.motion.velocity, up);
        let level = sub(drawn.motion.velocity, scaled(up, rise));
        let place = spot_of(drawn.motion.at).place;
        let radius = (drawn.kind.reach_m() * 0.6) as f32;
        if is_in_water(drawn.mode) {
            let plunged = !std::mem::replace(&mut self.was_afloat, true);
            (self.wet, self.has_marked_rest) = (1.0, false);
            if plunged && rise.abs() + length(level) > PLUNGE_LEAST_M_S {
                self.until_wake_s = WAKE_EVERY_S;
                return Some(ShoreTouch::splash(place, radius, (rise.abs() + 0.5 * length(level)) as f32));
            }
            if self.until_wake_s <= 0.0 && length(level) > WAKE_LEAST_M_S {
                self.until_wake_s = WAKE_EVERY_S;
                let [x, y, z] = level.map(|m| m as f32);
                return Some(ShoreTouch::wade(place, radius, Vec3::new(x, y, z)));
            }
            return None;
        }
        self.was_afloat = false;
        self.dry(seconds);
        let rolls = drawn.mode == Mode::Ashore && length(level) > MARK_LEAST_M_S && self.until_mark_s <= 0.0;
        let lands = drawn.mode == Mode::Rest && !self.has_marked_rest;
        if self.wet < MARK_LEAST_WET || !(rolls || lands) {
            return None;
        }
        self.has_marked_rest |= lands;
        self.until_mark_s = MARK_EVERY_S;
        Some(ShoreTouch::wet_mark(place, radius, self.wet as f32))
    }
}
