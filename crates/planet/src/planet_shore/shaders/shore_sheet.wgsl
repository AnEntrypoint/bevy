@group(3) @binding(1) var<storage, read> shore: Shore;
@group(3) @binding(2) var shore_bed: texture_2d<f32>;
@group(3) @binding(3) var shore_surface: texture_2d<f32>;
@group(3) @binding(4) var shore_air: texture_2d<f32>;
@group(3) @binding(5) var shore_drift: texture_2d<f32>;

const FILM_LIFT_M: f32 = 0.012;
const BURIED_M: f32 = 2.0;
const LIFT_NEAR_M: f32 = 0.12;
const LIFT_FAR_M: f32 = 0.35;
const LIFT_FROM_M: f32 = 3.0;
const LIFT_FULL_M: f32 = 16.0;
const LEAST_EYE_M: f32 = 0.3;
const SEARCH_FROM: i32 = -4;
const SEARCH_STEP: i32 = 3;
const SEARCH_SIDE: i32 = 4;
const SEARCH_WET: f32 = 0.0002;
const RAGGED_M: f32 = 0.5;
const EDGE_WANDER_M: f32 = 0.3;
const EDGE_CURL_M: f32 = 0.08;
const FADED_WEIGHT: f32 = 0.08;
const FADED_SINK_M: f32 = 1.0;
const LACE_CELLS_M: f32 = 0.5;
const FROTH_CLOSE_M: f32 = 0.6;
const FROTH_FAR_M: f32 = 1.4;
const FOAM_FULL_BAR: f32 = 0.16;
const FOAM_THIN_COVER: f32 = 0.62;
const FOAM_THICK_COVER: f32 = 0.88;
const FOAM_CLOSE_COVER: f32 = 0.5;
const BRINK_M: f32 = 0.03;

struct ShoreVertexOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) across: vec2<f32>,
  @location(1) rel: vec3<f32>,
  @location(2) dir: vec3<f32>,
  @location(3) lift: f32,
}

struct Corners {
  low: vec2<i32>,
  part: vec2<f32>,
}

fn corners(across: vec2<f32>) -> Corners {
  let at = across / shore.cell_m + 0.5 * f32(shore.size) - 0.5;
  let low = floor(at);
  return Corners(shore.origin + vec2<i32>(low), at - low);
}

fn sampled(map: texture_2d<f32>, at: Corners) -> vec4<f32> {
  let a = textureLoad(map, wrap_cell(clamp_cell(at.low)), 0);
  let b = textureLoad(map, wrap_cell(clamp_cell(at.low + vec2<i32>(1, 0))), 0);
  let c = textureLoad(map, wrap_cell(clamp_cell(at.low + vec2<i32>(0, 1))), 0);
  let d = textureLoad(map, wrap_cell(clamp_cell(at.low + vec2<i32>(1, 1))), 0);
  return mix(mix(a, b, at.part.x), mix(c, d, at.part.x), at.part.y);
}

fn faded(weight: f32) -> f32 {
  return (1.0 - smoothstep(0.0, FADED_WEIGHT, weight)) * FADED_SINK_M;
}

fn moist(across: vec2<f32>) -> bool {
  let at = corners(across);
  let bed = sampled(shore_bed, at).z;
  return sampled(shore_air, at).z > 0.003 || sampled(shore_surface, at).x > bed || bed < shore.tide;
}

fn moist_around(across: vec2<f32>) -> bool {
  let low = corners(across).low + SEARCH_FROM;
  for (var j = 0; j < SEARCH_SIDE; j++) {
    for (var i = 0; i < SEARCH_SIDE; i++) {
      if (textureLoad(shore_air, wrap_cell(clamp_cell(low + vec2<i32>(i, j) * SEARCH_STEP)), 0).z > SEARCH_WET) {
        return true;
      }
    }
  }
  return false;
}

