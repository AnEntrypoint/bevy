struct SeaPhase {
  angle: vec2<f32>,
  part: vec2<f32>,
  cell: vec2<i32>,
}

struct SeaCharts {
  face: vec3<u32>,
  weight: vec3<f32>,
}

const SEA_OCTAVES: i32 = 8;
const SEA_FREQ: f32 = 0.2;
const SEA_AMP_M: f32 = 0.6;
const SEA_OCTAVE_ANGLE: f32 = 1.57079633;
const SEA_FREQ_GAIN: f32 = 1.9;
const SEA_AMP_GAIN: f32 = 0.45;
const SEA_CHOPPY_TO_ONE: f32 = 0.3;
const SEA_CREST_SHARPNESS: f32 = 0.65;
const SEA_FREQ_LF: f32 = 0.16;
const SEA_FOAM_BROAD_SCALE: f32 = 0.7;
const SEA_FOAM_SCALE: f32 = 4.0;
const SEA_LF_PHASE: u32 = 8u;
const SEA_FOAM_PHASE: u32 = 10u;
const SEA_PHASES: u32 = 13u;
const SEA_SEAM_M: f32 = 24.0;
const SEA_SMALL_TURN: f32 = 0.1;
const SEA_HASH_X: u32 = 1597334673u;
const SEA_HASH_Y: u32 = 3812015801u;

fn sea_hash(cell: vec2<i32>) -> f32 {
  let q = bitcast<vec2<u32>>(cell) * vec2<u32>(SEA_HASH_X, SEA_HASH_Y);
  let n = (q.x ^ q.y) * SEA_HASH_X;
  return f32(n) * (1.0 / 4294967296.0);
}

fn sea_noise(p: vec2<f32>, cell: vec2<i32>) -> f32 {
  let base = floor(p);
  let i = vec2<i32>(base) + cell;
  let f0 = p - base;
  let f = f0 * f0 * (f0 * -2.0 + 3.0);
  return mix(
    mix(sea_hash(i), sea_hash(i + vec2<i32>(1, 0)), f.x),
    mix(sea_hash(i + vec2<i32>(0, 1)), sea_hash(i + vec2<i32>(1, 1)), f.x),
    f.y
  );
}

fn sea_octave(phase: SeaPhase, offset: vec2<f32>, choppy: f32) -> f32 {
  let uv = phase.angle + offset + sea_noise(phase.part + offset, phase.cell);
  let wv0 = 1.0 - abs(sin(uv));
  let wv = mix(wv0, abs(cos(uv)), wv0);
  return pow(1.0 - pow(wv.x * wv.y, SEA_CREST_SHARPNESS), choppy);
}

fn sea_height(face: u32, offset_m: vec2<f32>, o_start: i32, o_end: i32, amp0: f32, choppy0: f32) -> f32 {
  var freq = SEA_FREQ;
  var amp = amp0 * SEA_AMP_M;
  var choppy = choppy0;
  var h = 0.0;
  for (var i = 0; i < SEA_OCTAVES; i++) {
    if (i >= o_start && i < o_end) {
      let a = f32(i) * SEA_OCTAVE_ANGLE;
      let sa = sin(a);
      let ca = cos(a);
      let duv = vec2<f32>(ca * offset_m.x + sa * offset_m.y, ca * offset_m.y - sa * offset_m.x);
      h += sea_octave(sea_phase(face, u32(i)), duv * freq, choppy) * amp;
    }
    freq *= SEA_FREQ_GAIN;
    amp *= SEA_AMP_GAIN;
    choppy = mix(choppy, 1.0, SEA_CHOPPY_TO_ONE);
  }
  return h;
}

fn sea_height_lf(face: u32, offset_m: vec2<f32>, amp: f32, choppy: f32) -> f32 {
  let q = offset_m * SEA_FREQ_LF;
  let a = sea_octave(sea_phase(face, SEA_LF_PHASE), q, choppy);
  let b = sea_octave(sea_phase(face, SEA_LF_PHASE + 1u), q, choppy);
  return (a + b) * (amp * (SEA_AMP_M * 0.5));
}

fn sea_foam_patch(face: u32, offset_m: vec2<f32>, choppy: f32) -> f32 {
  let broad = sea_phase(face, SEA_FOAM_PHASE);
  let coarse = sea_octave(sea_phase(face, SEA_FOAM_PHASE + 1u), offset_m * SEA_FOAM_SCALE, choppy);
  let fine = sea_octave(sea_phase(face, SEA_FOAM_PHASE + 2u), offset_m * (SEA_FOAM_SCALE * 0.5), choppy * 0.7);
  return mix(sea_noise(broad.part + offset_m * SEA_FOAM_BROAD_SCALE, broad.cell), mix(coarse, fine, 0.4), 0.6);
}

fn sea_turn(across: vec2<f32>, along: vec2<f32>) -> vec2<f32> {
  let q = across / max(along, vec2<f32>(0.25));
  let q2 = q * q;
  let small = q * (1.0 - q2 * (1.0 / 3.0 - q2 * 0.2));
  return select(atan(q), small, abs(q) < vec2<f32>(SEA_SMALL_TURN));
}

fn sea_chart_offset(camera: vec3<f32>, offset: vec3<f32>, radius: f32) -> vec2<f32> {
  let across = offset.xy * camera.z - camera.xy * offset.z;
  let along = vec2<f32>(camera.z * (camera.z + offset.z)) + camera.xy * (camera.xy + offset.xy);
  return sea_turn(across, along) * radius;
}

fn sea_charts(position: vec3<f32>, radius: f32) -> SeaCharts {
  let reach = abs(position);
  var order = vec3<u32>(0u, 1u, 2u);
  if (reach[order.y] > reach[order.x]) {
    order = order.yxz;
  }
  if (reach[order.z] > reach[order.x]) {
    order = order.zyx;
  }
  let own = reach[order.x];
  let others = vec2<f32>(reach[order.y], reach[order.z]);
  let edge = radius * (own - others) / max(own + others, vec2<f32>(1e-6));
  let near = vec2<f32>(1.0) - smoothstep(vec2<f32>(0.0), vec2<f32>(SEA_SEAM_M), edge);
  let share = vec3<f32>(1.0, near);
  let below = vec3<u32>(
    select(0u, 1u, position[order.x] < 0.0),
    select(0u, 1u, position[order.y] < 0.0),
    select(0u, 1u, position[order.z] < 0.0)
  );
  return SeaCharts(order * 2u + below, share / sqrt(dot(share, share)));
}
