import * as THREE from "./three.mjs";
import { desk, tell, dropId } from "./desk.mjs";
import { Buffer, makeProgram, makeGroup, bufferRow, viewRow, plain } from "./gpu.mjs";
import { COMMON, SCENE, LIGHTS } from "./words.mjs";
import { shared, Kind, Look, readColour } from "./materials.mjs";
import { Things, UNCULLED } from "./things.mjs";
import { Mesh } from "./meshes.mjs";
import { Painted } from "./painted.mjs";
import { main, Matrix4, Vector3, Quaternion } from "./view.mjs";
import { paint } from "./frame.mjs";
import { shown } from "./rows.mjs";
import { pictureOf } from "./pictures.mjs";
import { scriptPicture } from "./sprites.mjs";
import { Writer } from "./panels.mjs";
import { isForMe, BINDS, sceneRows, OVER, tintColour, tintAlpha } from "./fx.mjs";

const { TSL } = THREE, RAD = Math.PI / 180, TAU = 2 * Math.PI;
const idOf = (given) => given?.id ?? given, three = (p, or = 0) => (p ? [p.x ?? p[0] ?? or, p.y ?? p[1] ?? or, p.z ?? p[2] ?? or] : [or, or, or]);
const rowOf = (target) => { const row = desk.world.row?.(idOf(target)); return row && shown[row.num] ? row : null; };
const calm = () => desk.page?.settings?.reduceMotion === true, dim = () => desk.page?.settings?.reduceFlashing === true;
const clamp01 = (v) => Math.max(0, Math.min(1, v));

const WHERE = "fn metres_at(at: vec2f) -> f32 { let d = textureLoad(deep, vec2i(at), 0); if (camera.flags.w > 0.0) { return camera.range.x + (1.0 - d) * (camera.range.y - camera.range.x); } return camera.projection[3].z / max(d + camera.projection[2].z, 1e-7); }\nfn place_at(at: vec2f) -> vec3f { let d = textureLoad(deep, vec2i(at), 0); let v = camera.unprojection * vec4f(at.x * camera.size.z * 2.0 - 1.0, 1.0 - at.y * camera.size.w * 2.0, d, 1.0); return (camera.world * vec4f(v.xyz / v.w, 1.0)).xyz; }";
const DECALS = [WHERE, "struct Decal { right: vec4f, up: vec4f, out_: vec4f, at: vec4f, tint: vec4f }", "@group(1) @binding(10) var<storage, read> decals: array<Decal>;", "@group(1) @binding(11) var picture: texture_2d<f32>;", "struct Seen { @builtin(position) clip: vec4f, @location(0) @interpolate(flat, either) n: u32 }",
  "@vertex fn vertex_(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Seen { let face = i / 6u; let k = i % 6u; let s = select(-0.5, 0.5, k == 1u || k == 2u || k == 4u); let t = select(-0.5, 0.5, k == 2u || k == 4u || k == 5u); let side = select(-0.5, 0.5, face % 2u == 0u); let q = vec2f(select(t, s, face % 2u == 0u), select(s, t, face % 2u == 0u)); var c = vec3f(q.x, q.y, side); if (face / 2u == 1u) { c = vec3f(side, q.x, q.y); } else if (face / 2u == 2u) { c = vec3f(q.y, side, q.x); } let d = decals[n]; var o: Seen; o.clip = camera.clip * vec4f(d.at.xyz + d.right.xyz * c.x + d.up.xyz * c.y + d.out_.xyz * c.z, 1.0); o.n = n; return o; }",
  "@fragment fn fragment_(s: Seen) -> @location(0) vec4f { let d = decals[s.n]; let p = place_at(s.clip.xy); let dx = dpdx(p); let dy = dpdy(p); let off = p - d.at.xyz; let c = vec3f(dot(off, d.right.xyz) / dot(d.right.xyz, d.right.xyz), dot(off, d.up.xyz) / dot(d.up.xyz, d.up.xyz), dot(off, d.out_.xyz) / dot(d.out_.xyz, d.out_.xyz)); var n = cross(dy, dx); n = n / max(length(n), 1e-9); if (dot(n, camera.eye.xyz - p) < 0.0) { n = -n; } let facing = dot(n, normalize(d.out_.xyz)); let wide = vec2f(length(d.right.xyz), length(d.up.xyz)); let texels = vec2f(textureDimensions(picture)); let step_ = metres_at(s.clip.xy) * 2.0 / (camera.projection[1].y * camera.size.y); let level = max(0.0, log2(max(texels.x / wide.x, texels.y / wide.y) * select(step_, 2.0 / (camera.projection[1].y * camera.size.y), camera.flags.w > 0.0))); let got = textureSampleLevel(picture, smooth_clamp, c.xy + 0.5, level); let a = got.a * d.tint.a * smoothstep(0.1, 0.35, facing) * smoothstep(0.5, 0.35, abs(c.z)); if (any(abs(c) > vec3f(0.5)) || a < 0.004) { discard; } let lit = shaded(Surface(got.rgb * d.tint.rgb, normalize(d.out_.xyz), select(normalize(camera.eye.xyz - p), -camera.ahead.xyz, camera.flags.w > 0.0), p, 0.9, 0.0, 1.0), 1.0); return vec4f(fogged(lit, p) * a, a); }"].join("\n");
