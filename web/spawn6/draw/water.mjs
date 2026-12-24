import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Texture, Buffer, drawPass, screenProgram, makeGroup, viewRow, bufferRow, plain } from "./gpu.mjs";
import { COMMON } from "./words.mjs";
import { Painted } from "./painted.mjs";
import { Kind, MAIN_FORMAT } from "./materials.mjs";
import { paint, slotOf } from "./frame.mjs";
import { Things, UNCULLED, SHADES } from "./things.mjs";
import { Mesh } from "./meshes.mjs";
import { sun, air, heaven as more } from "./light.mjs";
import { main } from "./view.mjs";
import { readColour } from "./colour.mjs";
import { watchers, shown } from "./rows.mjs";
import { TSL } from "./nodes.mjs";
import { createPath } from "../builtin/path.mjs";

const { wgslFn, code, vec3, positionLocal, positionWorld, normalWorldGeometry, texture, uv, uniform, screenCoordinate } = TSL;
export const under = { on: false, level: 0, colour: [0.05, 0.2, 0.24], visibility: 18, scatter: 0.6, distortion: 1, light: 1 };
const G = 9.81, FREQUENCY = 7.3728, FLOW = 12;
export const WAVES = [[17, 0.2, 0.012, 0.4], [11.3, -0.45, 0.012, 2.1], [7.1, 0.75, 0.0125, 4.4], [4.6, -0.95, 0.013, 1.2], [2.9, 0.35, 0.013, 5.3], [1.8, -0.2, 0.012, 3.3]].map(([long, turn, steep, phase]) => ({ long, x: Math.cos(turn), z: Math.sin(turn), k: (2 * Math.PI) / long, high: long * steep, pace: Math.sqrt((G * 2 * Math.PI) / long), phase }));
const SWELLS = [[62, 0, 0.6], [39, 0.35, 2.9]].map(([long, turn, phase], i) => ({ x: Math.cos(turn), z: Math.sin(turn), k: (2 * Math.PI) / long, share: i ? 0.35 : 0.65, pace: Math.sqrt((G * 2 * Math.PI) / long), phase }));
const fixed = (v) => { const out = String(+v.toFixed(7)); return /[.e]/.test(out) ? out : out + ".0"; };
const fades = (long, span) => { const t = Math.min(1, Math.max(0, long / span - 0.5) * 2); return 1 - t * t * (3 - 2 * t); };
export function heightAt(x, z, t, { intensity = 0.5, scale = 1, frequency = FREQUENCY, span = 1e4, swell = 0, swellWay = [1, 0] } = {}) {
  const by = frequency / FREQUENCY, root = Math.sqrt(by);
  let y = 0;
  for (const w of WAVES) y += w.high * fades(w.long / by, span) * Math.sin((w.x * x + w.z * z) * w.k * by - w.pace * root * t + w.phase) / by;
  y *= intensity * scale;
  if (swell) for (const w of SWELLS) y += swell * w.share * Math.sin(((w.x * swellWay[0] - w.z * swellWay[1]) * x + (w.z * swellWay[0] + w.x * swellWay[1]) * z) * w.k - w.pace * t + w.phase);
  return y;
}
const vecs = (rows) => rows.map((row) => "vec4f(" + row.map(fixed).join(", ") + ")").join(", ");
export const WATER = `const WAVE_WAYS = array<vec4f, ${WAVES.length}>(${vecs(WAVES.map((w) => [w.x, w.z, w.k, w.high]))});
const WAVE_PACES = array<vec4f, ${WAVES.length}>(${vecs(WAVES.map((w) => [w.pace, w.phase, w.long, 0]))});
const SWELL_WAYS = array<vec4f, 2>(${vecs(SWELLS.map((w) => [w.x, w.z, w.k, w.share]))});
const SWELL_PACES = array<vec4f, 2>(${vecs(SWELLS.map((w) => [w.pace, w.phase, 0, 0]))});
fn water_waves(xz: vec2f, t: f32, strong: f32, by: f32, span: f32, swell: f32, swell_way: vec2f, foot: f32) -> vec3f {
  var out_ = vec3f(0.0); let root = sqrt(by); for (var i = 0; i < ${WAVES.length}; i++) { let w = WAVE_WAYS[i]; let p = WAVE_PACES[i]; let long = p.z / by; let share = strong * w.w / by * (1.0 - smoothstep(0.5, 1.0, long / span)) * (1.0 - smoothstep(0.25, 0.6, foot / long)); if (share <= 0.0) { continue; } let k = w.z * by; let a = dot(w.xy, xz) * k - p.x * root * t + p.y; out_ += share * vec3f(sin(a), w.xy * k * cos(a)); }
  if (swell > 0.0) { for (var i = 0; i < 2; i++) { let w = SWELL_WAYS[i]; let p = SWELL_PACES[i]; let way = vec2f(w.x * swell_way.x - w.y * swell_way.y, w.y * swell_way.x + w.x * swell_way.y); let a = dot(way, xz) * w.z - p.x * t + p.y; out_ += swell * w.w * vec3f(sin(a), way * w.z * cos(a)); } }
  return out_;
}
fn water_dice(p: vec2f) -> vec2f { var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
fn water_soft(p: vec2f) -> f32 { let c = floor(p); let f = p - c; let u = f * f * (3.0 - 2.0 * f); return mix(mix(water_dice(c).x, water_dice(c + vec2f(1.0, 0.0)).x, u.x), mix(water_dice(c + vec2f(0.0, 1.0)).x, water_dice(c + 1.0).x, u.x), u.y); }
fn water_cells(p: vec2f, t: f32) -> vec2f { let c = floor(p); let f = p - c; var best = vec2f(8.0); for (var i = 0; i < 9; i++) { let o = vec2f(f32(i % 3), f32(i / 3)) - 1.0; let h = water_dice(c + o); let d = length(o + 0.5 + 0.42 * sin(t + 6.2831853 * h) - f); if (d < best.x) { best = vec2f(d, best.x); } else if (d < best.y) { best.y = d; } } return best; }
fn water_ripple_slope(xz: vec2f, t: f32, tile: f32, flow: vec2f, flow_speed: f32, gust: f32) -> vec2f {
  let p = (xz - flow * flow_speed * ${FLOW}.0 * t) * 6.2831853 / max(tile, 1e-3); var out_ = vec2f(0.0); var way = vec2f(0.8, 0.6); var k = 1.0; var high = 0.055;
  for (var i = 0; i < 6; i++) { let a = dot(way, p) * k - sqrt(k) * t * 2.4 + f32(i) * 1.7 + 0.7 * sin(dot(vec2f(-way.y, way.x), p) * k * 0.43 + f32(i)); out_ += way * k * high * cos(a); way = vec2f(way.x * -0.7374 - way.y * 0.6755, way.x * 0.6755 - way.y * 0.7374); k *= 1.71; high *= 0.57; } return out_ * (0.65 + gust);
}
fn water_foam_field_lod(xz: vec2f, t: f32, velocity: vec2f, scale: f32, foot: f32) -> f32 { let phase = fract(vec2f(t * 0.25, t * 0.25 + 0.5)); let p = xz * scale; let v = velocity * scale * 4.0; let a = water_cells((p - v * phase.x) * 1.6 + 3.1, t * 0.7); let b = water_cells((p - v * phase.y) * 1.6 + 9.7, t * 0.7); let web = mix(1.0 - smoothstep(0.02, 0.42, a.y - a.x), 1.0 - smoothstep(0.02, 0.42, b.y - b.x), abs(phase.x * 2.0 - 1.0)); let fine = water_soft((p - v * phase.x) * 7.0) * 0.35 + water_soft(p * 2.1 - v * 0.3) * 0.4; return mix(clamp(web * 0.6 + fine * 0.62, 0.0, 1.0), 0.42, smoothstep(0.3, 1.2, foot * scale * 1.6)); }
fn water_foam_field(xz: vec2f, t: f32, velocity: vec2f, scale: f32) -> f32 { return water_foam_field_lod(xz, t, velocity, scale, 0.0); }
fn water_foam_coverage(amount: f32, field: f32, softness: f32) -> f32 { let edge = 1.0 - clamp(amount, 0.0, 1.0); return smoothstep(edge - softness, edge + softness, field) * step(1e-4, amount); }
fn water_foam(xz: vec2f, t: f32, velocity: vec2f, amount: f32, scale: f32, softness: f32) -> f32 { return water_foam_coverage(amount, water_foam_field(xz, t, velocity, scale), softness); }
fn water_transmittance(tint: vec3f, distance_: f32, depth: f32) -> vec3f { return pow(clamp(tint, vec3f(0.004), vec3f(0.996)), vec3f(max(depth, 0.0) / max(distance_, 1e-3))); }
fn water_medium(scene_: vec3f, through: vec3f, scatter: vec3f) -> vec3f { return scene_ * through + scatter * (1.0 - through); }
fn water_underwater_distortion(uv: vec2f, t: f32, distance_: f32, visibility: f32, strength: f32) -> vec2f { let a = vec2f(sin(uv.y * 23.0 + t * 1.7) + 0.5 * sin(uv.y * 51.0 - t * 2.3), cos(uv.x * 19.0 + t * 1.4) + 0.5 * cos(uv.x * 43.0 + t * 2.1)); return uv + a * 0.0022 * strength * smoothstep(0.0, 0.35, distance_ / max(visibility, 1e-3)); }
fn water_ray_box(origin: vec3f, direction: vec3f, lower: vec3f, upper: vec3f, scene_distance: f32) -> f32 { let one = 1.0 / select(direction, vec3f(1e-6), abs(direction) < vec3f(1e-6)); let a = (lower - origin) * one; let b = (upper - origin) * one; let near = max(max(min(a.x, b.x), min(a.y, b.y)), max(min(a.z, b.z), 0.0)); let far = min(min(max(a.x, b.x), max(a.y, b.y)), min(max(a.z, b.z), scene_distance)); return max(far - near, 0.0); }
fn water_caustics(xz: vec2f, t: f32) -> f32 { let bend = vec2f(sin(xz.y * 1.3 + t * 0.6), cos(xz.x * 1.1 - t * 0.5)) * 0.22; let a = water_cells(xz * 1.15 + bend, t * 1.1); let b = water_cells(xz * 1.6 - bend + 5.3, t * 1.4 + 2.0); return pow(1.0 - clamp((a.y - a.x) * 1.35, 0.0, 1.0), 3.0) * 0.75 + pow(1.0 - clamp((b.y - b.x) * 1.35, 0.0, 1.0), 3.0) * 0.45; }
fn water_caustics_at(floor_: vec3f, surface: f32, to_sun: vec3f, t: f32, tile: f32, flow: vec2f, flow_speed: f32, gust: f32, steep: f32, base: vec2f, spread: f32) -> vec3f { let depth = max(surface - floor_.y, 0.0); let at = floor_.xz + to_sun.xz / max(to_sun.y, 0.2) * depth; let bend = (water_ripple_slope(at, t, tile, flow, flow_speed, gust) * steep + base) * depth * 0.25; let p = (at - bend - flow * flow_speed * ${FLOW}.0 * t) * 1.8 / max(tile, 1e-3); let away = to_sun.xz * spread * depth * 0.02; let soft = exp(-depth * 0.12) * smoothstep(0.02, 0.35, depth); if (spread <= 0.0) { return vec3f(water_caustics(p, t) * soft); } return vec3f(water_caustics(p + away, t), water_caustics(p, t), water_caustics(p - away, t)) * soft; }
fn water_caustics_refracted(floor_: vec3f, surface: f32, to_sun: vec3f, t: f32, tile: f32, flow: vec2f, flow_speed: f32, gust: f32, steep: f32, base: vec2f, spread: f32) -> vec3f { return water_caustics_at(floor_, surface, -refract(-to_sun, vec3f(0.0, 1.0, 0.0), 0.7502), t, tile, flow, flow_speed, gust, steep, base, spread); }
fn water_fresnel(nv: f32, f0: f32) -> f32 { return f0 + (1.0 - f0) * pow(1.0 - clamp(nv, 0.0, 1.0), 5.0); }
`;
export const library = code(WATER, [], "wgsl");
const LOOKED = `fn sheet(k: u32) -> vec4f { return looks[look_at + 8u + k]; }
fn water_lift(p: vec3<f32>) -> vec3<f32> { let at = (world_of(thing_at) * vec4f(p, 1.0)).xyz; let far = distance(at.xz, camera.eye.xz); let a = sheet(1u); let h = water_waves(at.xz, camera.eye.w, a.x * (1.0 - smoothstep(50.0, 160.0, far)), a.y, a.z, sheet(6u).z * (1.0 - smoothstep(300.0, 900.0, far)), sheet(7u).xy, 0.0).x; return p + vec3f(0.0, h, 0.0); }
`;
const SURFACE = LOOKED + `fn sheet_metres(d: f32) -> f32 { if (camera.flags.w > 0.0) { return camera.range.x + (1.0 - d) * (camera.range.y - camera.range.x); } return camera.projection[3].z / max(d + camera.projection[2].z, 1e-7); }
fn sheet_depth(at: vec2f) -> f32 { let size = vec2f(textureDimensions(deep)); return sheet_metres(textureLoad(deep, vec2i(clamp(at, vec2f(0.0), vec2f(0.99999)) * size), 0)); }
fn sheet_sky(way: vec3f, level: f32) -> vec3f { let edge = exp2(level) / f32(textureDimensions(surround).x); return textureSampleLevel(surround, smooth_clamp, octa(way) * (1.0 - edge) + edge * 0.5, 0, level).rgb * max(scene.sky.w, 0.75); }
fn water_seen(position: vec3<f32>, face: vec3<f32>, stream: vec2<f32>, frag: vec2<f32>, wake: vec4<f32>) -> vec3<f32> {
  let a = sheet(0u); let b = sheet(1u); let c = sheet(2u); let foam_look = sheet(3u); let d = sheet(4u); let e = sheet(5u); let f = sheet(6u); let g = sheet(7u); let reach = sheet(8u); let facts = sheet(9u); let deep_tint = sheet(10u).rgb; let t = camera.eye.w;
  if (facts.x == 1.0 && any(abs(position.xz - reach.xy) > reach.zw)) { discard; } if (facts.x == 2.0 && dot(position.xz, reach.xy) > reach.z) { discard; }
  let to_eye = select(normalize(camera.eye.xyz - position), -camera.ahead.xyz, camera.flags.w > 0.0); let is_below = dot(face, to_eye) < 0.0; let is_fall = abs(face.y) < 0.5; let own = dot(position - camera.eye.xyz, camera.ahead.xyz); let foot = max(own, 0.1) * 1.2 / (camera.projection[1].y * camera.size.y) / max(abs(dot(face, to_eye)), 0.08);
  var flow = c.xy; var speed = c.z; if (facts.w > 0.0) { let long = length(stream); if (long > 1e-3) { flow = stream / long; speed = max(speed, 0.03) * long; } } let side = normalize(cross(vec3f(0.0, 1.0, 0.0), select(vec3f(1.0, 0.0, 0.0), face, is_fall)) + vec3f(1e-5, 0.0, 0.0)); var at = position.xz; if (is_fall) { at = vec2f(dot(position, side), -position.y); flow = vec2f(0.0, 1.0); speed = c.z; }
  let gust = 0.35 * sin(t * 0.31 + dot(position.xz, vec2f(0.021, 0.017))) + 0.2; let tile = 2.6 / max(c.w, 0.05); let still = 1.0 - smoothstep(0.15, 0.8, foot / tile); var waves = vec3f(0.0); if (!is_fall) { waves = water_waves(at, t, b.x, b.y, b.z, f.z, g.xy, foot); }
  let small = water_ripple_slope(at, t, tile, flow, speed, gust) * g.z * mix(0.12, 1.0, still) * select(0.55, 1.4, is_fall); let slope = waves.yz + small + wake.yz; var n = normalize(vec3f(-slope.x, 1.0, -slope.y)); if (is_fall) { n = normalize(face + side * small.x + vec3f(0.0, small.y, 0.0)); } else if (abs(face.y) < 0.985) { n = normalize(face * sign(face.y) + vec3f(-slope.x, 0.0, -slope.y)); } if (is_below) { n = -n; }
  let uv = frag * camera.size.zw; let plain_ = sheet_depth(uv); let bend = (camera.view * vec4f(n - face * sign(dot(face, n)), 0.0)).xy * vec2f(1.0, -1.0) * f.y * 0.16 * clamp((plain_ - own) * 0.8, 0.0, 1.0) / (1.0 + own * 0.06); var bent = clamp(uv + bend, vec2f(0.001), vec2f(0.999)); var far = sheet_depth(bent); if (far < own + 0.02) { bent = uv; far = plain_; }
  let ray = -to_eye; let slant = max(dot(ray, camera.ahead.xyz), 1e-3); let path = max(far - own, 0.0) / slant; let floor_ = position + ray * path; let depth = select(max(position.y - floor_.y, 0.0), path, is_fall); let first = max(position.y - (position + ray * max(plain_ - own, 0.0) / slant).y, 0.0); var bed = textureSampleLevel(behind, smooth_clamp, bent, 0.0).rgb;
  let shade = sun_shade(position, vec3f(0.0, 1.0, 0.0)); let high = max(scene.sun_to.y, 0.0); let day = scene.sun.rgb * high * shade / 3.14159265 + irradiance(vec3f(0.0, 1.0, 0.0));
  if (e.z > 0.0 && !is_below && !is_fall && depth < 14.0 && high > 0.02 && scene.sun.r + scene.sun.g + scene.sun.b > 0.0) { let web = water_caustics_at(floor_, position.y, scene.sun_to.xyz, t, 3.2 / max(e.w, 0.05), flow, speed * 0.2, gust, 0.5, vec2f(0.0), 0.35); bed *= 1.0 + (web - 0.22) * e.z * shade * smoothstep(0.02, 0.35, high) * (1.0 - smoothstep(0.03, 0.2, foot)) * smoothstep(0.0, 0.4, depth); }
  let through = water_transmittance(a.rgb, f.x, path); let crest = clamp(waves.x / max(b.x * 0.35 + f.z, 0.02), -1.0, 1.0); let scatter = deep_tint * day * (0.75 + 0.35 * crest) + a.rgb * scene.sun.rgb * shade * pow(max(dot(ray, scene.sun_to.xyz), 0.0), 4.0) * max(crest, 0.0) * 0.12; var body = water_medium(bed, through, scatter);
  let nv = max(dot(n, to_eye), 0.0); let rough = clamp(b.w + 0.25 * (1.0 - still) * g.z * 0.5, 0.02, 1.0); var share = water_fresnel(nv, 0.02) / (1.0 + rough * 1.6); var mirror = reflect(ray, n); if (!is_below) { mirror.y = max(mirror.y, 0.02); mirror = normalize(mirror); }
  if (is_below) { let out_ = refract(ray, n, 1.333); if (dot(out_, out_) < 0.01) { body = scatter * 0.8; } else { body = bed * 0.92; } share = 0.0; }
  var drawn = mix(body, sheet_sky(mirror, rough * 5.0), share); if (!is_below) { let s = Surface(vec3f(0.0), n, to_eye, position, max(rough, 0.07), 0.0, 1.0); drawn += min(scene.sun.rgb * max(dot(n, scene.sun_to.xyz), 0.0) * shade * gloss(s, scene.sun_to.xyz, vec3f(0.02)), vec3f(24.0)); }
  var amount = 0.0; let v = flow * speed * ${FLOW}.0; let foam_scale = d.x * 0.9; if (is_fall) { amount = clamp(c.z * 4.0, 0.0, 0.85); } else { let touch = 1.0 - smoothstep(0.0, max(d.y, 1e-3), first); let wash = 0.5 + 0.5 * sin(t * 0.9 - first * 2.4 + water_soft(at * 0.35) * 5.0); let surf = select(0.0, (1.0 - smoothstep(0.0, f.w * 0.12 + 0.05, first)) * (0.35 + 0.65 * wash), f.w > 0.0); let shore = (1.0 - smoothstep(0.0, 0.25 + d.w * 1.2, first)) * d.z * (0.55 + 0.45 * wash); let top = smoothstep(1.0 - e.x, 1.0 - e.x * 0.35 + 0.02, crest * 0.5 + 0.5) * e.y * step(1e-3, b.x + f.z); amount = clamp(max(max(touch * 0.72, shore * 0.8), max(surf, top)) * foam_look.a, 0.0, 1.0); if (is_below) { amount *= 0.4; } amount = max(amount, wake.x * min(foam_look.a, 1.0)); }
  if (amount > 0.0) { let field = water_foam_field_lod(select(at, vec2f(at.x * 2.2, at.y * 0.5), is_fall), t, v, foam_scale, foot); let k = water_foam_coverage(amount, field, 0.16) * 0.92; drawn = mix(drawn, foam_look.rgb * day, k); }
  let clear = textureSampleLevel(behind, smooth_clamp, uv, 0.0).rgb; drawn = mix(clear, drawn, a.a); return fogged(drawn, position);
}
`;
const lift = wgslFn(LOOKED.slice(LOOKED.indexOf("fn water_lift")), [library, code(LOOKED.slice(0, LOOKED.indexOf("fn water_lift")), [], "wgsl")]);
const seenAt = SURFACE.indexOf("fn water_seen"), helpers = code(SURFACE.slice(0, seenAt).replace(/fn water_lift[^\n]*\n/, ""), [], "wgsl"), seen = wgslFn(SURFACE.slice(seenAt), [library, helpers]);

