const SHORE_CORE_SHARE: f32 = 0.7;
const SHORE_RIM_SHARE: f32 = 0.94;
const SHORE_CUT_SHARE: f32 = 0.96;
const SHORE_EDGE_SHARE: f32 = 0.98;
const SHORE_FAR_SIDE_M: f32 = -500.0;
const SHORE_AIR_TO_WATER: f32 = 0.7502;
const SHORE_LEAST_FALL: f32 = 0.3;
const SHORE_BENT_DEPTH_M: f32 = 3.0;
const SHORE_SHIFT_MOST: f32 = 0.05;
const SHORE_DAMP: vec3<f32> = vec3<f32>(0.72, 0.71, 0.70);
const SHORE_FOAM: vec3<f32> = vec3<f32>(0.93, 0.965, 0.985);

struct ShoreSample {
  weight: f32,
  depth: f32,
  slope: vec2<f32>,
  cover: f32,
  relief: f32,
  light: f32,
  below: f32,
}

fn shore_none() -> ShoreSample {
  return ShoreSample(0.0, 0.0, vec2<f32>(0.0), 0.0, 1.0, 1.0, 0.0);
}

fn shore_weight(reach: f32) -> f32 {
  return (1.0 - smoothstep(SHORE_CORE_SHARE, SHORE_RIM_SHARE, reach)) * shore.strength;
}

fn shore_slope(far_slope: vec2<f32>, charts: SeaCharts, rel: vec3<f32>, basis: TangentBasis, shored: ShoreSample) -> vec2<f32> {
  if (shored.weight <= 0.0) {
    return far_slope;
  }
  let ripples = wave_slope(charts, rel, basis, 3, SEA_OCTAVES) * (smoothstep(0.02, 0.9, shored.depth) * 0.85);
  return mix(far_slope, shored.slope + ripples, shored.weight);
}

fn scene_from_display(display: vec3<f32>) -> vec3<f32> {
  let y = min(pow(max(display, vec3<f32>(0.0)), vec3<f32>(2.2)), vec3<f32>(0.99));
  let a = vec3<f32>(ACES_FILMIC_A) - y * ACES_FILMIC_C;
  let b = vec3<f32>(ACES_FILMIC_B) - y * ACES_FILMIC_D;
  return (sqrt(b * b + a * y * (4.0 * ACES_FILMIC_E)) - b) / (a * 2.0);
}

fn shore_ground(seen: vec3<f32>, shored: ShoreSample) -> vec3<f32> {
  let far_ground = seen * 0.40;
  if (shored.weight <= 0.0) {
    return far_ground;
  }
  let film = scene_from_display(seen * SHORE_DAMP);
  let near_ground = mix(film, seen * 0.46, smoothstep(0.0, 1.6, shored.depth)) * shored.light;
  return mix(far_ground, near_ground, shored.weight);
}

fn shore_mirror(fresnel: f32, share: f32, shored: ShoreSample) -> f32 {
  return fresnel * mix(share, max(share, 0.55), shored.weight);
}

fn shore_floor_seen(ray: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, depth: f32) -> vec3<f32> {
  let bent = refract(ray, normal, SHORE_AIR_TO_WATER);
  return bent * (depth / max(-dot(bent, up), SHORE_LEAST_FALL));
}

fn shore_refracted(far_shift: vec2<f32>, rel: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, shored: ShoreSample) -> vec2<f32> {
  if (shored.weight <= 0.0) {
    return far_shift;
  }
  let ray = normalize(rel);
  let depth = min(shored.depth, SHORE_BENT_DEPTH_M);
  let place = rel + water.camera_in_render;
  let rippled = view.clip_from_world * vec4<f32>(place + shore_floor_seen(ray, normal, up, depth), 1.0);
  let calm = view.clip_from_world * vec4<f32>(place + shore_floor_seen(ray, up, up, depth), 1.0);
  var shift = vec2<f32>(0.0);
  if (min(rippled.w, calm.w) > 0.05) {
    shift = (rippled.xy / rippled.w - calm.xy / calm.w) * vec2<f32>(0.5, -0.5);
    shift = shift / (1.0 + length(shift) / SHORE_SHIFT_MOST);
  }
  return mix(far_shift, shift, shored.weight);
}

fn shore_foam(color: vec3<f32>, shored: ShoreSample, n_o_l: f32) -> vec3<f32> {
  return mix(color, SHORE_FOAM * ((n_o_l * 0.5 + 0.4) * shored.relief), shored.cover * shored.weight);
}
