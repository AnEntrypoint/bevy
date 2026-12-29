@group(0) @binding(0) var<storage, read> shore: Shore;
@group(0) @binding(1) var bed_map: texture_2d<f32>;
@group(0) @binding(2) var water_in: texture_2d<f32>;
@group(0) @binding(3) var water_out: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var air_in: texture_2d<f32>;
@group(0) @binding(5) var air_out: texture_storage_2d<rgba32float, write>;
@group(0) @binding(6) var drift_in: texture_2d<f32>;
@group(0) @binding(7) var drift_out: texture_storage_2d<rgba32float, write>;
@group(0) @binding(8) var<storage, read> drive: array<f32>;
@group(0) @binding(9) var surface_out: texture_storage_2d<rgba32float, write>;
@group(0) @binding(10) var<storage, read_write> spray: array<Droplet>;
@group(0) @binding(11) var<storage, read> touches: array<Touch>;

struct Touch {
  at: vec2<f32>,
  radius: f32,
  push: f32,
  along: vec2<f32>,
  wet: f32,
  foam: f32,
}

struct Droplet {
  place: vec3<f32>,
  life: f32,
  velocity: vec3<f32>,
  span: f32,
}

const GRAVITY: f32 = 9.81;
const DRY_M: f32 = 0.0005;
const DEPTH_CAP_M: f32 = 6.0;
const SPEED_SHARE: f32 = 0.24;
const STABLE_SHARE: f32 = 0.95;
const LEAST_SPEED_SHARE: f32 = 0.01;
const CROSSING_UNKNOWN_M_S: f32 = 1000.0;
const DRAG: f32 = 0.006;
const DRAG_DEPTH_MIN_M: f32 = 0.004;
const ADVECTION_DEPTH_MIN_M: f32 = 0.02;
const SEEP_M_S: f32 = 0.0007;
const SEEP_ABOVE_M: f32 = 0.05;
const SPONGE_M: f32 = 11.0;
const SPONGE_RATE: f32 = 7.0;
const OPEN_FROM_M: f32 = 0.3;
const OPEN_FULL_M: f32 = 0.9;
const CARRIED_FROM_M: f32 = 0.3;
const CARRIED_FULL_M: f32 = 1.0;
const CARRIED_RATE: f32 = 1.0;
const BREAK_ONSET: f32 = 0.2;
const BREAK_FULL: f32 = 0.5;
const BREAK_LIFE: f32 = 5.0;
const DRIVE_SIDE: i32 = 81;
const DRIVE_DEPTH_MIN_M: f32 = 0.5;
const DRIFT_EVEN_M: f32 = 0.6;
const DRIFT_EVEN_RATE: f32 = 6.0;
const DRIFT_STRETCHED_RATE: f32 = 40.0;
const DRIFT_SQUEEZED_RATE: f32 = 40.0;
const DRIFT_EVEN_MOST: f32 = 0.5;
const PACE_RATE: f32 = 10.0;
const PACE_SHARED: f32 = 0.2;
const NO_SURFACE_M: f32 = 0.06;
const DRY_SINK_M: f32 = 0.004;
const FILM_FULL_M: f32 = 0.004;
const OBSTACLE_FILM_M: f32 = 0.1;
const OBSTACLE_RAISED_M: f32 = 0.02;
const TOUCH_REACH: f32 = 1.5;
const BLOCK: i32 = 8;
const BLOCK_LANES: i32 = 64;

var<workgroup> tile_water: array<vec4<f32>, 121>;
var<workgroup> tile_bed: array<f32, 121>;
var<workgroup> tile_top: array<vec2<f32>, 144>;

fn touching() -> u32 {
  return min(shore.touches, arrayLength(&touches));
}

fn across_of(cell: vec2<i32>, part: vec2<f32>) -> vec2<f32> {
  return (vec2<f32>(cell - shore.origin) + part) * shore.cell_m - shore.half_m;
}

fn bell(across: vec2<f32>, body: Touch) -> f32 {
  let d = (across - body.at) / (body.radius * TOUCH_REACH);
  let left = max(1.0 - dot(d, d), 0.0);
  return left * left;
}

fn nudge(across: vec2<f32>) -> vec2<f32> {
  var sum = vec2<f32>(0.0);
  for (var n = 0u; n < touching(); n++) {
    let body = touches[n];
    sum += (body.along + (across - body.at) / body.radius * body.push) * bell(across, body);
  }
  return sum * (shore.step_s / max(shore.frame_s, shore.step_s));
}

