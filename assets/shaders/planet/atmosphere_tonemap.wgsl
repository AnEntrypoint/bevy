struct TonemapInput {
  @builtin(position) position: vec4<f32>,
}

struct ToneMap {
  exposure: f32,
  aces: f32,
#ifdef VEG_LIVING
  rain: f32,
  rain_seconds: f32,
  rain_turn: vec4<f32>,
  view_tan: f32,
#else
  padding: vec2<f32>,
#endif
}

@group(0) @binding(0) var hdr_source: texture_2d<f32>;
@group(0) @binding(1) var hdr_sampler: sampler;
@group(0) @binding(2) var<uniform> tonemap: ToneMap;

const ACES_EXPOSURE_DIVISOR: f32 = 0.6;
const ACES_INPUT: mat3x3<f32> = mat3x3<f32>(
  vec3<f32>(0.59719, 0.07600, 0.02840),
  vec3<f32>(0.35458, 0.90834, 0.13383),
  vec3<f32>(0.04823, 0.01566, 0.83777),
);
const ACES_OUTPUT: mat3x3<f32> = mat3x3<f32>(
  vec3<f32>(1.60475, -0.10208, -0.00327),
  vec3<f32>(-0.53108, 1.10813, -0.07276),
  vec3<f32>(-0.07367, -0.00605, 1.07602),
);

fn rrt_odt_fit(v: vec3<f32>) -> vec3<f32> {
  let a = v * (v + 0.0245786) - 0.000090537;
  let b = v * ((v + 0.4329510) * 0.983729) + 0.238081;
  return a / b;
}

fn aces_filmic(color: vec3<f32>, exposure: f32) -> vec3<f32> {
  let fitted = rrt_odt_fit(ACES_INPUT * (color * exposure / ACES_EXPOSURE_DIVISOR));
  return clamp(ACES_OUTPUT * fitted, vec3<f32>(0.0), vec3<f32>(1.0));
}

#ifdef VEG_LIVING
const RAIN_SHELLS: i32 = 4;
const RAIN_FALL_MPS: f32 = 8.4;
const RAIN_SLANT: f32 = 0.16;
const RAIN_COLUMN_M: f32 = 0.09;
const RAIN_ROW_M: f32 = 1.9;
const RAIN_WIDTH_M: f32 = 0.0032;
const RAIN_LIGHT: vec3<f32> = vec3<f32>(0.72, 0.78, 0.84);

fn rain_hash(cell: vec2<i32>, salt: u32) -> f32 {
  var h = (bitcast<u32>(cell.x) * 0x27d4eb2du) ^ ((bitcast<u32>(cell.y) + salt) * 0x85ebca6bu);
  h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
  h = (h ^ (h >> 12u)) * 0x297a2d39u;
  return f32(h ^ (h >> 15u)) / 4294967296.0;
}

fn rain_streaks(at: vec2<f32>, size: vec2<f32>) -> f32 {
  let centred = vec2<f32>(at.x - size.x * 0.5, size.y * 0.5 - at.y) * (2.0 * tonemap.view_tan / size.y);
  let seen = normalize(vec3<f32>(centred, -1.0));
  let q = tonemap.rain_turn;
  let half_turn = 2.0 * cross(q.xyz, seen);
  let ray = seen + q.w * half_turn + cross(q.xyz, half_turn);
  let level = length(ray.xz);
  if (level < 0.12) {
    return 0.0;
  }
  let around = atan2(ray.x, ray.z);
  let pixel = 2.0 * tonemap.view_tan / size.y;
  var light = 0.0;
  var shell_m = 1.6;
  for (var shell = 0; shell < RAIN_SHELLS; shell++) {
    let salt = u32(shell) * 31u + 7u;
    let columns = floor(6.283185307 * shell_m / RAIN_COLUMN_M);
    let height = shell_m * ray.y / level;
    let across = (around / 6.283185307 + 0.5) * columns + height * RAIN_SLANT / RAIN_COLUMN_M;
    let column = floor(across);
    let own = i32(column - columns * floor(column / columns));
    let speed = RAIN_FALL_MPS * (0.85 + 0.3 * rain_hash(vec2<i32>(own, 0), salt));
    let along = (height + speed * tonemap.rain_seconds) / RAIN_ROW_M + rain_hash(vec2<i32>(own, 1), salt);
    let row = floor(along);
    let drop = vec2<i32>(own, i32(row));
    let there = step(rain_hash(drop, salt + 3u), tonemap.rain * 0.8);
    let seat = 0.2 + 0.6 * rain_hash(drop, salt + 5u);
    let wide = max(RAIN_WIDTH_M, shell_m * pixel * 0.6);
    let thin = RAIN_WIDTH_M / wide;
    let line = 1.0 - smoothstep(0.0, wide, abs(across - column - seat) * RAIN_COLUMN_M);
    let part = along - row;
    let trail = smoothstep(0.1, 0.16, part) * (1.0 - smoothstep(0.2, 0.42, part));
    light += there * line * trail * thin;
    shell_m *= 2.1;
  }
  return light * smoothstep(0.12, 0.4, level);
}
#endif

@fragment
fn fragment(in: TonemapInput) -> @location(0) vec4<f32> {
  let source = textureLoad(hdr_source, vec2<i32>(in.position.xy), 0);
  var mapped = clamp(source.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
  if (tonemap.aces > 0.5) {
    mapped = aces_filmic(source.rgb, tonemap.exposure);
  }
#ifdef VEG_LIVING
  if (tonemap.rain > 0.0) {
    let streak = rain_streaks(in.position.xy, vec2<f32>(textureDimensions(hdr_source)));
    let around = dot(mapped, vec3<f32>(0.2126, 0.7152, 0.0722));
    mapped = mix(mapped, RAIN_LIGHT * (0.06 + 1.15 * around), min(streak * 0.55, 0.55));
  }
#endif
  return vec4<f32>(mapped, source.a);
}
