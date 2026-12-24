import * as noises from "../builtin/noise.mjs";
import { readColour } from "./colour.mjs";
import { boxOf } from "./meshes.mjs";
import { boxFrom, copied, instanceSet, pointOf, turned } from "./shapes.mjs";
import { media } from "./pictures.mjs";
import { bringsBlob } from "../../spawn/device/lasting.mjs";
import { tell } from "./desk.mjs";

const MOST = 4e6, WHITE = [1, 1, 1, 1], NONE = [0, 0, 0], STEPS = [6, 14, 30, 60];

class Lane {
  constructor(size, Type = Float32Array) { this.size = size; this.data = new Type(size * 1024); this.used = 0; }
  room(more) { if (this.used + more <= this.data.length) return; const next = new this.data.constructor(Math.max(2 * this.data.length, this.used + more)); next.set(this.data.subarray(0, this.used)); this.data = next; }
  get list() { return this.data.subarray(0, this.used); }
}

export function bonesOf(module, ctx = {}) {
  const said = typeof module.skeleton === "function" ? module.skeleton(ctx) : module.skeleton;
  if (!said) return null;
  const names = Object.keys(said), sorted = [], state = new Map();
  const visit = (name, from) => {
    if (!(name in said)) throw new Error("the bone '" + from + "' hangs on '" + name + "', which the skeleton has not");
    if (state.get(name) === 2) return;
    if (state.get(name) === 1) throw new Error("the bones '" + from + "' and '" + name + "' hang on each other");
    state.set(name, 1);
    const { parent = null, pivot = [0, 0, 0] } = said[name];
    if (parent !== null) visit(parent, name);
    state.set(name, 2);
    sorted.push({ name, parent, pivot: pointOf(pivot) });
  };
  for (const name of names) visit(name, name);
  return { sorted, order: names.map((name) => sorted.findIndex((bone) => bone.name === name)), seat: new Map(sorted.map((bone, k) => [bone.name, k])) };
}

const noiseOf = (seed) => Object.assign((x = 0, y = 0, z = 0) => (typeof x === "object" ? noises.simplex3({ y: 0, seed, ...x }) : noises.simplex3({ x, y, z, seed })), noises);
const paramsOf = (module, given) => { const own = module.params, out = {}; if (own && typeof own === "object") for (const name in own) { const its = own[name]; out[name] = its && typeof its === "object" && !Array.isArray(its) && "default" in its ? its.default : its; } return Object.assign(out, given); };

const pixels = new Map();
export function pixelsOf(name) {
  let its = pixels.get(name);
  if (!its) {
    pixels.set(name, (its = { data: null, error: null }));
    (async () => {
      const { answer, blob } = await bringsBlob(media(name) ?? name);
      if (blob === null) throw new Error("the samples '" + name + "' did not come: " + answer.status);
      const bitmap = await createImageBitmap(blob, { premultiplyAlpha: "none", colorSpaceConversion: "none" }), canvas = new OffscreenCanvas(bitmap.width, bitmap.height), pen = canvas.getContext("2d", { willReadFrequently: true });
      pen.drawImage(bitmap, 0, 0);
      const { width, height, data } = pen.getImageData(0, 0, bitmap.width, bitmap.height);
      its.data = { width, height, data };
    })().catch((error) => { its.error = error; tell(error, name); });
  }
  return its;
}
function sampled(params, samples) {
  let out = params, isOwed = false;
  for (const name in params) { const from = params[name]?.samples; if (typeof from !== "string") continue; const its = samples(from); if (its.error) throw its.error; if (!its.data) { isOwed = true; continue; } if (out === params) out = { ...params }; out[name] = its.data; }
  return isOwed ? null : out;
}