fn speed_limit(mean_depth: f32, crossing: f32) -> f32 {
  let reach = shore.step_s / shore.cell_m;
  let left = STABLE_SHARE - reach * sqrt(2.0 * GRAVITY * mean_depth);
  return clamp(max(left - abs(crossing) * reach, 0.5 * left), LEAST_SPEED_SHARE, SPEED_SHARE) / reach;
}

fn nudged(speed: f32, more: f32, near: vec2<f32>, far: vec2<f32>) -> f32 {
  if (max(near.x + near.y, far.x + far.y) - max(near.y, far.y) <= DRY_M) {
    return 0.0;
  }
  let limit = speed_limit(0.5 * (near.x + far.x), CROSSING_UNKNOWN_M_S);
  return clamp(speed + more, -limit, limit);
}

fn inside(cell: vec2<i32>, origin: vec2<i32>) -> bool {
  let d = cell - origin;
  return all(d >= vec2<i32>(0)) && all(d < vec2<i32>(shore.size));
}

fn cell_of(texel: vec2<u32>) -> vec2<i32> {
  let base = wrap_cell(shore.origin);
  let ahead = vec2<i32>(texel) - base;
  return shore.origin + select(ahead, ahead + shore.size, ahead < vec2<i32>(0));
}

fn ground(cell: vec2<i32>) -> f32 {
  return max(textureLoad(bed_map, wrap_cell(clamp_cell(cell)), 0).x, shore.tide - DEPTH_CAP_M);
}

fn block_cell(group: vec3<u32>, before: i32, side: i32, n: i32) -> vec2<i32> {
  return shore.origin + vec2<i32>(group.xy) * BLOCK - before + vec2<i32>(n % side, n / side);
}

fn gather_water(group: vec3<u32>, member: u32, side: i32) {
  for (var n = i32(member); n < side * side; n += BLOCK_LANES) {
    let cell = block_cell(group, 1, side, n);
    tile_water[n] = water_at(cell);
    tile_bed[n] = ground(cell);
  }
  workgroupBarrier();
}

fn driven_from(first: i32, cell: vec2<i32>) -> f32 {
  let at = clamp((vec2<f32>(cell - shore.origin) + 0.5) / f32(shore.size), vec2<f32>(0.0), vec2<f32>(1.0)) * f32(DRIVE_SIDE - 1);
  let middle = clamp(vec2<i32>(floor(at + 0.5)), vec2<i32>(1), vec2<i32>(DRIVE_SIDE - 2));
  let part = at - vec2<f32>(middle);
  let before = 0.5 * (0.5 - part) * (0.5 - part);
  let own = 0.75 - part * part;
  let after = 0.5 * (0.5 + part) * (0.5 + part);
  let base = first + middle.y * DRIVE_SIDE + middle.x;
  let bottom = drive[base - DRIVE_SIDE - 1] * before.x + drive[base - DRIVE_SIDE] * own.x + drive[base - DRIVE_SIDE + 1] * after.x;
  let across = drive[base - 1] * before.x + drive[base] * own.x + drive[base + 1] * after.x;
  let top = drive[base + DRIVE_SIDE - 1] * before.x + drive[base + DRIVE_SIDE] * own.x + drive[base + DRIVE_SIDE + 1] * after.x;
  return bottom * before.y + across * own.y + top * after.y;
}

fn driven(cell: vec2<i32>) -> f32 {
  return driven_from(0, cell);
}

fn carried(bed: f32) -> f32 {
  return smoothstep(CARRIED_FROM_M, CARRIED_FULL_M, shore.tide - bed);
}

fn risen(cell: vec2<i32>, bed: f32) -> f32 {
  let share = carried(bed);
  if (share <= 0.0) {
    return 0.0;
  }
  return share * (driven(cell) - driven_from(DRIVE_SIDE * DRIVE_SIDE, cell)) * shore.step_s / max(shore.frame_s, shore.step_s);
}

fn lean(cell: vec2<i32>, bed: f32, far_cell: vec2<i32>, far_bed: f32) -> f32 {
  let share = 0.5 * (carried(bed) + carried(far_bed));
  if (share <= 0.0) {
    return 0.0;
  }
  return share * (driven(clamp_cell(far_cell)) - driven(cell));
}

