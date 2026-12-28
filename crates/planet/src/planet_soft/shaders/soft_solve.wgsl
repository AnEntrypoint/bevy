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

var<private> held: vec4<f32>;

fn slot_of(row: u32) -> Slot {
  let origin = texel(row, T_ORIGIN);
  let grid = texel(row, T_GRID);
  let wind = texel(row, T_WIND);
  return Slot(
    row * SIDE * SIDE, origin.w, grid.xy, grid.w > 0.5, wind.xyz, wind.w, texel(row, T_GUST),
    texel(row, T_SEA), texel(row, T_SLOPE), texel(row, T_MOTION), texel(row, T_STUFF),
  );
}

fn is_held(home: vec4<f32>) -> bool {
  return home.w < 0.0 && held[u32(-home.w - 0.5)] > 0.5;
}

fn mass_share(index: u32) -> f32 {
  return select(1.0, 0.0, is_held(nodes[index].home));
}

fn node_at(slot: Slot, column: i32, row: i32) -> vec3<f32> {
  let side = i32(SIDE);
  let c = select(clamp(column, 0, side - 1), (column + side) % side, slot.wraps);
  return nodes[slot.base + u32(clamp(row, 0, side - 1) * side + c)].at.xyz;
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
    if (is_held(node.home)) {
      nodes[slot.base + i].velocity = vec4<f32>(0.0);
      continue;
    }
    let c = i32(i % SIDE);
    let r = i32(i / SIDE);
    let n = unit_or(cross(node_at(slot, c + 1, r) - node_at(slot, c - 1, r), node_at(slot, c, r + 1) - node_at(slot, c, r - 1)), vec3<f32>(0.0, 1.0, 0.0));
    let wet = node.at.w;
    let sunk = smoothstep(-0.02, 0.05, water_depth(slot, node.at.xyz));
    var v = node.velocity.xyz;
    v.y -= GRAVITY * (1.0 - BUOYANCY * sunk) * h;

    let blown = slot.wind + flutter(slot, node.at.xyz) - slot.motion.xyz - v;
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
    let away = nodes[slot.base + i].at.xyz - where_from.xyz;
    let share = exp(-dot(away, away) / (where_from.w * where_from.w));
    nodes[slot.base + i].velocity += vec4<f32>(kick * share * mass_share(slot.base + i), 0.0);
  }
}

fn advance(slot: Slot, lane: u32, h: f32) {
  for (var i = slot.base + lane; i < slot.base + SIDE * SIDE; i += LANES) {
    let node = nodes[i];
    nodes[i].before = node.at;
    let moved = select(node.at.xyz + node.velocity.xyz * h, node.home.xyz, is_held(node.home));
    nodes[i].at = vec4<f32>(moved, node.at.w);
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
    let a = slot.base + u32(r * side + ca);
    let b = slot.base + u32((r + offset.y) * side + cb);
    let rest = select(length(vec2<f32>(offset) * slot.spacing), length(nodes[b].home.xyz - nodes[a].home.xyz), slot.wraps);
    let share_a = mass_share(a);
    let share_b = mass_share(b);
    let d = nodes[b].at.xyz - nodes[a].at.xyz;
    let size = length(d);
    if (share_a + share_b == 0.0 || size < 1e-6) {
      continue;
    }
    let pull = d * ((size - rest) / (size * (share_a + share_b + give)));
    nodes[a].at += vec4<f32>(pull * share_a, 0.0);
    nodes[b].at -= vec4<f32>(pull * share_b, 0.0);
  }
}

fn ground_height(row: u32, at: vec2<f32>, half_m: f32) -> f32 {
  let last = f32(PATCH_SIDE - 1);
  let p = clamp((at / half_m * 0.5 + 0.5) * last, vec2<f32>(0.0), vec2<f32>(last - 0.001));
  let cell = vec2<i32>(floor(p));
  let f = p - floor(p);
  let near = mix(patch_height(row, cell), patch_height(row, cell + vec2<i32>(1, 0)), f.x);
  let far = mix(patch_height(row, cell + vec2<i32>(0, 1)), patch_height(row, cell + vec2<i32>(1, 1)), f.x);
  return mix(near, far, f.y);
}