const WAKE = 256, WAKE_WIDE = 64, STAMPS = 16;
const wakes = { hold: new THREE.Texture(), middle: uniform(new THREE.Vector2(1e6, 1e6)), now: null, next: null, stamps: new Float32Array(4 * STAMPS), buffer: null, group: 0, program: null, left: 0, count: 0, last: new Map(), seconds: 6, wants: false, moved: [0, 0], isNew: true };
Object.assign(wakes.hold, { colorSpace: THREE.NoColorSpace, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter, wrapS: THREE.ClampToEdgeWrapping, wrapT: THREE.ClampToEdgeWrapping, userData: { gpu: null } });
const wakeRead = wgslFn("fn wake_read(q: vec4<f32>, right: vec4<f32>, below: vec4<f32>, at: vec2<f32>) -> vec4<f32> { if (any(at < vec2f(0.01)) || any(at > vec2f(0.99))) { return vec4f(0.0); } let edge = smoothstep(0.0, 0.08, min(min(at.x, at.y), min(1.0 - at.x, 1.0 - at.y))); return vec4f(q.r, clamp((q.g - right.g) * 3.2, -0.7, 0.7), clamp((q.g - below.g) * 3.2, -0.7, 0.7), 0.0) * edge; }");
export const WAKES = COMMON + `@group(1) @binding(0) var from_: texture_2d<f32>;
@group(1) @binding(1) var<uniform> stamps: array<vec4f, ${STAMPS}>;
fn held(at: vec2i) -> vec4f { if (any(at < vec2i(0)) || any(at >= vec2i(${WAKE}))) { return vec4f(0.0); } return textureLoad(from_, at, 0); }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let at = vec2i(p.xy) + vec2i(pass_.a.xy); let q = held(at); let near = held(at + vec2i(1, 0)).g + held(at - vec2i(1, 0)).g + held(at + vec2i(0, 1)).g + held(at - vec2i(0, 1)).g; var h = (q.g + (q.g - q.b) * 0.985 + (near - 4.0 * q.g) * 0.22) * pass_.a.z; var foam = max(q.r * pass_.a.w - 0.0006, 0.0); let here = pass_.b.xy + (p.xy / ${WAKE}.0 - 0.5) * ${WAKE_WIDE}.0; for (var i = 0; i < i32(pass_.b.z); i++) { let s = stamps[i]; let off = length(here - s.xy) / max(s.z, 0.1); let press = exp(-off * off * 2.0) * s.w; h -= press * 0.05; foam = max(foam, press * 0.75); } return vec4f(foam, clamp(h, -0.5, 0.5), q.g, 1.0); }`;
export const WAKE_STATE = "bind 1 0 2 texture f32 2d\nbind 1 1 2 uniform\ntarget " + MAIN_FORMAT + " 15";

