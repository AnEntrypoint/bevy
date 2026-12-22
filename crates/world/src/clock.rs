pub const TICKS_PER_SECOND: u32 = 16;
pub const TICK_MS: f64 = 1000.0 / TICKS_PER_SECOND as f64;
pub const SHADER_PERIOD_TICKS: u64 = TICKS_PER_SECOND as u64 * 4 * 3600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldClock {
    pub seed: u64,
    pub tick: u64,
}

impl WorldClock {
    pub fn seconds(&self) -> f64 {
        self.tick as f64 / f64::from(TICKS_PER_SECOND)
    }

    pub fn wrapped_seconds(&self, fraction: f64) -> f64 {
        ((self.tick % SHADER_PERIOD_TICKS) as f64 + fraction) / f64::from(TICKS_PER_SECOND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_clock_wraps_after_four_hours() {
        let late = WorldClock { seed: 1, tick: SHADER_PERIOD_TICKS * 3 + 8 };
        assert_eq!(late.wrapped_seconds(0.0), 0.5);
        assert_eq!(late.wrapped_seconds(0.5), 0.53125);
    }
}