fn openness(bed: f32) -> f32 {
  return smoothstep(OPEN_FROM_M, OPEN_FULL_M, shore.tide - bed);
}

fn wanted(cell: vec2<i32>, bed: f32) -> vec3<f32> {
  let swell = (driven(cell) - shore.tide) * openness(bed);
  let depth = max(shore.tide + swell - bed, 0.0);
  return vec3<f32>(depth, shore.inward * (swell * sqrt(GRAVITY / max(shore.tide - bed, DRIVE_DEPTH_MIN_M)) * (1.0 - carried(bed))));
}

fn water_at(asked: vec2<i32>) -> vec4<f32> {
  let cell = clamp_cell(asked);
  if (inside(cell, shore.previous_origin)) {
    return textureLoad(water_in, wrap_cell(cell), 0);
  }
  return vec4<f32>(wanted(cell, ground(cell)), 0.0);
}

fn sponge(cell: vec2<i32>, bed: f32) -> f32 {
  let from_low = vec2<f32>(cell - shore.origin) + 0.5;
  let from_high = f32(shore.size) - from_low;
  let nearest = min(min(from_low.x, from_low.y), min(from_high.x, from_high.y)) * shore.cell_m;
  let depth = clamp(1.0 - nearest / SPONGE_M, 0.0, 1.0);
  return 1.0 - exp(-shore.step_s * (SPONGE_RATE * depth * depth * openness(bed) + CARRIED_RATE * carried(bed)));
}

fn passing(speed: f32, low: vec2<f32>, high: vec2<f32>) -> f32 {
  let sill = max(low.y, high.y);
  let low_top = low.x + low.y;
  let high_top = high.x + high.y;
  let still = max(low_top, high_top);
  let top = select(select(still, high_top, speed < 0.0), low_top, speed > 0.0);
  return speed * max(top - sill, 0.0);
}

@compute @workgroup_size(8, 8)
fn continuity(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) lane: vec3<u32>, @builtin(local_invocation_index) member: u32) {
  gather_water(group, member, 10);
  if (any(vec2<i32>(id.xy) >= vec2<i32>(shore.size))) {
    return;
  }
  let cell = shore.origin + vec2<i32>(id.xy);
  let k = (i32(lane.y) + 1) * 10 + i32(lane.x) + 1;
  let here = tile_water[k];
  let west = tile_water[k - 1];
  let east = tile_water[k + 1];
  let south = tile_water[k - 10];
  let north = tile_water[k + 10];
  let bed = tile_bed[k];
  let own = vec2<f32>(here.x, bed);
  let out_x = passing(here.y, own, vec2<f32>(east.x, tile_bed[k + 1]));
  let in_x = passing(west.y, vec2<f32>(west.x, tile_bed[k - 1]), own);
  let out_y = passing(here.z, own, vec2<f32>(north.x, tile_bed[k + 10]));
  let in_y = passing(south.z, vec2<f32>(south.x, tile_bed[k - 10]), own);
  var depth = max(here.x - (out_x - in_x + out_y - in_y) * shore.step_s / shore.cell_m + risen(cell, bed), 0.0);
  depth = max(depth - select(0.0, SEEP_M_S * shore.step_s, bed > shore.tide + SEEP_ABOVE_M), 0.0);
  depth = mix(depth, wanted(cell, bed).x, sponge(cell, bed));
  textureStore(water_out, wrap_cell(cell), vec4<f32>(depth, here.yzw));
}

struct Patch {
  cells: array<vec4<f32>, 16>,
  beds: array<f32, 16>,
}

fn slot(x: i32, y: i32) -> i32 {
  return (y + 1) * 4 + x + 1;
}

fn face_speed(speed: f32, along: vec4<f32>, before: f32, after: f32, side_low: f32, side_high: f32, flux_low: f32, flux_high: f32, near: vec2<f32>, far: vec2<f32>, slowed: f32, crossing: f32, leaning: f32) -> f32 {
  let near_top = near.x + near.y;
  let far_top = far.x + far.y;
  if (max(near_top, far_top) - max(near.y, far.y) <= DRY_M) {
    return 0.0;
  }
  let mean_depth = 0.5 * (near.x + far.x);
  let flux_near = 0.5 * (along.x + along.y);
  let flux_far = 0.5 * (along.y + along.z);
  let carried_near = select(speed, before, flux_near >= 0.0);
  let carried_far = select(after, speed, flux_far >= 0.0);
  let lengthwise = flux_far * carried_far - flux_near * carried_near - speed * (flux_far - flux_near);
  let carried_low = select(speed, side_low, flux_low >= 0.0);
  let carried_high = select(side_high, speed, flux_high >= 0.0);
  let sideways = flux_high * carried_high - flux_low * carried_low - speed * (flux_high - flux_low);
  let push = (lengthwise + sideways) / max(mean_depth, ADVECTION_DEPTH_MIN_M) + GRAVITY * (far_top - near_top - leaning);
  let moved = speed - push * shore.step_s / shore.cell_m;
  let limit = speed_limit(mean_depth, crossing);
  return clamp(moved / (1.0 + shore.step_s * DRAG * slowed / max(mean_depth, DRAG_DEPTH_MIN_M)), -limit, limit);
}

