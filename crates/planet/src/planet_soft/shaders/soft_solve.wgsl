struct Node {
  at: vec4<f32>,
  velocity: vec4<f32>,
  before: vec4<f32>,
  last: vec4<f32>,
  home: vec4<f32>,
}

struct Slot {
  base: u32,
  kind: f32,
  spacing: vec2<f32>,
  wraps: bool,
  wind: vec3<f32>,
  flutter: f32,
  gust: vec4<f32>,
  sea: vec4<f32>,
  slope: vec4<f32>,
  motion: vec4<f32>,
  stuff: vec4<f32>,
}

@group(0) @binding(0) var params: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> nodes: array<Node>;
@group(0) @binding(2) var pose: texture_storage_2d<rgba32float, write>;

const LANES: u32 = 256u;
const SUBSTEPS: u32 = 5u;
const STEP_S: f32 = 0.016666667;
const LINK_TURNS: u32 = 12u;
const GRAVITY: f32 = 9.81;
const AIR_PUSH: f32 = 1.3;
const AIR_PUSH_MOST: f32 = 160.0;
const AIR_DRAG: f32 = 0.12;
const NET_SOLIDITY: f32 = 0.16;
const JELLY_AIR: f32 = 0.05;
const WATER_PUSH: f32 = 60.0;
const WATER_DRAG: f32 = 6.0;
const BUOYANCY: f32 = 0.97;
const OWN_DAMPING: f32 = 0.35;
const JELLY_DAMPING: f32 = 3.2;
const SPEED_MOST: f32 = 9.0;
const TETHER_SLACK: f32 = 1.02;
const TETHER_EXTRA_M: f32 = 0.004;
const SKIN_M: f32 = 0.012;
const GRIP: f32 = 0.55;
const WET_IN: f32 = 3.0;
const WET_RAIN: f32 = 0.15;
const WET_OUT: f32 = 0.012;
const WET_WEIGHT: f32 = 0.6;

var<workgroup> positions: array<f32, SIDE * SIDE * 3u>;
var<workgroup> held_bits: array<u32, (SIDE * SIDE + 31u) / 32u>;
var<workgroup> ties: array<vec4<f32>, PINS>;
var<workgroup> knots: array<vec3<f32>, PINS>;
var<workgroup> pushers: array<vec4<f32>, PUSHERS * 2>;
var<workgroup> floor_heights: array<f32, PATCH_SIDE * PATCH_SIDE>;

fn slot_of(row: u32) -> Slot {
  let origin = texel(row, T_ORIGIN);
  let grid = texel(row, T_GRID);
  let wind = texel(row, T_WIND);
  return Slot(
    row * SIDE * SIDE, origin.w, grid.xy, grid.w > 0.5, wind.xyz, wind.w, texel(row, T_GUST),
    texel(row, T_SEA), texel(row, T_SLOPE), texel(row, T_MOTION), texel(row, T_STUFF),
  );
}

fn is_held(index: u32) -> bool {
  return ((held_bits[index / 32u] >> (index % 32u)) & 1u) != 0u;
}

fn mass_share(index: u32) -> f32 {
  return select(1.0, 0.0, is_held(index));
}

fn position_of(index: u32) -> vec3<f32> {
  return vec3<f32>(positions[index * 3u], positions[index * 3u + 1u], positions[index * 3u + 2u]);
}

fn put_position(index: u32, at: vec3<f32>) {
  positions[index * 3u] = at.x;
  positions[index * 3u + 1u] = at.y;
  positions[index * 3u + 2u] = at.z;
}

fn neighbour(slot: Slot, column: i32, row: i32) -> u32 {
  let side = i32(SIDE);
  let c = select(clamp(column, 0, side - 1), (column + side) % side, slot.wraps);
  return u32(clamp(row, 0, side - 1) * side + c);
}

fn node_at(slot: Slot, column: i32, row: i32) -> vec3<f32> {
  return position_of(neighbour(slot, column, row));
}

fn gather_fixed(row: u32, slot: Slot, lane: u32) {
  for (var k = lane; k < u32(PINS); k += LANES) {
    let tie = texel(row, T_PINS + i32(k));
    ties[k] = tie;
    knots[k] = nodes[slot.base + u32(tie.y) * SIDE + u32(tie.x)].home.xyz;
  }
  for (var k = lane; k < u32(PUSHERS * 2); k += LANES) {
    pushers[k] = texel(row, T_PUSHERS + i32(k));
  }
  for (var k = lane; k < u32(PATCH_SIDE * PATCH_SIDE); k += LANES) {
    floor_heights[k] = texel(row, T_PATCH + i32(k / 4u))[k % 4u];
  }
}

