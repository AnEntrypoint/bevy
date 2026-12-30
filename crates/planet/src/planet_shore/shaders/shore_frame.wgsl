struct Shore {
  centre_in_render: vec3<f32>,
  half_m: f32,
  east: vec3<f32>,
  cell_m: f32,
  north: vec3<f32>,
  strength: f32,
  up: vec3<f32>,
  radius: f32,
  origin: vec2<i32>,
  previous_origin: vec2<i32>,
  pattern: vec2<f32>,
  inward: vec2<f32>,
  size: i32,
  covers: f32,
  step_s: f32,
  frame_s: f32,
  time: f32,
  tide: f32,
  touches: u32,
  surf_passed: f32,
  coast_turn: vec4<f32>,
  coast_at: vec2<f32>,
  coast_low: vec2<i32>,
  waves: array<vec2<f32>, 8>,
  coast: array<array<vec2<f32>, 10>, 10>,
}

const SURF_WAVES: i32 = 8;
const COAST_SIDE: f32 = 10.0;
const SURF_CORE_SHARE: f32 = 0.7;
const SURF_RIM_SHARE: f32 = 0.95;
const SURF_WIDEST_M: f32 = 24.0;
const SURF_CALM_FROM_M: f32 = 0.2;
const SURF_CALM_FULL_M: f32 = 1.2;

struct ShoreCoast {
  depth: f32,
  slope: f32,
  arrival: f32,
  pace: f32,
  toward: vec2<f32>,
}

struct ShoreSurf {
  coast: ShoreCoast,
  form: SurfForm,
  rise: f32,
  near: f32,
  behind: f32,
  due: f32,
  breaker: f32,
  share: f32,
  uneven: f32,
}

fn shore_coast(across: vec2<f32>) -> ShoreCoast {
  let turned = vec2<f32>(dot(shore.coast_turn.xy, across), dot(shore.coast_turn.zw, across));
  let node = clamp(shore.coast_at + turned, vec2<f32>(1.0), vec2<f32>(COAST_SIDE - 2.001));
  let low = floor(node);
  let t = node - low;
  let s = 1.0 - t;
  var wide = array<vec2<f32>, 4>(s * s * s / 6.0, (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0, (3.0 * s * s * s - 6.0 * s * s + 4.0) / 6.0, t * t * t / 6.0);
  var lean = array<vec2<f32>, 4>(-0.5 * s * s, 1.5 * t * t - 2.0 * t, 2.0 * s - 1.5 * s * s, 0.5 * t * t);
  let first = vec2<i32>(low) - 1;
  var value = vec2<f32>(0.0);
  var along_u = vec2<f32>(0.0);
  var along_v = vec2<f32>(0.0);
  for (var j = 0; j < 4; j++) {
    for (var i = 0; i < 4; i++) {
      let held = shore.coast[first.y + j][first.x + i];
      value += held * (wide[i].x * wide[j].y);
      along_u += held * (lean[i].x * wide[j].y);
      along_v += held * (wide[i].x * lean[j].y);
    }
  }
  let land_climb = shore.coast_turn.xy * along_u.x + shore.coast_turn.zw * along_v.x;
  let slope_climb = shore.coast_turn.xy * along_u.y + shore.coast_turn.zw * along_v.y;
  let slope = clamp(value.y, SURF_LEAST_SLOPE, SURF_MOST_SLOPE);
  let depth = shore.tide - value.x;
  let arrival = surf_arrival(depth, slope);
  let bending = select(vec2<f32>(0.0), slope_climb / slope, slope == value.y);
  let climb = (land_climb * (-0.5 / max(depth + SURF_SWASH_M, 0.02)) - bending) * arrival;
  let plain = 1.0 / surf_pace(depth);
  let steep = length(climb);
  return ShoreCoast(depth, slope, arrival, clamp(steep, 0.5 * plain, 2.0 * plain), -climb / max(steep, 0.000001));
}

fn shore_surf(across: vec2<f32>, passed: f32) -> ShoreSurf {
  var surf: ShoreSurf;
  surf.coast = shore_coast(across);
  surf.behind = SURF_WIDEST_M;
  surf.share = 1.0 - smoothstep(SURF_CORE_SHARE, SURF_RIM_SHARE, length(across) / shore.half_m);
  if (surf.share <= 0.0 || surf.coast.depth <= -SURF_SWASH_M || surf.coast.depth >= SURF_FROM_M) {
    return surf;
  }
  for (var n = 0; n < SURF_WAVES; n++) {
    let breaker = shore.waves[n].y;
    let due = shore.waves[n].x + passed;
    let behind = (surf.coast.arrival - due) / surf.coast.pace;
    if (breaker <= 0.0 || abs(behind) >= SURF_WIDEST_M) {
      continue;
    }
    let form = surf_form(behind, surf.coast.depth, surf.coast.slope, due, breaker);
    surf.rise += form.rise * surf.share;
    surf.near = max(surf.near, form.near * surf.share);
    if (abs(behind) < abs(surf.behind)) {
      surf.form = form;
      surf.behind = behind;
      surf.due = due;
      surf.breaker = breaker;
    }
  }
  return surf;
}

fn wrap_cell(cell: vec2<i32>) -> vec2<i32> {
  let size = vec2<i32>(shore.size);
  if ((shore.size & (shore.size - 1)) == 0) {
    return cell & (size - 1);
  }
  let left = cell % size;
  return left + (size & (left >> vec2<u32>(31u)));
}

fn clamp_cell(cell: vec2<i32>) -> vec2<i32> {
  return clamp(cell, shore.origin, shore.origin + vec2<i32>(shore.size - 1));
}