const kinds = new Map(), sheets = new Map();
const DEFAULTS = { color: "#2f7f8a", opacity: 1, waveIntensity: 0.5, waveFrequency: FREQUENCY, waveHeightScale: 1, flowSpeed: 0.02, roughness: 0.08, normalScale: 1, detailNormalStrength: 1, foamColor: "#f4f8f8", foamStrength: 1, foamScale: 1, contactFoamWidth: 0.35, shorelineFoamStrength: 0.5, shorelineFoamSoftness: 0.5, crestFoamCoverage: 0.12, crestFoamStrength: 0.4, causticStrength: 0.8, causticScale: 1, depthColorDistance: 5, refractionStrength: 0.5, swellAmplitude: 0, surfWidth: 0 };
const unit = (given, fallback) => { const [x, z] = given ?? fallback, long = Math.hypot(x, z) || 1; return [x / long, z / long]; };
export function writeWater(look, spec, field = null) {
  const s = { ...DEFAULTS, ...Object.fromEntries(Object.entries(spec).filter(([, value]) => value !== undefined && value !== null)) }, [r, g, b, a = 1] = readColour(s.color), [fr, fg, fb] = readColour(s.foamColor), flow = unit(s.flowDirection, [1, 0]), swell = unit(s.swellDirection, [1, 0]), reach = field?.reach ?? [0, 0, 0, 0], big = Math.max(r, g, b, 1e-3), clear = [r, g, b].map((v) => Math.min(0.985, 0.12 + 0.82 * (v / big)));
  look.write(8, [...clear, Math.min(1, a * s.opacity), s.waveIntensity * s.waveHeightScale, s.waveFrequency / FREQUENCY, field?.span ?? 1e5, s.roughness, ...flow, s.flowSpeed, s.normalScale, fr, fg, fb, s.foamStrength, s.foamScale, s.contactFoamWidth, s.shorelineFoamStrength, s.shorelineFoamSoftness, s.crestFoamCoverage, s.crestFoamStrength, s.causticsEnabled === false ? 0 : s.causticStrength, s.causticScale, s.depthColorDistance, s.refractionStrength, s.swellAmplitude, s.surfWidth, ...swell, s.detailNormalStrength, 0, ...reach, field?.reachKind ?? 0, 0, field?.level ?? 0, field?.streams ? 1 : 0, r * 0.32, g * 0.32, b * 0.32, 0]);
  if (s.wakeSeconds !== undefined) wakes.seconds = Math.max(0.1, s.wakeSeconds);
}
const AIRS = new Set();
export function noteSheet(row, spec) { if (spec?.underwater) sheets.set(row.num, { row, spec }); else sheets.delete(row.num); }
const inAir = (x, y, z) => {
  for (const row of AIRS) {
    if (!row.alive || row.place !== desk.place || row.data.air !== true) continue;
    const its = shown[row.num], box = its?.box?.();
    if (!box) continue;
    lower.set(x, y, z).applyMatrix4(back.copy(its.matrix).invert());
    if (lower.x < box.min[0] || lower.x > box.max[0] || lower.y < box.min[1] || lower.y > box.max[1] || lower.z < box.min[2] || lower.z > box.max[2]) continue;
    if (inHull(its.parts.get("primitive")?.triangles?.()?.positions ?? null, box, lower)) return true;
  }
  return false;
};
const WAYS = Array.from({ length: 96 }, (_, k) => { const y = 1 - (2 * k + 1) / 96, r = Math.sqrt(1 - y * y), a = k * 2.399963; return [r * Math.cos(a), y, r * Math.sin(a)]; }), hulls = new WeakMap();
export function inHull(positions, box, at) {
  if (!positions) return true;
  let reach = hulls.get(positions);
  if (!reach) { reach = new Float64Array(WAYS.length).fill(-Infinity); WAYS.forEach(([a, b, c], k) => { for (let i = 0; i < positions.length; i += 3) reach[k] = Math.max(reach[k], a * positions[i] + b * positions[i + 1] + c * positions[i + 2]); }); hulls.set(positions, reach); }
  for (let k = 0; k < WAYS.length; k++) if (WAYS[k][0] * at.x + WAYS[k][1] * at.y + WAYS[k][2] * at.z > reach[k]) return false;
  return true;
}
const floors = new Map();
function hasFloor(row, top, x, y, z) {
  let its = floors.get(row.num);
  if (!its) floors.set(row.num, (its = { at: [Infinity, 0, 0], is: false }));
  if (Math.abs(its.at[0] - x) + Math.abs(its.at[1] - y) + Math.abs(its.at[2] - z) < 0.05) return its.is;
  its.at = [x, y, z];
  const reach = top - y - 0.04;
  its.is = reach > 0 && Boolean(desk.world.ports?.physics?.raycast?.(row.place, { x, y: top - 0.02, z }, { x: 0, y: -1, z: 0 }, { distance: reach, maxDistance: reach, bodies: "static" }, row));
  return its.is;
}
export function waterKind(spec, facts = {}) {
  const lifts = facts.field?.lifts === true, streams = facts.field?.streams === true, key = lifts + " " + streams;
  let kind = kinds.get(key);
  if (!kind) {
    const m = new Painted(), at = positionWorld.xz.sub(wakes.middle).div(WAKE_WIDE).add(0.5), one = 1 / WAKE, read = (dx, dz) => texture(wakes.hold, at.add(TSL.vec2(dx, dz)), 0);
    if (lifts) m.positionNode = lift(positionLocal);
    m.side = THREE.DoubleSide; m.lightingFn = () => vec3(seen(positionWorld, normalWorldGeometry, streams ? uv() : TSL.vec2(0, 0), screenCoordinate.xy, wakeRead(read(0, 0), read(one, 0), read(0, one), at))); m.fog = false;
    m.colorNode = vec3(1); m.opacityNode = TSL.float(1);
    kind = new Kind("water " + key, { material: m, phase: "glass", shades: false, blend: "", write: true, where: "a water material" });
    kinds.set(key, kind); paint.reads++;
  }
  wakes.wants = true;
  if (facts.row && !facts.field) sheets.set(facts.row.num, { row: facts.row, spec });
  const write = (look, its) => { let field = facts.field ?? null; if (!field && facts.row) { const box = shown[facts.row.num]?.box?.(), { scale } = facts.row.data, wide = (k) => (box ? (box.max[k] - box.min[k]) * (typeof scale === "number" ? scale : scale?.[k ? "z" : "x"] ?? scale?.[k] ?? 1) : 1e5); field = { span: Math.max(0.1, Math.min(wide(0), wide(2))) }; const sheet = sheets.get(facts.row.num); if (sheet) sheet.spec = its; } writeWater(look, its, field); };
  return { kind, write, pictures: {} };
}