fn drawn_nearer(rel: vec3<f32>) -> f32 {
  let eye_above = -dot(rel, shore.up);
  if (eye_above <= 0.0) {
    return 0.0;
  }
  return mix(LIFT_NEAR_M, LIFT_FAR_M, smoothstep(LIFT_FROM_M, LIFT_FULL_M, length(rel))) / max(eye_above, LEAST_EYE_M);
}

@vertex
fn shore_vertex(@location(0) position: vec3<f32>) -> ShoreVertexOut {
  let across = position.xy * shore.half_m;
  let reach = length(across) / shore.half_m;
  let at = corners(across);
  let bed = sampled(shore_bed, at).z;
  let weight = shore_weight(reach);
  let level = mix(shore.tide, sampled(shore_surface, at).x, weight);
  var height = max(level, bed + FILM_LIFT_M * weight - faded(weight));
  let seen = moist(across) || moist_around(across);
  if (!seen && weight > 0.0) {
    height = bed - BURIED_M;
  }
  let drop = dot(across, across) / (2.0 * shore.radius);
  let render_position = shore.centre_in_render + shore.east * across.x + shore.north * across.y + shore.up * (height - drop);
  var out: ShoreVertexOut;
  out.clip = view.clip_from_world * vec4<f32>(render_position, 1.0);
  let thin = (1.0 - smoothstep(0.03, 0.4, level - bed)) * weight;
  out.clip.z *= 1.0 + thin * drawn_nearer(render_position - water.camera_in_render);
  if (shore.covers < 0.5 || reach > 1.05) {
    out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  out.across = across;
  out.rel = render_position - water.camera_in_render;
  out.dir = shore.up + (shore.east * across.x + shore.north * across.y) / shore.radius;
  out.lift = height;
  return out;
}

fn shore_hash(p: vec2<i32>, period: i32) -> vec2<f32> {
  let q = vec2<u32>(((p % period) + period) % period);
  var h = (q.x * 1597334673u) ^ (q.y * 3812015801u);
  h = (h ^ (h >> 15u)) * 2246822519u;
  h = h ^ (h >> 13u);
  return vec2<f32>(f32(h & 0xffffu), f32(h >> 16u)) / 65536.0;
}

fn shore_noise(p: vec2<f32>, period: i32) -> vec2<f32> {
  let low = floor(p);
  let cell = vec2<i32>(low);
  let f = p - low;
  let s = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(
    mix(shore_hash(cell, period), shore_hash(cell + vec2<i32>(1, 0), period), s.x),
    mix(shore_hash(cell + vec2<i32>(0, 1), period), shore_hash(cell + vec2<i32>(1, 1), period), s.x),
    s.y
  );
}

fn cell_walls(p: vec2<f32>, period: i32) -> f32 {
  let low = floor(p);
  var first = 8.0;
  var second = 8.0;
  for (var j = -1; j <= 1; j++) {
    for (var i = -1; i <= 1; i++) {
      let cell = low + vec2<f32>(f32(i), f32(j));
      let seat = cell + 0.08 + 0.84 * shore_hash(vec2<i32>(cell), period) - p;
      let d = dot(seat, seat);
      if (d < first) {
        second = first;
        first = d;
      } else {
        second = min(second, d);
      }
    }
  }
  return 1.0 - smoothstep(0.0, 0.42, sqrt(second) - sqrt(first));
}

fn froth(p: vec2<f32>, eye_m: f32) -> vec2<f32> {
  let bent = p + (shore_noise(p * 0.5, 512) - 0.5) * 1.3 + (shore_noise(p * 2.0 + 17.0, 2048) - 0.5) * 0.3;
  let close = 1.0 - smoothstep(FROTH_CLOSE_M, FROTH_FAR_M, eye_m);
  var walls = 0.72 * cell_walls(bent / (0.25 * LACE_CELLS_M) + 5.0, 8192);
  if (close < 1.0) {
    walls = max(walls, (1.0 - close) * cell_walls(bent / LACE_CELLS_M, 2048));
  }
  if (close > 0.0) {
    walls = max(walls, close * cell_walls(bent / (0.0625 * LACE_CELLS_M) + 9.0, 32768));
  }
  let grain = shore_noise(bent * 16.0, 16384).x;
  let broad = shore_noise(p + 31.0, 1024).y;
  return vec2<f32>(0.5 * walls + 0.27 * broad + 0.23 * grain, grain);
}

fn foam_at(across: vec2<f32>, fresh: f32, lace: f32, drift: vec4<f32>, eye_m: f32) -> vec2<f32> {
  let amount = clamp(fresh * 1.15 + lace * 0.62, 0.0, 1.0);
  if (amount <= 0.004) {
    return vec2<f32>(0.0, 1.0);
  }
  let base = shore.pattern + across;
  let turn = fract(shore.time / 6.0);
  let share = abs(2.0 * turn - 1.0);
  var form = vec2<f32>(0.0);
  if (all(abs(drift.xy - drift.zw) < vec2<f32>(0.002))) {
    form = froth(base - drift.xy, eye_m);
  } else {
    form = mix(froth(base - drift.xy, eye_m), froth(base - drift.zw, eye_m), share);
  }
  let bar = mix(1.0, FOAM_FULL_BAR, amount);
  let cover = smoothstep(bar, bar + 0.3, form.x) * smoothstep(0.004, 0.05, amount);
  let thick = mix(FOAM_THIN_COVER, FOAM_THICK_COVER, smoothstep(0.15, 0.8, fresh));
  let seen_through = mix(FOAM_CLOSE_COVER, 1.0, smoothstep(0.3, 1.6, eye_m));
  return vec2<f32>(cover * thick * seen_through, 0.8 + 0.26 * form.y);
}

fn film_depth(across: vec2<f32>, weight: f32) -> f32 {
  let at = corners(across);
  return mix(shore.tide, sampled(shore_surface, at).x, weight) - sampled(shore_bed, at).z;
}

@fragment
fn shore_fragment(in: ShoreVertexOut) -> @location(0) vec4<f32> {
  let facet = cross(dpdx(in.rel), dpdy(in.rel));
  let reach = length(in.across) / shore.half_m;
  if (reach > SHORE_EDGE_SHARE) {
    discard;
  }
  let weight = shore_weight(reach);
  let at = corners(in.across);
  let bed = sampled(shore_bed, at);
  let surface = sampled(shore_surface, at);
  let base = shore.pattern + in.across;
  let ragged = (shore_noise(base * 0.5 + 3.0, 512) - 0.5) * RAGGED_M;
  let air_at = corners(in.across + ragged * weight);
  let air = sampled(shore_air, air_at);
  let level = mix(shore.tide, surface.x, weight);
  let wander = (shore_noise(base * 2.0 + 11.0, 2048) - 0.5) * EDGE_WANDER_M + (shore_noise(base * 8.0 + 7.0, 8192) - 0.5) * EDGE_CURL_M;
  let still_depth = level - bed.z;
  let edge = 1.0 - smoothstep(0.02, 0.1, still_depth);
  let depth = mix(still_depth, film_depth(in.across + wander * weight, weight), edge) + (shore_noise(base * 4.0, 4096).x - 0.5) * 0.006 * weight;
  let foam = foam_at(in.across, air.x, air.y, sampled(shore_drift, at), length(in.rel));
  let up = normalize(in.dir);

  if (depth + faded(weight) <= 0.0) {
    let wetness = max(clamp(air.z, 0.0, 1.0), smoothstep(-BRINK_M, 0.0, depth));
#ifdef VEG_LIVING
    let clear = 1.0 - air_veil_share(length(in.rel));
    let sunlit = air_shade(in.rel + water.camera_in_render) * air_sun_share();
    let damp = wetness * weight * clear * (1.0 - 0.7 * air_damp());
    let cover = foam.x * weight * 0.9 * clear;
#else
    let damp = wetness * weight;
    let cover = foam.x * weight * 0.9;
#endif
    if (max(damp, cover) < 0.004) {
      discard;
    }
    let screen_uv = clamp(in.clip.xy / water.viewport, vec2<f32>(0.001), vec2<f32>(0.999));
    let scene = textureSampleLevel(view_transmission_texture, view_transmission_sampler, screen_uv, 0.0).rgb;
    let shown = scene_linear_to_display_referred(scene, water.exposure, water.aces > 0.5);
    let ray = normalize(in.rel);
    let facing = max(dot(-ray, up), 0.0);
    let mirrored = reflect(ray, up);
#ifdef VEG_LIVING
    let clear_sky = mix(SKY_ZENITH, SKY_HORIZON, pow(1.0 - max(dot(mirrored, up), 0.0), 3.0)) + vec3<f32>(1.0, 0.88, 0.65) * (pow(max(dot(mirrored, water.sun_dir), 0.0), 60.0) * 0.5 * sunlit);
    let sky = mix(clear_sky, air_veil_colour(mirrored), water.air.overcast);
    let gloss = air.w * weight * clear * (0.02 + 0.55 * pow(1.0 - facing, 5.0));
#else
    let sky = mix(SKY_ZENITH, SKY_HORIZON, pow(1.0 - max(dot(mirrored, up), 0.0), 3.0)) + vec3<f32>(1.0, 0.88, 0.65) * (pow(max(dot(mirrored, water.sun_dir), 0.0), 60.0) * 0.5);
    let gloss = air.w * weight * (0.02 + 0.55 * pow(1.0 - facing, 5.0));
#endif
    var toned = mix(shown, shown * SHORE_DAMP, damp);
    toned = mix(toned, aces_display(sky * 0.7), gloss);
#ifdef VEG_LIVING
    let lit = SHORE_FOAM * ((max(dot(up, water.sun_dir), 0.0) * 0.5 * sunlit + 0.4 * air_ambient_share()) * foam.y);
#else
    let lit = SHORE_FOAM * ((max(dot(up, water.sun_dir), 0.0) * 0.5 + 0.4) * foam.y);
#endif
    toned = mix(toned, aces_display(lit), cover);
    let changed = display_referred_to_scene_linear(toned, water.exposure, water.aces > 0.5);
    return vec4<f32>(mix(scene, changed, smoothstep(0.0, 0.05, max(damp, cover))), 1.0);
  }

  let basis = tangent_basis(in.dir);
  let leaning = shore.east * surface.y + shore.north * surface.z;
  var shored = shore_none();
  shored.weight = weight;
  shored.depth = max(depth, 0.0);
  shored.slope = vec2<f32>(dot(leaning, basis.ux), dot(leaning, basis.uy));
  shored.cover = foam.x;
  shored.relief = foam.y;
  let below_facet = dot(in.rel, facet) * dot(facet, up) > 0.0 && water.cam_alt < in.lift + 0.05;
  shored.below = select(0.0, 1.0, below_facet);
  let focus = -0.6 * clamp(depth, 0.0, 1.5) * surface.w;
  shored.light = 1.0 + focus / (1.0 + abs(focus) / select(0.2, 0.35, focus > 0.0));

  let above_sea = water.cam_alt - shore.tide;
  let above_sheet = above_sea - (in.lift - shore.tide);
  var stretch = 1.0;
  if (above_sea > 0.05 && above_sheet > 0.05) {
    stretch = clamp(above_sea / above_sheet, 0.25, 4.0);
  }
  var flat_in: WaterVertexOut;
  flat_in.clip = in.clip;
  flat_in.land_height = mix(bed.y, shore.tide - depth, weight);
  flat_in.dir = in.dir;
  flat_in.rel = in.rel * stretch;
  return far_water(flat_in, shored);
}
