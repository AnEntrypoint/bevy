import { onceEach } from "./once.mjs";
import { asOneSite } from "./one-site.mjs";
import { rewritten, isThreaded, mayLink, spent } from "./rewriter.mjs";
import { parse, words, joined, closes, parted, references, isName, KEY, BUILTIN } from "./text.mjs";
import { prelude, CAMERAS } from "./prelude.mjs";

const OWN = new Set(["vertex", "fragment", "keep", "overlay", "VertexOutput"]);
const LAST = "lib/frame/words.js";
const ADDED = { at: "vec3f", thing: "Thing", frontFacing: "bool", pixel: "vec2f", instanceIndex: "u32", normal: "vec3f", flat: "bool", slot: "f32", uv: "vec2f", local: "vec3f", axes: "mat3x3f" };
const UNSAID = new Map([["irradiance", "openAt"]]);
const FOLDS = /(_said|_asked)$|^(isEye|isDepth_|isPick_|isMainCamera)$/;
const NONE = [];
const ZERO = { roughness: "1.0", metalness: "0.0", emissive: "vec3f(0.0)", alpha: "1.0", air: "false" };

export const FORMATS = {
  uint8: ["u32", 1], uint8x2: ["vec2u", 2], uint8x4: ["vec4u", 4], sint8: ["i32", 1], sint8x2: ["vec2i", 2], sint8x4: ["vec4i", 4], unorm8: ["f32", 1], unorm8x2: ["vec2f", 2], unorm8x4: ["vec4f", 4], snorm8: ["f32", 1], snorm8x2: ["vec2f", 2], snorm8x4: ["vec4f", 4],
  uint16: ["u32", 2], uint16x2: ["vec2u", 4], uint16x4: ["vec4u", 8], sint16: ["i32", 2], sint16x2: ["vec2i", 4], sint16x4: ["vec4i", 8], unorm16: ["f32", 2], unorm16x2: ["vec2f", 4], unorm16x4: ["vec4f", 8], snorm16: ["f32", 2], snorm16x2: ["vec2f", 4], snorm16x4: ["vec4f", 8], float16: ["f32", 2], float16x2: ["vec2f", 4], float16x4: ["vec4f", 8],
  float32: ["f32", 4], float32x2: ["vec2f", 8], float32x3: ["vec3f", 12], float32x4: ["vec4f", 16], uint32: ["u32", 4], uint32x2: ["vec2u", 8], uint32x3: ["vec3u", 12], uint32x4: ["vec4u", 16], sint32: ["i32", 4], sint32x2: ["vec2i", 8], sint32x3: ["vec3i", 12], sint32x4: ["vec4i", 16], "unorm10-10-10-2": ["vec4f", 4], "unorm8x4-bgra": ["vec4f", 4],
};

const isTool = (path) => /^lib\/(?:([^/]+)\/\1|[^/]+)\.m?js$/.test(path);
export const sampledAs = (format) => (/^(depth|stencil)/.test(format) ? "depth" : /uint$/.test(format) ? "u32" : /sint$/.test(format) ? "i32" : "f32");
const DIMS = { "2d": "2d", "2d-array": "2d_array", "3d": "3d" };
export const textureType = (t) => (sampledAs(t.format) === "depth" ? "texture_depth_" + DIMS[t.dimension] : "texture_" + DIMS[t.dimension] + "<" + sampledAs(t.format) + ">");

const clean = (type) => type.replace(/\s+/g, "");
const VEC = /^vec([234])(?:<(\w+)>|([fiuh]))$/;
const LETTER = { f: "f32", i: "i32", u: "u32", h: "f16" };

function shape(type) {
  const t = clean(type), v = VEC.exec(t);
  if (v) return { n: +v[1], of: v[2] ?? LETTER[v[3]] };
  const m = /^mat([234])x([234])(?:<f32>|f)$/.exec(t);
  if (m) return { n: +m[1] * +m[2], of: "f32", columns: +m[1], rows: +m[2] };
  return { n: 1, of: t };
}

export class World {
  constructor({ accessor = () => null, isFast = false } = {}) {
    this.files = new Map(); this.order = 0; this.accessor = accessor; this.isFast = isFast;
    this.textures = new Map(); this.buffers = new Map(); this.surfaces = new Map(); this.lists = new Map(); this.cameras = new Map();
    this.globals = null; this.asked = null; this.folded = new WeakMap(); this.generated = new Map();
    this.named = new Map(); this.questions = new Map(); this.turn = 0; this.askedBy = null; this.linked = new Map(); this.fresh = [];
    this.kernel = this.add("", [prelude], { rank: -1 });
  }

  add(path, texts, { listed, rank, textures = {}, buffers = [], surfaces = {}, lists = [] } = {}) {
    const lib = path.startsWith("lib/"), items = new Map(), directives = new Set();
    for (const text of texts) {
      const parsed = parse(text, path || "the drawing part's own words");
      for (const d of parsed.directives) directives.add(d);
      for (const item of parsed.items) {
        if (item.kind === "const_assert") { items.set("assert " + items.size, item); continue; }
        const was = items.get(item.name);
        if (was !== undefined) { if (joined(was.words) === joined(item.words)) continue; throw new Error(path + ":" + item.line + ": '" + item.name + "' is said twice in this file"); }
        items.set(item.name, item);
      }
    }
    const was = this.files.get(path);
    const file = { path, lib, rank: rank ?? (path === LAST ? 0 : lib ? (isTool(path) ? 1.5 : 1) : 2), order: was?.order ?? this.order++, items, directives, listed: listed && lib ? new Set(listed) : null, textures, buffers, surfaces, lists };
    for (const item of items.values()) item.file = file;
    this.forgets(was); for (const name of items.keys()) { const had = this.named.get(name); if (had === undefined) this.named.set(name, [file]); else { had.push(file); if (had.length > 1) had.sort((a, b) => a.order - b.order); } }
    this.files.set(path, file); this.stale();
    return file;
  }

  forgets(file) { if (file !== undefined) for (const name of file.items.keys()) { const had = this.named.get(name), at = had?.indexOf(file) ?? -1; if (at >= 0) had.splice(at, 1); } }
  drop(path) { const was = this.files.get(path); if (was === undefined) return; this.files.delete(path); this.forgets(was); this.stale(); }
  stale() { this.turn++; this.globals = null; this.asked = null; this.generated.clear(); this.folded = new WeakMap(); }

  table() {
    if (this.globals !== null) return this.globals;
    const out = (this.globals = new Map());
    const files = [...this.files.values()].sort((a, b) => a.rank - b.rank || a.order - b.order);
    this.textures.clear(); this.buffers.clear(); this.lists.clear(); this.surfaces.clear();
    for (const f of files) {
      for (const [name, item] of f.items) {
        if (item.kind === "const_assert") continue;
        if (f.listed !== null && !f.listed.has(name)) continue;
        if (OWN.has(name) && !(f.lib && f.listed !== null)) continue;
        if (name === "castShadow" && (f.items.has("fragment") || f.items.has("vertex"))) continue;
        if (f.lib && f.listed === null && out.get(name)?.file.listed?.has(name)) continue;
        if (!f.lib && out.get(name)?.file.listed?.has(name) && shapeOf(out.get(name)) !== shapeOf(item)) continue;
        out.set(name, item);
      }
      for (const k in f.textures) this.textures.set(k, Object.defineProperties({}, { ...Object.getOwnPropertyDescriptors(f.textures[k]), file: { value: f, enumerable: true, writable: true, configurable: true } }));
      for (const k of f.buffers) this.buffers.set(k, f);
      for (const k of f.lists) this.lists.set(k, f);
      for (const k in f.surfaces) this.surfaces.set(k, f.surfaces[k]);
    }
    return out;
  }

  said(name) {
    this.table();
    for (const f of OWN.has(name) ? this.files.values() : this.named.get(name) ?? NONE) if (f.rank > 0 && f.items.has(name)) return true;
    return false;
  }

  sized(name, many) {
    let got = null;
    for (const f of OWN.has(name) ? this.files.values() : this.named.get(name) ?? NONE) { const item = f.items.get(name); if (item?.kind !== "fn" || item.params.length !== many || (f.listed !== null && !f.listed.has(name))) continue; if (got === null || f.rank > got.file.rank || (f.rank === got.file.rank && f.order > got.file.order)) got = item; }
    return got;
  }

  beneath(top) {
    let out;
    for (const f of [...this.files.values()].sort((a, b) => a.rank - b.rank || a.order - b.order)) if (f.rank < top.file.rank && (f.listed === null || f.listed.has(top.name))) out = f.items.get(top.name) ?? out;
    return out;
  }

  findOf(name, file, part) {
    if (part && OWN.has(name)) { const own = part.items.get(name); if (own) return own; }
    const own = file.items.get(name);
    if (own && !OWN.has(name)) {
      if (!file.lib && file.path !== "") return own;
      if (file.listed !== null && !file.listed.has(name)) return own;
    }
    if (part) { const theirs = part.items.get(name); if (theirs && !OWN.has(name) && theirs.kind === "fn" && theirs.params.some((p) => p.type === "VertexOutput")) return theirs; }
    const shared = this.table().get(name);
    if (own && shared && !OWN.has(name) && shapeOf(own) !== shapeOf(shared)) return own;
    return shared ?? (OWN.has(name) ? undefined : (own ?? this.nearby(name, file)));
  }

  nearby(name, file) {
    const folder = file.path.slice(0, file.path.lastIndexOf("/") + 1); let any;
    for (const f of this.named.get(name) ?? NONE) { if (!f.lib || f.path === file.path) continue; const item = f.items.get(name); if (folder !== "" && f.path.startsWith(folder)) return item; any ??= item; }
    return any;
  }

  question(kind, name, path = "", part = "") {
    const key = kind + "\n" + name + "\n" + path + "\n" + part; let one = this.questions.get(key);
    if (one === undefined) this.questions.set(key, (one = { key, kind, name, path, part, turn: -1, answer: 0 })); return one;
  }
  questionOf(key) { const [kind, name, path, part] = key.split("\n"); return this.question(kind, name, path, part); }