const recorders = new WeakMap(), spareLanes = [], KEPT_CORNERS = 400000;
class Recorder {
  constructor(module, name, { params = {}, seed = 0, random, lod = 1, quality = "high", device = {}, ground = null, place = null } = {}) {
    Object.assign(this, { module, name, corners: 0, isLodRead: false, ...(spareLanes.pop() ?? { positions: new Lane(3), colours: new Lane(4), surface: new Lane(4), glow: new Lane(3), marks: new Lane(3, Int32Array) }), extras: new Map(), albedos: [null], set: null, copies: [], bones: null });
    this.ink = WHITE; this.light = NONE; this.finish = [1, 0]; this.lean = 0; this.group = 0; this.groups = 0; this.albedo = 0; this.bone = -1; this.values = new Map();
    this.has = { colours: false, roughness: false, metalness: false, glow: false, sway: false, bone: false };
    const its = this, given = paramsOf(module, params), roll = random ?? noises.makeSeededRng(seed).next, high = (x, z) => ground?.height?.(x, z) ?? 0, lean = (x, z) => ground?.normal?.(x, z) ?? { x: 0, y: 1, z: 0 };
    const ctx = (this.ctx = {
      params: given, param: (key, value) => given[key] ?? value, random: roll, noise: noiseOf(seed), noise2d: (x = 0, y = 0) => noises.simplex2({ x, z: y, seed }), noise3d: (x = 0, y = 0, z = 0) => noises.simplex3({ x, y, z, seed }), seed, quality, device, place,
      get lod() { its.isLodRead = true; return lod; },
      tri: (...n) => { its.face(typeof n[0] === "number" ? n : n.flatMap(pointOf), 9, "tri"); },
      quad: (...n) => { its.face(typeof n[0] === "number" ? n : n.flatMap(pointOf), 12, "quad"); },
      color: (value, g, b, a = 1) => { its.ink = value === null || value === undefined ? WHITE : typeof g !== "number" ? readColour(value) : typeof value === "number" ? [value, g, b, a] : [...readColour(value).slice(0, 3), g]; if (its.ink !== WHITE) its.has.colours = true; return ctx; },
      emissive: (value, g, b) => { its.light = value === null || value === undefined ? NONE : typeof g === "number" ? [value, g, b] : readColour(value).slice(0, 3); if (its.light !== NONE) its.has.glow = true; return ctx; },
      roughness: (value) => { its.finish = [value ?? 1, its.finish[1]]; if (value !== null && value !== undefined) its.has.roughness = true; return ctx; },
      metalness: (value) => { its.finish = [its.finish[0], value ?? 0]; if (value !== null && value !== undefined) its.has.metalness = true; return ctx; },
      albedo: (value) => { const key = value ?? null; let k = its.albedos.indexOf(key); if (k < 0) k = its.albedos.push(key) - 1; its.albedo = k; return ctx; },
      smooth: () => { its.group = ++its.groups; return ctx; }, flat: () => { its.group = 0; return ctx; },
      sway: (weight) => { its.lean = weight === undefined || weight === true ? -1 : weight || 0; if (its.lean) its.has.sway = true; return ctx; },
      attribute: (key, value) => { if (typeof key !== "string") { value = key; key = "attribute"; } const list = typeof value === "number" ? [value] : [...(value ?? [0])]; let lane = its.extras.get(key); if (!lane) { its.extras.set(key, (lane = new Lane(list.length))); lane.room(lane.size * its.corners); lane.used = lane.size * its.corners; } if (lane.size !== list.length) throw new Error("the attribute '" + key + "' holds " + lane.size + " numbers, not " + list.length); its.values.set(key, list); return ctx; },
      bone: (key) => { if (key === null || key === undefined) { its.bone = -1; return ctx; } const seat = its.skeleton()?.seat.get(key); if (seat === undefined) throw new Error("the skeleton has no bone '" + key + "'"); its.bone = seat; its.has.bone = true; return ctx; },
      instances: (set) => { its.set = set ?? {}; return ctx; },
      instance: (...fields) => { if (!its.set) throw new Error("ctx.instance needs ctx.instances({ layout }) first"); its.copies.push(fields); return ctx; },
      groundY: Object.assign((x = 0, z = 0) => high(x, z), { valueOf: () => high(0, 0) }), groundNormal: (x = 0, z = 0) => lean(x, z),
    });
    recorders.set(ctx, this);
  }
  leave() {
    const { positions, colours, surface, glow, marks } = this;
    if (spareLanes.length > 1 || positions.data.length > 3 * KEPT_CORNERS) return;
    for (const lane of [positions, colours, surface, glow, marks]) lane.used = 0;
    spareLanes.push({ positions, colours, surface, glow, marks });
  }
  skeleton() { return (this.bones ??= bonesOf(this.module, this.ctx)); }
  face(n, wants, verb) {
    if (n.length < wants) throw new Error("ctx." + verb + " takes " + wants + " numbers and was given " + n.length);
    for (let i = 0; i < wants; i++) if (!Number.isFinite(n[i])) throw new Error("ctx." + verb + " was given " + n[i] + " as number " + (i + 1));
    const many = wants === 9 ? 3 : 6, { positions, colours, surface, glow, marks, ink, light, finish } = this;
    if (this.corners + many > MOST) throw new Error("this script emits more than " + MOST + " corners");
    if (positions.used + 3 * many > positions.data.length) for (const lane of [positions, colours, surface, glow, marks]) lane.room(many * lane.size);
    const p0 = positions.data, c0 = colours.data, s0 = surface.data, g0 = glow.data, m0 = marks.data, [r, gr, b] = ink, a = ink[3] ?? 1, [rough, metal] = finish, [lr, lg, lb] = light, { albedo, group, bone, lean } = this;
    let p = positions.used, q = colours.used;
    for (let k = 0; k < many; k++, p += 3, q += 4) {
      const c = 3 * (k < 3 ? k : k === 3 ? 0 : k - 2);
      p0[p] = n[c]; p0[p + 1] = n[c + 1]; p0[p + 2] = n[c + 2];
      c0[q] = r; c0[q + 1] = gr; c0[q + 2] = b; c0[q + 3] = a;
      s0[q] = rough; s0[q + 1] = metal; s0[q + 2] = 1; s0[q + 3] = lean;
      g0[p] = lr; g0[p + 1] = lg; g0[p + 2] = lb;
      m0[p] = albedo; m0[p + 1] = group; m0[p + 2] = bone;
    }
    positions.used = glow.used = marks.used = p; colours.used = surface.used = q;
    if (this.extras.size) for (const [key, lane] of this.extras) { const list = this.values.get(key); lane.room(many * lane.size); for (let k = 0; k < many; k++) for (let j = 0; j < lane.size; j++) lane.data[lane.used++] = list[j]; }
    this.corners += many;
  }

