export const CASCADES = 4, SPOT_SHADES = 4, MOST_LAMPS = 128, TILES = [32, 18], SLICES = 64, LAMP_WORDS = 4, CLUSTER_AT = MOST_LAMPS * LAMP_WORDS, ENV_MIPS = 6, ENV_SIZE = 128, LOOK = 24, SCENE_VECS = 102, SCENE_AT = { sun_to: 0, sun: 4, sky: 8, ground: 12, ambient: 16, fog: 20, fogs: 24, splits: 28, texels: 32, shade: 36, spots: 100, counts: 164, slices: 168, sound: 172, spectrum: 176, more: 304 };

export const COMMON = `struct Camera { view: mat4x4f, projection: mat4x4f, world: mat4x4f, unprojection: mat4x4f, clip: mat4x4f, eye: vec4f, size: vec4f, range: vec4f, ahead: vec4f, flags: vec4f, wind: vec4f, plane: vec4f, spare: vec4f, more: vec4f }
@group(0) @binding(0) var<uniform> camera: Camera;
struct Own_ { a: vec4f, b: vec4f, c: vec4f }
@group(0) @binding(3) var<uniform> pass_: Own_;
@group(0) @binding(4) var smooth_clamp: sampler;
@group(0) @binding(5) var sharp_clamp: sampler;
@group(0) @binding(6) var smooth_repeat: sampler;
@group(0) @binding(7) var shade_compare: sampler_comparison;
`;

export const SCENE = `struct Thing { a: vec4f, b: vec4f, c: vec4f, tint: vec4f, facts: vec4u }
struct Scene { sun_to: vec4f, sun: vec4f, sky: vec4f, ground: vec4f, ambient: vec4f, fog: vec4f, fogs: vec4f, splits: vec4f, texels: vec4f, shade: array<mat4x4f, ${CASCADES}>, spots: array<mat4x4f, ${SPOT_SHADES}>, counts: vec4f, slices: vec4f, sound: vec4f, spectrum: array<vec4f, 32>, more: array<vec4f, 26> }
@group(1) @binding(0) var<storage, read> things: array<Thing>;
@group(1) @binding(1) var<storage, read> seen: array<u32>;
@group(1) @binding(2) var<storage, read> looks: array<vec4f>;
@group(1) @binding(3) var<storage, read> bones: array<vec4f>;
@group(1) @binding(4) var<uniform> scene: Scene;
@group(1) @binding(5) var<storage, read> lamps: array<vec4u>;
@group(1) @binding(6) var shades: texture_depth_2d_array;
@group(1) @binding(7) var surround: texture_2d_array<f32>;
@group(1) @binding(8) var behind: texture_2d<f32>;
@group(1) @binding(9) var deep: texture_depth_2d;
var<private> thing_at: u32;
var<private> look_at: u32;
var<private> lit_shadow: f32;
var<private> shade_from: vec3f;
var<private> shade_moved: bool;
fn world_of(n: u32) -> mat4x4f { let t = things[n]; return mat4x4f(vec4f(t.a.x, t.b.x, t.c.x, 0.0), vec4f(t.a.y, t.b.y, t.c.y, 0.0), vec4f(t.a.z, t.b.z, t.c.z, 0.0), vec4f(t.a.w, t.b.w, t.c.w, 1.0)); }
fn normal_of(n: u32) -> mat3x3f { let t = things[n]; let x = vec3f(t.a.x, t.b.x, t.c.x); let y = vec3f(t.a.y, t.b.y, t.c.y); let z = vec3f(t.a.z, t.b.z, t.c.z); let turn = select(-1.0, 1.0, dot(cross(x, y), z) >= 0.0); return mat3x3f(cross(y, z) * turn, cross(z, x) * turn, cross(x, y) * turn); }
fn unworld_of(n: u32) -> mat4x4f { let m = world_of(n); let x = m[0].xyz; let y = m[1].xyz; let z = m[2].xyz; let d = 1.0 / dot(cross(x, y), z); let r = transpose(mat3x3f(cross(y, z) * d, cross(z, x) * d, cross(x, y) * d)); return mat4x4f(vec4f(r[0], 0.0), vec4f(r[1], 0.0), vec4f(r[2], 0.0), vec4f(-(r * m[3].xyz), 1.0)); }
fn scale_of(n: u32) -> vec3f { let m = world_of(n); return vec3f(length(m[0].xyz), length(m[1].xyz), length(m[2].xyz)); }
`;

