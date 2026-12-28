const SURF_GRAVITY: f32 = 9.81;
const SURF_SWASH_M: f32 = 0.5;
const SURF_FROM_M: f32 = 6.5;
const SURF_FULL_M: f32 = 3.2;
const SURF_BREAK_SHARE: f32 = 0.78;
const SURF_HELD_SHARE: f32 = 1.15;
const SURF_SPENT_SHARE: f32 = 0.48;
const SURF_TROUGH: f32 = 0.16;
const SURF_HOLLOW: f32 = 0.5;
const SURF_LEAN: f32 = 0.35;
const SURF_REACH: f32 = 1.2;
const SURF_FALL: f32 = 0.8;
const SURF_THICK: f32 = 2.2;
const SURF_HANG: f32 = 1.35;
const SURF_EARLY_S: f32 = 1.3;
const SURF_RISE_S: f32 = 0.35;
const SURF_SINK_S: f32 = 0.45;
const SURF_LEAST_SLOPE: f32 = 0.03;
const SURF_MOST_SLOPE: f32 = 0.6;
const SURF_GATHER: f32 = 0.86;
const SURF_GATHER_M: f32 = 3.5;
const SURF_FACE_SHARE: f32 = 0.3;
const SURF_UNEVEN: f32 = 0.4;
const SURF_HANGS_FROM: f32 = 3.0;
const SURF_HANGS_FULL: f32 = 6.0;
const SURF_RIM_FROM: f32 = 0.25;
const SURF_RIM_TO: f32 = 0.45;

struct SurfForm {
  rise: f32,
  forward: f32,
  tossed: f32,
  drop: f32,
  thrown: f32,
  leaned: f32,
  foam: f32,
  near: f32,
  gathered: f32,
  height: f32,
  wide: f32,
  front: f32,
}

fn surf_bell(at: f32) -> f32 {
  let c = cosh(clamp(at, -12.0, 12.0));
  return 1.0 / (c * c);
}

fn surf_pace(depth: f32) -> f32 {
  return sqrt(SURF_GRAVITY * max(depth + SURF_SWASH_M, 0.02));
}

fn surf_arrival(depth: f32, slope: f32) -> f32 {
  return 2.0 * surf_pace(depth) / (SURF_GRAVITY * slope);
}

fn surf_hang(breaker: f32) -> f32 {
  return SURF_HANG * sqrt(2.0 * breaker / SURF_GRAVITY);
}

fn surf_plunges(slope: f32, breaker: f32) -> f32 {
  return smoothstep(0.03, 0.06, slope) * (1.0 - smoothstep(0.35, 0.55, slope)) * smoothstep(0.4, 0.75, breaker);
}

fn surf_lead(breaker: f32) -> f32 {
  return (SURF_REACH + SURF_LEAN) * breaker / (surf_hang(breaker) + SURF_RISE_S);
}

fn surf_ride(slope: f32, due: f32, breaker: f32) -> f32 {
  let breaks_at = breaker / SURF_BREAK_SHARE;
  let since = max(surf_arrival(breaks_at, slope) - due, 0.0);
  let half_way = SURF_GRAVITY * slope * max(due, 0.0) * 0.5;
  let run = (breaks_at + SURF_SWASH_M - half_way * half_way / SURF_GRAVITY) / slope;
  return max(run, 0.0) + surf_lead(breaker) * min(since, surf_hang(breaker) + SURF_SINK_S);
}

fn surf_hollow(crest: f32) -> f32 {
  return SURF_HOLLOW * 6.75 * crest * (1.0 - crest) * (1.0 - crest);
}