const SWINGS = ["struct Swing { at: vec4f, right: vec4f, ahead: vec4f, facts: vec4f, edge: vec4f, one: vec4f, two: vec4f, three_: vec4f, more: vec4f, away: vec4f }", "@group(1) @binding(10) var<storage, read> swings: array<Swing>;", "struct Seen { @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat, either) n: u32 }",
  "fn swell(p: vec2f) -> f32 { let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f); let h = fract(sin(vec4f(dot(i, vec2f(127.1, 311.7)), dot(i + vec2f(1.0, 0.0), vec2f(127.1, 311.7)), dot(i + vec2f(0.0, 1.0), vec2f(127.1, 311.7)), dot(i + 1.0, vec2f(127.1, 311.7)))) * 43758.5453); return mix(mix(h.x, h.y, u.x), mix(h.z, h.w, u.x), u.y); }",
  "@vertex fn vertex_(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Seen { let c = vec2f(f32(i == 1u || i == 2u || i == 4u) * 2.0 - 1.0, f32(i == 2u || i == 4u || i == 5u) * 2.0 - 1.0) * swings[n].away.w; let g = swings[n]; var o: Seen; o.clip = camera.clip * vec4f(g.at.xyz + (g.right.xyz * c.x + g.ahead.xyz * c.y) * g.at.w, 1.0); o.uv = c; o.n = n; return o; }",
  "@fragment fn fragment_(s: Seen) -> @location(0) vec4f { let g = swings[s.n]; let r = length(s.uv); let half_ = g.right.w; let turn = atan2(s.uv.x, s.uv.y); let along = (turn + half_) / (2.0 * half_); let head = g.facts.x * 1.15; let behind_ = head - along; let tail = clamp(1.0 - behind_ / g.ahead.w, 0.0, 1.0); let grow = mix(1.0, clamp(along, 0.0, 1.0), g.facts.w); let taper = sin(3.14159 * clamp(along, 0.0, 1.0)); let wide = g.facts.y * grow * mix(1.0, taper, g.more.y); let inner = 1.0 - wide; let across = (r - inner) / max(wide, 1e-3); let is_on = step(0.0, along) * step(along, 1.0) * step(0.0, behind_);",
  "var body = is_on * tail * smoothstep(0.0, 0.25, across) * step(across, 1.0); let grain = swell(vec2f(along * 14.0 - g.more.z * 6.0, across * 3.0)); if (g.more.x > 0.0) { body *= smoothstep(g.more.x - 0.2, g.more.x + 0.25, grain + tail * 0.35); } let rim = is_on * tail * exp(-abs(1.0 - across) * 14.0) * g.edge.a; let glow = is_on * tail * g.facts.z * exp(-max(r - 1.0, 0.0) * 12.0) * step(1.0, r) * 0.35; let halo = is_on * tail * g.away.x * exp(-abs(r - 1.0 - g.away.z) / max(g.away.y, 0.01)) * step(1.0, r) * smoothstep(g.away.w, g.away.w * 0.8, r);",
  "let col = mix(mix(g.three_, g.two, smoothstep(0.0, 0.55, across)), g.one, smoothstep(0.55, 1.0, across)); let a = clamp(body * col.a * g.more.w, 0.0, 1.0); let light = col.rgb * a * (1.0 + g.facts.z) + g.edge.rgb * (rim * (1.0 + 2.0 * g.facts.z) + glow + halo) * g.more.w; if (a + rim + glow + halo < 0.003) { discard; } return vec4f(light, a); }"].join("\n");
const RINGS = [WHERE, "struct Ring { at: vec4f, facts: vec4f }", "@group(1) @binding(10) var<storage, read> rings: array<Ring>;", "struct Seen { @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat, either) n: u32, @location(2) away: f32 }",
  "@vertex fn vertex_(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Seen { let c = vec2f(f32(i == 1u || i == 2u || i == 4u) * 2.0 - 1.0, f32(i == 2u || i == 4u || i == 5u) * 2.0 - 1.0); let g = rings[n]; let p = g.at.xyz + (camera.world[0].xyz * c.x + camera.world[1].xyz * c.y) * g.at.w; var o: Seen; o.clip = camera.clip * vec4f(p, 1.0); o.uv = c; o.n = n; o.away = dot(p - camera.eye.xyz, camera.ahead.xyz); return o; }",
  "@fragment fn fragment_(s: Seen) -> @location(0) vec4f { let g = rings[s.n]; let r = length(s.uv); let wide = max(g.facts.y * 0.35, 0.01); let q = (r - g.facts.x * (1.0 - wide)) / wide; let ring = max(0.0, 1.0 - q * q); let fade = g.facts.w * smoothstep(1.0, 0.97, r); let a = ring * fade; if (a < 0.004) { discard; } let way = s.uv / max(r, 1e-4); let at = s.clip.xy * camera.size.zw - vec2f(way.x * camera.size.y * camera.size.z, -way.y) * a * g.facts.z * 0.06; let c = textureSampleLevel(behind, smooth_clamp, clamp(at, vec2f(0.001), vec2f(0.999)), 0.0).rgb * (1.0 + 0.25 * a * g.facts.z); let seen_ = clamp(a * 4.0, 0.0, 1.0); return vec4f(c * seen_, seen_); }"].join("\n");
