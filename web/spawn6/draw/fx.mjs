import * as THREE from "./three.mjs";
import { desk, tell, List, dropId } from "./desk.mjs";
import { Buffer, Texture, makeProgram, makeGroup, bufferRow, viewRow, plain, mipsOf } from "./gpu.mjs";
import { COMMON, SCENE, LIGHTS } from "./words.mjs";
import { shared, Kind, Look, readColour, wired } from "./materials.mjs";
import { Things } from "./things.mjs";
import { Mesh } from "./meshes.mjs";
import { Painted } from "./painted.mjs";
import { lamps } from "./light.mjs";
import { Swarm, swarmsOf, runSwarms, settleFloors } from "./swarm.mjs";
import { main, WIND, Matrix4, Vector3, Quaternion } from "./view.mjs";
import { paint } from "./frame.mjs";
import { depthFade } from "./nodes.mjs";
import { maker, where, shown } from "./rows.mjs";
import { moduleOf, pictureOf, deviceNow } from "./pictures.mjs";
import { readProgram, node } from "../builtin/fx.mjs";

const { TSL } = THREE;
export const CAPS = { low: 12000, medium: 30000, high: 60000, ultra: 60000 }, POP_CAPS = { low: 5000, medium: 12000, high: 24000, ultra: 24000 };
export const total = { alive: 0, refused: 0 };
const TAU = 2 * Math.PI, FOREVER = 1e9;

const Q = new Float64Array(8);
export const roll = (id, k) => { let h = Math.imul(id ^ Math.imul(k + 1, 0x9e3779b1), 0x85ebca6b); h ^= h >>> 13; h = Math.imul(h, 0xc2b2ae35); h ^= h >>> 16; return (h >>> 0) / 4294967296; };
const sat = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
const soft = (v) => v * v * (3 - 2 * v);
const knot = (x, y, z) => roll(Math.imul(x, 73856093) ^ Math.imul(y, 19349663) ^ Math.imul(z, 83492791), 7) * 2 - 1;
const noise1 = (x) => { const i = Math.floor(x), f = soft(x - i), a = knot(i, 0, 0); return a + (knot(i + 1, 0, 0) - a) * f; };
function noise3(x, y, z) {
  const i = Math.floor(x), j = Math.floor(y), k = Math.floor(z), u = soft(x - i), v = soft(y - j), w = soft(z - k);
  const row = (b, c) => { const a = knot(i, b, c); return a + (knot(i + 1, b, c) - a) * u; }, near = row(j, k), far = row(j, k + 1), low = near + (row(j + 1, k) - near) * v, high = far + (row(j + 1, k + 1) - far) * v;
  return low + (high - low) * w;
}
const FINE = 4096, PER_TURN = FINE / (2 * Math.PI), QUARTER = Math.PI / 2, WAVE = Float64Array.from({ length: FINE + 1 }, (_, i) => Math.sin(i / PER_TURN));
export const sine = (x) => { const at = x * PER_TURN, i = Math.floor(at), k = i & (FINE - 1), a = WAVE[k]; return a + (WAVE[k + 1] - a) * (at - i); };
const CURL = new Float64Array(3), curled = (k) => CURL[k];
export function curl(x, y, z, t) {
  const u = t * 0.7, v = QUARTER - t * 0.5, w = t * 1.1;
  CURL[0] = sine(y * 1.7 + u) * sine(z * 1.3 + v) + 0.5 * sine(z * 3.1 + y * 0.9 + w);
  CURL[1] = sine(z * 1.7 + u + 2.1) * sine(x * 1.3 + v + 1) + 0.5 * sine(x * 3.1 + z * 0.9 + w + 4.3);
  CURL[2] = sine(x * 1.7 + u + 4.2) * sine(y * 1.3 + v + 2) + 0.5 * sine(y * 3.1 + x * 0.9 + w + 8.6);
}
const across = (x, y, z, k) => { const side = Math.abs(y) < 0.9; let ax = side ? -z : 0, ay = side ? 0 : z, az = side ? x : -y; const long = Math.hypot(ax, ay, az) || 1; ax /= long; ay /= long; az /= long; if (k < 3) return k === 0 ? ax : k === 1 ? ay : az; return k === 3 ? y * az - z * ay : k === 4 ? z * ax - x * az : x * ay - y * ax; };

export function pathOf(lines) {
  const strips = lines.filter((line) => line.length > 1), points = [], from = [], sums = [];
  let long = 0;
  for (const strip of strips) for (let i = 0; i + 1 < strip.length; i++) { const a = strip[i], b = strip[i + 1], d = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]); if (d < 1e-9) continue; points.push(...a, ...b); from.push(long); long += d; sums.push(long); }
  return { points: Float64Array.from(points), from: Float64Array.from(from), sums: Float64Array.from(sums), long, count: sums.length };
}
function along(path, t) {
  if (!path.count) { Q.fill(0); return; }
  const want = sat(t) * path.long, { sums, from, points } = path;
  let low = 0, high = path.count - 1;
  while (low < high) { const mid = (low + high) >> 1; if (sums[mid] < want) low = mid + 1; else high = mid; }
  const f = (want - from[low]) / (sums[low] - from[low]), at = 6 * low;
  for (let k = 0; k < 3; k++) { Q[k] = points[at + k] + (points[at + 3 + k] - points[at + k]) * f; Q[3 + k] = points[at + 3 + k] - points[at + k]; }
}
function segment(path, nth) { if (!path.count) { Q.fill(0); return; } const at = 6 * (nth % path.count), { points } = path; for (let k = 0; k < 3; k++) { Q[k] = (points[at + k] + points[at + 3 + k]) / 2; Q[3 + k] = points[at + 3 + k] - points[at + k]; } }
function fieldAt(field, x, y, z) {
  const { half, size, data, wide } = field, at = [x, y, z].map((v, k) => sat((v / half[k]) * 0.5 + 0.5) * (size[k] - 1)), low = at.map(Math.floor);
  for (let c = 0; c < wide; c++) { let sum = 0; for (let n = 0; n < 8; n++) { let w = 1, spot = 0, step = 1; for (let k = 0; k < 3; k++) { const up = (n >> k) & 1, f = at[k] - low[k], i = Math.min(size[k] - 1, low[k] + up); w *= up ? f : 1 - f; spot += i * step; step *= size[k]; } if (w > 0) sum += w * data[spot * wide + c]; } Q[c] = sum; }
}
const TOOLS = { or: (a, b) => a || b, step: (a, b) => (a >= b ? 1 : 0), roll, sat, noise1, noise3, curl, curled, across, along, segment, fieldAt, Q };