@compute @workgroup_size(8, 8)
fn momentum(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) lane: vec3<u32>, @builtin(local_invocation_index) member: u32) {
  gather_water(group, member, 11);
  if (any(vec2<i32>(id.xy) >= vec2<i32>(shore.size))) {
    return;
  }
  let cell = shore.origin + vec2<i32>(id.xy);
  let at = (i32(lane.y) + 1) * 11 + i32(lane.x) + 1;
  var near: Patch;
  for (var y = -1; y <= 2; y++) {
    for (var x = -1; x <= 2; x++) {
      if (max(x, y) == 2 && min(x, y) != 0) {
        continue;
      }
      let k = slot(x, y);
      near.cells[k] = tile_water[at + y * 11 + x];
      near.beds[k] = tile_bed[at + y * 11 + x];
    }
  }
  var flux_x: array<f32, 9>;
  var flux_y: array<f32, 9>;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let k = slot(x, y);
      let into = (y + 1) * 3 + x + 1;
      let own = vec2<f32>(near.cells[k].x, near.beds[k]);
      if (x < 1 || y == 0) {
        flux_x[into] = passing(near.cells[k].y, own, vec2<f32>(near.cells[k + 1].x, near.beds[k + 1]));
      }
      if (y < 1 || x == 0) {
        flux_y[into] = passing(near.cells[k].z, own, vec2<f32>(near.cells[k + 4].x, near.beds[k + 4]));
      }
    }
  }
  let c = slot(0, 0);
  let here = near.cells[c];
  let own = vec2<f32>(here.x, near.beds[c]);
  let east = vec2<f32>(near.cells[c + 1].x, near.beds[c + 1]);
  let north = vec2<f32>(near.cells[c + 4].x, near.beds[c + 4]);
  let speed = length(vec2<f32>(0.5 * (near.cells[c - 1].y + here.y), 0.5 * (near.cells[c - 4].z + here.z)));
  var u = face_speed(
    here.y,
    vec4<f32>(flux_x[3], flux_x[4], flux_x[5], 0.0),
    near.cells[c - 1].y,
    near.cells[c + 1].y,
    near.cells[c - 4].y,
    near.cells[c + 4].y,
    0.5 * (flux_y[1] + flux_y[2]),
    0.5 * (flux_y[4] + flux_y[5]),
    own,
    east,
    speed,
    0.25 * (here.z + near.cells[c - 4].z + near.cells[c + 1].z + near.cells[c - 3].z),
    lean(cell, own.y, cell + vec2<i32>(1, 0), east.y)
  );
  var v = face_speed(
    here.z,
    vec4<f32>(flux_y[1], flux_y[4], flux_y[7], 0.0),
    near.cells[c - 4].z,
    near.cells[c + 4].z,
    near.cells[c - 1].z,
    near.cells[c + 1].z,
    0.5 * (flux_x[3] + flux_x[6]),
    0.5 * (flux_x[4] + flux_x[7]),
    own,
    north,
    speed,
    0.25 * (here.y + near.cells[c - 1].y + near.cells[c + 4].y + near.cells[c + 3].y),
    lean(cell, own.y, cell + vec2<i32>(0, 1), north.y)
  );
  if (shore.touches > 0u) {
    u = nudged(u, nudge(across_of(cell, vec2<f32>(1.0, 0.5))).x, own, east);
    v = nudged(v, nudge(across_of(cell, vec2<f32>(0.5, 1.0))).y, own, north);
  }
  let share = sponge(cell, own.y);
  if (share > 0.0) {
    let sea = wanted(cell, own.y);
    u = mix(u, sea.y, share);
    v = mix(v, sea.z, share);
  }
  let rising = -(flux_x[4] - flux_x[3] + flux_y[4] - flux_y[1]) / shore.cell_m;
  let celerity = sqrt(GRAVITY * max(here.x, 0.01));
  let onset = smoothstep(BREAK_ONSET, BREAK_FULL, rising / celerity) * smoothstep(0.05, 0.14, here.x) * (1.0 - share);
  let kept = here.w * exp(-shore.step_s * GRAVITY / (BREAK_LIFE * celerity));
  textureStore(water_out, wrap_cell(cell), vec4<f32>(here.x, u, v, max(kept, onset)));
}