export const LIGHTS = `fn octa(n: vec3f) -> vec2f { let p = n.xz / (abs(n.x) + abs(n.y) + abs(n.z)); let q = select(p, (1.0 - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0)), n.y < 0.0); return q * 0.5 + 0.5; }
fn unocta(uv: vec2f) -> vec3f { let q = uv * 2.0 - 1.0; var n = vec3f(q.x, 1.0 - abs(q.x) - abs(q.y), q.y); if (n.y < 0.0) { let s = select(vec2f(-1.0), vec2f(1.0), n.xz >= vec2f(0.0)); n = vec3f((1.0 - abs(n.z)) * s.x, n.y, (1.0 - abs(n.x)) * s.y); } return normalize(n); }
fn skyward_of(n: vec3f, roughness: f32) -> vec3f { let top = ${ENV_MIPS}.0 - 1.0; let level = clamp(roughness, 0.0, 1.0) * top; let edge = exp2(level) / f32(textureDimensions(surround).x); let uv = octa(n) * (1.0 - edge) + edge * 0.5; return textureSampleLevel(surround, smooth_clamp, uv, 0, level).rgb; }
fn around(n: vec3f, roughness: f32) -> vec3f { return skyward_of(n, roughness) * scene.sky.w; }
fn irradiance(n: vec3f) -> vec3f { let up = n.y * 0.5 + 0.5; return textureSampleLevel(surround, smooth_clamp, octa(n) * (31.0 / 32.0) + 0.5 / 32.0, 1, 2.0).rgb * scene.sky.w + mix(scene.ground.rgb, scene.sky.rgb, up) + scene.ambient.rgb; }
fn shade_tap(layer: i32, p: vec3f) -> f32 { return textureSampleCompareLevel(shades, shade_compare, p.xy, layer, p.z); }
fn shade_soft(layer: i32, p: vec3f, wide: f32) -> f32 {
  let size = vec2f(textureDimensions(shades).xy); let at = p.xy * size - 0.5; let f = fract(at); let base = (floor(at) + 0.5) / size; let t = wide / size; let z = p.z;
  let w0 = 3.0 - 2.0 * f; let w1 = 1.0 + 2.0 * f; let u = vec2f((2.0 - f.x) / w0.x - 1.0, f.x / w1.x + 1.0) * t.x; let v = vec2f((2.0 - f.y) / w0.y - 1.0, f.y / w1.y + 1.0) * t.y;
  return (w0.x * w0.y * shade_tap(layer, vec3f(base + vec2f(u.x, v.x), z)) + w1.x * w0.y * shade_tap(layer, vec3f(base + vec2f(u.y, v.x), z)) + w0.x * w1.y * shade_tap(layer, vec3f(base + vec2f(u.x, v.y), z)) + w1.x * w1.y * shade_tap(layer, vec3f(base + vec2f(u.y, v.y), z))) / 16.0;
}
fn cloud_shade(p: vec3f) -> f32 { let k = scene.more[18].w; if (k <= 0.0) { return 1.0; } let at = (p.xz + scene.sun_to.xz / max(scene.sun_to.y, 0.1) * (scene.more[19].x - p.y) - scene.more[19].zw) / 6144.0 + 0.5; let off = max(abs(at.x - 0.5), abs(at.y - 0.5)); let steep = abs(camera.eye.y - p.y) / max(distance(p, camera.eye.xyz), 1e-3); return 1.0 - k * textureSampleLevel(surround, smooth_clamp, at, 1, 0.0).r * (1.0 - smoothstep(0.4, 0.5, off)) * smoothstep(0.002, 0.008, steep); }
fn sun_shade(position: vec3f, normal: vec3f) -> f32 { let from_ = select(position, shade_from, shade_moved); return sun_lit(from_, normal) * cloud_shade(from_); }
fn sun_lit(position: vec3f, normal: vec3f) -> f32 {
  if (scene.sun.w <= 0.0) { return 1.0; }
  let away = dot(position - camera.eye.xyz, camera.ahead.xyz); let count = i32(scene.counts.y);
  for (var k = 0; k < count; k++) {
    if (away > scene.splits[k]) { continue; }
    let lean = 1.0 - max(dot(normal, scene.sun_to.xyz), 0.0);
    let p = scene.shade[k] * vec4f(position + normal * scene.texels[k] * (0.7 + 2.2 * lean), 1.0); let uv = vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2f(0.004)) || any(uv > vec2f(0.996)) || p.z > 1.0) { continue; }
    let lit = shade_soft(k, vec3f(uv, p.z), max(1.0, scene.sun_to.w)); let last = k == count - 1; let fade = select(0.0, smoothstep(0.85, 1.0, away / scene.splits[k]), last);
    return mix(1.0, mix(lit, 1.0, fade), scene.sun.w);
  }
  return 1.0;
}
fn fan_holds(word: u32, off: vec3f) -> bool {
  let q = select(off.xz, off.xy, (word & 1u) == 1u); let long = abs(q.x) + abs(q.y); if (long < 1e-5) { return true; }
  let turn = select(select(2.0 - q.y / long, 3.0 + q.x / long, q.x >= 0.0), select(1.0 - q.x / long, q.y / long, q.x >= 0.0), q.y >= 0.0);
  let at = word >> 1u; let bin = min(u32(turn * 16.0), 63u); let list = lamps[at + (bin >> 2u)][bin & 3u]; let from_ = at + 16u + (list >> 12u);
  for (var k = 0u; k < (list & 4095u); k++) { let e = bitcast<vec4f>(lamps[from_ + k]); let s = e.x * e.w - e.y * e.z; let u = (q.x * e.w - q.y * e.z) / s; let v = (e.x * q.y - e.y * q.x) / s; if (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0) { return true; } }
  return false;
}
fn face_shade(layer: i32, off: vec3f, range: f32) -> f32 {
  let far = select(60.0, range, range > 0.0); let near = max(0.05, far / 400.0); let a = abs(off); var f = 0; var d = a.x; var top = vec3f(0.0, 1.0, 0.0); var front = vec3f(sign(off.x), 0.0, 0.0);
  if (a.y > a.x && a.y >= a.z) { f = 2; d = a.y; top = vec3f(0.0, 0.0, 1.0); front = vec3f(0.0, sign(off.y), 0.0); } else if (a.z > a.x) { f = 4; d = a.z; front = vec3f(0.0, 0.0, sign(off.z)); }
  if (dot(front, vec3f(1.0)) < 0.0) { f += 1; } let size = f32(textureDimensions(shades).x); let wide = floor(size / 3.0); let right = cross(front, top);
  let spot = clamp(vec2f(dot(off, right), -dot(off, top)) / max(d, 1e-4) * 0.495 + 0.5, vec2f(2.0 / wide), vec2f(1.0 - 2.0 / wide)); let z = far * (d - near) / (max(d, 1e-4) * (far - near));
  return shade_soft(layer, vec3f((spot + vec2f(f32(f % 3), f32(f / 3))) * wide / size, z - 0.0004), 1.0);
}
struct Lamp { direction: vec3f, radiance: vec3f, specular: f32, shadow: f32, is_lit: bool }
fn lamp_of(n: u32, position: vec3f, normal: vec3f) -> Lamp {
  let from_ = select(position, shade_from, shade_moved);
  let a = bitcast<vec4f>(lamps[n * 4u]); let b = bitcast<vec4f>(lamps[n * 4u + 1u]); let c = bitcast<vec4f>(lamps[n * 4u + 2u]); let d = bitcast<vec4f>(lamps[n * 4u + 3u]); let kind = lamps[n * 4u + 3u].w & 15u;
  var to = a.xyz - position; if (kind == 2u) { let across = normalize(cross(c.xyz, select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(c.y) > 0.9))); let up = cross(across, c.xyz); to += clamp(dot(-to, across), -d.x, d.x) * across + clamp(dot(-to, up), -d.y, d.y) * up; }
  let far = length(to); let way = to / max(far, 1e-4);
  var fall = 1.0 / max(pow(far, d.z), 0.01); if (a.w > 0.0) { let q = far / a.w; let edge = clamp(1.0 - q * q * q * q, 0.0, 1.0); fall *= edge * edge; if (far > a.w) { return Lamp(way, vec3f(0.0), 0.0, 1.0, false); } }
  if (kind == 1u) { fall *= smoothstep(d.x, d.y, dot(-way, c.xyz)); } if (kind == 2u) { fall *= max(dot(-way, c.xyz), 0.0); } let fan = lamps[n * 4u + 2u].w; if (fan > 0u && !fan_holds(fan, position - a.xyz)) { return Lamp(way, vec3f(0.0), 0.0, 1.0, false); }
  var shadow = 1.0; let shade = lamps[n * 4u + 3u].w >> 4u;
  if (kind == 3u) { if (shade > 0u) { let q = (scene.spots[shade - 1u] * vec4f(from_ + normal * 0.03, 1.0)).xyz; let uv = vec2f(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5); if (all(uv > vec2f(0.0)) && all(uv < vec2f(1.0)) && q.z < 1.0) { shadow = shade_soft(${CASCADES} + i32(shade) - 1, vec3f(uv, q.z - 0.0004), max(d.x, 1.0)); } } return Lamp(-c.xyz, b.rgb, b.w, shadow, true); }
  if (kind == 0u && shade > 0u && fall > 0.0) { let off = from_ + normal * (0.01 + 0.006 * far) - a.xyz; return Lamp(way, b.rgb * fall, b.w, face_shade(${CASCADES} + i32(shade) - 1, off, a.w), true); }
  if (shade > 0u && fall > 0.0) { let p = scene.spots[shade - 1u] * vec4f(from_ + normal * 0.02 * far * 0.1, 1.0); let q = p.xyz / p.w; let uv = vec2f(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5); if (p.w > 0.0 && all(uv > vec2f(0.0)) && all(uv < vec2f(1.0))) { shadow = shade_soft(${CASCADES} + i32(shade) - 1, vec3f(uv, q.z - 0.0004), 1.0); } }
  return Lamp(way, b.rgb * fall, b.w, shadow, fall > 0.0);
}
fn lamp_mask(position: vec3f) -> vec4u {
  if (scene.counts.x <= 0.0) { return vec4u(0u); }
  let p = camera.clip * vec4f(position, 1.0); if (camera.flags.x != 0.0 || p.w <= 0.0) { return lamps[${CLUSTER_AT}u + ${TILES[0] * TILES[1]}u + ${SLICES}u]; }
  let uv = clamp(vec2f(p.x, -p.y) / p.w * 0.5 + 0.5, vec2f(0.0), vec2f(0.9999)); let tile = vec2u(uv * vec2f(${TILES[0]}.0, ${TILES[1]}.0)); let away = max(dot(position - camera.eye.xyz, camera.ahead.xyz), 0.0); let slice = min(u32(log2(1.0 + away) * scene.slices.x), ${SLICES - 1}u);
  return lamps[${CLUSTER_AT}u + tile.y * ${TILES[0]}u + tile.x] & lamps[${CLUSTER_AT}u + ${TILES[0] * TILES[1]}u + slice];
}
var<private> lamp_now: Lamp;
var<private> lamp_left: vec4u;
fn lamp_many(position: vec3f) -> i32 { lamp_left = lamp_mask(position); let n = countOneBits(lamp_left); return i32(n.x + n.y + n.z + n.w) + 1; }
fn lamp_next(i: i32, position: vec3f, normal: vec3f, receives: f32) -> i32 {
  if (i == 0) { lit_shadow = select(1.0, sun_shade(position, normal), receives > 0.0); lamp_now = Lamp(scene.sun_to.xyz, scene.sun.rgb, 1.0, lit_shadow, true); return 0; }
  for (var w = 0u; w < 4u; w++) { let bits = lamp_left[w]; if (bits != 0u) { let k = firstTrailingBit(bits); lamp_left[w] = bits & (bits - 1u); lamp_now = lamp_of(w * 32u + k, position, normal); if (receives <= 0.0) { lamp_now.shadow = 1.0; } return i; } }
  lamp_now = Lamp(normal, vec3f(0.0), 0.0, 1.0, false); return i;
}
struct Surface { albedo: vec3f, normal: vec3f, eye: vec3f, position: vec3f, roughness: f32, metalness: f32, occlusion: f32 }
fn gloss(s: Surface, way: vec3f, f0: vec3f) -> vec3f {
  let h = normalize(way + s.eye); let nl = max(dot(s.normal, way), 0.0); let nv = max(dot(s.normal, s.eye), 1e-3); let nh = max(dot(s.normal, h), 0.0); let vh = max(dot(s.eye, h), 0.0); let a = max(s.roughness * s.roughness, 0.002); let a2 = a * a;
  let d = nh * nh * (a2 - 1.0) + 1.0; let spread = a2 / (3.14159265 * d * d); let hide = 0.5 / max(nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2), 1e-5); let fresnel = f0 + (1.0 - f0) * pow(1.0 - vh, 5.0);
  return fresnel * min(spread * hide, 64.0);
}
fn mirror_share(f0: vec3f, roughness: f32, nv: f32) -> vec3f { let r = roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04); let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y; let ab = vec2f(-1.04, 1.04) * a + r.zw; return f0 * ab.x + ab.y; }
fn shaded(s: Surface, receives: f32) -> vec3f {
  let f0 = mix(vec3f(0.04), s.albedo, s.metalness); let base = s.albedo * (1.0 - s.metalness); let nv = max(dot(s.normal, s.eye), 1e-3); let share = mirror_share(f0, s.roughness, nv);
  let ambient = scene.sky.rgb * 0.5 + scene.ambient.rgb;
  var sum = base * irradiance(s.normal) * s.occlusion + (around(reflect(-s.eye, s.normal), s.roughness) + ambient) * share * s.occlusion;
  let nl = max(dot(s.normal, scene.sun_to.xyz), 0.0);
  if (nl > 0.0) { lit_shadow = select(1.0, sun_shade(s.position, s.normal), receives > 0.0); sum += scene.sun.rgb * nl * lit_shadow * (base / 3.14159265 + gloss(s, scene.sun_to.xyz, f0)); }
  var mask = lamp_mask(s.position);
  for (var w = 0u; w < 4u; w++) { var bits = mask[w]; while (bits != 0u) { let k = firstTrailingBit(bits); bits &= bits - 1u; let lamp = lamp_of(w * 32u + k, s.position, s.normal); let turn = max(dot(s.normal, lamp.direction), 0.0); if (lamp.is_lit && turn > 0.0) { sum += lamp.radiance * turn * select(1.0, lamp.shadow, receives > 0.0) * (base / 3.14159265 + gloss(s, lamp.direction, f0) * lamp.specular); } } }
  return sum;
}
fn haze_low(position: vec3f) -> f32 { let fall = scene.more[20].y; if (fall <= 0.0) { return 1.0; } return exp2(-max(position.y - scene.more[20].x, 0.0) / fall); }
fn fog_tint(way: vec3f) -> vec3f { let k = scene.more[20].z; if (k <= 0.0) { return scene.fog.rgb; } return mix(scene.fog.rgb, skyward_of(normalize(vec3f(way.x, max(way.y, 0.04), way.z)), 0.1), min(k, 1.0)); }
fn haze(position: vec3f) -> f32 { return haze_far(position) * haze_low(position); }
fn haze_far(position: vec3f) -> f32 { let kind = scene.fogs.w; if (kind == 0.0) { return 0.0; } let away = distance(position, camera.eye.xyz); if (kind == 1.0) { return smoothstep(scene.fogs.x, scene.fogs.y, away) * scene.fog.w; } return (1.0 - exp(-scene.fogs.z * scene.fogs.z * away * away)) * scene.fog.w; }
fn fogged(color: vec3f, position: vec3f) -> vec3f { return mix(color, fog_tint(normalize(position - camera.eye.xyz + vec3f(0.0, 1e-5, 0.0))), haze(position)); }
`;