function seaShape() {
  const rings = 72, around = 96, positions = new Float32Array(3 * (1 + rings * around)), normals = new Float32Array(positions.length), uvs = new Float32Array(2 * (1 + rings * around)), indices = [];
  for (let k = 0; k < normals.length; k += 3) normals[k + 1] = 1;
  for (let r = 0; r < rings; r++) { const far = r < 30 ? 1.5 * (r + 1) : 45 * Math.pow(9000 / 45, (r - 29) / (rings - 30)); for (let i = 0; i < around; i++) { const a = ((i + (r & 1) * 0.5) / around) * 2 * Math.PI, at = 3 * (1 + r * around + i); positions[at] = Math.cos(a) * far; positions[at + 2] = Math.sin(a) * far; } }
  for (let i = 0; i < around; i++) indices.push(0, 1 + ((i + 1) % around), 1 + i);
  for (let r = 0; r + 1 < rings; r++) for (let i = 0; i < around; i++) { const j = (i + 1) % around, a = 1 + r * around + i, b = 1 + r * around + j, c = 1 + (r + 1) * around + i, d = 1 + (r + 1) * around + j; if (r & 1) indices.push(a, d, c, a, b, d); else indices.push(a, b, c, b, d, c); }
  return { positions, normals, uvs, indices: Uint32Array.from(indices) };
}
export function discShape(radius) {
  const rings = Math.max(6, Math.min(48, Math.ceil(radius / 1.5))), around = 64, positions = [0, 0, 0], indices = [];
  for (let r = 1; r <= rings; r++) for (let i = 0; i < around; i++) { const a = (i / around) * 2 * Math.PI, far = (radius * r) / rings; positions.push(Math.cos(a) * far, 0, Math.sin(a) * far); }
  for (let i = 0; i < around; i++) indices.push(0, 1 + ((i + 1) % around), 1 + i);
  for (let r = 0; r + 1 < rings; r++) for (let i = 0; i < around; i++) { const j = (i + 1) % around, a = 1 + r * around + i, b = 1 + r * around + j, c = a + around, d = b + around; indices.push(a, b, c, b, d, c); }
  const normals = new Float32Array(positions.length); for (let k = 1; k < normals.length; k += 3) normals[k] = 1;
  return { positions: Float32Array.from(positions), normals, uvs: new Float32Array((positions.length / 3) * 2), indices: Uint32Array.from(indices) };
}
export function riverShape(points, half, closed) {
  const line = createPath(points, { closed, smooth: points.length > 2 }), steps = Math.max(2, Math.ceil(line.length / Math.max(1, half * 0.5))), across = 6, positions = [], uvs = [], indices = [];
  for (let s = 0; s <= steps; s++) { const { x, y, z, tx, tz } = line.at(Math.min(line.length * 0.99999, (line.length * s) / steps)); for (let k = 0; k <= across; k++) { const off = (k / across) * 2 - 1, pace = 1.25 - 0.75 * off * off; positions.push(x - tz * off * half, y, z + tx * off * half); uvs.push(tx * pace, tz * pace); } }
  for (let s = 0; s < steps; s++) for (let k = 0; k < across; k++) { const a = s * (across + 1) + k, b = a + 1, c = a + across + 1, d = c + 1; indices.push(a, b, c, b, d, c); }
  return { positions: Float32Array.from(positions), uvs: Float32Array.from(uvs), indices: Uint32Array.from(indices) };
}
export function pondShape(ground, name, key, chunk = 32, cell = 0.5) {
  const [kx, kz] = key.split(",").map(Number), wide = chunk + 1, positions = [], at = new Int32Array(wide * wide).fill(-1), indices = [], deep = new Float32Array(wide * wide), high = new Float32Array(wide * wide);
  for (let j = 0; j < wide; j++) for (let i = 0; i < wide; i++) { const x = (kx * chunk + i + 0.5) * cell, z = (kz * chunk + j + 0.5) * cell, d = ground.read(name, x, z); deep[j * wide + i] = d; high[j * wide + i] = d > 0.001 ? (ground.heightAt(x, z) ?? 0) + d : NaN; }
  const vertex = (i, j) => { const n = j * wide + i; if (at[n] >= 0) return at[n]; let y = high[n]; if (Number.isNaN(y)) { let sum = 0, many = 0; for (let b = Math.max(0, j - 1); b <= Math.min(wide - 1, j + 1); b++) for (let a = Math.max(0, i - 1); a <= Math.min(wide - 1, i + 1); a++) if (!Number.isNaN(high[b * wide + a])) { sum += high[b * wide + a]; many++; } y = many ? sum / many : 0; } at[n] = positions.length / 3; positions.push((kx * chunk + i + 0.5) * cell, y, (kz * chunk + j + 0.5) * cell); return at[n]; };
  for (let j = 0; j < chunk; j++) for (let i = 0; i < chunk; i++) { if (!(deep[j * wide + i] > 0.001 || deep[j * wide + i + 1] > 0.001 || deep[(j + 1) * wide + i] > 0.001 || deep[(j + 1) * wide + i + 1] > 0.001)) continue; const a = vertex(i, j), b = vertex(i + 1, j), c = vertex(i, j + 1), d = vertex(i + 1, j + 1); indices.push(a, c, b, b, c, d); }
  return indices.length ? { positions: Float32Array.from(positions), uvs: new Float32Array((positions.length / 3) * 2), indices: Uint32Array.from(indices) } : null;
}