const ARGS = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0 };
export function flatten(d, steps = 10) {
  const out = [], words = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/gi) ?? [];
  let line = null, x = 0, y = 0, sx = 0, sy = 0, cx = 0, cy = 0, last = "", i = 0, name = "";
  const to = (px, py) => { if (!line) out.push((line = [[x, y]])); line.push([px, py]); x = px; y = py; };
  const bend = (at) => { const x0 = x, y0 = y; for (let k = 1; k <= steps; k++) { const [px, py] = at(k / steps, x0, y0); to(px, py); } };
  while (i < words.length) {
    if (/[a-z]/i.test(words[i])) name = words[i++];
    const kind = name.toUpperCase(), many = ARGS[kind], near = name !== kind;
    if (many === undefined) throw new Error("'" + name + "' begins no part of a path");
    if (kind === "Z") { if (line) to(sx, sy); line = null; last = kind; continue; }
    const a = words.slice(i, i + many).map(Number);
    if (a.length < many || a.some(Number.isNaN)) throw new Error("a path ends in the middle of '" + name + "'");
    i += many;
    const ox = near ? x : 0, oy = near ? y : 0;
    if (kind === "M") { x = a[0] + ox; y = a[1] + oy; sx = x; sy = y; line = null; name = near ? "l" : "L"; }
    else if (kind === "L") to(a[0] + ox, a[1] + oy);
    else if (kind === "H") to(a[0] + ox, y);
    else if (kind === "V") to(x, a[0] + oy);
    else if (kind === "C" || kind === "S") {
      const c = kind === "C" ? a : [...("CS".includes(last) && last ? [2 * x - cx - ox, 2 * y - cy - oy] : [x - ox, y - oy]), ...a], [x1, y1, x2, y2, x3, y3] = c.map((v, k) => v + (k % 2 ? oy : ox));
      bend((t, x0, y0) => { const s = 1 - t, p = s * s * s, q = 3 * s * s * t, r = 3 * s * t * t, u = t * t * t; return [p * x0 + q * x1 + r * x2 + u * x3, p * y0 + q * y1 + r * y2 + u * y3]; });
      cx = x2; cy = y2;
    } else if (kind === "Q" || kind === "T") {
      const [x1, y1] = kind === "Q" ? [a[0] + ox, a[1] + oy] : "QT".includes(last) && last ? [2 * x - cx, 2 * y - cy] : [x, y], x2 = a[many - 2] + ox, y2 = a[many - 1] + oy;
      bend((t, x0, y0) => { const s = 1 - t; return [s * s * x0 + 2 * s * t * x1 + t * t * x2, s * s * y0 + 2 * s * t * y1 + t * t * y2]; });
      cx = x1; cy = y1;
    } else if (kind === "A") {
      const x2 = a[5] + ox, y2 = a[6] + oy, tilt = (a[2] * Math.PI) / 180, c = Math.cos(tilt), s = Math.sin(tilt), mx = (x - x2) / 2, my = (y - y2) / 2, px = c * mx + s * my, py = c * my - s * mx;
      let rx = Math.abs(a[0]), ry = Math.abs(a[1]);
      if (!rx || !ry) { to(x2, y2); } else {
        const over = (px * px) / (rx * rx) + (py * py) / (ry * ry);
        if (over > 1) { rx *= Math.sqrt(over); ry *= Math.sqrt(over); }
        const base = rx * rx * py * py + ry * ry * px * px, k = (a[3] === a[4] ? -1 : 1) * Math.sqrt(Math.max(0, (rx * rx * ry * ry - base) / base)), ux = (k * rx * py) / ry, uy = (-k * ry * px) / rx, ox2 = c * ux - s * uy + (x + x2) / 2, oy2 = s * ux + c * uy + (y + y2) / 2;
        const from = Math.atan2((py - uy) / ry, (px - ux) / rx);
        let turn = Math.atan2((-py - uy) / ry, (-px - ux) / rx) - from;
        if (a[4] && turn < 0) turn += TAU; else if (!a[4] && turn > 0) turn -= TAU;
        bend((t) => { const w = from + turn * t; return [c * rx * Math.cos(w) - s * ry * Math.sin(w) + ox2, s * rx * Math.cos(w) + c * ry * Math.sin(w) + oy2]; });
      }
    }
    last = kind;
  }
  return out;
}
const boxOfLines = (lines) => { const box = [Infinity, Infinity, -Infinity, -Infinity]; for (const line of lines) for (const [x, y] of line) { box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y); box[2] = Math.max(box[2], x); box[3] = Math.max(box[3], y); } return [box[0], box[1], box[2] - box[0], box[3] - box[1]]; };
export function pathFrom(points, { plane = "xz", size = null, viewBox = null } = {}) {
  let given = points;
  if (given?.k === "entity") {
    const row = desk.world?.row?.(given.id), words = row?.data.vector;
    if (typeof words !== "string") throw new Error("path(entity(" + given.id + ")) needs an object with a vector picture");
    const box = /viewBox=["']([^"']+)["']/.exec(words)?.[1].trim().split(/[\s,]+/).map(Number), lines = [...words.matchAll(/\sd=["']([^"']+)["']/g)].flatMap((m) => flatten(m[1])), its = shown[row.num]?.matrix.elements ?? [];
    const flat = pathFrom({ lines }, { plane: "xy", size: parseFloat(/width=["']([\d.]+)/.exec(words)?.[1] ?? 1), viewBox: box });
    if (its.length) { flat.away = [its[12], its[13], its[14]]; flat.isPlaced = true; for (let i = 0; i < flat.points.length; i += 3) flat.points.set([0, 1, 2].map((k) => its[k] * flat.points[i] + its[4 + k] * flat.points[i + 1] + its[8 + k] * flat.points[i + 2]), i); }
    return flat;
  }
  if (typeof given === "string") given = { lines: flatten(given) };
  if (given?.lines) {
    const { lines } = given, box = typeof viewBox === "string" ? viewBox.split(/[\s,]+/).map(Number) : viewBox ?? boxOfLines(lines), by = (size ?? 1) / (Math.max(box[2], box[3]) || 1), mx = box[0] + box[2] / 2, my = box[1] + box[3] / 2;
    return pathOf(lines.map((line) => line.map(([x, y]) => (plane === "xy" ? [(x - mx) * by, (my - y) * by, 0] : [(x - mx) * by, 0, (y - my) * by]))));
  }
  if (!Array.isArray(given)) throw new Error("a path needs points");
  return pathOf([given.map((p) => { const q = Array.isArray(p) ? p.map(Number) : [p.x, p.y ?? 0, p.z ?? 0]; return q.length === 2 ? (plane === "xy" ? [q[0], q[1], 0] : [q[0], 0, q[1]]) : q; })]);
}

const CHANNEL = { p: [0, 3], v: [3, 3], age: [6, 1], life: [7, 1], normal: [8, 3] }, LOCALS = { p: ["px", "py", "pz"], v: ["vx", "vy", "vz"], age: ["age"], life: ["life"], normal: ["nx", "ny", "nz"] }, BASE = 12, FLOOR = 11;
const OUT = { size: 3, color: 4, alpha: 7, rotation: 8, aspect: 9, frame: 10, erode: 11, uvOffset: 12 }, OUT_WIDE = 16, FIXED = 16;
const E = { time: 0, dt: 1, anchor: 2, velocity: 5, wind: 8, gravity: 11, fall: 14, seed: 15 };
const isExpr = (v) => v !== null && typeof v === "object" && typeof v.k === "string";
export function numbersOf(value) {
  if (value === undefined || value === null) return null;
  if (typeof value === "number") return [value];
  if (typeof value === "boolean") return [value ? 1 : 0];
  if (typeof value === "string") { if (value.trim() !== "" && !Number.isNaN(Number(value))) return [Number(value)]; return readColour(value).slice(0, 3); }
  if (Array.isArray(value)) return value.map(Number);
  if (value.isColor || "r" in value) return [value.r, value.g, value.b];
  if ("x" in value) return [value.x ?? 0, value.y ?? 0, value.z ?? 0];
  throw new Error("an effect parameter is a number, a vector or a colour");
}
const places = (e, seen = new Set()) => {
  if (!isExpr(e) || seen.has(e)) return false;
  seen.add(e);
  if (e.k === "entity" || ((e.k === "attr" || e.k === "parent") && e.n === "p")) return true;
  if (e.k === "range") return places(e.a, seen) || places(e.b, seen);
  return [...(Array.isArray(e.a) ? e.a : []), ...(e.c ?? []), ...(e.keys ?? []).map((key) => key[1]), ...(e.cases ?? []).map((one) => one[1]), e.or, e.around].some((one) => places(one, seen));
};

class Book {
  constructor(params, facts) { this.params = params; this.facts = facts; this.paramAt = new Map(); this.reset(); }
  reset() { this.constants = []; this.slots = new Map(); this.wide = FIXED; this.rolls = 0; this.names = 0; this.paths = []; this.fields = []; this.paramAt.clear(); this.paramWide = 0; }
  constant(v) { if (!Number.isFinite(v)) throw new Error("an effect number is missing"); if (v === 0 || v === 1) return String(v); this.constants.push(v); return "K[" + (this.constants.length - 1) + "]"; }
  slot(name, count) { let at = this.slots.get(name); if (at === undefined) { at = this.wide; this.slots.set(name, at); this.wide += count; } return at; }
  param(name) { let its = this.paramAt.get(name); if (its) return its; const got = numbersOf(this.params[name]); its = got ? { at: this.paramWide, count: got.length } : { at: -1, count: 0 }; this.paramWide += its.count; this.paramAt.set(name, its); return its; }
}
export const shapeOfParams = (book, params) => [...book.paramAt].every(([name, { count }]) => (numbersOf(params[name])?.length ?? 0) === count);

const INFIX = { add: "+", sub: "-", mul: "*", div: "/" }, PLAIN = { sin: "Math.sin", cos: "Math.cos", abs: "Math.abs", floor: "Math.floor", sqrt: "Math.sqrt", clamp01: "U.sat", saturate: "U.sat" }, PAIRED = { min: "Math.min", max: "Math.max", pow: "Math.pow", atan2: "Math.atan2" };
class Gen {
  constructor(book, pop, stage) { this.book = book; this.pop = pop; this.stage = stage; this.lines = []; this.memo = new Map(); this.open = new Set(); this.born = new Map(); }
  fail(why) { throw new Error("pop " + this.pop.name + ": " + why); }
  let(words) { const name = "t" + this.book.names++; this.lines.push("const " + name + "=" + words + ";"); return name; }
  num(v) { return this.book.constant(v); }
  roll(k = this.book.rolls++) { return this.let("U.roll(id," + k + ")"); }
  both(lists, words) { const wide = Math.max(...lists.map((one) => one.length)), out = []; for (let i = 0; i < wide; i++) out.push(this.let(words(...lists.map((one) => one[i] ?? (one.length === 1 ? one[0] : "0"))))); return out; }
  ev(e) {
    if (!isExpr(e)) e = node(e);
    let got = this.memo.get(e);
    if (!got) { got = this.make(e); this.memo.set(e, got); }
    return got;
  }
  three(e) { const got = this.ev(e); return got.length === 1 ? [got[0], got[0], got[0]] : [got[0], got[1], got[2] ?? "0"]; }
  one(e) { return this.ev(e)[0]; }
  keyed(keys, u) {
    const values = keys.map(([, v]) => this.ev(v)), at = keys.map(([t]) => (typeof t === "number" ? t : t.v)), parts = [];
    for (let i = 1; i < keys.length; i++) parts.push(this.let("U.sat((" + u + "-" + this.num(at[i - 1]) + ")*" + this.num(1 / Math.max(1e-6, at[i] - at[i - 1])) + ")"));
    return this.both(values, (...v) => v[0] + v.slice(1).map((now, i) => "+(" + now + "-" + v[i] + ")*" + parts[i]).join(""));
  }
  offset() { const p = this.attr("p"); return (this.memo.get("offset") ?? this.memo.set("offset", this.pop.rides ? p : p.map((v, k) => this.let(v + "-E[" + (E.anchor + k) + "]"))).get("offset")); }
  direction() { const [a, b] = [this.roll(), this.roll()], y = this.let("1-2*" + a), s = this.let("Math.sqrt(Math.max(0,1-" + y + "*" + y + "))"), turn = this.let(b + "*" + TAU); return [this.let(s + "*Math.cos(" + turn + ")"), y, this.let(s + "*Math.sin(" + turn + ")")]; }
  attr(name) {
    const { pop, stage } = this, { data } = pop;
    if (stage === "inherit") return this.parent(name);
    if (stage === "emit") this.fail("$" + name + " belongs to a particle, not to its emitter");
    if (stage === "birth" && (name === "v" || pop.starts.has(name)) && !this.done?.has(name)) this.fail("$" + name + " is read before it is there");
    if (LOCALS[name]) return LOCALS[name];
    if (name === "rand") return this.memo.get("rand") ?? this.memo.set("rand", [this.roll(9999)]).get("rand");
    if (name === "localP") return this.offset();
    if (stage === "birth" && name in data.init) return this.start(name);
    if (this.born.has(name)) return this.born.get(name);
    const col = pop.cols.get(name);
    if (col) return this.memo.get("$" + name) ?? this.memo.set("$" + name, Array.from({ length: col.wide }, (_, k) => this.let("D[o+" + (col.at + k) + "]"))).get("$" + name);
    const own = data.attrs[name] ?? (name in OUT ? data[name] : null);
    if (own) { if (this.open.has(name)) this.fail("$" + name + " asks for itself"); this.open.add(name); const got = this.ev(own); this.open.delete(name); return got; }
    if (name === "size") return [this.num(0.1)];
    if (name === "color") return ["1", "1", "1"];
    if (name === "alpha") return ["1"];
    if (/^pulse\.data\./.test(name)) { const its = pop.column(name, this.book.facts.pulses?.[name.slice(11)] ?? 1); return Array.from({ length: its.wide }, (_, k) => this.let("D[o+" + (its.at + k) + "]")); }
    if (name === "seg" || name === "along" || name === "channel") this.fail("$" + name + " needs a path() to be born on");
    return this.fail("there is no $" + name);
  }
  start(name) {
    if (this.born.has(name)) return this.born.get(name);
    if (this.open.has(name)) this.fail("$" + name + " asks for itself");
    this.open.add(name);
    const { pop } = this, got = this.ev(pop.data.init[name]), its = pop.column(name, got.length);
    this.open.delete(name);
    got.forEach((v, k) => this.lines.push("D[o+" + (its.at + k) + "]=" + v + ";"));
    this.born.set(name, got);
    return got;
  }
  parent(name) {
    const { pop, book } = this, { when } = pop.data;
    if (!when?.pop) this.fail("parent(" + name + ") needs when(other.dies) or when(other.lives)");
    const from = book.pops.get(when.pop), wide = from.wideOf(name), its = pop.column("^" + name, wide);
    pop.pull(name, its, from);
    return this.memo.get("^" + name) ?? this.memo.set("^" + name, Array.from({ length: wide }, (_, k) => this.let("D[o+" + (its.at + k) + "]"))).get("^" + name);
  }
  param(e) {
    const { book } = this, { at, count } = book.param(e.n);
    if (!count) { if (e.or === null || e.or === undefined) throw new Error("the effect needs the parameter '" + e.n + "'"); return this.ev(e.or); }
    return Array.from({ length: count }, (_, k) => "P[" + (at + k) + "]");
  }
  make(e) {
    const { book } = this;
    switch (e.k) {
      case "num": return [this.num(e.v)];
      case "vec": return e.c.map((one) => this.one(one));
      case "range": { const a = this.ev(e.a), b = this.ev(e.b), r = this.roll(); return this.both([a, b], (x, y) => x + "+(" + y + "-" + x + ")*" + r); }
      case "curve": return this.keyed(e.keys, this.memo.get("part") ?? this.memo.set("part", this.stage === "emit" ? this.let("E[0]/" + this.num(this.pop.data.window?.[1] ?? 1)) : this.stage === "birth" || this.stage === "inherit" ? "0" : this.let("Math.min(1,age/life)")).get("part"));
      case "envelope": return this.keyed(e.keys, "E[0]");
      case "attr": return this.attr(e.n);
      case "parent": return this.parent(e.n);
      case "param": return this.param(e);
      case "count": if (!book.pops.has(e.n)) this.fail("#" + e.n + " names no population"); return ["E[" + book.slot("#" + e.n, 1) + "]"];
      case "entity": { const at = book.slot("@" + e.id, 3); return [0, 1, 2].map((k) => (this.pop.rides ? this.let("E[" + (at + k) + "]-E[" + (E.anchor + k) + "]") : "E[" + (at + k) + "]")); }
      case "tier": { const { quality, device } = book.facts, its = e.cases.find(([name]) => name === quality || name === device?.class || (name === "coarse" && device?.coarse)); return this.ev(its ? its[1] : e.or); }
      case "along": { const at = book.paths.push(pathFrom(e.points)) - 1, t = this.one(e.t), base = this.three(e.around); this.lines.push("U.along(X.paths[" + at + "]," + t + ");"); return base.map((v, k) => this.let(v + "+U.Q[" + k + "]")); }
      case "field": { const at = book.fields.push(fieldOf(e.spec)) - 1, p = this.offset(); this.lines.push("U.fieldAt(X.fields[" + at + "]," + p.join() + ");"); return Array.from({ length: book.fields[at].wide }, (_, k) => this.let("U.Q[" + k + "]")); }
      case "call": return this.call(e.f, e.a);
    }
    return this.fail("an effect cannot read '" + e.k + "'");
  }
  phase() { return this.stage === "emit" ? "E[" + E.seed + "]%977" : this.memo.get("phase") ?? this.memo.set("phase", this.let(this.roll(9998) + "*977")).get("phase"); }
  call(f, a) {
    if (INFIX[f]) return this.both([this.ev(a[0]), this.ev(a[1])], (x, y) => x + INFIX[f] + y);
    if (PLAIN[f]) return this.both([this.ev(a[0])], (x) => PLAIN[f] + "(" + x + ")");
    if (PAIRED[f]) return this.both([this.ev(a[0]), this.ev(a[1])], (x, y) => PAIRED[f] + "(" + x + "," + y + ")");
    const scaled = (v, by) => this.both([v, by], (x, y) => x + "*" + y), long = (v) => this.let("Math.sqrt(" + v.map((x) => x + "*" + x).join("+") + ")");
    switch (f) {
      case "part": { const v = this.ev(a[0]); return [v[a[1].v] ?? (v.length === 1 ? v[0] : "0")]; }
      case "neg": return this.both([this.ev(a[0])], (x) => "-" + x);
      case "fract": return this.both([this.ev(a[0])], (x) => x + "-Math.floor(" + x + ")");
      case "mod": return this.both([this.ev(a[0]), this.ev(a[1])], (x, y) => x + "-" + y + "*Math.floor(" + x + "/" + y + ")");
      case "step": return this.both([this.ev(a[0]), this.ev(a[1])], (x, y) => "U.step(" + x + "," + y + ")");
      case "mix": return this.both([this.ev(a[0]), this.ev(a[1]), this.ev(a[2])], (x, y, t) => x + "+(" + y + "-" + x + ")*" + t);
      case "smoothstep": { const t = this.both([this.ev(a[0]), this.ev(a[1]), this.ev(a[2])], (x, l, h) => "U.sat((" + x + "-" + l + ")/U.or(" + h + "-" + l + ",1e-9))"); return this.both([t], (x) => x + "*" + x + "*(3-2*" + x + ")"); }
      case "cross": { const x = this.three(a[0]), y = this.three(a[1]); return [0, 1, 2].map((k) => { const i = (k + 1) % 3, j = (k + 2) % 3; return this.let(x[i] + "*" + y[j] + "-" + x[j] + "*" + y[i]); }); }
      case "dot": { const x = this.ev(a[0]), y = this.ev(a[1]); return [this.let(Array.from({ length: Math.max(x.length, y.length) }, (_, k) => (x[k] ?? x[0]) + "*" + (y[k] ?? y[0])).join("+"))]; }
      case "length": return [long(this.ev(a[0]))];
      case "normalize": { const v = this.ev(a[0]), n = this.let("U.or(" + long(v) + ",1)"); return this.both([v], (x) => x + "/" + n); }
      case "yaw": { const v = this.three(a[0]); return [this.let("Math.atan2(" + v[0] + "," + v[2] + ")")]; }
      case "noise": { const v = this.ev(a[0]); return [this.let(v.length === 1 ? "U.noise1(" + v[0] + ")" : "U.noise3(" + v[0] + "," + v[1] + "," + (v[2] ?? "0") + ")")]; }
      case "curl": { const p = this.attr("p"), by = this.one(a[0]), q = p.map((v) => this.let(v + "*" + by)); this.lines.push("U.curl(" + q.join() + ",E[0]);"); return [0, 1, 2].map((k) => this.let("U.curled(" + k + ")")); }
      case "cone": { const wide = this.one(a[0]), y = this.let("1-" + this.roll() + "*(1-Math.cos(" + wide + "*" + Math.PI / 180 + "))"), s = this.let("Math.sqrt(Math.max(0,1-" + y + "*" + y + "))"), turn = this.let(this.roll() + "*" + TAU); return [this.let(s + "*Math.cos(" + turn + ")"), y, this.let(s + "*Math.sin(" + turn + ")")]; }
      case "sphereDir": return this.direction();
      case "blast": return scaled(this.direction(), [this.one(a[0])]);
      case "circle": { const turn = this.let(this.roll() + "*" + TAU); return [this.let("Math.cos(" + turn + ")"), "0", this.let("Math.sin(" + turn + ")")]; }
      case "time": return ["E[0]"];
      case "floorHeight": { const [x, , z] = this.stage === "emit" ? ["E[2]", "", "E[4]"] : this.attr("p"); return [this.let(this.pop.rides && this.stage !== "emit" ? "X.floor(" + x + "+E[2]," + z + "+E[4])-E[3]" : "X.floor(" + x + "," + z + ")")]; }
      case "wind": return ["E[8]", "E[9]", "E[10]"];
      case "gravity": return ["E[11]", "E[12]", "E[13]"];
      case "up": return ["0", this.one(a[0]), "0"];
      case "buoyancy": return ["0", this.let(this.one(a[0]) + "*E[" + E.fall + "]"), "0"];
      case "drag": { const k = this.let("-Math.min(" + this.one(a[0]) + ",0.9/Math.max(E[1],1e-4))"); return scaled(this.attr("v"), [k]); }
      case "force": return this.three(a[0]);
      case "radial": case "attract": { const p = this.offset(), n = this.let(this.one(a[0]) + (f === "attract" ? "*-1" : "") + "/(" + long(p) + "+0.05)"); return scaled(p, [n]); }
      case "vortex": { const p = this.offset(), w = this.three(a[1]), turn = [0, 1, 2].map((k) => { const i = (k + 1) % 3, j = (k + 2) % 3; return this.let(w[i] + "*" + p[j] + "-" + w[j] + "*" + p[i]); }), n = this.let(this.one(a[0]) + "/(" + long(turn) + "+0.05)"); return scaled(turn, [n]); }
      case "flicker": { const at = this.let("E[0]*" + this.one(a[0]) + "+" + this.phase()); return [this.let("Math.max(0,1+" + this.one(a[1]) + "*U.noise1(" + at + "))")]; }
      case "firelight": { const at = this.phase(); return [this.let("0.82+0.14*U.noise1(E[0]*" + this.one(a[0]) + "+" + at + ")+0.1*U.noise1(E[0]*" + this.one(a[1]) + "*3+" + at + ")")]; }
      case "spin": { const most = this.one(a[0]), way = this.let("(" + this.roll() + "*2-1)*" + most + "*" + TAU), from = this.let(this.roll() + "*" + TAU); return [this.let(from + "+" + way + "*" + (this.stage === "tick" || this.stage === "draw" ? "age" : "0"))]; }
      case "orbit": { const [far, rps, phase] = [this.one(a[0]), this.one(a[1]), this.one(a[2])], base = this.three(a[3]), w = this.three(a[4]), turn = this.let("(E[0]*" + rps + "+" + phase + ")*" + TAU), c = this.let("Math.cos(" + turn + ")*" + far), s = this.let("Math.sin(" + turn + ")*" + far); return base.map((v, k) => this.let(v + "+U.across(" + w.join() + "," + k + ")*" + c + "+U.across(" + w.join() + "," + (k + 3) + ")*" + s)); }
      case "seek": { const to = this.three(a[0]), p = this.attr("p"), d = to.map((v, k) => this.let(v + "-" + p[k])), n = this.let(this.one(a[1]) + "/(" + long(d) + "+0.05)"); return scaled(d, [n]); }
    }
    return this.fail("there is no " + f + "()");
  }
}

function fieldOf(spec) {
  const half = (numbersOf(spec.halfExtents ?? 1) ?? [1]), h = half.length === 1 ? [half[0], half[0], half[0]] : half, size = (Array.isArray(spec.resolution) ? spec.resolution : [spec.resolution ?? 16, spec.resolution ?? 16, spec.resolution ?? 16]).map((v) => Math.max(2, Math.min(64, v | 0))), whole = size[0] * size[1] * size[2];
  if (spec.data) { if (spec.data.length % whole) throw new Error("field(): the data does not fit its resolution"); return { half: h, size, data: Float32Array.from(spec.data), wide: spec.data.length / whole }; }
  if (typeof spec.sample !== "function") throw new Error("field() needs data or sample");
  let data = null, wide = 1, n = 0;
  for (let k = 0; k < size[2]; k++) for (let j = 0; j < size[1]; j++) for (let i = 0; i < size[0]; i++) { const at = [i, j, k].map((v, x) => ((v / (size[x] - 1)) * 2 - 1) * h[x]), got = numbersOf(spec.sample(at[0], at[1], at[2])); data ??= new Float32Array(whole * (wide = got.length)); data.set(got, n); n += wide; }
  return { half: h, size, data, wide };
}

export const HEADS = {
  birth: ["let px=bx,py=by,pz=bz,vx=ex,vy=ey,vz=ez;const nx=D[o+8],ny=D[o+9],nz=D[o+10],age=0;", ""],
  tick: ["for(let i=0;i<top;i++){if(!L[i])continue;const o=i*S,id=I[i],age=D[o+6]+dt,life=D[o+7],nx=D[o+8],ny=D[o+9],nz=D[o+10];let px=D[o],py=D[o+1],pz=D[o+2],vx=D[o+3],vy=D[o+4],vz=D[o+5];D[o+6]=age;", "}"],
  draw: ["for(let i=0;i<top;i++){if(!L[i])continue;const o=i*S,q=i*W,id=I[i],age=D[o+6],life=D[o+7],px=D[o],py=D[o+1],pz=D[o+2],vx=D[o+3],vy=D[o+4],vz=D[o+5],nx=D[o+8],ny=D[o+9],nz=D[o+10];", "}"],
};
const pairOf = (pair, what, pop) => { if (!pair) return null; if (!pair.every((v) => typeof v === "number" && Number.isFinite(v))) throw new Error("pop " + pop.name + ": " + what + " needs plain numbers"); return pair; };
class PopPlan {
  constructor(data, book, salt) {
    Object.assign(this, { name: data.name, data, book, salt, cols: new Map(), wide: BASE, extras: new Map(), outWide: OUT_WIDE, pulls: [], starts: new Set() });
    this.life = pairOf(data.lifetime, "life", data); this.burst = data.burst ? { count: pairOf(data.burst.count, "burst", data), every: pairOf(data.burst.every, "every", data) } : null;
    if (!data.count && !data.rate && !data.when && !this.burst) this.burst = { count: [1, 1], every: null };
    this.whenCount = data.when ? pairOf(data.when.count, "count", data) : null;
    this.rides = data.space === "local" || Boolean(!data.space && data.count && !data.lifetime && !data.wrap);
    this.wrap = data.wrap === null || data.wrap === undefined ? null : typeof data.wrap === "number" ? [data.wrap, data.wrap, data.wrap] : data.wrap.length === 1 ? [data.wrap[0], data.wrap[0], data.wrap[0]] : data.wrap;
    this.bySegment = data.on?.shape === "path" && data.render.some((sink) => sink.align === "segment");
    this.isRead = false;
  }
  column(name, wide) { let its = this.cols.get(name); if (!its) { its = { at: this.wide, wide }; this.cols.set(name, its); this.wide += wide; } return its; }
  extra(name, wide) { let its = this.extras.get(name); if (!its) { its = { at: this.outWide, wide }; this.extras.set(name, its); this.outWide += wide; } return its; }
  wideOf(name) {
    if (CHANNEL[name]) return CHANNEL[name][1];
    if (name === "rand" || name === "size") return 1;
    if (name === "localP") return 3;
    if (this.cols.has(name)) return this.cols.get(name).wide;
    const gen = new Gen(this.book, this, "draw"), e = this.data.init[name] ?? this.data.attrs[name] ?? this.data[name];
    if (!isExpr(e)) throw new Error("pop " + this.name + " has no attribute '" + name + "' for parent()");
    return gen.ev(e).length;
  }
  pull(name, to, from) {
    if (this.pulls.some((one) => one.name === name)) return;
    const its = { name, to: to.at, wide: to.wide, kind: "D", at: 0, turns: name === "p" ? 1 : name === "v" || name === "normal" ? 2 : 0 };
    if (CHANNEL[name]) its.at = CHANNEL[name][0]; else if (name === "rand") its.kind = "rand"; else if (name === "localP") its.kind = "local"; else if (name === "size") { its.kind = "V"; its.at = OUT.size; from.isRead = true; } else if (from.cols.has(name) || name in from.data.init) its.at = from.column(name, to.wide).at; else { its.kind = "V"; its.at = from.extra("keep " + name, to.wide).at; from.isRead = true; }
    this.pulls.push(its);
  }
  birthWords() {
    const { data, book } = this, g = new Gen(book, this, "birth"), h = new Gen(book, this, "inherit"), put = (gen) => { const words = gen.lines.join(""); gen.lines.length = 0; return words; }, { on } = data;
    let words = HEADS.birth[0];
    g.done = new Set(); this.starts = new Set(["v"]);
    const life = this.life ? g.let(g.num(this.life[0]) + "+" + g.num(Math.max(0, this.life[1] - this.life[0])) + "*" + g.roll()) : String(FOREVER);
    words += put(g) + "const life=" + life + ";";
    if (on) {
      const lift = g.one(on.lift ?? 0), far = (v, or = 1) => g.one(v ?? or);
      let at;
      if (on.shape === "disc") { const turn = g.let(g.roll() + "*" + TAU), r = g.let("Math.sqrt(" + g.roll() + ")*" + far(on.r) + "+" + far(on.jitter, 0) + "*(" + g.roll() + "*2-1)"); at = ["Math.cos(" + turn + ")*" + r, lift, "Math.sin(" + turn + ")*" + r]; }
      else if (on.shape === "sphere") { const way = g.direction(), r = g.let("Math.cbrt(" + g.roll() + ")*" + far(on.radius)); at = way.map((v, k) => v + "*" + r + (k === 1 ? "+" + lift : "")); }
      else if (on.shape === "box") { const half = Array.isArray(on.halfExtents) ? on.halfExtents : [on.halfExtents, on.halfExtents, on.halfExtents]; at = [0, 1, 2].map((k) => "(" + g.roll() + "*2-1)*" + far(half[k] ?? half[0]) + (k === 1 ? "+" + lift : "")); }
      else if (on.shape === "arc") {
        const roll = g.roll(), sweep = on.sweep === undefined ? null : g.one(on.sweep), since = data.rate ? "(Math.max(0,E[0]-" + g.num(data.window?.[0] ?? 0) + ")%" + g.num(this.life?.[1] || FOREVER) + ")" : "0";
        const share = sweep === null ? roll : g.let(roll + "+U.step(" + sweep + ",1e-6)*((" + since + "/Math.max(" + sweep + ",1e-6))%1-" + roll + ")");
        const turn = g.let("(" + share + "-0.5)*" + far(on.angle, Math.PI / 2)), r = on.thickness === undefined ? far(on.radius) : g.let(far(on.radius) + "+(" + g.roll() + "-0.5)*" + far(on.thickness));
        at = ["Math.sin(" + turn + ")*" + r, lift, "Math.cos(" + turn + ")*" + r];
      }
      else if (on.shape === "line") { const t = g.let("(" + g.roll() + "-0.5)*" + far(on.length)), axis = on.axis ?? [1, 0, 0]; at = [0, 1, 2].map((k) => t + "*" + far(axis[k], 0) + (k === 1 ? "+" + lift : "")); }
      else if (on.shape === "point") at = ["0", lift, "0"];
      else if (on.shape === "path") {
        const n = book.paths.push(pathFrom(on.points, on)) - 1, seg = this.column("seg", 3), t = g.roll(), way = this.column("along", 1);
        g.lines.push(this.bySegment ? "U.segment(X.paths[" + n + "],nth);" : "U.along(X.paths[" + n + "]," + t + ");", "D[o+" + way.at + "]=" + (this.bySegment ? "(nth%Math.max(1,X.paths[" + n + "].count))/Math.max(1,X.paths[" + n + "].count)" : t) + ";", ...[0, 1, 2].map((k) => "D[o+" + (seg.at + k) + "]=U.Q[" + (3 + k) + "];"));
        const placed = book.paths[n].isPlaced;
        at = [0, 1, 2].map((k) => "U.Q[" + k + "]" + (k === 1 ? "+" + lift : "") + (placed ? "+" + g.num(book.paths[n].away[k]) + "-E[" + (E.anchor + k) + "]" : ""));
      } else throw new Error("pop " + this.name + ": there is no shape '" + on.shape + "'");
      words += put(g) + at.map((v, k) => "p" + "xyz"[k] + "+=" + v + ";").join("");
    }
    if (data.inherit.p) { const got = h.three(data.inherit.p); words += put(h) + got.map((v, k) => "p" + "xyz"[k] + "=" + v + ";").join(""); }
    if (data.init.p) { const got = g.three(data.init.p), base = places(data.init.p) || this.rides ? "" : "+E["; words += put(g) + got.map((v, k) => "p" + "xyz"[k] + "=" + v + (base ? base + (E.anchor + k) + "]" : "") + ";").join(""); }
    if (data.inherit.v) { const got = h.three(data.inherit.v); words += put(h) + got.map((v, k) => "v" + "xyz"[k] + "+=" + v + ";").join(""); }
    if (data.init.v) { const got = g.three(data.init.v); words += put(g) + got.map((v, k) => "v" + "xyz"[k] + "+=" + v + ";").join(""); }
    g.done.add("v");
    for (const name in data.inherit) if (name !== "p" && name !== "v") { const got = h.ev(data.inherit[name]), its = this.column(name, got.length); words += put(h) + got.map((v, k) => "D[o+" + (its.at + k) + "]=" + v + ";").join(""); if (!(name in data.init)) g.born.set(name, got); }
    for (const name in data.init) if (name !== "p" && name !== "v") g.start(name);
    return words + put(g) + "D[o]=px;D[o+1]=py;D[o+2]=pz;D[o+3]=vx;D[o+4]=vy;D[o+5]=vz;D[o+6]=0;D[o+7]=life;";
  }
  tickWords() {
    const { data } = this, g = new Gen(this.book, this, "tick"), push = data.accel ? g.three(data.accel) : null, pace = data.vel ? g.three(data.vel) : null, at = data.pos ? g.three(data.pos) : null, isPlaced = at && places(data.pos);
    const set = (name, op, list, tail = "") => list.map((v, k) => name + "xyz"[k] + op + v + tail + ";").join("");
    return HEADS.tick[0] + g.lines.join("") + (push ? set("v", "+=", push, "*dt") : "") + (pace ? set("v", "=", pace) : "") +
      (at ? "const qx=px,qy=py,qz=pz;" + at.map((v, k) => "p" + "xyz"[k] + "=" + v + (isPlaced || this.rides ? "" : "+E[" + (E.anchor + k) + "]") + ";").join("") + (pace ? "" : "if(dt>0&&age>dt*1.5){vx=(px-qx)/dt;vy=(py-qy)/dt;vz=(pz-qz)/dt;}") : set("p", "+=", ["vx", "vy", "vz"], "*dt")) + "D[o]=px;D[o+1]=py;D[o+2]=pz;D[o+3]=vx;D[o+4]=vy;D[o+5]=vz;}";
  }
  drawWords() {
    const { data, book } = this, g = new Gen(book, this, "draw"), put = (at, list) => list.map((v, k) => "V[q+" + (at + k) + "]=" + v + ";").join("");
    const read = (name) => (data[name] ? g.ev(data[name]) : g.attr(name)), size = read("size"), colour = read("color"), alpha = read("alpha"), wide = (list) => (list.length === 1 ? [list[0], list[0], list[0]] : [list[0], list[1], list[2] ?? "0"]), or = (name, value) => (data[name] || this.cols.has(name) ? read(name) : value), slide = or("uvOffset", ["0", "0"]);
    let words = put(OUT.size, [size[0]]) + put(OUT.color, wide(colour)) + put(OUT.alpha, [colour.length > 3 ? alpha[0] + "*" + colour[3] : alpha[0]]) + put(OUT.rotation, [or("rotation", ["0"])[0]]) + put(OUT.aspect, [or("aspect", ["1"])[0]]) + put(OUT.frame, [or("frame", ["0"])[0]]) + put(OUT.erode, [or("erode", ["0"])[0]]) + put(OUT.uvOffset, [slide[0], slide[1] ?? "0"]);
    data.render.forEach((sink, n) => {
      const wants = sink.kind === "ribbon" ? { width: 1, color: 3 } : sink.kind === "light" ? { color: 3, intensity: 1, radius: 1 } : { glow: 1 };
      for (const name in wants) if (sink[name] !== undefined && sink[name] !== null) { const got = g.ev(sink[name]); words += put(this.extra(n + " " + name, wants[name]).at, wants[name] === 1 ? [got[0]] : wide(got)); }
      Object.keys(sink.params ?? {}).slice(0, 4).forEach((name, k) => { words += put(this.extra(n + " params", 4).at + k, [g.one(sink.params[name])]); });
    });
    for (const [name, its] of this.extras) if (name.startsWith("keep ")) words += put(its.at, g.attr(name.slice(5)));
    return HEADS.draw[0] + g.lines.join("") + "V[q]=px;V[q+1]=py;V[q+2]=pz;" + words + "}";
  }
  emitWords() {
    const { data } = this, g = new Gen(this.book, this, "emit"), wants = [data.count, data.rate, data.when?.rate ?? null, data.delay, data.bounce, data.inheritVelocity], out = wants.map((e, k) => (e === null || e === undefined ? "" : "R[" + k + "]=" + g.one(e) + ";")).join("");
    return "const id=E[" + E.seed + "];" + g.lines.join("") + out;
  }
}

const compiled = new Map();
const functionOf = (args, words) => { const key = args + "|" + words; let its = compiled.get(key); if (!its) { if (compiled.size > 2000) compiled.clear(); compiled.set(key, (its = new Function("U", "return function(" + args + "){" + words + "}")(TOOLS))); } return its; };
export function planOf(data, params, facts) {
  if (data?.fx !== 1) throw new Error("an effect gives back fx(…populations)");
  const book = new Book(params, facts);
  book.pops = new Map(data.pops.map((pop, k) => [pop.name, new PopPlan(pop, book, k)]));
  let texts = null, before = -1;
  for (let turn = 0; turn < 5; turn++) {
    book.reset();
    texts = [...book.pops.values()].map((pop) => { pop.pulls = []; return { pop, birth: pop.birthWords(), tick: pop.tickWords(), emit: pop.emitWords() }; });
    for (const text of texts) text.draw = text.pop.drawWords();
    const now = [...book.pops.values()].reduce((sum, pop) => sum + pop.wide + pop.outWide, 0);
    if (now === before) break;
    before = now;
  }
  for (const { pop, birth, tick, emit, draw } of texts) { pop.words = { birth, tick, draw }; pop.birth = functionOf("K,P,E,D,o,id,X,bx,by,bz,ex,ey,ez,nth", birth); pop.tick = functionOf("K,P,E,D,I,L,top,dt,X,S", tick); pop.draw = functionOf("K,P,E,D,V,I,L,top,X,S,W", draw); pop.emit = functionOf("K,P,E,X,R", emit); }
  return { book, pops: [...book.pops.values()], follow: data.follow, constants: Float64Array.from(book.constants), has: (params_) => shapeOfParams(book, params_) };
}

const at3 = new Float64Array(3), turned3 = new Float64Array(3), scratchV = new Vector3(), scratchS = new Vector3(), ray = { from: { x: 0, y: 0, z: 0 }, way: { x: 0, y: 0, z: 0 }, options: { distance: 1, maxDistance: 1, ignoreSelf: true } };
const between = (pair, r) => pair[0] + (pair[1] - pair[0]) * r;
export const rounded = (pair, r) => Math.floor(pair[0] + (pair[1] + 1 - pair[0]) * r * 0.999999);
let rays = 0;

const SLOW = 0.05, DROWSY = 0.1, STEPS_A_SECOND = 30;
class Crowd {
  constructor(effect, plan) {
    Object.assign(this, { effect, plan, data: plan.data, S: plan.wide, W: plan.outWide, room: 0, top: 0, alive: 0, free: [], heirs: [], owed: 0, fired: 0, nextBurst: null, isBegun: false, R: new Float64Array(6), low: new Float64Array(3), high: new Float64Array(3), big: 1, sinks: null, origin: null });
    this.most = Math.min(this.data.max ?? Infinity, POP_CAPS[desk.quality] ?? 24000);
    this.grow(16);
  }
  grow(n) {
    const room = Math.max(16, Math.min(this.most + 1, Math.max(this.room * 2, n))), more = (Type, had, wide) => { const next = new Type(room * wide); if (had) next.set(had); return next; };
    this.D = more(Float32Array, this.D, this.S); this.V = more(Float32Array, this.V, this.W); this.I = more(Int32Array, this.I, 1); this.L = more(Uint8Array, this.L, 1);
    if (this.data.when?.on === "lives") { this.of = more(Int32Array, this.of, 1); this.ofId = more(Int32Array, this.ofId, 1); }
    this.room = room;
  }
  born(parent = null, slot = 0, spot = null) {
    const { effect, plan, S, data } = this, { E: env } = effect;
    if (this.alive >= this.most || total.alive >= (CAPS[desk.quality] ?? 60000)) { total.refused++; return -1; }
    const i = this.free.length ? this.free.pop() : this.top++;
    if (i >= this.room) this.grow(i + 1);
    const { D } = this, o = i * S, id = Math.imul(effect.seed ^ Math.imul(++effect.serial, 0x9e3779b1), 0x5bd1e995) ^ (plan.salt * 7919);
    this.I[i] = id; this.L[i] = 1; this.alive++; total.alive++;
    D.fill(0, o, o + S); D[o + 9] = 1; D[o + FLOOR] = NaN;
    this.V.fill(0, i * this.W, (i + 1) * this.W);
    if (parent) { const from = slot * parent.S; for (let k = 0; k < 3; k++) D[o + 8 + k] = parent.D[from + 8 + k]; this.draw(i, parent, slot); if (this.of) { this.of[i] = slot; this.ofId[i] = parent.I[slot]; } }
    let bx = 0, by = 0, bz = 0, ex = 0, ey = 0, ez = 0;
    if (spot) { if (plan.rides) { effect.toLocal(spot, 1, at3); bx = at3[0]; by = at3[1]; bz = at3[2]; } else { bx = spot[0]; by = spot[1]; bz = spot[2]; } }
    else if (parent && !data.on) { this.copyTurned(parent, slot, 0, 1, at3); bx = at3[0]; by = at3[1]; bz = at3[2]; }
    else if (!plan.rides) { bx = env[2]; by = env[3]; bz = env[4]; const share = this.R[5]; ex = env[5] * share; ey = env[6] * share; ez = env[7] * share; }
    plan.birth(effect.plan.constants, effect.P, env, D, o, id, effect.X, bx, by, bz, ex, ey, ez, this.fired++);
    return i;
  }
  copyTurned(parent, slot, at, turns, out) {
    const from = slot * parent.S + at, { D } = parent;
    turned3[0] = D[from]; turned3[1] = D[from + 1]; turned3[2] = D[from + 2];
    if (parent.plan.rides === this.plan.rides) { out[0] = turned3[0]; out[1] = turned3[1]; out[2] = turned3[2]; } else if (parent.plan.rides) this.effect.toWorld(turned3, turns === 1 ? 1 : 0, out); else this.effect.toLocal(turned3, turns === 1 ? 1 : 0, out);
  }
  draw(i, parent, slot) {
    const { D, S, plan } = this, o = i * S;
    for (const { kind, at, to, wide, turns } of plan.pulls) {
      if (turns) { this.copyTurned(parent, slot, at, turns, at3); D[o + to] = at3[0]; D[o + to + 1] = at3[1]; D[o + to + 2] = at3[2]; }
      else if (kind === "D") for (let k = 0; k < wide; k++) D[o + to + k] = parent.D[slot * parent.S + at + k];
      else if (kind === "V") for (let k = 0; k < wide; k++) D[o + to + k] = parent.V[slot * parent.W + at + k];
      else if (kind === "rand") D[o + to] = roll(parent.I[slot], 9999);
      else for (let k = 0; k < 3; k++) D[o + to + k] = parent.D[slot * parent.S + k] - (parent.plan.rides ? 0 : this.effect.E[2 + k]);
    }
  }
  heir(parent, slot, isBirth = false) {
    const { when } = this.data, id = parent.I[slot] ^ (this.plan.salt * 104729);
    if (when.probability < 1 && roll(id, 71) >= when.probability) return;
    for (let n = rounded(this.plan.whenCount, roll(id, 72)); n > 0; n--) if (this.born(parent, slot) < 0) return;
    if (isBirth) this.isBegun = true;
  }
  die(i) {
    for (const child of this.heirs) if (child.data.when.on === "dies") child.heir(this, i);
    this.L[i] = 0; this.free.push(i); this.alive--; total.alive--;
  }
  clear() { total.alive -= this.alive; this.alive = 0; this.top = 0; this.free.length = 0; this.L.fill(0); this.owed = 0; this.nextBurst = null; this.isBegun = false; }
  emit(dt) {
    const { effect, plan, data, R } = this, t = effect.time, { when, window } = data;
    plan.emit(effect.plan.constants, effect.P, effect.E, effect.X, R);
    if (when) {
      if (when.on !== "lives") return;
      const parent = this.origin;
      if (this.owedBy.length < parent.room) { const more = new Float32Array(parent.room); more.set(this.owedBy); this.owedBy = more; }
      if (when.rate === null) { for (let i = 0; i < parent.top; i++) if (parent.L[i] && this.owedBy[i] !== parent.I[i] % 8388593) { this.owedBy[i] = parent.I[i] % 8388593; this.heir(parent, i); } return; }
      for (let i = 0; i < parent.top; i++) { if (!parent.L[i]) { this.owedBy[i] = 0; continue; } this.owedBy[i] += R[2] * dt; while (this.owedBy[i] >= 1) { this.owedBy[i]--; if (!effect.isStopping) this.heir(parent, i); } }
      return;
    }
    if (effect.isStopping || t < R[3] || (window && (t < window[0] || t > window[1]))) { if (effect.isStopping && !plan.life) for (let i = 0; i < this.top; i++) if (this.L[i]) this.die(i); return; }
    if (data.count) { const want = Math.min(this.most, Math.round(R[0])); while (this.alive < want && this.born() >= 0); for (let i = this.top - 1; this.alive > want && i >= 0; i--) if (this.L[i]) this.die(i); }
    if (data.rate) { this.owed += Math.max(0, R[1]) * dt; let n = Math.floor(this.owed); this.owed -= n; const env = effect.E, x = env[2], y = env[3], z = env[4], whole = n; for (; n > 0; n--) { const back = (n - 0.5) / whole * dt; env[2] = x - env[5] * back; env[3] = y - env[6] * back; env[4] = z - env[7] * back; const i = this.born(); if (i < 0) break; if (dt > SLOW) this.stagger(i, dt - back); } env[2] = x; env[3] = y; env[4] = z; }
    if (plan.burst) {
      this.nextBurst ??= Math.max(R[3], window?.[0] ?? 0);
      let guard = 8;
      while (t >= this.nextBurst && guard-- > 0) { const turn = ++effect.serial; for (let n = rounded(plan.burst.count, roll(effect.seed ^ plan.salt, turn)); n > 0; n--) if (this.born() < 0) break; this.nextBurst = plan.burst.every ? this.nextBurst + Math.max(1e-3, between(plan.burst.every, roll(effect.seed ^ plan.salt, turn + 0x10000))) : Infinity; }
    }
    this.isBegun = true;
  }
  stagger(i, ahead) { const { D } = this, o = i * this.S; D[o + 6] = -ahead; for (let k = 0; k < 3; k++) D[o + k] -= D[o + 3 + k] * ahead; }
  get expected() { return this.alive; }
  get isOver() { return this.alive === 0 && this.isSpent; }
  get isSpent() {
    const { data, plan, effect, R } = this;
    if (data.when) return data.when.on !== "pulse" || effect.isStopping;
    if (effect.isStopping || (data.window && effect.time > data.window[1])) return true;
    return !data.count && !data.rate && this.nextBurst === Infinity && effect.time >= R[3];
  }
  tick(dt) {
    const { effect, plan, D, I, L, S } = this;
    if (!this.alive) return;
    if (this.of && plan.pulls.length) { const parent = this.origin; for (let i = 0; i < this.top; i++) if (L[i]) { const slot = this.of[i]; if (parent.L[slot] && parent.I[slot] === this.ofId[i]) this.draw(i, parent, slot); } }
    plan.tick(effect.plan.constants, effect.P, effect.E, D, I, L, this.top, dt, effect.X, S);
    this.settle(dt);
  }
  settle(dt) {
    const { effect, plan, data, L, S, low, high, R } = this, { wrap } = plan, { floor, collide } = data, env = effect.E, ax = plan.rides ? 0 : env[2], ay = plan.rides ? 0 : env[3], az = plan.rides ? 0 : env[4], turn = desk.frame & 3;
    low.fill(Infinity); high.fill(-Infinity);
    for (let i = 0, top = this.top; i < top; i++) {
      if (!L[i]) continue;
      const { D } = this, o = i * S;
      if (D[o + 6] >= D[o + 7]) { this.die(i); continue; }
      if (wrap) { D[o] = ax + wrapped(D[o] - ax, wrap[0]); D[o + 1] = ay + wrapped(D[o + 1] - ay, wrap[1]); D[o + 2] = az + wrapped(D[o + 2] - az, wrap[2]); }
      if (floor && !this.meetFloor(i, o, dt, floor, R[4])) continue;
      if (collide && ((i + turn) & 3) === 0 && rays < 256 && !this.meetThing(i, o, dt, collide, R[4])) continue;
      for (let k = 0; k < 3; k++) { const v = this.D[o + k]; if (v < low[k]) low[k] = v; if (v > high[k]) high[k] = v; }
    }
  }
  meetFloor(i, o, dt, floor, bounce) {
    const { D, plan, effect } = this, env = effect.E, x = D[o] + (plan.rides ? env[2] : 0), z = D[o + 2] + (plan.rides ? env[4] : 0), y = D[o + 1] + (plan.rides ? env[3] : 0), fall = D[o + 4];
    let ground = D[o + FLOOR];
    if (ground !== ground || (y < ground + 0.6 - fall * dt && (D[o + 3] !== 0 || D[o + 5] !== 0 || fall !== 0))) ground = D[o + FLOOR] = effect.X.floor(x, z);
    if (y > ground) return true;
    const normal = effect.X.normal(x, z);
    return this.meet(i, o, floor, bounce, x, ground, z, normal.x, normal.y, normal.z);
  }
  meetThing(i, o, dt, collide, bounce) {
    const { D, plan, effect } = this, { physics } = desk.world.ports ?? {}, x = D[o + 3], y = D[o + 4], z = D[o + 5], pace = Math.sqrt(x * x + y * y + z * z);
    if (!physics?.raycast || pace < 1e-3) return true;
    rays++;
    turned3[0] = D[o]; turned3[1] = D[o + 1]; turned3[2] = D[o + 2]; if (plan.rides) effect.toWorld(turned3, 1, at3); else at3.set(turned3);
    const { from, way, options } = ray;
    from.x = at3[0]; from.y = at3[1]; from.z = at3[2]; way.x = x / pace; way.y = y / pace; way.z = z / pace; options.distance = options.maxDistance = pace * dt * 4 + 0.02;
    const hit = physics.raycast(effect.place, from, way, options, effect.row);
    if (!hit) return true;
    const n = hit.normal ?? { x: 0, y: 1, z: 0 }, d = hit.distance ?? options.distance, nx = n.x ?? n[0], ny = n.y ?? n[1], nz = n.z ?? n[2];
    return this.meet(i, o, collide, bounce, from.x + way.x * d + nx * 0.005, from.y + way.y * d + ny * 0.005, from.z + way.z * d + nz * 0.005, nx, ny, nz);
  }
  meet(i, o, kind, bounce, x, y, z, nx, ny, nz) {
    const { D, plan, effect } = this;
    at3[0] = x; at3[1] = y; at3[2] = z; if (plan.rides) effect.toLocal(at3, 1, at3);
    D[o] = at3[0]; D[o + 1] = at3[1] + 0.004; D[o + 2] = at3[2]; D[o + 8] = nx; D[o + 9] = ny; D[o + 10] = nz;
    if (kind === "die") { this.die(i); return false; }
    if (kind === "bounce") { const into = D[o + 3] * nx + D[o + 4] * ny + D[o + 5] * nz; if (into < 0) { const share = this.data.bounce ? bounce : 0.5, keep = 0.5 + 0.5 * share; for (let k = 0; k < 3; k++) { const n = k === 0 ? nx : k === 1 ? ny : nz, v = D[o + 3 + k], down = into * n; D[o + 3 + k] = (v - down) * keep - down * share; } if (-into * share < 0.15) D[o + 4] = Math.max(0, D[o + 4]); } return true; }
    if (kind !== "stick") throw new Error("pop " + plan.name + ": floor and collide are die, stick or bounce");
    D[o + 3] = D[o + 4] = D[o + 5] = 0;
    return true;
  }
  show() {
    if (!this.alive) return;
    const { effect, plan, D, V, I, L, S, W } = this;
    plan.draw(effect.plan.constants, effect.P, effect.E, D, V, I, L, this.top, effect.X, S, W);
    let big = 0;
    for (let i = 0; i < this.top; i++) { if (!L[i]) continue; const q = i * W; if (V[q + 3] > big) big = V[q + 3]; if (plan.rides) { effect.toWorld(V, 1, at3, q); V[q] = at3[0]; V[q + 1] = at3[1]; V[q + 2] = at3[2]; } }
    this.big = big;
  }
  isSeen() {
    if (!this.alive) return false;
    const { low, high, plan, effect } = this, { planes } = main;
    if (low[0] > high[0]) return true;
    for (let k = 0; k < 3; k++) at3[k] = (low[k] + high[k]) / 2;
    if (plan.rides) effect.toWorld(at3, 1, at3);
    const r = Math.hypot(high[0] - low[0], high[1] - low[1], high[2] - low[2]) / 2 + Math.max(1, this.big * 2) + this.reach;
    for (let k = 0; k < planes.length; k += 4) if (planes[k] * at3[0] + planes[k + 1] * at3[1] + planes[k + 2] * at3[2] + planes[k + 3] < -r) return false;
    return true;
  }
}
const wrapped = (v, half) => (half <= 0 || (v >= -half && v <= half) ? v : v - 2 * half * Math.floor((v + half) / (2 * half)));

const DOWN = { x: 0, y: -9.81, z: 0 }, UPRIGHT = { x: 0, y: 1, z: 0 };
const seedOf = (text) => { let h = 2166136261; for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619); return h | 0; };
const programs = new Map(), plans = new Map();
export const effects = new Set(), byId = new Map();
export class Effect {
  constructor({ script, params = {}, seed, id = "", row = null, its = null, place = null, position = null, attachTo = null, where: said = "an effect", order = null, sourceId = null, tags = null }) {
    if (tags !== null && !(Array.isArray(tags) && tags.every((tag) => typeof tag === "string"))) throw new Error("an effect's tags are a list of words");
    Object.assign(this, { script, params, id, row, its, place, attachTo, where: said, order, sourceId, tags: tags ?? [], seed: typeof seed === "number" ? seed | 0 : seedOf(String(id)), time: 0, serial: 0, crowds: [], plan: null, isStopping: false, isPaused: false, isOff: false, isOver: false, driven: null, E: new Float64Array(FIXED), P: new Float64Array(0), M: new Matrix4(), pulses: [], pulseWides: {}, turn: 0, rest: 0, isDrowsy: false, canDrowse: false, isNew: true, hidden: false, mask: 0xffffffff });
    if (position) this.M.setPosition(position.x ?? position[0], position.y ?? position[1], position.z ?? position[2]);
    if (attachTo) { const on = desk.world.row(attachTo), m = on && shown[on.num]?.matrix; if (m) this.hang = new Matrix4().copy(bare(m, new Matrix4())).invert().multiply(this.M); }
    this.X = { paths: [], fields: [], floor: (x, z) => { const ground = this.ground(); return ground ? ground.heightAt(x, z) : -1e9; }, normal: (x, z) => this.ground()?.normalAt?.(x, z) ?? UPRIGHT };
    effects.add(this);
    if (id) byId.set(id, this);
    this.load();
  }
  ground() { try { return desk.world.ground?.(this.place) ?? null; } catch { return null; } }
  facts() { return { quality: desk.quality, device: deviceNow(), pulses: this.pulseWides }; }
  load() {
    const { script } = this;
    try {
      if (typeof script !== "string") throw new Error("an effect needs a script");
      if (/^\s*fx(\s|$)/.test(script)) { let data = programs.get(script); if (!data) { if (programs.size > 500) programs.clear(); programs.set(script, (data = readProgram(script))); } this.build(data, script); return; }
      const its = moduleOf(script), run = (module) => { if (this.isOver) return; if (typeof module.effect !== "function") throw new Error(script + " exports no effect(ctx)"); this.module = module; this.build(module.effect({ params: { ...this.params }, seed: this.seed, quality: desk.quality, device: deviceNow() }), null); };
      if (its.module) run(its.module); else its.ready.then(run).catch((error) => this.fail(error));
    } catch (error) { this.fail(error); }
  }
  fail(error) { tell(error, this.where); this.drop(); }
  build(data, key) {
    const facts = this.facts(), name = key === null ? null : key + "|" + facts.quality + "|" + facts.device.class + "|" + facts.device.coarse + "|" + JSON.stringify(facts.pulses);
    let plan = null;
    if (name !== null) { const list = plans.get(name); plan = list?.find((one) => one.has(this.params)) ?? null; if (!plan) { plan = planOf(data, this.params, facts); const hasEntity = plan.book.paths.some((path) => path.isPlaced); if (!hasEntity) { if (plans.size > 500) plans.clear(); if (list) list.push(plan); else plans.set(name, [plan]); } } } else plan = planOf(data, this.params, facts);
    const had = this.crowds, held = this.plan;
    this.plan = plan; this.source = data; this.sourceKey = key;
    this.X.paths = plan.book.paths; this.X.fields = plan.book.fields;
    const env = new Float64Array(plan.book.wide); env.set(this.E.subarray(0, FIXED)); this.E = env; env[E.seed] = Math.abs(this.seed % 100003);
    this.fill();
    const swarms = this.isPlain ? plan.pops.map(() => false) : swarmsOf(plan, this.P, this.E, this.X), fits = held && had.length === swarms.length && had.every((crowd, k) => Boolean(crowd.isSwarm) === swarms[k]) && held.pops.length === plan.pops.length && plan.pops.every((pop, k) => pop.name === held.pops[k].name && pop.wide === held.pops[k].wide && pop.outWide === held.pops[k].outWide && pop.data.render.length === held.pops[k].data.render.length);
    if (fits) had.forEach((crowd, k) => { crowd.plan = plan.pops[k]; crowd.data = crowd.plan.data; crowd.sinks.forEach((sink, n) => sink.renew?.(crowd.data.render[n])); });
    else {
      for (const crowd of had) dropCrowd(crowd);
      const named = new Map();
      this.hasSwarm = swarms.includes(true); this.swarms = null;
      this.crowds = plan.pops.map((pop, k) => { const crowd = swarms[k] ? new Swarm(this, pop) : new Crowd(this, pop); named.set(pop.name, crowd); return crowd; });
      for (const crowd of this.crowds) { const from = crowd.data.when?.pop; if (from) { crowd.origin = named.get(from); crowd.origin.heirs.push(crowd); crowd.owedBy = new Float32Array(crowd.origin.room); this.swarms = null; } crowd.reach = crowd.data.render.reduce((most, sink) => Math.max(most, (typeof sink.stretch === "number" ? sink.stretch * 4 : 0), typeof sink.length === "number" ? sink.length : 0), 0); crowd.sinks = crowd.data.render.map((sink, n) => sinkFor(crowd, sink, n)); crowd.isWatched = crowd.isSwarm === true || crowd.sinks.some((sink) => sink.isAlways); }
      this.canDrowse = this.crowds.some((crowd) => !crowd.isWatched) && this.crowds.every((crowd) => !(crowd.isWatched && (crowd.origin || crowd.heirs?.length)) && !(crowd.data.render.some((sink) => sink.kind === "ribbon")) && !crowd.plan.burst);
    }
  }
  fill() { const { book } = this.plan; if (this.P.length !== Math.max(1, book.paramWide)) this.P = new Float64Array(Math.max(1, book.paramWide)); for (const [name, { at, count }] of book.paramAt) if (count) this.P.set(numbersOf(this.params[name]), at); }
  setParams(params) {
    this.params = params ?? {};
    if (!this.plan) return;
    try { if (this.module) this.build(this.module.effect({ params: { ...this.params }, seed: this.seed, quality: desk.quality, device: deviceNow() }), null); else { const fits = this.plan.has(this.params); if (fits) this.fill(); if (!fits || (!this.isPlain && this.crowds.some((crowd) => !crowd.isSwarm) && swarmsOf(this.plan, this.P, this.E, this.X).some((isLarge, k) => isLarge && !this.crowds[k].isSwarm))) this.build(this.source, this.sourceKey); } } catch (error) { this.fail(error); }
  }
  toWorld(p, isPoint, out, at = 0) { const m = this.M.elements, x = p[at], y = p[at + 1], z = p[at + 2]; out[0] = m[0] * x + m[4] * y + m[8] * z + isPoint * m[12]; out[1] = m[1] * x + m[5] * y + m[9] * z + isPoint * m[13]; out[2] = m[2] * x + m[6] * y + m[10] * z + isPoint * m[14]; }
  toLocal(p, isPoint, out) { const m = this.M.elements, x = p[0] - isPoint * m[12], y = p[1] - isPoint * m[13], z = p[2] - isPoint * m[14]; out[0] = m[0] * x + m[1] * y + m[2] * z; out[1] = m[4] * x + m[5] * y + m[6] * z; out[2] = m[8] * x + m[9] * y + m[10] * z; }
  aim() {
    const follow = this.plan?.follow;
    if (follow === "camera") this.M.makeTranslation(main.eye[0], main.eye[1], main.eye[2]);
    else if (follow === "player") { const me = desk.world.localPlayer?.(), m = me && shown[me.num]?.matrix.elements; if (m) this.M.makeTranslation(m[12], m[13], m[14]); else this.M.makeTranslation(main.eye[0], main.eye[1], main.eye[2]); }
    else if (follow) { this.fail(new Error("an effect follows the player or the camera, not '" + follow + "'")); }
    else if (this.its) bare(this.its.matrix, this.M);
    else if (this.attachTo) { const on = desk.world.row(this.attachTo), m = on && shown[on.num]?.matrix; if (m) { bare(m, this.M); if (this.hang) this.M.multiply(this.hang); } else this.stop(); }
  }
  environment(dt) {
    const { E: env, plan } = this, { slots } = plan.book, down = gravityOf(this.place);
    env[0] = this.time; env[1] = dt; env[8] = WIND[0] * WIND[2]; env[9] = 0; env[10] = WIND[1] * WIND[2]; env[11] = down.x; env[12] = down.y; env[13] = down.z; env[14] = Math.hypot(down.x, down.y, down.z) || 9.81;
    for (const [name, at] of slots) if (name[0] === "#") env[at] = this.crowds.find((crowd) => crowd.plan.name === name.slice(1))?.expected ?? 0; else { const on = desk.world.named(name.slice(1), this.place), m = on && shown[on.num]?.matrix.elements; if (m) { env[at] = m[12]; env[at + 1] = m[13]; env[at + 2] = m[14]; } else if (!on) tell(new Error("entity(" + name.slice(1) + ") is not there"), this.where); }
  }
  pulse(name, at, data) { for (const key in data ?? {}) { const wide = numbersOf(data[key])?.length ?? 1; if (wide > 1 && this.pulseWides[key] !== wide) { this.pulseWides[key] = wide; this.isStale = true; } } this.pulses.push({ name, at, data }); }
  answer() {
    if (this.isStale) { this.isStale = false; this.build(this.source, this.sourceKey); }
    for (const { name, at, data } of this.pulses) for (const crowd of this.crowds) {
      const { when } = crowd.data;
      if (when?.on !== "pulse" || (when.name !== undefined && when.name !== name)) continue;
      const spot = at ? [at.x ?? at[0], at.y ?? at[1], at.z ?? at[2]] : null;
      if (when.probability < 1 && roll(this.seed, ++this.serial) >= when.probability) continue;
      for (let n = rounded(crowd.plan.whenCount, roll(this.seed, ++this.serial)); n > 0; n--) { const i = crowd.born(null, 0, spot); if (i < 0) break; for (const [key, its] of crowd.plan.cols) if (key.startsWith("pulse.data.")) crowd.D.set((numbersOf(data?.[key.slice(11)]) ?? [0]).slice(0, its.wide), i * crowd.S + its.at); }
    }
    this.pulses.length = 0;
  }
  move(dt) {
    if (!this.plan || this.isOff || this.isOver) return;
    if (typeof this.driven === "number") { const to = this.driven, was = this.wasDriven ?? 0; this.wasDriven = to; dt = Math.max(0, to - was); } else this.wasDriven = undefined;
    if (this.isPaused) dt = 0;
    if (dt <= 0 && !this.isNew) { this.aim(); return; }
    const env = this.E;
    let x = env[2], y = env[3], z = env[4];
    this.aim();
    if (this.isOver) return;
    const m = this.M.elements, far = this.isNew || Math.hypot(m[12] - x, m[13] - y, m[14] - z) > 20 || dt <= 0;
    if (far) { x = m[12]; y = m[13]; z = m[14]; }
    const steps = Math.max(1, Math.min(8, Math.ceil(dt * STEPS_A_SECOND - 1e-6))), h = dt / steps;
    for (let k = 0; k < 3; k++) env[5 + k] = far ? 0 : (m[12 + k] - (k === 0 ? x : k === 1 ? y : z)) / dt;
    this.isNew = false;
    for (let s = 1; s <= steps; s++) {
      this.time += h;
      const share = s / steps;
      env[2] = x + (m[12] - x) * share; env[3] = y + (m[13] - y) * share; env[4] = z + (m[14] - z) * share;
      this.environment(h);
      if (this.pulses.length) { this.isDrowsy = false; this.answer(); }
      const due = (this.rest += h), isResting = this.isDrowsy && due < DROWSY;
      if (!isResting) this.rest = 0;
      if (!this.isDrowsy && due <= h * 1.001) { for (const crowd of this.crowds) crowd.emit(h); for (const crowd of this.crowds) crowd.tick(h); continue; }
      for (const crowd of this.crowds) if (crowd.isWatched) crowd.emit(h);
      for (const crowd of this.crowds) if (crowd.isWatched) crowd.tick(h);
      if (isResting) continue;
      env[1] = due;
      for (const crowd of this.crowds) if (!crowd.isWatched) crowd.emit(due);
      for (const crowd of this.crowds) if (!crowd.isWatched) crowd.tick(due);
      env[1] = h;
    }
    this.isDone = this.crowds.every((crowd) => crowd.isOver);
  }
  stopSwarms() { this.isPlain = true; try { this.build(this.source, this.sourceKey); } catch (error) { this.fail(error); } }
  restart() { for (const crowd of this.crowds) crowd.clear(); this.time = 0; this.isNew = true; this.isDone = false; this.told = false; this.isStopping = false; }
  stop() { this.isStopping = true; }
  drop() { if (this.isOver) return; this.isOver = true; effects.delete(this); if (byId.get(this.id) === this) byId.delete(this.id); for (const crowd of this.crowds) dropCrowd(crowd); this.crowds = []; this.swarms = null; this.floor?.drop(); this.floor = null; }
  state() {
    const populations = this.crowds.map(crowdState), alive = populations.some((its) => its.alive === null) ? null : populations.reduce((sum, its) => sum + its.alive, 0);
    return { alive: alive ?? populations.reduce((sum, its) => sum + (its.alive ?? its.expectedAlive), 0), totalAlive: alive, totalExpectedAlive: populations.reduce((sum, its) => sum + its.expectedAlive, 0), playing: !this.isOff && !this.isPaused && !this.isDone && !this.isOver, populations };
  }
}
const textureName = (its) => { const one = Array.isArray(its) ? its[0] : its; return typeof one === "string" ? one : one?.sheet ?? null; };
const sinkState = (sink) => {
  if (sink.kind === "sprite") return { kind: "sprite", texture: textureName(sink.textures ?? sink.texture) ?? "soft-disc", blend: sink.blend ?? "alpha" };
  if (sink.kind === "mesh") return { kind: "mesh", shape: sink.script ?? sink.shape ?? "box" };
  if (sink.kind === "ribbon") return { kind: "ribbon", texture: textureName(sink.textures ?? sink.texture) };
  const isFixed = sink.radius?.k === "num";
  return { kind: "light", radius: isFixed ? sink.radius.v : 0, ...(isFixed ? {} : { dynamic: true }) };
};
const sizeSpan = (e) => (typeof e === "number" ? [e, e] : e?.k === "num" ? [e.v, e.v] : e?.k === "range" ? [(sizeSpan(e.a)[0] + sizeSpan(e.b)[0]) / 2, Math.max(sizeSpan(e.a)[1], sizeSpan(e.b)[1])] : e?.k === "curve" ? [sizeSpan(e.keys[0][1])[0], Math.max(...e.keys.map((key) => sizeSpan(key[1])[1]))] : [0.1, 0.1]);
function crowdState(crowd) {
  const { plan, data, R, isSwarm } = crowd, mean = plan.life ? (plan.life[0] + plan.life[1]) / 2 : null, held = data.count ? Math.max(0, Math.round(R[0])) : null, [start, peak] = isSwarm ? sizeSpan(data.size?.k === "attr" ? data.init[data.size.n] ?? 0.1 : data.size ?? data.init.size ?? 0.1) : [crowd.top ? crowd.V[3] : 0, crowd.big];
  const burst = plan.burst ? (plan.burst.count[0] + plan.burst.count[1]) / 2 : 0, every = plan.burst?.every ? (plan.burst.every[0] + plan.burst.every[1]) / 2 : 0;
  return { name: plan.name, rate: data.rate ? R[1] : 0, lifetime: plan.life ? { min: plan.life[0], max: plan.life[1] } : null, persistentCount: held, expectedAlive: isSwarm ? crowd.expected : held ?? (data.rate && mean ? R[1] * mean : every && mean ? (burst * mean) / every : burst), alive: isSwarm ? null : crowd.alive, maxParticles: Number.isFinite(crowd.most) ? crowd.most : null, sinks: data.render.map(sinkState), expectedSize: { start, peak } };
}
const dropCrowd = (crowd) => { total.alive -= crowd.alive; crowd.alive = 0; for (const sink of crowd.sinks ?? []) sink.drop?.(); crowd.leave?.(); };
const bareTurn = new Quaternion(), ONES = new Vector3(1, 1, 1);
function bare(from, out) { from.decompose(scratchV, bareTurn, scratchS); return out.compose(scratchV, bareTurn, ONES); }
const gravityOf = (place) => { const data = desk.world.placeRow?.(place)?.data, given = data?.gravity ?? data?.physics?.gravity; if (typeof given === "number") { DOWN.x = 0; DOWN.y = given > 0 ? -given : given; DOWN.z = 0; } else if (given && "y" in given) { DOWN.x = given.x ?? 0; DOWN.y = given.y; DOWN.z = given.z ?? 0; } else { DOWN.x = 0; DOWN.y = desk.world.modeOf?.(place) === "2d-top" ? 0 : -9.81; DOWN.z = 0; } return DOWN; };
const idOf = (given) => given?.id ?? given;
export function isForMe(event) {
  const { audience } = event, place = event.place ?? event.placeId, me = desk.world.localPlayer?.();
  if (place && desk.place && place !== desk.place) return false;
  const only = audience?.player ?? (audience?.kind === "player" ? audience.id : null), spot = audience?.nearby ?? (audience?.kind === "nearby" ? audience.position : null);
  if (only !== null && only !== undefined && idOf(only) !== me?.id) return false;
  if (!spot) return true;
  const feet = me && shown[me.num]?.matrix.elements, x = feet ? feet[12] : main.eye[0], y = feet ? feet[13] : main.eye[1], z = feet ? feet[14] : main.eye[2];
  return Math.hypot(x - (spot.x ?? spot[0]), y - (spot.y ?? spot[1]), z - (spot.z ?? spot[2])) <= (audience.radius ?? 50);
}

const SIDE = 128, LAYERS = 40, edge = (d, wide = 0.03) => soft(sat(0.5 + d / (2 * wide)));
const bumps = (x, y, s) => (noise3(x * 2.2 + s, y * 2.2, s) + noise3(x * 5 + s, y * 5, s + 9) * 0.5 + noise3(x * 11, y * 11 + s, s + 17) * 0.25) / 1.75;
const insidePolygon = (x, y, list) => { let d = Infinity; for (let i = 0; i < list.length; i++) { const [ax, ay] = list[i], [bx, by] = list[(i + 1) % list.length], long = Math.hypot(bx - ax, by - ay); d = Math.min(d, ((bx - ax) * (y - ay) - (by - ay) * (x - ax)) / long); } return d; };
const lens = (x, y, wide, tip) => { const t = sat((y + 0.94) / 1.88); return wide * Math.pow(Math.sin(Math.PI * Math.pow(t, tip)), 0.8) - Math.abs(x); };
export const SHAPES = {
  "soft-disc": (x, y) => [1, soft(sat(1 - Math.hypot(x, y)))],
  "smoke-puff": (x, y) => { const n = bumps(x, y, 3), r = Math.hypot(x, y) + n * 0.28; return [0.82 + 0.18 * bumps(x + 0.3, y + 0.3, 8), soft(sat((0.92 - r) * 1.5)) * (0.8 + 0.2 * n)]; },
  ember: (x, y) => { const r = Math.hypot(x * 1.5, y); return [1, Math.pow(sat(1.02 - r), 0.8) * soft(sat((1 - r) * 2.2))]; },
  mote: (x, y) => [1, soft(sat((0.86 - Math.hypot(x, y)) * 3))],
  "flame-wisp": (x, y) => { const t = sat((y + 0.95) / 1.9), lean = Math.sin(t * 5 + 0.6) * 0.16 * t, wide = 0.58 * Math.pow(Math.sin(Math.PI * Math.pow(t, 0.62)), 0.9) * (1 - t * 0.35); return [1, soft(sat((wide - Math.abs(x - lean)) * 3.2)) * (0.78 + 0.22 * bumps(x, y, 5))]; },
  leaf: (x, y) => { const d = lens(x, y, 0.46, 0.85), rib = Math.min(Math.abs(x), Math.abs(((y - Math.abs(x) * 0.9) * 3.4) % 1) * 0.22 + 0.02); return [0.72 + 0.28 * sat(rib * 14), edge(d)]; },
  droplet: (x, y) => { const t = sat((y + 0.9) / 1.8), wide = 0.42 * Math.pow(1 - t, 0.7) * Math.sqrt(sat(t * 7 + 0.02)); return [0.85 + 0.15 * sat(1 - Math.hypot(x + 0.1, y + 0.45) * 3), soft(sat((wide - Math.abs(x)) * 7))]; },
  snowflake: (x, y) => { const r = Math.hypot(x, y), sixth = Math.PI / 3, turn = Math.abs((((Math.atan2(y, x) % sixth) + sixth * 1.5) % sixth) - sixth / 2), u = r * Math.cos(turn), v = Math.abs(r * Math.sin(turn)); let d = 0.045 - v; for (const at of [0.35, 0.6]) { const p = (u - at) * 0.5 + v * 0.866, q = Math.abs((u - at) * 0.866 - v * 0.5); if (p > 0 && p < 0.28) d = Math.max(d, 0.04 - q); } return [1, edge(Math.min(d, 0.92 - u))]; },
  petal: (x, y) => { const t = sat((y + 0.92) / 1.84), notch = y > 0.6 ? Math.max(0, 0.16 - Math.abs(x)) * (y - 0.6) * 5 : 0; return [0.8 + 0.2 * t, edge(0.62 * Math.pow(Math.sin(Math.PI * Math.pow(t, 1.35)), 0.7) - Math.abs(x) - notch, 0.04)]; },
  stalk: (x, y) => [0.8 + 0.2 * noise1(y * 9) + (x > 0 ? -0.12 : 0), edge(Math.min(0.075 - Math.abs(x - 0.03 * Math.sin(y * 3)), 0.96 - Math.abs(y)), 0.02)],
  chip: (x, y) => [0.78 + 0.22 * sat(noise1(x * 7 + y * 2) + 0.6), edge(insidePolygon(x, y, [[-0.72, -0.5], [0.5, -0.66], [0.8, 0.3], [-0.42, 0.62]]))],
  grain: (x, y) => [0.8 + 0.2 * bumps(x, y, 12), edge(0.66 + bumps(x, y, 31) * 0.4 - Math.hypot(x, y), 0.05)],
  splinter: (x, y) => [0.82 + 0.18 * noise1(x * 30 + 4), edge(insidePolygon(x, y, [[-0.13, -0.95], [0.1, -0.82], [0.14, 0.2], [0.02, 0.97], [-0.1, 0.1]]), 0.02)],
  shard: (x, y) => [0.72 + 0.28 * sat(x * 0.8 + y * 0.4 + 0.5), edge(insidePolygon(x, y, [[-0.62, -0.8], [0.7, -0.42], [0.08, 0.92]]))],
};
const atlas = { texture: null, at: new Map(), owed: [], next: 0 };
function mipLayers(bytes, layer) {
  let side = SIDE, now = bytes;
  for (let mip = 0; ; mip++) {
    atlas.texture.write(now, { mip, z: layer, wide: side, high: side, layers: 1, row: side * 4, rows: side });
    if (side === 1) return;
    const half = side >> 1, next = new Uint8Array(half * half * 4);
    for (let y = 0; y < half; y++) for (let x = 0; x < half; x++) { let a = 0, r = 0, g = 0, b = 0; for (let k = 0; k < 4; k++) { const at = 4 * ((2 * y + (k >> 1)) * side + 2 * x + (k & 1)), w = now[at + 3]; a += w; r += now[at] * w; g += now[at + 1] * w; b += now[at + 2] * w; } const o = 4 * (y * half + x); next[o] = a ? r / a : 255; next[o + 1] = a ? g / a : 255; next[o + 2] = a ? b / a : 255; next[o + 3] = a / 4; }
    now = next; side = half;
  }
}
export function paintShape(name) {
  const bytes = new Uint8Array(SIDE * SIDE * 4), draw = SHAPES[name];
  if (draw) { for (let j = 0; j < SIDE; j++) for (let i = 0; i < SIDE; i++) { const [light, a] = draw(((i + 0.5) / SIDE) * 2 - 1, 1 - ((j + 0.5) / SIDE) * 2), o = 4 * (j * SIDE + i), v = Math.max(0, Math.min(255, light * 255)); bytes[o] = bytes[o + 1] = bytes[o + 2] = v; bytes[o + 3] = Math.max(0, Math.min(255, a * 255)); } return bytes; }
  const lines = flatten(name), [x, y, w, h] = boxOfLines(lines), by = (SIDE - 8) / (Math.max(w, h) || 1), canvas = new OffscreenCanvas(SIDE, SIDE), pen = canvas.getContext("2d");
  pen.translate(SIDE / 2, SIDE / 2); pen.scale(by, by); pen.translate(-x - w / 2, -y - h / 2); pen.fillStyle = "#fff"; pen.fill(new Path2D(name));
  const got = pen.getImageData(0, 0, SIDE, SIDE).data;
  for (let k = 0; k < got.length; k += 4) { bytes[k] = bytes[k + 1] = bytes[k + 2] = 255; bytes[k + 3] = got[k + 3]; }
  return bytes;
}
function layerOf(name) {
  const had = atlas.at.get(name);
  if (had !== undefined) return had;
  atlas.texture ??= new Texture({ wide: SIDE, high: SIDE, layers: LAYERS, mips: mipsOf(SIDE, SIDE) });
  if (atlas.next === LAYERS) throw new Error("more than " + LAYERS + " drawn particle shapes are in use");
  const layer = atlas.next++;
  atlas.at.set(name, layer); atlas.owed.push([name, layer]);
  return layer;
}
const isDrawnShape = (name) => name in SHAPES || /^\s*M\s*[-\d.]/i.test(name);

const manners = new List(Float32Array, 32, 12);
let mannerBuffer = null;
export const mannersNow = () => mannerBuffer;
const GRAIN = 20, KNOT = 16;
const PLACE = ["struct Manner { a: vec4f, b: vec4f, c: vec4f }", "@group(1) @binding(12) var<storage, read> manners: array<Manner>;", "@group(1) @binding(13) var picture: texture_2d_array<f32>;",
  "struct Seen { @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) tint: vec4f, @location(2) @interpolate(flat, either) which: vec2u, @location(3) slide: vec4f, @location(4) more: vec4f }",
  "fn metres_at(at: vec2f) -> f32 { let d = textureLoad(deep, vec2i(at), 0); if (camera.flags.w > 0.0) { return camera.range.x + (1.0 - d) * (camera.range.y - camera.range.x); } return camera.projection[3].z / max(d + camera.projection[2].z, 1e-7); }",
  "fn dust(p: vec3f) -> vec3f { var sum = irradiance(vec3f(0.0, 1.0, 0.0)) * 0.6 + irradiance(vec3f(0.0, -1.0, 0.0)) * 0.4 + scene.sun.rgb * sun_shade(p, scene.sun_to.xyz) * 0.159; let mask = lamp_mask(p); for (var w = 0u; w < 4u; w++) { var bits = mask[w]; while (bits != 0u) { let k = firstTrailingBit(bits); bits &= bits - 1u; let lamp = lamp_of(w * 32u + k, p, vec3f(0.0, 1.0, 0.0)); if (lamp.is_lit) { sum += lamp.radiance * lamp.shadow * 0.159; } } } return sum; }"].join("\n");
const PAINTED = ["fn painted(s: Seen) -> vec4f {",
  "let m = manners[s.which.x]; let blend = u32(m.a.w); let scale = m.b.zw; let turned = s.uv * scale + s.slide.xy; let dx = dpdx(turned) / m.b.xy; let dy = dpdy(turned) / m.b.xy;",
  "let is_inside = all(s.uv >= vec2f(0.0)) && all(s.uv <= vec2f(1.0)); let is_plain = all(scale == vec2f(1.0)) && all(s.slide.xy == vec2f(0.0)); let st = select(fract(turned), clamp(turned, vec2f(0.0), vec2f(1.0)), is_plain);",
  "let frame = floor(s.slide.z); let cell = vec2f(frame - m.b.x * floor(frame / m.b.x), floor(frame / m.b.x)); let size = vec2f(textureDimensions(picture)); let half_ = 0.5 * m.b.xy / size; let at = (cell + clamp(st, half_, 1.0 - half_)) / m.b.xy;",
  "var c = PICK;",
  "if (!is_inside) { c.a = 0.0; } if (s.more.x > 0.0) { c.a *= smoothstep(s.more.x - 0.08, s.more.x + 0.08, c.a * 0.7 + 0.3 * s.tint.a); }",
  "if (s.more.y > 0.0) { let out_ = length(max(abs(s.uv - 0.5) - 0.5, vec2f(0.0))) / s.more.y; let halo = textureSampleLevel(picture, smooth_clamp, (cell + clamp(st, half_, 1.0 - half_)) / m.b.xy, s.which.y, clamp(log2(s.more.y * size.x * 1.5), 0.0, 6.0)).a * max(0.0, 1.0 - out_) * 0.55; c = vec4f(select(vec3f(1.0), c.rgb, c.a > 0.02), max(c.a, halo)); }",
  "var a = c.a * s.tint.a; if (m.a.x > 0.0) { a *= clamp((metres_at(s.clip.xy) - s.more.z) / m.a.x, 0.0, 1.0); } if (a < 0.002) { discard; }",
  "let rgb = c.rgb * s.tint.rgb;",
  "if (blend == 1u) { return vec4f(rgb * a * (1.0 - s.more.w), 0.0); }",
  "if (blend == 2u) { let w = c.a * clamp(s.tint.a, 0.0, 1.0); return vec4f(textureSampleLevel(behind, smooth_clamp, s.clip.xy * camera.size.zw + s.tint.xy * c.a, 0.0).rgb * w, w); }",
  "if (blend == 3u) { return vec4f(mix(vec3f(1.0), rgb, min(a, 1.0)), 1.0); } if (blend == 4u) { return vec4f(rgb * a, 1.0); }",
  "a = min(a, 1.0); return vec4f(mix(rgb, scene.fog.rgb, s.more.w) * a, a); }"].join("\n");
const pick = (isPixel) => (isPixel ? "textureSampleLevel(picture, sharp_clamp, at, s.which.y, 0.0)" : "textureSampleGrad(picture, smooth_clamp, at, s.which.y, dx, dy)");
const GRAINS = ["struct Grain { place: vec4f, tint: vec4f, axis: vec4f, more: vec4f, lay: vec4f }", "@group(1) @binding(10) var<storage, read> grains: array<Grain>;", "@group(1) @binding(11) var<storage, read> turns: array<u32>;",
  "@vertex fn vertex_(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Seen {",
  "let g = grains[turns[n]]; let m = manners[u32(g.more.y)]; let c = vec2f(f32(i == 1u || i == 2u || i == 4u) - 0.5, f32(i == 2u || i == 4u || i == 5u) - 0.5); let align = u32(m.c.x); var p = g.place.xyz; let size = g.place.w; let big = 1.0 + 2.0 * g.lay.w;",
  "var right = camera.world[0].xyz; var up = camera.world[1].xyz; var wide = size * g.more.x; var long = size; let far = length(g.axis.xyz);",
  "if (align == 1u) { right = normalize(vec3f(right.x, 0.0, right.z) + vec3f(1e-6, 0.0, 0.0)); up = vec3f(0.0, 1.0, 0.0); }",
  "else if (align == 2u && far > 1e-6) { up = g.axis.xyz / far; long = select(size + far - 1e-5, far, m.c.w > 0.0); let eye = select(normalize(camera.eye.xyz - p), -camera.ahead.xyz, camera.flags.w > 0.0); let side = cross(up, eye); right = side / max(length(side), 1e-5); }",
  "else if (align == 3u) { let n_ = g.axis.xyz / max(far, 1e-6); right = normalize(cross(select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n_.z) > 0.9), n_)); up = cross(n_, right); p += n_ * 0.012; }",
  "let s = sin(g.axis.w); let k = cos(g.axis.w); if (align != 2u) { let r = right * k + up * s; up = up * k - right * s; right = r; }",
  "p += (right * c.x * wide + up * c.y * long) * big; var o: Seen; o.clip = camera.clip * vec4f(p, 1.0); o.uv = vec2f(c.x, -c.y) * big + 0.5; o.tint = g.tint; if (m.a.y > 0.0) { o.tint = vec4f(o.tint.rgb * dust(g.place.xyz), o.tint.a); } o.which = vec2u(u32(g.more.y), u32(g.more.w)); o.slide = vec4f(g.lay.xy, g.lay.z, 0.0); o.more = vec4f(g.more.z, g.lay.w, dot(p - camera.eye.xyz, camera.ahead.xyz), haze(p)); return o; }",
  "@fragment fn fragment_(s: Seen) -> @location(0) vec4f { return painted(s); }"].join("\n");
const KNOTS = ["struct Knot { place: vec4f, tint: vec4f, way: vec4f, face: vec4f }", "@group(1) @binding(10) var<storage, read> knots: array<Knot>;", "@group(1) @binding(11) var<storage, read> turns: array<u32>;",
  "@vertex fn vertex_(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Seen {",
  "let up = f32(i == 2u || i == 4u || i == 5u); let side = f32(i == 1u || i == 2u || i == 4u) - 0.5; let g = knots[turns[n] + u32(up)]; let m = manners[u32(g.face.w)]; let eye = select(camera.eye.xyz - g.place.xyz, -camera.ahead.xyz, camera.flags.w > 0.0); let face = select(eye, g.face.xyz, dot(g.face.xyz, g.face.xyz) > 0.0); let across = cross(g.way.xyz, face); let p = g.place.xyz + across / max(length(across), 1e-5) * side * g.place.w;",
  "var o: Seen; o.clip = camera.clip * vec4f(p, 1.0); o.uv = vec2f(g.way.w, side + 0.5); o.tint = g.tint; if (m.a.y > 0.0) { o.tint = vec4f(o.tint.rgb * dust(g.place.xyz), o.tint.a); } o.which = vec2u(u32(g.face.w), u32(m.c.y)); o.slide = vec4f(0.0); o.more = vec4f(0.0, 0.0, dot(p - camera.eye.xyz, camera.ahead.xyz), haze(p)); return o; }",
  "@fragment fn fragment_(s: Seen) -> @location(0) vec4f { return painted(s); }"].join("\n");
const STRIP = PAINTED.replace("let is_inside = all(s.uv >= vec2f(0.0)) && all(s.uv <= vec2f(1.0));", "let is_inside = true;").replace("all(scale == vec2f(1.0)) && all(s.slide.xy == vec2f(0.0))", "false");
export const OVER = "add one one-minus-src-alpha add one one-minus-src-alpha";
const BLENDS = { alpha: 0, normal: 0, add: 1, additive: 1, distort: 2, multiply: 3, subtract: 4, subtractive: 4 }, WAYS = { over: OVER, multiply: "add zero src add zero one", subtract: "add zero one-minus-src add zero one" }, ALIGNS = { full: 0, camera: 0, yaw: 1, velocity: 2, axis: 2, segment: 2, ground: 3 };
export const BINDS = ["4 3 uniform", "5 3 read", "6 3 texture depth 2d-array", "7 3 texture f32 2d-array", "8 2 texture f32 2d", "9 2 texture depth 2d"].map((line) => "bind 1 " + line);
export const sceneRows = () => [bufferRow(4, shared.scene), bufferRow(5, shared.lamps), viewRow(6, shared.shades, "2d-array"), viewRow(7, shared.surround, "2d-array"), viewRow(8, shared.behind), viewRow(9, shared.deep)];
export function sheetProgram(kind, way, isTested, isPixel) {
  const words = [COMMON, SCENE, LIGHTS, PLACE, (kind === "strip" ? STRIP : PAINTED).replace("PICK", pick(isPixel)), kind === "strip" ? KNOTS : GRAINS].join("\n");
  return makeProgram([...BINDS, "bind 1 10 1 read", "bind 1 11 1 read", "bind 1 12 3 read", "bind 1 13 2 texture f32 2d-array", "target rgba16float 15 " + WAYS[way], "depth depth32float 0 " + (isTested ? "greater-equal" : "always") + " 0 0 0", "shape triangle-list 0 ccw none", "vertex vertex_", "fragment fragment_"].join("\n"), words, "particles");
}

export class Groups {
  constructor() { this.list = []; this.now = null; }
  find(program, a = 0, b = 0, c = 0, d = 0) {
    const { behind, deep, gen } = shared, { list } = this;
    let its = null;
    for (let k = 0; k < list.length; k++) if (list[k].behind === behind.id && list[k].deep === deep.id) { its = list[k]; break; }
    if (!its) {
      if (list.length > 8) for (let k = list.length - 1; k >= 0; k--) if (desk.frame - list[k].seen > 600) { dropId("group", list[k].id); list.splice(k, 1); }
      list.push((its = { behind: behind.id, deep: deep.id, id: 0, sign: new Float64Array(8), seen: 0 }));
    }
    const { sign } = its;
    this.now = its; its.seen = desk.frame;
    if (its.id && sign[0] === program.id && sign[1] === gen && sign[2] === behind.gen && sign[3] === deep.gen && sign[4] === a && sign[5] === b && sign[6] === c && sign[7] === d) return its.id;
    sign[0] = 0; sign[1] = gen; sign[2] = behind.gen; sign[3] = deep.gen; sign[4] = a; sign[5] = b; sign[6] = c; sign[7] = d;
    return 0;
  }
  make(program, rows) { const { now } = this; now.id = makeGroup(program, [...sceneRows(), ...rows], now.id || undefined); now.sign[0] = program.id; return now.id; }
  drop() { for (const { id } of this.list) if (id) dropId("group", id); this.list.length = 0; this.now = null; }
}

const buckets = new Uint32Array(1025);
class Batch {
  constructor(key, kind, way, isTested, isPixel, texture, order) { Object.assign(this, { key, kind, way, isTested, isPixel, texture, order, wide: kind === "strip" ? KNOT : GRAIN, count: 0, joins: 0, room: 64, isSorted: false, idle: 0, groups: new Groups(), program: null, buffer: null, turns: null }); this.raw = new Float32Array(this.room * this.wide); this.far = new Float32Array(this.room); this.near = Infinity; this.last = -Infinity; this.list = new Uint32Array(this.room); }
  take(n = 1) { if (this.count + n > this.room) { while (this.count + n > this.room) this.room *= 2; const raw = new Float32Array(this.room * this.wide), far = new Float32Array(this.room); raw.set(this.raw); far.set(this.far); this.raw = raw; this.far = far; } const at = this.count; this.count += n; return at; }
  join(at) { if (this.joins === this.list.length) { const more = new Uint32Array(this.joins * 2); more.set(this.list); this.list = more; } this.list[this.joins++] = at; }
  sort() {
    const { count, far } = this;
    if (this.list.length < count) this.list = new Uint32Array(this.room);
    const { list } = this;
    if (!this.isSorted || count < 2) { for (let i = 0; i < count; i++) list[i] = i; return; }
    const by = 1023 / Math.max(1e-6, this.last - this.near);
    buckets.fill(0);
    for (let i = 0; i < count; i++) buckets[1024 - ((far[i] - this.near) * by | 0)]++;
    for (let k = 1; k < 1025; k++) buckets[k] += buckets[k - 1];
    for (let i = count - 1; i >= 0; i--) list[--buckets[1024 - ((far[i] - this.near) * by | 0)]] = i;
  }
  send() {
    const { count, wide } = this;
    if (this.kind === "strip" ? !this.joins : !count) return;
    if (this.kind !== "strip") this.sort();
    this.buffer ??= new Buffer(this.raw.byteLength); this.turns ??= new Buffer(this.list.byteLength);
    this.buffer.room(this.raw.byteLength); this.turns.room(this.list.byteLength);
    this.buffer.write(0, this.raw.subarray(0, count * wide)); this.turns.write(0, this.list.subarray(0, this.kind === "strip" ? this.joins : count));
  }
  item() {
    const many = this.kind === "strip" ? this.joins : this.count;
    if (!many || !this.texture?.id) return null;
    this.program ??= sheetProgram(this.kind, this.way, this.isTested, this.isPixel);
    if (!this.program.ready) return null;
    const group = this.groups.find(this.program, this.buffer.gen, this.turns.gen, mannerBuffer.gen, this.texture.gen) || this.groups.make(this.program, [bufferRow(10, this.buffer), bufferRow(11, this.turns), bufferRow(12, mannerBuffer), viewRow(13, this.texture, "2d-array")]);
    return plain(this.program, group, 6, many);
  }
  clear() { this.count = 0; this.joins = 0; this.near = Infinity; this.last = -Infinity; this.isSorted = false; }
  drop() { this.buffer?.drop(); this.turns?.drop(); this.groups.drop(); }
}
const batches = new Map();
function batchFor(kind, way, isTested, isPixel, texture, order) { const key = [kind, way, isTested, isPixel, texture.id, order].join(); let its = batches.get(key); if (!its) batches.set(key, (its = new Batch(key, kind, way, isTested, isPixel, texture, order))); its.texture = texture; return its; }

class Painter {
  constructor(crowd, sink, n) { this.crowd = crowd; this.n = n; this.manner = manners.take(); this.isReading = false; this.renew(sink); }
  renew(sink) {
    const { crowd } = this, { effect } = crowd, blend = BLENDS[sink.blend ?? "alpha"];
    if (blend === undefined) throw new Error("a particle's blend is add, alpha, multiply, subtract or distort, not '" + sink.blend + "'");
    this.sheet = null; this.sink = sink; this.blend = blend; this.way = blend === 3 ? "multiply" : blend === 4 ? "subtract" : "over";
    const isOrdered = sink.sortingLayer !== undefined || sink.sortingOrder !== undefined;
    this.order = isOrdered ? (sink.sortingLayer ?? 0) * 100 + (sink.sortingOrder ?? 0) : effect.order ?? 0;
    const named = sink.textures ?? sink.texture ?? (sink.kind === "ribbon" ? "" : "soft-disc"), list = Array.isArray(named) ? named : [named], first = list[0];
    this.picture?.drop(); this.picture = null; this.layers = null; this.texture = null;
    const sheet = first && typeof first === "object" ? first : null, name = sheet ? sheet.sheet : first;
    let across_ = sheet?.columns ?? sheet?.cols ?? 1, down = sheet?.rows ?? 1;
    if (sheet?.grid) [across_, down] = sheet.grid;
    if (sheet?.frames && !sheet.columns && !sheet.cols) across_ = Math.ceil((typeof sheet.frames === "number" ? sheet.frames : sheet.frames.length) / down);
    this.across = across_; this.down = down;
    if (name === "") { this.texture = shared.blank; this.layers = [0]; }
    else if (isDrawnShape(name)) { this.layers = list.map(layerOf); this.texture = atlas.texture; }
    else { if (list.length > 1) throw new Error("several textures of one sprite are drawn shapes or one sheet"); this.picture = pictureOf(name, { srgb: true, flip: false, where: effect.where }); this.layers = [0]; this.picture.onReady((its) => { this.texture = its.texture; const meta = its.meta?.sheet; if (meta && !sheet?.columns) { this.across = meta.columns ?? 1; this.down = meta.rows ?? 1; this.tell(); } }); }
    this.isPixel = sink.filter === "pixel";
    const isReading = (sink.soft ?? 0) > 0 || blend === 2;
    if (isReading !== this.isReading) { paint.reads += isReading ? 1 : -1; this.isReading = isReading; }
    this.tell();
  }
  tell() {
    const { sink } = this, repeat = sink.repeat === undefined ? [1, 1] : Array.isArray(sink.repeat) ? sink.repeat : [sink.repeat, sink.repeat], align = ALIGNS[sink.align ?? "full"];
    if (align === undefined) throw new Error("a particle aligns full, yaw, velocity, axis, segment or ground, not '" + sink.align + "'");
    const isStrip = sink.kind === "ribbon";
    manners.data.set([sink.soft ?? 0, sink.lit ? 1 : 0, 0, this.blend, isStrip ? 1 : this.across, isStrip ? 1 : this.down, isStrip ? 1 / Math.max(1e-3, sink.textureLength ?? 1e3) : repeat[0], isStrip ? 1 : repeat[1], align, this.layers[0], 0, sink.align === "segment" ? 1 : 0], this.manner * 12);
    manners.touch(this.manner);
  }
  sheetOf(texture) {
    if (this.sheet && this.sheetFor === texture && this.sheetOrder === this.order && batches.get(this.sheet.key) === this.sheet) return this.sheet;
    this.sheetFor = texture; this.sheetOrder = this.order;
    return (this.sheet = batchFor("grain", this.way, this.sink.depthTest !== false, this.isPixel, texture, this.order));
  }
  drop() { manners.give(this.manner); this.picture?.drop(); if (this.isReading) paint.reads--; }
}
class Sprites extends Painter {
  push() {
    const { crowd, sink, texture, layers, manner, n } = this;
    if (!texture) return;
    const { plan, D, V, I, L, S, W, effect } = crowd, batch = this.sheetOf(texture), align = sink.align ?? "full", isTurned = plan.rides, [e, a] = [main.eye, main.ahead], stretch = sink.stretch ?? 0, axis = numbersOf(sink.axis) ?? [0, 1, 0], glow = plan.extras.get(n + " glow")?.at ?? -1, seg = plan.cols.get("seg")?.at ?? -1, many = layers.length;
    if (align === "segment" && seg < 0) throw new Error("align segment needs a path() to be born on");
    if (this.blend !== 1) batch.isSorted = true;
    for (let i = 0, top = crowd.top; i < top; i++) {
      if (!L[i]) continue;
      const q = i * W, size = V[q + 3], alpha = V[q + 7];
      if (!(size > 0 || align === "segment") || !(alpha > 0.002)) continue;
      const at = batch.take(), { raw } = batch, r = at * GRAIN, o = i * S, x = V[q], y = V[q + 1], z = V[q + 2];
      raw[r] = x; raw[r + 1] = y; raw[r + 2] = z; raw[r + 3] = size; raw[r + 4] = V[q + 4]; raw[r + 5] = V[q + 5]; raw[r + 6] = V[q + 6]; raw[r + 7] = alpha;
      let ax = 0, ay = 0, az = 0;
      if (align === "velocity") { ax = D[o + 3]; ay = D[o + 4]; az = D[o + 5]; const pace = Math.sqrt(ax * ax + ay * ay + az * az), by = pace > 1e-4 ? stretch + 1e-5 / pace : 0; ax *= by; ay *= by; az *= by; }
      else if (align === "axis") { const long = Math.hypot(axis[0], axis[1], axis[2]) || 1, by = (stretch + 1e-5) / long; ax = axis[0] * by; ay = axis[1] * by; az = axis[2] * by; }
      else if (align === "segment") { ax = D[o + seg]; ay = D[o + seg + 1]; az = D[o + seg + 2]; }
      else if (align === "ground") { ax = D[o + 8]; ay = D[o + 9]; az = D[o + 10]; }
      if (isTurned && align !== "full" && align !== "yaw") { turned3[0] = ax; turned3[1] = ay; turned3[2] = az; effect.toWorld(turned3, 0, at3); ax = at3[0]; ay = at3[1]; az = at3[2]; }
      raw[r + 8] = ax; raw[r + 9] = ay; raw[r + 10] = az; raw[r + 11] = V[q + 8]; raw[r + 12] = V[q + 9]; raw[r + 13] = manner; raw[r + 14] = V[q + 11]; raw[r + 15] = many === 1 ? layers[0] : layers[Math.floor(roll(I[i], 9997) * many)]; raw[r + 16] = V[q + 12]; raw[r + 17] = V[q + 13]; raw[r + 18] = V[q + 10]; raw[r + 19] = glow < 0 ? 0 : Math.max(0, V[q + glow]);
      const far = (x - e[0]) * a[0] + (y - e[1]) * a[1] + (z - e[2]) * a[2];
      batch.far[at] = far; if (far < batch.near) batch.near = far; if (far > batch.last) batch.last = far;
    }
  }
}
class Ribbons extends Painter {
  constructor(crowd, sink, n) { super(crowd, sink, n); this.room = 0; this.body = null; this.wear(); }
  renew(sink) { super.renew(sink); if (this.body !== undefined) this.wear(); }
  wear() {
    const { sink, crowd } = this;
    this.body?.drop(); this.body = null;
    if (sink.material) this.body = new Strip(crowd, sink);
  }
  rest() { this.body?.things?.flag(2, true); }
  drop() { super.drop(); this.body?.drop(); }
  hold() {
    const { crowd, sink } = this, many = Math.max(2, Math.min(128, Math.round(sink.segments ?? 16)));
    if (this.room === crowd.room && this.many === many) return;
    const next = new Float32Array(crowd.room * many * 4);
    if (this.trail && this.many === many) next.set(this.trail);
    const count = new Uint16Array(crowd.room), of = new Int32Array(crowd.room);
    if (this.count && this.many === many) { count.set(this.count); of.set(this.of); }
    Object.assign(this, { trail: next, count, of, many, room: crowd.room });
  }
  push() {
    const { crowd, sink, texture, n, manner } = this;
    if (!texture) return;
    this.hold();
    const { plan, D, V, I, L, S, W } = crowd, { trail, count, of, many } = this, batch = this.body ? this.body.loose : batchFor("strip", this.way, sink.depthTest !== false, this.isPixel, texture, this.order), params = plan.extras.get(n + " params")?.at ?? -1, width = plan.extras.get(n + " width")?.at ?? -1, colour = plan.extras.get(n + " color")?.at ?? -1, time = crowd.effect.time, lasts = sink.lifetime ?? null, most = lasts === null ? sink.length ?? 1 : sink.maxDistance ?? Infinity, gap = sink.minDistance ?? (lasts === null ? most / (many - 1) : 0.02), face = faceOf(sink, crowd), lift = sink.surfaceOffset ?? (sink.facing === "ground" ? 0.015 : 0), isFading = sink.fade === undefined ? lasts !== null : Boolean(sink.fade);
    this.body?.begin();
    for (let i = 0; i < crowd.top; i++) {
      if (!L[i]) continue;
      const q = i * W, base = i * many * 4, x = V[q], y = V[q + 1] + lift, z = V[q + 2];
      if (of[i] !== I[i]) { of[i] = I[i]; count[i] = 0; }
      let held = count[i];
      if (sink.emitting !== false && (held === 0 || Math.hypot(trail[base] - x, trail[base + 1] - y, trail[base + 2] - z) >= gap)) { trail.copyWithin(base + 4, base, base + 4 * Math.min(held, many - 1)); trail[base] = x; trail[base + 1] = y; trail[base + 2] = z; trail[base + 3] = time; held = count[i] = Math.min(many, held + 1); }
      while (lasts !== null && held > 0 && time - trail[base + 4 * (held - 1) + 3] > lasts) held = --count[i];
      if (!held || !(V[q + 7] > 0.002)) continue;
      const wide = width < 0 ? V[q + 3] : V[q + width], tint = colour < 0 ? 4 : colour, first = batch.take(held + 1), { raw } = batch;
      let long = 0, used = 0, px = x, py = y, pz = z;
      for (let k = 0; k <= held; k++) {
        const t = base + 4 * (k - 1), r = (first + k) * KNOT;
        let cx = k ? trail[t] : x, cy = k ? trail[t + 1] : y, cz = k ? trail[t + 2] : z;
        const step = Math.hypot(cx - px, cy - py, cz - pz), left = most - long, isLast = step >= left && k > 0;
        if (isLast && step > 0) { const f = left / step; cx = px + (cx - px) * f; cy = py + (cy - py) * f; cz = pz + (cz - pz) * f; long = most; } else long += step;
        const share = lasts === null ? long / most : k ? (time - trail[t + 3]) / lasts : 0;
        raw[r] = cx; raw[r + 1] = cy; raw[r + 2] = cz; raw[r + 3] = wide; raw[r + 4] = V[q + tint]; raw[r + 5] = V[q + tint + 1]; raw[r + 6] = V[q + tint + 2]; raw[r + 7] = V[q + 7] * (isFading ? sat(1 - share) : 1); raw[r + 11] = sink.textureLength === undefined ? sat(share) * 1e3 : long; raw[r + 12] = face[0]; raw[r + 13] = face[1]; raw[r + 14] = face[2]; raw[r + 15] = manner;
        used = k + 1; px = cx; py = cy; pz = cz;
        if (isLast) break;
      }
      for (let k = 0; k < used; k++) { const r = (first + k) * KNOT, b = (first + Math.max(0, k - 1)) * KNOT, f = (first + Math.min(used - 1, k + 1)) * KNOT; let wx = raw[b] - raw[f], wy = raw[b + 1] - raw[f + 1], wz = raw[b + 2] - raw[f + 2]; const w = Math.hypot(wx, wy, wz) || 1; raw[r + 8] = wx / w; raw[r + 9] = wy / w; raw[r + 10] = wz / w; if (k + 1 < used) batch.join(first + k); this.body?.give(first + k, V, params < 0 ? -1 : q + params); }
    }
    this.body?.end(crowd.effect, sink);
  }
}
const face3 = new Float64Array(3), NO_FACE = [0, 0, 0], UP_FACE = [0, 1, 0];
function faceOf(sink, crowd) {
  if (sink.facing === "ground") return UP_FACE;
  if (!Array.isArray(sink.facing)) return NO_FACE;
  if (!crowd.plan.rides) return sink.facing;
  crowd.effect.toWorld(sink.facing, 0, face3);
  return face3;
}
export function stripNodes(sink) {
  const tone = TSL.attribute("tone", "vec4"), given = TSL.attribute("given", "vec4"), names = Object.keys(sink.params ?? {});
  return { ...fxNodes({}), color: tone.xyz, alpha: tone.w, params: Object.fromEntries(names.slice(0, 4).map((name, k) => [name, given["xyzw"[k]]])) };
}
const DOWN_FLAT = new Matrix4().elements;
class Strip {
  constructor(crowd, sink) {
    if (!late.dress) throw new Error("the part that reads materials is not there");
    const names = Object.keys(sink.params ?? {}), { effect } = crowd;
    if (names.length > 4) tell(new Error("a sink takes up to four params"), effect.where);
    Object.assign(this, { loose: new Batch("", "strip", "over", true, false, null, 0), given: new Float32Array(256), mesh: null, things: null, room: 0 });
    this.dress = late.dress.dressOf(typeof sink.material === "string" ? { kind: "scripted", script: sink.material, params: {} } : sink.material, { row: effect.row, where: effect.where, sprite: "rib " + names, fx: stripNodes(sink) });
  }
  begin() { this.loose.clear(); }
  give(at, V, from) { if (this.given.length < 4 * (at + 1)) { const more = new Float32Array(Math.max(8 * (at + 1), 2 * this.given.length)); more.set(this.given); this.given = more; } for (let k = 0; k < 4; k++) this.given[4 * at + k] = from < 0 ? 0 : V[from + k]; }
  fit(many, effect, order) {
    if (many <= this.room) return;
    const room = (this.room = Math.max(64, Math.ceil(many * 1.5))), blank = (wide) => new Float32Array(2 * room * wide);
    this.things?.drop(); this.mesh?.drop();
    this.mesh = new Mesh({ positions: blank(3), normals: blank(3), uvs: blank(2), indices: new Uint32Array(6 * room), extra: { tone: { data: blank(4), size: 4 }, given: { data: blank(4), size: 4 } } });
    this.bytes = new ArrayBuffer(2 * room * this.mesh.layout.stride); this.floats = new Float32Array(this.bytes); this.shorts = new Int16Array(this.bytes); this.index = new Uint32Array(6 * room);
    this.things = new Things(1); this.things.block(0, 0, 1); this.things.flag(8, true); this.things.matrix(0, DOWN_FLAT);
    this.dress.wear(this.things, this.mesh, { place: effect.place, order });
  }
  end(effect, sink) {
    const { loose, given } = this, { count, joins, raw, list } = loose;
    if (!joins) { this.things?.flag(2, true); return; }
    this.fit(count, effect, (sink.sortingLayer ?? 0) * 100 + (sink.sortingOrder ?? 0) || (effect.order ?? 0));
    const { floats, shorts, index, mesh, things } = this, { layout } = mesh, step = layout.stride / 4, [at, turn, uvAt, tone, own] = ["position", "normal", "uv", "tone", "given"].map((name) => layout.at[name].offset / 4), { eye, ahead, isFlat } = main, per = sink.textureLength === undefined ? 1e-3 : 1 / Math.max(1e-3, sink.textureLength);
    let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity, most = 0;
    for (let k = 0; k < count; k++) {
      const r = k * KNOT, x = raw[r], y = raw[r + 1], z = raw[r + 2], wx = raw[r + 8], wy = raw[r + 9], wz = raw[r + 10], isFaced = raw[r + 12] !== 0 || raw[r + 13] !== 0 || raw[r + 14] !== 0, fx_ = isFaced ? raw[r + 12] : isFlat ? -ahead[0] : eye[0] - x, fy = isFaced ? raw[r + 13] : isFlat ? -ahead[1] : eye[1] - y, fz = isFaced ? raw[r + 14] : isFlat ? -ahead[2] : eye[2] - z;
      let ax = wy * fz - wz * fy, ay = wz * fx_ - wx * fz, az = wx * fy - wy * fx_;
      const long = Math.sqrt(ax * ax + ay * ay + az * az) || 1, half = raw[r + 3] / 2;
      ax /= long; ay /= long; az /= long;
      const nx = ay * wz - az * wy, ny = az * wx - ax * wz, nz = ax * wy - ay * wx;
      for (let side = 0; side < 2; side++) {
        const v = (2 * k + side) * step, by = side ? half : -half, n = 2 * (v + turn);
        floats[v + at] = x + ax * by; floats[v + at + 1] = y + ay * by; floats[v + at + 2] = z + az * by;
        shorts[n] = nx * 32767; shorts[n + 1] = ny * 32767; shorts[n + 2] = nz * 32767; shorts[n + 3] = 0;
        floats[v + uvAt] = raw[r + 11] * per; floats[v + uvAt + 1] = side;
        for (let c = 0; c < 4; c++) { floats[v + tone + c] = raw[r + 4 + c]; floats[v + own + c] = given[4 * k + c]; }
      }
      if (x < x0) x0 = x; if (y < y0) y0 = y; if (z < z0) z0 = z; if (x > x1) x1 = x; if (y > y1) y1 = y; if (z > z1) z1 = z; if (half > most) most = half;
    }
    index.fill(0);
    for (let j = 0; j < joins; j++) { const a = 2 * list[j], i = 6 * j; index[i] = a; index[i + 1] = a + 2; index[i + 2] = a + 1; index[i + 3] = a + 1; index[i + 4] = a + 2; index[i + 5] = a + 3; }
    mesh.vertices.write(0, floats.subarray(0, 2 * count * step)); mesh.index.write(0, index);
    things.flag(2, effect.hidden); things.layers(effect.mask); things.ball(0, (x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2, Math.hypot(x1 - x0, y1 - y0, z1 - z0) / 2 + most);
  }
  drop() { this.things?.drop(); this.mesh?.drop(); this.dress?.drop(); this.loose.drop(); }
}
class Lights {
  constructor(crowd, sink, n) { this.crowd = crowd; this.n = n; this.lamps = []; this.renew(sink); }
  renew(sink) { this.sink = sink; }
  isAlways = true;
  push() {
    const { crowd, sink, n } = this, { plan, V, L, W, effect } = crowd, colour = plan.extras.get(n + " color").at, power = plan.extras.get(n + " intensity").at, far = plan.extras.get(n + " radius").at, isEach = sink.perParticle === true, most = isEach ? (desk.quality === "low" ? 4 : 12) : 1;
    let used = 0, x = 0, y = 0, z = 0, r = 0, g = 0, b = 0, reach = 0, many = 0;
    for (let i = 0; i < crowd.top && used < most; i++) {
      if (!L[i]) continue;
      const q = i * W, p = Math.max(0, V[q + power]) * (isEach || crowd.data.alpha ? V[q + 7] : 1);
      if (isEach) { this.put(used++, V[q], V[q + 1], V[q + 2], V[q + colour] * p, V[q + colour + 1] * p, V[q + colour + 2] * p, V[q + far]); continue; }
      x += V[q]; y += V[q + 1]; z += V[q + 2]; r += V[q + colour] * p; g += V[q + colour + 1] * p; b += V[q + colour + 2] * p; reach += V[q + far]; many++;
    }
    if (!isEach && many) this.put(used++, x / many, y / many, z / many, r / many, g / many, b / many, reach / many);
    for (let k = used; k < this.lamps.length; k++) this.lamps[k].hidden = true;
    for (let k = 0; k < used; k++) { this.lamps[k].hidden = effect.hidden; this.lamps[k].place = effect.place; }
  }
  put(k, x, y, z, r, g, b, range) { let its = this.lamps[k]; if (!its) { its = { position: [0, 0, 0], direction: [0, -1, 0], colour: [0, 0, 0], range: 0, kind: 0, decay: 2, specular: 1, shades: false, place: null, hidden: false }; this.lamps[k] = its; lamps.add(its); } its.position[0] = x; its.position[1] = y; its.position[2] = z; its.colour[0] = r; its.colour[1] = g; its.colour[2] = b; its.range = Math.max(0.01, range); }
  rest() { for (const its of this.lamps) its.hidden = true; }
  drop() { for (const its of this.lamps) lamps.delete(its); this.lamps.length = 0; }
}

const { uv, wgslFn, positionWorld, normalWorld, cameraPosition, screenUV } = TSL;
export const late = { dress: null, scripted: null };
const forms = new Map(), solids = new Map();
export function shapeFrom(geometry) { const get = (name) => geometry.getAttribute(name)?.array; const out = { positions: new Float32Array(get("position")), normals: new Float32Array(get("normal")), uvs: new Float32Array(get("uv")), indices: geometry.index ? new Uint32Array(geometry.index.array) : undefined }; geometry.dispose(); return out; }
function formOf(sink) {
  const dims = Array.isArray(sink.dims) ? sink.dims : [sink.dims ?? 1, sink.dims ?? 1, sink.dims ?? 1], [x, y = x, z = x] = dims.map((v) => (typeof v === "number" ? v : v?.v ?? 1)), key = (sink.shape ?? "box") + dims.join();
  let its = forms.get(key);
  if (!its) {
    const make = { box: () => new THREE.BoxGeometry(x, y, z), cylinder: () => new THREE.CylinderGeometry(x / 2, x / 2, y, 12), sphere: () => new THREE.SphereGeometry(0.5, 14, 10).scale(x, y, z), card: () => new THREE.PlaneGeometry(x, y, 8, 8) }[sink.shape ?? "box"];
    if (!make) throw new Error("a particle's mesh is a box, cylinder, sphere or card, not '" + sink.shape + "'");
    forms.set(key, (its = new Mesh(shapeFrom(make()))));
  }
  return its;
}
export const tintColour = wired("vec3", "things[thing_at].tint.rgb"), tintAlpha = wired("float", "things[thing_at].tint.a");
function bodyKind(blend, isGlass, isCard, fades = 0) {
  const key = blend + isGlass + isCard + fades;
  let its = solids.get(key);
  if (!its) {
    const m = new Painted();
    m.colorNode = tintColour; m.opacityNode = fades > 0 ? tintAlpha.mul(depthFade(fades)) : tintAlpha; m.roughnessNode = TSL.float(0.85); m.unlit = blend === "additive"; m.additive = blend === "additive"; m.transparent = isGlass; m.side = isCard ? THREE.DoubleSide : THREE.FrontSide;
    solids.set(key, (its = new Kind("particle body " + key, { material: m, phase: isGlass ? "glass" : "solid", shades: !isGlass, blend: isGlass ? blend : "", write: !isGlass, where: "particles" })));
  }
  return its;
}
const fxParam = wgslFn("fn fx_param(k: i32) -> f32 { let f = things[thing_at].facts; return unpack2x16float(select(f.w, f.z, k < 2))[u32(k) & 1u]; }"), fxScene = wgslFn("fn fx_scene(at_uv: vec2<f32>) -> vec3<f32> { return textureSampleLevel(behind, smooth_clamp, at_uv, 0.0).rgb; }");
export function fxNodes(sink) {
  const names = Object.keys(sink.params ?? {});
  const scene = (offset = TSL.vec2(0)) => { const its = fxScene(screenUV.add(offset)); its.readsScene = true; return its; };
  return { uvAlong: uv().x, uvAcross: uv().y, viewDir: cameraPosition.sub(positionWorld).normalize(), normal: normalWorld, color: tintColour, alpha: tintAlpha, params: Object.fromEntries(names.slice(0, 4).map((name, k) => [name, fxParam(TSL.int(k))])), scene, texture: (at = uv()) => TSL.vec4(1, 1, 1, TSL.length(at.sub(0.5)).mul(2).oneMinus().clamp(0, 1)) };
}
const halfOf = THREE.DataUtils.toHalfFloat, meshM = new Matrix4(), meshTurn = new Quaternion(), meshAxis = new Vector3(), UP = new Vector3(0, 1, 0), meshAt = new Vector3(), meshSize = new Vector3();
class Meshes {
  constructor(crowd, sink, n) { this.crowd = crowd; this.n = n; this.things = null; this.renew(sink); }
  renew(sink) {
    const { crowd } = this, { effect, data } = crowd;
    this.sink = sink;
    if (Object.keys(sink.params ?? {}).length > 4) tell(new Error("a sink takes up to four params"), effect.where);
    const blend = { alpha: "normal", normal: "normal", add: "additive", additive: "additive", multiply: "multiply", subtract: "subtractive" }[sink.blend ?? "alpha"], isSolid = blend === "normal" && (!data.alpha || (data.alpha.k === "num" && data.alpha.v >= 1));
    if (!blend) throw new Error("a particle's mesh blends add, alpha, multiply or subtract, not '" + sink.blend + "'");
    if (sink.script) {
      if (!late.scripted) throw new Error("the part that builds scripted meshes is not there");
      const its = moduleOf(sink.script), build = (module) => { const levels = late.scripted.lodsOf(module, sink.script, { params: {}, seed: effect.seed, quality: desk.quality, device: deviceNow() }); this.mesh = new Mesh(levels); this.isOwn = true; this.things?.drop(); this.things = null; };
      if (its.module) build(its.module); else its.ready.then(build).catch((error) => tell(error, effect.where));
    } else this.mesh = formOf(sink);
    this.dress?.drop(); this.look?.drop(); this.dress = this.look = null;
    if (sink.material) { if (!late.dress) throw new Error("the part that reads materials is not there"); this.dress = late.dress.dressOf(typeof sink.material === "string" ? { kind: "scripted", script: sink.material, params: {} } : sink.material, { row: effect.row, where: effect.where, sprite: "fx " + Object.keys(sink.params ?? {}), fx: fxNodes(sink) }); }
    else this.look = new Look(bodyKind(blend, !isSolid || sink.soft > 0, sink.shape === "card", sink.soft ?? 0));
    this.things?.drop(); this.things = null;
  }
  push() {
    const { crowd, sink, n } = this, { plan, D, V, I, L, S, W, effect } = crowd;
    if (!this.mesh) return;
    if (!this.things || this.things.count < crowd.room) { this.things?.drop(); this.things = new Things(crowd.room); this.things.block(0, 0, 1); this.things.flag(8, true); if (this.dress) this.dress.wear(this.things, this.mesh, { place: effect.place }); else this.things.wear(this.mesh, this.look, { place: effect.place }); }
    const { things } = this, params = plan.extras.get(n + " params")?.at ?? -1, isFast = sink.align === "velocity";
    let count = 0, x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity;
    for (let i = 0; i < crowd.top; i++) {
      if (!L[i]) continue;
      const q = i * W, o = i * S, size = V[q + 3];
      if (!(size > 0) || !(V[q + 7] > 0.002)) continue;
      if (isFast) { meshAxis.set(D[o + 3], D[o + 4], D[o + 5]); if (meshAxis.lengthSq() < 1e-8) meshAxis.copy(UP); meshTurn.setFromUnitVectors(UP, meshAxis.normalize()); }
      else { const a = roll(I[i], 9991) * TAU, y = roll(I[i], 9992) * 2 - 1, s = Math.sqrt(1 - y * y); if (plan.data.rotation) meshTurn.setFromAxisAngle(meshAxis.set(s * Math.cos(a), y, s * Math.sin(a)), V[q + 8]); else meshTurn.identity(); }
      if (plan.rides) { bareTurn.setFromRotationMatrix(effect.M); meshTurn.premultiply(bareTurn); }
      things.matrix(count, meshM.compose(meshAt.set(V[q], V[q + 1], V[q + 2]), meshTurn, meshSize.set(size * V[q + 9], size, size)).elements);
      things.tint(count, V[q + 4], V[q + 5], V[q + 6], Math.min(1, V[q + 7]));
      if (params >= 0) { things.fact(count, 2, halfOf(V[q + params]) | (halfOf(V[q + params + 1]) << 16)); things.fact(count, 3, (halfOf(V[q + params + 2]) | (halfOf(V[q + params + 3]) << 16)) >>> 0); }
      x0 = Math.min(x0, V[q]); y0 = Math.min(y0, V[q + 1]); z0 = Math.min(z0, V[q + 2]); x1 = Math.max(x1, V[q]); y1 = Math.max(y1, V[q + 1]); z1 = Math.max(z1, V[q + 2]);
      count++;
    }
    things.block(0, 0, count); things.flag(2, count === 0 || effect.hidden); things.layers(effect.mask);
    if (count) things.ball(0, (x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2, Math.hypot(x1 - x0, y1 - y0, z1 - z0) / 2 + this.mesh.radius * crowd.big * 1.5);
  }
  rest() { this.things?.flag(2, true); }
  drop() { this.things?.drop(); this.dress?.drop(); this.look?.drop(); if (this.isOwn) this.mesh?.drop(); }
}
const SINKS = { sprite: Sprites, ribbon: Ribbons, light: Lights, mesh: Meshes };
function sinkFor(crowd, sink, n) { const Its = SINKS[sink?.kind]; if (!Its) throw new Error("pop " + crowd.plan.name + ": there is no sink '" + sink?.kind + "'"); return new Its(crowd, sink, n); }

const orderFrom = (its) => { for (let row = its?.row, k = 0; row && k < 8; row = row.parent, k++) { const { sprite } = row.data; if (sprite) return (sprite.sortingLayer ?? 0) * 100 + (sprite.sortingOrder ?? 0); } return null; };
class FxPart {
  constructor(shown_, spec) { this.shown = shown_; this.begin(spec); }
  begin(spec) {
    this.spec = spec; this.effect?.drop();
    const { row } = this.shown;
    if (!spec?.script) throw new Error("fx needs a script");
    this.effect = new Effect({ script: spec.script, params: spec.params ?? {}, seed: spec.seed, id: row.id, row, its: this.shown, place: row.place, where: where(row, "fx"), order: orderFrom(this.shown) });
    this.read(spec);
  }
  read(spec) { const { effect } = this, isOff = spec.enabled === false; if (isOff && !effect.isOff) for (const crowd of effect.crowds) { crowd.clear(); for (const sink of crowd.sinks) sink.rest?.(); } if (!isOff && effect.isOff) effect.restart(); effect.isOff = isOff; effect.isPaused = spec.paused === true; effect.driven = typeof spec.time === "number" ? spec.time : null; }
  place(its) { this.effect.place = its.place; }
  dress(its) { this.effect.hidden = its.isHidden || its.isUnseen; this.effect.mask = its.mask; }
  change(key, rest, value) {
    const spec = this.shown.data.fx;
    if (!spec || !spec.script || spec.script !== this.effect.script || spec.seed !== this.spec.seed) return false;
    this.spec = spec;
    if (rest === "" || rest.startsWith("params")) this.effect.setParams(spec.params ?? {});
    this.read(spec);
    return true;
  }
  drop() { this.effect.drop(); }
}

export const fxState = (its) => { const effect = its ? its.parts.get("fx")?.effect ?? byId.get(its.row.id) : null; return effect ? effect.state() : null; };
export function startFx(event) { const { payload } = event, spot = payload.position ?? { x: 0, y: 0, z: 0 }; return new Effect({ script: payload.script, params: payload.params ?? {}, seed: payload.seed ?? event.id, id: event.id, place: event.place ?? event.placeId ?? desk.place, position: spot, attachTo: idOf(payload.attachTo) ?? null, tags: payload.tags ?? null, where: "fx from " + (event.sourceId ?? "a script"), sourceId: event.sourceId, order: orderFrom(shown[desk.world.row?.(event.sourceId)?.num]) }); }
const ACTS = {
  fx(event) { if (!byId.has(event.id) && !desk.world.row?.(event.id)?.data?.fx) startFx(event); },
  stopFx(event) { const its = byId.get(idOf(event.payload.id)); if (its) its.stop(); },
  pulseFx(event) { byId.get(idOf(event.payload.id))?.pulse(event.payload.name, event.payload.at, event.payload.data); },
};
export const spend = { ms: 0 };
export function moveEffects(dt) {
  rays = 0;
  for (const effect of effects) {
    if (effect.place !== null && effect.place !== desk.place) continue;
    const pace = desk.world.lot?.(effect.place)?.pace ?? 1;
    try { effect.move(dt * pace); } catch (error) { effect.fail(error); continue; }
    if (effect.isDone && effect.plan && !effect.told) { effect.told = true; if (!effect.its) effect.drop(); }
  }
}
export function packEffects() {
  for (const batch of batches.values()) batch.clear();
  for (const effect of effects) {
    if (!effect.plan || effect.isOff) continue;
    const isHere = effect.place === null || effect.place === desk.place;
    let isIdle = effect.canDrowse, some = 0;
    for (const crowd of effect.crowds) {
      if (crowd.isSwarm) { crowd.isShown = isHere && !effect.hidden && (effect.mask & main.layers) !== 0; continue; }
      const isShown = isHere && !effect.hidden && (effect.mask & main.layers) !== 0 && crowd.isSeen(), hasLight = crowd.isWatched;
      if (!hasLight) { if (isShown) isIdle = false; some += crowd.alive; }
      if (!isShown && !(isHere && crowd.alive && (hasLight || crowd.plan.isRead))) { for (const sink of crowd.sinks) sink.rest?.(); continue; }
      try { crowd.show(); for (const sink of crowd.sinks) if (isShown || sink.isAlways) sink.push(); else sink.rest?.(); } catch (error) { effect.fail(error); isIdle = false; break; }
    }
    effect.isDrowsy = isIdle && some > 0;
  }
  mannerBuffer ??= new Buffer(manners.data.byteLength);
  mannerBuffer.sync(manners);
  for (const [key, batch] of batches) { if (batch.count) { batch.send(); batch.idle = 0; } else if (++batch.idle > 600) { batch.drop(); batches.delete(key); } }
}
const byOrder = [];
export function drawEffects(items) {
  byOrder.length = 0;
  for (const batch of batches.values()) if (batch.count) byOrder.push(batch);
  for (const effect of effects) if (effect.hasSwarm && !effect.isOff) for (const crowd of effect.crowds) if (crowd.isSwarm && crowd.isShown && crowd.lines) byOrder.push(...crowd.lines);
  byOrder.sort((a, b) => a.order - b.order || (a.way === "over" ? 1 : 0) - (b.way === "over" ? 1 : 0));
  let under = 0;
  for (const batch of byOrder) { const item = batch.item(); if (!item) continue; if (batch.order < 0) items.splice(under++, 0, item); else items.push(item); }
}
export function settleShapes(budget) { while (atlas.owed.length && budget.has()) { const [name, layer] = atlas.owed.shift(); try { mipLayers(paintShape(name), layer); } catch (error) { tell(error, "the particle shape " + name.slice(0, 60)); } } }

export async function install() {
  for (const part of ["dress", "scripted"]) late[part] = await import("./" + part + ".mjs");
  maker("fx", (its, spec) => new FxPart(its, spec));
  return {
    batch(batch) { for (const event of batch.events) { const act = ACTS[event.name]; if (act && isForMe(event)) try { act(event); } catch (error) { tell(error, event.name + " from " + event.sourceId); } } for (const row of batch.destroyed) for (const effect of effects) if (!effect.its && (effect.sourceId === row.id || effect.attachTo === row.id)) effect.stop(); },
    before(dt, alpha, budget) { const from = performance.now(); settleShapes(budget); moveEffects(dt); settleFloors(effects, budget); packEffects(); spend.ms += (performance.now() - from - spend.ms) * 0.05; },
    compute() { runSwarms(effects); },
    glass(items) { drawEffects(items); },
    end() { for (const effect of [...effects]) effect.drop(); },
  };
}
export { Crowd, Batch, batches, manners };
