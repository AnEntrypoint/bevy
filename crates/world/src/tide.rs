use crate::clock::{SHADER_PERIOD_TICKS, WorldClock};
use std::f64::consts::TAU;

pub const WGSL: &str = concat!(include_str!("wgsl/field.wgsl"), include_str!("wgsl/tide.wgsl"));

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constituent {
    pub cycles: u64,
    pub amplitude_m: f64,
}

pub const CONSTITUENTS: [Constituent; 2] = [Constituent { cycles: 4, amplitude_m: 0.28 }, Constituent { cycles: 9, amplitude_m: 0.1 }];

pub fn turn(cycles: u64, clock: WorldClock, fraction: f64) -> f64 {
    let whole = (clock.tick % SHADER_PERIOD_TICKS) * cycles % SHADER_PERIOD_TICKS;
    (whole as f64 + cycles as f64 * fraction) / SHADER_PERIOD_TICKS as f64
}

pub fn level_m(clock: WorldClock, fraction: f64) -> f64 {
    CONSTITUENTS.iter().map(|part| part.amplitude_m * libm::sin(TAU * turn(part.cycles, clock, fraction))).sum()
}

pub fn level_mm(clock: WorldClock) -> i32 {
    libm::round(level_m(clock, 0.0) * 1000.0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wind::tests::{constant, parse_wgsl};

    fn at(tick: u64) -> WorldClock {
        WorldClock { seed: 3, tick }
    }

    #[test]
    fn the_shader_twin_parses_and_holds_the_same_constituents() {
        parse_wgsl(WGSL, "");
        for (part, name) in CONSTITUENTS.iter().zip(["LONG", "SHORT"]) {
            assert_eq!(constant(WGSL, &format!("TIDE_{name}_CYCLES")), part.cycles as f64);
            assert_eq!(constant(WGSL, &format!("TIDE_{name}_M")), part.amplitude_m);
        }
        assert_eq!(constant(WGSL, "FIELD_PERIOD_TICKS"), SHADER_PERIOD_TICKS as f64);
    }

    #[test]
    fn the_level_starts_at_zero_moves_slowly_and_repeats_with_the_shader_clock() {
        assert_eq!(level_mm(at(0)), 0);
        let levels: Vec<i32> = (0..=SHADER_PERIOD_TICKS).step_by(16).map(|tick| level_mm(at(tick))).collect();
        assert!(levels.windows(2).all(|pair| (pair[1] - pair[0]).abs() <= 2), "the tide moves faster than 2 mm in a second");
        let (low, high) = (levels.iter().min().unwrap(), levels.iter().max().unwrap());
        assert!(*low < -250 && *high > 250, "the tide only reaches {low} to {high} mm");
        for tick in [1, 777, 100_003] {
            assert_eq!(level_mm(at(tick)), level_mm(at(tick + SHADER_PERIOD_TICKS * 5)));
        }
    }

    #[test]
    fn a_fraction_of_a_tick_lies_between_its_neighbours() {
        let (before, middle, after) = (level_m(at(500), 0.0), level_m(at(500), 0.5), level_m(at(501), 0.0));
        assert!(before < middle && middle < after, "{before} {middle} {after}");
    }
}