let dressOf = null, seaMesh = null;
class Pool {
  constructor(place, mesh, spec, field, where, isShared = false) {
    Object.assign(this, { mesh, isShared, x: 0, z: 0, level: field.level ?? 0 });
    this.things = new Things(1); this.things.block(0, 0, 1); this.things.tint(0, 1, 1, 1); this.things.flag(SHADES, false);
    if (isShared) this.things.flag(UNCULLED, true);
    this.dress = dressOf(spec, { field, where, colours: false, surface: false }); this.dress.wear(this.things, mesh, { place });
    this.put(0, field.up ?? 0, 0);
  }
  put(x, y, z) { this.x = x; this.z = z; this.things.matrix(0, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1]); const [a, b, c] = this.mesh.centre; this.things.ball(0, x + a, y + b, z + c, this.mesh.radius + 2); }
  drop() { this.things.drop(); this.dress.drop(); if (!this.isShared) this.mesh.drop(); }
}
export const liquidOf = (liquid) => { const its = typeof liquid === "string" ? { kind: liquid } : liquid ?? {}, { material, kind, liquidKind, ...rest } = its; if (material) return typeof material === "string" ? { kind: "scripted", script: material } : { ...(material.kind ? {} : { kind: "water" }), ...material }; if ((liquidKind ?? kind) === "lava") return { color: "#2a0d05", emissive: its.color ?? "#ff5a14", emissiveIntensity: 3, roughness: 0.9 }; return { ...rest, kind: "water" }; };
class Waters {
  constructor(place) { this.place = place; this.pools = []; this.sea = []; this.ponds = new Map(); this.owed = []; this.terrain = null; this.version = -1; }
  ground() { return desk.world.lots?.get(this.place)?.ground ?? null; }
  drop() { for (const pool of [...this.pools, ...this.sea, ...this.ponds.values()]) pool.drop(); this.pools.length = this.sea.length = this.owed.length = 0; this.ponds.clear(); }
  look(budget) {
    const ground = this.ground();
    if (!ground || ground.kind !== "heightmap") { if (this.terrain) { this.drop(); this.terrain = null; } return; }
    const { terrain } = ground.place.data;
    if (terrain !== this.terrain) { this.terrain = terrain; const sign = JSON.stringify([terrain.marks, terrain.seed, terrain.generator, terrain.params]); if (sign !== this.sign) { this.sign = sign; for (const pool of [...this.pools, ...this.sea]) pool.drop(); this.pools.length = this.sea.length = 0; for (const mark of ground.ready().marks) if (mark.water) { try { this.lay(mark, ground); } catch (error) { tell(error, "places/" + this.place + "/config.yaml terrain.marks." + mark.key); } } } }
    if (this.version !== ground.version) {
      const from = this.version; this.version = ground.version;
      for (const name in ground.place.data.fields ?? {}) if (name.startsWith("terrain:water")) { const layers = ground.layers(name), keys = from < 0 ? [...new Set([...Object.keys(layers.authored ?? {}), ...Object.keys(layers.runtime ?? {})])] : ground.chunksSince(name, from).chunks; for (const key of keys) if (!this.owed.some((one) => one[0] === name && one[1] === key)) this.owed.push([name, key]); }
    }
    while (this.owed.length && budget.has()) { const [name, key] = this.owed.shift(), id = name + " " + key; this.ponds.get(id)?.drop(); this.ponds.delete(id); const shape = pondShape(ground, name, key); if (shape) this.ponds.set(id, new Pool(this.place, new Mesh(shape), liquidOf(this.terrain.water?.liquid ?? this.terrain.liquid), { level: 0, span: 24, lifts: false }, "terrain:water")); }
  }
  lay({ key, kind, mark, water }, ground) {
    const spec = liquidOf(mark.liquid), where = "places/" + this.place + "/config.yaml terrain.marks." + key + ".liquid";
    if (kind === "sea") {
      const { reach } = mark, square = reach?.shape === "rectangle", way = { north: [0, 1, 1], south: [0, -1, -1], west: [1, 0, 1], east: [-1, 0, -1] }[reach?.edge];
      if (reach && !square && !way) throw new Error("a sea's reach is a rectangle or a halfplane with an edge");
      seaMesh ??= new Mesh(seaShape());
      const pool = new Pool(this.place, seaMesh, { swellAmplitude: 0.12, waveIntensity: 0.8, surfWidth: 6, depthColorDistance: 7, ...spec }, { level: mark.level, up: mark.level, span: square ? Math.min(reach.width, reach.depth) : 1e5, lifts: true, reachKind: square ? 1 : way ? 2 : 0, reach: square ? [reach.center.x, reach.center.z, reach.width / 2, reach.depth / 2] : way ? [way[0], way[1], reach.offset * way[2], 0] : [0, 0, 0, 0] }, where, true);
      this.sea.push(pool); return;
    }
    if (kind === "lake") { const level = water(mark.at.x, mark.at.z, -Infinity), shape = discShape(mark.radius * 1.05); if (level === null) return; const pool = new Pool(this.place, new Mesh(shape), { waveIntensity: 0.3, ...spec }, { level, span: mark.radius * 2, lifts: true }, where); pool.put(mark.at.x, level, mark.at.z); this.pools.push(pool); return; }
    if (kind === "river") { const half = mark.width / 2, points = mark.points.map((p) => [p[0], water(p[0], p[1], -Infinity) ?? p[2] ?? 0, p[1]]); this.pools.push(new Pool(this.place, new Mesh(riverShape(points, half + Math.max(1, half * 0.6) * 0.5, mark.closed ?? false)), { flowSpeed: 0.1, waveIntensity: 0.12, ...spec }, { level: 0, span: mark.width, streams: true, lifts: false }, where)); }
  }
}
const places = new Map();
const placeWaters = (place) => { let its = places.get(place); if (!its) places.set(place, (its = new Waters(place))); return its; };
const lower = new THREE.Vector3(), back = new THREE.Matrix4();
function findUnder() {
  under.on = false;
  if (inAir(...main.eye)) return;
  const [x, y, z] = main.eye, ground = desk.world.lots?.get(desk.place)?.ground, level = ground?.kind === "heightmap" && seesWater() ? ground.waterAt(x, z) : null;
  let spec = null, top = 0;
  if (level !== null && level > y) { top = level; spec = {}; for (const mark of ground.ready().marks) if (mark.water?.(x, z, y) === level) spec = liquidOf(mark.mark.liquid); }
  for (const [num, sheet] of sheets) {
    const { row } = sheet, its = shown[num];
    if (!row.alive || (row.data.material?.kind !== "water" && !row.data.material?.underwater)) { sheets.delete(num); floors.delete(num); continue; }
    if (row.place !== desk.place || !its || its.isHidden) continue;
    const box = its.box?.();
    if (!box) continue;
    lower.set(x, y, z).applyMatrix4(back.copy(its.matrix).invert());
    if (lower.x < box.min[0] || lower.x > box.max[0] || lower.z < box.min[2] || lower.z > box.max[2] || lower.y > box.max[1]) continue;
    lower.y = box.max[1]; lower.applyMatrix4(its.matrix);
    if (lower.y - y > (row.data.material.underwater?.depth ?? 100) || lower.y <= y) continue;
    if (row.data.material.underwater?.depth === undefined && its.matrix.elements[5] > 0.99 * Math.hypot(its.matrix.elements[4], its.matrix.elements[5], its.matrix.elements[6]) && hasFloor(row, lower.y, x, y, z)) continue;
    spec = row.data.material; top = lower.y;
  }
  const its = spec?.underwater ?? {};
  under.on = spec !== null && its.enabled !== false;
  if (!under.on) return;
  const [r, g, b] = readColour(its.color ?? spec.color ?? DEFAULTS.color), dim = its.color ? 1 : 0.4;
  under.level = top; under.colour[0] = r * dim; under.colour[1] = g * dim; under.colour[2] = b * dim; under.visibility = its.visibility ?? 18; under.scatter = its.scatter ?? 0.8; under.distortion = its.distortion ?? 1;
  const bright = (c) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2], sky = 0.2126 * more[36] + 0.7152 * more[37] + 0.0722 * more[38];
  under.light = (bright(sun.colour) / Math.PI) * Math.max(0, sun.to[1]) * 0.7 + bright(air.sky) + bright(air.ambient) + sky * air.surround;
}
const seesWater = () => { const its = places.get(desk.place); return Boolean(its && (its.sea.length || its.pools.length || its.ponds.size)); };
export const levelAt = (x, z) => { const ground = desk.world.lots?.get(desk.place)?.ground; return ground?.kind === "heightmap" && seesWater() ? ground.waterAt(x, z) : null; };