  answer(q) {
    if (LIVE.has(q.kind)) return this.answerOf(q); if (q.turn !== this.turn) { const turn = this.turn; q.answer = this.answerOf(q); q.turn = turn; }
    return q.answer;
  }
  answerOf({ kind, name, path, part }) {
    if (kind === "texture") { const t = this.textureOf(name); return t ? t.format + " " + t.dimension + " " + (t.tiled === true) : ""; }
    if (kind === "camera") { this.table(); const c = this.cameras.get(name); return c ? c.first + " " + c.layers : ""; }
    if (kind === "buffer" || kind === "list") { this.table(); return (kind === "buffer" ? this.buffers : this.lists).has(name); }
    if (kind === "words") { const said = this.words(name); return said === null ? 0 : hashOf(said); }
    if (kind === "said") return this.said(name);
    if (kind === "asked") return this.asks().has(name);
    if (kind === "sized") return stampOf(this.sized(name, +path));
    const file = this.files.get(path), beside = part === "" ? null : this.files.get(part);
    if (kind === "file") return file !== undefined; if (file === undefined || beside === undefined) return "gone";
    if (kind === "own") return stampOf(file.items.get(name));
    if (kind === "owns") return this.owns(name, file);
    if (kind === "surface") { const s = this.surfaceOf(name, file, beside); return s === undefined ? "" : s.run + " " + s.layer; }
    return stampOf(this.findOf(name, kind === "loose" ? { ...file, lib: false } : file, beside));
  }
  textureOf(name) { this.table(); return this.textures.get(name); }
  surfaceOf(name, file, part) { this.table(); return file.surfaces?.[name] ?? part?.surfaces?.[name] ?? this.surfaces.get(name); }
  recalls(entries) { for (const one of entries) { const had = this.linked.get(one.want) ?? []; if (had.length < MOST_ANSWERS) this.linked.set(one.want, [...had, one]); } }
  isAnswered(questions, answers) { for (let i = 0; i < questions.length; i++) if (this.answer(questions[i]) !== answers[i]) return false; return true; }

  asks() {
    if (this.asked !== null) return this.asked;
    if (this.askedBy !== null && this.isAnswered(this.askedBy.questions, this.askedBy.answers)) return (this.asked = this.askedBy.names);
    let had = new Set(); const by = new Asks(this, true);
    for (let turn = 0; turn < 6; turn++) {
      this.asked = had; this.folded = new WeakMap();
      const seen = new Set(), names = new Set(), work = [];
      const root = this.table().get("lit"); by.findOf("lit", this.kernel, null); if (root) work.push(root);
      while (work.length) {
        const item = work.pop(); if (seen.has(item)) continue; seen.add(item); names.add(item.name);
        const now = by.fold(item, { eye: true, depth: false, main: true });
        for (const i of now.names) { const to = by.findOf(now.words[i], item.file, null); if (to) work.push(to); }
      }
      const same = names.size === had.size && [...names].every((n) => had.has(n)); had = names; if (same) break;
    }
    this.folded = new WeakMap(); this.asked = had; this.askedBy = { ...by.said(), names: had };
    return had;
  }

  truth(name, flags) {
    if (name === "isEye") return flags.eye;
    if (name === "isMainCamera") return flags.main;
    if (name === "isDepth_") return flags.depth;
    if (name === "isPick_") return flags.pick;
    if (name.endsWith("_said")) return this.said(name.slice(0, -5));
    return (this.asked ?? this.asks()).has(name.slice(0, -6));
  }

  fold(item, flags) {
    if (!item.names.some((i) => FOLDS.test(item.words[i]))) return item;
    const key = (flags.eye ? 1 : 0) | (flags.main ? 2 : 0) | (flags.depth ? 4 : 0) | (flags.pick ? 8 : 0);
    let kept = this.folded.get(item); if (!kept) this.folded.set(item, (kept = []));
    if (kept[key]) return kept[key];
    const list = item.words.slice();
    for (const i of item.names) if (FOLDS.test(list[i]) && !this.owns(list[i], item.file)) list[i] = this.truth(list[i], flags) ? "true" : "false";
    const out = { ...item, words: pruned(list) };
    if (item.kind === "fn") out.body = out.words.indexOf("{", closes(out.words, 2));
    out.names = references(out); out.members = new Set(); for (let i = 1; i < out.words.length; i++) if (out.words[i - 1] === "." && isName(out.words[i])) out.members.add(out.words[i]);
    return (kept[key] = out);
  }

  owns(name, file) { return file.items.has(name) || this.table().has(name) || (/_(said|asked)$/.test(name) && this.words(name) !== null); }

  words(name) {
    let kept = this.generated.get(name);
    if (kept === undefined) { kept = this.accessor(name)?.replace(/\.row\b/g, ".at") ?? null; this.generated.set(name, kept); }
    return kept;
  }
}

const LIVE = new Set(["texture", "camera", "surface"]);
export function hashOf(text) {
  let a = 0xdeadbeef, b = 0x41c6ce57;
  for (let i = 0; i < text.length; i++) { const c = text.charCodeAt(i); a = Math.imul(a ^ c, 2654435761); b = Math.imul(b ^ c, 1597334677); }
  a = Math.imul(a ^ (a >>> 16), 2246822507) ^ Math.imul(b ^ (b >>> 13), 3266489909); b = Math.imul(b ^ (b >>> 16), 2246822507) ^ Math.imul(a ^ (a >>> 13), 3266489909);
  return 4294967296 * (2097151 & b) + (a >>> 0);
}
const stampOf = (item) => (item ? (item.stamp ??= hashOf([item.kind, item.file.path, item.file.lib, [...item.file.directives].join(), JSON.stringify(item.attributes), item.words.join(" ")].join("\n"))) : 0);

class Over {
  constructor(map, note) { this.map = map; this.note = note; this.own = new Map(); this.asked = new Map(); }
  get(name) { if (this.own.has(name)) return this.own.get(name); let got = this.asked.get(name); if (got === undefined) { got = this.map.get(name) ?? null; this.asked.set(name, got); this.note(name); } return got ?? undefined; }
  has(name) { return this.get(name) !== undefined; }
  set(name, value) { this.own.set(name, value); }
}

class Asks {
  constructor(world, isAsking = false) {
    world.table(); this.world = world; this.kernel = world.kernel; this.isAsking = isAsking; this.asked = new Set(); this.found = new Map(); this.part = null; this.folded = new Map();
    const over = (map, kind) => new Over(map, (name) => this.note(kind, name));
    this.textures = over(world.textures, "texture"); this.buffers = over(world.buffers, "buffer"); this.lists = over(world.lists, "list"); this.cameras = over(world.cameras, "camera"); this.says = over({ get: (name) => world.words(name) ?? undefined }, "words");
  }
  note(kind, name, path, part) { this.asked.add(this.world.question(kind, name, path, part)); }
  said() { const questions = [...this.asked]; return { questions, answers: questions.map((q) => this.world.answer(q)) }; }
  fileOf(path) { if (path === undefined) return undefined; this.note("file", "", path); return this.world.files.get(path); }
  own(file, name) { this.note("own", name, file.path); return file.items.get(name); }
  words(name) { return this.says.get(name) ?? null; }
  surfaceOf(name, file, part) { this.note("surface", name, file.path, part?.path); return this.world.surfaceOf(name, file, part); }
  sized(name, many) { this.note("sized", name, "" + many); return this.world.sized(name, many); }
  beneath(top) { return this.world.beneath(top); }
  findOf(name, file, part) {
    if (part !== this.part) { this.part = part; this.found.clear(); }
    let of = this.found.get(file); if (of === undefined) this.found.set(file, (of = new Map())); if (of.has(name)) return of.get(name);
    const got = this.world.findOf(name, file, part); of.set(name, got); this.note(this.world.files.get(file.path) === file ? "find" : "loose", name, file.path, part?.path); return got;
  }
  fold(item, flags) {
    let is = this.folded.get(item);
    if (is === undefined) {
      const names = new Set(); for (const i of item.names) if (FOLDS.test(item.words[i])) names.add(item.words[i]); this.folded.set(item, (is = names.size > 0));
      for (const name of names) { this.note("owns", name, item.file.path); const met = /^(.*)_(said|asked)$/.exec(name); if (met && !(this.isAsking && met[2] === "asked")) this.note(met[2], met[1]); }
    }
    return is ? this.world.fold(item, flags) : item;
  }
}

function ends(list, at) {
  if (list[at] === "{") return closes(list, at) + 1;
  if (list[at] === "if") { let i = ends(list, closes(list, at + 1) + 1); if (list[i] === "else") i = ends(list, i + 1); return i; }
  let deep = 0; for (let i = at; i < list.length; i++) { const w = list[i]; if (w === "(" || w === "{" || w === "[") deep++; else if (w === ")" || w === "}" || w === "]") deep--; else if (w === ";" && deep === 0) return i + 1; }
  return list.length;
}

function truthOf(list) {
  while (list[0] === "(" && closes(list, 0) === list.length - 1) list = list.slice(1, -1);
  const split = (by) => { const at = parted(list, 0, list.length, by); return at.length > 1 ? at.map(([a, b]) => list.slice(a, b)) : null; };
  const or = split("||");
  if (or) { const is = or.map(truthOf); if (is.some((x) => x.is === true)) return { is: true }; const left = is.map((x, i) => [x, or[i]]).filter(([x]) => x.is !== false); return left.length ? { is: undefined, list: together(left, "||") } : { is: false }; }
  const and = split("&&");
  if (and) { const is = and.map(truthOf); if (is.some((x) => x.is === false)) return { is: false }; const left = is.map((x, i) => [x, and[i]]).filter(([x]) => x.is !== true); return left.length ? { is: undefined, list: together(left, "&&") } : { is: true }; }
  if (list[0] === "!") { const x = truthOf(list.slice(1)); if (x.is !== undefined && (list.length === 2 || (list[1] === "(" && closes(list, 1) === list.length - 1))) return { is: !x.is }; }
  if (list.length === 1 && (list[0] === "true" || list[0] === "false")) return { is: list[0] === "true" };
  return { is: undefined, list };
}
const together = (left, by) => left.flatMap(([x, own], i) => [...(i ? [by] : []), ...(left.length > 1 ? ["(", ...(x.list ?? own), ")"] : (x.list ?? own))]);

export function pruned(list) {
  const out = [];
  for (let i = 0; i < list.length; ) {
    if (list[i] !== "if") { out.push(list[i++]); continue; }
    const open = list[i + 1] === "(" && list[closes(list, i + 1) + 1] === "{" ? i + 1 : -1;
    let brace = open < 0 ? i + 1 : closes(list, i + 1) + 1;
    if (open < 0) { let deep = 0; while (list[brace] !== "{" || deep > 0) { if (list[brace] === "(") deep++; if (list[brace] === ")") deep--; brace++; } }
    const cond = truthOf(list.slice(i + 1, brace)), end = closes(list, brace) + 1;
    const then = pruned(list.slice(brace, end)), other = list[end] === "else" ? ends(list, end + 1) : end, rest = other > end ? pruned(list.slice(end + 1, other)) : null;
    const after = out[out.length - 1] === "else";
    if (cond.is === true) out.push(...then);
    else if (cond.is === false) { if (rest) out.push(...(rest[0] === "if" && !after ? ["{", ...rest, "}"] : rest)); else if (after) out.push("{", "}"); }
    else out.push("if", "(", ...(cond.list ?? []), ")", ...then, ...(rest && rest.length ? ["else", ...rest] : []));
    i = other;
  }
  return out;
}