fn load_nodes(slot: Slot, lane: u32) {
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    put_position(i, nodes[slot.base + i].at.xyz);
  }
  for (var word = lane; word < (SIDE * SIDE + 31u) / 32u; word += LANES) {
    var bits = 0u;
    for (var bit = 0u; bit < 32u && word * 32u + bit < SIDE * SIDE; bit++) {
      let home_w = nodes[slot.base + word * 32u + bit].home.w;
      if (home_w < 0.0 && ties[u32(-home_w - 0.5)].z > 0.5) {
        bits |= 1u << bit;
      }
    }
    held_bits[word] = bits;
  }
}

fn unit_or(v: vec3<f32>, other: vec3<f32>) -> vec3<f32> {
  let size = length(v);
  return select(other, v / max(size, 1e-9), size > 1e-9);
}

fn water_depth(slot: Slot, at: vec3<f32>) -> f32 {
  return slot.sea.x + slot.slope.x * at.x + slot.slope.y * at.z - at.y;
}

fn flutter(slot: Slot, at: vec3<f32>) -> vec3<f32> {
  let speed = length(slot.wind);
  let ahead = unit_or(slot.wind, vec3<f32>(1.0, 0.0, 0.0));
  let aside = unit_or(cross(vec3<f32>(0.0, 1.0, 0.0), ahead), vec3<f32>(0.0, 0.0, 1.0));
  let along = dot(at, ahead);
  let a = sin(slot.gust.x + along * 1.5325 + dot(at, aside) * 0.9);
  let b = sin(slot.gust.y + along * 3.696 - at.y * 2.3);
  let c = sin(slot.gust.z + along * 7.57 + at.y * 3.1);
  return (aside * (a * 0.6 + b * 0.4) + vec3<f32>(0.0, 1.0, 0.0) * (b * 0.35 + c * 0.25) + ahead * (a * c * 0.3)) * (speed * slot.flutter);
}

fn forces(slot: Slot, lane: u32, h: f32) {
  let is_net = slot.kind == KIND_NET;
  let air_push = select(select(AIR_PUSH, AIR_PUSH * NET_SOLIDITY, is_net), JELLY_AIR, slot.wraps);
  let damping = select(OWN_DAMPING, JELLY_DAMPING, slot.wraps);
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let node = nodes[slot.base + i];
    if (is_held(i)) {
      nodes[slot.base + i].velocity = vec4<f32>(0.0);
      continue;
    }
    let c = i32(i % SIDE);
    let r = i32(i / SIDE);
    let n = unit_or(cross(node_at(slot, c + 1, r) - node_at(slot, c - 1, r), node_at(slot, c, r + 1) - node_at(slot, c, r - 1)), vec3<f32>(0.0, 1.0, 0.0));
    let wet = node.at.w;
    let at = position_of(i);
    let sunk = smoothstep(-0.02, 0.05, water_depth(slot, at));
    var v = node.velocity.xyz;
    v.y -= GRAVITY * (1.0 - BUOYANCY * sunk) * h;

    let blown = slot.wind + flutter(slot, at) - slot.motion.xyz - v;
    let square_on = dot(blown, n);
    let gale = air_push / (1.0 + wet * WET_WEIGHT) * abs(square_on) * abs(square_on);
    let eased = gale / (1.0 + gale / AIR_PUSH_MOST) / max(abs(square_on), 0.05);
    let dry = 1.0 - sunk;
    v += n * (square_on * (1.0 - exp(-eased * h * dry)));
    v += (blown - n * square_on) * (1.0 - exp(-AIR_DRAG * air_push * length(blown) * h * dry));

    let stream = slot.sea.yzw - slot.motion.xyz - v;
    let stream_on = dot(stream, n);
    v += n * (stream_on * (1.0 - exp(-WATER_PUSH * abs(stream_on) * h * sunk)));
    v += (stream - n * stream_on) * (1.0 - exp(-(WATER_DRAG * length(stream) + 1.0) * h * sunk));

    nodes[slot.base + i].velocity = vec4<f32>(v * exp(-damping * h), 0.0);
  }
}

