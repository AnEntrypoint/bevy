struct FieldPhase {
  part: vec3<f32>,
  cell: vec3<i32>,
}

const FIELD_PERIOD_TICKS: u32 = 230400u;
const FIELD_TAU: f32 = 6.283185307179586;

fn field_mix(ix: i32, iy: i32, salt: i32) -> u32 {
  var h = (bitcast<u32>(ix) * 0x27d4eb2du) ^ ((bitcast<u32>(iy) + 0x165667b1u) * 0x85ebca6bu) ^ ((bitcast<u32>(salt) + 0x61c88647u) * 0xc2b2ae35u);
  h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
  h = (h ^ (h >> 12u)) * 0x297a2d39u;
  return h ^ (h >> 15u);
}

fn field_hash(cell: vec3<i32>, salt: i32) -> f32 {
  return f32(field_mix(bitcast<i32>(field_mix(cell.x, cell.y, salt)), cell.z, salt)) / 4294967296.0;
}

fn field_sheet(cell: vec3<i32>, share: vec2<f32>, salt: i32) -> f32 {
  let low = mix(field_hash(cell, salt), field_hash(cell + vec3<i32>(1, 0, 0), salt), share.x);
  let high = mix(field_hash(cell + vec3<i32>(0, 1, 0), salt), field_hash(cell + vec3<i32>(1, 1, 0), salt), share.x);
  return mix(low, high, share.y);
}

fn field_noise(phase: FieldPhase, offset: vec3<f32>, salt: i32) -> f32 {
  let p = phase.part + offset;
  let base = floor(p);
  let cell = vec3<i32>(base) + phase.cell;
  let f = p - base;
  let s = f * f * (3.0 - 2.0 * f);
  return mix(field_sheet(cell, s.xy, salt), field_sheet(cell + vec3<i32>(0, 0, 1), s.xy, salt), s.z);
}

fn field_turn(cycles: u32, tick: u32, fraction: f32) -> f32 {
  return (f32((cycles * tick) % FIELD_PERIOD_TICKS) + f32(cycles) * fraction) / f32(FIELD_PERIOD_TICKS);
}
