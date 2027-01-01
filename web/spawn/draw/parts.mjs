import { World, link, wordsOfLit, sampledAs, sizeOf } from "./link.mjs";
import { parted, closes, isName } from "./text.mjs";
import { CAMERAS, CAMERA_SLOTS } from "./prelude.mjs";

const list = (v) => (Array.isArray(v) ? v : v === undefined || v === null ? [] : [v]);
const SCREENS = new Set(["surface", "display"]);
const EXPORTS = ["mesh", "model", "shader", "vertexCount", "instances", "indexBuffer", "bounds", "lods", "chunkSize", "lodBias", "attributes", "instanceAttributes", "pipeline", "pointerEvents", "detailRange", "tables", "fewer", "under"];
const PREFIXED = new RegExp("^(\\w+?)_(" + EXPORTS.join("|") + ")$");
const OWN = ["vertex", "fragment", "keep", "overlay", "VertexOutput"];
export function prefixedOf(exports) {
  const out = new Map();
  for (const name in exports) { const met = PREFIXED.exec(name); if (!met) continue; let one = out.get(met[1]); if (!one) out.set(met[1], (one = {})); one[met[2]] = exports[name]; }
  for (const [name, one] of out) { if (!isPart(one)) out.delete(name); else one.tables ??= exports.tables; }
  return out;
}
const isPart = (e) => typeof e.mesh === "function" || typeof e.model === "string" || typeof e.model === "function" || e.vertexCount !== undefined;

