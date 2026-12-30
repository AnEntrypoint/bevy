@group(3) @binding(1) var<storage, read> shore: Shore;
@group(3) @binding(2) var shore_bed: texture_2d<f32>;
@group(3) @binding(3) var shore_surface: texture_2d<f32>;
@group(3) @binding(4) var shore_air: texture_2d<f32>;

const FILM_LIFT_M: f32 = 0.012;
const BURIED_M: f32 = 2.0;
const LIFT_NEAR_M: f32 = 0.12;
const LIFT_FAR_M: f32 = 0.35;
const LIFT_FROM_M: f32 = 3.0;
const LIFT_FULL_M: f32 = 16.0;
const LEAST_EYE_M: f32 = 0.3;
const MOST_NEARER: f32 = 0.25;
const SLOPE_OVER_M: f32 = 1.0;
const FILM_SOFT_M: f32 = 0.09;
const SEARCH_FROM: i32 = -4;
const SEARCH_STEP: i32 = 3;
const SEARCH_SIDE: i32 = 4;
const SEARCH_WET: f32 = 0.0002;
const RAGGED_M: f32 = 0.5;
const EDGE_WANDER_M: f32 = 0.3;
const EDGE_CURL_M: f32 = 0.08;
const FADED_WEIGHT: f32 = 0.08;
const FADED_SINK_M: f32 = 1.0;
const LACE_CELLS_M: f32 = 0.0625;
const LACE_SHARE: f32 = 0.08;
const LACE_SEEN_M: f32 = 6.0;
const FOAM_NO_BAR: f32 = 0.86;
const FOAM_FULL_BAR: f32 = 0.24;
const FOAM_SOFT: f32 = 0.07;
const FOAM_SEEN_NEAR: f32 = 0.62;
const FOAM_SEEN_FAR: f32 = 0.84;
const FOAM_CLUMP: vec2<f32> = vec2<f32>(3.0, 1.0);
const FOAM_LUMP: vec2<f32> = vec2<f32>(7.0, 4.0);
const FOAM_SMALL: vec2<f32> = vec2<f32>(15.0, 8.0);
const FOAM_TINY: vec2<f32> = vec2<f32>(56.0, 33.0);
const FOAM_TINY_CROSS: vec2<f32> = vec2<f32>(16.0, 63.0);
const FOAM_SUN_STEP_M: f32 = 0.04;
const FOAM_THIN_COVER: f32 = 0.62;
const FOAM_THICK_COVER: f32 = 0.88;
const FOAM_CLOSE_COVER: f32 = 0.5;
const DAMP_SPREAD_M: f32 = 0.5;
const DAMP_WANDER: f32 = 1.2;
const FOAM_CLIMB: f32 = 0.45;
const GRAIN_SHIFT_M: f32 = 0.03;
const WASH_PER_M: f32 = 0.8;
const WASH_RISES_S: f32 = 0.8;
const WASH_DRAINS_S: f32 = 2.9;
const LIP_STEP_M: f32 = 0.03;
const LIP_CALM: f32 = 0.35;
const LIP_LEAST_UP: f32 = 0.24;
const SPLASH_REACH: f32 = 1.1;
const RIM_SHARE: f32 = 0.2;
const RIM_THICK_M: f32 = 1.2;
const BODY_LEAST_M: f32 = 0.9;
const RIM_FOAM: f32 = 0.55;
const LIP_WHOLE_SHARE: f32 = 0.95;
const LIP_SHADE_FULL: f32 = 1.2;
const LANDED_M: f32 = 0.015;
const LANDED_THICK_M: f32 = 0.05;
const LEAST_JOIN_M: f32 = 0.000001;
const SIGHT_MARGIN_M: f32 = 6.0;
const LIP_SMOOTH_UP: f32 = 0.75;
const BODY_FALL_FROM: f32 = 0.2;
const BODY_FALL_TO: f32 = 0.6;
const SWELL_THROUGH: f32 = 0.6;
const EYE_WET_FROM_M: f32 = 0.2;
const EYE_WET_FULL_M: f32 = 0.4;
const EYE_HIGH_FROM_M: f32 = 2.5;
const EYE_HIGH_FULL_M: f32 = 4.0;
const EYE_CALM_FROM_M: f32 = 1.5;
const EYE_CALM_FULL_M: f32 = 5.0;
const EYE_CLEAR_M: f32 = 0.85;
const EYE_CLEAR_REACH_M: f32 = 1.0;
const EYE_CLEAR_RISE: f32 = 0.22;
const EYE_CLEAR_SOFT_M: f32 = 0.45;
const CLOSE_BY_FROM_M: f32 = 1.5;
const CLOSE_BY_FULL_M: f32 = 5.5;

