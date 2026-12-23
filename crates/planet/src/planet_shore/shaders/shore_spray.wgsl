struct Droplet {
  place: vec3<f32>,
  life: f32,
  velocity: vec3<f32>,
  span: f32,
}

@group(3) @binding(1) var<storage, read> shore: Shore;
@group(3) @binding(2) var<storage, read> spray: array<Droplet>;

const PIXEL_SHARE: f32 = 0.0011;
const MIST_MOST_SHARE: f32 = 0.05;
const DROP_MOST_SHARE: f32 = 0.008;
const STREAK_MOST_SHARE: f32 = 0.03;
const CLOSE_FROM_M: f32 = 0.9;
const CLOSE_FULL_M: f32 = 2.0;

struct SprayOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) corner: vec2<f32>,
  @location(1) alpha: f32,
  @location(2) bright: f32,
  @location(3) kind: f32,
}

@vertex
fn spray_vertex(@location(0) position: vec3<f32>) -> SprayOut {
  let index = u32(position.z + 0.5);
  var out: SprayOut;
  out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
  if (index >= arrayLength(&spray) || shore.covers < 0.5) {
    return out;
  }
  let drop = spray[index];
  if (drop.life <= 0.0 || drop.span <= 0.0) {
    return out;
  }
  let across = drop.place.xy - vec2<f32>(shore.half_m);
  let reach = length(across) / shore.half_m;
  let fall = dot(across, across) / (2.0 * shore.radius);
  let centre = shore.centre_in_render + shore.east * across.x + shore.north * across.y + shore.up * (drop.place.z - fall);
  let to_eye = water.camera_in_render - centre;
  let away = max(length(to_eye), 0.05);
  let facing = to_eye / away;
  let mist = index % 4u != 0u;
  let age = 1.0 - drop.life / drop.span;
  let velocity = shore.east * drop.velocity.x + shore.north * drop.velocity.y + shore.up * drop.velocity.z;
  let flowing = velocity - facing * dot(velocity, facing);
  let along = normalize(flowing + shore.up * 0.02 + shore.east * 0.001);
  let side = normalize(cross(along, facing));
  let grown = select(0.007 + 0.006 * drop.span, mix(0.07, 0.42, sqrt(age)), mist);
  let radius = clamp(grown, away * PIXEL_SHARE, away * select(DROP_MOST_SHARE, MIST_MOST_SHARE, mist));
  let thinned = min((grown / radius) * (grown / radius), 1.0);
  let streak = select(radius + min(length(flowing) * 0.012, away * STREAK_MOST_SHARE), radius * 1.15, mist);
  let world = centre + side * position.x * radius + along * position.y * streak;
  out.clip = view.clip_from_world * vec4<f32>(world, 1.0);
  out.corner = position.xy;
  let fade = smoothstep(0.0, 0.12, age) * (1.0 - smoothstep(0.45, 1.0, age));
  let close_by = smoothstep(CLOSE_FROM_M, CLOSE_FULL_M, away);
  let rim = 1.0 - smoothstep(0.7, 0.94, reach);
  out.alpha = select(0.75 * thinned, 0.085 * shore.spray_gain, mist) * fade * close_by * rim * shore.strength;
  let through = pow(max(dot(-facing, water.sun_dir), 0.0), 6.0);
#ifdef VEG_LIVING
  let sunlit = air_shade(centre) * air_sun_share();
  out.alpha *= 1.0 - air_veil_share(away);
  out.bright = 0.45 * air_ambient_share() + (0.45 * max(dot(shore.up, water.sun_dir), 0.0) + 0.5 * through) * sunlit;
#else
  out.bright = 0.45 + 0.45 * max(dot(shore.up, water.sun_dir), 0.0) + 0.5 * through;
#endif
  out.kind = select(1.0, 0.0, mist);
  return out;
}

@fragment
fn spray_fragment(in: SprayOut) -> @location(0) vec4<f32> {
  let r2 = dot(in.corner, in.corner);
  if (r2 >= 1.0) {
    discard;
  }
  let soft = (1.0 - r2) * (1.0 - r2);
  let alpha = in.alpha * mix(soft, 1.0 - smoothstep(0.4, 1.0, r2), in.kind);
  let shown = aces_display(vec3<f32>(0.92, 0.96, 1.0) * in.bright);
  return vec4<f32>(display_referred_to_scene_linear(shown, water.exposure, water.aces > 0.5), alpha);
}