fn old_air(cell: vec2<i32>) -> vec4<f32> {
  if (all(cell == clamp_cell(cell)) && inside(cell, shore.previous_origin)) {
    return textureLoad(air_in, wrap_cell(cell), 0);
  }
  return vec4<f32>(0.0);
}

fn old_drift(cell: vec2<i32>) -> vec4<f32> {
  let held = clamp(cell, shore.previous_origin, shore.previous_origin + vec2<i32>(shore.size - 1));
  return textureLoad(drift_in, wrap_cell(held), 0);
}

fn air_from(at: vec2<f32>) -> vec4<f32> {
  let low = vec2<i32>(floor(at));
  let part = at - floor(at);
  return mix(
    mix(old_air(low), old_air(low + vec2<i32>(1, 0)), part.x),
    mix(old_air(low + vec2<i32>(0, 1)), old_air(low + vec2<i32>(1, 1)), part.x),
    part.y
  );
}

fn drift_from(at: vec2<f32>) -> vec4<f32> {
  let low = vec2<i32>(floor(at));
  let part = at - floor(at);
  return mix(
    mix(old_drift(low), old_drift(low + vec2<i32>(1, 0)), part.x),
    mix(old_drift(low + vec2<i32>(0, 1)), old_drift(low + vec2<i32>(1, 1)), part.x),
    part.y
  );
}

fn settled_now(cell: vec2<i32>) -> vec4<f32> {
  return textureLoad(water_in, wrap_cell(clamp_cell(cell)), 0);
}

fn flow_of(here: vec4<f32>, west: vec4<f32>, south: vec4<f32>) -> vec4<f32> {
  return vec4<f32>(0.5 * (here.y + west.y), 0.5 * (here.z + south.z), here.x, here.w);
}

fn flowing_now(cell: vec2<i32>) -> vec4<f32> {
  return flow_of(settled_now(cell), settled_now(cell - vec2<i32>(1, 0)), settled_now(cell - vec2<i32>(0, 1)));
}

const TORN_SHEARED: vec2<f32> = vec2<f32>(0.6, 0.9);
const TORN_SQUEEZED: vec2<f32> = vec2<f32>(1.3, 1.9);
const DRIFT_LEAK_PER_S: f32 = 0.25;
const TORN_LEAK_PER_S: f32 = 6.0;
const AGED_MOST_S: f32 = 0.25;
const TORN_SWIRLED: vec2<f32> = vec2<f32>(0.25, 0.6);

fn foam_sides(east: vec2<f32>, north: vec2<f32>) -> vec2<f32> {
  let a = 1.0 - east.x;
  let b = -north.x;
  let c = -east.y;
  let d = 1.0 - north.y;
  let turned_by = length(vec2<f32>(a + d, c - b));
  let sheared = length(vec2<f32>(a - d, b + c));
  return 0.5 * vec2<f32>(turned_by - sheared, turned_by + sheared);
}

fn lip_at(cell: vec2<i32>) -> vec4<f32> {
  let at = clamp((vec2<f32>(cell - shore.origin) + 0.5) / f32(shore.size), vec2<f32>(0.0), vec2<f32>(1.0)) * f32(DRIVE_SIDE - 1);
  let low = min(vec2<i32>(floor(at)), vec2<i32>(DRIVE_SIDE - 2));
  let part = at - vec2<f32>(low);
  let base = 2 * DRIVE_SIDE * DRIVE_SIDE + (low.y * DRIVE_SIDE + low.x) * 4;
  var held: array<vec4<f32>, 4>;
  for (var n = 0; n < 4; n++) {
    let first = base + ((n / 2) * DRIVE_SIDE + n % 2) * 4;
    held[n] = vec4<f32>(drive[first], drive[first + 1], drive[first + 2], drive[first + 3]);
  }
  return mix(mix(held[0], held[1], part.x), mix(held[2], held[3], part.x), part.y);
}

