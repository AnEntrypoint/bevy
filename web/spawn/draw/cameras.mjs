import { desk, tell } from "./desk.mjs";
import { CAMERA_WORDS, CAMERA_STRIDE, CAMERA_SLOTS } from "./prelude.mjs";
import * as memory from "../core/memory.mjs";
import * as world from "../core/world.mjs";

const NEAR = 0.1, SNAP = 64, STEP = CAMERA_STRIDE / 4;
const held = new ArrayBuffer(CAMERA_STRIDE * CAMERA_SLOTS), F = new Float32Array(held), U = new Uint32Array(held), I = new Int32Array(held), ALL = new Uint8Array(held);
export const FIXED = { main: 0, glass: 1, pick: 2, glassPick: 3, first: 8 };
const xyz = (x = 0, y = 0, z = 0) => ({ x, y, z });

export class View {
  constructor() {
    this.at = { space: 0, x: 0, y: 0, z: 0 }; this.rotation = xyz(); this.fov = 1; this.size = xyz(1, 1, 1); this.resolution = { x: 1, y: 1 }; this.clip = null; this.scissor = null; this.turn = 0; this.thing = 0;
    this.turned = new Float64Array(4); this.right = new Float64Array(3); this.up = new Float64Array(3); this.forward = new Float64Array(3); this.see = new Float64Array(10); this.tall = 1; this.wide = 1; this.isShut = false; this.isGlass = false;
  }

  from(v) {
    this.at.space = v.at.space; for (const k of ["x", "y", "z"]) { this.at[k] = v.at[k]; this.rotation[k] = v.rotation[k]; this.size[k] = v.size[k]; }
    this.fov = v.fov; this.thing = v.thing; this.clip = null; this.scissor = null; this.turn = 0; this.isShut = false; this.isGlass = false; return this;
  }

  settle() {
    const { rotation: r, turned: q } = this, w = numbers(this.resolution, 0), h = numbers(this.resolution, 1); this.pixels = [Math.max(1, Math.round(w)), Math.max(1, Math.round(h))];
    memory.turnOf(q, r.x, r.y, r.z); const [x, y, z, s] = q;
    this.right[0] = 1 - 2 * (y * y + z * z); this.right[1] = 2 * (x * y + z * s); this.right[2] = 2 * (x * z - y * s);
    this.up[0] = 2 * (x * y - z * s); this.up[1] = 1 - 2 * (x * x + z * z); this.up[2] = 2 * (y * z + x * s);
    this.forward[0] = -2 * (x * z + y * s); this.forward[1] = -2 * (y * z - x * s); this.forward[2] = -(1 - 2 * (x * x + y * y));
    const aspect = this.pixels[0] / this.pixels[1], isFlat = this.fov === 0, wide = numbers(this.size, 0), high = numbers(this.size, 1);
    this.tall = isFlat ? Math.max(wide / aspect, high) / 2 : Math.tan(this.fov / 2); this.wide = this.tall * aspect; this.deep = isFlat ? Math.max(numbers(this.size, 2), 1e-3) : NEAR;
    this.scale = this.pixels[1] / (2 * this.tall); this.isShut ||= !(this.fov >= 0) || !(this.at.space >= 0) || !Number.isFinite(this.at.x + this.at.y + this.at.z) || !(this.tall > 0);
    this.look(); return this;
  }

  look() {
    const isFlat = this.fov === 0, planes = [], { right, up, forward, wide, tall } = this, plane = (n, d) => planes.push(n[0], n[1], n[2], d), mix = (a, s, b, t) => { const v = [0, 1, 2].map((k) => a[k] * s + b[k] * t), l = Math.hypot(...v); return v.map((c) => c / l); };
    if (this.isGlass) { plane([1, 0, 0], this.wide); plane([-1, 0, 0], this.wide); plane([0, 1, 0], this.tall); plane([0, -1, 0], this.tall); }
    else if (isFlat) { plane(right, wide); plane(mix(right, -1, up, 0), wide); plane(up, tall); plane(mix(up, -1, right, 0), tall); plane(forward, this.deep / 2); plane(mix(forward, -1, right, 0), this.deep / 2); }
    else { plane(mix(forward, wide, right, 1), 0); plane(mix(forward, wide, right, -1), 0); plane(mix(forward, tall, up, 1), 0); plane(mix(forward, tall, up, -1), 0); plane(forward, 0); }
    if (this.clip) { const c = this.clip, l = Math.hypot(c[0], c[1], c[2]); if (l > 0) plane([c[0] / l, c[1] / l, c[2] / l], (c[0] * this.at.x + c[1] * this.at.y + c[2] * this.at.z + c[3]) / l); }
    if (this.see.length !== 10 + planes.length) this.see = new Float64Array(10 + planes.length);
    this.see.set([this.at.space, this.at.x, this.at.y, this.at.z, forward[0], forward[1], forward[2], this.scale * Math.max(desk.detail, 0.25), this.isGlass ? 2 : isFlat ? 1 : 0, -1]); this.see.set(planes, 10);
  }
}
export const numbers = (v, k) => { if (typeof v === "number") return v; const got = Array.isArray(v) || ArrayBuffer.isView(v) ? v[k] : v["xyz"[k]]; return got ?? 1; };