export function sizeOf(type, find) {
  const t = clean(type), s = shape(t);
  const one = { f32: 4, i32: 4, u32: 4, f16: 2, bool: 4, Thing: 4 };
  if (t in one) return [one[t], one[t]];
  if (s.columns) { const a = s.rows === 2 ? 8 : 16; return [a * s.columns, a]; }
  if (s.n > 1) { const b = one[s.of] ?? 4; return [b * s.n, b * (s.n === 3 ? 4 : s.n)]; }
  let m = /^atomic<(.+)>$/.exec(t); if (m) return [4, 4];
  if (t.startsWith("array<")) {
    const inner = words(t).words, p = parted(inner, 2, inner.length - 1);
    const [size, align] = sizeOf(joined(inner.slice(...p[0])), find), stride = Math.ceil(size / align) * align;
    return [p[1] ? stride * find.number(joined(inner.slice(...p[1]))) : stride, align, stride];
  }
  const item = find(t); if (!item) throw new Error("no size is known of " + type);
  if (item.kind === "alias") return sizeOf(joined(item.words.slice(item.words.indexOf("=") + 1, -1)), find);
  let at = 0, most = 1;
  for (const f of item.fields) { let [size, align] = sizeOf(f.type, find); if (f.attributes.align) align = +f.attributes.align; if (f.attributes.size) size = +f.attributes.size; at = Math.ceil(at / align) * align + size; most = Math.max(most, align); }
  return [Math.ceil(at / most) * most, most];
}

const WAYS = { over: (n) => (n === "lit" ? [] : [n + "_plainer"]), own: (n) => [n + "_bare", n + "_plainer"], lit: () => [] };
const KNOWN = { color: "vec3f", at: "vec3f", normal: "vec3f", roughness: "f32", metalness: "f32", emissive: "vec3f" };
const WRITES = /^atomic(Store|Add|Sub|Max|Min|And|Or|Xor|Exchange|CompareExchangeWeak)$/;

export function wordsOfLit(world) {
  const lit = world.table().get("Lit"); let n = 4;
  for (const f of lit.fields) if (!(f.name in KNOWN)) n += shape(f.type).n;
  return n;
}

const spoken = new Map();
function ownWords(text) { let got = spoken.get(text); if (got === undefined) { if (spoken.size > 4096) spoken.clear(); spoken.set(text, (got = parse(text, "the drawing part's own words").items)); } return got; }

class Program {
  constructor(world, want) {
    this.world = world = new Asks(world); this.want = want; this.part = want.part ? world.fileOf(want.part) : null;
    if (want.part && !this.part) throw new Error(want.part + " is no file that draws");
    this.kernel = world.kernel; this.extra = new Map(); this.bindings = new Map(); this.done = new Map(); this.twins = new Map(); this.names = new Map(); this.taken = new Map();
    this.flags = { eye: (want.eye ?? want.main) === true, main: want.main === true, depth: want.depth === true, pick: want.pick === true };
    this.enables = new Set(); this.added = new Set(); this.wide = new Set(); this.stage = 0; this.stages = new Map();
    this.out = "VertexOutput"; this.consts = new Map();
    this.find = Object.assign((name) => this.look(name, this.part ?? this.kernel), { number: (text) => this.number(text) });
  }

  number(text) {
    const n = Number(text.replace(/[ui]$/, "")); if (Number.isFinite(n)) return n;
    const item = this.look(text, this.part ?? this.kernel); if (item?.kind === "const") return this.number(joined(item.words.slice(item.words.indexOf("=") + 1, -1)).trim());
    const list = words(text).words, sum = list.map((w) => (isName(w) ? this.number(w) : w.replace(/^([\d.]+)[uif]$/, "$1"))).join(" ");
    if (/^[\d\s.+*/()%<>&|-]+$/.test(sum)) return Function("return (" + sum + ")")();
    throw new Error("no number is known of " + text);
  }

  say(text) { for (const one of ownWords(text)) { const item = { ...one }; item.file = this.kernel; this.extra.set(item.name, item); } }

  look(name, file) {
    if (this.outItem && (name === "VertexOutput" || name === this.out)) return this.outItem;
    if (this.root && file === this.kernel && name === this.root.name) return this.root;
    const extra = this.extra.get(name); if (extra) return extra;
    const found = this.world.findOf(name, file, this.part);
    if (this.want.plain && found?.kind === "fn") for (const twin of WAYS[this.want.plain](name)) { const to = this.world.findOf(twin, file, this.part); if (to) return to; }
    return found;
  }

  bind(key, make) { let b = this.bindings.get(key); if (!b) this.bindings.set(key, (b = { key, stages: 0, ...make() })); return b; }

  texture(name) {
    const t = this.world.textures.get(name); if (!t) return null;
    return this.bind("texture " + name, () => ({ name, resource: "texture", texture: name, type: textureType(t), sample: sampledAs(t.format), dimension: t.dimension, format: t.format }));
  }

  special(name, item, next) {
    const w = this.world;
    if (name === "camera") return { text: "camera", bind: "camera" };
    if (name === "mainCamera") return { text: "cameras_[0].c", bind: "cameras_" };
    if (name === "cameras_" || name === "fields_" || name === "pass_" || name === "surfaceFours_") return { text: name, bind: name };
    if (name === "linearSampler" || name === "nearestSampler" || name === "repeatSampler" || name === "shadowSampler") return { text: name, bind: name };
    if (UNSAID.has(name)) { const instead = this.look(UNSAID.get(name), item.file); if (instead) return { item: instead }; }
    if (name === "gpuBenchmark") return { text: "pass_.benchmark", bind: "pass_" };
    if (name === "detail" ) return { text: "pass_.detail", bind: "pass_" };
    if (name === "clearColor") return { text: "pass_.clear", bind: "pass_" };
    if (w.textures.has(name)) {
      if (next !== "(") return { text: name, on: this.texture(name) };
      const own = this.look(name + "_at_", item.file); if (own) return { item: own };
      this.tap(name); return { item: this.extra.get(name + "_tap_") };
    }
    if (name.endsWith("_uv_") && w.textures.has(name.slice(0, -4))) return { item: this.look("there_", this.kernel) };
    if (name.endsWith("_next_") && w.textures.has(name.slice(0, -6))) {
      const of = name.slice(0, -6), t = w.textures.get(of);
      return { text: name, on: this.bind("next " + of, () => ({ name, resource: "storage texture", texture: of, format: t.format, dimension: t.dimension, type: "texture_storage_" + DIMS[t.dimension] + "<" + t.format + ", write>" })) };
    }
    if (name.endsWith("_camera") && w.cameras.has(name.slice(0, -7))) return { camera: w.cameras.get(name.slice(0, -7)) };
    if (name.endsWith("_previous") && w.buffers.has(name.slice(0, -9))) return { text: name, buffer: name.slice(0, -9), previous: true };
    const list = /^(.*)_(count|k)$/.exec(name);
    if (list && w.lists.has(list[1])) {
      const of = list[1] + "_list_";
      if (!this.extra.has(name)) this.say(list[2] === "count" ? "fn " + name + "() -> u32 { return " + of + "[0]; }" : "fn " + name + "(i: u32) -> Thing { return Thing(select(0u, " + of + "[i + 1u], i < " + of + "[0])); }");
      return { item: this.extra.get(name) };
    }
    if (name.endsWith("_list_") && w.lists.has(name.slice(0, -6))) return { text: name, on: this.bind("list " + name, () => ({ name, resource: "buffer", list: name.slice(0, -6), type: "array<u32>", access: "read" })) };
    if (name === "linearLevel_") return { text: "linearSampler", bind: "linearSampler" };
    if (name === "ReverseDepth_") return { text: "f32" };
    if (name === "screenOutput_") return { text: "0u" };
    if (name === "litPixel_") {
      if (!this.extra.has(name)) this.say("var<private> litPixel_: vec2u;");
      return { item: this.extra.get(name) };
    }
    if (name === "rowSize_") {
      if (!this.extra.has(name)) this.say("var<private> row_size_: vec3f; fn rowSize_() -> vec3f { return row_size_; }");
      return { item: this.extra.get(name) };
    }
    const surface = w.surfaceOf(name, item.file, this.part);
    if (surface !== undefined) return { text: "" + (item.name === "meshFirst_" ? surface.run : surface.layer) };
    if (name === "surfaces_color" || name === "surfaces_normal") return { text: name, on: this.bind("texture " + name, () => ({ name, resource: "texture", texture: name, type: "texture_2d_array<f32>", sample: "f32", dimension: "2d-array", format: "rgba8unorm" })) };
    const kept = w.words(name);
    if (kept) { if (!this.extra.has(name)) this.say(kept); return { item: this.extra.get(name) }; }
    return null;
  }

  tap(name) {
    if (this.extra.has(name + "_tap_")) return;
    const t = this.world.textures.get(name), kind = sampledAs(t.format), array = t.dimension === "2d-array";
    if (t.tiled) {
      const of = textureType(t).startsWith("texture_depth") ? "f32" : { f32: "vec4f", u32: "vec4u", i32: "vec4i" }[kind], eye = name + "_camera[i]", spot = "let port_ = " + eye + ".viewport; let on_ = port_.xy + clamp(uv, vec2f(0.0), vec2f(0.999999)) * port_.zw; ";
      const load = "textureLoad(" + name + ", vec2i(on_ * vec2f(textureDimensions(" + name + "))), 0)";
      this.say("fn " + name + "_tap_(uv: vec2f, i: u32) -> " + of + " { " + spot + "return " + (kind === "depth" ? "meters(" + load + ", " + eye + ") * along_(uv, " + eye + ")" : kind !== "f32" || (/32float$/.test(t.format) && !this.want.filters32) ? load : "textureSampleLevel(" + name + ", linearSampler, on_, 0.0)") + "; }");
      return;
    }
    const head = "fn " + name + "_tap_(uv: " + (t.dimension === "3d" ? "vec3f" : "vec2f") + (array ? ", layer: u32" : "") + ") -> ";
    if (kind === "depth") this.say(head + "f32 { return meters(textureLoad(" + name + ", vec2i(clamp(uv, vec2f(0.0), vec2f(0.999999)) * vec2f(textureDimensions(" + name + "))), " + (array ? "layer, " : "") + "0), " + this.lens(name) + (array && this.world.cameras.has(name) ? "[layer]" : "") + ") * along_(uv, " + this.lens(name) + (array && this.world.cameras.has(name) ? "[layer]" : "") + "); }");
    else if (kind !== "f32" || (/32float$/.test(t.format) && !this.want.filters32)) this.say(head + (kind === "f32" ? "vec4f" : kind === "u32" ? "vec4u" : "vec4i") + " { let n = textureDimensions(" + name + "); return textureLoad(" + name + ", " + (t.dimension === "3d" ? "vec3i(clamp(uv, vec3f(0.0), vec3f(0.999999)) * vec3f(n))" : "vec2i(clamp(uv, vec2f(0.0), vec2f(0.999999)) * vec2f(n))") + (array ? ", layer" : "") + ", 0); }");
    else this.say(head + "vec4f { return textureSampleLevel(" + name + ", linearSampler, uv, " + (array ? "layer, " : "") + "0.0); }");
  }

