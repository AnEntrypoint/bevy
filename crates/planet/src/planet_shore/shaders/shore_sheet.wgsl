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
const LACE_CELLS_M: f32 = 0.0625;
const LACE_SHARE: f32 = 0.08;
const LACE_SEEN_M: f32 = 6.0;
const FOAM_NO_BAR: f32 = 0.86;
const FOAM_FULL_BAR: f32 = 0.24;
const FOAM_SOFT: f32 = 0.07;
const FOAM_CLUMP: vec2<f32> = vec2<f32>(3.0, 1.0);
const FOAM_LUMP: vec2<f32> = vec2<f32>(7.0, 4.0);
const FOAM_SMALL: vec2<f32> = vec2<f32>(15.0, 8.0);
const FOAM_TINY: vec2<f32> = vec2<f32>(56.0, 33.0);
const FOAM_EVEN: f32 = 0.5;
const FOAM_KEPT_FROM: f32 = 0.45;
const FOAM_KEPT_FULL: f32 = 0.65;
const FOAM_SUN_STEP_M: f32 = 0.04;
const FOAM_THIN_COVER: f32 = 0.62;
const FOAM_THICK_COVER: f32 = 0.88;
const FOAM_CLOSE_COVER: f32 = 0.5;
const BRINK_M: f32 = 0.03;
const LIP_STEP_M: f32 = 0.03;
const LIP_CALM: f32 = 0.35;
const LIP_LEAST_UP: f32 = 0.24;
const SPLASH_REACH: f32 = 1.1;
const TIP_RISE: f32 = 0.981;
const TEAR_SHARE: f32 = 0.55;
const TEAR_FROM: f32 = 0.35;
const RIM_SHARE: f32 = 0.35;
const RIM_THICK_M: f32 = 0.1;
const RIM_FOAM: f32 = 0.55;
const FOAM_CYCLE_S: f32 = 2.0;
const BODY_FALL_FROM: f32 = 0.2;
const BODY_FALL_TO: f32 = 0.6;

struct ShoreVertexOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) across: vec2<f32>,
  @location(1) rel: vec3<f32>,
  @location(2) dir: vec3<f32>,
  @location(3) lift: f32,
  @location(4) lip: vec2<f32>,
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
    surf = shore_surf(across, 0.0);
    if (turn == 0) {
      across += surf.coast.toward * surf_gathering(surf.behind, surf.form.gathered * surf.share);
    }
  }
  let sea_bed = sampled(shore_bed, corners(across)).z;
  return Lip(across, uneven_lip(surf, across), surf.near * smoothstep(SURF_CALM_FROM_M, SURF_CALM_FULL_M, shore.tide - sea_bed));
}

fn lip_place(surf: ShoreSurf, aside: f32) -> vec2<f32> {
  let behind = surf.behind + aside;
  let form = surf_form(behind, surf.coast.depth + aside * surf.coast.slope, surf.coast.slope, surf.due, surf.breaker);
  return vec2<f32>(form.forward + form.tossed * surf.uneven - behind, form.rise - form.drop);
}

fn lip_normal(surf: ShoreSurf) -> vec2<f32> {
  if (surf.breaker <= 0.0) {
    return vec2<f32>(0.0, 1.0);
  }
  let way = lip_place(surf, -LIP_STEP_M) - lip_place(surf, LIP_STEP_M);
  return normalize(vec2<f32>(-way.y, way.x) + vec2<f32>(0.0, 0.000001));
}

fn lip_tip(surf: ShoreSurf, thrown: f32) -> f32 {
  return SURF_REACH * surf.form.thrown * surf.form.height * (1.0 + surf.uneven) * thrown;
}

fn lip_along(surf: ShoreSurf, thrown: f32) -> f32 {
  let ahead = surf.form.forward * thrown - surf.behind;
  if (surf.behind >= 0.0) {
    return surf.behind + ahead;
  }
  let tip = lip_tip(surf, thrown);
  let top = surf.form.height * (TIP_RISE - SURF_FALL * surf.form.thrown * surf.form.thrown * thrown);
  return surf.behind + tip + length(vec2<f32>(tip - ahead, top - surf.form.rise + surf.form.drop * thrown));
}

fn lip_rim(surf: ShoreSurf, thrown: f32) -> vec2<f32> {
  let beyond = lip_tip(surf, thrown) - surf.form.forward * thrown + surf.behind;
  let wide = max(surf.form.wide, 0.1);
  let share = smoothstep(0.1, 0.45, surf.form.thrown * thrown) * (1.0 - smoothstep(0.25 * wide, 0.45 * wide, abs(surf.behind)));
  return vec2<f32>(beyond / max(surf.form.height, 0.05), share);
}