const ZERO = /^\s*(?:0[ui]?|0?\.0*f?|0\.0*f?)\s*$/, SHALLOW = { textureDimensions: () => true, textureLoad: (rest) => ZERO.test(rest.at(-1)), textureSampleLevel: (rest) => ZERO.test(rest.at(-1)), textureGather: () => true };
function restOf(text, from) {
  const out = []; let deep = 0, start = from;
  for (let i = from; i < text.length; i++) { const c = text[i]; if (c === "(" || c === "[") deep++; else if (c === ")" || c === "]") { if (deep-- === 0) { out.push(text.slice(start, i)); return out; } } else if (c === "," && deep === 0) { out.push(text.slice(start, i)); start = i + 1; } }
  return out.length ? out : [""];
}
export function deepNames(texts) {
  const out = new Set();
  for (const said of texts) {
    if (typeof said !== "string") continue; const text = said.replace(/\/\/[^\n]*/g, "");
    for (const met of text.matchAll(/(?:\b(\w+)\s*\(\s*(?:[0-3]\s*,\s*)?)?\b([A-Za-z_]\w*)\b(?!\s*\()/g)) { const [whole, fn, name] = met; if (fn !== undefined && Object.hasOwn(SHALLOW, fn) && SHALLOW[fn](restOf(text, met.index + whole.length).slice(1))) continue; out.add(name); }
  }
  return out;
}

export function sizesAsked(texts) {
  const asked = new Set(), names = new Set();
  for (const said of texts) if (typeof said === "string") { const text = said.replace(/\/\/[^\n]*/g, ""); for (const met of text.matchAll(/\btextureDimensions\s*\(\s*(\w+)/g)) asked.add(met[1]); if (asked.size > 0) for (const [word] of text.matchAll(/\b[A-Za-z_]\w*/g)) names.add(word); }
  return { asked, names };
}
const textsOf = (f) => [f.exports.shader, ...f.passes.map((p) => p.shader), ...[...prefixedOf(f.exports)].map(([, one]) => one.shader)];

export class Registry {
  constructor({ accessor, isHaving = () => false, filters32 = false } = {}) {
    this.world = new World({ accessor }); this.isHaving = isHaving; this.filters32 = filters32;
    this.uniforms = undefined; this.files = new Map(); this.parts = new Map(); this.passes = []; this.layers = new Map(); this.surfaceList = []; this.firstCamera = 8; this.version = 0;
  }

  add(path, exports, facts = {}) {
    const texts = [], buffers = [], lists = [];
    if (typeof exports.shader === "string") texts.push(exports.shader);
    const passes = Array.isArray(exports.passes) ? exports.passes : [];
    passes.forEach((p) => { if (typeof p.shader === "string" && !isWord(p.shader)) texts.push(p.shader); });
    for (const k in exports.buffers ?? {}) buffers.push(k);
    for (const k in exports) if (this.isHaving(exports[k])) lists.push(k);
    const surfaces = {}; let run = this.surfaceList.length;
    for (const k in exports.surfaces ?? {}) { const source = exports.surfaces[k]; const was = this.surfaceList.findIndex((s) => s.source === source); this.surfaceList.push({ source, layer: was < 0 ? this.surfaceLayers() : this.surfaceList[was].layer }); surfaces[k] = { run, layer: this.surfaceList.at(-1).layer }; run++; }
    const textures = {}; for (const k in exports.textures ?? {}) textures[k] = described(exports.textures[k], () => exports.textures[k]);
    this.drop(path);
    const file = { path, exports, facts, passes, prefixes: [] };
    this.files.set(path, file);
    this.world.add(path, texts, { listed: Array.isArray(exports.listed) ? exports.listed : undefined, textures, buffers, surfaces, lists });
    const property = facts.property ?? null;
    if (isPart(exports)) this.parts.set(path, { path, file: path, name: "", exports, property, blend: exports.pipeline?.blend ?? null });
    for (const [name, one] of prefixedOf(exports)) {
      const at = path + "#" + name; file.prefixes.push(at);
      this.world.add(at, typeof one.shader === "string" ? [one.shader] : [], { surfaces });
      const own = this.world.files.get(at), base = this.world.files.get(path);
      if (base) for (const word of OWN) if (!own.items.has(word) && base.items.has(word)) own.items.set(word, base.items.get(word));
      this.parts.set(at, { path: at, file: path, name, exports: one, property, blend: one.pipeline?.blend ?? null });
    }
    this.restack(); this.version++;
    return file;
  }

  isNumbered(path) {
    const f = this.files.get(path); if (!f) return false;
    f.deep ??= deepNames(textsOf(f)); return f.deep.has("vertexIndex");
  }

  isDeep(name) {
    for (const f of this.files.values()) { f.deep ??= deepNames(textsOf(f)); if (f.deep.has(name)) return true; }
    return false;
  }

  readBeside(name) {
    let out = null; for (const f of this.files.values()) { f.sized ??= sizesAsked(textsOf(f)); if (f.sized.asked.has(name)) { out ??= new Set(); for (const other of f.sized.names) out.add(other); } }
    return out;
  }

  surfaceLayers() { let n = 0; for (const s of this.surfaceList) n = Math.max(n, s.layer + 1); return n; }

  unnamed(part, mesh) {
    const file = this.files.get(part.file); if (!file) return null;
    const name = "unnamed" + (this.unnamedCount = (this.unnamedCount ?? 0) + 1), at = part.file + "#" + name, own = this.world.files.get(part.path);
    file.prefixes.push(at); this.world.add(at, [], { surfaces: part.e.surfaces ?? file.exports.surfaces });
    const its = this.world.files.get(at); if (own) for (const word of OWN) if (own.items.has(word)) its.items.set(word, own.items.get(word));
    const made = { path: at, file: part.file, name, exports: { ...part.e, mesh, loose: true, lods: undefined, instances: undefined }, property: null, blend: part.blend };
    this.parts.set(at, made); this.measured = false; this.measure(); return made;
  }

  drop(path) { const had = this.files.get(path); if (!had) return; this.files.delete(path); this.parts.delete(path); for (const at of had.prefixes) { this.parts.delete(at); this.world.drop(at); } this.world.drop(path); this.restack(); this.version++; }

  restack() {
    this.passes = [];
    for (const f of this.files.values()) f.passes.forEach((p, at) => this.passes.push({ pass: p, file: f.path, at, label: p.label ?? f.path + " " + at, entry: isWord(p.shader) ? p.shader : lastFn(p.shader ?? ""), targets: list(p.target) }));
    this.measured = false;
  }

  isLensRead(name) { const word = name + "_camera"; for (const f of this.files.values()) { f.lensed ??= textsOf(f).filter((text) => typeof text === "string" && text.includes("_camera")); if (f.lensed.some((text) => text.includes(word))) return true; } return false; }

  measure() {
    if (this.measured) return; this.measured = true;
    const w = this.world; w.table(); w.cameras.clear();
    const used = usage(w), many = new Set(this.passes.filter((p) => Array.isArray(p.pass.camera)).flatMap((p) => p.targets));
    for (const [name, t] of w.textures) {
      if (t.model !== undefined) continue;
      const size = t.size, three = Array.isArray(size) && size.length === 3;
      t.dimension = t.asked ?? (used.array.has(name) || (used.tapped.has(name) && !many.has(name)) ? "2d-array" : three || used.cubed.has(name) ? "3d" : "2d");
    }
    let next = this.firstCamera; const isAsked = (p) => p.targets.some((t) => w.textures.has(t) && (this.isLensRead(t) || sampledAs(w.textures.get(t).format) === "depth")), viewed = this.passes.filter((p) => p.pass.camera !== undefined), asked = viewed.filter(isAsked);
    for (const p of [...asked, ...viewed.filter((p) => !asked.includes(p))]) {
      const first = p.targets.find((t) => w.textures.has(t)); if (!first) continue;
      const several = Array.isArray(p.pass.camera), layers = several ? Math.max(1, this.layers.get(first) ?? layersOf(w.textures.get(first).size)) : 1;
      let range = p.targets.map((t) => w.cameras.get(t)).find(Boolean);
      if (!range) { range = { first: next, layers }; next += layers; if (next > CAMERAS && isAsked(p)) throw new Error(p.file + ": the pass '" + p.label + "' and those before it ask for " + next + " cameras that shaders read, and " + CAMERAS + " can be read"); }
      for (const t of p.targets) if (w.textures.has(t)) { w.cameras.set(t, range); w.textures.get(t).tiled = several && w.textures.get(t).dimension === "2d"; }
      p.cameras = range;
    }
    if (next > CAMERA_SLOTS) throw new Error("the passes ask for " + next + " cameras and a frame holds " + CAMERA_SLOTS);
  }

  kindOf(p) {
    if (p.kind) return p.kind;
    this.measure();
    const fn = this.fnOf(p);
    if (p.entry === "fragment" || p.entry === "overlay") return (p.kind = "draw");
    if (!fn && p.pass.camera !== undefined && p.file.startsWith("lib/")) return (p.kind = "draw");
    if (!fn) throw Object.assign(new Error(p.file + ": the pass '" + p.label + "' names fn " + p.entry + " and no shader says it"), { isUnsaid: p.file.startsWith("lib/") });
    if (fn.params.some((x) => x.type === "Pixel") || (fn.params.length === 0 && p.targets.length > 0 && !this.world.buffers.has(p.targets[0]))) return (p.kind = "screen");
    const first = fn.params[0];
    if (first && !first.builtin && first.name !== "" && this.world.findOf(first.type, fn.file, null)?.kind === "struct" && fn.returns !== first.type || first?.type === "VertexOutput") return (p.kind = "draw");
    return (p.kind = "compute");
  }

  fnOf(p) {
    const own = this.world.files.get(p.file)?.items.get(p.entry); if (own) return own;
    const to = this.world.table().get(p.entry); if (to) return to;
    for (const path of this.parts.keys()) { const f = this.world.files.get(path)?.items.get(p.entry); if (f) return f; }
    return null;
  }

  drawsIn(part, p) {
    const file = this.world.files.get(part.path);
    if (p.entry === "overlay") return file.items.has("overlay") ? "over" : file.items.has("fragment") || part.exports.model ? null : "flat";
    if (p.entry === "fragment") return file.items.has("overlay") && !file.items.has("fragment") ? null : "solid";
    if (file.items.has(p.entry)) return "solid";
    const any = this.world.table().get(p.entry);
    if (any && !this.parts.has(any.file.path) && !any.file.items.has("VertexOutput")) {
      if (any.returns === "bool") return "solid";
      const seen = new Set(), work = [any];
      while (work.length) { const item = work.pop(); if (seen.has(item)) continue; seen.add(item); for (const i of item.names) { const n = item.words[i]; if (file.items.has(n) && n !== "VertexOutput") return "solid"; const to = this.world.findOf(n, item.file, file); if (to) work.push(to); } }
    }
    return null;
  }

  leavesNothing(part, p) {
    if (p.entry === "fragment" || p.entry === "overlay" || p.targets.some((t) => sampledAs(this.world.textures.get(t)?.format ?? "") !== "depth")) return false;
    const fn = this.world.files.get(part.path)?.items.get(p.entry) ?? this.world.table().get(p.entry); return fn?.returns === "bool" && fn.words.slice(fn.body).join(" ") === "{ return false ; }";
  }

  returnOf(part) {
    const f = this.world.files.get(part.path).items.get("fragment");
    return f ? f.returns : part.exports.model ? "Painted_" : "Lit";
  }

  storable(part) { const r = this.returnOf(part); return part.blend === null && (r === "Lit" || r === "Painted_") && part.exports.pipeline?.depthWriteEnabled !== false && !/^(always|greater)/.test(part.exports.pipeline?.depthCompare ?? "") && !part.exports.pipeline?.cannotStore; }

  wants(p, part, { formats = {}, filters32 = this.filters32 } = {}) {
    this.measure();
    const kind = this.kindOf(p), w = this.world, pass = p.pass;
    const targets = p.targets.filter((t) => !w.buffers.has(t)).map((t) => ({ name: t, format: SCREENS.has(t) ? "rgba8unorm" : (formats[t] ?? w.textures.get(t)?.format ?? missing(p, t)) }));
    const colours = targets.filter((t) => sampledAs(t.format) !== "depth"), eye = pass.camera === undefined || pass.mainCamera === true;
    const base = { file: p.file, entry: p.entry, targets: colours, main: eye, eye: pass.camera === undefined, depth: colours.length === 0 && targets.length > 0, filters32, uniforms: this.uniforms, encode: p.targets.some((t) => SCREENS.has(t)) && pass.encoded !== true };
    if (kind === "compute") return { ...base, kind, main: true, eye: true, target: p.targets.length === 1 && w.buffers.has(p.targets[0]) ? p.targets[0] : undefined, round: pass.round, targets: [] };
    if (kind === "screen") return { ...base, kind, solid: colours.some((t) => w.textures.get(t.name)?.dimension === "3d"), tiles: pass.tiles ? pass.awake : undefined, stored: pass.surfaces === true ? this.storedBy(p) : undefined };
    const e = part.exports, attributes = { ...(e.attributes ?? {}) };
    if (e.model !== undefined) Object.assign(attributes, { normal: "float32x3", uv: "float32x2", slot: "uint32", color: "float32x4", weights: "unorm8x4", joints: "uint16x4" });
    const plain = pass.plainer === undefined ? undefined : pass.plainer === "lit" ? "lit" : pass.plainer === "over" ? "over" : "own";
    return { ...base, kind, part: part.path, attributes, instanceAttributes: e.instanceAttributes ?? {}, quads: e.vertexCount !== undefined && e.mesh === undefined && e.model === undefined, model: e.model !== undefined, copies: e.mesh !== undefined || e.model !== undefined, loose: e.loose === true, backdrop: isBackdrop({ ...(e.pipeline ?? {}), ...(pass.pipeline ?? {}) }), clip: this.clips === true && pass.camera !== undefined, each: e.instances !== undefined, packs: this.packsOf(e), plain, store: typeof pass.surfaces === "number" ? pass.surfaces : 0 };
  }

  packsOf(e) {
    if (e.instances === undefined || Array.isArray(e.instances) || typeof e.vertexCount !== "number" || e.indexBuffer !== undefined || e.mesh !== undefined || e.model !== undefined || /strip/.test(e.pipeline?.topology ?? "")) return undefined;
    const isField = typeof e.instances === "string" && !this.world.buffers.has(e.instances); return { vertices: Math.max(1, Math.floor(e.vertexCount)), count: isField ? e.instances : null };
  }

  storedBy(p) {
    const words = wordsOfLit(this.world), after = this.passes.filter((q) => typeof q.pass.surfaces === "number" && q.pass.surfaces >= words && (q.pass.camera === undefined) === (p.pass.camera === undefined));
    const near = after.filter((q) => q.file === p.file), from = (near.length ? near : after).sort((a, b) => a.pass.surfaces - b.pass.surfaces)[0];
    if (!from) throw new Error(p.file + ": the pass '" + p.label + "' reads stored surfaces and none stores " + words + " words");
    const depth = from.targets.find((t) => sampledAs(this.world.textures.get(t)?.format ?? "") === "depth"), stores = from.targets.filter((t) => t !== depth);
    return { first: stores[0], second: stores[1] ?? null, depth, words: from.pass.surfaces, pass: from };
  }

  link(want, later) { return link(this.world, want, later); }

  rowSize(type, file) {
    const from = this.world.files.get(file); const find = Object.assign((n) => this.world.findOf(n, from ?? this.world.kernel, from ?? null), { number: (t) => +t.replace(/u$/, "") });
    return sizeOf(type, find);
  }
}

export const isBackdrop = (p) => p.depthCompare === "always" && p.depthWriteEnabled === false && !p.blend;
const isWord = (s) => typeof s === "string" && /^\s*[A-Za-z_]\w*\s*$/.test(s);
const lastFn = (text) => [...text.matchAll(/\bfn\s+(\w+)\s*\(/g)].at(-1)?.[1] ?? "";
const missing = (p, t) => { throw new Error(p.file + ": the pass '" + p.label + "' draws into '" + t + "' and no file says it (export const textures)"); };
const layersOf = (size) => (Array.isArray(size) && typeof size[2] === "number" ? size[2] : 1);

export function described(t, now = () => t) {
  if (typeof t === "string" || Array.isArray(t)) t = { source: t };
  const layered = t.dimension === "2d-array" || t.cell !== undefined || (Array.isArray(t.source) && t.dimension !== "3d");
  const live = (key) => ({ enumerable: true, configurable: true, get() { const is = now(); return typeof is === "string" || Array.isArray(is) ? (key === "source" ? is : undefined) : is?.[key]; } });
  return Object.defineProperties({ ...t, given: t, format: t.format ?? "rgba8unorm-srgb", dimension: "2d", asked: layered ? "2d-array" : t.dimension }, { source: live("source"), size: live("size") });
}

const PLACES = { textureSample: 3, textureSampleBias: 4, textureSampleLevel: 4, textureSampleCompare: 4, textureSampleCompareLevel: 4, textureSampleGrad: 5, textureLoad: 3 };

function usage(world) {
  const array = new Set(), cubed = new Set(), tapped = new Set();
  const names = world.textures;
  for (const f of world.files.values()) for (const item of f.items.values()) {
    if (item.kind !== "fn") continue; const w = item.words;
    for (const i of item.names) {
      const plain = w[i].endsWith("_next_") ? w[i].slice(0, -6) : w[i]; if (!names.has(plain)) continue;
      if (w[i - 1] === "(" && w[i - 2] === "textureNumLayers") array.add(plain);
      if (w[i - 1] === "(" && w[i - 2] in PLACES && plain === w[i]) {
        const open = i - 1, args = parted(w, open + 1, closes(w, open)), n = PLACES[w[i - 2]];
        if (args.length > n && !(w[i - 2] === "textureSampleLevel" && args.length === n) && !offset(w, args.at(-1))) array.add(plain);
        const at = args[w[i - 2] === "textureLoad" ? 1 : 2]; if (at && /^vec3/.test(w[at[0]]) && args.length <= n) cubed.add(plain);
      }
      if (w[i + 1] === "(" && plain === w[i]) { const args = parted(w, i + 2, closes(w, i + 1)); if (args.length > 1) tapped.add(plain); }
    }
  }
  for (const n of cubed) if (array.has(n)) cubed.delete(n);
  return { array, cubed, tapped };
}
const offset = (w, [a, b]) => /^vec[23]i$/.test(w[a]) && b - a > 1 && isName(w[a]);