const stateOf = (extra, depth, cull) => [...BINDS, "bind 1 10 3 read", ...extra, "target rgba16float 15 " + OVER, "depth depth32float 0 " + depth + " 0 0 0", "shape triangle-list 0 ccw " + cull, "vertex vertex_", "fragment fragment_"].join("\n");
export const SHADERS = { decal: [stateOf(["bind 1 11 2 texture f32 2d"], "always", "front"), [COMMON, SCENE, LIGHTS, DECALS].join("\n")], slash: [stateOf([], "greater-equal", "none"), [COMMON, SCENE, LIGHTS, SWINGS].join("\n")], shockwave: [stateOf([], "greater-equal", "none"), [COMMON, SCENE, LIGHTS, RINGS].join("\n")] };

class Pile {
  constructor(name, wide, corners) { this.name = name; this.wide = wide; this.corners = corners; this.raw = new Float32Array(16 * wide); this.count = 0; this.buffer = null; this.group = 0; this.sign = ""; }
  clear() { this.count = 0; }
  take() { if ((this.count + 1) * this.wide > this.raw.length) { const more = new Float32Array(this.raw.length * 2); more.set(this.raw); this.raw = more; } return this.wide * this.count++; }
  item(picture = null) {
    if (!this.count || (picture && !picture.id)) return null;
    const program = makeProgram(...SHADERS[this.name], this.name);
    this.buffer ??= new Buffer(this.raw.byteLength); this.buffer.room(this.raw.byteLength); this.buffer.write(0, this.raw.subarray(0, this.count * this.wide));
    if (!program.ready) return null;
    const sign = shared.gen + "," + this.buffer.gen + "," + (picture?.gen ?? 0);
    if (sign !== this.sign) { this.sign = sign; const rows = [...sceneRows(), bufferRow(10, this.buffer)]; if (picture) rows.push(viewRow(11, picture)); this.group = makeGroup(program, rows, this.group || undefined); }
    return plain(program, this.group, this.corners, this.count);
  }
  drop() { this.buffer?.drop(); dropId("group", this.group); }
}

const turn = new Quaternion(), tilt = new Quaternion(), v = new Vector3(), w = new Vector3(), spareM = new Matrix4(), axisX = new Vector3(1, 0, 0), axisY = new Vector3(0, 1, 0), axisZ = new Vector3(0, 0, 1);
const placeOf = new Vector3(), sizeOf = new Vector3(), turnOf = (matrix, out) => { matrix.decompose(placeOf, out, sizeOf); return out; };
class Rider {
  constructor(event, position) { this.place = event.place ?? event.placeId ?? desk.place; this.at = three(position); this.on = null; const { attachTo } = event.payload; if (attachTo) { const row = rowOf(attachTo); if (row) { this.on = row; this.local = new Matrix4().copy(shown[row.num].matrix).invert(); this.home = new Vector3(...this.at).applyMatrix4(this.local); this.then = turnOf(shown[row.num].matrix, new Quaternion()).invert(); } } }
  carry(out) { return this.on ? turnOf(shown[this.on.num].matrix, out).multiply(this.then) : out.identity(); }
  settle() { if (!this.on) return true; const its = shown[this.on.num]; if (!this.on.alive || !its) return false; v.copy(this.home).applyMatrix4(its.matrix); this.at[0] = v.x; this.at[1] = v.y; this.at[2] = v.z; return true; }
}