  lens(name) { return this.world.cameras.has(name) ? name + "_camera" : "mainCamera"; }

  place(item) {
    let made = this.done.get(item); if (made) return made;
    this.done.set(item, (made = { item, words: null, needs: new Set(), binds: new Set(), buffers: [] }));
    const now = this.world.fold(item, this.flags), list = now.words.slice();
    for (const d of item.file.directives ?? []) this.enables.add(d);
    this.litFields(now, list);
    const wraps = [];
    for (const i of now.names) {
      const name = list[i]; if (name === "") continue;
      const fail = (why, more) => { throw Object.assign(new Error((item.file.path || "the drawing part's own words") + ":" + (item.line ?? 1) + ": " + item.kind + " " + item.name + ": " + why), more); };
      let to = this.look(name, item.file);
      if (to && to.kind === "var" && /^(storage|uniform)/.test(to.space)) {
        const of = !this.world.buffers.has(name) && name.endsWith("_next_") && this.world.buffers.has(name.slice(0, -6)) ? name.slice(0, -6) : name;
        if (!this.world.buffers.has(of)) { if (!/^uniform/.test(to.space)) fail("'" + name + "' is a buffer of no file (export const buffers)"); this.world.buffers.set(name, this.kernel); }
        made.buffers.push([name, to, item, false, of]); if (this.want.target !== name) continue;
        if (/^uniform/.test(to.space)) { made.buffers.at(-1)[3] = true; list[i] = name + "_previous"; } else list[i] = "rowsOut_";
        continue;
      }
      if (to?.kind === "fn" && this.world.textures.has(name) && list[i + 1] !== "(") to = undefined;
      if (to === undefined && BUILTIN.has(name)) {
        const n = /^vec([234])([iuf])$/.exec(name); if (!n || list[i + 1] !== "(") continue;
        const args = parted(list, i + 2, closes(list, i + 1)); if (args.length !== +n[1]) continue;
        for (const [a, b] of args) if (b - a > 1) wraps.push([a, b - 1, n[2] + "32("]);
        continue;
      }
      let text;
      if (to === undefined) {
        const s = this.special(name, item, list[i + 1]);
        if (s === null) fail("'" + name + "' is a name nothing says", { isUnsaid: true });
        if (s.item) to = s.item;
        else if (s.camera) {
          made.binds.add("cameras_"); const first = s.camera.first;
          if (list[i + 1] === "[") { const end = closes(list, i + 1); list[i] = "cameras_"; list[i + 1] = "[" + first + "u + u32("; list[end] = ")].c"; } else list[i] = "cameras_[" + first + "].c";
          continue;
        } else if (s.buffer) {
          const decl = this.look(s.buffer, item.file); if (!decl) fail("'" + s.buffer + "' has no type in any shader (var<storage, read> " + s.buffer + ": array<...>)");
          made.buffers.push([s.buffer, decl, item, true]); continue;
        } else { if (s.bind) made.binds.add(s.bind); if (s.on) made.binds.add(s.on.key); list[i] = s.text; continue; }
      }
      if (to.kind === "fn" && list[i + 1] === "(") {
        const end = closes(list, i + 1), many = list[i + 2] === ")" ? 0 : parted(list, i + 2, end).length;
        if (many !== to.params.length) {
          const other = this.world.sized(name, many);
          if (other) to = other;
          else if (this.extra.has("it_") && many === to.params.length - 1 && to.params.at(-1).type === "Thing") { list[end] = ", it_)"; made.needs.add(this.extra.get("it_")); this.usesIt = true; }
        }
      }
      if (to.kind === "fn" && list[i + 1] === "(") to = this.underneath(item, to);
      made.needs.add(to); text = this.nameOf(to);
      if (list[i + 1] === "(" && to.kind === "struct") {
        const args = parted(list, i + 2, closes(list, i + 1)).length;
        if (to === this.outItem && args > 0) { this.makes(to); const f = this.extra.get(to.name + "_made_"); made.needs.add(f); text = this.nameOf(f); }
        else if (args > 0 && args < to.fields.length && (to.name === "Lit" || to.name === "Painted_")) { const end = closes(list, i + 1); list[end] = to.fields.slice(args).map((x) => ", " + (ZERO[x.name] ?? this.spell(x.type, made, to) + "()")).join("") + ")"; }
      }
      if (list[i + 1] === "(" && !name.endsWith("_") && this.world.words(name) && this.extra.get(name) === to && (to.returns === "u32" || to.returns === "f32")) {
        const end = closes(list, i + 1), want = this.numberAt(list, i, end, item);
        if (want !== null && want !== to.returns) wraps.push([i, end, want + "("]);
      }
      list[i] = text;
    }
    for (const [a, b, by] of wraps) { list[a] = by + list[a]; list[b] += ")"; }
    if (item.kind === "fn" && item.returns) this.closed(item, list, made);
    made.words = list; return made;
  }

