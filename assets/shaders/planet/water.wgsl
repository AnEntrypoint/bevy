struct View {
  clip_from_world: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(24) var view_transmission_texture: texture_2d<f32>;
@group(0) @binding(25) var view_transmission_sampler: sampler;

struct SeaFace {
  phases: array<SeaPhase, 13>,
  axis_u: vec3<f32>,
  axis_v: vec3<f32>,
  axis_n: vec3<f32>,
  camera: vec3<f32>,
}

struct Water {
  origin_in_render: vec3<f32>,
  tide: f32,
  camera_in_render: vec3<f32>,
  sea_mean: f32,
  sun_dir: vec3<f32>,
  planet_radius: f32,
  cam_dir: vec3<f32>,
  amp: f32,
  choppy: f32,
  cam_alt: f32,
  foam: f32,
  haze_mul: f32,
  underwater: f32,
  viewport: vec2<f32>,
  exposure: f32,
  aces: f32,
  census_mode: f32,
  faces: array<SeaFace, 6>,
#ifdef VEG_LIVING
  air: PlanetAir,
#endif
}

@group(3) @binding(0) var<storage, read> water: Water;

const SLOPE_EPS_M: f32 = 0.25;
const SLOPE_EPS_LF_M: f32 = 1.25;
const MARCH_NEAR_M: f32 = 140.0;
const MARCH_STEPS: i32 = 5;
const MARCH_OCTAVES: i32 = 6;
const MARCH_FINE_M: f32 = 30.0;
const MARCH_REFINES: f32 = 4.0;
const MARCH_REFINE_FADE_M: f32 = 40.0;
const MARCH_LEAST_GAP_M: f32 = 0.001;
const MARCH_MISS_SHARE: f32 = 0.95;
const LAND_ABOVE_SEA_DISCARD_M: f32 = 1.0;
const SKY_ZENITH: vec3<f32> = vec3<f32>(0.15, 0.45, 0.95);
const SKY_HORIZON: vec3<f32> = vec3<f32>(0.55, 0.75, 1.00);
const DEEP_COLOR: vec3<f32> = vec3<f32>(0.04, 0.34, 0.52);
const ABSORPTION: vec3<f32> = vec3<f32>(0.09, 0.028, 0.012);
const FOAM_COLOR: vec3<f32> = vec3<f32>(0.95, 0.98, 1.0);

struct WaterVertexIn {
  @location(0) position: vec3<f32>,
  @location(1) dir: vec3<f32>,
  @location(2) land: vec2<f32>,
}

struct WaterVertexOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) land_height: f32,
  @location(1) dir: vec3<f32>,
  @location(2) rel: vec3<f32>,
}

@vertex
fn water_vertex(in: WaterVertexIn) -> WaterVertexOut {
  let render_position = in.position + water.origin_in_render + in.dir * water.tide;
  var out: WaterVertexOut;
  out.clip = view.clip_from_world * vec4<f32>(render_position, 1.0);
  out.land_height = in.land.x;
  out.dir = in.dir;
  out.rel = render_position - water.camera_in_render;
  return out;
}

fn sea_phase(face: u32, index: u32) -> SeaPhase {
  return water.faces[face].phases[index];
}

fn sea_slope_lf(face: u32, p: vec2<f32>) -> vec2<f32> {
  let lf = sea_height_lf(face, p, water.amp, water.choppy);
  return vec2<f32>(
    sea_height_lf(face, p + vec2<f32>(SLOPE_EPS_LF_M, 0.0), water.amp, water.choppy) - lf,
    sea_height_lf(face, p + vec2<f32>(0.0, SLOPE_EPS_LF_M), water.amp, water.choppy) - lf
  ) / SLOPE_EPS_LF_M;
}

fn sea_slope(face: u32, p: vec2<f32>, o0: i32, o1: i32) -> vec2<f32> {
  let h = sea_height(face, p, o0, o1, water.amp, water.choppy);
  let hx = sea_height(face, p + vec2<f32>(SLOPE_EPS_M, 0.0), o0, o1, water.amp, water.choppy);
  let hy = sea_height(face, p + vec2<f32>(0.0, SLOPE_EPS_M), o0, o1, water.amp, water.choppy);
  return vec2<f32>(hx - h, hy - h) / SLOPE_EPS_M;
}