  normals() {
    const { corners } = this, p = this.positions.data, marks = this.marks.data, out = new Float32Array(3 * corners);
    let isBroken = false, isSmooth = false;
    for (let i = 0; i < corners; i += 3) {
      const a = 3 * i, ux = p[a + 3] - p[a], uy = p[a + 4] - p[a + 1], uz = p[a + 5] - p[a + 2], vx = p[a + 6] - p[a], vy = p[a + 7] - p[a + 1], vz = p[a + 8] - p[a + 2], x = uy * vz - uz * vy, y = uz * vx - ux * vz, z = ux * vy - uy * vx;
      if (x === 0 && y === 0 && z === 0) isBroken = true;
      if (marks[a + 1]) isSmooth = true;
      for (let k = 0; k < 9; k += 3) { out[a + k] = x; out[a + k + 1] = y; out[a + k + 2] = z; }
    }
    if (isSmooth) {
      const flat = out.slice(), spots = new Float64Array(3 * corners);
      for (let i = 0; i < spots.length; i++) spots[i] = Math.round(p[i] * 1e4);
      const seat = seats(corners, (i) => (marks[3 * i + 1] ? hash4(marks[3 * i + 1], spots[3 * i], spots[3 * i + 1], spots[3 * i + 2]) : -1), (i, j) => marks[3 * i + 1] === marks[3 * j + 1] && spots[3 * i] === spots[3 * j] && spots[3 * i + 1] === spots[3 * j + 1] && spots[3 * i + 2] === spots[3 * j + 2]);
      for (let i = 0; i < corners; i++) { const j = seat[i]; if (j !== i && j >= 0) for (let k = 0; k < 3; k++) out[3 * j + k] += out[3 * i + k]; }
      const seen = out.slice();
      for (let i = 0; i < corners; i++) { const j = seat[i]; if (j < 0) continue; const isAgainst = seen[3 * j] * flat[3 * i] + seen[3 * j + 1] * flat[3 * i + 1] + seen[3 * j + 2] * flat[3 * i + 2] <= 0, from = isAgainst ? flat : seen, at = isAgainst ? 3 * i : 3 * j; for (let k = 0; k < 3; k++) out[3 * i + k] = from[at + k]; }
    }
    for (let i = 0; i < out.length; i += 3) { const x = out[i], y = out[i + 1], z = out[i + 2], long = Math.sqrt(x * x + y * y + z * z); if (long > 0) { out[i] /= long; out[i + 1] /= long; out[i + 2] /= long; } else out[i + 1] = 1; }
    return { normals: out, isBroken };
  }
  metres(normals) { const { corners } = this, p = this.positions.data, out = new Float32Array(2 * corners); for (let i = 0; i < corners; i++) { const f = 3 * (i - (i % 3)), a = 3 * i, x = Math.abs(normals[f]), y = Math.abs(normals[f + 1]), z = Math.abs(normals[f + 2]); out[2 * i] = x > y && x > z ? p[a + 2] : p[a]; out[2 * i + 1] = y >= x && y >= z ? p[a + 2] : p[a + 1]; } return out; }