  closed(item, list, made) {
    let deep = 0, from = item.body + 1; const last = list.lastIndexOf("}"); let filled = last - 1; while (filled > item.body && list[filled] === "") filled--;
    for (let i = item.body + 1; i < last; i++) { const w = list[i]; if (w === "{") deep++; else if (w === "}") deep--; if (deep === 0 && (w === ";" || (w === "}" && list[i + 1] !== "else")) && i < filled) from = i + 1; }
    while (from < last && list[from] === "") from++; if (list[from] === "return") return;
    const type = this.spell(item.returns.replace(/^(@\w+(\([^)]*\))?\s*)+/, ""), made, item); list[last] = "return " + type + "();\n}";
  }

  numberAt(list, at, end, item) {
    const before = list[at - 1], after = list[end + 1];
    const whole = (w) => /^(0x[0-9a-fA-F]+|\d+)u$/.test(w ?? "");
    if (before === "(" && after === ")" && /^(u32|f32|i32|bool|f16)$/.test(list[at - 2])) return null;
    if (before === "(" && after === ")" && list[at - 2] === ">") return null;
    if (before === "[" && after === "]") return "u32";
    if (/^(>>|<<|&|\||\^)$/.test(after) || /^(&|\||\^)$/.test(before) || ((after === ">" || after === "<") && list[end + 2] === after)) return "u32";
    if (/^([-+*/%]|==|!=|<|>|<=|>=)$/.test(after) && whole(list[end + 2]) || /^([-+*/%]|==|!=|<|>|<=|>=)$/.test(before) && whole(list[at - 2])) return "u32";
    if ((before === "(" || before === ",") && (after === ")" || after === ",")) {
      let open = at - 1, nth = 0;
      for (let deep = 0; open >= 0; open--) { const w = list[open]; if (w === ")" || w === "]") deep++; else if (w === "[") deep--; else if (w === "(") { if (deep === 0) break; deep--; } else if (w === "," && deep === 0) nth++; }
      const name = list[open - 1]; if (!isName(name)) return "f32";
      if (/^(vec[234]u|unpack\w+)$/.test(name)) return "u32";
      const to = BUILTIN.has(name) ? null : this.look(name, item.file) ?? null, type = to?.kind === "fn" ? to.params[nth]?.type : to?.kind === "struct" ? to.fields[nth]?.type : null;
      return type === "u32" ? "u32" : "f32";
    }
    if (before === "return" && after === ";") return item.returns === "u32" ? "u32" : "f32";
    if (before === "=" && after === ";" && list[at - 3] === ":") return list[at - 2] === "u32" ? "u32" : "f32";
    return "f32";
  }

  spell(type, made, of) {
    return joined(words(type).words.map((x) => { if (!isName(x) || BUILTIN.has(x) || KEY.has(x)) return x; const to = this.look(x, of.file); if (!to) throw new Error("the type " + x + " is said nowhere"); made.needs.add(to); return this.nameOf(to); }));
  }

  litFields(item, list) {
    const lit = this.look("Lit", item.file); if (!lit || item.kind !== "fn") return;
    const has = new Set(lit.fields.map((f) => f.name)), of = new Set(item.params.filter((p) => p.type === "Lit").map((p) => p.name));
    for (let i = item.body; i < list.length; i++) if (list[i] === "var" && list[i + 2] === ":" && list[i + 3] === "Lit") of.add(list[i + 1]);
    if (of.size === 0) return;
    for (let i = item.body; i < list.length; i++) {
      if (!of.has(list[i]) || list[i - 1] === "." || list[i + 1] !== "." || has.has(list[i + 2]) || !(list[i + 2] in ZERO)) continue;
      if (list[i + 3] === "=" ) { const end = ends(list, i); for (let k = i; k < end; k++) list[k] = ""; i = end - 1; }
      else { list[i] = ZERO[list[i + 2]]; list[i + 1] = list[i + 2] = ""; }
    }
  }

  makes(out) {
    if (this.extra.has(out.name + "_made_")) return;
    this.say("fn " + out.name + "_made_(" + out.fields.map((f, i) => "a" + i + "_: " + f.type).join(", ") + ") -> " + out.name + " { var c_: " + out.name + "; " + out.fields.map((f, i) => "c_." + f.name + " = a" + i + "_;").join(" ") + " return c_; }");
    this.extra.get(out.name + "_made_").file = out.file;
  }

  nameOf(item) {
    let name = this.names.get(item); if (name) return name;
    name = item.name; let n = 1;
    while (this.taken.has(name)) { const was = this.taken.get(name); if (was !== item && item.kind === was.kind && was.isUnder === item.isUnder && joined(was.words) === joined(item.words) && was.file === item.file) break; name = item.name + "_" + ++n + "_"; }
    this.taken.set(name, item); this.names.set(item, name); return name;
  }

  leadsTo(item, top, seen = new Set()) {
    if (item === top) return true;
    if (item.kind !== "fn" || seen.has(item)) return false;
    seen.add(item);
    return item.names.some((i) => { const to = this.look(item.words[i], item.file); return to?.kind === "fn" && this.leadsTo(to, top, seen); });
  }

  underneath(item, to) {
    const top = this.look("lit", this.kernel);
    if (top === undefined || (item !== top && !item.isUnder)) return to;
    if (to === top) return this.world.beneath(top) ?? to;
    if (!this.leadsTo(to, top)) return to;
    let twin = this.twins.get(to);
    if (twin === undefined) this.twins.set(to, (twin = { ...to, isUnder: true }));
    return twin;
  }

  reach(roots, bit) {
    const work = [...roots], seen = new Set();
    while (work.length) {
      const item = work.pop(); if (seen.has(item)) continue; seen.add(item);
      const made = this.place(item); this.stages.set(item, (this.stages.get(item) ?? 0) | bit);
      for (const to of made.needs) work.push(to);
    }
    return seen;
  }

  members(set) { const out = new Set(); for (const item of set) if (item !== this.outItem) for (const m of this.world.fold(item, this.flags).members) out.add(m); return out; }

  text() {
    const w = this.want;
    if (w.kind === "draw") this.draw(); else if (w.kind === "screen") this.screen(); else this.compute();
    return this.finish();
  }

  need(name, file = this.part ?? this.kernel) { const item = this.look(name, file); if (!item) throw new Error((this.want.part ?? this.want.file ?? "") + ": no shader says fn " + name); return item; }

  setOut(fn) {
    const type = fn?.returns || "VertexOutput"; this.out = type;
    let item = this.world.findOf(type, fn?.file ?? this.part, this.part);
    if (!item) { this.say("struct " + type + " { at: vec3f }"); item = this.extra.get(type); }
    this.outItem = item;
  }

  widen(names) {
    const own = new Set(this.outItem.fields.map((f) => f.name)), add = [...names].filter((n) => n in ADDED && !own.has(n));
    this.added = new Set(add);
    if (add.length === 0) return;
    const was = this.outItem, item = { ...was, words: [...was.words.slice(0, -1).filter((x, i, a) => !(i === a.length - 1 && x === ",")), ",", ...add.flatMap((n) => [n, ":", ...words(ADDED[n]).words, ","]), "}"] };
    if (was.fields.length === 0) item.words = was.words.slice(0, -1).concat(item.words.slice(was.words.length));
    item.names = references(item); this.wider = [was, item];
  }

  typed(set, type) {
    const out = new Set(), is = (t) => t === type || (type === this.out && t === "VertexOutput");
    for (const item of set) {
      if (item.kind !== "fn") continue;
      const now = this.world.fold(item, this.flags), w = now.words, of = new Set(item.params.filter((p) => is(p.type)).map((p) => p.name));
      for (let i = now.body; i < w.length; i++) {
        if ((w[i] === "var" || w[i] === "let") && isName(w[i + 1])) {
          if (w[i + 2] === ":" && is(w[i + 3])) of.add(w[i + 1]);
          else if (w[i + 2] === "=" && ((of.has(w[i + 3]) && w[i + 4] === ";") || (is(w[i + 3]) && w[i + 4] === "("))) of.add(w[i + 1]);
        } else if (of.has(w[i]) && w[i - 1] !== "." && w[i + 1] === ".") out.add(w[i + 2] + (/^[-+*/]?=$/.test(w[i + 3]) || (w[i + 3] === "." && /^[-+*/]?=$/.test(w[i + 5])) ? "=" : "")).add(w[i + 2]);
      }
    }
    return out;
  }

  colour(type, value) {
    if (type === "Lit") return { need: "lit", text: "lit(" + value + ")" };
    if (type === "Painted_") return { need: "painted_", text: "painted_(" + value + ")" };
    const s = shape(type); if (s.of === "f16") return { text: "vec" + s.n + "f(" + value + ")" };
    return { text: value };
  }

  outputs(type, targets) {
    const item = this.look(type, this.part ?? this.kernel);
    if (item?.kind === "struct" && type !== "Lit" && type !== "Painted_") return item.fields.map((f) => ({ name: f.name, type: f.type }));
    return [{ name: "", type: type === "Lit" || type === "Painted_" ? "vec4f" : type }];
  }

  written(type, value, encode) {
    const w = this.want, targets = w.targets ?? [], outs = this.outputs(type, targets), c = this.colour(type, value), lines = [], fields = [];
    if (outs[0].name !== "") lines.push("let t_ = " + value + ";");
    for (let i = 0; i < targets.length; i++) {
      const o = outs[i]; if (!o) throw new Error((w.entry ?? w.shader) + " answers " + outs.length + " pictures and its pass has " + targets.length);
      const s = shape(o.type), kind = sampledAs(targets[i].format), as = { f32: "vec4f", u32: "vec4u", i32: "vec4i" }[kind], scalar = { f32: "f32", u32: "u32", i32: "i32" }[kind];
      let v = o.name === "" ? c.text : "t_." + o.name;
      if (s.of === "bool") v = "select(" + scalar + "(0), " + scalar + "(1), " + v + ")";
      lines.push("let v" + i + "_ = " + v + ";");
      const n = "v" + i + "_", parts = s.n === 1 ? [scalar + "(" + n + ")"] : [..."xyzw"].slice(0, s.n).map((x) => scalar + "(" + n + "." + x + ")");
      while (parts.length < 4) parts.push(parts.length === 3 ? scalar + "(1)" : scalar + "(0)");
      fields.push("@location(" + i + ") c" + i + ": " + as); lines.push("o_.c" + i + " = " + as + "(" + parts.join(", ") + ");");
      if (encode) lines.push("o_.c" + i + " = vec4f(glassColor_(o_.c" + i + ".rgb), o_.c" + i + ".a);");
    }
    return { lines, fields, needs: c.need && targets.length ? [c.need] : [] };
  }

  draw() {
    const w = this.want, part = this.part;
    const own = this.world.own(part, "vertex"), attributes = w.attributes ?? {}, more = w.instanceAttributes ?? {};
    this.setOut(own);
    let frag = null, keep = this.world.own(part, "keep") ?? null;
    if (w.entry) frag = w.entry === "fragment" || w.entry === "overlay" ? this.need(w.entry) : this.need(w.entry);
    this.root = frag;
    if (frag && w.entry === "fragment" && !this.world.own(part, "fragment") && w.model) { this.modelWords(); frag = this.extra.get("modelFace_"); }
    if (keep && keep.params[0]?.type !== this.out) keep = null;
    const type = frag?.returns ?? "", drops = type === "bool" && !(w.targets?.length), store = w.store ?? 0;
    const out = w.pick ? { lines: ["o_.c0 = vec4u(drawnRow_, bitcast<u32>(i_.place_.z), camera.slot_);"], fields: ["@location(0) c0: vec4u"], needs: [] } : store ? this.stored(type, store, frag.name + "(c_)") : type === "bool" || !frag ? { lines: [], fields: [], needs: [] } : this.written(type, frag.name + "(" + (frag.params.length ? "c_" : "") + ")", w.encode);
    const roots = [frag, keep, ...out.needs.map((n) => this.need(n))].filter(Boolean);
    this.say("var<private> it_: Thing;"); this.usesIt = false;
    const seen = this.reach(roots, 2), used = this.typed(seen, this.out), pixelIt = this.usesIt;
    const fields = this.outItem.fields, first = seen.size > 0;
    const inputs = (rows) => "struct VertexInput { " + rows.map(([n, t]) => n + ": " + t).join(", ") + " }";
    const basic = { normal: "vec3f", uv: "vec2f", slot: "f32", color: "vec4f", joints: "vec4u", weights: "vec4f", tangent: "vec4f" }, whole = [["at", "vec3f"], ["vertexIndex", "u32"], ["instanceIndex", "u32"]];
    for (const table of [attributes, more]) for (const n in table) whole.push([n, FORMATS[table[n]]?.[0] ?? "f32"]);
    for (const n in basic) if (!whole.some((x) => x[0] === n)) whole.push([n, basic[n]]);
    this.say(inputs(whole)); const input = this.extra.get("VertexInput");
    const starts = own ? [own] : [this.need("toWorld")], early = this.reach(starts, 1), wrote = this.typed(early, this.out), read = this.typed(early, "VertexInput");
    const said = new Set(fields.map((f) => f.name)), spot = own ? fields.find((f) => f.attributes.builtin === "position")?.name : undefined;
    this.added = new Set([...used, ...wrote].map((x) => x.replace("=", "")).filter((n) => n in ADDED && !said.has(n)));
    if (this.added.has("normal")) this.added.add("flat");
    if (this.added.has("local") || this.added.has("axes") || this.added.has("thing")) this.added.add("thing");
    const v = [["at", "vec3f"], ["vertexIndex", "u32"], ["instanceIndex", "u32"]], locations = [], take = [];
    const has = (n) => n in attributes || n in more;
    const auto = own ? [] : fields.filter((f) => has(f.name) || (f.name === "uv" && w.quads) || (f.name === "normal" && has("normal"))).map((f) => f.name);
    const wants = new Set([...read].map((x) => x.replace("=", ""))); for (const a of auto) wants.add(a);
    for (const n of ["normal", "uv", "slot", "local"]) if (this.added.has(n) && has(n) && !wrote.has(n + "=")) wants.add(n);
    let at = 1; const vertex = [{ location: 0, name: "at", from: "mesh", format: "float32x3" }]; locations.push("@location(0) at: vec3f");
    for (const [from, table] of [["mesh", attributes], ["copy", more]]) for (const n in table) {
      const f = FORMATS[table[n]]; if (!f) throw new Error(part.path + ": '" + table[n] + "' is no vertex format");
      if (!wants.has(n)) continue;
      v.push([n, f[0]]); locations.push("@location(" + at + ") a_" + n + ": " + f[0]); take.push("v_." + n + " = i_.a_" + n + ";"); vertex.push({ location: at++, name: n, from, format: table[n] });
    }
    const quads = w.quads === true;
    if (quads && !has("uv")) v.push(["uv", "vec2f"]);
    for (const n of wants) if (!v.some((x) => x[0] === n)) { const d = basic[n]; if (d) v.push([n, d]); }
    this.done.delete(input); this.say(inputs(v)); Object.assign(input, this.extra.get("VertexInput")); this.extra.set("VertexInput", input);
    locations.push("@location(" + at + ") row_: vec2u"); vertex.push({ location: at++, name: "row", from: "row", format: "uint32x2" });
    const copies = w.copies === true;
    if (copies) { for (const [n, f, t] of [["place_", "float32x3", "vec3f"], ["turn_", "float32x4", "vec4f"], ["size_", "float32x3", "vec3f"]]) { locations.push("@location(" + at + ") " + n + ": " + t); vertex.push({ location: at++, name: n, from: "copy", format: f }); } }
    if (at > 16) throw new Error(part.path + ": its vertices need " + at + " attributes and a device has 16");

    const smooth = [], flat = [], put = [], got = [];
    const lay = (n, t, fixed, access = "c_." + n) => {
      const s = shape(t), list = [];
      const from = s.columns ? Array.from({ length: s.n }, (_, i) => access + "[" + ((i / s.rows) | 0) + "][" + (i % s.rows) + "]") : s.n === 1 ? [access] : [..."xyzw"].slice(0, s.n).map((x) => access + "." + x);
      const loose = !fixed && (s.of === "f32" || s.of === "f16");
      for (const one of from) {
        const to = loose ? smooth : flat, k = to.length, spot = (loose ? "s" : "u") + (k >> 2) + "." + "xyzw"[k & 3];
        put.push([spot, loose ? (s.of === "f16" ? "f32(" + one + ")" : one) : s.of === "u32" ? one : s.of === "bool" ? "select(0u, 1u, " + one + ")" : s.of === "Thing" ? one + ".at" : s.of === "f16" ? "bitcast<u32>(f32(" + one + "))" : "bitcast<u32>(" + one + ")"]);
        list.push(loose ? (s.of === "f16" ? "f16(i_." + spot + ")" : "i_." + spot) : s.of === "u32" ? "i_." + spot : s.of === "bool" ? "i_." + spot + " != 0u" : s.of === "Thing" ? "Thing(i_." + spot + ")" : s.of === "f16" ? "f16(bitcast<f32>(i_." + spot + "))" : "bitcast<" + s.of + ">(i_." + spot + ")");
        to.push(spot);
      }
      if (!["f32", "f16", "u32", "i32", "bool", "Thing"].includes(s.of)) throw new Error(part.path + ": " + this.out + "." + n + ": a " + t + " does not go from corner to pixel");
      got.push(access + " = " + (s.n === 1 ? list[0] : s.columns ? "mat" + s.columns + "x" + s.rows + "<f32>(" + list.join(", ") + ")" : "vec" + s.n + "<" + s.of + ">(" + list.join(", ") + ")") + ";");
    };
    lay("rel", "vec3f", false, "rel_");
    const pass = first && (used.size > 0 || w.entry);
    if (pass) for (const f of fields) if (f.name !== "at" && used.has(f.name) && f.attributes.builtin === undefined) lay(f.name, f.type, /flat/.test(f.attributes.interpolate ?? ""));
    const seeThing = this.added.has("thing") && (used.has("thing") || this.added.has("axes"));
    if (seeThing) lay("thing", "Thing", true);
    const cuts = w.entry === "overlay" && this.world.words("has_scissor") !== null && this.world.words("scissor") !== null;
    if (cuts || w.pick) { this.say("var<private> drawnRow_: vec2u;"); lay("drawn", "vec2u", true, "drawnRow_"); }
    if (pixelIt) lay("it", "Thing", true, "it_");
    for (const n of ["normal", "uv", "local"]) if (this.added.has(n) && used.has(n)) lay(n, ADDED[n], false);
    for (const n of ["slot", "instanceIndex"]) if (this.added.has(n) && used.has(n)) lay(n, ADDED[n], true);
    if (this.added.has("flat") && wrote.has("flat=")) lay("flat", "bool", true);

    const lines = ["let k_ = Thing(i_.row_.x); unseen_ = (i_.row_.y & 1u) != 0u; let n_ = " + (w.each ? "ii_" : "i_.row_.y >> 1u") + ";", "var v_: VertexInput; v_.at = i_.at; v_.vertexIndex = vi_; v_.instanceIndex = n_;", ...take];
    if (quads) { lines.push("let q_ = quad(vi_); v_.at = vec3f(q_.x - 0.5, 0.5 - q_.y, 0.0);"); if (!has("uv")) lines.push("v_.uv = q_;"); }
    if (copies) lines.push("v_.at = i_.place_ + rotated_(i_.turn_, v_.at * i_.size_);" + (wants.has("normal") && FORMATS[attributes.normal ?? more.normal] ? " { let m_ = rotated_(i_.turn_, v_.normal.xyz / i_.size_); v_.normal = " + (FORMATS[attributes.normal ?? more.normal][0] === "vec4f" ? "vec4f(normalize(m_), v_.normal.w)" : "normalize(m_)") + "; }" : ""));
    if (own) lines.push("var c_ = vertex(" + own.params.map((p, i) => (p.type === "VertexInput" ? "v_" : p.type === "Thing" ? "k_" : "n_")).join(", ") + ");");
    else { lines.push("var c_: " + this.out + "; c_.at = toWorld(" + (w.model && !w.loose ? "v_.at * sized_(k_).y / max(sized_(k_), vec3f(1e-9))" : "v_.at") + ", k_);"); for (const a of auto) lines.push("c_." + a + " = " + (a === "normal" ? "worldNormal(v_.normal.xyz, k_)" : "v_." + a) + ";"); }
    const fills = (n, text) => { if (this.added.has(n) && used.has(n) && !wrote.has(n + "=")) lines.push("c_." + n + " = " + text + ";"); };
    if (seeThing && !wrote.has("thing=")) lines.push("c_.thing = k_;");
    if (has("normal")) fills("normal", "worldNormal(v_.normal.xyz, k_)");
    if (quads || has("uv")) fills("uv", "v_.uv.xy");
    if (has("slot")) fills("slot", "f32(v_.slot)");
    fills("instanceIndex", "n_"); fills("local", "select(c_.at, v_.at * sized_(k_)" + (w.model && !w.loose ? ".y" : "") + ", has(k_))");
    lines.push(...(said.has("at") ? ["if (any(c_.at != wld_)) { rel_ = c_.at - vec3f(camera.origin); }"] : []), "var o_: Passed_; " + (spot === undefined ? "o_.place_ = camera.near_ * vec4f(rel_, 1.0);" : (said.has("at") ? "" : "{ let w_ = camera.inverse * c_." + spot + "; rel_ = w_.xyz / w_.w - vec3f(camera.origin); } ") + "o_.place_ = vec4f(c_." + spot + ".xy * camera.crop_.xy + camera.crop_.zw * c_." + spot + ".w, c_." + spot + ".zw);"));
    if (w.backdrop) lines.push("o_.place_.z = o_.place_.w;");
    const blocks = (n, letter) => Array.from({ length: Math.ceil(n / 4) }, (_, i) => letter + i);
    for (const [spot, value] of put) lines.push("o_." + spot + " = " + value + ";");
    if (this.extra.has("rowSize_")) lines.splice(1, 0, "row_size_ = " + (w.model && !w.loose ? "vec3f(sized_(k_).y);" : "sized_(k_);"));
    if (this.usesIt) lines.unshift("it_ = Thing(i_.row_.x);");
    lines.push("return o_;"); if (cuts || w.pick) lines.unshift("drawnRow_ = vec2u(i_.row_.x, " + (w.each ? "ii_" : "i_.row_.y >> 1u") + ");");
    const passed = ["@builtin(position) place_: vec4f"]; let l = 0;
    for (const s of blocks(smooth.length, "s")) passed.push("@location(" + l++ + ") " + s + ": vec4f");
    for (const s of blocks(flat.length, "u")) passed.push("@location(" + l++ + ") @interpolate(flat, either) " + s + ": vec4u");
    if (l > 16) throw new Error(part.path + ": its corners hand its pixels " + l + " rows and a device has 16");
    this.say("struct Passed_ { " + passed.join(", ") + " }");
    this.say("struct Corner_ { " + locations.join(", ") + " }");
    if (w.packs) lines.unshift("let vi_ = at_ % " + w.packs.vertices + "u; let ii_ = at_ / " + w.packs.vertices + "u;", ...(w.packs.count ? ["if (ii_ >= u32(" + w.packs.count + "(Thing(i_.row_.x)))) { var gone_: Passed_; gone_.place_ = vec4f(2.0, 2.0, 2.0, 1.0); return gone_; }"] : []));
    this.say("fn vertex_(i_: Corner_, @builtin(vertex_index) " + (w.packs ? "at_" : "vi_") + ": u32" + (w.packs ? "" : ", @builtin(instance_index) ii_: u32") + ") -> Passed_ { " + lines.join("\n") + " }");
    this.entries = [["vertex_", "@vertex"]]; this.reach([this.extra.get("vertex_")], 1);
    if (frag || keep || w.clip || w.pick) {
      const f = ["rel_ = vec3f(0.0); var c_: " + this.out + ";", ...got, "wld_ = vec3f(camera.origin) + rel_;" + (said.has("at") || this.added.has("at") ? " c_.at = wld_;" : "") + (spot === undefined ? "" : " c_." + spot + " = i_.place_;")];
      if (this.added.has("pixel")) f.push("c_.pixel = i_.place_.xy;");
      if (this.added.has("frontFacing")) f.push("c_.frontFacing = front_;");
      if (this.added.has("axes")) f.push("if (has(c_.thing)) { c_.axes = mat3x3f(rotate(vec3f(1.0, 0.0, 0.0), c_.thing), rotate(vec3f(0.0, 1.0, 0.0), c_.thing), rotate(vec3f(0.0, 0.0, 1.0), c_.thing)); } else { c_.axes = mat3x3f(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0); }");
      if (this.added.has("normal") && used.has("normal")) {
        f.push("{ let g_ = cross(dpdy(rel_), dpdx(rel_)); let e_ = select(camera.at - c_.at, -camera.forward, camera.fov == 0.0); if (dot(c_.normal, c_.normal) == 0.0) { c_.normal = faced_way_(select(g_, -g_, dot(g_, e_) < 0.0)); " + (wrote.has("flat=") ? "" : "c_.flat = true; ") + "} }");
      }
      if (w.clip) f.push("if (dot(camera.clip.xyz, wld_) + camera.clip.w < 0.0) { discard; }");
      if (cuts) f.push("{ let k_ = Thing(drawnRow_.x); if (has_scissor(k_)) { let cut_ = scissor(k_); let at_ = i_.place_.xy / camera.whole_ * camera.display; if (any(at_ < cut_.xy) || any(at_ >= cut_.xy + cut_.zw)) { discard; } } }");
      if (this.extra.has("litPixel_")) f.unshift("litPixel_ = vec2u(i_.place_.xy);");
      if (keep) f.push("if (!keep(c_)) { discard; }");
      if (drops) f.push("if (!" + frag.name + "(c_)) { discard; }");
      if (out.fields.length) f.push("var o_: Drawn_;", ...out.lines, "return o_;");
      if (out.fields.length) this.say("struct Drawn_ { " + out.fields.join(", ") + " }");
      this.say("fn fragment_(i_: Passed_, @builtin(front_facing) front_: bool)" + (out.fields.length ? " -> Drawn_" : "") + " { " + f.join("\n") + " }");
      this.entries.push(["fragment_", "@fragment"]); this.reach([this.extra.get("fragment_")], 2);
    }
    this.vertexInput = vertex;
  }

  stored(type, n, value) {
    const lit = this.need("Lit"), more = [];
    for (const f of lit.fields) if (!(f.name in KNOWN)) { const s = shape(f.type); for (let i = 0; i < s.n; i++) { const a = "s_." + f.name + (s.n > 1 ? "." + "xyzw"[i] : ""); more.push(s.of === "u32" ? a : s.of === "bool" ? "select(0u, 1u, " + a + ")" : "bitcast<u32>(" + a + ")"); } }
    if (4 + more.length > n) throw new Error("Lit holds " + (4 + more.length) + " words and this pass stores " + n);
    const has = new Set(lit.fields.map((f) => f.name)), of = (x) => (has.has(x) ? "s_." + x : ZERO[x]);
    const lines = [];
    if (type === "Painted_") { this.say("fn paintedLit_(s: Painted_) -> Lit { var e = s.emissive; if (s.air) { e *= max(fogged(vec3f(1.0), s.at) - fogged(vec3f(0.0), s.at), vec3f(0.0)); } return glossed_(s.color, s.at, s.normal, s.roughness, s.metalness, e); }"); lines.push("let s_ = paintedLit_(" + value + ");"); }
    else lines.push("let s_ = " + value + ";");
    const all = ["pack2x16snorm(halves_(s_.normal))", "light_word_(s_.color)", "light_word_(" + of("emissive") + ")", "(0x80000000u | (u32(saturate(" + of("roughness") + ") * 32767.0 + 0.5) << 16u) | u32(saturate(" + of("metalness") + ") * 65535.0 + 0.5))", ...more];
    while (all.length < n) all.push("0u");
    lines.push("o_.c0 = vec4u(" + all.slice(0, 4).join(", ") + ");"); const fields = ["@location(0) c0: vec4u"];
    if (n > 4) { const rest = all.slice(4), t = rest.length === 1 ? "u32" : "vec" + rest.length + "u"; fields.push("@location(1) c1: " + t); lines.push("o_.c1 = " + t + "(" + rest.join(", ") + ");"); }
    return { lines, fields, needs: [...(type === "Painted_" ? ["paintedLit_"] : [])] };
  }

  storedWords() {
    const s = this.want.stored; if (!s) return;
    const lit = this.need("Lit", this.world.fileOf(this.want.file) ?? this.kernel);
    let k = 0; const set = ["l.color = word_light_(s.a.y);", "l.at = s.at;", "l.normal = s.normal;"], has = new Set(lit.fields.map((f) => f.name));
    if (has.has("roughness")) set.push("l.roughness = s.rough;");
    if (has.has("metalness")) set.push("l.metalness = f32(s.a.w & 0xffffu) / 65535.0;");
    if (has.has("emissive")) set.push("l.emissive = word_light_(s.a.z);");
    for (const f of lit.fields) if (!(f.name in KNOWN)) { const q = shape(f.type), g = []; for (let i = 0; i < q.n; i++, k++) { const from = "s.b." + "xyzw"[k]; g.push(q.of === "u32" ? from : q.of === "bool" ? from + " != 0u" : "bitcast<" + q.of + ">(" + from + ")"); } set.push("l." + f.name + " = " + (q.n > 1 ? "vec" + q.n + "<" + q.of + ">(" + g.join(", ") + ")" : g[0]) + ";"); }
    this.say("struct Stored_ { is: bool, at: vec3f, normal: vec3f, rough: f32, z: f32, a: vec4u, b: vec4u }");
    this.say("fn storedAt_(px: vec2u) -> Stored_ { var s: Stored_; let n = textureDimensions(" + s.depth + "); if (any(px >= n)) { return s; } let d = textureLoad(" + s.depth + ", px, 0); if (d >= 1.0) { return s; } s.a = textureLoad(" + s.first + ", px, 0); " + (s.second ? "s.b = textureLoad(" + s.second + ", px, 0); " : "") + "s.is = s.a.w >= 0x80000000u; if (!s.is) { return s; } s.z = 1.0 - d; s.at = stood_((((vec2f(px) + 0.5) / vec2f(n)) - camera.viewport.xy) / camera.viewport.zw, d); s.normal = whole_(unpack2x16snorm(s.a.x)); s.rough = f32((s.a.w >> 16u) & 0x7fffu) / 32767.0; return s; }");
    this.say("fn storedNear_(px: vec2u) -> Stored_ { return storedAt_(px); }");
    this.say("fn litOf_(s: Stored_) -> Lit { var l: Lit; " + set.join(" ") + " return l; }");
    this.say("fn litAt_(px: vec2u) -> vec4f { let s = storedAt_(px); if (!s.is) { discard; } rel_ = s.at - vec3f(camera.origin); wld_ = s.at; return lit(litOf_(s)); }");
  }

  screen() {
    const w = this.want, file = this.world.fileOf(w.file) ?? this.kernel;
    this.part = null; this.storedWords();
    const fn = this.look(w.entry, file); if (!fn || fn.kind !== "fn") throw new Error(w.file + ": no shader says fn " + w.entry);
    this.root = fn;
    const args = fn.params.map((p) => (p.builtin ? (p.builtin === "position" ? "place_" : null) : p.type === "Pixel" ? "p_" : p.name === "turn" || p.type === "u32" ? "pass_.turn" : p.type === "f32" ? "pass_.dt" : p.type === "vec4f" ? "place_" : null));
    const bad = args.indexOf(null); if (bad >= 0) throw new Error(w.file + ":" + fn.line + ": fn " + fn.name + ": a pixel's pass hands no '" + fn.params[bad].name + "'");
    if (w.solid) this.say("struct Pixel { uv: vec3f, px: vec3u, layer: u32 }");
    const out = this.written(fn.returns, fn.name + "(" + args.join(", ") + ")", w.encode);
    this.say("struct Drawn_ { " + (out.fields.length ? out.fields.join(", ") : "@builtin(frag_depth) depth_: f32") + " }");
    if (!out.fields.length) out.lines.push("o_.depth_ = f32(" + fn.name + "(" + args.join(", ") + "));");
    if (w.tiles) {
      const decl = this.need(w.tiles, file); void decl;
      this.say("fn vertex_(@builtin(vertex_index) vi_: u32, @builtin(instance_index) ii_: u32) -> @builtin(position) vec4f { let q_ = quad(vi_); let n_ = vec2u(pass_.tiles & 0xffffu, pass_.tiles >> 16u); if (" + w.tiles + "[ii_] == 0u) { return vec4f(2.0, 2.0, 0.0, 1.0); } let p_ = (vec2f(vec2u(ii_ % n_.x, ii_ / n_.x)) + q_) / vec2f(n_); return vec4f(p_.x * 2.0 - 1.0, 1.0 - 2.0 * p_.y, 0.0, 1.0); }");
    } else this.say("fn vertex_(@builtin(vertex_index) vi_: u32) -> @builtin(position) vec4f { return fullscreen(vi_); }");
    this.say("fn fragment_(@builtin(position) place_: vec4f) -> Drawn_ { let flat_ = ((place_.xy / camera.whole_) - camera.viewport.xy) / camera.viewport.zw; let p_ = " + (w.solid ? "Pixel(vec3f(flat_, (f32(pass_.layer) + 0.5) / f32(max(pass_.tiles, 1u))), vec3u(vec2u(place_.xy), pass_.layer), pass_.layer)" : "Pixel(flat_, vec2u(place_.xy), pass_.layer)") + (this.extra.has("litPixel_") ? "; litPixel_ = vec2u(place_.xy)" : "") + "; var o_: Drawn_; " + out.lines.join("\n") + " return o_; }");
    if (w.tiles) for (const n of ["vertex_"]) this.extra.get(n).file = { ...file, lib: false, items: file.items };
    this.entries = [["vertex_", "@vertex"], ["fragment_", "@fragment"]]; this.reach([this.extra.get("vertex_")], 1); this.reach([this.extra.get("fragment_")], 2);
  }

  compute() {
    const w = this.want, file = this.world.fileOf(w.file) ?? this.kernel; this.part = null;
    const fn = this.look(w.entry, file); if (!fn || fn.kind !== "fn") throw new Error(w.file + ": no shader says fn " + w.entry);
    this.root = fn; const held = [], args = [], value = fn.returns !== ""; let counts = 0, numbers = 0, uses = false;
    fn.params.forEach((p, i) => {
      if (p.builtin === "local_invocation_index") { args.push("l_"); }
      else if (p.builtin === "workgroup_id") { uses = true; args.push("wg_"); }
      else if (p.builtin) { if (p.builtin === "workgroup_id" || p.builtin === "num_workgroups") uses = true; held.push("@builtin(" + p.builtin + ") b" + i + "_: " + p.type); args.push("b" + i + "_"); }
      else if (value && counts === 0 && numbers === 0 && clean(p.type) === clean(fn.returns) && fn.params.length > 1 | (value && p.type !== "u32")) { counts++; args.push("rowsOut_[i_]"); }
      else if (p.name === "turn" || (p.type === "u32" && numbers === 1)) args.push("pass_.turn");
      else if (p.type === "u32") { numbers++; args.push("i_"); }
      else if (p.type === "f32") args.push("pass_.dt");
      else throw new Error(w.file + ":" + fn.line + ": fn " + fn.name + ": a pass that counts hands no '" + p.name + ": " + p.type + "'");
    });
    const own = fn.attributes?.workgroup_size, size = own ? own.map((n) => this.number(n)) : [w.round ?? 64], whole = size.reduce((a, b) => a * b, 1);
    if (value) {
      this.say("var<storage, read_write> rowsOut_: array<" + fn.returns + ">;"); this.extra.get("rowsOut_").file = fn.file;
      this.world.buffers.has("rowsOut_") || this.world.buffers.set("rowsOut_", file);
    }
    const call = fn.name + "(" + args.join(", ") + ")", loose = own || (fn.params.length > 0 && fn.params.every((p) => p.builtin));
    this.say("fn compute_(@builtin(workgroup_id) wg_: vec3u, @builtin(local_invocation_index) l_: u32" + held.map((h) => ", " + h).join("") + ") { " + (loose && !value ? call + ";" : "let i_ = (wg_.x + wg_.y * 65535u) * " + whole + "u + l_; if (i_ >= pass_.count) { return; } " + (value ? "rowsOut_[i_] = " + call + ";" : call + ";")) + " }");
    this.entries = [["compute_", "@compute @workgroup_size(" + size.join(", ") + ")"]]; this.reach([this.extra.get("compute_")], 4); this.round = whole; void uses;
  }

  finish() {
    const buffers = new Map(), rows = [], out = [];
    for (const [item, bits] of this.stages) {
      const made = this.done.get(item);
      for (const key of made.binds) this.fixed(key, bits);
      for (const [name, decl, , previous, of = name] of made.buffers) {
        const key = (previous ? "previous " : "buffer ") + name; let b = buffers.get(key);
        const type = this.spell(decl.type, made, decl);
        if (!b) buffers.set(key, (b = { name: previous ? name + "_previous" : this.want.target === name ? "rowsOut_" : name, of, previous, decl, type, rw: false, stages: 0, from: decl }));
        if (b.type !== type) { if (decl.file.path === (this.want.file ?? this.want.part)) { b.type = type; b.decl = decl; } }
        b.stages |= bits; if (!previous && /read_write/.test(decl.space)) b.rw = true;
        for (const to of made.needs) if (!this.stages.has(to)) this.reach([to], bits);
      }
    }
    const writes = this.want.kind === "compute" ? null : this.writers([...buffers.values()].map((b) => b.of));
    const softened = new Set(), compute = writes === null ? this.writers([...buffers.values()].map((b) => b.of)) : null;
    for (const b of buffers.values()) {
      const uniform = /^uniform/.test(b.decl.space); let access = uniform ? "uniform" : "read";
      if (!uniform && !b.previous) { if (writes === null) { if (b.rw || /atomic</.test(b.type)) access = "read_write"; else if (compute.has(b.of)) access = "read_write"; } else if (writes.has(b.of)) { access = "read_write"; b.stages &= 2; } else if (/atomic</.test(b.type)) { b.type = b.type.replace(/atomic<\s*(\w+)\s*>/g, "$1"); softened.add(b.of); } }
      rows.push({ key: "buffer " + b.name, stages: b.stages, name: b.name, resource: "buffer", buffer: b.of === "rowsOut_" ? this.want.target : b.of, previous: b.previous, access, type: b.type });
    }
    const groups = { 0: [], 1: [] }, fixed = [];
    for (const [key, b] of this.bindings) { if (b.group === 0) fixed.push(b); else rows.push(b); void key; }
    rows.sort((a, b) => (a.key < b.key ? -1 : 1));
    rows.forEach((b, i) => { b.group = 1; b.binding = i; });
    for (const bit of [1, 2, 4]) {
      const held = rows.filter((b) => b.access === "uniform" && b.stages & bit);
      for (const b of held.slice((this.want.uniforms ?? UNIFORMS) - COMMON_UNIFORMS)) { b.access = "read"; b.isLowered = true; }
    }
    for (const b of [...fixed, ...rows]) {
      const space = b.resource === "buffer" ? (b.access === "uniform" ? "<uniform>" : "<storage, " + b.access + ">") : "";
      out.push("@group(" + b.group + ") @binding(" + b.binding + ") var" + space + " " + b.name + ": " + joined(renamed(words(b.type).words)) + ";"); groups[b.group].push(b);
    }
    for (const item of this.stages.keys()) {
      if (item.kind === "var" && /^(storage|uniform)/.test(item.space)) continue;
      const made = this.done.get(item); let list = made.words.slice();
      const at = list.findIndex((x, i) => i > 0 && x === item.name && item.kind !== "const_assert"); if (at > 0) list[at] = this.nameOf(item);
      if (softened.size) list = soften(list, softened);
      if (item === this.outItem && this.added.size) { if (list[list.length - 2] !== "," && list[list.length - 2] !== "{") list.splice(list.length - 1, 0, ","); list.splice(list.length - 1, 0, [...this.added].map((n) => n + ": " + ADDED[n]).join(", ")); }
      const entry = this.entries.find((e) => e[0] === item.name && item.file === this.kernel || (e[0] === item.name && this.extra.get(e[0]) === item));
      if (this.extra.get(item.name) !== item) list = bared(list, item.kind);
      out.push((entry ? entry[1] + " " : "") + joined(renamed(list)));
    }
    const enables = [...this.enables].filter((d) => !/^diagnostic/.test(d));
    return { pieces: [enables.join("\n") + "\ndiagnostic(off, derivative_uniformity);", ...out], groups, vertex: this.vertexInput ?? [], entries: this.entries.map((e) => e[0]), round: this.round ?? 0, outputs: null };
  }

  writers(names) {
    const out = new Set(), of = new Set(names);
    for (const item of this.stages.keys()) {
      if (item.kind !== "fn") continue; const w = this.world.fold(item, this.flags).words;
      for (let i = item.body ?? 0; i < w.length; i++) {
        if (!of.has(w[i]) || w[i - 1] === ".") continue;
        if (w[i - 1] === "&" && w[i - 2] === "(" && WRITES.test(w[i - 3])) { out.add(w[i]); continue; }
        let k = i + 1; while (w[k] === "[" || w[k] === ".") k = w[k] === "[" ? closes(w, k) + 1 : k + 2;
        if (/^([-+*/%&|^]|<<|>>)?=$|^(\+\+|--)$/.test(w[k])) out.add(w[i]);
      }
    }
    return out;
  }

  fixed(key, bits) {
    const F = { camera: [0, "buffer", "uniform", "Camera_"], cameras_: [1, "buffer", "uniform", "array<CameraRow_, " + CAMERAS + ">"], fields_: [2, "buffer", "read", "array<u32>"], pass_: [3, "buffer", "uniform", "Pass_"], linearSampler: [4, "sampler", "", "sampler"], nearestSampler: [5, "sampler", "", "sampler"], repeatSampler: [6, "sampler", "", "sampler"], shadowSampler: [7, "sampler", "", "sampler_comparison"], surfaceFours_: [8, "buffer", "uniform", "array<vec4i, 256>"] };
    const f = F[key];
    if (f) { const b = this.bind(key, () => ({ name: key, group: 0, binding: f[0], resource: f[1], access: f[2], type: f[3] })); b.stages |= bits; if (/Camera(Row)?_|Pass_/.test(f[3])) { const item = this.kernel.items.get(/Camera(?:Row)?_|Pass_/.exec(f[3])[0]); if (!this.stages.has(item)) this.reach([item], bits); } return; }
    this.bindings.get(key).stages |= bits;
  }

  modelWords() {
    if (this.extra.has("modelFace_")) return;
    for (const [i, n] of ["modelColor_", "modelRelief_", "modelRough_", "modelGlow_"].entries()) { this.world.textures.has(n) || this.world.textures.set(n, { format: "rgba8unorm", dimension: "2d", model: i, file: this.kernel }); }
    this.say("struct ModelLook_ { color: vec4f, glow: vec3f, cut: f32, rough: f32, metal: f32, relief: f32, spare: f32 }");
    this.world.buffers.set("modelLook_", this.kernel); this.say("var<uniform> modelLook_: ModelLook_;");
    this.say("fn modelFace_(c: " + this.out + ") -> Painted_ { let t = textureSample(modelColor_, repeatSampler, c.uv) * modelLook_.color; if (t.a < modelLook_.cut) { discard; } let side = select(-1.0, 1.0, c.frontFacing); var n = normalize(c.normal) * side; let r = textureSample(modelRelief_, repeatSampler, c.uv).xyz * 2.0 - 1.0; let px = dpdx(rel_); let py = dpdy(rel_); let ux = dpdx(c.uv); let uy = dpdy(c.uv); let a = cross(py, n); let b = cross(n, px); let tx = a * ux.x + b * uy.x; let ty = a * ux.y + b * uy.y; let long = max(dot(tx, tx), dot(ty, ty)); if (long > 0.0) { let s = 1.0 / sqrt(long); n = normalize(tx * s * r.x * modelLook_.relief - ty * s * r.y * modelLook_.relief + n * max(r.z, 0.001)); } let q = textureSample(modelRough_, repeatSampler, c.uv); return Painted_(t.rgb * tint(c.thing), c.at, n, q.g * modelLook_.rough, q.b * modelLook_.metal, textureSample(modelGlow_, repeatSampler, c.uv).rgb * modelLook_.glow, t.a, false); }");
  }
}