@compute @workgroup_size(8, 8)
fn carry(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(vec2<i32>(id.xy) >= vec2<i32>(shore.size))) {
    return;
  }
  let cell = cell_of(id.xy);
  let flow = flowing_now(cell);
  let speed = length(flow.xy);
  let reach = shore.frame_s / shore.cell_m;
  let own = old_air(cell);
  var fresh = 0.0;
  var lace = own.y;
  var drift = old_drift(cell);
  if (speed > 0.001) {
    let heading = flow.xy / speed;
    let lip = lip_at(cell);
    let rolled = flow.xy + heading * (flow.w * 0.6 * sqrt(GRAVITY * flow.z) * smoothstep(0.05, 0.4, speed));
    let wanted_pace = mix(rolled, lip.xy, lip.z);
    let aside = i32(ceil(DRIFT_EVEN_M / shore.cell_m));
    let pace = mix(drift.zw, wanted_pace, 1.0 - exp(-shore.frame_s * PACE_RATE));
    let back = vec2<f32>(cell) - pace * reach;
    let from_cell = vec2<i32>(floor(back + 0.5));
    let west = old_drift(from_cell - vec2<i32>(aside, 0));
    let east = old_drift(from_cell + vec2<i32>(aside, 0));
    let south = old_drift(from_cell - vec2<i32>(0, aside));
    let north = old_drift(from_cell + vec2<i32>(0, aside));
    let around = 0.25 * (west + east + south + north);
    let carried_air = air_from(back);
    fresh = max(carried_air.x, lip.w);
    lace = carried_air.y;
    let span = 2.0 * f32(aside) * shore.cell_m;
    let east_drift = (east.xy - west.xy) / span;
    let north_drift = (north.xy - south.xy) / span;
    let sides = foam_sides(east_drift, north_drift);
    let rate = DRIFT_EVEN_RATE + DRIFT_STRETCHED_RATE * (1.0 - smoothstep(0.4, 0.8, sides.x)) + DRIFT_SQUEEZED_RATE * smoothstep(1.6, 3.0, sides.y);
    let evened = (around.xy - old_drift(from_cell).xy) * min(1.0 - exp(-shore.frame_s * rate), DRIFT_EVEN_MOST);
    drift = vec4<f32>(drift_from(back).xy + evened + pace * shore.frame_s, mix(pace, around.zw, PACE_SHARED));
    let swirled = abs(atan2(north_drift.x - east_drift.y, 2.0 - east_drift.x - north_drift.y));
    let torn = max(max(1.0 - smoothstep(TORN_SHEARED.x, TORN_SHEARED.y, sides.x), smoothstep(TORN_SQUEEZED.x, TORN_SQUEEZED.y, sides.y)), smoothstep(TORN_SWIRLED.x, TORN_SWIRLED.y, swirled));
    drift = vec4<f32>(drift.xy * exp(-shore.frame_s * (DRIFT_LEAK_PER_S + TORN_LEAK_PER_S * torn)), drift.zw);
  } else {
    fresh = own.x;
    drift = vec4<f32>(drift.xy, 0.0, 0.0);
  }
  textureStore(air_out, vec2<i32>(id.xy), vec4<f32>(fresh, lace, own.zw));
  textureStore(drift_out, vec2<i32>(id.xy), drift);
}