function times(o, a, b) { for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) F[o + 4 * c + r] = a[r] * b[4 * c] + a[4 + r] * b[4 * c + 1] + a[8 + r] * b[4 * c + 2] + a[12 + r] * b[4 * c + 3]; }
const lens = new Float64Array(16), moved = new Float64Array(16), back = new Float64Array(16), whole = new Float64Array(16);

export function words(slot, view, { viewport = [0, 0, 1, 1], target = view.pixels, layer = 0, pick = null, bare = 0 } = {}) {
  const o = slot * STEP, { right: r, up: u, forward: f, wide, tall, deep, at } = view, isFlat = view.fov === 0, half = isFlat ? deep / 2 : 0;
  const home = [at.x, at.y, at.z].map((v) => SNAP * Math.round(v / SNAP)), p = [at.x - home[0], at.y - home[1], at.z - home[2]], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  lens.fill(0); lens[0] = 1 / wide; lens[5] = 1 / tall; if (isFlat) { lens[10] = 1 / deep; lens[14] = 0.5; lens[15] = 1; } else { lens[10] = 1; lens[11] = 1; lens[14] = -NEAR; }
  const lay = (to, spot) => { for (let k = 0; k < 3; k++) { to[4 * k] = r[k]; to[4 * k + 1] = u[k]; to[4 * k + 2] = f[k]; to[4 * k + 3] = 0; } to[12] = -dot(r, spot); to[13] = -dot(u, spot); to[14] = -dot(f, spot); to[15] = 1; };
  lay(moved, p); times(o + 32, lens, moved); lay(whole, [at.x, at.y, at.z]); times(o, lens, whole);
  for (let k = 0; k < 3; k++) { back[k] = r[k] * wide; back[4 + k] = u[k] * tall; if (isFlat) { back[8 + k] = f[k] * deep; back[12 + k] = [at.x, at.y, at.z][k] - f[k] * half; } else { back[8 + k] = -[at.x, at.y, at.z][k] / NEAR; back[12 + k] = f[k] + [at.x, at.y, at.z][k] / NEAR; } }
  back[3] = back[7] = 0; back[11] = isFlat ? 0 : -1 / NEAR; back[15] = isFlat ? 1 : 1 / NEAR; F.set(back, o + 16);
  F[o + 48] = at.x; F[o + 49] = at.y; F[o + 50] = at.z; F[o + 51] = view.fov; F.set(f, o + 52); F[o + 55] = desk.seconds % 3600; F.set(r, o + 56); F[o + 59] = desk.dt; F.set(u, o + 60); F[o + 63] = desk.detail;
  I.set(home, o + 64); U[o + 67] = at.space; F[o + 68] = view.pixels[0]; F[o + 69] = view.pixels[1]; F[o + 70] = desk.glassWide; F[o + 71] = desk.glassHigh; F.set(viewport, o + 72); if (view.scissor) { const [x, y, w, h] = view.scissor; F.set([1 / w, 1 / h, -1 - (2 * x - 1) / w, 1 - (1 - 2 * y) / h], o + 76); } else F.set([1, 1, 0, 0], o + 76);
  const c = view.clip; if (c) F.set([c[0], c[1], c[2], c[3]], o + 80); else F.set([0, 0, 0, 1], o + 80);
  F.set([0, 0, 1, 1], o + 84); if (pick) F.set(pick, o + 88); F[o + 91] = deep; F[o + 92] = 1; F[o + 93] = desk.squares ? 0 : desk.density; F[o + 94] = bare; F[o + 95] = layer; U[o + 96] = slot; F[o + 97] = 0; F[o + 98] = target[0]; F[o + 99] = target[1];
  F[o + 100] = half; F[o + 101] = view.scale; F[o + 102] = wide; F[o + 103] = tall; U[o + 104] = view.thing;
  mostSlot = Math.max(mostSlot, slot + 1);
}
let mostSlot = 0;
export function sendCameras() { if (mostSlot === 0) return; desk.engine.draw_write(1, 0, ALL.subarray(0, mostSlot * CAMERA_STRIDE)); mostSlot = 0; }
export const cameraWords = (slot) => U.subarray(slot * STEP, slot * STEP + STEP);
export const cameraWord = (slot, word) => F[slot * STEP + word];

