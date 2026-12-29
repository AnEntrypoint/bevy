import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Texture, Buffer, drawPass, screenProgram, makeGroup, viewRow, bufferRow, plain } from "./gpu.mjs";
import { COMMON, LIGHTS, ENV_SIZE } from "./words.mjs";
import { sun, air, heaven as more, needRound } from "./light.mjs";
import { shared, refresh, MAIN_FORMAT, DEEP_FORMAT } from "./materials.mjs";
import { paint, slotOf } from "./frame.mjs";
import { WIND, main } from "./view.mjs";
import { readColour } from "./colour.mjs";
import { watchers } from "./rows.mjs";
import { moduleOf, pictureOf } from "./pictures.mjs";
import { TSL } from "./nodes.mjs";
import { hourOf, sunWay, isTurning } from "../world/sun.mjs";
import { RAYS, weaveScreen, screenGroup, dropScreen, seatOf, writeSeats } from "./post.mjs";

const { wgslFn, vec3, vec4, float, uniform, uniformArray, texture, screenCoordinate } = TSL;
const RAD = Math.PI / 180, BASE_R = [5.802e-3, 13.558e-3, 33.1e-3], BASE_M = 3.996e-3, OZONE = [0.65e-3, 1.881e-3, 0.085e-3], RAY_KM = 8, MIE_KM = 1.2, EARTH = 6360, ROOF = 6450, STEPS = 14, SUN_POWER = 9, MOON_POWER = 5.2 * 0.0075, MOONLIT = 5;
export const weather = { wet: 0, rain: 0 };
const mix = (a, b, t) => a + (b - a) * t, clamp = (v, a, b) => Math.min(b, Math.max(a, v)), smooth = (a, b, v) => { const t = clamp((v - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };

export { hourOf, sunWay, isTurning };
export const sunShare = (up) => Math.pow(clamp(up / 10.2, 0, 1), 2.7);
export const moonShare = (up) => smooth(6.1, 12.2, -up);

const column = (X, h, c) => { const k = Math.sqrt(X + h); if (c >= 0) return (k / (k * c + 1)) * Math.exp(-h); const x0 = Math.sqrt(Math.max(1 - c * c, 0)) * (X + h); return 2 * Math.sqrt(x0) * Math.exp(Math.min(X - x0, 60)) - (k / (1 - k * c)) * Math.exp(-h); };
const passed = (r, c, rayleigh, mie, out) => { const h = Math.max(r - EARTH, 0), a = RAY_KM * column(EARTH / RAY_KM, h / RAY_KM, c), b = MIE_KM * column(EARTH / MIE_KM, h / MIE_KM, c), o = (c < 0 ? 30 : 15) / Math.sqrt(c * c + 0.02) * Math.exp(-Math.max(h - 25, 0) / 8); for (let k = 0; k < 3; k++) out[k] = Math.exp(-(rayleigh[k] * a + mie[k] * 1.11 * b + OZONE[k] * o)); return out; };
const through = [0, 0, 0], behindMoon = [0, 0, 0];
export function scattered(way, height, s, out = [0, 0, 0]) {
  const r0 = EARTH + 0.05 + Math.max(height, 0) * 0.001, y = way[1], half = r0 * y, low = half * half - r0 * r0 + EARTH * EARTH, long = y < 0 && low > 0 ? -half - Math.sqrt(low) : -half + Math.sqrt(Math.max(half * half - r0 * r0 + ROOF * ROOF, 0));
  const dot = (a) => way[0] * a[0] + way[1] * a[1] + way[2] * a[2], lights = [[s.sun, s.sunPower, through], [s.moon, s.moonPower, behindMoon]], g = s.g;
  const faces = lights.map(([to]) => { const c = dot(to); return [0.0596831 * (1 + c * c), (0.1193662 * ((1 - g * g) / (2 + g * g)) * (1 + c * c)) / Math.pow(Math.max(1 + g * g - 2 * g * c, 1e-4), 1.5)]; });
  let near = 0, a = 0, b = 0;
  out[0] = out[1] = out[2] = 0;
  for (let i = 1; i <= STEPS; i++) {
    const far = long * (i / STEPS) * (i / STEPS), step = far - near, t = (near + far) / 2, r = Math.sqrt(r0 * r0 + t * t + 2 * half * t), h = Math.max(r - EARTH, 0), ra = Math.exp(-h / RAY_KM), mi = Math.exp(-h / MIE_KM);
    near = far; a += ra * step; b += mi * step;
    lights.forEach(([to, power, pass], which) => {
      if (power <= 0) return;
      const c = (r0 * to[1] + t * dot(to)) / r, more = 0.05 * smooth(-0.22, 0.25, c);
      passed(r, c, s.rayleigh, s.mie, pass);
      for (let k = 0; k < 3; k++) { const seen = Math.exp(-(s.rayleigh[k] * (a - ra * step * 0.5) + s.mie[k] * 1.11 * (b - mi * step * 0.5))); out[k] += power * seen * step * (s.rayleigh[k] * ra * (faces[which][0] * pass[k] + more) + s.mie[k] * mi * (faces[which][1] * pass[k] + more)); }
    });
  }
  return out;
}

const ATMOSPHERE = `struct Sky { sun: vec4f, moon: vec4f, rayleigh: vec4f, mie: vec4f, ground: vec4f, horizon: vec4f, zenith: vec4f, tint: vec4f, discs: vec4f, moon_look: vec4f, stars: vec4f, star_look: vec4f, clouds: vec4f, cloud_look: vec4f, drift: vec4f, night: vec4f, cloud_sky: vec4f, cloud_sun: vec4f, facts: vec4f }
@group(1) @binding(0) var<uniform> sky: Sky;
@group(1) @binding(1) var clouds_old: texture_2d<f32>;
@group(1) @binding(2) var clouds_new: texture_2d<f32>;
@group(1) @binding(3) var noise_: texture_3d<f32>;
@group(1) @binding(4) var painted_: texture_2d<f32>;
fn column(X: f32, h: f32, c: f32) -> f32 { let k = sqrt(X + h); if (c >= 0.0) { return k / (k * c + 1.0) * exp(-h); } let x0 = sqrt(max(1.0 - c * c, 0.0)) * (X + h); return 2.0 * sqrt(x0) * exp(min(X - x0, 60.0)) - k / (1.0 - k * c) * exp(-h); }
fn passed(r: f32, c: f32) -> vec3f { let h = max(r - ${EARTH}.0, 0.0); let a = ${RAY_KM}.0 * column(${EARTH / RAY_KM}.0, h / ${RAY_KM}.0, c); let b = ${MIE_KM} * column(${EARTH / MIE_KM}.0, h / ${MIE_KM}, c); let o = select(15.0, 30.0, c < 0.0) / sqrt(c * c + 0.02) * exp(-max(h - 25.0, 0.0) / 8.0); return exp(-(sky.rayleigh.rgb * a + sky.mie.rgb * 1.11 * b + vec3f(${OZONE.join(", ")}) * o)); }
fn faces(c: f32) -> vec2f { let g = sky.mie.w; return vec2f(0.0596831 * (1.0 + c * c), 0.1193662 * ((1.0 - g * g) / (2.0 + g * g)) * (1.0 + c * c) / pow(max(1.0 + g * g - 2.0 * g * c, 1e-4), 1.5)); }
fn scattered(way: vec3f, height: f32) -> vec3f {
  let r0 = ${EARTH}.05 + max(height, 0.0) * 0.001; let half_ = r0 * way.y; let low = half_ * half_ - (r0 - ${EARTH}.0) * (r0 + ${EARTH}.0); var long = -half_ + sqrt(max(half_ * half_ - (r0 - ${ROOF}.0) * (r0 + ${ROOF}.0), 0.0)); if (way.y < 0.0 && low > 0.0) { long = -half_ - sqrt(low); }
  let cs = dot(way, sky.sun.xyz); let cm = dot(way, sky.moon.xyz); let fs = faces(cs); let fm = faces(cm); var near = 0.0; var a = 0.0; var b = 0.0; var sum = vec3f(0.0);
  for (var i = 1; i <= ${STEPS}; i++) {
    let s = f32(i) / ${STEPS}.0; let far = long * s * s; let step_ = far - near; let t = (near + far) * 0.5; near = far; let r = sqrt(r0 * r0 + t * t + 2.0 * half_ * t); let h = max(r - ${EARTH}.0, 0.0); let ra = exp(-h / ${RAY_KM}.0); let mi = exp(-h / ${MIE_KM}); a += ra * step_; b += mi * step_;
    let seen = exp(-(sky.rayleigh.rgb * (a - ra * step_ * 0.5) + sky.mie.rgb * 1.11 * (b - mi * step_ * 0.5))) * step_;
    if (sky.sun.w > 0.0) { let c = (r0 * sky.sun.y + t * cs) / r; let more_ = 0.05 * smoothstep(-0.22, 0.25, c); let lit = passed(r, c); sum += sky.sun.w * seen * (sky.rayleigh.rgb * ra * (fs.x * lit + more_) + sky.mie.rgb * mi * (fs.y * lit + more_)); }
    if (sky.moon.w > 0.0) { let c = (r0 * sky.moon.y + t * cm) / r; let more_ = 0.05 * smoothstep(-0.22, 0.25, c); let lit = passed(r, c); sum += sky.moon.w * seen * (sky.rayleigh.rgb * ra * (fm.x * lit + more_) + sky.mie.rgb * mi * (fm.y * lit + more_)); }
  }
  return sum;
}
fn dome(way: vec3f, height: f32) -> vec3f {
  if (sky.rayleigh.w < 0.5) { let up = select(clamp(way.y, 0.0, 1.0), abs(way.y), sky.ground.w < 0.5); return mix(sky.horizon.rgb, sky.zenith.rgb, pow(up, 0.55)); }
  var to = way; let open = sky.ground.w < 0.5; if (open && to.y < 0.02) { to = normalize(vec3f(to.x, 0.02, to.z)); }
  if (!open && to.y < 0.0) { to.y *= clamp((-to.y - 0.02) / 0.06, 0.0, 1.0); to = normalize(to); }
  var c = scattered(to, height);
  if (!open && way.y < 0.0) { let lit = sky.sun.w * passed(${EARTH}.05, max(sky.sun.y, 0.0)) * max(sky.sun.y, 0.0) + sky.moon.w * max(sky.moon.y, 0.0); c += sky.ground.rgb * lit * 0.3183 * 0.5 * smoothstep(0.0, -0.25, way.y); }
  if (open && way.y < 0.02) { c *= mix(1.0, 0.45, smoothstep(0.02, -0.9, way.y)); }
  c *= sky.tint.rgb * mix(sky.horizon.rgb, sky.zenith.rgb, smoothstep(0.0, 0.6, max(way.y, 0.0))); c = max(mix(vec3f(dot(c, vec3f(0.2126, 0.7152, 0.0722))), c, sky.zenith.w), vec3f(0.0));
  return c + vec3f(0.0011, 0.0018, 0.0042) * sky.night.x * (1.0 - 0.6 * abs(way.y));
}
fn dice(p: vec3f) -> vec4f { var q = fract(vec4f(p.xyzx) * vec4f(0.1031, 0.1030, 0.0973, 0.1099)); q += dot(q, q.wzxy + 33.33); return fract((q.xxyz + q.yzzw) * q.zywx); }
fn spun(way: vec3f) -> vec3f { let a = sky.night.y; let c = cos(a); let s = sin(a); let axis = vec3f(0.0, 0.64, -0.768); return way * c + cross(axis, way) * s + axis * dot(axis, way) * (1.0 - c); }
fn stars_at(way: vec3f, pixel: f32) -> vec3f {
  let to = spun(way); var sum = vec3f(0.0);
  for (var layer = 0; layer < 2; layer++) {
    let many = 24.0 + 18.0 * f32(layer); let cell = floor(to * many); let d = dice(cell + f32(layer) * 71.0); if (d.w > sky.stars.x * 0.36) { continue; }
    let power = 0.12 * pow(1.0 - 0.985 * d.x, -0.7); let star = normalize(cell + 0.2 + 0.6 * d.xyz); let size = pixel * (0.42 + 0.2 * sky.stars.z) * (1.0 + 0.25 * min(power, 2.0)); let reach = 2.35 * size; let off = length(star - to); if (off > reach) { continue; }
    let seat = star * many - cell; let rim = min(reach * many, 0.3); if (any(seat < vec3f(rim)) || any(seat > vec3f(1.0 - rim))) { continue; }
    let glow = exp(-off * off / (size * size)); let blink = mix(1.0, 0.62 + 0.38 * sin(camera.eye.w * (2.0 + 5.0 * d.y) + d.z * 40.0), sky.stars.w); let hot = mix(vec3f(1.0, 0.84, 0.68), vec3f(0.72, 0.84, 1.0), d.z); sum += hot * glow * blink * power;
  }
  if (sky.star_look.w > 0.0) { let n = normalize(vec3f(0.46, 0.33, -0.82)); let off = dot(to, n); let band = exp(-off * off * 16.0); if (band > 0.01) { let q = textureSampleLevel(noise_, smooth_repeat, to * 0.9, 0.0); let fine = textureSampleLevel(noise_, smooth_repeat, to * 3.1 + 0.37, 0.0); let lane = smoothstep(0.02, 0.2, abs(off + (q.g - 0.5) * 0.3)); let core = pow(max(dot(to, normalize(vec3f(0.8, 0.2, 0.53))), 0.0), 3.0); sum += mix(vec3f(0.36, 0.45, 0.72), vec3f(0.86, 0.66, 0.5), core * 0.7) * band * (0.25 + 0.75 * lane) * (0.25 + q.r * 0.9 + fine.g * 0.45) * (0.5 + core) * 0.075 * sky.star_look.w; } }
  return sum * sky.star_look.rgb * sky.stars.y;
}
fn clouds_at(way: vec3f) -> vec4f { let e = 0.5 / f32(textureDimensions(clouds_new).x); let uv = octa(way) * (1.0 - 2.0 * e) + e; return mix(textureSampleLevel(clouds_old, smooth_clamp, uv, 0.0), textureSampleLevel(clouds_new, smooth_clamp, uv, 0.0), sky.cloud_look.w); }
fn sun_disc(way: vec3f, pixel: f32) -> f32 { let r = sky.discs.x; let off = length(way - sky.sun.xyz); return 1.0 - smoothstep(r - pixel, r + pixel, off); }
fn moon_disc(way: vec3f, pixel: f32) -> f32 { let r = sky.discs.z; let off = length(way - sky.moon.xyz); return 1.0 - smoothstep(r - pixel, r + pixel, off); }
fn moon_face(way: vec3f) -> vec3f { let r = sky.discs.z; let side = normalize(cross(vec3f(0.0, 1.0, 0.001), sky.moon.xyz)); let up = cross(sky.moon.xyz, side); let at = vec2f(dot(way, side), dot(way, up)) / r; let z = sqrt(max(1.0 - dot(at, at), 0.0)); let turn = sky.discs.w * 6.2831853; let lit = smoothstep(-0.05, 0.25, dot(vec3f(at, z), vec3f(sin(turn), 0.0, -cos(turn)))); let q = textureSampleLevel(noise_, smooth_repeat, vec3f(at, z) * 0.35 + 0.2, 0.0); let spots = 0.62 + 0.38 * smoothstep(0.35, 0.62, q.r) - 0.12 * q.b; return sky.moon_look.rgb * spots * (lit + 0.012); }
fn sky_of(way: vec3f, pixel: f32, whole: bool) -> vec3f {
  var c = dome(way, camera.eye.y); let shown = smoothstep(-0.012, 0.004, way.y + select(0.0, 1.0, sky.ground.w < 0.5));
  if (whole && shown > 0.0) {
    if (sky.stars.y > 0.0 && sky.night.x > 0.0) { c += stars_at(way, pixel) * sky.night.x * shown * smoothstep(-0.02, 0.25, way.y + select(0.0, 1.0, sky.ground.w < 0.5)); }
    if (sky.moon_look.w > 0.0) { let at = moon_disc(way, pixel); if (at > 0.0) { c = mix(c, c * 0.2 + moon_face(way) * sky.moon_look.w, at * shown); } let off = max(dot(way, sky.moon.xyz), 0.0); c += sky.moon_look.rgb * sky.moon_look.w * (0.03 * pow(off, 900.0) + 0.006 * pow(off, 60.0)); }
    if (sky.discs.y > 0.0) { let at = sun_disc(way, pixel); if (at > 0.0) { c += passed(${EARTH}.05, max(way.y, 0.0)) * sky.tint.rgb * sky.discs.y * at * shown; } }
  }
  if (sky.clouds.x > 0.0) { let k = clouds_at(way); c = c * (1.0 - k.a) + k.rgb; }
  return min(c, vec3f(4000.0));
}
`;
const OCTA = /fn octa[^\n]*\nfn unocta[^\n]*\n/.exec(LIGHTS)[0];
export const SKY = COMMON + OCTA + RAYS + ATMOSPHERE + "@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let pixel = 2.0 / (max(camera.projection[1].y, 0.05) * camera.size.y); return vec4f(sky_of(view_ray(p.xy * camera.size.zw), pixel, true), 1.0); }";
export const AROUND = COMMON + OCTA + ATMOSPHERE + "@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { return vec4f(sky_of(unocta(clamp((p.xy - 0.5) / " + (ENV_SIZE - 1) + ".0, vec2f(0.0), vec2f(1.0))), 0.02, false), 1.0); }";
const CLOUD = `fn thick_at(p: vec3f, fine: bool) -> f32 {
  let low = (p.y - sky.clouds.z) / sky.clouds.w; if (low <= 0.0 || low >= 1.0) { return 0.0; } let q = vec3f(p.x + sky.drift.x, p.y, p.z + sky.drift.y);
  let wide = textureSampleLevel(noise_, smooth_repeat, vec3f(q.x, 0.0, q.z) / 14000.0 + vec3f(0.0, 0.31, 0.0), 0.0); let lump = textureSampleLevel(noise_, smooth_repeat, q / vec3f(3800.0, 12000.0, 3800.0), 0.0);
  let cover = sky.clouds.y; let field = lump.r * 0.8 + wide.r * 0.2 + (lump.g - 0.5) * 0.18; let shape = smoothstep(0.0, 0.12, low) * (1.0 - smoothstep(mix(0.35, 0.8, cover), 1.0, low)); let edge = mix(0.72, 0.18, pow(cover, 0.8)); var d = (field - edge - (1.0 - shape) * 0.28) * 3.4;
  if (sky.facts.y > 0.5) { let mark = textureSampleLevel(painted_, smooth_repeat, q.xz / 8192.0, 0.0); d = (max(mark.r, max(mark.g, mark.b)) * mark.a + (lump.r - 0.5) * 0.3 - (1.0 - cover) - (1.0 - shape) * 0.28) * 3.4; }
  if (d <= 0.0) { return 0.0; } if (fine) { let small = textureSampleLevel(noise_, smooth_repeat, q / 620.0, 0.0); let tiny = textureSampleLevel(noise_, smooth_repeat, q / 210.0, 0.0); d -= (small.b * 0.6 + tiny.b * 0.3) * mix(0.1, 0.04, clamp(d, 0.0, 1.0)); } return clamp(d, 0.0, 1.0);
}
`;
export const CLOUDS = COMMON + OCTA + ATMOSPHERE + CLOUD + `fn lobe(c: f32, g: f32) -> f32 { return (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * c, 1.5); }
fn reach_at(up: f32, y: f32) -> vec2f { let R = 6360000.0; if (up == 0.0) { return vec2f(0.0, 1.0); } if (up > 0.0) { return vec2f(2.0 * up / (y + sqrt(y * y + 2.0 * up / R)), 1.0); } let k = y * y + 2.0 * up / R; if (y >= 0.0 || k <= 0.0) { return vec2f(0.0, 0.0); } return vec2f(-2.0 * up / (-y + sqrt(k)), 1.0); }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = pass_.a.x; let way = unocta(clamp((p.xy - 0.5) / (size - 1.0), vec2f(0.0), vec2f(1.0))); let eye = camera.eye.xyz; let base = sky.clouds.z; let top = base + sky.clouds.w; let R = 6360000.0; var from_ = vec2f(0.0); var to_ = vec2f(0.0);
  if (eye.y < base) { if (way.y < 0.0) { return vec4f(0.0); } from_ = reach_at(base - eye.y, way.y); to_ = reach_at(top - eye.y, way.y); } else if (eye.y > top) { from_ = reach_at(top - eye.y, way.y); to_ = reach_at(base - eye.y, way.y); if (from_.y == 0.0) { return vec4f(0.0); } if (to_.y == 0.0) { to_ = vec2f(from_.x + 30000.0, 1.0); } } else { from_ = vec2f(0.0, 1.0); to_ = reach_at(select(base, top, way.y >= 0.0) - eye.y, way.y); if (to_.y == 0.0) { to_ = vec2f(30000.0, 1.0); } }
  if (from_.x > 70000.0) { return vec4f(0.0); } let far = min(to_.x, from_.x + 14000.0); let steps = i32(sky.drift.w); let step_ = (far - from_.x) / f32(steps); let seat = vec2i(p.xy) % 3; let jitter = (f32((seat.x * 4 + seat.y * 12) % 9) + 0.5) / 9.0;
  let light = select(sky.moon.xyz, sky.sun.xyz, sky.facts.x > 0.5); let c = dot(way, light); let face = 0.62 * lobe(c, 0.62) * 0.5 + 0.5 * lobe(c, -0.22) * 0.8 + 0.12; var clear = 1.0; var sum = vec3f(0.0); var away = 0.0; var weight = 0.0; let inner = sky.clouds.w / 5.0;
  for (var i = 0; i < steps; i++) {
    let t = from_.x + (f32(i) + jitter) * step_; let q = eye + way * t + vec3f(0.0, t * t * (1.0 - way.y * way.y) / (2.0 * R), 0.0); let d = thick_at(q, true); if (d <= 0.0) { continue; }
    var deep_ = 0.0; for (var k = 0; k < 4; k++) { let s = inner * (0.3 + f32(k) * (0.5 + 0.35 * f32(k))); deep_ += thick_at(q + light * s, false) * inner * (0.5 + 0.35 * f32(k)); }
    let dark = deep_ * 0.004; let beam = max(exp(-dark), 0.42 * exp(-dark * 0.24)) * (1.0 - 0.55 * exp(-d * 6.0)); let up = clamp((q.y - base) / sky.clouds.w, 0.0, 1.0); let lit = sky.cloud_sun.rgb * beam * face + sky.cloud_sky.rgb * (0.45 + 0.75 * up); let gone = exp(-d * step_ * 0.0125); sum += clear * (1.0 - gone) * lit; away += clear * (1.0 - gone) * t; weight += clear * (1.0 - gone); clear *= gone; if (clear < 0.01) { clear = 0.0; break; }
  }
  if (weight <= 0.0) { return vec4f(0.0); } let faint = exp(-pow(away / weight / 15000.0, 2.5)) * sky.clouds.x; let cover = 1.0 - clear; return vec4f(sum * sky.cloud_look.rgb * faint, cover * faint);
}`;
export const EVEN = COMMON + ATMOSPHERE.split("\nfn ")[0] + `\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let at = vec2i(p.xy); let last = vec2i(textureDimensions(clouds_old)) - 1; var sum = vec4f(0.0); for (var i = 0; i < 9; i++) { sum += textureLoad(clouds_old, clamp(at + vec2i(i % 3, i / 3) - 1, vec2i(0), last), 0); } return sum / 9.0; }`;
export const SHADOW = COMMON + OCTA + ATMOSPHERE + CLOUD + `@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let at = pass_.a.xy + (p.xy / ${ENV_SIZE}.0 - 0.5) * pass_.a.z; var sum = 0.0; for (var i = 0; i < 6; i++) { sum += thick_at(vec3f(at.x, sky.clouds.z + sky.clouds.w * (f32(i) + 0.5) / 6.0, at.y), false); } return vec4f((1.0 - exp(-sum * sky.clouds.w * 0.0012)) * sky.clouds.x, 0.0, 0.0, 1.0); }`;
export const NOISE = COMMON + `fn dice(p: vec3f) -> vec3f { var q = fract(p * vec3f(0.1031, 0.1030, 0.0973)); q += dot(q, q.yxz + 33.33); return fract((q.xxy + q.yxx) * q.zyx); }
fn turned(p: vec3f, n: f32) -> vec3f { return ((p % vec3f(n)) + vec3f(n)) % vec3f(n); }
fn slope(cell: vec3f, f: vec3f, n: f32, seed: f32) -> f32 { return dot(dice(turned(cell, n) + seed) * 2.0 - 1.0, f); }
fn rolling(p: vec3f, n: f32, seed: f32) -> f32 { let c = floor(p); let f = p - c; let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0); var v: array<f32, 8>; for (var i = 0; i < 8; i++) { let o = vec3f(f32(i & 1), f32((i >> 1) & 1), f32(i >> 2)); v[i] = slope(c + o, f - o, n, seed); } return mix(mix(mix(v[0], v[1], u.x), mix(v[2], v[3], u.x), u.y), mix(mix(v[4], v[5], u.x), mix(v[6], v[7], u.x), u.y), u.z); }
fn bubbles(p: vec3f, n: f32, seed: f32) -> f32 { let c = floor(p); let f = p - c; var best = 1.0; for (var i = 0; i < 27; i++) { let o = vec3f(f32(i % 3), f32((i / 3) % 3), f32(i / 9)) - 1.0; let d = o + dice(turned(c + o, n) + seed) - f; best = min(best, dot(d, d)); } return 1.0 - sqrt(best); }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let q = vec3f(p.xy / 64.0, pass_.a.x); var soft = 0.0; var part = 0.5; for (var i = 0; i < 4; i++) { let n = 4.0 * exp2(f32(i)); soft += rolling(q * n, n, f32(i) * 19.0) * part; part *= 0.5; } let big = bubbles(q * 4.0, 4.0, 7.0) * 0.6 + bubbles(q * 8.0, 8.0, 31.0) * 0.28 + bubbles(q * 16.0, 16.0, 53.0) * 0.12; let small = bubbles(q * 8.0, 8.0, 91.0) * 0.6 + bubbles(q * 16.0, 16.0, 13.0) * 0.4; let s = clamp(soft * 1.1 + 0.5, 0.0, 1.0); return vec4f(clamp(mix(s, big, 0.42) * 1.25 - 0.1, 0.0, 1.0), s, small, 1.0); }`;
const BINDS = "bind 1 0 2 uniform\nbind 1 1 2 texture f32 2d\nbind 1 2 2 texture f32 2d\nbind 1 3 2 texture f32 3d\nbind 1 4 2 texture f32 2d\ntarget ", WIDE = MAIN_FORMAT + " 15";
export const STATES = { sky: BINDS + WIDE + "\ndepth " + DEEP_FORMAT + " 0 equal 0 0 0", plain: BINDS + WIDE, noise: "target rgba8unorm 15" };

const HIGH_SUN_SHARE = 0.82, MOONLIT_SURROUND = 0.8, LOW_SUN_SURROUND = 1.2, HIGH_SUN_SURROUND = 0.45;
const WORDS = 19 * 4, L = { sun: WORDS, to: WORDS + 3, shadow: WORDS + 6, soft: WORDS + 7, sky: WORDS + 8, ground: WORDS + 11, ambient: WORDS + 14, surround: WORDS + 17, fog: WORDS + 18, near: WORDS + 21, far: WORDS + 22, density: WORDS + 23, kind: WORDS + 24, base: WORDS + 25, falloff: WORDS + 26, follows: WORDS + 27, wind: WORDS + 28, blow: WORDS + 30, wet: WORDS + 31, rain: WORDS + 32, share: WORDS + 33, hour: WORDS + 34, night: WORDS + 35, body: WORDS + 36, horizon: WORDS + 37, zenith: WORDS + 40, shade: WORDS + 43, star: WORDS + 44, all: WORDS + 45 };
const SNAPS = new Set([L.kind, L.follows, L.body, 4 * 2 + 3, 4 * 4 + 3, 4 * 18, 4 * 14 + 3]);
const colourOf = (given, fallback) => { const [r, g, b] = readColour(given ?? fallback); return [r, g, b]; };
const layered = (under, over) => { if (!over) return under ?? {}; const out = { ...under }; for (const key in over) { const value = over[key]; if (key === "cycle") continue; if (value === null) delete out[key]; else out[key] = value && typeof value === "object" && !Array.isArray(value) && out[key] && typeof out[key] === "object" && !("kind" in value && value.kind !== out[key].kind) ? { ...out[key], ...value } : value; } if ("timeOfDay" in over) delete out.cycle; return out; };
const PHYSICAL = new Set(["realistic", "rayleigh", "hosek", "physical", "space"]), PICTURE = new Set(["picture", "equirect", "texture", "image"]);
const bright = (c) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];

export function solve(at, { hour, height = 0, hasTerrain = true, hasLamps = false, quality = "high" }, out = new Float32Array(L.all)) {
  const put = (k, values) => { for (let i = 0; i < values.length; i++) out[k + i] = values[i]; }, vec = (n, a, b, c, d) => { out[4 * n] = a; out[4 * n + 1] = b; out[4 * n + 2] = c; out[4 * n + 3] = d; };
  const sky = at.sky ?? { kind: "realistic", model: "rayleigh" }, isPhysical = PHYSICAL.has(sky.kind) || PICTURE.has(sky.kind), isSpace = sky.kind === "space", light = at.sun?.light ?? {}, isDark = isSpace && hour === null;
  if (!isPhysical && sky.kind !== "color" && sky.kind !== "gradient") throw new Error("no sky of the kind '" + sky.kind + "'");
  const isBare = !at.sun && !at.ambient && !at.hemisphere && hour === null && !hasLamps, isLit = isPhysical || hour !== null || Boolean(at.sun), when = hour ?? (isDark ? 0 : 12);
  const way = sunWay(at, when), up = Math.asin(clamp(way[1], -1, 1)) / RAD, moonWay = way.map((v) => -v), moonOn = at.moon?.enabled !== false, moonLight = at.moon?.intensity ?? 1, phase = at.moon?.phase ?? 0.5, whole = (1 - Math.cos(phase * 2 * Math.PI)) / 2;
  const isHosek = sky.model === "hosek" || sky.kind === "hosek", rayleighBy = sky.rayleighCoefficient ?? 1, dust = ((sky.mieCoefficient ?? 0.003) / 0.003) * ((sky.turbidity ?? 2) / 2), paintR = colourOf(sky.rayleighColor ?? sky.skyColor, [1, 1, 1]), paintM = colourOf(sky.mieColor, [1, 1, 1]);
  const s = { sun: way, moon: moonWay, sunPower: isPhysical && !isDark ? SUN_POWER * mix(0.78, 1, smooth(10, 45, up)) : 0, moonPower: isPhysical && moonOn ? MOON_POWER * moonLight * whole * moonShare(up) : 0, rayleigh: BASE_R.map((v, k) => v * rayleighBy * paintR[k]), mie: paintM.map((v) => BASE_M * dust * v), g: clamp(sky.mieDirectionalG ?? 0.8, 0, 0.98) };
  const sunPaint = colourOf(light.color, isHosek ? "#fff3e2" : "#ffffff"), tint = isHosek ? sunPaint.map((v) => v / Math.max(...sunPaint, 1e-3)) : [1, 1, 1], night = smooth(4, 13, -up), isOpen = at.ground === false || (at.ground === undefined && !hasTerrain) || isSpace;
  const earth = colourOf(sky.groundAlbedo ?? (isHosek ? at.hemisphere?.groundColor : undefined), [0.12, 0.11, 0.1]), dim = sky.groundAlbedo || !isHosek ? 1 : 0.4;
  vec(0, ...way, s.sunPower); vec(1, ...moonWay, s.moonPower); vec(2, ...s.rayleigh, isPhysical ? 1 : 0); vec(3, ...s.mie, s.g); vec(4, ...earth.map((v) => v * dim), isOpen ? 0 : 1);
  const horizon = isPhysical ? colourOf(sky.horizonTint, [1, 1, 1]) : colourOf(sky.kind === "color" ? sky.color : sky.horizon, "#bcd4e6"), zenith = isPhysical ? colourOf(sky.zenithTint, [1, 1, 1]) : sky.kind === "color" ? horizon : colourOf(sky.zenith, "#4a86c8");
  vec(5, ...horizon, 0); vec(6, ...zenith, sky.saturation ?? 1); vec(7, ...tint, 0);
  const isDay = up > -6.1, body = up > 0 || (isDay && !moonOn) ? "sun" : "moon", moonPaint = colourOf(at.moon?.color, [0.8, 0.87, 1]);
  vec(8, (sky.sunDiskSize ?? 2) * 0.00465, isPhysical && !isDark ? 90 * (sky.sunDiskIntensity ?? 1) * smooth(-2, 1, up) : 0, (at.moon?.size ?? 3.5) * 0.0045, phase); vec(9, ...moonPaint, isPhysical && moonOn ? (0.35 + 0.35 * moonLight) * smooth(3, 8, -up) : 0);
  const { stars } = at, hasStars = isPhysical && (stars ? stars.enabled !== false : isSpace), starPaint = colourOf(stars?.color, [1, 1, 1]);
  vec(10, stars?.density ?? 0.5, hasStars ? stars?.brightness ?? 1 : 0, stars?.size ?? 1, stars?.twinkle === false ? 0 : 1); vec(11, ...starPaint, stars?.milkyWay ?? 0);
  const { clouds } = at, hasClouds = Boolean(clouds) && clouds.enabled !== false && (clouds.density ?? 0.5) > 0 && (clouds.opacity ?? 0.5) > 0, given = clouds?.thickness ?? 0, thick = given < 100 ? 700 : Math.min(1500, given), cover = clamp(clouds?.density ?? 0.5, 0, 1), opacity = clamp((clouds?.opacity ?? 0.5) * 1.85, 0, 1);
  const wind = at.wind ?? {}, d = wind.direction ?? 0, blows = typeof d === "number" ? [-Math.sin(d * RAD), -Math.cos(d * RAD)] : Array.isArray(d) ? [d[0], d.length > 2 ? d[2] : d[1]] : [d.x ?? 0, d.z ?? 0], long = Math.hypot(...blows) || 1, speed = wind.speed ?? 1.5;
  vec(12, hasClouds ? opacity : 0, cover, clouds?.altitude ?? 900, thick); out.set(colourOf(clouds?.color, [1, 1, 1]), 4 * 13); out[4 * 14 + 3] = quality === "low" ? 10 : quality === "medium" ? 18 : 28;
  out[4 * 15] = isPhysical ? night : 0; out[4 * 15 + 1] = (when / 24) * 2 * Math.PI;

  const seen = [0, 0, 0], sum = [0, 0, 0], edge = [0, 0, 0], over = [0, 0, 0], dome = (to) => { if (!isPhysical) { const t = clamp(to[1], 0, 1) ** 0.55; for (let k = 0; k < 3; k++) seen[k] = mix(horizon[k], zenith[k], t); return seen; } scattered(to, height, s, seen); const t = smooth(0, 0.6, to[1]); for (let k = 0; k < 3; k++) seen[k] *= tint[k] * mix(horizon[k], zenith[k], t); const l = bright(seen), sat = sky.saturation ?? 1; for (let k = 0; k < 3; k++) seen[k] = Math.max(0, mix(l, seen[k], sat)) + [0.0011, 0.0018, 0.0042][k] * out[4 * 15]; return seen; };
  for (let i = 0; i < 6; i++) { const a = (i * Math.PI) / 3 + 0.3, low = dome([Math.cos(a), 0.035, Math.sin(a)]); for (let k = 0; k < 3; k++) edge[k] += low[k] / 6; const high = dome([Math.cos(a) * 0.8, 0.6, Math.sin(a) * 0.8]); for (let k = 0; k < 3; k++) over[k] += high[k] / 6; }
  for (let k = 0; k < 3; k++) sum[k] = edge[k] * 0.35 + over[k] * 0.65;
  const clear = passed(EARTH + 0.05, Math.max(way[1], 0.01), s.rayleigh, s.mie, [0, 0, 0]), most = Math.max(...clear, 1e-4), low = 1 - smooth(8, 40, up), warm = clear.map((v) => mix(1, Math.pow(v / most, 0.8), 0.35 + 0.65 * low)), share = sunShare(up), isShown = at.sun !== null && isLit && !isDark, power = isShown ? (light.intensity ?? 1) * share : 0;
  const cool = [0.56, 0.71, 1].map((v, k) => v * moonPaint[k]), moonPower = isLit && moonOn && !isBare ? 0.05 * moonLight * whole * moonShare(up) : 0, isMoon = power <= 0 && moonPower > 0, cloudShade = hasClouds && isPhysical ? clouds.shadow ?? 1 : 0;
  put(L.sun, isMoon ? cool.map((v) => v * moonPower * MOONLIT * Math.PI) : sunPaint.map((v, k) => v * (isPhysical ? warm[k] * mix(1, HIGH_SUN_SHARE, smooth(12, 45, up)) : 1) * power * Math.PI)); put(L.to, isMoon ? moonWay : way);
  const { shadow } = light, isShaded = shadow === undefined || shadow === true || (shadow !== false && shadow?.enabled !== false);
  out[L.shadow] = isShaded ? 1 : 0; out[L.soft] = 1 + 3 * (typeof shadow === "object" ? shadow?.softness ?? 0.3 : 0.3);
  const ambient = at.ambient?.light, a = ambient ? colourOf(ambient.color, [1, 1, 1]).map((v) => v * (ambient.intensity ?? 1)) : [0, 0, 0], hemi = at.hemisphere, power2 = hemi ? hemi.intensity ?? 1 : 0, skyward = hemi ? colourOf(hemi.skyColor, over).map((v) => v * power2) : [0, 0, 0], downward = hemi ? colourOf(hemi.groundColor, earth).map((v) => v * power2) : [0, 0, 0], hasOwn = Boolean(ambient || hemi);
  if (isBare && !isPhysical) { put(L.sun, [2.2, 2.2, 2.2]); put(L.to, [0.41, 0.8, 0.44]); out[L.shadow] = 0; a.fill(0.45); }
  put(L.sky, skyward); put(L.ground, downward); put(L.ambient, a);
  out[L.surround] = at.environmentIntensity ?? (hasOwn ? 0 : isBare && !isPhysical ? 0 : isPhysical ? mix(mix(MOONLIT_SURROUND, LOW_SUN_SURROUND, smooth(-6, 5, up)), HIGH_SUN_SURROUND, smooth(12, 45, up)) : 0.55 * mix(0.12, 1, smooth(-4, 12, up)));
  if (hasClouds) { const grey = bright(sum) * (1 - 0.25 * cover); for (let k = 0; k < 3; k++) edge[k] = mix(edge[k], mix(edge[k], grey * out[4 * 13 + k], 0.6), smooth(0.3, 0.9, cover)); }
  const { fog } = at, isSet = fog?.color !== undefined && fog?.color !== null, day = isPhysical || hour !== null ? mix(0.1, 1, Math.max(smooth(-7, 9, up), 0.25 * moonPower / 0.15)) : 1, haze = isSet ? colourOf(fog.color).map((v) => v * day) : edge;
  put(L.fog, haze); out[L.near] = fog?.near ?? 0; out[L.far] = Math.max((fog?.near ?? 0) + 0.01, fog?.far ?? 1000); out[L.density] = fog?.density ?? 0; out[L.kind] = !fog ? 0 : fog.kind === "linear" ? 1 : 2; out[L.base] = fog?.height?.base ?? 0; out[L.falloff] = fog?.height ? Math.max(0.01, fog.height.falloff ?? 10) : 0; out[L.follows] = fog && !isSet ? 1 : 0; out[L.share] = 1;
  put(L.wind, blows.map((v) => v / long)); out[L.blow] = speed; out[L.wet] = clamp(at.wet ?? 0, 0, 1); out[L.rain] = clamp(at.rain ?? 0, 0, 1);
  out[L.hour] = when; out[L.night] = night; out[L.body] = isMoon ? 2 : power > 0 ? 1 : 0; put(L.horizon, edge); put(L.zenith, over); out[L.shade] = cloudShade; out[L.star] = hasStars ? 1 : 0;
  const lit = isMoon ? cool.map((v) => v * moonPower) : passed(EARTH + 1.5, Math.max(way[1], -0.02), s.rayleigh, s.mie, [0, 0, 0]).map((v, k) => v * sunPaint[k] * smooth(-3, 4, up) * (light.intensity ?? 1));
  vec(16, ...sum.map((v) => v * 1.1), 0); vec(17, ...lit, 0); out[4 * 18] = isMoon ? 0 : 1;
  if (body === "moon" && !moonOn) out[L.body] = 0;
  return out;
}

const SPAN = 6144, SLICES = 16;
class Air {
  constructor(place) { this.place = place; this.goal = new Float32Array(L.all); this.now = new Float32Array(L.all); this.sent = new Float32Array(WORDS); this.isStale = true; this.isNew = true; this.hour = null; this.buffer = null; this.groups = new Map(); this.at = {}; }
  read() {
    const row = desk.world.placeRow?.(this.place), own = desk.world.localPlayer?.();
    this.at = layered(row?.data.atmosphere, own && own.place === this.place ? own.data.atmosphere : null);
    this.isStale = false; this.turns = isTurning(this.at); this.hour = null;
  }
  step(dt) {
    if (this.isStale) { this.read(); this.want = true; }
    const { world } = desk, hour = hourOf(this.at, world.now?.() ?? performance.now(), world.timeOf?.(this.place) ?? desk.time, world.tick ?? 0, world.tickSeconds);
    if (this.want || this.quality !== desk.quality || (this.turns && Math.abs(hour - (this.hour ?? 99)) > 0.004)) {
      const terrain = world.placeRow?.(this.place)?.data.terrain;
      this.want = false; this.hour = hour; this.quality = desk.quality;
      try { solve(this.at, { hour, height: Math.max(0, main.eye[1]), hasTerrain: Boolean(terrain && terrain.kind !== "off"), hasLamps: this.hasLamps?.() ?? false, quality: desk.quality }, this.goal); } catch (error) { tell(error, "places/" + this.place + "/config.yaml atmosphere"); }
      this.moves = true;
    }
    if (this.isNew) { this.now.set(this.goal); this.isNew = false; this.moves = false; return true; }
    if (!this.moves) return false;
    const by = 1 - Math.exp(-dt * 14), { now, goal } = this;
    let moves = false;
    for (let k = 0; k < now.length; k++) { if (now[k] === goal[k]) continue; if (SNAPS.has(k) || Math.abs(goal[k] - now[k]) < 1e-4 * (1 + Math.abs(goal[k]))) now[k] = goal[k]; else { now[k] += (goal[k] - now[k]) * by; moves = true; } }
    this.moves = moves;
    return true;
  }
  wear() {
    const { now } = this, three = (out, k) => { out[0] = now[k]; out[1] = now[k + 1]; out[2] = now[k + 2]; };
    three(sun.colour, L.sun); three(sun.to, L.to); sun.shadow = now[L.shadow]; sun.soft = now[L.soft];
    three(air.sky, L.sky); three(air.ground, L.ground); three(air.ambient, L.ambient); air.surround = now[L.surround]; three(air.fog, L.fog); air.near = now[L.near]; air.far = now[L.far]; air.density = now[L.density]; air.kind = now[L.kind]; air.share = now[L.share];
    WIND[0] = now[L.wind]; WIND[1] = now[L.wind + 1]; WIND[2] = Math.min(0.5, now[L.blow] * 0.035); WIND[3] = drift.metres % 100000; weather.wet = now[L.wet]; weather.rain = now[L.rain];
    more[0] = now[4]; more[1] = now[5]; more[2] = now[6]; more[3] = now[7]; more[4] = WIND[0] * WIND[3]; more[5] = WIND[1] * WIND[3]; more[6] = now[L.blow]; more[7] = drift.metres; more[8] = weather.wet; more[9] = weather.rain; more[10] = now[49] * Math.min(1, now[48] * 4); more[11] = this.place === desk.place && maps.isShaded ? now[L.shade] * 0.94 : 0;
    more[12] = now[50]; more[13] = now[51]; more[14] = maps.middle[0]; more[15] = maps.middle[1]; more[16] = now[L.base]; more[17] = now[L.falloff]; more[18] = now[L.follows]; more[19] = now[L.hour]; more[20] = now[L.night]; more[21] = now[L.body]; more[22] = now[L.star]; more[23] = SPAN;
    for (let k = 0; k < 3; k++) { more[32 + k] = now[L.horizon + k]; more[36 + k] = now[L.zenith + k]; paint.clear[k] = now[L.horizon + k]; }
  }
  send(isMain) {
    const words = this.now;
    words[73] = isMain && painting.gpu ? 1 : 0; words[52 + 3] = isMain ? maps.blend : 0; words[56] = maps.moved[0]; words[57] = maps.moved[1];
    const cloudsOn = words[48];
    if (!isMain) words[48] = 0;
    this.buffer ??= new Buffer(WORDS * 4);
    let isNews = false;
    for (let k = 0; k < WORDS; k++) if (this.sent[k] !== words[k]) { this.sent[k] = words[k]; isNews = true; }
    if (isNews) this.buffer.write(0, this.sent);
    words[48] = cloudsOn;
  }
  group(program, name) {
    const old = maps.old ?? shared.blank, fresh = maps.fresh ?? shared.blank, noise = maps.noise, painted = painting.gpu ?? shared.blank, key = name + " " + old.id + " " + fresh.id + " " + painted.id, gen = this.buffer.gen + old.gen + fresh.gen + noise.gen + painted.gen, had = this.groups.get(key);
    if (had?.gen === gen && had.program === program) return had.id;
    const id = makeGroup(program, [bufferRow(0, this.buffer), viewRow(1, old), viewRow(2, fresh), viewRow(3, noise, "3d"), viewRow(4, painted)], had?.id);
    this.groups.set(key, { id, gen, program });
    return id;
  }
}
const airs = new Map(), drift = { metres: 0, x: 0, z: 0 };
const maps = { old: null, fresh: null, next: null, rough: null, noise: null, noised: 0, slice: 0, blend: 1, size: 0, full: true, isShaded: false, middle: [0, 0], moved: [0, 0], sweeps: 0, seen: "" };
const painting = { name: "", gpu: null, offs: [] };
function stepPainting(its) {
  const { clouds } = its.at, name = clouds && clouds.enabled !== false ? clouds.texture ?? "" : "";
  if (name === painting.name) return;
  for (const off of painting.offs) off();
  painting.name = name; painting.gpu = null; painting.offs = []; maps.full = true;
  if (!name) return;
  const picture = pictureOf(name, { flip: false, where: "atmosphere.clouds.texture" });
  painting.offs.push(picture.onReady(({ texture: gpu }) => { painting.gpu = gpu; maps.full = true; maps.seen = ""; }), () => picture.drop());
}
const airOf = (place) => { let its = airs.get(place); if (!its) airs.set(place, (its = new Air(place))); return its; };
const programs = {}, programOf = (name, state, words) => (programs[name] ??= screenProgram(state, words, "the sky's " + name));
const ROUND_WAIT = 0.25;
const roundSeen = { at: -9, sign: new Float32Array(16), place: null };
let worn = null, script = null;

export function wearSky(place) { const its = airOf(place); its.step(0); chooseScript(its); script?.step(its.now); its.wear(); its.send(place === desk.place); worn = its; }
export function skyItem(items) {
  const its = script?.fits() ? script.item() : null;
  if (its) { items.push(its); return; }
  if (!worn || !maps.noise) return;
  const program = programOf("dome", STATES.sky, SKY);
  if (program.ready && !(script && script.isWanted)) items.push(plain(program, worn.group(program, "dome")));
}
const signNow = (its) => { const { now } = its, sign = roundSeen.now ??= new Float32Array(16); for (let k = 0; k < 3; k++) { sign[k] = now[k] * 4; sign[3 + k] = Math.sqrt(now[L.horizon + k]) * 2; sign[6 + k] = Math.sqrt(now[L.zenith + k]) * 2; } sign[9] = now[48] * 3; sign[10] = now[49] * 3; sign[11] = Math.floor(maps.sweeps / 8); sign[12] = now[4 * 7] + now[4 * 7 + 2]; sign[13] = now[16] + now[17]; sign[14] = now[4 * 13] + now[4 * 13 + 1]; sign[15] = script?.version ?? 0; return sign; };

function stepClouds(its, dt) {
  const { now } = its, isOn = now[48] > 0 || script?.usesClouds, speed = now[L.blow] + (its.at.clouds?.speed ?? 0);
  drift.metres += now[L.blow] * dt; drift.x -= now[L.wind] * speed * dt * 2; drift.z -= now[L.wind + 1] * speed * dt * 2;
  if (!isOn) { maps.full = true; maps.isShaded = false; return; }
  const size = desk.quality === "low" ? 512 : desk.quality === "medium" ? 1024 : 1408;
  if (maps.size !== size) { maps.size = size; for (const name of ["old", "fresh", "next", "rough"]) if (maps[name]) maps[name].make({ wide: size, high: size }); else maps[name] = new Texture({ wide: size, high: size, format: MAIN_FORMAT }); maps.full = true; }
}
function drawClouds(its) {
  if (!maps.size || !(its.now[48] > 0 || script?.usesClouds) || maps.noised < 64) return;
  const program = programOf("clouds", STATES.plain, CLOUDS), even = programOf("clouds made even", STATES.plain, EVEN), shade = programOf("cloud shadow", STATES.plain, SHADOW);
  if (!program.ready || !even.ready || !shade.ready) return;
  const sign = Math.round(drift.x) + " " + Math.round(drift.z) + " " + Array.from(its.now.subarray(48, 55), (v) => v.toFixed(2)) + Array.from(its.now.subarray(64, 71), (v) => v.toFixed(2)) + Math.round(main.eye[1] / 20);
  if (maps.slice === 0) { if (!maps.full && maps.seen === sign && maps.blend >= 1) return; maps.seen = sign; maps.moved[0] = drift.x; maps.moved[1] = drift.z; its.send(true); }
  const wide = maps.size, high = wide / SLICES, from = maps.full ? 0 : maps.slice, to = maps.full ? SLICES + 1 : maps.slice + 1, laid = Math.min(to, SLICES), first = Math.max(0, from - 1);
  const strip = (into, made, group, start, end) => { if (end > start) drawPass({ camera: main.slot, own: slotOf([wide]), viewport: [0, 0, wide, wide], scissor: [0, start * high, wide, (end - start) * high], colours: [{ id: into.id, load: true }], items: [plain(made, group)] }); };
  strip(maps.rough, program, spareGroup(its, program), from, laid);
  strip(maps.next, even, spareGroup(its, even, maps.rough), first, to - 1);
  maps.slice = to; maps.blend = maps.full ? 1 : to / (SLICES + 1);
  if (to <= SLICES) return;
  const { old, fresh, next } = maps;
  maps.old = fresh; maps.fresh = next; maps.next = old; maps.slice = 0; maps.sweeps++;
  if (maps.full) { maps.full = false; maps.blend = 1; } else maps.blend = 0;
  if (!(its.now[L.shade] > 0)) { maps.isShaded = false; return; }
  const step = SPAN / 32; maps.middle[0] = Math.round(main.eye[0] / step) * step; maps.middle[1] = Math.round(main.eye[2] / step) * step;
  drawPass({ camera: main.slot, own: slotOf([maps.middle[0], maps.middle[1], SPAN]), colours: [{ id: shared.surround.id, layer: 1, mip: 0 }], items: [plain(shade, spareGroup(its, shade))] });
  maps.isShaded = true;
}
function spareGroup(its, program, read = shared.blank) { const painted = painting.gpu ?? shared.blank, key = "spare" + program.id + " " + painted.id, had = its.groups.get(key), gen = its.buffer.gen + maps.noise.gen + painted.gen + read.gen; if (had?.gen === gen) return had.id; const id = makeGroup(program, [bufferRow(0, its.buffer), viewRow(1, read), viewRow(2, shared.blank), viewRow(3, maps.noise, "3d"), viewRow(4, painted)], had?.id); its.groups.set(key, { id, gen, program }); return id; }
function drawNoise() {
  const program = programOf("noise", STATES.noise, NOISE);
  if (!program.ready) return;
  maps.noiseGroup ??= makeGroup(program, []);
  for (let k = 0; k < 16 && maps.noised < 64; k++, maps.noised++) drawPass({ own: slotOf([(maps.noised + 0.5) / 64]), colours: [{ id: maps.noise.id, layer: maps.noised }], items: [plain(program, maps.noiseGroup)] });
}

const eyeRay = wgslFn("fn eye_ray(at: vec2<f32>) -> vec3<f32> { return view_ray(at * camera.size.zw); }"), eyeAngle = wgslFn("fn eye_angle() -> f32 { return 2.0 / (max(camera.projection[1].y, 0.05) * camera.size.y); }"), roundRay = wgslFn("fn round_ray(at: vec2<f32>) -> vec3<f32> { return unocta(clamp((at - 0.5) / " + (ENV_SIZE - 1) + ".0, vec2f(0.0), vec2f(1.0))); }"), octaOf = wgslFn("fn octa_of(way: vec3<f32>, size: f32) -> vec2<f32> { return octa(way) * (1.0 - 1.0 / size) + 0.5 / size; }"), discOf = wgslFn("fn disc_of(way: vec3<f32>, to: vec3<f32>, wide: f32, pixel: f32) -> f32 { return 1.0 - smoothstep(wide - pixel, wide + pixel, length(way - to)); }");
const heldPicture = () => { const its = new THREE.Texture(); its.colorSpace = THREE.NoColorSpace; its.wrapS = its.wrapT = THREE.ClampToEdgeWrapping; its.minFilter = its.magFilter = THREE.LinearFilter; its.userData = { gpu: null }; return its; };
const TERM = "a_: mat4x4<f32>, b_: mat4x4<f32>, c_: mat4x4<f32>, d_: mat4x4<f32>, e_: mat4x4<f32>";
const NAMES = ["column", "passed", "faces", "scattered", "dome", "dice", "spun", "stars_at", "sun_disc", "moon_disc", "moon_face"];
export const SKY_TERMS = NAMES.reduce((words, name) => words.replace(new RegExp("\\b" + name + "\\(", "g"), "sky_" + name + "("), ATMOSPHERE.replace(/@group[^\n]*\n/g, "").replace(/fn clouds_at[^\n]*\n/, "").split("fn sky_of(")[0].replace(/\bsky\./g, "sky_now.").replace("fn stars_at(way: vec3f, pixel: f32)", "fn stars_at(way: vec3f, pixel: f32, noise_: texture_3d<f32>)").replace("fn moon_face(way: vec3f)", "fn moon_face(way: vec3f, noise_: texture_3d<f32>)")) + "var<private> sky_now: Sky;\nfn sky_wear(" + TERM.replaceAll("<f32>", "f").replaceAll("mat4x4f", "mat4x4f") + ") { sky_now = Sky(" + Array.from({ length: 19 }, (_, k) => "abcde"[k >> 2] + "_[" + (k & 3) + "]").join(", ") + "); }\n";
const skyTerms = TSL.code(SKY_TERMS, [], "wgsl"), WEAR = "sky_wear(a_, b_, c_, d_, e_); ", termFn = (words) => wgslFn(words.replace("TERM", TERM).replace("{", "{ " + WEAR), [skyTerms]);
const dayOf = termFn("fn sky_day(way: vec3<f32>, TERM) -> vec3<f32> { sky_now.night.x = 0.0; return sky_dome(way, camera.eye.y); }");
const nightOf = termFn("fn sky_dark(way: vec3<f32>, pixel: f32, noise_: texture_3d<f32>, TERM) -> vec3<f32> { let share = sky_now.night.x; let shown = smoothstep(-0.012, 0.004, way.y + select(0.0, 1.0, sky_now.ground.w < 0.5)); var c = vec3f(0.0011, 0.0018, 0.0042) * share * (1.0 - 0.6 * abs(way.y)); if (sky_now.stars.y > 0.0 && share > 0.0) { c += sky_stars_at(way, pixel, noise_) * share * shown; } if (sky_now.moon_look.w > 0.0) { let at = sky_moon_disc(way, pixel); if (at > 0.0) { c = mix(c, sky_moon_face(way, noise_) * sky_now.moon_look.w, at * shown); } let off = max(dot(way, sky_now.moon.xyz), 0.0); c += sky_now.moon_look.rgb * sky_now.moon_look.w * (0.03 * pow(off, 900.0) + 0.006 * pow(off, 60.0)); } return c; }");
const sunShine = termFn("fn sky_sun_light(TERM) -> vec3<f32> { return sky_passed(" + EARTH + ".05, max(sky_now.sun.y, 0.0)) * sky_now.tint.rgb * sky_now.discs.y; }"), moonShine = termFn("fn sky_moon_light(TERM) -> vec3<f32> { return sky_now.moon_look.rgb * sky_now.moon_look.w; }");
export class SkyScript {
  constructor(make, path, given) {
    Object.assign(this, { path, seats: new Map(), tables: new Map(), grids: new Map(), given, usesClouds: false, version: 1, isWanted: true, quality: desk.quality, picks: [] });
    this.sun = uniform(new THREE.Vector3(0, 1, 0)); this.moon = uniform(new THREE.Vector3(0, -1, 0)); this.sizes = uniform(new THREE.Vector2(0.01, 0.015)); this.mapSize = uniform(1024); this.blend = uniform(1); this.oldMap = heldPicture(); this.newMap = heldPicture(); this.matrices = Array.from({ length: 5 }, () => new THREE.Matrix4()); this.terms = this.matrices.map((one) => uniform(one)); this.solid = new THREE.Data3DTexture(null, 1, 1, 1); this.solid.minFilter = this.solid.magFilter = THREE.LinearFilter; this.solid.userData = { gpu: maps.noise }; this.noise = TSL.texture3D(this.solid, vec3(0), 0);
    const depth = "depth " + DEEP_FORMAT + " 0 equal 0 0 0", build = (direction, pixelAngle, options) => { const out = make({ direction, pixelAngle }, this.world(direction, pixelAngle)); if (!out?.isNode) throw new Error(path + ": sky(ray, world) gave back no colour"); return weaveScreen(vec4(vec3(out.rgb ?? out).max(0), 1), { where: path, ...options }); };
    this.main = build(eyeRay(screenCoordinate.xy), eyeAngle(), { depth }); this.round = build(roundRay(screenCoordinate.xy), float(0.02), {});
  }
  world(way, pixel) {
    const { terms, noise } = this, body = (to, size, radiance) => ({ direction: to, get radiance() { return radiance(...terms); }, disc: (scale = 1) => discOf(way, to, size.mul(scale), pixel) });
    return { sun: body(this.sun, this.sizes.x, sunShine), moon: body(this.moon, this.sizes.y, moonShine), quality: desk.quality, param: (name, value) => this.param(name, value), clouds: () => { this.usesClouds = true; const at = octaOf(way, this.mapSize); const seen = texture(this.oldMap, at, 0).mix(texture(this.newMap, at, 0), this.blend).toVar(); return vec4(seen.rgb.div(seen.a.max(1e-4)), seen.a); }, get atmosphere() { return dayOf(way, ...terms); }, get night() { return nightOf(way, pixel, noise, ...terms); } };
  }
  param(name, value) {
    const now = this.given[name] ?? value;
    if (Array.isArray(value) && (Array.isArray(value[0]) || value.length < 2 || value.length > 4)) {
      let its = this.tables.get(name);
      if (!its) { const wide = Array.isArray(value[0]) ? value[0].length : 1, room = Math.max(value.length, now.length), list = Array.from({ length: room }, () => (wide === 1 ? 0 : new THREE["Vector" + wide]())), node = uniformArray(list, wide === 1 ? "float" : "vec" + wide); this.tables.set(name, (its = { node, list, wide, value })); this.fill(its, now); }
      return its.node;
    }
    if (value && typeof value === "object" && value.data) {
      let its = this.grids.get(name);
      if (!its) { const holder = heldPicture(), node = { sample: (uv) => texture(holder, uv, 0).r }; this.grids.set(name, (its = { node, holder, value, seen: null })); this.lay(its, now); }
      return its.node;
    }
    return seatOf(this.seats, () => this.given, name, value);
  }
  fill({ list, wide }, rows) { for (let k = 0; k < list.length; k++) { const row = rows[k] ?? (wide === 1 ? 0 : []); if (wide === 1) list[k] = +row; else list[k].fromArray([...row, 0, 0, 0, 0]); } }
  lay(its, { size: [wide, high], data }) { if (its.seen === data) return; its.seen = data; const half = new Uint16Array(wide * high); for (let k = 0; k < half.length; k++) half[k] = THREE.DataUtils.toHalfFloat(clamp(data[k] ?? 0, -65504, 65504)); if (!its.holder.userData.gpu) its.holder.userData.gpu = new Texture({ wide, high, format: "r16float" }); else its.holder.userData.gpu.fit(wide, high); its.holder.userData.gpu.write(half, { row: wide * 2 }); }
  write(given) { this.given = given; this.version++; writeSeats(this.seats, given); for (const [name, its] of this.tables) this.fill(its, given[name] ?? its.value); for (const [name, its] of this.grids) this.lay(its, given[name] ?? its.value); }
  step(now) { this.matrices.forEach((one, k) => { for (let i = 0; i < 16; i++) one.elements[i] = 16 * k + i < WORDS ? now[16 * k + i] : 0; }); this.solid.userData.gpu = maps.noise; this.sun.value.set(now[0], now[1], now[2]); this.moon.value.set(now[4], now[5], now[6]); this.sizes.value.set(now[32], now[34]); this.mapSize.value = maps.size || 1; this.blend.value = maps.blend; this.oldMap.userData.gpu = maps.old; this.newMap.userData.gpu = maps.fresh; }
  fits() { return this.main.program.ready; }
  item() { refresh(this.main, this.main.kind); return plain(this.main.program, screenGroup(this.main, shared.blank, shared.blankDeep, null, shared.blankRound)); }
  roundItem() { if (!this.round.program.ready) return null; refresh(this.round, this.round.kind); return plain(this.round.program, screenGroup(this.round, shared.blank, shared.blankDeep, null, shared.blankRound)); }
  drop() { this.isOver = true; dropScreen(this.main); dropScreen(this.round); for (const { holder } of this.grids.values()) holder.userData.gpu?.drop(); for (const one of this.picks) one.drop(); }
}
const equirect = wgslFn("fn equirect_of(way: vec3<f32>) -> vec2<f32> { return vec2f(atan2(way.z, way.x) * 0.15915494 + 0.5, 0.5 - asin(clamp(way.y, -1.0, 1.0)) * 0.31830989); }");
function pictureSky(sky, where) {
  const name = sky.texture ?? sky.url ?? sky.picture ?? sky.image;
  if (!name) throw new Error("a sky of the kind '" + sky.kind + "' names no picture");
  const holder = heldPicture(), picture = pictureOf(name, { flip: false, mips: false, where }), its = new SkyScript(({ direction }) => texture(holder, equirect(direction), 0).rgb.mul(sky.intensity ?? 1), name, {});
  its.picks.push(picture, { drop: picture.onReady(({ texture: gpu }) => { holder.userData.gpu = gpu; its.version++; }) });
  return its;
}
const scripts = new Map();
function dropScripts() { for (const its of scripts.values()) { its.isOver = true; its.script?.drop(); } scripts.clear(); script = null; }
function chooseScript(its) {
  const sky = its.at.sky ?? {}, isPicture = PICTURE.has(sky.kind), path = isPicture ? "picture:" + JSON.stringify(sky) : desk.world?.placeRow?.(its.place)?.data.sky ?? desk.site?.config?.sky ?? desk.world?.config?.sky ?? "", key = typeof path === "string" ? path : path.script ?? "";
  if (!key) { script = null; return; }
  let held = scripts.get(key);
  if (held && held.quality !== desk.quality) { held.isOver = true; held.script?.drop(); scripts.delete(key); held = null; }
  if (!held) {
    scripts.set(key, (held = { script: null, params: sky.params, quality: desk.quality, isOver: false }));
    const wear = (make) => { if (held.isOver) return; try { held.script = make(); } catch (error) { tell(error, key); } };
    if (isPicture) wear(() => pictureSky(sky, "atmosphere.sky"));
    else moduleOf(key).ready.then((module) => wear(() => { const make = module.sky ?? module.default; if (typeof make !== "function") throw new Error(key + " exports no sky(ray, world)"); return new SkyScript(make, key, held.params ?? {}); }), (error) => tell(error, key));
  }
  script = held.script;
  if (held.params !== sky.params) { held.params = sky.params; script?.write(sky.params ?? {}); }
}

export async function install() {
  maps.noise = new Texture({ wide: 64, high: 64, layers: 64, solid: true });
  for (const [name, state, words] of [["noise", STATES.noise, NOISE], ["dome", STATES.sky, SKY], ["surroundings", STATES.plain, AROUND], ["clouds", STATES.plain, CLOUDS], ["clouds made even", STATES.plain, EVEN], ["cloud shadow", STATES.plain, SHADOW]]) programOf(name, state, words);
  watchers.push((row, path) => { if (!path.startsWith("atmosphere") && path !== "terrain" && path !== "place") return; if (row.kind === "place") { const its = airs.get(row.id); if (its) its.isStale = true; } else if (row.kind === "player") for (const its of airs.values()) its.isStale = true; });
  return {
    enter(place) { const its = airOf(place); its.isStale = true; its.isNew = true; maps.full = true; maps.slice = 0; maps.isShaded = false; roundSeen.at = -9; roundSeen.place = null; },
    before(dt) {
      if (!desk.place) return;
      const its = airOf(desk.place);
      its.step(dt); chooseScript(its); stepPainting(its); stepClouds(its, dt); script?.step(its.now); its.wear(); its.send(true); worn = its;
      roundSeen.at += dt;
      if (roundSeen.at >= ROUND_WAIT || roundSeen.place !== desk.place) { const sign = signNow(its); let isNews = roundSeen.place !== desk.place; for (let k = 0; k < 16; k++) if (Math.abs(sign[k] - roundSeen.sign[k]) > 0.03) isNews = true; if (isNews) { needRound(); roundSeen.asks = true; } }
    },
    round() {
      if (!worn || maps.noised < 64) return false;
      const own = script?.roundItem() ?? null, program = own ? null : programOf("surroundings", STATES.plain, AROUND);
      if (script && !own) return false;
      if (!own && !program.ready) return false;
      if (worn.now[48] > 0 && !maps.sweeps) return false;
      const old = shared.surround;
      drawPass({ camera: main.slot, own: slotOf([ENV_SIZE, ENV_SIZE]), colours: [{ id: old.id, layer: 0, mip: 0 }], items: [own ?? plain(program, worn.group(program, "around"))] });
      roundSeen.sign.set(signNow(worn)); roundSeen.at = 0; roundSeen.place = desk.place;
      return true;
    },
    compute() { if (maps.noised < 64) drawNoise(); if (worn) drawClouds(worn); },
    solid(items) { skyItem(items); },
    end() { dropScripts(); for (const off of painting.offs) off(); Object.assign(painting, { name: "", gpu: null, offs: [] }); airs.clear(); },
  };
}
export { L as LIGHT_AT, WORDS as SKY_WORDS, maps as cloudMaps };