@compute @workgroup_size(8, 8)
fn react(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(vec2<i32>(id.xy) >= vec2<i32>(shore.size))) {
    return;
  }
  let cell = cell_of(id.xy);
  let dt = shore.frame_s;
  let aged = max(dt, min(shore.surf_passed, AGED_MOST_S));
  let here = settled_now(cell);
  let west = settled_now(cell - vec2<i32>(1, 0));
  let south = settled_now(cell - vec2<i32>(0, 1));
  let flow = flow_of(here, west, south);
  let depth = flow.z;
  let speed = length(flow.xy);
  let aired = textureLoad(air_in, vec2<i32>(id.xy), 0);
  let spreading = clamp((here.y - west.y + here.z - south.z) / shore.cell_m, -4.0, 4.0);
  let wet_now = smoothstep(0.0008, 0.003, depth);

  let rolling = flow.w * smoothstep(0.05, 0.16, depth) * 2.6;
  let leading = smoothstep(0.35, 1.3, speed) * smoothstep(0.004, 0.012, depth) * (1.0 - smoothstep(0.05, 0.13, depth)) * smoothstep(0.1, 1.2, -spreading) * 3.0;
  var fresh = 1.0 - (1.0 - clamp(aired.x, 0.0, 1.0)) * exp(-dt * (rolling + leading) * wet_now);
  var lace = clamp(aired.y, 0.0, 1.0);
  let settling = fresh * (1.0 - exp(-aged * mix(1.6, 0.9, wet_now)));
  fresh = (fresh - settling) * exp(-dt * max(spreading, 0.0) * 0.5);
  lace = min(lace + settling * 0.75, 1.0);
  lace *= exp(-aged * mix(0.34, 0.22, wet_now) - dt * 0.45 * max(spreading, 0.0));
  lace = select(lace, 0.0, lace < 0.002);
  fresh = select(fresh, 0.0, fresh < 0.002);
  let shown = shore.strength > 0.0;
  lace = select(0.0, lace, shown);

  let sand = textureLoad(bed_map, vec2<i32>(id.xy), 0).z;
  let damp_floor = 0.75 * (1.0 - smoothstep(0.02, 0.4, sand - shore.tide));
  let drying = exp(-dt / mix(34.0, 90.0, damp_floor));
  var wet = max(max(aired.z * drying, wet_now), damp_floor);
  var sheen = max(aired.w * exp(-dt / 2.6), wet_now);
  for (var n = 0u; n < touching(); n++) {
    let body = touches[n];
    let mark = bell(across_of(cell, vec2<f32>(0.5)), body);
    wet = max(wet, body.wet * smoothstep(0.05, 0.4, mark));
    sheen = max(sheen, body.wet * 0.8 * smoothstep(0.1, 0.6, mark));
    fresh = max(fresh, body.foam * mark * wet_now);
  }
  fresh = select(0.0, fresh, shown);
  textureStore(air_out, vec2<i32>(id.xy), vec4<f32>(fresh, lace, wet, sheen));

  textureStore(drift_out, vec2<i32>(id.xy), textureLoad(drift_in, vec2<i32>(id.xy), 0));
}

fn top_at(at: vec2<i32>) -> vec2<f32> {
  let water = settled_now(at);
  let held = textureLoad(bed_map, wrap_cell(clamp_cell(at)), 0);
  let bed = max(held.x, shore.tide - DEPTH_CAP_M);
  let roller = 0.16 * smoothstep(0.0, 1.0, water.w) * min(water.x, 0.6);
  let full = select(FILM_FULL_M, OBSTACLE_FILM_M, held.w > OBSTACLE_RAISED_M);
  return vec2<f32>(bed + water.x + roller, smoothstep(DRY_M, full, water.x));
}

fn smooth_top(middle: i32, x: i32, y: i32) -> vec2<f32> {
  var sum = 0.0;
  var weight = 0.0;
  for (var j = -1; j <= 1; j++) {
    for (var i = -1; i <= 1; i++) {
      let top = tile_top[middle + (y + j) * 12 + x + i];
      let share = f32((2 - abs(i)) * (2 - abs(j))) * top.y;
      sum += share * top.x;
      weight += share;
    }
  }
  return vec2<f32>(sum / max(weight, 0.0001), weight);
}

@compute @workgroup_size(8, 8)
fn compose_surface(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) lane: vec3<u32>, @builtin(local_invocation_index) member: u32) {
  for (var n = i32(member); n < 144; n += BLOCK_LANES) {
    tile_top[n] = top_at(block_cell(group, 2, 12, n));
  }
  workgroupBarrier();
  if (any(vec2<i32>(id.xy) >= vec2<i32>(shore.size))) {
    return;
  }
  let texel = wrap_cell(shore.origin + vec2<i32>(id.xy));
  let at = (i32(lane.y) + 2) * 12 + i32(lane.x) + 2;
  let here = textureLoad(bed_map, texel, 0);
  let middle = smooth_top(at, 0, 0);
  if (middle.y <= 0.0001) {
    textureStore(surface_out, texel, vec4<f32>(here.z - NO_SURFACE_M, 0.0, 0.0, 0.0));
    return;
  }
  let west = smooth_top(at, -1, 0);
  let east = smooth_top(at, 1, 0);
  let south = smooth_top(at, 0, -1);
  let north = smooth_top(at, 0, 1);
  let w = select(middle.x, west.x, west.y > 0.0001);
  let e = select(middle.x, east.x, east.y > 0.0001);
  let s = select(middle.x, south.x, south.y > 0.0001);
  let n = select(middle.x, north.x, north.y > 0.0001);
  let slope = vec2<f32>(e - w, n - s) / (2.0 * shore.cell_m);
  let bend = (w + e + s + n - 4.0 * middle.x) / (shore.cell_m * shore.cell_m);
  let dry_sand = tile_top[at].y <= 0.0 && here.w <= OBSTACLE_RAISED_M;
  let level = select(middle.x, min(middle.x, here.z - DRY_SINK_M), dry_sand);
  textureStore(surface_out, texel, vec4<f32>(level, slope, bend));
}