struct ShoreVertexOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) across: vec2<f32>,
  @location(1) rel: vec3<f32>,
  @location(2) dir: vec3<f32>,
  @location(3) lift: f32,
  @location(4) lip: vec2<f32>,
  @location(5) wave: vec4<f32>,
  @location(6) froth: vec4<f32>,
  @location(7) bent: vec4<f32>,
  @location(8) under: vec3<f32>,
  @location(9) spot: vec4<f32>,
  @location(10) crest: vec2<f32>,
}

struct Lip {
  across: vec2<f32>,
  surf: ShoreSurf,
  hold: f32,
}

fn uneven_lip(surf: ShoreSurf, across: vec2<f32>) -> ShoreSurf {
  if (surf.form.thrown <= 0.0) {
    return surf;
  }
  var run = surf;
  let ridden = across + surf.coast.toward * (surf.behind - surf_ride(surf.coast.slope, surf.due, surf.breaker));
  let node = shore.coast_at + vec2<f32>(dot(shore.coast_turn.xy, ridden), dot(shore.coast_turn.zw, ridden));
  run.uneven = surf_uneven(shore.coast_low, node, surf.breaker);
  run.form.forward += surf.form.tossed * run.uneven;
  return run;
}

fn gathered_lip(rest: vec2<f32>) -> Lip {
  var across = rest;
  var surf: ShoreSurf;
  for (var turn = 0; turn < 2; turn++) {
    let warp_at = shore.pattern + rest;
    let warp = (shore_noise(warp_at * 0.7 + 13.0, 1024) - 0.5) * 0.8 + (shore_noise(warp_at * 2.2 + 41.0, 2048) - 0.5) * 0.22;
    surf = shore_surf(across + warp, 0.0);
    if (turn == 0) {
      let drawn_in = surf.coast.toward * surf_gathering(surf.behind, surf.breaker * (1.0 - surf.form.thrown), surf.form.gathered * surf.share);
      if (all(drawn_in == vec2<f32>(0.0))) {
        break;
      }
      across += drawn_in;
    }
  }
  let sea_bed = sampled(shore_bed, corners(across + surf.coast.toward * surf_footing(surf.behind, surf.form.front))).z;
  return Lip(across, uneven_lip(surf, across), surf.near * smoothstep(SURF_CALM_FROM_M, SURF_CALM_FULL_M, shore.tide - sea_bed));
}

fn joined(upper: f32, lower: f32, wide: f32) -> f32 {
  let near = max(wide - abs(upper - lower), 0.0);
  return max(upper, lower) + near * near / (4.0 * wide);
}

fn lip_place(spot: vec4<f32>, wave: vec2<f32>, aside: f32) -> vec2<f32> {
  let behind = spot.x + aside;
  let form = surf_form(behind, spot.y + aside * spot.z, spot.z, spot.w, wave.x);
  return vec2<f32>(form.forward + form.tossed * wave.y - behind, form.rise - form.drop);
}

fn lip_normal(spot: vec4<f32>, wave: vec2<f32>) -> vec2<f32> {
  let way = lip_place(spot, wave, -LIP_STEP_M) - lip_place(spot, wave, LIP_STEP_M);
  return normalize(vec2<f32>(-way.y, way.x) + vec2<f32>(0.0, 0.000001));
}