function stampWakes(moved) {
  if (!wakes.wants || !(seesWater() || sheets.size)) return;
  const { drawnFeet } = desk.world.columns;
  for (const row of moved) {
    if (row.kind === "place" || row.kind === "camera" || row.place !== desk.place || !row.alive) continue;
    const x = drawnFeet[3 * row.num], y = drawnFeet[3 * row.num + 1], z = drawnFeet[3 * row.num + 2], was = wakes.last.get(row.num);
    if (Math.abs(x - main.eye[0]) > WAKE_WIDE / 2 || Math.abs(z - main.eye[2]) > WAKE_WIDE / 2) { wakes.last.delete(row.num); continue; }
    if (!was) { wakes.last.set(row.num, [x, z]); continue; }
    const far = Math.hypot(x - was[0], z - was[1]);
    if (far < 0.03) continue;
    was[0] = x; was[1] = z;
    if (far > 4 || wakes.count >= STAMPS) continue;
    let level = levelAt(x, z);
    for (const { row: sheet } of sheets.values()) { const its = shown[sheet.num], box = its?.box?.(); if (!box || sheet === row) continue; lower.set(x, y, z).applyMatrix4(back.copy(its.matrix).invert()); if (lower.x < box.min[0] || lower.x > box.max[0] || lower.z < box.min[2] || lower.z > box.max[2]) continue; lower.y = box.max[1]; level = lower.applyMatrix4(its.matrix).y; }
    const box = shown[row.num]?.box?.(), high = box ? box.max[1] - box.min[1] : 1.8, wide = box ? Math.min(3, Math.max(0.25, (box.max[0] - box.min[0] + box.max[2] - box.min[2]) / 4)) : 0.4;
    if (level === null || y > level + 0.05 || y + high < level - 0.2) continue;
    wakes.stamps.set([x, z, wide, Math.min(1, far * 4)], 4 * wakes.count++);
  }
  if (wakes.count) wakes.left = wakes.seconds;
}
function drawWakes() {
  if (!(wakes.left > 0)) return;
  if (!wakes.now) { const facts = { wide: WAKE, high: WAKE, format: MAIN_FORMAT }; wakes.now = new Texture(facts); wakes.next = new Texture(facts); wakes.buffer = new Buffer(wakes.stamps.byteLength); wakes.hold.userData.gpu = wakes.now; }
  wakes.program ??= screenProgram(WAKE_STATE, WAKES, "the wakes on water");
  if (!wakes.program.ready) return;
  wakes.group ||= makeGroup(wakes.program, [viewRow(0, wakes.now), bufferRow(1, wakes.buffer)]);
  if (wakes.count) wakes.buffer.write(0, wakes.stamps);
  const texel = WAKE_WIDE / WAKE, x = Math.round(main.eye[0] / texel) * texel, z = Math.round(main.eye[2] / texel) * texel, { value } = wakes.middle, dt = Math.min(desk.dt, 0.05), keep = Math.exp((-3 * dt) / wakes.seconds);
  drawPass({ own: slotOf([Math.round((x - value.x) / texel), Math.round((z - value.y) / texel), keep, keep, x, z, wakes.count]), colours: [{ id: wakes.next.id }], items: [plain(wakes.program, wakes.group)] });
  desk.engine.draw_copy(false, wakes.next.id, wakes.now.id);
  value.set(x, z); wakes.count = 0;
}