fn wave_point(face: u32, rel: vec3<f32>) -> vec2<f32> {
  let offset = vec3<f32>(dot(rel, water.faces[face].axis_u), dot(rel, water.faces[face].axis_v), dot(rel, water.faces[face].axis_n)) / water.planet_radius;
  return sea_chart_offset(water.faces[face].camera, offset, water.planet_radius);
}

fn wave_height(charts: SeaCharts, rel: vec3<f32>) -> f32 {
  var height = 0.0;
  for (var i = 0; i < 3; i++) {
    if (charts.weight[i] > 0.0) {
      height += charts.weight[i] * (sea_height(charts.face[i], wave_point(charts.face[i], rel), 0, SEA_OCTAVES, water.amp, water.choppy) - water.sea_mean);
    }
  }
  return height;
}

fn march_height(charts: SeaCharts, rel: vec3<f32>) -> f32 {
  var height = 0.0;
  for (var i = 0; i < 3; i++) {
    if (charts.weight[i] > 0.0) {
      height += charts.weight[i] * (sea_height(charts.face[i], wave_point(charts.face[i], rel), 0, MARCH_OCTAVES, water.amp, water.choppy) - water.sea_mean);
    }
  }
  return height;
}

var<private> water_open_share: f32 = 1.0;

#ifdef VEG_LIVING
var<private> water_cloud_shade: f32 = -1.0;

fn cloud_shade(place: vec3<f32>) -> f32 {
  if (water_cloud_shade >= 0.0) {
    return water_cloud_shade;
  }
  return air_shade(place);
}
#endif

fn chart_slope_in_basis(face: u32, slope: vec2<f32>, basis: TangentBasis) -> vec2<f32> {
  let u = water.faces[face].axis_u;
  let v = water.faces[face].axis_v;
  let n = water.faces[face].axis_n;
  let at = vec3<f32>(dot(basis.uz, u), dot(basis.uz, v), dot(basis.uz, n));
  let gradient = slope.x * (at.z * u - at.x * n) / (at.x * at.x + at.z * at.z) + slope.y * (at.z * v - at.y * n) / (at.y * at.y + at.z * at.z);
  return vec2<f32>(dot(gradient, basis.ux), dot(gradient, basis.uy));
}

fn wave_slope(charts: SeaCharts, rel: vec3<f32>, basis: TangentBasis, o0: i32, o1: i32) -> vec2<f32> {
  var slope = vec2<f32>(0.0);
  for (var i = 0; i < 3; i++) {
    if (charts.weight[i] > 0.0) {
      slope += charts.weight[i] * chart_slope_in_basis(charts.face[i], sea_slope(charts.face[i], wave_point(charts.face[i], rel), o0, o1), basis);
    }
  }
  return slope;
}

fn wave_slope_lf(charts: SeaCharts, rel: vec3<f32>, basis: TangentBasis) -> vec2<f32> {
  var slope = vec2<f32>(0.0);
  for (var i = 0; i < 3; i++) {
    if (charts.weight[i] > 0.0) {
      slope += charts.weight[i] * chart_slope_in_basis(charts.face[i], sea_slope_lf(charts.face[i], wave_point(charts.face[i], rel)), basis);
    }
  }
  return slope;
}

fn wave_foam(charts: SeaCharts, rel: vec3<f32>) -> f32 {
  var foam = 0.0;
  for (var i = 0; i < 3; i++) {
    if (charts.weight[i] > 0.0) {
      foam += charts.weight[i] * charts.weight[i] * sea_foam_patch(charts.face[i], wave_point(charts.face[i], rel), water.choppy);
    }
  }
  return foam;
}

struct TangentBasis {
  ux: vec3<f32>,
  uy: vec3<f32>,
  uz: vec3<f32>,
}

fn tangent_basis(dir: vec3<f32>) -> TangentBasis {
  let uz = normalize(dir);
  let ux = normalize(cross(select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(uz.y) < 0.99), uz));
  return TangentBasis(ux, cross(uz, ux), uz);
}