  joints(joints, weights) {
    const { corners } = this, bones = this.skeleton(), list = bones ? bones.sorted.map((bone) => ({ ...bone })) : null;
    if (!list) { if (joints) throw new Error("the geometry returns joints and exports no skeleton()"); return null; }
    let still = -1;
    const free = () => (still >= 0 ? still : (still = list.push({ name: "", parent: null, pivot: [0, 0, 0] }) - 1)), out = new Uint16Array(4 * corners), heavy = new Float32Array(4 * corners), marks = this.marks.data;
    if (joints) {
      const wide = joints.length / corners;
      if (wide !== 4 && wide !== 1 && wide !== 2 && wide !== 3) throw new Error("the geometry has " + corners + " corners and returns " + joints.length + " joints, four a corner");
      if (weights && weights.length !== joints.length) throw new Error("the geometry returns " + joints.length + " joints and " + weights.length + " weights");
      for (let i = 0; i < corners; i++) {
        let sum = 0;
        for (let k = 0; k < wide; k++) { const said = joints[wide * i + k], w = weights ? weights[wide * i + k] : k ? 0 : 1, seat = typeof said === "string" ? bones.seat.get(said) : bones.order[said]; if (w > 0 && seat === undefined) throw new Error("the skeleton has no bone '" + said + "'"); out[4 * i + k] = seat ?? 0; heavy[4 * i + k] = Math.max(0, w); sum += Math.max(0, w); }
        if (sum > 0) for (let k = 0; k < 4; k++) heavy[4 * i + k] /= sum; else { out[4 * i] = free(); heavy[4 * i] = 1; }
      }
    } else for (let i = 0; i < corners; i++) { const bone = marks[3 * i + 2]; out[4 * i] = bone >= 0 ? bone : free(); heavy[4 * i] = 1; }
    return { joints: list.length > 255 ? out : Uint8Array.from(out), weights: heavy, skeleton: list };
  }