export async function install() {
  ({ dressOf } = await import("./dress.mjs"));
  wakes.now = null;
  watchers.push((row, path) => { if (row.data.air === true) AIRS.add(row); else if (path === "air") AIRS.delete(row); if (row.kind === "place" && path.startsWith("terrain")) { const its = places.get(row.id); if (its) its.terrain = null; } });
  return {
    enter(place, old) { if (old) { places.get(old)?.drop(); places.delete(old); } placeWaters(place); wakes.last.clear(); wakes.left = 0; wakes.middle.value.set(1e6, 1e6); },
    before(dt, alpha, budget) {
      if (!desk.place) return;
      placeWaters(desk.place).look(budget);
      for (const pool of placeWaters(desk.place).sea) { const x = Math.round(main.eye[0] / 3) * 3, z = Math.round(main.eye[2] / 3) * 3; if (x !== pool.x || z !== pool.z) pool.put(x, pool.level, z); }
      findUnder();
      if (wakes.left > 0) { wakes.left -= dt; if (wakes.left <= 0) wakes.middle.value.set(1e6, 1e6); }
    },
    batch({ moved, spawned }) { for (const its of spawned ?? []) if (its.data.air === true) AIRS.add(its); stampWakes(moved); },
    compute() { drawWakes(); },
    end() { for (const its of places.values()) its.drop(); places.clear(); sheets.clear(); floors.clear(); AIRS.clear(); },
  };
}