fn water_normal(basis: TangentBasis, slope: vec2<f32>) -> vec3<f32> {
  return normalize(basis.uz - basis.ux * slope.x - basis.uy * slope.y);
}

const CENSUS_STEP_PX_M: f32 = 1.9;
const CENSUS_RANGE: f32 = 8.0;
const CENSUS_FIXED_POINT: f32 = 16777215.0;

fn census_value(mode: u32, p: vec2<f32>, basis: TangentBasis) -> f32 {
  switch mode {
    case 0u: { return sea_height(0u, p, 0, SEA_OCTAVES, water.amp, water.choppy); }
    case 1u: { return sea_height(0u, p, 2, 6, water.amp, water.choppy); }
    case 2u: { return sea_height_lf(0u, p, water.amp, water.choppy); }
    case 3u: { return sea_slope(0u, p, 0, SEA_OCTAVES).x; }
    case 4u: { return sea_slope(0u, p, 0, SEA_OCTAVES).y; }
    case 5u: { return sea_slope_lf(0u, p).x; }
    case 6u: { return sea_slope_lf(0u, p).y; }
    case 7u: { return dot(water_normal(basis, sea_slope(0u, p, 0, SEA_OCTAVES)), basis.ux); }
    case 8u: { return dot(water_normal(basis, sea_slope(0u, p, 0, SEA_OCTAVES)), basis.uy); }
    case 9u: { return dot(water_normal(basis, sea_slope(0u, p, 0, SEA_OCTAVES)), basis.uz); }
    case 10u: { return basis.ux.x; }
    case 11u: { return basis.ux.y; }
    case 12u: { return basis.ux.z; }
    case 13u: { return basis.uy.x; }
    case 14u: { return basis.uy.y; }
    default: { return basis.uy.z; }
  }
}

fn census_encode(value: f32) -> vec3<f32> {
  let fixed = floor(clamp((value + CENSUS_RANGE) / (2.0 * CENSUS_RANGE), 0.0, 1.0) * CENSUS_FIXED_POINT);
  let high = floor(fixed / 65536.0);
  let middle = floor((fixed - high * 65536.0) / 256.0);
  return vec3<f32>(high, middle, fixed - high * 65536.0 - middle * 256.0) / 255.0;
}

@fragment
fn water_census_fragment(in: WaterVertexOut) -> @location(0) vec4<f32> {
  let value = census_value(u32(water.census_mode), in.clip.xy * CENSUS_STEP_PX_M, tangent_basis(in.dir));
  return vec4<f32>(census_encode(value), 1.0);
}