  shape(said) {
    const { corners, has } = this;
    if (!corners) throw new Error("the geometry emits no face");
    const { uvs, normals: own, bounds, joints, weights } = said ?? {}, fits = (list, size, name) => { if (list.length !== size * corners) throw new Error("the geometry has " + corners + " corners and returns " + list.length + " numbers in " + name + ", " + size + " a corner (a quad is six corners: a b c, a c d)"); for (let i = 0; i < list.length; i++) if (!Number.isFinite(list[i])) throw new Error("number " + i + " of the returned " + name + " is " + list[i]); return Float32Array.from(list); };
    const made = this.normals(), lanes = [["positions", 3, this.positions.list], ["normals", 3, own ? fits(own, 3, "normals") : made.normals], ["uvs", 2, uvs ? fits(uvs, 2, "uvs") : this.metres(made.normals)]];
    if (has.colours) lanes.push(["colours", 4, this.colours.list]);
    if (has.roughness || has.metalness || has.sway) { const s = this.surface.list; if (has.sway) { const { min, max } = boxOf(this.positions.list), high = max[1] - min[1] || 1; for (let i = 3; i < s.length; i += 4) if (s[i] < 0) s[i] = (this.positions.data[(3 * (i - 3)) / 4 + 1] - min[1]) / high; } lanes.push(["surface", 4, s]); }
    if (has.glow) lanes.push(["glow", 3, this.glow.list]);
    const skin = joints || has.bone || this.module.skeleton ? this.joints(joints, weights) : null;
    if (skin) lanes.push(["joints", 4, skin.joints], ["weights", 4, skin.weights]);
    const names = [...this.extras.keys()];
    for (const key of names) lanes.push(["extra:" + key, this.extras.get(key).size, this.extras.get(key).list]);

    const marks = this.marks.data, order = new Uint32Array(corners), parts = [], bags = this.albedos.map(() => 0);
    for (let i = 0; i < corners; i += 3) bags[marks[3 * i]] += 3;
    const from = [];
    let at = 0;
    bags.forEach((count, k) => { from[k] = at; if (count) parts.push({ first: at, count, albedo: this.albedos[k] }); at += count; });
    for (let i = 0; i < corners; i++) order[from[marks[3 * i]]++] = i;

    let seat = null;
    if (!made.isBroken) seat = welded(corners, lanes);
    const name = new Int32Array(corners).fill(-1), kept = [], indices = new Uint32Array(corners);
    for (let k = 0; k < corners; k++) { const i = seat ? seat[order[k]] : order[k]; if (name[i] < 0) name[i] = kept.push(i) - 1; indices[k] = name[i]; }
    const out = { indices, parts: parts.length > 1 || parts[0].albedo !== null ? parts : undefined };
    for (const [key, size, data] of lanes) { const list = picked(data, size, kept); if (key.startsWith("extra:")) (out.extra ??= {})[key.slice(6)] = { data: list, size }; else out[key] = list; }
    if (out.extra && !out.extra.attribute && names.length === 1) out.extra.attribute = out.extra[names[0]];
    if (skin) out.skeleton = skin.skeleton;
    if (out.surface) { out.sways = has.sway; out.wears = { roughness: has.roughness, metalness: has.metalness }; }
    out.box = bounds ? boxFrom(bounds) : boxOf(out.positions);
    if (this.set) out.instances = this.instanceSet();
    return out;
  }
  instanceSet() {
    const { set, copies } = this, names = Object.keys(set.layout ?? {}), flat = [], sizes = names.map((name) => +(/x(\d)$/.exec(set.layout[name])?.[1] ?? 1));
    const put = (value, size, name) => { const list = typeof value === "number" ? [value] : ArrayBuffer.isView(value) || Array.isArray(value) ? value : value ? [value.x, value.y, value.z, value.w] : []; for (let k = 0; k < size; k++) { const v = list[k] ?? 0; if (!Number.isFinite(v)) throw new Error("an instance's '" + name + "' holds " + v); flat.push(v); } };
    for (const fields of copies) { const isNamed = fields.length === 1 && fields[0] && typeof fields[0] === "object" && !Array.isArray(fields[0]) && !ArrayBuffer.isView(fields[0]) && names.some((name) => name in fields[0]); names.forEach((name, k) => put(isNamed ? fields[0][name] : fields[k], sizes[k], name)); }
    return instanceSet({ ...set, data: set.data ?? flat, count: set.count ?? copies.length });
  }
}
const hash4 = (a, b, c, d) => { let h = Math.imul(a ^ 0x9e3779b9, 16777619); h = Math.imul(h ^ b, 16777619) ^ (h >>> 13); h = Math.imul(h ^ c, 16777619) ^ (h >>> 13); h = Math.imul(h ^ d, 16777619) ^ (h >>> 13); return h & 0x7fffffff; };
function picked(data, size, kept) { const list = new data.constructor(size * kept.length); for (let k = 0, to = 0; k < kept.length; k++) for (let from = size * kept[k], end = from + size; from < end; from++) list[to++] = data[from]; return list; }
const bitsOf = (data) => new Int32Array(data.buffer, data.byteOffset, data.length), plainBits = (b) => ((b & 0x7fffffff) === 0 ? 0 : b);
const alike = (data, size, i, j) => { for (let a = size * i, b = size * j, end = a + size; a < end; a++, b++) if (data[a] !== data[b]) return false; return true; };
function welded(corners, lanes) {
  const [[, , positions], [, , normals], [, , uvs]] = lanes, p = bitsOf(positions), n = bitsOf(normals), u = bitsOf(uvs), more = lanes.slice(3).filter(([, size, data]) => !isEven(data, size)), first = more.find(([, , data]) => data instanceof Float32Array), size = first?.[1] ?? 0, tint = first ? bitsOf(first[2]) : null;
  return seats(corners, (i) => {
    const a = 3 * i;
    let h = Math.imul(17 ^ plainBits(p[a]), 16777619); h ^= h >>> 13;
    h = Math.imul(h ^ plainBits(p[a + 1]), 16777619); h ^= h >>> 15; h = Math.imul(h ^ plainBits(p[a + 2]), 16777619); h ^= h >>> 13;
    h = Math.imul(h ^ plainBits(n[a]), 16777619); h ^= h >>> 15; h = Math.imul(h ^ plainBits(n[a + 1]), 16777619); h ^= h >>> 13; h = Math.imul(h ^ plainBits(n[a + 2]), 16777619); h ^= h >>> 15;
    h = Math.imul(h ^ plainBits(u[2 * i]), 16777619); h ^= h >>> 13; h = Math.imul(h ^ plainBits(u[2 * i + 1]), 16777619); h ^= h >>> 15;
    for (let k = size * i, end = k + size; k < end; k++) { h = Math.imul(h ^ plainBits(tint[k]), 16777619); h ^= h >>> 13; }
    return h & 0x7fffffff;
  }, (i, j) => {
    const a = 3 * i, b = 3 * j;
    if (positions[a] !== positions[b] || positions[a + 1] !== positions[b + 1] || positions[a + 2] !== positions[b + 2] || normals[a] !== normals[b] || normals[a + 1] !== normals[b + 1] || normals[a + 2] !== normals[b + 2] || uvs[2 * i] !== uvs[2 * j] || uvs[2 * i + 1] !== uvs[2 * j + 1]) return false;
    for (let k = 0; k < more.length; k++) if (!alike(more[k][2], more[k][1], i, j)) return false;
    return true;
  });
}
const isEven = (data, size) => { for (let i = size; i < data.length; i++) if (data[i] !== data[i - size]) return false; return true; };
function seats(count, hash, same) {
  let room = 16;
  while (room < 2 * count) room *= 2;
  const table = new Int32Array(room).fill(-1), out = new Int32Array(count), mask = room - 1;
  for (let i = 0; i < count; i++) {
    const h = hash(i);
    if (h < 0) { out[i] = -1; continue; }
    let at = (h ^ (h >>> 15)) & mask;
    while (table[at] >= 0 && !same(i, table[at])) at = (at + 1) & mask;
    if (table[at] < 0) table[at] = i;
    out[i] = table[at];
  }
  return out;
}