const spot = new Float64Array(8);
export function readThing(view, thing) {
  view.clip = null; view.scissor = null; view.turn = 0; view.isGlass = false; view.thing = world.rowOf(thing); const { camera, size } = thing;
  view.isShut = !world.worldPosition(thing, spot); if (view.isShut) return view;
  view.at.space = spot[0]; view.at.x = spot[1]; view.at.y = spot[2]; view.at.z = spot[3]; view.rotation.y = spot[4]; view.rotation.x = spot[5]; view.rotation.z = spot[6]; view.fov = camera ?? 1;
  view.size.x = size?.x ?? 1; view.size.y = size?.y ?? 1; view.size.z = view.fov === 0 ? Math.max(size?.z ?? 1, 1) : 1; return view;
}

const started = new View();
const quad = (values) => Object.defineProperties(values, Object.fromEntries([..."xyzw"].map((name, k) => [name, { get: () => values[k], set: (to) => { values[k] = to; } }])));
export function askView(view, main, fn, thing, room, where) {
  view.from(main); view.resolution = { x: room[0], y: room[1] }; started.from(main); started.resolution = { x: desk.wide, y: desk.high };
  if (thing) view.thing = world.rowOf(thing);
  const cut = view.scissor === null ? quad([0, 0, -1, -1]) : null, plane = view.clip === null ? quad([0, 0, 0, 0]) : null;
  view.scissor ??= cut; view.clip ??= plane;
  try { fn(thing ?? started, view); } catch (error) { tell(error, where); view.scissor = view.clip = null; view.isShut = true; view.settle(); view.isShut = true; return view; }
  if (cut !== null && view.scissor === cut) { if (cut[2] === -1 && cut[3] === -1 && cut[0] === 0 && cut[1] === 0) view.scissor = null; else { if (cut[2] === -1) cut[2] = view.resolution.x; if (cut[3] === -1) cut[3] = view.resolution.y; } }
  if (plane !== null && view.clip === plane && plane.every((v) => v === 0)) view.clip = null;
  if (typeof view.at.space !== "number") view.at.space = 0;
  if (view.turn) { const c = Math.cos(view.turn), s = Math.sin(view.turn), x = main.at.x, z = main.at.z; view.at.x += x * c + z * s - x; view.at.z += z * c - x * s - z; view.rotation.y += view.turn; }
  view.settle(); if (view.scissor) view.scissor = shareOf(view.scissor, view.pixels); view.isShut ||= view.scissor !== null && !(view.scissor[2] > 0 && view.scissor[3] > 0);
  return view;
}
function shareOf(cut, [wide, high]) {
  const [x, y, w, h] = [0, 1, 2, 3].map((k) => cut[k] ?? cut["xyzw"[k]] ?? 0), edge = (v, most) => Math.min(most, Math.max(0, v));
  const left = edge(Math.floor(x), wide), top = edge(Math.floor(y), high), right = edge(Math.ceil(x + w), wide), low = edge(Math.ceil(y + h), high);
  return w > 0 && h > 0 ? [left / wide, top / high, Math.max(0, right - left) / wide, Math.max(0, low - top) / high] : [0, 0, 0, 0];
}

export function glassView(view) {
  view.at = { space: 0, x: desk.glassWide / 2, y: desk.glassHigh / 2, z: 0 }; view.fov = 0; view.isGlass = true; view.isShut = false; view.thing = 0; view.clip = null; view.pixels = [desk.screenWide, desk.screenHigh];
  view.right.set([1, 0, 0]); view.up.set([0, -1, 0]); view.forward.set([0, 0, -1]); view.tall = desk.glassHigh / 2; view.wide = desk.glassWide / 2; view.deep = 2e6; view.scale = desk.screenHigh / Math.max(1, desk.glassHigh); view.look(); return view;
}

export const eyeRect = (n, count) => {
  if (count === 1) return [0, 0, 1, 1]; if (count <= 3) return desk.wide >= desk.high ? [n / count, 0, 1 / count, 1] : [0, n / count, 1, 1 / count];
  return [(n & 1) / 2, (n >> 1) / 2, 0.5, 0.5];
};
export { CAMERA_WORDS };
