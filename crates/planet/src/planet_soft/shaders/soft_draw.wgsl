struct View {
  clip_from_world: mat4x4<f32>,
}

const CASCADES: u32 = 4u;
const LIGHTS: u32 = 10u;
const LIGHT_CASTS: u32 = 1u;

struct DirectionalCascade {
  clip_from_world: mat4x4<f32>,
  texel_size: f32,
  far_bound: f32,
}

struct DirectionalLight {
  cascades: array<DirectionalCascade, CASCADES>,
  color: vec4<f32>,
  direction_to_light: vec3<f32>,
  flags: u32,
  soft_shadow_size: f32,
  shadow_depth_bias: f32,
  shadow_normal_bias: f32,
  num_cascades: u32,
  cascades_overlap_proportion: f32,
  depth_texture_base_index: u32,
  decal_index: u32,
  sun_disk_angular_size: f32,
  sun_disk_intensity: f32,
}

struct Lights {
  directional_lights: array<DirectionalLight, LIGHTS>,
  ambient_color: vec4<f32>,
  cluster_dimensions: vec4<u32>,
  cluster_factors: vec4<f32>,
  n_directional_lights: u32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> lights: Lights;
@group(0) @binding(5) var directional_shadow_textures: texture_depth_2d_array;
@group(0) @binding(6) var directional_shadow_sampler: sampler_comparison;
@group(0) @binding(24) var view_transmission_texture: texture_2d<f32>;
@group(0) @binding(25) var view_transmission_sampler: sampler;
@group(3) @binding(0) var params: texture_2d<f32>;
@group(3) @binding(1) var pose: texture_2d<f32>;
#ifdef VEG_LIVING
@group(3) @binding(2) var<storage, read> air: PlanetAir;
#endif

const PI: f32 = 3.14159265;
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const THREADS_PER_M: f32 = 620.0;
const MESH_M: f32 = 0.055;
const TWINE_M: f32 = 0.0045;
const FRAY_M: f32 = 0.055;
const SHADOW_LIFT_M: f32 = 0.035;
const GONAD_AT: f32 = 0.4;

struct Varying {
  @builtin(position) clip: vec4<f32>,
  @location(0) at: vec3<f32>,
  @location(1) normal: vec3<f32>,
  @location(2) uv: vec2<f32>,
  @location(3) wet: f32,
  @location(4) @interpolate(flat) slot: u32,
}

fn hash_unit(a: f32, b: f32, seed: f32) -> f32 {
  return field_hash(vec3<i32>(i32(a), i32(b), i32(seed)), 977);
}

fn soft_noise(p: vec2<f32>, seed: f32) -> f32 {
  let base = floor(p);
  let f = p - base;
  let s = f * f * (3.0 - 2.0 * f);
  let low = mix(hash_unit(base.x, base.y, seed), hash_unit(base.x + 1.0, base.y, seed), s.x);
  let high = mix(hash_unit(base.x, base.y + 1.0, seed), hash_unit(base.x + 1.0, base.y + 1.0, seed), s.x);
  return mix(low, high, s.y);
}

fn in_render(slot: u32, local: vec3<f32>) -> vec3<f32> {
  return texel(slot, T_AXIS_X).xyz * local.x + texel(slot, T_AXIS_UP).xyz * local.y + texel(slot, T_AXIS_Z).xyz * local.z;
}

fn placed(position: vec3<f32>) -> Varying {
  let slot = u32(position.z + 0.5);
  let column = i32(position.x + 0.5);
  let row = i32(position.y + 0.5);
  let line = i32(slot * SIDE) + row;
  let node = textureLoad(pose, vec2<i32>(column % i32(SIDE), line), 0);
  let facing = textureLoad(pose, vec2<i32>(column % i32(SIDE) + i32(SIDE), line), 0);
  let origin = texel(slot, T_ORIGIN);
  var local = node.xyz;
  var normal = facing.xyz;
  var wet = node.w;
  if (shared_texel(S_EYE).w > 0.5) {
    let clock = shared_texel(S_CLOCK);
    let wind = texel(slot, T_WIND);
    let gust = texel(slot, T_GUST);
    let ahead = wind.xz / max(length(wind.xz), 1e-4);
    let bend = sway_bend(wind.xz, vec2<u32>(u32(clock.x), u32(clock.y)), u32(clock.z), clock.w, gust.w, 0.6);
    let ripple = sin(gust.y + dot(local.xz, ahead) * 3.696 - local.y * 2.3) * length(bend) * 0.35;
    let free = facing.w;
    if (origin.w == KIND_AFLOAT) {
      let down = position.y / f32(SIDE - 1u);
      let beat = texel(slot, T_STUFF).w * smoothstep(0.1, BELL_SHARE, down);
      let squeeze = beat * mix(0.24, 0.1, smoothstep(BELL_SHARE, 1.0, down));
      local = vec3<f32>(local.x * (1.0 - squeeze), local.y - beat * texel(slot, T_GRID).x * 0.12, local.z * (1.0 - squeeze));
    }
    local += vec3<f32>(bend.x - ahead.y * ripple, -0.5 * dot(bend, bend), bend.y + ahead.x * ripple) * free;
    normal = normalize(normal + vec3<f32>(bend.x, ripple, bend.y) * 0.4);
    wet = texel(slot, T_SLOPE).w;
  }
  var out: Varying;
  out.at = origin.xyz + in_render(slot, local);
  out.normal = in_render(slot, normal);
  out.uv = vec2<f32>(position.x / f32(SIDE), position.y / f32(SIDE - 1u));
  if (origin.w < KIND_JELLY) {
    out.uv.x = position.x / f32(SIDE - 1u);
  }
  out.wet = wet;
  out.slot = slot;
  out.clip = view.clip_from_world * vec4<f32>(out.at, 1.0);
  return out;
}

@vertex
fn soft_vertex(@location(0) position: vec3<f32>) -> Varying {
  return placed(position);
}

@vertex
fn soft_shadow_vertex(@location(0) position: vec3<f32>) -> Varying {
  var out = placed(position);
  out.clip.z = min(out.clip.z, out.clip.w);
  return out;
}

fn sieve(at: vec2<f32>) -> f32 {
  return fract(52.9829189 * fract(dot(floor(at), vec2<f32>(0.06711056, 0.00583715))));
}

fn frayed(edge_m: f32, along_m: f32, seed: f32, longest: f32) -> f32 {
  let strand = floor(along_m * 260.0);
  let ragged = longest * (0.25 + 0.75 * soft_noise(vec2<f32>(along_m * 9.0, seed), seed));
  let gone = ragged * (0.35 + 0.65 * hash_unit(strand, floor(seed), 3.0));
  return smoothstep(gone - 0.004, gone, edge_m);
}

fn cloth_cover(kind: f32, uv: vec2<f32>, size: vec2<f32>, seed: f32, pixel_m: f32) -> f32 {
  let m = uv * size;
  if (kind == KIND_NET) {
    let cell = vec2<f32>(m.x + m.y, m.x - m.y) / MESH_M;
    let away = abs(fract(cell) - 0.5) * MESH_M;
    let line = 0.5 * MESH_M - max(away.x, away.y);
    let knots = 0.5 * MESH_M - min(away.x, away.y);
    let half_twine = TWINE_M * 0.5 * (1.9 - 0.9 * smoothstep(0.0, 0.012, knots));
    let soft = max(pixel_m, 1e-5);
    let sharp = 1.0 - smoothstep(half_twine - soft * 0.5, half_twine + soft * 0.5, line);
    let mean = clamp(2.0 * TWINE_M / MESH_M, 0.0, 1.0);
    let rope = step(min(min(m.x, size.x - m.x), min(m.y, size.y - m.y)), 0.012);
    let hole = step(soft_noise(m * 2.6 + seed, seed + 5.0), 0.86);
    return max(mix(sharp, mean, smoothstep(0.25, 0.7, soft / MESH_M)) * hole, rope);
  }
  let hem = min(m.x, size.x - m.x);
  if (kind == KIND_FLAG) {
    let tear = 0.12 + 0.3 * pow(soft_noise(vec2<f32>(m.y * 7.0, seed), seed), 2.0) + 0.34 * step(0.62, soft_noise(vec2<f32>(m.y * 13.0, seed + 9.0), seed)) * soft_noise(vec2<f32>(m.y * 30.0, 1.0), seed);
    let holes = smoothstep(0.80, 0.83, soft_noise(m * 6.0 + seed, seed + 2.0)) * smoothstep(0.25, 0.7, uv.x);
    let sides = min(frayed(m.y, m.x, seed + 1.0, 0.012), frayed(size.y - m.y, m.x, seed + 2.0, 0.018));
    return min(min(frayed(size.x - m.x, m.y, seed, tear), sides), 1.0 - holes);
  }
  let low = frayed(size.y - m.y, m.x, seed, FRAY_M);
  return min(min(low, frayed(m.y, m.x, seed + 4.0, 0.006)), frayed(hem, m.y, seed + 7.0, 0.01));
}

fn sheet_size(slot: u32) -> vec2<f32> {
  return texel(slot, T_GRID).xy * f32(SIDE - 1u);
}

@fragment
fn cloth_shadow_fragment(in: Varying) {
  let size = sheet_size(in.slot);
  let across = fwidth(in.uv * size);
  let cover = cloth_cover(texel(in.slot, T_ORIGIN).w, in.uv, size, texel(in.slot, T_LOOK).w, max(across.x, across.y));
  if (cover * texel(in.slot, T_AXIS_X).w <= sieve(in.clip.xy)) {
    discard;
  }
}

fn shadow_tap(at: vec2<f32>, layer: i32, depth: f32) -> f32 {
  return textureSampleCompareLevel(directional_shadow_textures, directional_shadow_sampler, at, layer, depth);
}

fn sun_share(at: vec3<f32>, normal: vec3<f32>) -> f32 {
  let sun = shared_texel(S_SUN).xyz;
  let away = dot(at - shared_texel(S_EYE).xyz, shared_texel(S_FORWARD).xyz);
  for (var i = 0u; i < min(lights.n_directional_lights, LIGHTS); i++) {
    let casts = (lights.directional_lights[i].flags & LIGHT_CASTS) != 0u;
    if (!casts || dot(lights.directional_lights[i].direction_to_light, sun) < 0.999) {
      continue;
    }
    for (var k = 0u; k < min(lights.directional_lights[i].num_cascades, CASCADES); k++) {
      if (away >= lights.directional_lights[i].cascades[k].far_bound) {
        continue;
      }
      let spread = lights.directional_lights[i].cascades[k].texel_size;
      let lifted = at + normal * (lights.directional_lights[i].shadow_normal_bias * spread) + sun * (lights.directional_lights[i].shadow_depth_bias + SHADOW_LIFT_M + spread);
      let clip = lights.directional_lights[i].cascades[k].clip_from_world * vec4<f32>(lifted, 1.0);
      let ndc = clip.xyz / clip.w;
      if (any(abs(ndc.xy) > vec2<f32>(1.0)) || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
      }
      let uv = ndc.xy * vec2<f32>(0.5, -0.5) + 0.5;
      let reach = 0.75 / vec2<f32>(textureDimensions(directional_shadow_textures).xy);
      let layer = i32(lights.directional_lights[i].depth_texture_base_index + k);
      return 0.25 * (shadow_tap(uv + reach, layer, ndc.z) + shadow_tap(uv - reach, layer, ndc.z)
        + shadow_tap(uv + vec2<f32>(reach.x, -reach.y), layer, ndc.z) + shadow_tap(uv + vec2<f32>(-reach.x, reach.y), layer, ndc.z));
    }
    return 1.0;
  }
  return 1.0;
}

fn graded(lit: vec3<f32>) -> vec3<f32> {
  let night = shared_texel(S_NIGHT);
  if (night.w < 0.5) {
    return lit;
  }
  let sun = shared_texel(S_SUN);
  let irradiance = shared_texel(S_IRRADIANCE);
  let exposed = (lit * sun.w + night.xyz) * irradiance.w;
  let aces = clamp(exposed * (exposed * 2.51 + 0.03) / (exposed * (exposed * 2.43 + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
  let saturated = mix(vec3<f32>(dot(aces, LUMA)), aces, shared_texel(S_AMBIENT).w);
  let contrasted = clamp((saturated - 0.5) * shared_texel(S_FILL).w + 0.5, vec3<f32>(0.0), vec3<f32>(1.0));
  return pow(contrasted, vec3<f32>(1.0 / 2.2));
}

#ifdef VEG_LIVING
fn soft_veiled(colour: vec3<f32>, at: vec3<f32>) -> vec3<f32> {
  let toward = at - shared_texel(S_EYE).xyz;
  let distance_m = length(toward);
  return air_veiled(colour, toward / max(distance_m, 1e-4), distance_m);
}

#endif
fn sky_toward(direction: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
  let rise = dot(direction, up);
  let ambient = shared_texel(S_AMBIENT).xyz;
  return ambient * mix(0.35, mix(1.5, 1.0, clamp(rise, 0.0, 1.0)), smoothstep(-0.12, 0.08, rise));
}

fn glint(n: vec3<f32>, half_way: vec3<f32>, power: f32) -> f32 {
  return (power + 8.0) / (8.0 * PI) * pow(max(dot(n, half_way), 0.0), power);
}

@fragment
fn cloth_fragment(in: Varying) -> @location(0) vec4<f32> {
  let origin = texel(in.slot, T_ORIGIN);
  let look = texel(in.slot, T_LOOK);
  let size = sheet_size(in.slot);
  let m = in.uv * size;
  let across_x = dpdx(in.at);
  let across_y = dpdy(in.at);
  let uv_x = dpdx(m);
  let uv_y = dpdy(m);
  let pixel_m = max(max(abs(uv_x.x) + abs(uv_y.x), abs(uv_x.y) + abs(uv_y.y)), 1e-6);
  let cover = cloth_cover(origin.w, in.uv, size, look.w, pixel_m) * texel(in.slot, T_AXIS_X).w;
  if (cover <= sieve(in.clip.xy)) {
    discard;
  }

  let warp = normalize((across_x * uv_y.y - across_y * uv_x.y) * sign(uv_x.x * uv_y.y - uv_y.x * uv_x.y) + vec3<f32>(1e-9, 0.0, 0.0));
  let eye = normalize(shared_texel(S_EYE).xyz - in.at);
  var n = normalize(in.normal);
  n = select(-n, n, dot(n, eye) >= 0.0);
  let weft = cross(n, warp);
  let seen = 1.0 - smoothstep(0.15, 0.55, pixel_m * THREADS_PER_M);
  let thread = m * THREADS_PER_M;
  let over = step(0.5, fract((floor(thread.x) + floor(thread.y)) * 0.5));
  let round = (fract(thread) - 0.5) * 2.0;
  let is_net = origin.w == KIND_NET;
  let weave = select(vec2<f32>(round.x * over, round.y * (1.0 - over)) * 0.55 * seen, vec2<f32>(0.0), is_net);
  let crease = (vec2<f32>(soft_noise(m * 5.0 + vec2<f32>(0.35, 0.0), look.w), soft_noise(m * 5.0 + vec2<f32>(0.0, 0.35), look.w)) - soft_noise(m * 5.0, look.w)) * select(0.35, 0.0, is_net);
  let detail = normalize(n + warp * (weave.x + crease.x) + weft * (weave.y + crease.y));

  let wet = smoothstep(0.05, 0.75, in.wet + 0.12 * (soft_noise(m * 3.0, look.w + 11.0) - 0.5));
  var stain = 0.82 + 0.3 * soft_noise(m * 2.2, look.w + 1.0);
  stain *= mix(1.0, 0.78, (1.0 - smoothstep(0.0, 0.18, size.y - m.y)) * soft_noise(vec2<f32>(m.x * 6.0, 2.0), look.w));
  var dye = look.xyz;
  if (origin.w == 0.0) {
    dye = mix(dye, vec3<f32>(0.62, 0.58, 0.49), smoothstep(0.46, 0.54, abs(fract(m.x * 2.1) - 0.5) * 2.0));
  }
  let shade_of_weave = 1.0 - 0.28 * seen * (1.0 - (1.0 - round.x * round.x) * (1.0 - round.y * round.y));
  let albedo = dye * stain * mix(1.0, 0.5, wet) * select(shade_of_weave, 1.0, is_net);

  let sun = shared_texel(S_SUN).xyz;
  let up = texel(in.slot, T_AXIS_UP).xyz;
  let sun_side = select(-n, n, dot(n, sun) >= 0.0);
#ifdef VEG_LIVING
  let light = shared_texel(S_IRRADIANCE).xyz * sun_share(in.at, sun_side) * air_shade(in.at);
#else
  let light = shared_texel(S_IRRADIANCE).xyz * sun_share(in.at, sun_side);
#endif
  let facing = dot(detail, sun);
  let through = select(mix(0.3, 0.42, wet), 0.08, is_net);
  let behind = max(-dot(n, sun), 0.0);
  let filtered = pow(max(dye * stain, vec3<f32>(0.001)), vec3<f32>(0.55)) * dye;
  var lit = albedo * light * (max(facing, 0.0) / PI) + filtered * light * (behind * through / PI);
  let ambient = shared_texel(S_AMBIENT).xyz;
  let open = 0.62 + 0.38 * dot(detail, up);
  lit += albedo * ambient * open + filtered * ambient * (through * (0.62 - 0.38 * dot(detail, up))) + shared_texel(S_FILL).xyz;

  let half_way = normalize(eye + sun);
  let grazing = pow(1.0 - max(dot(detail, eye), 0.0), 4.0);
  let fuzz = grazing * (1.0 - wet) * 0.16;
  lit += dye * light * (fuzz * max(facing + 0.3, 0.0) / PI) + dye * ambient * fuzz;
  let film = (0.03 + 0.5 * grazing) * wet;
  lit += light * (glint(detail, half_way, 90.0) * film * step(0.0, facing)) + sky_toward(reflect(-eye, detail), up) * film * 0.8;
#ifdef VEG_LIVING
  return vec4<f32>(soft_veiled(graded(lit), in.at), 1.0);
#else
  return vec4<f32>(graded(lit), 1.0);
#endif
}

struct Jelly {
  cover: f32,
  absorbed: vec3<f32>,
  density: f32,
  glow: vec3<f32>,
  sheen: vec3<f32>,
  normal: vec3<f32>,
  thick: f32,
}

fn jelly_at(in: Varying) -> Jelly {
  let look = texel(in.slot, T_LOOK);
  let size = texel(in.slot, T_GRID).xy;
  let up = texel(in.slot, T_AXIS_UP).xyz;
  let eye = normalize(shared_texel(S_EYE).xyz - in.at);
  let turn = in.uv.x * 2.0 * PI;
  let down = in.uv.y / BELL_SHARE;
  let arm = clamp((in.uv.y - BELL_SHARE) / (1.0 - BELL_SHARE), 0.0, 1.0);
  let is_bell = down <= 1.0;
  let grain = soft_noise(vec2<f32>(in.uv.x * 48.0, in.uv.y * 30.0), look.w) - 0.5;
  var n = normalize(in.normal + up * (grain * 0.12));
  n = select(-n, n, dot(n, eye) >= 0.0);
  let square_on = max(dot(n, eye), 0.0);

  let dome = sqrt(max(1.0 - down * down, 0.02));
  var thick = size.x * 0.75 * dome / max(square_on, 0.3);
  if (!is_bell) {
    thick = size.x * mix(0.16, 0.03, arm);
  }

  let strands = abs(fract(in.uv.x * 8.0 + 0.08 * sin(arm * 9.0 + look.w)) - 0.5) * 2.0;
  let frill = 0.12 * sin(arm * 46.0 + turn * 3.0 + look.w);
  let cover = select(smoothstep(0.0, 0.16, mix(1.0, 0.42, sqrt(arm)) + frill * arm - strands) * (1.0 - smoothstep(0.93, 1.0, arm)), 1.0, is_bell);

  let petals = cos(turn * 4.0 + look.w);
  let horseshoe = (1.0 - smoothstep(0.03, 0.075, abs(down - GONAD_AT - 0.07 * petals))) * smoothstep(-0.55, 0.05, petals);
  let canals = pow(abs(cos(turn * 8.0 + look.w * 2.0)), 48.0) * smoothstep(0.42, 0.6, down) * (1.0 - smoothstep(0.96, 1.0, down));
  let ring = 1.0 - smoothstep(0.0, 0.035, abs(down - 0.955));
  let inside = select(vec3<f32>(0.0), look.xyz * (horseshoe * 0.9 + canals * 0.35) + vec3<f32>(0.75, 0.7, 0.72) * ring * 0.45, is_bell);
  let organs = max(max(inside.x, inside.y), inside.z);

  let absorbed = exp(-thick * mix(vec3<f32>(2.2, 4.6, 3.8), vec3<f32>(6.0, 4.0, 3.0) * (1.2 - look.xyz), 0.35)) * exp(-organs * (1.3 - look.xyz) * 1.6);
  let density = 1.0 - exp(-thick * 5.5 - organs * 0.9 - select(0.35 * (1.0 - arm), 0.0, is_bell));

  let sun = shared_texel(S_SUN).xyz;
#ifdef VEG_LIVING
  let light = shared_texel(S_IRRADIANCE).xyz * sun_share(in.at, select(-n, n, dot(n, sun) >= 0.0)) * air_shade(in.at);
#else
  let light = shared_texel(S_IRRADIANCE).xyz * sun_share(in.at, select(-n, n, dot(n, sun) >= 0.0));
#endif
  let ambient = shared_texel(S_AMBIENT).xyz;
  let milk = mix(vec3<f32>(0.72, 0.78, 0.84), look.xyz, clamp(organs + select(0.35, 0.0, is_bell), 0.0, 0.85));
  let wrap = clamp(dot(n, sun) * 0.5 + 0.5, 0.0, 1.0);
  let ahead = pow(max(dot(-eye, sun), 0.0), 6.0);
  let glow = milk * density * (light * ((wrap * wrap * 0.55 + ahead * 0.9) / PI) + ambient * 0.62);

  let fresnel = 0.035 + 0.965 * pow(1.0 - square_on, 5.0);
  let half_way = normalize(eye + sun);
  let wet = max(in.wet, 0.55);
  let gloss = (glint(n, half_way, 420.0) * 0.6 + glint(n, half_way, 46.0) * 0.2) * (0.035 + 0.965 * pow(1.0 - max(dot(half_way, eye), 0.0), 5.0));
  let sheen = sky_toward(reflect(-eye, n), up) * fresnel * wet + light * (gloss * wet * step(0.0, dot(n, sun)));
  return Jelly(cover * texel(in.slot, T_AXIS_X).w, absorbed, density, glow, sheen, n, thick);
}

@fragment
fn jelly_fragment(in: Varying) -> @location(0) vec4<f32> {
  let jelly = jelly_at(in);
  if (jelly.cover <= sieve(in.clip.xy)) {
    discard;
  }
  let seen_through = view.clip_from_world * vec4<f32>(in.at - jelly.normal * (jelly.thick * 0.33), 1.0);
  let straight = in.clip.xy / vec2<f32>(textureDimensions(view_transmission_texture));
  let bent = seen_through.xy / max(seen_through.w, 1e-4) * vec2<f32>(0.5, -0.5) + 0.5;
  let uv = clamp(mix(straight, bent, 0.85), vec2<f32>(0.001), vec2<f32>(0.999));
  let behind = textureSampleLevel(view_transmission_texture, view_transmission_sampler, uv, 0.0).rgb;
  let color = behind * jelly.absorbed * (1.0 - 0.55 * jelly.density) + graded(jelly.glow + jelly.sheen);
#ifdef VEG_LIVING
  return vec4<f32>(soft_veiled(color, in.at), 1.0);
#else
  return vec4<f32>(color, 1.0);
#endif
}

@fragment
fn afloat_fragment(in: Varying) -> @location(0) vec4<f32> {
  let jelly = jelly_at(in);
  let body = clamp(jelly.density * 0.8 + 0.22 + 0.5 * pow(1.0 - max(dot(jelly.normal, normalize(shared_texel(S_EYE).xyz - in.at)), 0.0), 3.0), 0.0, 1.0);
  if (jelly.cover * body <= sieve(in.clip.xy)) {
    discard;
  }
  let water = shared_texel(S_AMBIENT).xyz * vec3<f32>(0.10, 0.26, 0.29);
#ifdef VEG_LIVING
  return vec4<f32>(soft_veiled(graded(jelly.glow / max(body, 0.2) + water * (1.0 - jelly.density)), in.at), 1.0);
#else
  return vec4<f32>(graded(jelly.glow / max(body, 0.2) + water * (1.0 - jelly.density)), 1.0);
#endif
}
