use crate::clock::{SHADER_PERIOD_TICKS, TICKS_PER_SECOND, WorldClock};
use crate::place::Place;
use crate::tide::turn;
use crate::weather::Front;
use crate::wind::{FULL_MPS, field};
use std::f64::consts::TAU;

pub const WGSL: &str = include_str!("wgsl/sway.wgsl");

pub const RATE: f64 = 1.3;
pub const LEAN: f64 = 0.22;
pub const LEAN_MAX: f64 = 0.5;
pub const SWING: f64 = 0.45;
pub const CROSS: f64 = 0.3;
pub const CROSS_PHASE: f64 = 1.7;
pub const STIFFNESS_MIN: f64 = 0.05;
pub const CYCLES_MAX: u32 = 16_000;

pub fn cycles(stiffness: f32) -> [u32; 2] {
    let period_s = SHADER_PERIOD_TICKS as f64 / f64::from(TICKS_PER_SECOND);
    let along = RATE * libm::sqrt(f64::from(stiffness).max(STIFFNESS_MIN)) * period_s / TAU;
    [along, along * 0.8].map(|count| (libm::round(count) as u32).clamp(1, CYCLES_MAX))
}

pub fn bend(clock: WorldClock, fraction: f64, front: Front, place: Place, phase: f32, stiffness: f32) -> [f64; 2] {
    let [u, v] = field(clock, fraction, front, place);
    let speed = libm::sqrt(u * u + v * v);
    if speed <= 0.0 {
        return [0.0, 0.0];
    }
    let direction = [u / speed, v / speed];
    let push = speed / FULL_MPS;
    let lean = LEAN * push * push / f64::from(stiffness).max(STIFFNESS_MIN);
    let lean = lean / (1.0 + lean / LEAN_MAX);
    let [along, cross] = cycles(stiffness).map(|count| TAU * turn(u64::from(count), clock, fraction));
    let forward = lean * (1.0 + SWING * libm::sin(along + f64::from(phase)));
    let sideways = lean * CROSS * libm::sin(cross + f64::from(phase) * CROSS_PHASE);
    [direction[0] * forward - direction[1] * sideways, direction[1] * forward + direction[0] * sideways]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wind::tests::{constant, parse_wgsl};

    const PLACE: Place = Place { face: 0, u: 40_000_000, v: 12_000_000 };

    fn length(bend: [f64; 2]) -> f64 {
        (bend[0] * bend[0] + bend[1] * bend[1]).sqrt()
    }

    #[test]
    fn the_shader_twin_parses_and_holds_the_same_constants() {
        parse_wgsl(&format!("{}{WGSL}", include_str!("wgsl/field.wgsl")), "");
        for (name, value) in [("LEAN", LEAN), ("LEAN_MAX", LEAN_MAX), ("SWING", SWING), ("CROSS", CROSS), ("CROSS_PHASE", CROSS_PHASE), ("STIFFNESS_MIN", STIFFNESS_MIN), ("FULL_MPS", FULL_MPS)] {
            assert_eq!(constant(WGSL, &format!("SWAY_{name}")), value, "{name}");
        }
        assert!(u64::from(CYCLES_MAX) * SHADER_PERIOD_TICKS < 1 << 32, "the shader multiplies cycles by a wrapped tick in 32 bits");
    }

    #[test]
    fn a_stiff_plant_bends_less_and_no_plant_folds_over() {
        for tick in (0..4000).step_by(37) {
            let clock = WorldClock { seed: 5, tick };
            let (reed, trunk) = (length(bend(clock, 0.0, Front::steady(3), PLACE, 0.4, 0.3)), length(bend(clock, 0.0, Front::steady(3), PLACE, 0.4, 6.0)));
            assert!(trunk < reed, "tick {tick}: {trunk} against {reed}");
            assert!(reed < LEAN_MAX * (1.0 + SWING + CROSS));
        }
    }

    #[test]
    fn the_motion_stays_smooth_where_the_shader_clock_wraps() {
        let around = |tick: u64| bend(WorldClock { seed: 5, tick }, 0.0, Front::default(), PLACE, 1.1, 1.0);
        let step = |tick: u64| {
            let (a, b) = (around(tick), around(tick + 1));
            length([a[0] - b[0], a[1] - b[1]])
        };
        let usual = (1000..1200).map(step).fold(0.0, f64::max);
        let wrap = (SHADER_PERIOD_TICKS - 3..SHADER_PERIOD_TICKS + 3).map(step).fold(0.0, f64::max);
        assert!(usual > 0.0 && wrap < usual * 2.0, "{wrap} at the wrap against {usual}");
    }
}
