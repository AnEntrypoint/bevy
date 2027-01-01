export const CAMERA_WORDS = 116, CAMERA_STRIDE = 512, CAMERAS = 120, CAMERA_SLOTS = 512, PASS_WORDS = 12;

export const prelude = `
struct Thing { at: u32 }
struct Camera_ {
  matrix: mat4x4f, inverse: mat4x4f, near_: mat4x4f,
  at: vec3f, fov: f32, forward: vec3f, time: f32, right: vec3f, dt: f32, up: vec3f, detail: f32,
  origin: vec3i, space: u32, resolution: vec2f, display: vec2f, viewport: vec4f, crop_: vec4f, clip: vec4f, sides_: vec4f,
  pick_: vec3f, deep_: f32, peak: f32, dense: f32, bare_: f32, layer_: f32, slot_: u32, room_: f32, whole_: vec2f,
  lens_: vec4f, @size(16) thing: Thing, tail_: array<vec4f, 2>,
}
struct CameraRow_ { @size(512) c: Camera_ }
struct Pass_ { count: u32, layer: u32, turn: u32, me: f32, dt: f32, detail: f32, benchmark: f32, words: u32, clear: vec3f, tiles: u32 }
struct Pixel { uv: vec2f, px: vec2u, layer: u32 }
alias gpuHalf = f32;
var<private> rel_: vec3f;
var<private> wld_: vec3f;
var<private> unseen_: bool;
fn there_(uv: vec2f) -> vec2f { return uv; }
fn me() -> f32 { return pass_.me; }
fn same(a: Thing, b: Thing) -> bool { return a.at == b.at; }
fn rotated_(q: vec4f, v: vec3f) -> vec3f { let t = 2.0 * cross(q.xyz, v); return v + q.w * t + cross(q.xyz, t); }
fn rotate(v: vec3f, k: Thing) -> vec3f { return rotated_(turned_(k), v); }
fn toWorld(p: vec3f, k: Thing) -> vec3f { var d_ = rotated_(turned_(k), p * sized_(k)); if (camera.space == 0u) { d_.y = -d_.y; } rel_ = place_(k, camera.origin) + d_; wld_ = vec3f(camera.origin) + rel_; return wld_; }
fn worldNormal(n: vec3f, k: Thing) -> vec3f { let s = sized_(k); return normalize(rotated_(turned_(k), n / select(s, vec3f(1.0), s == vec3f(0.0)))); }
fn oklch_(c: vec3f) -> vec3f {
  let h = radians(c.z); let a = c.y * cos(h); let b = c.y * sin(h);
  let l = c.x + 0.3963377774 * a + 0.2158037573 * b; let m = c.x - 0.1055613458 * a - 0.0638541728 * b; let s = c.x - 0.0894841775 * a - 1.2914855480 * b;
  let q = vec3f(l * l * l, m * m * m, s * s * s);
  return max(vec3f(dot(q, vec3f(4.0767416621, -3.3077115913, 0.2309699292)), dot(q, vec3f(-1.2684380046, 2.6097574011, -0.3413193965)), dot(q, vec3f(-0.0041960863, -0.7034186147, 1.7076147010))), vec3f(0.0));
}
fn tint(k: Thing) -> vec3f { let c = tone_(k); if (c.w == 0.0) { return vec3f(1.0); } return oklch_(c.xyz); }
fn quad(i: u32) -> vec2f { let k = i % 6u; return vec2f(f32(k == 1u || k == 2u || k == 4u), f32(k == 2u || k == 4u || k == 5u)); }
fn fullscreen(i: u32) -> vec4f { return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0); }
fn hash(a: u32, b: u32) -> vec4f {
  var v = vec4u(a, b, a ^ 0x9e3779b9u, b + 0x7f4a7c15u) * 1664525u + 1013904223u;
  v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z; v ^= v >> vec4u(16u);
  v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
  return vec4f(v >> vec4u(8u)) / 16777216.0;
}
fn placed_(at: vec3f, cam: Camera_) -> vec4f { return cam.near_ * vec4f(at - vec3f(cam.origin), 1.0); }
fn project(at: vec3f, cam: Camera_) -> vec3f { let p = placed_(at, cam); return vec3f(vec2f(0.5, -0.5) * p.xy / p.w + 0.5, p.z / p.w); }
fn meters(z: f32, cam: Camera_) -> f32 { if (cam.fov == 0.0) { return z * cam.deep_; } return cam.deep_ / max(1.0 - z, 1e-9); }
fn pixels(long: f32, at: vec3f) -> f32 { if (camera.fov == 0.0) { return long * camera.lens_.y; } return long * camera.lens_.y / max(dot(at - camera.at, camera.forward), 1e-4); }
fn along_(uv: vec2f, cam: Camera_) -> f32 { if (cam.fov == 0.0) { return 1.0; } return length(vec3f((2.0 * uv.x - 1.0) * cam.lens_.z, (1.0 - 2.0 * uv.y) * cam.lens_.w, 1.0)); }
fn redrawRect() -> vec4f { let a = (vec2f(-1.0, 1.0) - camera.crop_.zw) / camera.crop_.xy; let b = (vec2f(1.0, -1.0) - camera.crop_.zw) / camera.crop_.xy; return vec4f(a.x * 0.5 + 0.5, 0.5 - a.y * 0.5, b.x * 0.5 + 0.5, 0.5 - b.y * 0.5); }
fn sharp(uv: vec2f, size: vec2f) -> vec2f { let p = uv * size; let w = max(fwidth(p), vec2f(1e-5)); let f = floor(p - 0.5) + 0.5; return (f + clamp((p - f - 0.5) / min(w, vec2f(1.0)) + 0.5, vec2f(0.0), vec2f(1.0))) / size; }
fn displayColor(light: vec3f) -> vec3f { return max(light, vec3f(0.0)); }
fn glassColor_(light: vec3f) -> vec3f { let c = saturate(light); return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308)); }
fn shows_(c: vec4f) -> vec4f { return vec4f(glassColor_(c.rgb), c.a); }
fn finite_(v: vec4f, most: f32) -> vec4f { return clamp(select(vec4f(0.0), v, v == v), vec4f(-most), vec4f(most)); }
fn faced_way_(way: vec3f) -> vec3f { return select(way, normalize(way), dot(way, way) > 0.0); }
fn lens_way_(uv: vec2f) -> vec3f { return camera.forward + camera.right * ((2.0 * uv.x - 1.0) * camera.lens_.z) + camera.up * ((1.0 - 2.0 * uv.y) * camera.lens_.w); }
fn stood_(uv: vec2f, z: f32) -> vec3f {
  let far = meters(z, camera); let side = camera.right * ((2.0 * uv.x - 1.0) * camera.lens_.z) + camera.up * ((1.0 - 2.0 * uv.y) * camera.lens_.w);
  if (camera.fov == 0.0) { return camera.at + side + camera.forward * (far - camera.lens_.x); } return camera.at + (camera.forward + side) * far;
}
fn drew_(c: vec4f) -> vec4f { if (camera.bare_ == 1.0) { return vec4f(c.rg, max(c.b, 1e-6), c.a); } return c; }
fn halves_(n: vec3f) -> vec2f { let q = n.xy / max(abs(n.x) + abs(n.y) + abs(n.z), 1e-9); return select(q, (1.0 - abs(q.yx)) * select(vec2f(-1.0), vec2f(1.0), q >= vec2f(0.0)), n.z < 0.0); }
fn whole_(e: vec2f) -> vec3f { var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y)); let t = max(-n.z, 0.0); n.x += select(t, -t, n.x >= 0.0); n.y += select(t, -t, n.y >= 0.0); return normalize(n); }
fn light_word_(c: vec3f) -> u32 {
  let v = clamp(select(vec3f(0.0), c, c == c), vec3f(0.0), vec3f(65408.0)); let most = max(v.r, max(v.g, v.b)); if (most < 1.0e-9) { return 0u; }
  let e = clamp(i32(floor(log2(most))), -16, 15) + 16; var step = exp2(f32(e - 24)); var k = e; if (floor(most / step + 0.5) >= 512.0) { step *= 2.0; k += 1; }
  let m = vec3u(floor(v / step + 0.5)); return m.r | (m.g << 9u) | (m.b << 18u) | (u32(k) << 27u);
}
fn word_light_(w: u32) -> vec3f { return vec3f(f32(w & 511u), f32((w >> 9u) & 511u), f32((w >> 18u) & 511u)) * exp2(f32(w >> 27u) - 24.0); }
fn foldNormal(n: vec3f) -> u32 { return pack2x16snorm(halves_(n)); }
fn foldedNormal(e: u32) -> vec3f { return whole_(unpack2x16snorm(e)); }
fn rested_(at: vec3f, height: f32, k: Thing) -> vec4f { return vec4f(at * height, 0.0); }
fn fogged(lit: vec3f, at: vec3f) -> vec3f { return lit; }
fn lighted_(color: vec3f, at: vec3f, normal: vec3f) -> vec3f { return color; }
`;