const UNIFORMS = 12, COMMON_UNIFORMS = 4;
const shapeOf = (item) => (item.kind === "fn" ? item.params.map((p) => p.type).join() : item.kind === "var" ? "var " + item.type : item.kind);
const HELD = new Set(("NULL Self abstract active alignas alignof as asm asm_fragment async attribute auto await become cast catch class co_await co_return co_yield coherent column_major common compile compile_fragment concept const_cast consteval constexpr constinit crate debugger decltype delete demote demote_to_helper do dynamic_cast enum explicit export extends extern external fallthrough filter final finally friend from fxgroup get goto groupshared highp impl implements import inline instanceof interface layout lowp macro macro_rules match mediump meta mod module move mut mutable namespace new nil noexcept noinline nointerpolation non_coherent noncoherent noperspective null nullptr of operator package packoffset partial pass patch pixelfragment precise precision premerge priv protected pub public readonly ref regardless register reinterpret_cast require resource restrict self set shared sizeof smooth snorm static static_assert static_cast std subroutine super target template this thread_local throw trait try type typedef typeid typename typeof union unless unorm unsafe unsized use using varying virtual volatile wgsl where with writeonly yield").split(" "));
const renamed = (list) => (list.some((x) => HELD.has(x)) ? list.map((x) => (HELD.has(x) ? x + "_kept" : x)) : list);