fn knock(row: u32, slot: Slot, lane: u32) {
  let where_from = texel(row, T_KNOCK);
  if (where_from.w <= 0.0) {
    return;
  }
  let kick = texel(row, T_KICK).xyz;
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let away = position_of(i) - where_from.xyz;
    let share = exp(-dot(away, away) / (where_from.w * where_from.w));
    nodes[slot.base + i].velocity += vec4<f32>(kick * share * mass_share(i), 0.0);
  }
}

fn advance(slot: Slot, lane: u32, h: f32) {
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let node = nodes[slot.base + i];
    let at = position_of(i);
    nodes[slot.base + i].before = vec4<f32>(at, node.at.w);
    put_position(i, select(at + node.velocity.xyz * h, node.home.xyz, is_held(i)));
  }
}

fn link_offset(family: u32) -> vec2<i32> {
  if (family < 2u) {
    return vec2<i32>(1 - i32(family), i32(family));
  }
  if (family < 4u) {
    return vec2<i32>(5 - 2 * i32(family), 1);
  }
  return vec2<i32>(10 - 2 * i32(family), 2 * i32(family) - 8);
}

fn links(slot: Slot, lane: u32, turn: u32, h: f32) {
  let family = turn / 2u;
  let offset = link_offset(family);
  let reach = max(abs(offset.x), offset.y);
  let give = slot.stuff[min(family / 2u, 2u)] / (h * h);
  let side = i32(SIDE);
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let c = i32(i % SIDE);
    let r = i32(i / SIDE);
    let along = select(c, r, offset.x == 0);
    if (u32(along / reach) % 2u != turn % 2u || r + offset.y >= side) {
      continue;
    }
    var ca = c + max(-offset.x, 0);
    var cb = c + max(offset.x, 0);
    if (slot.wraps) {
      ca = ca % side;
      cb = cb % side;
    } else if (ca >= side || cb >= side) {
      continue;
    }
    let a = u32(r * side + ca);
    let b = u32((r + offset.y) * side + cb);
    var rest = length(vec2<f32>(offset) * slot.spacing);
    if (slot.wraps) {
      rest = length(nodes[slot.base + b].home.xyz - nodes[slot.base + a].home.xyz);
    }
    let share_a = mass_share(a);
    let share_b = mass_share(b);
    let at_a = position_of(a);
    let at_b = position_of(b);
    let d = at_b - at_a;
    let size = length(d);
    if (share_a + share_b == 0.0 || size < 1e-6) {
      continue;
    }
    let pull = d * ((size - rest) / (size * (share_a + share_b + give)));
    put_position(a, at_a + pull * share_a);
    put_position(b, at_b - pull * share_b);
  }
}

fn ground_height(at: vec2<f32>, half_m: f32) -> f32 {
  let last = f32(PATCH_SIDE - 1);
  let p = clamp((at / half_m * 0.5 + 0.5) * last, vec2<f32>(0.0), vec2<f32>(last - 0.001));
  let cell = vec2<i32>(floor(p));
  let f = p - floor(p);
  let near = mix(patch_height(cell), patch_height(cell + vec2<i32>(1, 0)), f.x);
  let far = mix(patch_height(cell + vec2<i32>(0, 1)), patch_height(cell + vec2<i32>(1, 1)), f.x);
  return mix(near, far, f.y);
}

fn patch_height(cell: vec2<i32>) -> f32 {
  return floor_heights[cell.y * PATCH_SIDE + cell.x];
}

fn goal_of(slot: Slot, home: vec4<f32>, row: i32) -> vec3<f32> {
  let beat = slot.stuff.w;
  if (slot.kind != KIND_AFLOAT) {
    return home.xyz;
  }
  let down = f32(row) / f32(SIDE - 1u);
  let rim = smoothstep(0.1, BELL_SHARE, down);
  let tail = smoothstep(BELL_SHARE, 1.0, down);
  let squeeze = beat * rim * mix(0.24, 0.1, tail);
  return vec3<f32>(home.x * (1.0 - squeeze), home.y - beat * slot.spacing.x * 0.12 * rim, home.z * (1.0 - squeeze));
}

