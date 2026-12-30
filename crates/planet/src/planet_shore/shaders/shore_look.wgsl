const SHORE_CORE_SHARE: f32 = 0.7;
const SHORE_RIM_SHARE: f32 = 0.94;
const SHORE_CUT_SHARE: f32 = 0.96;
const SHORE_EDGE_SHARE: f32 = 0.98;
const SHORE_FAR_SIDE_M: f32 = -500.0;
const SHORE_AIR_TO_WATER: f32 = 0.7502;
const SHORE_LEAST_FALL: f32 = 0.3;
const SHORE_BENT_DEPTH_M: f32 = 3.0;
const SHORE_SHIFT_MOST: f32 = 0.05;
const SHORE_STEEP_FROM: f32 = 0.08;
const SHORE_STEEP_FULL: f32 = 0.3;
const SHORE_STEEP_LOSS: f32 = 0.8;
const SHORE_DAMP: vec3<f32> = vec3<f32>(0.72, 0.71, 0.70);
const SHORE_SIGMA: vec3<f32> = vec3<f32>(1.9, 0.55, 0.45);
const SHORE_CLOUDY: f32 = 0.8;
const SHORE_BODY: vec3<f32> = vec3<f32>(0.03, 0.30, 0.38);
const SHORE_GLOW: vec3<f32> = vec3<f32>(0.10, 0.62, 0.50);
const SHORE_GLOW_M: f32 = 1.4;
const SHORE_FOOT: f32 = 0.45;
const SHORE_LIP_SHADE: f32 = 0.7;
const SHORE_FOAM_SHADE: vec3<f32> = vec3<f32>(0.70, 0.86, 0.92);
const SHORE_FOAM: vec3<f32> = vec3<f32>(0.93, 0.965, 0.985);

struct ShoreSample {
  weight: f32,
  depth: f32,
  slope: vec2<f32>,
  cover: f32,
  relief: f32,
  light: f32,
  below: f32,
  calm: f32,
  through: f32,
  chord: f32,
  tossed: f32,
  high: f32,
  under: f32,
}

fn shore_none() -> ShoreSample {
  return ShoreSample(0.0, 0.0, vec2<f32>(0.0), 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
}

fn shore_weight(reach: f32) -> f32 {
  return (1.0 - smoothstep(SHORE_CORE_SHARE, SHORE_RIM_SHARE, reach)) * shore.strength;
}

fn shore_slope(far_slope: vec2<f32>, charts: SeaCharts, rel: vec3<f32>, basis: TangentBasis, shored: ShoreSample) -> vec2<f32> {
  if (shored.weight <= 0.0) {
    return far_slope;
  }
  let share = smoothstep(0.02, 0.9, shored.depth) * 0.85 * (1.0 - shored.calm);
  var near = shored.slope;
  if (share > 0.0) {
    near += wave_slope(charts, rel, basis, 3, SEA_OCTAVES) * share;
  }
  return mix(far_slope, near, shored.weight);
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
  let steep = 1.0 - SHORE_STEEP_LOSS * smoothstep(SHORE_STEEP_FROM, SHORE_STEEP_FULL, length(shored.slope)) * shored.weight;
  return fresnel * steep * mix(share, max(share, 0.55), shored.weight);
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
  return mix(far_shift, shift * (1.0 - shored.tossed), shored.weight);
}

fn shore_glint(facing_sun: f32, sunlit: f32, shored: ShoreSample) -> f32 {
  return (0.35 * pow(facing_sun, 400.0) - 0.5 * pow(facing_sun, 64.0)) * sunlit * shored.weight;
}

fn shore_face(color: vec3<f32>, seen: vec3<f32>, sky: vec3<f32>, normal: vec3<f32>, to_eye: vec3<f32>, sun: vec3<f32>, shored: ShoreSample) -> vec3<f32> {
  let share = shored.through * shored.weight;
  if (share <= 0.0) {
    return color;
  }
#ifdef VEG_LIVING
  let ambient = air_ambient_share();
  let sunlit = air_sun_share();
#else
  let ambient = 1.0;
  let sunlit = 1.0;
#endif
  let shade = mix(1.0, SHORE_LIP_SHADE, shored.under);
  let mirrored = 0.02 + 0.98 * pow(1.0 - clamp(dot(normal, to_eye), 0.0, 1.0), 5.0);
  let kept = exp(-SHORE_SIGMA * shored.chord);
  let floor_seen = seen * 0.46 * kept * exp(-SHORE_CLOUDY * shored.chord);
  let body = SHORE_BODY * (vec3<f32>(1.0) - kept) * (mix(SHORE_FOOT, 1.0, shored.high) * ambient * shade);
  let into_sun = max(dot(-to_eye, sun), 0.0);
  let glow = SHORE_GLOW * (exp(-shored.chord / SHORE_GLOW_M) * shored.high * (0.35 + 0.65 * into_sun * into_sun) * sunlit);
  return mix(color, mix(floor_seen + body + glow, sky * (0.8 * shade), mirrored), share);
}

fn shore_foam(color: vec3<f32>, shored: ShoreSample, n_o_l: f32) -> vec3<f32> {
  let tint = mix(SHORE_FOAM_SHADE, vec3<f32>(1.0), clamp(shored.relief, 0.0, 1.0));
  return mix(color, SHORE_FOAM * tint * ((n_o_l * 0.5 + 0.4) * shored.relief), shored.cover * shored.weight);
}