@fragment
fn water_fragment(in: WaterVertexOut) -> @location(0) vec4<f32> {
  let land_height = in.land_height - water.tide;
  if (land_height > LAND_ABOVE_SEA_DISCARD_M) {
    discard;
  }
  let planet_r = water.planet_radius;
  let sun = water.sun_dir;
  let basis = tangent_basis(in.dir);
  let uz = basis.uz;
  let flat_dist = length(in.rel);
  let ray_dir = in.rel / max(flat_dist, 1e-4);
  let view_w = -ray_dir;
  let charts = sea_charts(water.cam_dir * (1.0 + water.cam_alt / planet_r) + in.rel / planet_r, planet_r);
  var color = vec3<f32>(0.0);

#ifdef VEG_LIVING
  if (water.cam_alt < water.tide && dot(in.rel, uz) > 0.0) {
    let waves = wave_slope(charts, in.rel, basis, 0, SEA_OCTAVES) * clamp(1.0 - flat_dist / 120.0, 0.0, 1.0);
    color = water_underside(in.rel, uz, water_normal(basis, waves), -land_height, 0.0);
  } else if (water.underwater > 0.5) {
#else
  if (water.underwater > 0.5) {
#endif
    let slope_w = wave_slope(charts, in.rel, basis, 0, SEA_OCTAVES);
    let wn = water_normal(basis, slope_w);
    let ndl = max(dot(wn, sun), 0.0);
    let depth_atten = exp(max(0.0, -water.cam_alt) * -0.0005);
    var wcol = vec3<f32>(0.005, 0.06, 0.18) + vec3<f32>(1.0, 0.6, 0.3) * (depth_atten * ndl * 0.4) + vec3<f32>(0.0, 0.02, 0.06) * length(slope_w);
    let snell = smoothstep(0.50, 0.82, abs(dot(view_w, wn)));
    wcol = mix(wcol, vec3<f32>(0.40, 0.60, 0.85) * (ndl * 0.9 + 0.5), snell * 0.85);
    wcol += vec3<f32>(1.0, 0.92, 0.70) * pow(max(dot(view_w, sun), 0.0), 180.0) * (snell * 0.6 + 0.4);
    color = aces_display(wcol);
  } else {
    let cam_uz = dot(water.cam_dir, uz);
    let dc = water.cam_dir - uz;
    let ray_h0 = water.cam_alt * cam_uz - planet_r * 0.5 * dot(dc, dc) - water.tide;
    let ray_dir_uz = dot(ray_dir, uz);
    var t_hit = flat_dist;
    var hit = in.rel;
    if (flat_dist <= MARCH_NEAR_M) {
      var t_min = 0.0;
      var t_max = flat_dist * 1.5;
      let step_t = t_max / f32(MARCH_STEPS);
      var gap_min = max(ray_h0, MARCH_LEAST_GAP_M);
      var gap_max = 0.0;
      var found = false;
      for (var i = 1; i < MARCH_STEPS + 1; i++) {
        let ti = step_t * f32(i);
        let gap = ray_h0 + ti * ray_dir_uz - march_height(charts, ray_dir * ti);
        if (gap < 0.0) {
          t_max = ti;
          gap_max = gap;
          found = true;
          break;
        }
        t_min = ti;
        gap_min = gap;
      }
      if (found) {
        let refine_n = i32(clamp(MARCH_REFINES - (flat_dist - MARCH_FINE_M) / MARCH_REFINE_FADE_M, 2.0, MARCH_REFINES));
        var moved = 0.0;
        for (var i = 0; i < refine_n; i++) {
          let t_mid = t_min + (t_max - t_min) * (gap_min / (gap_min - gap_max));
          let gap = ray_h0 + t_mid * ray_dir_uz - march_height(charts, ray_dir * t_mid);
          if (gap < 0.0) {
            t_max = t_mid;
            gap_max = gap;
            gap_min *= select(1.0, 0.5, moved < 0.0);
            moved = -1.0;
          } else {
            t_min = t_mid;
            gap_min = gap;
            gap_max *= select(1.0, 0.5, moved > 0.0);
            moved = 1.0;
          }
        }
        t_hit = t_min + (t_max - t_min) * (gap_min / (gap_min - gap_max));
      } else {
        t_hit = t_max * MARCH_MISS_SHARE;
      }
      hit = ray_dir * t_hit;
    }
    let near_fade = clamp(1.0 - t_hit / 120.0, 0.0, 1.0);
    let far_fade = clamp((t_hit - 30.0) / 60.0, 0.0, 1.0) * clamp(1.0 - t_hit / 300.0, 0.0, 1.0);
    let near_start = i32(clamp(2.0 - t_hit / 40.0, 0.0, 2.0));
    let near_end = i32(clamp(8.0 - t_hit / 60.0, 6.0, 8.0));
    var slope_w = vec2<f32>(0.0);
    if (near_fade * water_open_share > 0.0 && land_height < 0.0) {
      slope_w = wave_slope(charts, hit, basis, near_start, near_end) * near_fade * clamp(-land_height / 6.0, 0.0, 1.0);
    }
    if (far_fade * water_open_share > 0.0) {
      slope_w += wave_slope_lf(charts, in.rel, basis) * far_fade;
    }
#ifdef VEG_LIVING
    let place = hit + water.camera_in_render;
    let wn = normalize(water_normal(basis, slope_w) - air_ripple_tilt(place, uz, t_hit));
#else
    let wn = water_normal(basis, slope_w);
#endif
    let refl_dir = reflect(ray_dir, wn);
    let refl_sun = max(dot(refl_dir, sun), 0.0);
#ifdef VEG_LIVING
    let sunlit = cloud_shade(place) * air_sun_share();
    let body_lit = air_ambient_share() * mix(0.55, 1.0, sunlit);
    let clear_refl = mix(SKY_ZENITH, SKY_HORIZON, pow(1.0 - max(dot(refl_dir, uz), 0.0), 3.0))
      + vec3<f32>(1.0, 0.9, 0.7) * (pow(refl_sun, 8.0) * 0.8 * sunlit)
      + vec3<f32>(1.0, 0.85, 0.55) * (pow(refl_sun, 16.0) * 0.4 * sunlit);
    let sky_refl = mix(clear_refl, air_veil_colour(refl_dir), water.air.overcast);
#else
    let sky_refl = mix(SKY_ZENITH, SKY_HORIZON, pow(1.0 - max(dot(refl_dir, uz), 0.0), 3.0))
      + vec3<f32>(1.0, 0.9, 0.7) * (pow(refl_sun, 8.0) * 0.8)
      + vec3<f32>(1.0, 0.85, 0.55) * (pow(refl_sun, 16.0) * 0.4);
#endif
    let n_o_v = max(dot(wn, view_w), 0.0);
#ifdef VEG_LIVING
    let n_o_l = max(dot(wn, sun), 0.0) * sunlit;
#else
    let n_o_l = max(dot(wn, sun), 0.0);
#endif
    let refr_w = 1.0 - smoothstep(250.0, 350.0, t_hit);
    let screen_uv = in.clip.xy / water.viewport;
    let refr_uv = clamp(screen_uv + vec2<f32>(slope_w.x, -slope_w.y) * (refr_w * n_o_v * 0.36), vec2<f32>(0.001), vec2<f32>(0.999));
    let refr_scene = scene_linear_to_display_referred(textureSampleLevel(view_transmission_texture, view_transmission_sampler, refr_uv, 0.0).rgb, water.exposure, water.aces > 0.5);
    let refr_col = mix(refr_scene, DEEP_COLOR, step(dot(refr_scene, vec3<f32>(1.0)), 0.01));
    let absorb = exp(-ABSORPTION * (max(-land_height, 0.0) / max(n_o_v, 0.10)));
    let water_body = refr_col * absorb * 0.40 + DEEP_COLOR * (vec3<f32>(1.0) - absorb);
    let fresnel = pow(1.0 - n_o_v, 5.0) * 0.98 + 0.02;
    let refl_w = fresnel * (1.0 - dot(absorb, vec3<f32>(1.0 / 3.0)));
#ifdef VEG_LIVING
    let shaded_body = water_body - DEEP_COLOR * (vec3<f32>(1.0) - absorb) * (1.0 - body_lit);
    var wcol = mix(shaded_body, mix(DEEP_COLOR * body_lit, sky_refl, 0.7), refl_w) + pow(refl_sun, 64.0) * 0.5 * sunlit;
#else
    var wcol = mix(water_body, mix(DEEP_COLOR, sky_refl, 0.7), refl_w) + pow(refl_sun, 64.0) * 0.5;
#endif
    let crest = clamp((length(slope_w) - 0.45) * 2.0, 0.0, 1.0);
    if (crest > 0.0) {
      let foam_amt = clamp(crest * (wave_foam(charts, hit) * 0.6 + 0.4) * water.foam, 0.0, 1.0);
      wcol = mix(wcol, FOAM_COLOR, foam_amt * (n_o_l * 0.35 + 0.15));
    }
    let fog_w = t_hit / (t_hit + max(planet_r, 1.0));
    wcol = mix(wcol, mix(SKY_HORIZON, SKY_ZENITH, max(dot(view_w, uz), 0.0)) * 0.5, fog_w * water.haze_mul);
    color = aces_display(wcol);
  }
#ifdef VEG_LIVING
  let shown = display_referred_to_scene_linear(color, water.exposure, water.aces > 0.5);
  return vec4<f32>(air_veiled(shown, ray_dir, select(flat_dist, 0.0, water.underwater > 0.5 && water.air.under <= 0.0)), 1.0);
#else
  return vec4<f32>(display_referred_to_scene_linear(color, water.exposure, water.aces > 0.5), 1.0);
#endif
}