fn settle(slot: Slot, lane: u32) {
  let half_m = slot.slope.z;
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    if (is_held(i)) {
      continue;
    }
    let node = nodes[slot.base + i];
    var p = position_of(i);
    if (slot.wraps) {
      p = mix(p, goal_of(slot, node.home, i32(i / SIDE)), node.home.w);
    }
    for (var k = 0; k < PUSHERS; k++) {
      let foot = pushers[k * 2];
      if (foot.w <= 0.0) {
        continue;
      }
      let tall = pushers[k * 2 + 1].x;
      let spine = vec3<f32>(foot.x, clamp(p.y, foot.y + foot.w, foot.y + max(tall - foot.w, foot.w)), foot.z);
      let away = p - spine;
      let size = length(away);
      if (size < foot.w) {
        p = spine + unit_or(away, vec3<f32>(1.0, 0.0, 0.0)) * foot.w;
      }
    }
    let floor_y = ground_height(p.xz, half_m) + SKIN_M;
    if (p.y < floor_y) {
      p = vec3<f32>(mix(p.x, node.before.x, GRIP), floor_y, mix(p.z, node.before.z, GRIP));
    }
    if (!slot.wraps) {
      let here = vec2<f32>(f32(i % SIDE), f32(i / SIDE));
      for (var k = 0; k < PINS; k++) {
        let pin = ties[k];
        if (pin.z < 0.5) {
          continue;
        }
        let knot = knots[k];
        let most = length((here - pin.xy) * slot.spacing) * TETHER_SLACK + TETHER_EXTRA_M;
        let away = p - knot;
        let size = length(away);
        if (size > most) {
          p = knot + away * (most / size);
        }
      }
    }
    put_position(i, p);
  }
}

fn gather_speed(slot: Slot, lane: u32, h: f32) {
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let v = (position_of(i) - nodes[slot.base + i].before.xyz) / h;
    let speed = length(v);
    nodes[slot.base + i].velocity = vec4<f32>(v * min(1.0, SPEED_MOST / max(speed, 1e-6)), 0.0);
  }
}

fn soak(slot: Slot, lane: u32) {
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let wet = nodes[slot.base + i].at.w;
    let sunk = water_depth(slot, position_of(i)) > 0.0;
    let wanted = select(slot.slope.w, 1.0, sunk);
    let rate = select(select(WET_OUT, WET_RAIN, wanted > wet), WET_IN, sunk);
    nodes[slot.base + i].at.w = wet + (wanted - wet) * (1.0 - exp(-rate * STEP_S));
  }
}

fn remember(slot: Slot, lane: u32) {
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    nodes[slot.base + i].last = vec4<f32>(position_of(i), nodes[slot.base + i].at.w);
  }
}

fn between(slot: Slot, column: i32, row: i32, share: f32) -> vec3<f32> {
  let index = neighbour(slot, column, row);
  return mix(nodes[slot.base + index].last.xyz, position_of(index), share);
}

fn show(row: u32, slot: Slot, lane: u32, share: f32) {
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let c = i32(i % SIDE);
    let r = i32(i / SIDE);
    let across = between(slot, c + 1, r, share) - between(slot, c - 1, r, share);
    let down = between(slot, c, r + 1, share) - between(slot, c, r - 1, share);
    let n = unit_or(cross(across, down), vec3<f32>(0.0, 1.0, 0.0));
    let line = i32(row * SIDE) + r;
    textureStore(pose, vec2<i32>(c, line), vec4<f32>(between(slot, c, r, share), nodes[slot.base + i].at.w));
    textureStore(pose, vec2<i32>(c + i32(SIDE), line), vec4<f32>(n, 0.0));
  }
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    nodes[slot.base + i].at = vec4<f32>(position_of(i), nodes[slot.base + i].at.w);
  }
}

@compute @workgroup_size(256)
fn solve(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
  let row = u32(texel(group.x, T_MAP).x);
  let slot = slot_of(row);
  let step = texel(row, T_STEP);
  let steps = u32(step.x);
  let h = STEP_S / f32(SUBSTEPS);
  gather_fixed(row, slot, lane);
  workgroupBarrier();
  load_nodes(slot, lane);
  workgroupBarrier();
  if (steps > 0u) {
    knock(row, slot, lane);
  }
  for (var n = 0u; n < steps; n++) {
    remember(slot, lane);
    for (var s = 0u; s < SUBSTEPS; s++) {
      forces(slot, lane, h);
      workgroupBarrier();
      advance(slot, lane, h);
      workgroupBarrier();
      for (var turn = 0u; turn < LINK_TURNS; turn++) {
        links(slot, lane, turn, h);
        workgroupBarrier();
      }
      settle(slot, lane);
      workgroupBarrier();
      gather_speed(slot, lane, h);
    }
    soak(slot, lane);
  }
  storageBarrier();
  show(row, slot, lane, step.y);
}