const decals = new Set(), piles = new Map(), MOST_DECALS = { low: 64, medium: 160, high: 320, ultra: 320 };
const pairs = (given) => { const wide = (one) => (Array.isArray(one) ? one : [one, one]); return Array.isArray(given) ? [wide(given[0]), wide(given[1])] : [wide(given), wide(given)]; };
const decalPicture = (name, said) => (/\.m?js($|[?#])/.test(name) ? scriptPicture(name, said) : pictureOf(name, { srgb: true, where: said }));
let decalReads = false;
function dropDecal(its) { decals.delete(its); const pile = piles.get(its.name); its.picture.drop(); if (--pile.users === 0) { pile.drop(); piles.delete(its.name); } if (!decals.size && decalReads) { decalReads = false; paint.reads--; } }
function addDecal(event) {
  const { payload } = event;
  if (!payload.texture || !payload.position) throw new Error("a decal needs a position, a normal and a texture");
  const its = new Rider(event, payload.position), n = three(payload.normal ?? [0, 1, 0]), life = payload.lifetime ?? 30, spin = payload.rotation ?? (event.tick ?? 0) * 137.5 + String(event.id).length * 61;
  Object.assign(its, { name: payload.texture, normal: new Vector3(...n).normalize(), size: pairs(payload.size ?? 0.5), life, fade: Math.min(payload.fade ?? 2, life), opacity: Array.isArray(payload.opacity) ? payload.opacity : [payload.opacity ?? 1, payload.opacity ?? 1], tint: readColour(payload.color ?? null), spin: Array.isArray(spin) ? spin : [spin, spin], age: 0, picture: decalPicture(payload.texture, "decal from " + (event.sourceId ?? "a script")) });
  if (its.on) its.normalAt = its.normal.clone().transformDirection(its.local);
  let pile = piles.get(its.name);
  if (!pile) { piles.set(its.name, (pile = new Pile("decal", 20, 36))); pile.users = 0; }
  pile.users++; decals.add(its);
  if (!decalReads) { decalReads = true; paint.reads++; }
  if (decals.size > (MOST_DECALS[desk.quality] ?? 320)) dropDecal(decals.values().next().value);
}
function moveDecals(dt) {
  for (const pile of piles.values()) { pile.clear(); pile.picture = null; }
  for (const its of decals) {
    its.age += dt;
    if (its.age >= its.life || !its.settle()) { dropDecal(its); continue; }
    if (its.place !== desk.place || !its.picture.texture) continue;
    if (its.on) its.normal.copy(its.normalAt).transformDirection(shown[its.on.num].matrix);
    const t = Number.isFinite(its.life) ? its.age / its.life : 0, wide = its.size[0][0] + (its.size[1][0] - its.size[0][0]) * t, high = its.size[0][1] + (its.size[1][1] - its.size[0][1]) * t, spin = (its.spin[0] + (its.spin[1] - its.spin[0]) * t) * RAD, solid = (its.opacity[0] + (its.opacity[1] - its.opacity[0]) * t) * (its.fade > 0 ? clamp01((its.life - its.age) / its.fade) : 1), n = its.normal, pile = piles.get(its.name);
    v.copy(Math.abs(n.y) > 0.95 ? axisZ : axisY); if (Math.abs(n.y) > 0.95) v.negate();
    w.crossVectors(v, n).normalize(); v.crossVectors(n, w); w.applyAxisAngle(n, spin); v.applyAxisAngle(n, spin);
    const o = pile.take(), { raw } = pile, thick = Math.max(0.12, Math.min(1, Math.max(wide, high) * 0.6)), { tint } = its;
    raw[o] = w.x * wide; raw[o + 1] = w.y * wide; raw[o + 2] = w.z * wide; raw[o + 4] = v.x * high; raw[o + 5] = v.y * high; raw[o + 6] = v.z * high; raw[o + 8] = n.x * thick; raw[o + 9] = n.y * thick; raw[o + 10] = n.z * thick; raw[o + 12] = its.at[0]; raw[o + 13] = its.at[1]; raw[o + 14] = its.at[2]; raw[o + 16] = tint[0]; raw[o + 17] = tint[1]; raw[o + 18] = tint[2]; raw[o + 19] = tint[3] * solid;
    pile.picture = its.picture.texture;
  }
}

const slashes = new Set();
export const swings = new Pile("slash", 40, 6);
const SHAPE = { tightUniform: [75, 0.16, 0, 0], broadUniform: [80, 0.34, 0, 0], tightWidening: [75, 0.2, 1, 0], broadWidening: [80, 0.42, 1, 0], crescent: [70, 0.36, 0, 1], longCrescent: [115, 0.3, 0, 1], circle: [180, 0.22, 0, 0] }, GLOW = { none: 0, light: 0.4, medium: 1, intense: 2.2, max: 4 }, TIMING = { quick: 0.16, standard: 0.28, slow: 0.45, verySlow: 0.8 }, NOISE = { none: [0, 0], forward: [0.35, 1], backward: [0.35, -1], stableDissolve: [0.4, 0] };
const oneOf = (table, name, or, what) => { const its = table[name ?? or]; if (its === undefined) throw new Error("a slash's " + what + " is " + Object.keys(table).join(", ") + ", not '" + name + "'"); return its; };
function addSlash(event) {
  const { payload: p } = event, its = new Rider(event, p.position), shape = oneOf(SHAPE, p.shape, "broadWidening", "shape"), noise = oneOf(NOISE, p.noise, "none", "noise"), colour = (name, or) => { const c = [...readColour(p[name] ?? or)]; c[3] = p[name.replace(/Color$/, "") + "Alpha"] ?? c[3]; return c; }, caller = rowOf(event.sourceId), e = caller && shown[caller.num].matrix.elements, yaw = p.rotation?.yaw ?? (e ? Math.atan2(e[8], e[10]) / RAD : 0);
  Object.assign(its, { size: p.size ?? 2, shape, noise, glow: oneOf(GLOW, p.glow, "medium", "glow"), last: oneOf(TIMING, p.timing, "standard", "timing"), wide: shape[1] * (p.body === undefined ? 1 : Math.max(0.05, p.body)), rim: p.edge ?? 1, fade: p.fade ?? 1, edge: colour("edgeColor", "#ffffff"), one: colour("bodyColor1", "#e8f4ff"), two: colour("bodyColor2", p.bodyColor1 ?? "#9fd0ff"), three: colour("bodyColor3", p.bodyColor2 ?? p.bodyColor1 ?? "#3f78d8"), turn: [yaw, p.rotation?.pitch ?? 0, p.rotation?.roll ?? 0], spin: [p.rotationVelocity?.yaw ?? 0, p.rotationVelocity?.pitch ?? 0, p.rotationVelocity?.roll ?? 0], pace: three(p.velocity), grow: p.scaleVelocity ?? 0, outward: p.outwardGlow ?? 0, outWide: Math.max(0.01, p.outwardGlowWidth ?? 0.25), outPace: p.outwardGlowSpeed ?? 0, age: 0 });
  slashes.add(its);
}
const carried = new Quaternion(), blown = new Vector3();
function moveSlashes(dt) {
  swings.clear();
  for (const its of slashes) {
    its.age += dt;
    const long = its.last * 1.9;
    if (its.age >= long || !its.settle()) { slashes.delete(its); continue; }
    if (its.place !== desk.place) continue;
    const t = its.age, swung = clamp01(t / its.last), eased = 1 - (1 - swung) ** 2, left = clamp01((long - t) / (long - its.last) / Math.max(0.05, its.fade)), size = Math.max(0.01, its.size + its.grow * t), yaw = (its.turn[0] + its.spin[0] * t) * RAD, pitch = (its.turn[1] + its.spin[1] * t) * RAD, roll = (its.turn[2] + its.spin[2] * t) * RAD;
    its.carry(carried); blown.set(its.pace[0] * t, its.pace[1] * t, its.pace[2] * t).applyQuaternion(carried);
    turn.copy(carried).multiply(tilt.setFromAxisAngle(axisY, yaw)).multiply(tilt.setFromAxisAngle(axisX, pitch)).multiply(tilt.setFromAxisAngle(axisZ, roll));
    v.set(1, 0, 0).applyQuaternion(turn); w.set(0, 0, -1).applyQuaternion(turn);
    const o = swings.take(), { raw } = swings, far = its.outPace * t;
    raw[o] = its.at[0] + blown.x; raw[o + 1] = its.at[1] + blown.y; raw[o + 2] = its.at[2] + blown.z; raw[o + 3] = size / 2; raw[o + 4] = v.x; raw[o + 5] = v.y; raw[o + 6] = v.z; raw[o + 7] = its.shape[0] * RAD; raw[o + 8] = w.x; raw[o + 9] = w.y; raw[o + 10] = w.z; raw[o + 11] = 0.75 + swung * 0.4; raw[o + 12] = eased * (its.shape[3] ? 1.05 : 1); raw[o + 13] = Math.min(0.95, its.wide); raw[o + 14] = its.glow; raw[o + 15] = its.shape[2];
    raw.set(its.edge, o + 16); raw[o + 19] *= its.rim; raw.set(its.one, o + 20); raw.set(its.two, o + 24); raw.set(its.three, o + 28);
    raw[o + 32] = its.noise[0] ? its.noise[0] + (1 - left) * 0.5 : 0; raw[o + 33] = its.shape[3]; raw[o + 34] = its.noise[1] * t; raw[o + 35] = left; raw[o + 36] = its.outward; raw[o + 37] = its.outWide; raw[o + 38] = far; raw[o + 39] = its.outward > 0 ? Math.max(1.25, 1 + Math.max(0, far) + 4 * its.outWide) : 1.25;
  }
}

const waves = new Set(), rings = new Pile("shockwave", 8, 6);
let waveReads = false;
function addWave(event) {
  const { payload: p } = event, its = new Rider(event, p.position), speed = p.speed ?? 0.5;
  if (!speed) throw new Error("a shockwave needs a speed that is not zero");
  if (calm()) return;
  Object.assign(its, { speed, thick: p.thickness ?? 0.5, power: p.intensity ?? 0.5, soft: p.edgeFade ?? 0.5, reach: (p.scale ?? 1) / 2, easing: p.easing ?? "linear", age: 0, flat: { radius: 0.05, strength: 0, below: 1 } });
  waves.add(its);
}
export const pressWaves = (place, push) => { for (const its of waves) if (its.place === place && its.age > 0 && its.flat.strength > 0) push(its.at[0], its.at[1], its.at[2], its.flat); };
function moveWaves(dt) {
  rings.clear();
  for (const its of waves) {
    its.age += dt;
    const t = its.age * Math.abs(its.speed) * 2;
    if (t >= 1 || !its.settle()) { waves.delete(its); continue; }
    if (its.place !== desk.place) continue;
    const eased = its.easing === "easeOut" ? 1 - (1 - t) ** 2 : its.easing === "easeIn" ? t * t : t, o = rings.take(), { raw } = rings;
    raw[o] = its.at[0]; raw[o + 1] = its.at[1]; raw[o + 2] = its.at[2]; raw[o + 3] = its.reach; raw[o + 4] = its.speed < 0 ? 1 - eased : eased; raw[o + 5] = its.thick; raw[o + 6] = its.power * 2; raw[o + 7] = clamp01((1 - t) / Math.max(0.02, its.soft));
    its.flat.radius = Math.max(0.05, raw[o + 4] * its.reach); its.flat.strength = Math.min(1, its.power * 2) * raw[o + 7]; its.flat.below = Math.max(1, its.reach);
  }
  if (rings.count > 0 !== waveReads) { waveReads = !waveReads; paint.reads += waveReads ? 1 : -1; }
}

const numbers = new Set(), RED = [1, 0.1, 0.06, 1], WHITE = [1, 1, 1, 1], GOLD = [1, 0.55, 0.05, 1];
let writer = null;
function addNumber(event) {
  const { payload: p } = event, its = new Rider(event, p.position), text = p.text ?? (typeof p.value === "number" ? String(Math.round(p.value * 100) / 100) : p.value);
  if (text === undefined || text === null) throw new Error("a damageNumber needs a value or a text");
  Object.assign(its, { text: String(text), tint: p.color ? readColour(p.color) : p.crit ? GOLD : p.value < 0 ? RED : WHITE, isCrit: p.crit === true, size: p.size ?? 1, life: Math.max(0.1, p.lifetime ?? 1.5), age: 0, lean: (((event.tick ?? 0) * 0.618 + numbers.size * 0.37) % 1) - 0.5 });
  numbers.add(its);
  if (numbers.size > 200) numbers.delete(numbers.values().next().value);
}
function moveNumbers(dt) {
  if (!numbers.size) { writer?.clear(); return; }
  writer ??= new Writer(); writer.clear();
  for (const its of numbers) {
    its.age += dt;
    if (its.age >= its.life || !its.settle()) { numbers.delete(its); continue; }
    if (its.place !== desk.place) continue;
    const t = its.age / its.life, pop = its.age < 0.12 ? 0.6 + (its.age / 0.12) * 0.7 : 1 + 0.3 * Math.max(0, 1 - (its.age - 0.12) / 0.12), rise = calm() ? 0.3 : 0.9 * (1 - (1 - t) ** 2), high = 0.32 * its.size * (its.isCrit ? 1.5 : 1) * (calm() ? 1 : pop), m = main.world.elements, side = calm() ? 0 : its.lean * 0.6 * t;
    writer.write(its.text + (its.isCrit ? "!" : ""), its.at[0] + m[0] * side, its.at[1] + rise * its.size, its.at[2] + m[2] * side, high, its.tint[0], its.tint[1], its.tint[2], its.tint[3] * clamp01((1 - t) * 3));
  }
}

export const thingsOf = (its) => { const out = []; for (const part of its?.parts.values() ?? []) { if (part.flash) continue; if (part.things instanceof Things) out.push(part.things); for (const piece of part.pieces ?? []) if (piece.things instanceof Things) out.push(piece.things); } return out; };
const flashes = new Map(), wears = [];
function wearFor() {
  let its = wears.find((one) => !one.isWorn);
  if (!its) { const m = new Painted(), node = TSL.uniform(new THREE.Vector4()); m.unlit = true; m.fog = false; m.transparent = true; m.colorNode = node.xyz; m.opacityNode = node.w; its = { node, look: new Look(new Kind("flash " + wears.length, { material: m, phase: "glass", shades: false, blend: "normal", write: false, bias: [-4, -1], order: 50, where: "a flash" })), isWorn: false }; wears.push(its); }
  its.isWorn = true;
  return its;
}
function endFlash(num) { const its = flashes.get(num); if (!its) return; for (const twin of its.twins) twin.drop(); for (const part of its.parts) part.flash(0, 0, 0, 0); its.wear.isWorn = false; flashes.delete(num); }
function addFlash(event) {
  const { payload: p } = event, row = rowOf(p.target);
  if (!row) return;
  endFlash(row.num);
  const wear = wearFor(), [r, g, b] = readColour(p.color ?? "#ffffff"), twins = [];
  for (const from of thingsOf(shown[row.num])) { const mesh = from.set?.mesh; if (!mesh) continue; const things = new Things(1); things.block(0, from.at - things.at, from.count); things.flag(UNCULLED, true); things.wear(mesh, wear.look, { place: row.place, slot: from.set.slot }); twins.push(things); }
  flashes.set(row.num, { row, wear, twins, parts: [...shown[row.num].parts.values()].filter((part) => part.flash), colour: [r, g, b], life: Math.max(0.02, p.duration ?? 0.1), power: clamp01(p.intensity ?? 0.9) * (dim() ? 0.35 : 1), age: 0 });
}
function moveFlashes(dt) { for (const [num, its] of flashes) { its.age += dt; if (its.age >= its.life || !its.row.alive) { endFlash(num); continue; } const { value } = its.wear.node; const share = its.power * (1 - (its.age / its.life) ** 2); value.set(its.colour[0], its.colour[1], its.colour[2], share); for (const part of its.parts) part.flash(its.colour[0], its.colour[1], its.colour[2], share); for (const twin of its.twins) twin.stir(); } }

const bent = new Map();
function addBend(event, name) { const { payload: p } = event, row = rowOf(p.target); if (!row || (name === "shake" && calm())) return; let its = bent.get(row.num); if (!its) bent.set(row.num, (its = { row, squash: null, shake: null })); its[name] = name === "squash" ? { axis: "xyz".indexOf(p.axis ?? "y"), power: clamp01(p.intensity ?? 0.3), life: Math.max(0.02, p.duration ?? 0.15), age: 0 } : { power: p.intensity ?? 0.1, life: Math.max(0.02, p.duration ?? 0.2), age: 0 }; }
export const squashed = (axis, power, t) => { const by = power * Math.sin(Math.PI * clamp01(t)), out = [1 + by * 0.5, 1 + by * 0.5, 1 + by * 0.5]; out[axis] = 1 - by * 0.95; return out; };
function moveBends(dt) {
  for (const [num, its] of bent) {
    const one = shown[num], { squash, shake } = its;
    if (!one || one.row !== its.row) { bent.delete(num); continue; }
    if (!one.isUp) continue;
    one.lay();
    if (squash && (squash.age += dt) >= squash.life) its.squash = null;
    if (shake && (shake.age += dt) >= shake.life) its.shake = null;
    if (!its.squash && !its.shake) { bent.delete(num); one.settle(); continue; }
    if (its.squash) one.matrix.scale(v.set(...squashed(squash.axis, squash.power, squash.age / squash.life)));
    if (its.shake) { const left = shake.power * (1 - shake.age / shake.life), t = shake.age * 50, e = one.matrix.elements; e[12] += Math.sin(t * 1.1 + num) * left; e[13] += Math.sin(t * 1.37 + 2) * left * 0.6; e[14] += Math.cos(t * 0.93 + num) * left; }
    for (const part of one.parts.values()) part.place?.(one);
    for (const child of one.row.children) shown[child.num]?.settle();
  }
}

const jolts = [], eye = new Vector3(), look = new Quaternion();
export const punchAt = (t) => (t < 0.036 ? t / 0.036 : t < 0.18 ? (1 - (t - 0.036) / 0.144) ** 2 : 0);
function moveCamera(dt) {
  if (!jolts.length) return;
  let shake = 0; v.set(0, 0, 0);
  for (let i = jolts.length - 1; i >= 0; i--) { const its = jolts[i]; its.age += dt; if (its.age >= its.life) { jolts.splice(i, 1); continue; } if (its.way) v.addScaledVector(its.way, punchAt(its.age) * its.power * 0.12); else shake = Math.max(shake, its.power * (1 - its.age / its.life)); }
  const { view } = desk.world;
  if (!view || calm()) return;
  look.fromArray(view.quaternion);
  let roll = 0;
  if (shake > 0) { const t = desk.time * 38, big = view.projection === "orthographic" ? 0.03 * (view.orthoSize ?? 12) : 0.25; v.x += Math.sin(t * 1.13) * shake * big; v.y += Math.sin(t * 1.51 + 1) * shake * big; roll = Math.sin(t * 0.87 + 2) * shake * 0.02; }
  v.z = -v.z; v.applyQuaternion(look); eye.fromArray(view.position).add(v); look.multiply(tilt.setFromAxisAngle(axisZ, roll));
  main.look(eye, look, { fov: view.fov ?? 60, near: view.near ?? 0.1, far: view.far ?? 2000, flat: view.projection === "orthographic", size: (view.orthoSize ?? 12) * 2, squeeze: view.orthoSqueeze ?? 1, wide: desk.wide, high: desk.high });
}

const cells = new Map();
let frameMesh = null, blockMesh = null, cellLook = null;
function boxesOf(list) {
  const positions = [], indices = [];
  for (const [lo, hi] of list) for (let axis = 0; axis < 3; axis++) for (const side of [0, 1]) { const from = positions.length / 3, a = (axis + 1) % 3, b = (axis + 2) % 3; for (const [s, t] of side ? [[0, 0], [1, 0], [1, 1], [0, 1]] : [[0, 0], [0, 1], [1, 1], [1, 0]]) { const p = [0, 0, 0]; p[axis] = side ? hi[axis] : lo[axis]; p[a] = s ? hi[a] : lo[a]; p[b] = t ? hi[b] : lo[b]; positions.push(...p); } indices.push(from, from + 1, from + 2, from, from + 2, from + 3); }
  return { positions: new Float32Array(positions), indices: new Uint32Array(indices) };
}
export const edgeBoxes = (thick) => { const out = []; for (let axis = 0; axis < 3; axis++) for (const s of [-0.5, 0.5]) for (const t of [-0.5, 0.5]) { const lo = [0, 0, 0], hi = [0, 0, 0], a = (axis + 1) % 3, b = (axis + 2) % 3; lo[axis] = -0.5 - thick; hi[axis] = 0.5 + thick; lo[a] = s - thick; hi[a] = s + thick; lo[b] = t - thick; hi[b] = t + thick; out.push([lo, hi]); } return out; };
function readyCells() {
  if (cellLook) return;
  const m = new Painted(); m.unlit = true; m.transparent = true; m.colorNode = tintColour; m.opacityNode = tintAlpha;
  cellLook = new Look(new Kind("voxel mark", { material: m, phase: "glass", shades: false, blend: "normal", write: false, where: "a voxel mark" }));
  frameMesh = new Mesh(boxesOf(edgeBoxes(0.012))); blockMesh = new Mesh(boxesOf([[[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]]]));
}
function clearCell(id) { const its = cells.get(id); if (!its) return; for (const one of its.boxes) one.things.drop(); cells.delete(id); }
function markCell(event) {
  const { payload: p } = event;
  if (!p.markId || !p.voxel) throw new Error("a voxelMarkSet needs a markId and a voxel");
  readyCells(); clearCell(p.markId);
  const place = p.voxel.place ?? event.place ?? desk.place, ground = desk.world.ground?.(place), size = ground?.kind === "voxel" ? ground.ready() && ground.cells.size : 1, at = three(p.voxel).map((k) => (k + 0.5) * size), boxes = [];
  const add = (mesh, wide, options, solid, or) => { const things = new Things(1), [r, g, b, a] = readColour(options.color ?? or); things.block(0, 0, 1); things.wear(mesh, cellLook, { place }); things.matrix(0, spareM.makeScale(wide, wide, wide).setPosition(at[0], at[1], at[2]).elements); things.ball(0, at[0], at[1], at[2], wide); boxes.push({ things, colour: [r, g, b, a * solid] }); };
  if (p.fill !== null && (p.fill || !p.outline)) { const fill = p.fill ?? {}, inset = (fill.inset ?? 0.08) * size, isOpen = ground?.kind === "voxel" && ground.cells.get(p.voxel.x, p.voxel.y, p.voxel.z) === null; add(blockMesh, size + (isOpen ? -2 : 2) * inset, fill, fill.opacity ?? 0.14, "#ffffff"); }
  if (p.outline !== null) { const line = p.outline ?? {}; add(frameMesh, size + 2 * (line.inflate ?? 0.03), line, line.opacity ?? 1, "#ffffff"); }
  cells.set(p.markId, { boxes, pulse: p.pulse ? { speed: p.pulse.speed ?? 2, power: clamp01(p.pulse.intensity ?? 0.18) } : null, left: p.duration > 0 ? p.duration : Infinity, isNew: true });
}
function moveCells(dt) { for (const [id, its] of cells) { its.left -= dt; if (its.left <= 0) { clearCell(id); continue; } if (!its.pulse && !its.isNew) continue; its.isNew = false; const by = its.pulse && !dim() ? 1 - its.pulse.power * (0.5 - 0.5 * Math.cos(desk.time * its.pulse.speed * TAU)) : 1; for (const { things, colour } of its.boxes) things.tint(0, colour[0], colour[1], colour[2], colour[3] * by); } }

let marks = null;
export const ACTS = {
  decal: addDecal, slash: addSlash, shockwave: addWave, damageNumber: addNumber, flash: addFlash, voxelMarkSet: markCell,
  voxelMarkClear: (event) => clearCell(event.payload.markId),
  squash: (event) => addBend(event, "squash"), shake: (event) => addBend(event, "shake"),
  highlightSet(event) { const row = rowOf(event.payload.target); if (row) marks?.highlightSet(row, event.payload); },
  highlightClear(event) { const row = rowOf(event.payload.target); if (row) marks?.highlightClear(row); },
  screenShake({ payload: p }) { jolts.push({ power: Math.min(2, p.intensity ?? 0.3), life: Math.max(0.03, p.duration ?? 0.2), age: 0, way: null }); },
  cameraPunch({ payload: p }) { const way = new Vector3(...three(p.direction ?? [0, 0, -1])); if (way.lengthSq() > 0) jolts.push({ power: p.intensity ?? 0.3, life: 0.18, age: 0, way: way.normalize() }); },
};
export function stepActs(dt) { const slow = dt * (desk.world.lot?.(desk.place)?.pace ?? 1); moveBends(slow); moveFlashes(dt); moveDecals(slow); moveSlashes(slow); moveWaves(slow); moveNumbers(slow); moveCells(dt); moveCamera(dt); }
export function drawActs(items) {
  for (const pile of piles.values()) if (pile.picture) { const item = pile.item(pile.picture); if (item) items.unshift(item); }
  for (const pile of [swings, rings]) { const item = pile.item(); if (item) items.push(item); }
  const words = writer?.item();
  if (words) items.push(words);
}
export async function install() {
  marks = await import("./post.mjs");
  desk.pressing = pressWaves;
  return {
    batch(batch) { for (const event of batch.events) { const act = Object.hasOwn(ACTS, event.name) ? ACTS[event.name] : null; if (act && isForMe(event)) try { act(event); } catch (error) { tell(error, event.name + " from " + (event.sourceId ?? "a script")); } } for (const row of batch.destroyed) { endFlash(row.num); bent.delete(row.num); } },
    before(dt) { stepActs(dt); },
    glass(items) { drawActs(items); },
    end() { for (const its of [...decals]) dropDecal(its); for (const num of [...flashes.keys()]) endFlash(num); for (const id of [...cells.keys()]) clearCell(id); slashes.clear(); waves.clear(); numbers.clear(); jolts.length = 0; swings.drop(); rings.drop(); writer?.drop(); writer = null; },
  };
}