fn lip_normal_near(surf: ShoreSurf) -> vec2<f32> {
  if (surf.form.near <= 0.0) {
    return vec2<f32>(0.0, 1.0);
  }
  return lip_normal(vec4<f32>(surf.behind, surf.coast.depth, surf.coast.slope, surf.due), vec2<f32>(surf.breaker, surf.uneven));
}

fn lip_tip(surf: ShoreSurf, thrown: f32) -> f32 {
  return surf.form.height * (SURF_REACH * surf.form.thrown * (1.0 + surf.uneven) + SURF_LEAN * surf.form.leaned) * thrown;
}

fn lip_rim(surf: ShoreSurf, thrown: f32) -> vec3<f32> {
  var drawn = surf.form;
  drawn.forward = (surf.form.forward - surf.form.tossed * surf.uneven) * thrown;
  drawn.tossed = surf.form.tossed * thrown;
  drawn.thrown = surf.form.thrown * thrown;
  drawn.leaned = surf.form.leaned * thrown;
  return clamp(surf_rim_parts(drawn, surf.behind, surf.uneven).yzw, vec3<f32>(-4.0), vec3<f32>(4.0));
}

fn lip_under(surf: ShoreSurf, thrown: f32) -> vec3<f32> {
  let tall = max(surf.form.height, 0.05);
  let tip = lip_tip(surf, thrown);
  let ahead = surf.form.forward * thrown - surf.behind;
  return clamp(vec3<f32>((tip - ahead) / max(tall, 0.3), surf.form.rise / tall, -surf.behind / max(surf.form.wide, 0.1)), vec3<f32>(-1.0), vec3<f32>(2.0));
}

fn lip_shadow(under: vec3<f32>) -> f32 {
  let covered = smoothstep(0.0, LIP_SHADE_FULL, under.x);
  let lower = 1.0 - smoothstep(0.7, 0.97, under.y);
  let front = smoothstep(0.0, 0.3, under.z);
  return covered * lower * front;
}