fn surf_form(behind: f32, depth: f32, slope: f32, due: f32, breaker: f32) -> SurfForm {
  let breaks_at = breaker / SURF_BREAK_SHARE;
  let since = surf_arrival(breaks_at, slope) - due;
  let hang = surf_hang(breaker);
  let wet = max(depth, 0.0);
  let shoaled = breaker * sqrt(sqrt(breaks_at / max(depth, breaks_at))) * (1.0 - smoothstep(SURF_FULL_M, SURF_FROM_M, depth));
  let held = min(shoaled, SURF_HELD_SHARE * wet);
  let height = mix(held, min(held, SURF_SPENT_SHARE * wet), smoothstep(0.5 * hang, hang + 0.7, since));
  let deep = max(depth, 0.25);
  let wide = clamp(sqrt(4.0 * deep * deep * deep / (3.0 * max(height, 0.05))), 0.5, 4.5);
  let steep = 1.0 - smoothstep(breaks_at, 1.6 * breaks_at, depth);
  let is_front = behind < 0.0;
  let front = wide * (1.0 - 0.5 * steep);
  let crest = surf_bell(behind / select(wide * (1.0 + 0.35 * steep), front, is_front));
  let trough = surf_bell((behind + 2.6 * wide) / (1.5 * wide));
  let thrown = smoothstep(-SURF_RISE_S, hang, since) * (1.0 - smoothstep(hang, hang + SURF_SINK_S, since)) * surf_plunges(slope, breaker);
  let leaned = smoothstep(-SURF_EARLY_S, 0.4 * hang, since) * (1.0 - smoothstep(hang, hang + SURF_SINK_S, since)) * surf_plunges(slope, breaker);
  let c2 = crest * crest;
  let c4 = c2 * c2;
  let c5 = c4 * crest;
  let tossed = select(SURF_REACH * c4, SURF_REACH * c5, is_front);
  let bent = SURF_LEAN * c2 * crest - select(0.0, surf_hollow(crest), is_front);
  let drop = select(SURF_FALL * c5 * c4, SURF_FALL * c5 + SURF_THICK * c4 * c2 * (1.0 - crest), is_front);
  let grown = smoothstep(0.0, 0.8 * hang, since);
  let topped = smoothstep(-0.2, 0.3 * hang, since) * smoothstep(select(mix(0.975, 0.6, grown), mix(0.985, 0.88, grown), is_front), mix(0.995, 0.95, grown), crest);
  let trailing = select(exp(-behind / (2.2 * wide)), smoothstep(0.12, 0.5, crest), is_front);
  let rolling = smoothstep(0.6 * hang, hang + 0.3, since) * trailing;
  let away = abs(behind);
  var form: SurfForm;
  form.rise = height * (crest - SURF_TROUGH * trough);
  form.forward = height * (thrown * tossed + leaned * bent);
  form.tossed = thrown * height * tossed;
  form.drop = thrown * thrown * height * drop;
  form.thrown = thrown;
  form.leaned = leaned;
  form.foam = max(topped, rolling) * smoothstep(0.2, 0.55, height) * (1.0 - smoothstep(2.5 * wide, 5.0 * wide, away));
  form.near = (1.0 - smoothstep(1.6 * wide, 3.2 * wide, away)) * smoothstep(0.12, 0.4, height);
  form.gathered = smoothstep(-SURF_EARLY_S - 0.3, -0.6, since) * (1.0 - smoothstep(hang + SURF_SINK_S, hang + SURF_SINK_S + 0.8, since)) * surf_plunges(slope, breaker);
  form.height = height;
  form.wide = wide;
  form.front = front;
  return form;
}

fn surf_rim_share(off: f32, hangs: f32) -> f32 {
  return smoothstep(SURF_HANGS_FROM, SURF_HANGS_FULL, hangs) * (1.0 - smoothstep(SURF_RIM_FROM, SURF_RIM_TO, abs(off)));
}

fn surf_rim_parts(form: SurfForm, behind: f32, uneven: f32) -> vec4<f32> {
  let thrown = form.thrown * form.height;
  let front = max(form.front, 0.1);
  let leaned = form.leaned * form.height;
  let bend = max(thrown * 5.0 * SURF_REACH * (1.0 + uneven) + leaned * 3.0 * SURF_LEAN, 0.0001);
  let foremost = -min(0.5 * front, front * front / (2.0 * bend));
  let crest = surf_bell(foremost / front);
  let c2 = crest * crest;
  let tip = thrown * SURF_REACH * (1.0 + uneven) * c2 * c2 * crest + leaned * (SURF_LEAN * c2 * crest - surf_hollow(crest)) - foremost;
  let ahead = form.forward + form.tossed * uneven - behind;
  return vec4<f32>(tip, (tip - ahead) / max(form.height, 0.05), (behind - foremost) / front, bend / front);
}

fn surf_rim(form: SurfForm, behind: f32, uneven: f32) -> vec3<f32> {
  let parts = surf_rim_parts(form, behind, uneven);
  return vec3<f32>(parts.xy, surf_rim_share(parts.z, parts.w));
}

fn surf_chance(cell: vec2<i32>, salt: i32) -> f32 {
  let q = vec2<u32>(cell);
  var h = (q.x * 1597334673u) ^ (q.y * 3812015801u) ^ (u32(salt) * 2654435769u);
  h = (h ^ (h >> 15u)) * 2246822519u;
  h = (h ^ (h >> 13u)) * 3266489917u;
  h = h ^ (h >> 16u);
  return f32(h & 0xffffu) / 65535.0;
}

fn surf_wander(low: vec2<i32>, node: vec2<f32>, parts: i32, salt: i32) -> f32 {
  let p = node * f32(parts);
  let whole = floor(p);
  let cell = low * parts + vec2<i32>(whole);
  let f = p - whole;
  let s = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(
    mix(surf_chance(cell, salt), surf_chance(cell + vec2<i32>(1, 0), salt), s.x),
    mix(surf_chance(cell + vec2<i32>(0, 1), salt), surf_chance(cell + vec2<i32>(1, 1), salt), s.x),
    s.y
  ) * 2.0 - 1.0;
}

fn surf_uneven(low: vec2<i32>, node: vec2<f32>, breaker: f32) -> f32 {
  let salt = i32(round(breaker * 1000.0));
  return SURF_UNEVEN * (0.65 * surf_wander(low, node, 3, salt) + 0.35 * surf_wander(low, node, 7, salt));
}

fn surf_footing(behind: f32, front: f32) -> f32 {
  return behind * (1.0 - smoothstep(1.0, 2.0, abs(behind) / max(front, 0.1)));
}

fn surf_gathering(behind: f32, steep: f32, gathered: f32) -> f32 {
  let past = behind + SURF_FACE_SHARE * steep;
  let part = past / SURF_GATHER_M;
  let square = part * part;
  let inside = max(1.0 - square * square, 0.0);
  return past * SURF_GATHER * gathered * inside * inside;
}