function named(error, name) {
  const its = error instanceof Error ? error : new Error(String(error));
  if (its.script) return its;
  const file = name.split(/[?#]/)[0].replace(/^\//, ""), line = String(its.stack ?? "").split("\n").map((row) => /([^\s()]+?):(\d+):(\d+)\)?$/.exec(row.trim())).find((m) => m?.[1].split("?")[0].endsWith(file));
  its.script = name; its.line = line ? +line[2] : null;
  its.message = name + (line ? ":" + line[2] : "") + ": " + its.message;
  return its;
}

export function contextOf(module, name, options = {}) { try { return new Recorder(module, name, options).ctx; } catch (error) { throw named(error, name); } }
export function emittedBy(ctx) { const its = recorders.get(ctx); return its?.corners ? { positions: its.positions.list.slice(), indices: Uint32Array.from({ length: its.corners }, (_, i) => i) } : null; }

function emitted(module, name, options) {
  const make = module.geometry ?? module.default, params = sampled(options.params ?? {}, options.samples ?? pixelsOf);
  if (params === null) return null;
  try {
    if (typeof make !== "function") throw new Error("exports no geometry(ctx)");
    const its = new Recorder(module, name, { ...options, params }), said = make(its.ctx);
    if (!its.corners && options.lod > 1) { its.face([0, 0, 0, 0, 0, 0, 0, 0, 0], 9, "tri"); its.isLodRead = true; return { its, said: null, isEmpty: true }; }
    return { its, said, isEmpty: false };
  } catch (error) { throw named(error, name); }
}
function shaped({ its, said, isEmpty }, name, options) {
  try {
    const shape = its.shape(said), done = isEmpty ? shape : turned(shape.instances && options.instances !== "apart" ? copied(shape) : shape, options.forward);
    its.leave();
    return { shape: done, isLodRead: its.isLodRead };
  } catch (error) { throw named(error, name); }
}
function build(module, name, options) { const own = emitted(module, name, options); return own && shaped(own, name, options); }
export function buildGeometry(module, name, options = {}) { const made = build(module, name, options); if (made === null) return null; made.shape.isLodRead = made.isLodRead; return made.shape; }

export const MORE = 0;
export function slicedLods(module, name, options = {}) {
  const levels = [], roll = options.random ? null : options.seed ?? 0;
  let lod = 1, own = null, isLast = false;
  return () => {
    if (isLast) return levels;
    if (!own) { own = emitted(module, name, { ...options, seed: roll ?? options.seed, lod }); return own ? MORE : null; }
    const { shape, isLodRead } = shaped(own, name, options), last = levels.at(-1), radius = Math.hypot(...[0, 1, 2].map((k) => ((levels[0] ?? shape).box.max[k] - (levels[0] ?? shape).box.min[k]) / 2));
    own = null;
    if (!last || shape.indices.length < 0.85 * last.indices.length) { if (last) last.to = Math.max(8, radius * STEPS[lod - 2]); levels.push(shape); }
    isLast = !isLodRead || lod === 5;
    lod++;
    return MORE;
  };
}
const kept = new WeakMap(), MOST_KEPT = 24;
function keyOf({ params, seed, quality, device, forward, instances }) { return JSON.stringify([params ?? {}, seed ?? 0, quality, device, forward, instances], (_, value) => { if (typeof value === "function" || typeof value === "symbol") throw new TypeError("not a plain value"); return value; }); }
export function lodsOf(module, name, options = {}) {
  if (sampled(options.params ?? {}, options.samples ?? pixelsOf) === null) return null;
  let key = null, own = null;
  if (!options.random && !options.ground && !options.place && !options.samples) { try { key = name + keyOf(options); } catch { key = null; } }
  if (key !== null) { own = kept.get(module); if (!own) kept.set(module, (own = new Map())); const had = own.get(key); if (had) return had; }
  const next = slicedLods(module, name, options);
  for (;;) { const levels = next(); if (!levels) continue; if (key !== null) { if (own.size >= MOST_KEPT) own.delete(own.keys().next().value); own.set(key, levels); } return levels; }
}
