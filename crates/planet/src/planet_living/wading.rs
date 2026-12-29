use crate::planet_shore::ShoreTouch;
use bevy::math::{DVec3, Vec3};
use jayzee_world::place::Place;
use std::f32::consts::PI;

const WADE_EVERY_MS: f64 = 60.0;
const WADE_LEAST_MPS: f64 = 0.2;
const WADE_DEEPEST_MM: i32 = 1_600;
const STEP_DEEPEST_MM: i32 = 450;
const BODY_RADIUS_M: f32 = 0.4;
const FOOT_RADIUS_M: f32 = 0.13;
const STEP_RADIUS_M: f32 = 0.3;
const STEP_FOAM: f32 = 0.9;
const WAKE_PUSH: f32 = 0.35;
const WAKE_CARRY: f32 = 0.6;
const WAKE_FOAM_MOST: f32 = 0.85;
const WAKE_FOAM_FULL_MPS: f32 = 2.2;
const PLUNGE_RADIUS_M: f32 = 0.38;
const PLUNGE_LEAST_MPS: f64 = 1.2;
const FOOTFALL_MPS: f64 = 0.7;
const DRIES_MS: f64 = 9_000.0;
const SPEED_MOST_MPS: f64 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct Footing {
    pub place: Place,
    pub world: DVec3,
    pub up: DVec3,
    pub depth_mm: i32,
    pub phase: f32,
    pub grounded: bool,
}

#[derive(Clone, Copy, Debug)]
struct Before {
    at_ms: f64,
    world: DVec3,
    depth_mm: i32,
    half_cycle: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Wader {
    before: Option<Before>,
    waded_ms: Option<f64>,
    wet_ms: Option<f64>,
}

impl Wader {
    pub fn step(&mut self, now_ms: f64, footing: &Footing) -> Vec<ShoreTouch> {
        let half_cycle = (footing.phase / PI) as i32;
        let before = self.before.replace(Before { at_ms: now_ms, world: footing.world, depth_mm: footing.depth_mm, half_cycle });
        let Some(before) = before.filter(|before| now_ms > before.at_ms) else { return Vec::new() };
        let velocity = (footing.world - before.world) / ((now_ms - before.at_ms) / 1000.0);
        if velocity.length() > SPEED_MOST_MPS {
            return Vec::new();
        }
        let fall = -velocity.dot(footing.up);
        let level = velocity + footing.up * fall;
        let steps = footing.grounded && half_cycle != before.half_cycle && level.length() > WADE_LEAST_MPS;
        let mut touches = Vec::new();
        if footing.depth_mm > 0 {
            self.wet_ms = Some(now_ms);
            if before.depth_mm <= 0 && fall > PLUNGE_LEAST_MPS {
                touches.push(ShoreTouch::splash(footing.place, PLUNGE_RADIUS_M, fall as f32));
            } else if steps && footing.depth_mm < STEP_DEEPEST_MM {
                touches.push(ShoreTouch { foam: STEP_FOAM, ..ShoreTouch::splash(footing.place, STEP_RADIUS_M, (FOOTFALL_MPS + level.length() * 0.3) as f32) });
            }
            let due = self.waded_ms.is_none_or(|waded| now_ms - waded >= WADE_EVERY_MS);
            if due && footing.depth_mm < WADE_DEEPEST_MM && level.length() > WADE_LEAST_MPS {
                self.waded_ms = Some(now_ms);
                touches.push(wake(footing.place, level.as_vec3()));
            }
        } else if let Some(wet_ms) = self.wet_ms.filter(|_| steps) {
            let wet = 1.0 - (now_ms - wet_ms) / DRIES_MS;
            if wet > 0.0 {
                touches.push(ShoreTouch::wet_mark(footing.place, FOOT_RADIUS_M, wet as f32));
            }
        }
        touches
    }
}

fn wake(place: Place, velocity: Vec3) -> ShoreTouch {
    let speed = velocity.length();
    ShoreTouch {
        push_mps: speed * WAKE_PUSH,
        velocity: velocity * WAKE_CARRY,
        foam: (speed / WAKE_FOAM_FULL_MPS).min(1.0) * WAKE_FOAM_MOST,
        ..ShoreTouch::wade(place, BODY_RADIUS_M, velocity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(wader: &mut Wader, from_ms: f64, seconds: f64, mps: f64, depth_mm: i32) -> Vec<ShoreTouch> {
        (0..(seconds * 60.0) as i32)
            .flat_map(|frame| {
                let since = f64::from(frame) / 60.0;
                let phase = (since * 9.0).rem_euclid(std::f64::consts::TAU) as f32;
                let footing = Footing { place: Place { face: 1, u: 0, v: 0 }, world: DVec3::X * (since * mps), up: DVec3::Y, depth_mm, phase, grounded: true };
                wader.step(from_ms + since * 1000.0, &footing)
            })
            .collect()
    }

    #[test]
    fn wading_pushes_the_water_along_and_every_step_splashes() {
        let touches = walk(&mut Wader::default(), 0.0, 2.0, 1.5, 200);
        let waded = touches.iter().filter(|touch| touch.velocity.x > 0.0).count();
        let splashed = touches.iter().filter(|touch| touch.velocity == Vec3::ZERO && touch.foam > 0.0).count();
        assert!((20..=34).contains(&waded) && (4..=6).contains(&splashed), "{waded} {splashed}");
    }

    #[test]
    fn a_faster_wader_leaves_more_foam_behind() {
        let most = |mps: f64| walk(&mut Wader::default(), 0.0, 1.0, mps, 700).iter().map(|touch| touch.foam).fold(0.0, f32::max);
        assert!(most(0.5) > 0.1 && most(1.5) > 2.0 * most(0.5) && most(6.0) <= WAKE_FOAM_MOST, "{} {}", most(0.5), most(1.5));
    }

    #[test]
    fn a_still_dry_or_deep_walker_leaves_the_water_alone() {
        assert!(walk(&mut Wader::default(), 0.0, 2.0, 0.0, 200).is_empty());
        assert!(walk(&mut Wader::default(), 0.0, 2.0, 1.5, -10).is_empty());
        assert!(walk(&mut Wader::default(), 0.0, 2.0, 1.5, 1_700).is_empty());
    }

    #[test]
    fn wet_feet_leave_marks_that_fade_and_end() {
        let mut wader = Wader::default();
        walk(&mut wader, 0.0, 1.0, 1.5, 100);
        let marks: Vec<f32> = walk(&mut wader, 1_050.0, 12.0, 1.5, -200).iter().map(|touch| touch.wet).collect();
        assert!(marks.len() > 10 && marks.len() < 30 && marks.windows(2).all(|pair| pair[1] < pair[0]), "{marks:?}");
    }

    #[test]
    fn a_plunge_splashes_once_and_a_jump_across_the_map_does_not() {
        let mut wader = Wader::default();
        let at = |height: f64, depth_mm: i32| Footing { place: Place { face: 1, u: 0, v: 0 }, world: DVec3::Y * height, up: DVec3::Y, depth_mm, phase: 0.0, grounded: false };
        assert!(wader.step(0.0, &at(0.05, -50)).is_empty());
        let splash = wader.step(20.0, &at(-0.01, 10));
        assert_eq!(splash.len(), 1);
        assert!(splash[0].push_mps > 1.0 && splash[0].foam > 0.5);
        assert!(wader.step(40.0, &at(-0.07, 70)).is_empty());
        assert!(wader.step(60.0, &at(900.0, -50)).is_empty());
        assert!(wader.step(80.0, &at(-900.0, 10)).is_empty());
    }
}