fn lip_splash(surf: ShoreSurf, thrown: f32) -> f32 {
  let tall = max(surf.form.height, 0.05);
  let beyond = surf.form.forward * thrown - surf.behind - lip_tip(surf, thrown);
  let near_landing = smoothstep(-0.8 * tall, 0.0, beyond) * (1.0 - smoothstep(0.1 * tall, SPLASH_REACH * tall, beyond));
  return near_landing * smoothstep(0.7, 1.0, surf.form.thrown) * smoothstep(0.35, 0.8, surf.form.height);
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

fn ground_up(across: vec2<f32>, bed: f32) -> vec3<f32> {
  let eastward = sampled(shore_bed, corners(across + vec2<f32>(SLOPE_OVER_M, 0.0))).z - bed;
  let northward = sampled(shore_bed, corners(across + vec2<f32>(0.0, SLOPE_OVER_M))).z - bed;
  return normalize(shore.up * SLOPE_OVER_M - shore.east * eastward - shore.north * northward);
}

fn drawn_nearer(rel: vec3<f32>, facing: vec3<f32>) -> f32 {
  let eye_above = -dot(rel, facing);
  if (eye_above <= 0.0) {
    return 0.0;
  }
  return min(mix(LIFT_NEAR_M, LIFT_FAR_M, smoothstep(LIFT_FROM_M, LIFT_FULL_M, length(rel))) / max(eye_above, LEAST_EYE_M), MOST_NEARER);
}

fn out_of_view(at: vec3<f32>) -> bool {
  let m = view.clip_from_world;
  let across = vec4<f32>(m[0].x, m[1].x, m[2].x, m[3].x);
  let upward = vec4<f32>(m[0].y, m[1].y, m[2].y, m[3].y);
  let ahead = vec4<f32>(m[0].w, m[1].w, m[2].w, m[3].w);
  var planes = array<vec4<f32>, 5>(ahead, ahead + across, ahead - across, ahead + upward, ahead - upward);
  for (var n = 0; n < 5; n++) {
    if (dot(planes[n].xyz, at) + planes[n].w < -SIGHT_MARGIN_M * length(planes[n].xyz)) {
      return true;
    }
  }
  return false;
}

@vertex
fn shore_vertex(@location(0) position: vec3<f32>) -> ShoreVertexOut {
  let rest = position.xy * shore.half_m;
  let flat_at = shore.centre_in_render + shore.east * rest.x + shore.north * rest.y + shore.up * (shore.tide - dot(rest, rest) / (2.0 * shore.radius));
  if (out_of_view(flat_at)) {
    var unseen: ShoreVertexOut;
    unseen.clip = view.clip_from_world * vec4<f32>(flat_at, 1.0);
    unseen.across = rest;
    return unseen;
  }
  let lip = gathered_lip(rest);
  let across = lip.across;
  let reach = length(across) / shore.half_m;
  let at = corners(across);
  let bed = sampled(shore_bed, at).z;
  let weight = shore_weight(reach);
  let level = mix(shore.tide, mix(sampled(shore_surface, at).x, shore.tide + lip.surf.rise, lip.hold), weight);
  let eye_above_tide = water.cam_alt - shore.tide;
  let low_eye = smoothstep(EYE_WET_FROM_M, EYE_WET_FULL_M, eye_above_tide) * (1.0 - smoothstep(EYE_HIGH_FROM_M, EYE_HIGH_FULL_M, eye_above_tide));
  let to_rest = shore.centre_in_render + shore.east * across.x + shore.north * across.y - water.camera_in_render;
  let eye_flat = length(to_rest - shore.up * dot(to_rest, shore.up));
  let thrown = lip.hold * weight * lip.surf.share * mix(1.0, smoothstep(EYE_CALM_FROM_M, EYE_CALM_FULL_M, eye_flat), low_eye);
  var height = max(level, bed + FILM_LIFT_M * weight - faded(weight));
  let seen = moist(across) || moist_around(across);
  if (!seen && weight > 0.0) {
    height = bed - BURIED_M;
  }
  height = max(height - lip.surf.form.drop * thrown, min(height, bed + FILM_LIFT_M));
  let jag_at = shore.pattern + across;
  let jag_wide = shore_noise(jag_at * 0.8 + 29.0, 1024) - 0.5;
  let forward = lip.surf.form.forward * thrown * max(1.0 + 0.7 * jag_wide.x, 0.3);
  let out_to = across + lip.surf.coast.toward * forward;
  var thin = 1.0 - smoothstep(0.03, 0.4, level - bed);
  if (forward > 0.0) {
    let under = corners(out_to);
    let bed_under = sampled(shore_bed, under).z;
    let level_under = max(mix(shore.tide, sampled(shore_surface, under).x, weight), bed_under);
    let over = LANDED_M + LANDED_THICK_M * smoothstep(-0.5, 0.0, lip.surf.behind / max(lip.surf.form.front, 0.1));
    let reaches = smoothstep(0.1, 0.6, forward);
    height = mix(height, joined(height, level_under + over, max(lip.surf.form.drop * thrown, LEAST_JOIN_M)), reaches);
    thin = max(thin, (1.0 - smoothstep(0.03, 0.4, level_under - bed_under)) * reaches);
  }
  if (low_eye > 0.0) {
    let ceiling = water.cam_alt - EYE_CLEAR_M + max(eye_flat - EYE_CLEAR_REACH_M, 0.0) * EYE_CLEAR_RISE;
    let under_eye = max(-joined(-height, -ceiling, EYE_CLEAR_SOFT_M), min(height, bed + FILM_LIFT_M));
    height = mix(height, under_eye, low_eye);
  }
  height = max(height + jag_wide.y * 0.35 * lip.surf.form.height * thrown, min(height, bed + FILM_LIFT_M));
  let drop = dot(out_to, out_to) / (2.0 * shore.radius);
  let render_position = shore.centre_in_render + shore.east * out_to.x + shore.north * out_to.y + shore.up * (height - drop);
  var out: ShoreVertexOut;
  out.clip = view.clip_from_world * vec4<f32>(render_position, 1.0);
  if (seen) {
    out.clip.z *= 1.0 + thin * weight * drawn_nearer(render_position - water.camera_in_render, ground_up(across, bed));
  }
  if (shore.covers < 0.5 || reach > 1.05) {
    out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  out.across = across;
  out.rel = render_position - water.camera_in_render;
  out.dir = shore.up + (shore.east * across.x + shore.north * across.y) / shore.radius;
  out.lift = height;
  out.lip = vec2<f32>(lip.hold * weight, weight * lip.surf.share * smoothstep(SURF_CALM_FROM_M, SURF_CALM_FULL_M, shore.tide - bed));
  out.under = lip_under(lip.surf, thrown);
  out.wave = vec4<f32>(lip.surf.form.rise - lip.surf.form.drop * thrown, lip_rim(lip.surf, thrown));
  out.froth = vec4<f32>(lip.surf.coast.toward, max(lip.surf.form.foam, lip_splash(lip.surf, thrown)), lip.surf.form.wide);
  out.bent = vec4<f32>(lip_normal_near(lip.surf), lip.surf.form.height, lip.surf.form.tossed * thrown);
  out.spot = vec4<f32>(lip.surf.behind, lip.surf.coast.depth, lip.surf.coast.slope, lip.surf.due);
  out.crest = vec2<f32>(lip.surf.breaker, lip.surf.uneven);
  return out;
}

fn shore_hash(p: vec2<i32>, period: i32) -> vec2<f32> {
  let q = vec2<u32>(p & vec2<i32>(period - 1));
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

fn turned(p: vec2<f32>, by: vec2<f32>) -> vec2<f32> {
  return vec2<f32>(by.x * p.x - by.y * p.y, by.y * p.x + by.x * p.y);
}

fn froth(p: vec2<f32>, old: f32, eye_m: f32, least: f32) -> vec2<f32> {
  let bent = p + (shore_noise(p * 0.5, 512) - 0.5) * 0.5 + (shore_noise(p * 2.0 + 17.0, 2048) - 0.5) * 0.16;
  let sunward = vec2<f32>(dot(water.sun_dir, shore.east), dot(water.sun_dir, shore.north)) * FOAM_SUN_STEP_M;
  let crisp = 1.0 - smoothstep(6.0, 20.0, eye_m);
  let keen = 1.0 - smoothstep(1.5, 5.0, eye_m);
  let broad = shore_noise(p + 31.0, 1024).y;
  let clump = shore_noise(turned(bent, FOAM_CLUMP), 1024).x;
  let lump = shore_noise(turned(bent, FOAM_LUMP), 1024);
  let coarse = 0.18 * broad + 0.28 * clump + 0.24 * lump.x;
  let laced = LACE_SHARE * old * (1.0 - smoothstep(0.5 * LACE_SEEN_M, LACE_SEEN_M, eye_m));
  let most = coarse + 0.09 * (1.0 + crisp) + 0.06 * (1.0 + keen) + 0.6 * laced;
  if (most <= least) {
    return vec2<f32>(most, 0.5);
  }
  let shaded = shore_noise(turned(bent + sunward, FOAM_LUMP), 1024).x;
  var small = 0.5;
  if (crisp > 0.0) {
    small = shore_noise(turned(bent + (lump - 0.5) * GRAIN_SHIFT_M, FOAM_SMALL), 1024).x;
  }
  var tiny = 0.5;
  if (keen > 0.0) {
    let grain = bent + (lump.yx - 0.5) * GRAIN_SHIFT_M;
    tiny = 0.5 + (shore_noise(turned(grain, FOAM_TINY), 1024).x + shore_noise(turned(grain, FOAM_TINY_CROSS) + 23.0, 1024).x - 1.0) * 0.707;
  }
  var form = coarse + 0.18 * mix(0.5, small, crisp) + 0.12 * mix(0.5, tiny, keen);
  if (laced > 0.004) {
    form += laced * (cell_walls(bent / LACE_CELLS_M, 16384) - 0.4);
  }
  return vec2<f32>(form, 0.5 + (lump.x - shaded) * 1.1 + (small - 0.5) * 0.4 * crisp);
}

fn foam_look(form: vec2<f32>, amount: f32, fresh: f32, eye_m: f32) -> vec2<f32> {
  let bar = mix(FOAM_NO_BAR, FOAM_FULL_BAR, amount);
  let cover = smoothstep(bar - FOAM_SOFT, bar + 2.0 * FOAM_SOFT, form.x) * smoothstep(0.004, 0.05, amount);
  let piled = smoothstep(bar, bar + 0.4, form.x);
  let thick = mix(FOAM_THIN_COVER, FOAM_THICK_COVER, max(smoothstep(0.15, 0.8, fresh), piled));
  let seen_through = mix(FOAM_CLOSE_COVER, 1.0, smoothstep(0.3, 1.6, eye_m));
  let relief = mix(0.66, 0.98, piled) * (0.72 + 0.56 * clamp(form.y, 0.0, 1.0));
  return vec2<f32>(cover * thick * seen_through, relief);
}

fn foam_wash() -> vec2<f32> {
  var reach = 0.0;
  for (var n = 0; n < 8; n++) {
    let since = -shore.waves[n].x;
    reach += shore.waves[n].y * smoothstep(-WASH_RISES_S, WASH_RISES_S, since) * (1.0 - smoothstep(WASH_RISES_S, WASH_DRAINS_S, since));
  }
  return shore.inward * (reach * WASH_PER_M);
}

fn foam_on(across: vec2<f32>, left: vec2<f32>, thrown: f32, eye_m: f32, moving: f32) -> vec2<f32> {
  let amount = clamp(max(left.x * 1.15 + left.y * 0.62, thrown), 0.0, 1.0) * mix(FOAM_SEEN_NEAR, FOAM_SEEN_FAR, smoothstep(1.5, 6.0, eye_m));
  if (amount <= 0.004) {
    return vec2<f32>(0.0, 1.0);
  }
  let fresh = max(left.x, thrown);
  let place = shore.pattern + across - foam_wash() * moving;
  return foam_look(froth(place, clamp(1.0 - 2.0 * fresh, 0.0, 1.0), eye_m, mix(FOAM_NO_BAR, FOAM_FULL_BAR, amount) - FOAM_SOFT), amount, fresh, eye_m);
}

fn film_depth(across: vec2<f32>, weight: f32) -> f32 {
  let at = corners(across);
  return mix(shore.tide, sampled(shore_surface, at).x, weight) - sampled(shore_bed, at).z;
}

fn damp_reach(across: vec2<f32>, weight: f32, here: f32) -> f32 {
  var around = 0.0;
  for (var n = 0; n < 4; n++) {
    let aside = vec2<f32>(vec2<i32>(n & 1, n >> 1u) * 2 - 1) * DAMP_SPREAD_M;
    around += sampled(shore_air, corners(across + aside)).z;
  }
  let wet = clamp(0.5 * here + 0.125 * around, 0.0, 1.0);
  let wander = (shore_noise((shore.pattern + across) * 0.9 + 19.0, 1024).x - 0.5) * DAMP_WANDER * wet * (1.0 - wet);
  return smoothstep(0.0, 1.0, clamp(wet + wander * weight, 0.0, 1.0));
}

fn damp_sand(in: ShoreVertexOut, up: vec3<f32>, weight: f32, depth: f32, air: vec4<f32>, foam: vec2<f32>) -> vec4<f32> {
  let wetness = damp_reach(in.across, weight, air.z);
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
    return vec4<f32>(0.0);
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

@fragment
fn shore_fragment(in: ShoreVertexOut, @builtin(front_facing) from_air: bool) -> @location(0) vec4<f32> {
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
  let hold = clamp(in.lip.x, 0.0, 1.0);
  let lifted = in.wave.x;
  let thin = surf_rim_share(in.wave.z, in.wave.w) * (1.0 - smoothstep(0.0, RIM_SHARE, in.wave.y));
  let shadow = lip_shadow(in.under) * hold;
  let toward = normalize(in.froth.xy + vec2<f32>(0.000001, 0.0));
  let ahead = clamp(in.froth.z * in.lip.y, 0.0, 1.0);
  let wide = in.froth.w;
  let tall = in.bent.z;
  let tossed = in.bent.w;
  let laid = in.across - toward * (in.wave.x * FOAM_CLIMB);
  let foam = foam_on(laid, air.xy, ahead * mix(1.0, RIM_FOAM, thin), length(in.rel), step(0.0, depth));
  let up = normalize(in.dir);

  if (depth + faded(weight) <= 0.0) {
    let dry = damp_sand(in, up, weight, depth, air, foam);
    if (dry.a <= 0.0) {
      discard;
    }
    return dry;
  }

  let basis = tangent_basis(in.dir);
  let turned_over = !from_air && water.cam_alt >= in.lift + 0.05;
  var across_lip = select(normalize(in.bent.xy + vec2<f32>(0.0, 0.000001)), vec2<f32>(0.0, 1.0), turned_over);
  if (across_lip.y < LIP_SMOOTH_UP) {
    across_lip = lip_normal(in.spot, in.crest);
  }
  let faced = -toward * (across_lip.x / max(across_lip.y, LIP_LEAST_UP));
  let tilt = mix(surface.yz, faced, hold);
  let leaning = shore.east * tilt.x + shore.north * tilt.y;
  var shored = shore_none();
  shored.weight = weight;
  shored.depth = max(depth, 0.0);
  shored.slope = vec2<f32>(dot(leaning, basis.ux), dot(leaning, basis.uy));
  shored.cover = foam.x;
  shored.relief = foam.y * (1.0 - 0.6 * shadow * smoothstep(CLOSE_BY_FROM_M, CLOSE_BY_FULL_M, length(in.rel)));
  shored.calm = hold * LIP_CALM;
  let outward = normalize(mix(up, (shore.east * toward.x + shore.north * toward.y) * across_lip.x + up * across_lip.y, hold));
  shored.below = select(0.0, 1.0, !from_air && !turned_over);
  let ray = normalize(in.rel);
  let fall = -dot(refract(ray, outward, SHORE_AIR_TO_WATER), up);
  let entering = smoothstep(0.0, 0.15, -dot(ray, outward));
  shored.high = clamp(lifted / max(tall, 0.1), 0.0, 1.0);
  shored.chord = mix(max(3.0 * wide * sqrt(1.0 - shored.high), BODY_LEAST_M), RIM_THICK_M, thin);
  shored.high = mix(shored.high, 1.0, thin);
  let close_by = smoothstep(CLOSE_BY_FROM_M, CLOSE_BY_FULL_M, length(in.rel));
  shored.under = shadow * close_by;
  shored.tossed = smoothstep(0.0, 1.0, tossed / (LIP_WHOLE_SHARE * max(tall, 0.3)));
  shored.through = smoothstep(CLOSE_BY_FROM_M, CLOSE_BY_FULL_M, length(in.rel)) * hold * max(SWELL_THROUGH * entering * (1.0 - smoothstep(BODY_FALL_FROM, BODY_FALL_TO, fall)), shored.tossed);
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
  let sea = far_water(flat_in, shored);
  let film = smoothstep(0.0, FILM_SOFT_M, depth + faded(weight));
  if (!from_air || film >= 1.0) {
    return sea;
  }
  let under = damp_sand(in, up, weight, depth, air, foam);
  if (under.a <= 0.0) {
    return sea;
  }
  return vec4<f32>(mix(under.rgb, sea.rgb, film), sea.a);
}