@compute @workgroup_size(8, 8)
fn compose_foam(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(vec2<i32>(id.xy) >= vec2<i32>(shore.size))) {
    return;
  }
  let cell = cell_of(id.xy);
  var sum = vec4<f32>(0.0);
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      sum += textureLoad(air_in, wrap_cell(clamp_cell(cell + vec2<i32>(x, y))), 0) * f32((2 - abs(x)) * (2 - abs(y)));
    }
  }
  textureStore(air_out, vec2<i32>(id.xy), sum / 16.0);
  textureStore(drift_out, vec2<i32>(id.xy), textureLoad(drift_in, vec2<i32>(id.xy), 0));
}

fn dice(a: u32, b: u32) -> f32 {
  var h = (a * 1597334673u) ^ (b * 3812015801u);
  h = (h ^ (h >> 16u)) * 73244475u;
  h = (h ^ (h >> 16u)) * 73244475u;
  return f32((h ^ (h >> 16u)) >> 8u) / 16777216.0;
}

@compute @workgroup_size(64)
fn fling(@builtin(global_invocation_id) id: vec3<u32>) {
  if (id.x >= arrayLength(&spray)) {
    return;
  }
  let dt = shore.frame_s;
  var drop = spray[id.x];
  let slid = vec2<f32>(shore.previous_origin - shore.origin) * shore.cell_m;
  let kept = all(abs(slid) < vec2<f32>(2.0 * shore.half_m));
  let mist = id.x % 4u != 0u;
  if (drop.life > 0.0 && kept) {
    let held = exp(-dt * select(0.35, 2.4, mist));
    let across = mix(shore.wind * select(0.3, 0.9, mist), drop.velocity.xy, held);
    let fall = drop.velocity.z * held - dt * select(9.81, 2.6, mist);
    let place = drop.place + vec3<f32>(slid + across * dt, fall * dt);
    let cell = shore.origin + vec2<i32>(floor(place.xy / shore.cell_m));
    var life = drop.life - dt;
    if (!inside(cell, shore.origin)) {
      life = 0.0;
    } else if (place.z < ground(cell) + settled_now(cell).x) {
      life = 0.0;
    }
    spray[id.x] = Droplet(place, life, vec3<f32>(across, fall), drop.span);
    return;
  }
  let pick = vec2<f32>(dice(id.x, shore.seed), dice(id.x ^ 0x5bd1e995u, shore.seed)) * f32(shore.size);
  let cell = shore.origin + min(vec2<i32>(pick), vec2<i32>(shore.size - 1));
  let flow = flowing_now(cell);
  let chance = dice(id.x + 77u, shore.seed ^ 0x9e3779b9u);
  if (flow.z < 0.08 || flow.w < 0.35 + 0.6 * chance) {
    spray[id.x] = Droplet(vec3<f32>(0.0), 0.0, vec3<f32>(0.0), 0.0);
    return;
  }
  let speed = max(length(flow.xy), 0.01);
  let away = flow.xy / speed * (0.5 * sqrt(GRAVITY * flow.z));
  let angle = 6.2831853 * dice(id.x + 13u, shore.seed);
  let scatter = vec2<f32>(cos(angle), sin(angle)) * (0.2 + 0.5 * chance);
  let up = mix(0.6, 2.7, dice(id.x + 29u, shore.seed)) * flow.w * smoothstep(0.05, 0.5, flow.z) * select(1.15, 0.75, mist);
  let span = mix(0.45, 1.25, dice(id.x + 41u, shore.seed));
  let place = vec3<f32>(pick * shore.cell_m, ground(cell) + flow.z + 0.04);
  spray[id.x] = Droplet(place, span, vec3<f32>(flow.xy + away + scatter, up), span);
}