const SWAY_LEAN: f32 = 0.22;
const SWAY_LEAN_MAX: f32 = 0.5;
const SWAY_SWING: f32 = 0.45;
const SWAY_CROSS: f32 = 0.3;
const SWAY_CROSS_PHASE: f32 = 1.7;
const SWAY_STIFFNESS_MIN: f32 = 0.05;
const SWAY_FULL_MPS: f32 = 14.0;

fn sway_bend(wind: vec2<f32>, cycles: vec2<u32>, tick: u32, fraction: f32, phase: f32, stiffness: f32) -> vec2<f32> {
  let speed = length(wind);
  if (speed <= 0.0) {
    return vec2<f32>(0.0);
  }
  let direction = wind / speed;
  let push = speed / SWAY_FULL_MPS;
  let free = SWAY_LEAN * push * push / max(stiffness, SWAY_STIFFNESS_MIN);
  let lean = free / (1.0 + free / SWAY_LEAN_MAX);
  let forward = lean * (1.0 + SWAY_SWING * sin(FIELD_TAU * field_turn(cycles.x, tick, fraction) + phase));
  let sideways = lean * SWAY_CROSS * sin(FIELD_TAU * field_turn(cycles.y, tick, fraction) + phase * SWAY_CROSS_PHASE);
  return direction * forward + vec2<f32>(-direction.y, direction.x) * sideways;
}