fn patch_height(row: u32, cell: vec2<i32>) -> f32 {
  let index = cell.y * PATCH_SIDE + cell.x;
  return texel(row, T_PATCH + index / 4)[u32(index % 4)];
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

fn settle(row: u32, slot: Slot, lane: u32) {
  let half_m = slot.slope.z;
  for (var i = lane; i < SIDE * SIDE; i += LANES) {
    let index = slot.base + i;
    let node = nodes[index];
    if (is_held(node.home)) {
      continue;
    }
    var p = node.at.xyz;
    if (slot.wraps) {
      p = mix(p, goal_of(slot, node.home, i32(i / SIDE)), node.home.w);
    }
    for (var k = 0; k < PUSHERS; k++) {
      let foot = texel(row, T_PUSHERS + k * 2);
      if (foot.w <= 0.0) {
        continue;
      }
      let tall = texel(row, T_PUSHERS + k * 2 + 1).x;
      let spine = vec3<f32>(foot.x, clamp(p.y, foot.y + foot.w, foot.y + max(tall - foot.w, foot.w)), foot.z);
      let away = p - spine;
      let size = length(away);
      if (size < foot.w) {
        p = spine + unit_or(away, vec3<f32>(1.0, 0.0, 0.0)) * foot.w;
      }
    }
    let floor_y = ground_height(row, p.xz, half_m) + SKIN_M;
    if (p.y < floor_y) {
      p = vec3<f32>(mix(p.x, node.before.x, GRIP), floor_y, mix(p.z, node.before.z, GRIP));
    }
    if (!slot.wraps) {
      let here = vec2<f32>(f32(i % SIDE), f32(i / SIDE));
      for (var k = 0; k < PINS; k++) {
        let pin = texel(row, T_PINS + k);
        if (pin.z < 0.5) {
          continue;
        }
        let knot = nodes[slot.base + u32(pin.y) * SIDE + u32(pin.x)].home.xyz;
        let most = length((here - pin.xy) * slot.spacing) * TETHER_SLACK + TETHER_EXTRA_M;
        let away = p - knot;
        let size = length(away);
        if (size > most) {
          p = knot + away * (most / size);
        }
      }
    }
    nodes[index].at = vec4<f32>(p, node.at.w);
  }
}

fn gather_speed(slot: Slot, lane: u32, h: f32) {
  for (var i = slot.base + lane; i < slot.base + SIDE * SIDE; i += LANES) {
    let v = (nodes[i].at.xyz - nodes[i].before.xyz) / h;
    let speed = length(v);
    nodes[i].velocity = vec4<f32>(v * min(1.0, SPEED_MOST / max(speed, 1e-6)), 0.0);
  }
}

fn soak(slot: Slot, lane: u32) {
  for (var i = slot.base + lane; i < slot.base + SIDE * SIDE; i += LANES) {
    let node = nodes[i];
    let sunk = water_depth(slot, node.at.xyz) > 0.0;
    let wanted = select(slot.slope.w, 1.0, sunk);
    let rate = select(select(WET_OUT, WET_RAIN, wanted > node.at.w), WET_IN, sunk);
    nodes[i].at.w = node.at.w + (wanted - node.at.w) * (1.0 - exp(-rate * STEP_S));
  }
}

fn remember(slot: Slot, lane: u32) {
  for (var i = slot.base + lane; i < slot.base + SIDE * SIDE; i += LANES) {
    nodes[i].last = nodes[i].at;
  }
}

fn between(slot: Slot, column: i32, row: i32, share: f32) -> vec3<f32> {
  let side = i32(SIDE);
  let c = select(clamp(column, 0, side - 1), (column + side) % side, slot.wraps);
  let index = slot.base + u32(clamp(row, 0, side - 1) * side + c);
  return mix(nodes[index].last.xyz, nodes[index].at.xyz, share);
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
}

@compute @workgroup_size(256)
fn solve(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
  let row = u32(texel(group.x, T_MAP).x);
  let slot = slot_of(row);
  let step = texel(row, T_STEP);
  held = vec4<f32>(texel(row, T_PINS).z, texel(row, T_PINS + 1).z, texel(row, T_PINS + 2).z, texel(row, T_PINS + 3).z);
  let steps = u32(step.x);
  let h = STEP_S / f32(SUBSTEPS);
  if (steps > 0u) {
    knock(row, slot, lane);
    storageBarrier();
  }
  for (var n = 0u; n < steps; n++) {
    remember(slot, lane);
    storageBarrier();
    for (var s = 0u; s < SUBSTEPS; s++) {
      forces(slot, lane, h);
      storageBarrier();
      advance(slot, lane, h);
      storageBarrier();
      for (var turn = 0u; turn < LINK_TURNS; turn++) {
        links(slot, lane, turn, h);
        storageBarrier();
      }
      settle(row, slot, lane);
      storageBarrier();
      gather_speed(slot, lane, h);
      storageBarrier();
    }
    soak(slot, lane);
    storageBarrier();
  }
  show(row, slot, lane, step.y);
}