fn lip_shadow(surf: ShoreSurf, thrown: f32) -> f32 {
  let tall = max(surf.form.height, 0.05);
  let tip = lip_tip(surf, thrown);
  let ahead = surf.form.forward * thrown - surf.behind;
  let covered = smoothstep(-0.1, 0.5, (tip - ahead) / max(0.6 * tall, 0.2));
  let lower = 1.0 - smoothstep(0.7, 0.97, surf.form.rise / tall);
  let front = smoothstep(0.0, 0.3 * max(surf.form.wide, 0.1), -surf.behind);
  return covered * lower * front * smoothstep(0.1, 0.5, surf.form.thrown);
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

fn drawn_nearer(rel: vec3<f32>) -> f32 {
  let eye_above = -dot(rel, shore.up);
  if (eye_above <= 0.0) {
    return 0.0;
  }
  return mix(LIFT_NEAR_M, LIFT_FAR_M, smoothstep(LIFT_FROM_M, LIFT_FULL_M, length(rel))) / max(eye_above, LEAST_EYE_M);
}

@vertex
fn shore_vertex(@location(0) position: vec3<f32>) -> ShoreVertexOut {
  let rest = position.xy * shore.half_m;
  let lip = gathered_lip(rest);
  let across = lip.across;
  let reach = length(across) / shore.half_m;
  let at = corners(across);
  let bed = sampled(shore_bed, at).z;
  let weight = shore_weight(reach);
  let level = mix(shore.tide, mix(sampled(shore_surface, at).x, shore.tide + lip.surf.rise, lip.hold), weight);
  let thrown = lip.hold * weight * lip.surf.share;
  var height = max(level, bed + FILM_LIFT_M * weight - faded(weight));
  let seen = moist(across) || moist_around(across);
  if (!seen && weight > 0.0) {
    height = bed - BURIED_M;
  }
  height = max(height - lip.surf.form.drop * thrown, min(height, bed + FILM_LIFT_M));
  let out_to = across + lip.surf.coast.toward * (lip.surf.form.forward * thrown);
  let drop = dot(out_to, out_to) / (2.0 * shore.radius);
  let render_position = shore.centre_in_render + shore.east * out_to.x + shore.north * out_to.y + shore.up * (height - drop);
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
  out.lip = vec2<f32>(lip.hold * weight, weight * lip.surf.share * smoothstep(SURF_CALM_FROM_M, SURF_CALM_FULL_M, shore.tide - bed));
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

fn turned(p: vec2<f32>, by: vec2<f32>) -> vec2<f32> {
  return vec2<f32>(by.x * p.x - by.y * p.y, by.y * p.x + by.x * p.y);
}

fn froth(p: vec2<f32>, old: f32, eye_m: f32) -> vec2<f32> {
  let bent = p + (shore_noise(p * 0.5, 512) - 0.5) * 0.5 + (shore_noise(p * 2.0 + 17.0, 2048) - 0.5) * 0.16;
  let sunward = vec2<f32>(dot(water.sun_dir, shore.east), dot(water.sun_dir, shore.north)) * FOAM_SUN_STEP_M;
  let crisp = 1.0 - smoothstep(6.0, 20.0, eye_m);
  let keen = 1.0 - smoothstep(1.5, 5.0, eye_m);
  let broad = shore_noise(p + 31.0, 1024).y;
  let clump = shore_noise(turned(bent, FOAM_CLUMP), 1024).x;
  let lump = shore_noise(turned(bent, FOAM_LUMP), 1024);
  let shaded = shore_noise(turned(bent + sunward, FOAM_LUMP), 1024).x;
  let small = shore_noise(turned(bent, FOAM_SMALL), 1024).x;
  let tiny = shore_noise(turned(bent, FOAM_TINY), 1024).x;
  var form = 0.18 * broad + 0.28 * clump + 0.24 * lump.x + 0.18 * mix(0.5, small, crisp) + 0.12 * mix(0.5, tiny, keen);
  let laced = LACE_SHARE * old * (1.0 - smoothstep(0.5 * LACE_SEEN_M, LACE_SEEN_M, eye_m));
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

struct Drift {
  moved: vec4<f32>,
  east: vec4<f32>,
  north: vec4<f32>,
}

fn drift_at(at: Corners) -> Drift {
  let a = textureLoad(shore_drift, wrap_cell(clamp_cell(at.low)), 0);
  let b = textureLoad(shore_drift, wrap_cell(clamp_cell(at.low + vec2<i32>(1, 0))), 0);
  let c = textureLoad(shore_drift, wrap_cell(clamp_cell(at.low + vec2<i32>(0, 1))), 0);
  let d = textureLoad(shore_drift, wrap_cell(clamp_cell(at.low + vec2<i32>(1, 1))), 0);
  let moved = mix(mix(a, b, at.part.x), mix(c, d, at.part.x), at.part.y);
  return Drift(moved, mix(b - a, d - c, at.part.y) / shore.cell_m, mix(c - a, d - b, at.part.x) / shore.cell_m);
}

fn unstretched(east: vec2<f32>, north: vec2<f32>) -> f32 {
  let a = 1.0 - east.x;
  let b = -north.x;
  let c = -east.y;
  let d = 1.0 - north.y;
  return 0.5 * (length(vec2<f32>(a + d, c - b)) - length(vec2<f32>(a - d, b + c)));
}

struct Foams {
  left: vec2<f32>,
  ridden: vec2<f32>,
}

fn foams(across: vec2<f32>, along: vec2<f32>, ride: vec2<f32>, left: vec2<f32>, ridden: f32, eye_m: f32) -> Foams {
  let amount = clamp(left.x * 1.15 + left.y * 0.62, 0.0, 1.0);
  let base = shore.pattern + across + along;
  var place = array<vec2<f32>, 3>(base, base, base - ride);
  var share = vec3<f32>(0.0, 0.0, select(0.0, 1.0, ridden > 0.004));
  if (amount > 0.004) {
    let drift = drift_at(corners(across));
    let turn = abs(2.0 * fract(shore.time / FOAM_CYCLE_S) - 1.0);
    place[0] -= drift.moved.xy;
    place[1] -= drift.moved.zw;
    share.x = (1.0 - turn) * smoothstep(FOAM_KEPT_FROM, FOAM_KEPT_FULL, unstretched(drift.east.xy, drift.north.xy));
    share.y = turn * smoothstep(FOAM_KEPT_FROM, FOAM_KEPT_FULL, unstretched(drift.east.zw, drift.north.zw));
  }
  var made = array<vec2<f32>, 3>();
  for (var n = 0; n < 3; n++) {
    if (share[n] > 0.01) {
      made[n] = froth(place[n], select(clamp(1.0 - 2.0 * left.x, 0.0, 1.0), 0.0, n == 2), eye_m);
    }
  }
  let kept = share.x + share.y;
  let shown = mix(vec2<f32>(FOAM_EVEN), (made[0] * share.x + made[1] * share.y) / max(kept, 0.01), smoothstep(0.02, 0.35, kept));
  return Foams(foam_look(shown, amount, left.x, eye_m), foam_look(made[2], ridden, ridden, eye_m));
}

fn film_depth(across: vec2<f32>, weight: f32) -> f32 {
  let at = corners(across);
  return mix(shore.tide, sampled(shore_surface, at).x, weight) - sampled(shore_bed, at).z;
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
  let surf = uneven_lip(shore_surf(in.across, 0.0), in.across);
  let thrown = hold * surf.share;
  let ride = surf_ride(surf.coast.slope, surf.due, max(surf.breaker, 0.01));
  let rim = lip_rim(surf, thrown);
  if (rim.y > 0.0 && rim.x < TEAR_SHARE) {
    let torn_at = shore.pattern + in.across + surf.coast.toward * (surf.form.forward * thrown - ride);
    let torn = 0.6 * shore_noise(torn_at * 5.0, 5120).x + 0.4 * shore_noise(torn_at * 16.0 + 5.0, 16384).y;
    if (rim.x < TEAR_SHARE * rim.y * (torn - TEAR_FROM)) {
      discard;
    }
  }
  let thin = rim.y * (1.0 - smoothstep(0.0, RIM_SHARE, rim.x));
  let lifted = surf.form.rise - surf.form.drop * thrown;
  let shadow = lip_shadow(surf, thrown) * hold;
  let ahead = clamp(max(surf.form.foam, lip_splash(surf, thrown)) * in.lip.y, 0.0, 1.0);
  let along = lip_along(surf, thrown) * hold;
  let foamed = foams(in.across, surf.coast.toward * along, surf.coast.toward * ride, air.xy * (1.0 - ahead), ahead * mix(1.0, RIM_FOAM, thin), length(in.rel));
  let foam = vec2<f32>(max(foamed.left.x, foamed.ridden.x), select(foamed.left.y, foamed.ridden.y, foamed.ridden.x > foamed.left.x));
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
  let toward = surf.coast.toward;
  let across_lip = lip_normal(surf);
  let faced = -toward * (across_lip.x / max(across_lip.y, LIP_LEAST_UP));
  let tilt = mix(surface.yz, faced, hold);
  let leaning = shore.east * tilt.x + shore.north * tilt.y;
  var shored = shore_none();
  shored.weight = weight;
  shored.depth = max(depth, 0.0);
  shored.slope = vec2<f32>(dot(leaning, basis.ux), dot(leaning, basis.uy));
  shored.cover = foam.x;
  shored.relief = foam.y * (1.0 - 0.6 * shadow);
  shored.calm = hold * LIP_CALM;
  let outward = normalize(mix(up, (shore.east * toward.x + shore.north * toward.y) * across_lip.x + up * across_lip.y, hold));
  shored.below = select(0.0, 1.0, !from_air && water.cam_alt < in.lift + 0.05);
  let ray = normalize(in.rel);
  let fall = -dot(refract(ray, outward, SHORE_AIR_TO_WATER), up);
  let entering = smoothstep(0.0, 0.15, -dot(ray, outward));
  shored.high = clamp(lifted / max(surf.form.height, 0.1), 0.0, 1.0);
  shored.chord = mix(3.0 * surf.form.wide * sqrt(1.0 - shored.high), RIM_THICK_M, thin);
  shored.high = mix(shored.high, 1.0, thin);
  shored.under = shadow;
  shored.through = hold * entering * (1.0 - smoothstep(BODY_FALL_FROM, BODY_FALL_TO, fall));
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