function bared(list, kind) {
  if (kind !== "fn" && kind !== "struct") return list;
  const out = [], end = kind === "fn" ? list.indexOf("{") : list.length;
  for (let i = 0; i < list.length; i++) {
    if (i < end && list[i] === "@" && /^(builtin|location|interpolate|invariant)$/.test(list[i + 1])) { i = list[i + 2] === "(" ? closes(list, i + 2) : i + 1; continue; }
    if (i < end && /^@(builtin|location|interpolate|invariant)$/.test(list[i])) { i = list[i + 1] === "(" ? closes(list, i + 1) : i; continue; }
    out.push(list[i]);
  }
  return out;
}

function soften(list, names) {
  const out = list.slice();
  for (let i = 0; i < out.length; i++) if (out[i] === "atomicLoad" && out[i + 1] === "(" && out[i + 2] === "&" && names.has(out[i + 3])) { out[i] = ""; out[i + 2] = ""; }
  return out;
}

const MOST_ANSWERS = 4;
const wantKey = (want) => JSON.stringify(want, (name, value) => (name === "pass" ? undefined : value));
const given = ({ made }, later) => (later && !rewritten(made) ? () => rewritten(made) : { clean: made.clean, wgsl: (made.wgsl ??= asOneSite((made.once ??= onceEach(made.pieces.join("\n"))))), plain: made.once === made.wgsl ? undefined : made.once, groups: { 0: made.groups[0].map((row) => ({ ...row })), 1: made.groups[1].map((row) => ({ ...row })) }, vertex: made.vertex, entries: made.entries, round: made.round, outputs: null });

export function link(world, want, later) {
  const key = wantKey(want), had = world.linked.get(key) ?? [];
  for (const one of had) {
    if (typeof one.questions[0] === "string") one.questions = one.questions.map((q) => world.questionOf(q));
    if (world.isAnswered(one.questions, one.answers)) { one.isUsed = true; return given(one, later); }
  }
  const paced = later?.paced === true && isThreaded(); if (paced && !mayLink()) return mayLink;
  const from = performance.now(), program = new Program(world, want), made = program.text(), one = { want: key, ...program.world.said(), made, isUsed: true };
  if (paced) spent(performance.now() - from);
  world.linked.set(key, [one, ...had].slice(0, MOST_ANSWERS)); world.fresh.push(one); return given(one, later);
}
