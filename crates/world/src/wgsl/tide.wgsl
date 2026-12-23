const TIDE_LONG_CYCLES: u32 = 4u;
const TIDE_LONG_M: f32 = 0.28;
const TIDE_SHORT_CYCLES: u32 = 9u;
const TIDE_SHORT_M: f32 = 0.1;

fn tide_level(tick: u32, fraction: f32) -> f32 {
  return TIDE_LONG_M * sin(FIELD_TAU * field_turn(TIDE_LONG_CYCLES, tick, fraction))
    + TIDE_SHORT_M * sin(FIELD_TAU * field_turn(TIDE_SHORT_CYCLES, tick, fraction));
}
