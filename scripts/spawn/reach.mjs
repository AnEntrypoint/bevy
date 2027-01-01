import { existsSync, readFileSync } from "node:fs";
import { isFunction, walk } from "./ast.mjs";
import { THINGS, staticName } from "./rules.mjs";
import { shaderWords } from "./words.mjs";
import { propertyOf } from "./world.mjs";

export const TYPE_FILES = { stick: "input/input.js", button: "input/input.js", aim: "input/input.js", position: "position/position.js", range: "range/range.js", eyekeys: "god/eye.js" };
export const PROPERTY_EXPORTS = ["schema", "starts", "local", "requires", "server", "private", "moment", "kept", "open", "job"];
export const DRAW_EXPORTS = ["mesh", "model", "shader", "vertexCount", "passes", "pipeline", "instances", "listed", "buffers", "textures", "surfaces", "attributes"];
const ASKING = new Set([...THINGS, "typed", "watch"]);
const FRAME = "frame/frame.js", INPUT = "input/input.js", PAINT = "frame/painted.js";
const PRELUDE = new URL("../../web/spawn/draw/prelude.mjs", import.meta.url);
const coreWords = () => (existsSync(PRELUDE) ? [...readFileSync(PRELUDE, "utf8").matchAll(/\b(?:fn|struct|alias|const)\s+([A-Za-z_]\w*)/g)].map((m) => m[1]) : []);
const isScript = (path) => /\.m?js$/.test(path);
const PER = new Set(["per", "private"]);

export class Reach {
  constructor(world, evaluator, { tools, given, unlisted = [] }) {
    this.world = world; this.evaluator = evaluator; this.tools = tools; this.yamlGiven = given; this.unlisted = unlisted;
    this.facts = new Map(); this.problems = []; this.brought = new Map(); this.shaderWords = new Map();
  }

  read(path) {
    let f = this.facts.get(path);
    if (f) return f;
    const { world } = this, m = world.module(path);
    f = { statics: [], lazies: [], threads: [], worklets: [], given: new Map(), asked: new Map(), hints: [] };
    this.facts.set(path, f);
    if (world.origin(path) === "ours") { for (const s of m.ast.body) if (s.source && !s.source.value.startsWith("spawn/")) this.link(f.statics, s.source, path); return f; }
    const give = (name, node) => { if (typeof name === "string" && !f.given.has(name) && this.propertyPath(name)) f.given.set(name, node.loc.start.line); };
    const ask = (name, node) => { if (!f.asked.has(name)) f.asked.set(name, node.loc.start.line); };
    const asks = (n) => { if (n.type === "Literal" && typeof n.value === "string") ask(n.value.split(".")[0], n); };
    const inSpawn = (n) => { for (let u = n.up, was = n; u; was = u, u = u.up) { if (isFunction(u)) return false; if (u.type === "CallExpression") return u.arguments.includes(was) && u.callee.type === "Identifier" && u.callee.name === "spawn" && !u.callee.binding; } return false; };
    const thingLike = (n) => n.properties.some((p) => p.type === "Property" && !p.computed && ["at", "children", "style"].includes(p.key.name ?? p.key.value)) || n.properties.some((p) => p.type === "Property" && String(p.key.value ?? "").includes("/"));
    walk(m.ast, (n) => {
      if ((n.type === "ImportDeclaration" || n.type === "ExportNamedDeclaration" || n.type === "ExportAllDeclaration") && n.source) { this.link(f.statics, n.source, path); return n.type === "ImportDeclaration" ? false : undefined; }
      if (n.type === "ImportExpression") { if (n.source.type === "Literal") this.link(f.lazies, n.source, path); return false; }
      if (n.type === "NewExpression" && n.callee.type === "Identifier" && n.callee.name === "Worker" && !n.callee.binding) this.thread(f.threads, n, path);
      if (n.type === "CallExpression") {
        const name = n.callee.type === "Identifier" ? (n.callee.binding ? null : n.callee.name) : staticName(n.callee);
        if (name === "addModule") this.thread(f.worklets, n, path);
        if (name === "nears" || name === "bytes") return undefined;
        if (n.callee.type === "Identifier" && ASKING.has(name)) for (const a of n.arguments) { asks(a); if (a.type === "ObjectExpression") walk(a, (x) => { asks(x); }); }
        if (name === "instance" && n.arguments[0]?.type === "Literal") give(String(n.arguments[0].value).replace(/^\.\//, "").replace(/\.m?js$/, ""), n);
      }
      if (n.type === "ObjectExpression") { const all = inSpawn(n) || thingLike(n); for (const p of n.properties) if (p.type === "Property" && !p.computed) { const key = String(p.key.name ?? p.key.value); if (key.includes("/") || all) give(key, p); } }
      if (n.type === "AssignmentExpression" && n.left.type === "MemberExpression" && n.operator === "=") { const key = staticName(n.left); if (key) give(key, n); }
      if (n.type === "Literal" && typeof n.value === "string" && n.value.includes("/") && !this.isAsked(n)) give(n.value.replace(/\.m?js$/, ""), n);
      if (n.type === "MemberExpression" && n.computed && n.property.type === "Literal" && String(n.property.value).includes("/") && this.propertyPath(String(n.property.value))) ask(String(n.property.value), n);
      return undefined;
    });
    return f;
  }
  isAsked(n) {
    const u = n.up;
    if (!u) return false;
    if (u.type === "MemberExpression") return u.property === n;
    if (u.type === "BinaryExpression") return ["in", "===", "!==", "==", "!="].includes(u.operator);
    if (u.type === "SwitchCase") return true;
    if (u.type === "ImportExpression" || u.source === n) return true;
    if (u.type === "NewExpression") return true;
    if (u.type === "CallExpression") { const name = u.callee.type === "Identifier" ? u.callee.name : staticName(u.callee); return ASKING.has(name) || ["nears", "bytes", "addModule", "has", "startsWith", "endsWith", "includes", "indexOf"].includes(name); }
    if (u.type === "Property" && u.parentAsked) return true;
    for (let k = u; k && (k.type === "Property" || k.type === "ObjectExpression" || k.type === "ArrayExpression"); k = k.up) if (k.up?.type === "CallExpression" && k.up.callee.type === "Identifier" && ASKING.has(k.up.callee.name)) return true;
    return false;
  }
  link(list, source, from) { const to = this.world.resolve(source.value, from); if (to && isScript(to)) list.push(to); else if (!to) this.problem(from, source.loc.start.line, `import "${source.value}": no such file in the game or the library`); }
  thread(list, n, path) {
    const a = n.arguments[0], to = a?.type === "Literal" ? this.world.resolve(String(a.value), path) : null;
    if (to) list.push(to); else this.problem(path, n.loc.start.line, a?.type === "Literal" ? `the thread "${a.value}": no such file` : "a thread whose file is named as it runs");
  }
  problem(path, line, what) { if (!this.problems.some((p) => p.path === path && p.line === line && p.what === what)) this.problems.push({ path, line, what }); }
  propertyPath(name) { return /^[\w-]+(\/[\w.-]+)*$/.test(name) ? this.world.property(name) : null; }

  spread(roots, has = null) {
    const out = new Set(), stack = [...roots].reverse();
    while (stack.length) {
      const path = stack.pop();
      if (out.has(path) || has?.has(path)) continue;
      if (!this.here(path)) { this.missing.add(path); continue; }
      out.add(path);
      const f = this.read(path), more = [...f.statics, ...f.lazies.filter((p) => this.onlySays(p)), ...(this.brought.get(path) ?? [])];
      for (const name of f.given.keys()) { const p = this.propertyPath(name); if (p && this.isProperty(p)) more.push(p); }
      for (const name of this.required(path)) { const p = this.propertyPath(name); if (p) more.push(p); }
      for (const t of this.typesOf(path)) { const p = this.typeFile(t); if (p) more.push(p); }
      if (this.world.origin(path) !== "ours" && this.world.module(path).exports.names.has("model") && this.world.has(PAINT)) more.push(PAINT);
      for (let i = more.length - 1; i >= 0; i--) if (!out.has(more[i])) stack.push(more[i]);
    }
    return out;
  }
  onlySays(path) { if (this.world.origin(path) === "ours" || !this.here(path)) return false; const { names } = this.world.module(path).exports; return names.has("shader") && [...names.keys()].every((k) => k === "shader" || k === "listed"); }
  here(path) { if (this.world.origin(path) !== "library") return true; if (this.held.has(path)) return true; if (!this.world.library.here(this.world.librarySource(path))) return false; this.held.add(path); return true; }
  isProperty(path) { if (!this.here(path)) { this.missing.add(path); return false; } return PROPERTY_EXPORTS.concat(DRAW_EXPORTS, "step").some((k) => this.world.module(path).exports.names.has(k)); }
  settled(path, seen = new Set()) {
    if (this.whole.has(path)) return true;
    if (seen.has(path)) return true;
    seen.add(path);
    if (!this.here(path)) return false;
    return this.read(path).statics.every((p) => this.settled(p, seen)) && (seen.size > 1 || (this.whole.add(path), true));
  }
  evaluated(path, name) {
    const m = this.world.module(path);
    if (!m.exports.names.has(name) || !this.settled(path)) return undefined;
    return this.evaluator.try(() => this.evaluator.exported(path, name)).value;
  }
  required(path) { if (this.world.origin(path) === "ours") return []; let r = this.needs.get(path); if (r) return r; const v = this.evaluated(path, "requires"); r = typeof v === "string" ? [v] : Array.isArray(v) ? v.filter((x) => typeof x === "string") : v && typeof v === "object" ? Object.keys(v) : []; if (this.drawsSized(path) && !r.includes("size")) r = [...r, "size"]; if (this.settled(path)) this.needs.set(path, r); return r; }
  drawsSized(path) { const has = this.world.module(path).exports.names; return has.has("schema") && ["mesh", "model", "vertexCount"].some((k) => has.has(k)) && !has.has("chunkSize") && path !== this.world.property("size") && Boolean(this.propertyPath("size")); }
  typesOf(path) {
    if (this.world.origin(path) === "ours") return [];
    let r = this.types.get(path);
    if (r) return r;
    const v = this.evaluated(path, "schema"), found = new Set();
    const see = (t) => { if (typeof t === "string") found.add(t.replace(/\[.*$/, "")); else if (t && typeof t === "object" && typeof t.is === "string") found.add(t.is.replace(/\[.*$/, "")); };
    if (typeof v === "string") see(v); else if (v && typeof v === "object" && !Array.isArray(v)) Object.values(v).forEach(see);
    r = [...found]; if (this.settled(path)) this.types.set(path, r);
    return r;
  }
  typeFile(t) { return this.gameTypes.get(t) ?? (Object.hasOwn(TYPE_FILES, t) && this.world.has(TYPE_FILES[t]) ? TYPE_FILES[t] : null); }

  async run() {
    this.held = new Set(); this.whole = new Set(); this.needs = new Map(); this.types = new Map(); this.gameTypes = new Map();
    const { world } = this, scripts = [...world.files].filter(isScript);
    for (const path of scripts) if (world.module(path).exports.names.has("value")) { const v = this.evaluator.try(() => this.evaluator.exported(path, "value")).value; if (v && typeof v === "object") for (const t of Object.keys(v)) this.gameTypes.set(t, path); }
    for (;;) {
      this.missing = new Set();
      this.compute(scripts);
      if (this.missing.size) await world.library.need([...this.missing].map((p) => world.librarySource(p)));
      else if (!(await this.bring())) break;
    }
    const reached = new Set(this.paths);
    this.problems = this.problems.filter((p) => reached.has(p.path));
    return this;
  }

  async bring() {
    const { world } = this, folders = [...world.library.paths.keys()].filter((p) => { const [folder, file, more] = p.split("/"); return more === undefined && file === `${folder}.js`; });
    if (!this.givers) {
      await world.library.need(folders.filter((p) => world.origin(p) === "library").map((p) => world.librarySource(p)));
      this.givers = new Map();
      for (const p of folders) for (const word of this.listedOf(p) ?? []) if (!this.givers.has(word)) this.givers.set(word, p);
    }
    const said = new Set((this.core ??= coreWords()));
    const later = new Map();
    for (const p of this.paths) {
      said.add(propertyOf(p).replace(/[/-]/g, "_")); const listed = this.listedOf(p), lazy = !this.eager.has(p) && listed !== null && this.world.origin(p) === "library";
      for (const word of this.wordsOf(p).says) if (!listed || listed.includes(word)) (lazy ? later.set(word, later.get(word) ?? p) : said.add(word));
    }
    const here = new Set(this.paths), byName = new Map(), stack = [], seen = new Set();
    const add = (p, item) => { if (!seen.has(item)) { seen.add(item); stack.push([p, item]); } };
    for (const p of this.paths) { const listed = this.listedOf(p); for (const item of this.wordsOf(p).items) { if (item.name) byName.set(item.name, [...(byName.get(item.name) ?? []), [p, item]]); if (!listed || item.entry) add(p, item); } }
    let more = false;
    while (stack.length) {
      const [p, { asks }] = stack.pop(), { says } = this.wordsOf(p);
      for (const word of asks) {        for (const [q, item] of byName.get(word) ?? []) add(q, item);
        const lazy = this.eager.has(p) ? later.get(word) : undefined, giver = says.has(word) || said.has(word) ? null : lazy ?? this.givers.get(word);
        if (!giver || (giver !== lazy && here.has(giver)) || this.brought.get(p)?.has(giver)) continue;
        if (!this.brought.has(p)) this.brought.set(p, new Set());
        this.brought.get(p).add(giver); more = true;
      }
    }
    return more;
  }
  wordsOf(path) { let w = this.shaderWords.get(path); if (!w) this.shaderWords.set(path, (w = this.world.origin(path) === "ours" ? { says: new Set(), items: [] } : shaderWords(this.world.module(path)))); return w; }
  listedOf(path) {
    const e = this.world.module(path).exports.names.get("listed");
    if (!e) return null;
    this.lists ??= new Map();
    if (!this.lists.has(path)) { const v = this.evaluator.try(() => this.evaluator.exported(path, "listed")).value; this.lists.set(path, Array.isArray(v) ? v : null); }
    return this.lists.get(path);
  }

  compute(scripts) {
    const { world } = this, listed = this.tools.filter((t) => !t.later).map((t) => t.path), roots = [...listed];
    for (const name of this.yamlGiven.keys()) { const p = this.propertyPath(name); if (p) roots.push(p); }
    const lazyGame = this.lazyOnly(scripts, new Set(roots));
    for (const path of scripts) if (!lazyGame.has(path) && [...PROPERTY_EXPORTS, ...DRAW_EXPORTS].some((k) => world.module(path).exports.names.has(k))) roots.push(path);
    let eager = this.spread(roots);
    const names = (set) => { for (const p of set) for (const k of ["mesh", "shader", "model", "step"]) if (this.here(p) && world.module(p).exports.names.has(k)) return true; return false; };
    if (world.has(FRAME) && names(eager)) eager = this.spread([...roots, FRAME]);
    this.eager = eager;
    this.lazies = new Map(); this.threads = new Map(); this.worklets = new Map();
    const queue = [...eager], seen = new Set(queue);
    const look = (path) => { for (const r of this.read(path).lazies) if (!this.lazies.has(r) && !eager.has(r)) { const set = this.spread([r], eager); this.lazies.set(r, set); for (const p of set) if (!seen.has(p)) { seen.add(p); queue.push(p); } } };
    for (let i = 0; i < queue.length; i++) { look(queue[i]); for (const [k, set] of [["threads", this.threads], ["worklets", this.worklets]]) for (const p of this.read(queue[i])[k]) if (!set.has(p)) set.set(p, this.closure(p)); }
    for (const t of this.tools) if (t.later && !seen.has(t.path)) { const set = this.spread([t.path], eager); this.lazies.set(t.path, set); for (const p of set) if (!seen.has(p)) { seen.add(p); queue.push(p); look(p); } }
    for (let more = true; more;) { more = false; for (const set of [...this.threads.values()]) for (const p of set) if (this.here(p)) for (const t of this.read(p).threads) if (!this.threads.has(t)) { this.threads.set(t, this.closure(t)); more = true; } }
    this.paths = [...seen];
  }
  closure(root) {
    const out = new Set(), stack = [root];
    while (stack.length) { const p = stack.pop(); if (out.has(p)) continue; if (!this.here(p)) { this.missing.add(p); continue; } out.add(p); const f = this.read(p); stack.push(...f.statics, ...f.lazies); }
    return out;
  }
  lazyOnly(scripts, roots) {
    const statics = new Set(), lazies = new Set(this.tools.filter((t) => t.later).map((t) => t.path));
    for (const p of scripts) { const f = this.read(p); f.statics.forEach((x) => statics.add(x)); f.lazies.forEach((x) => lazies.add(x)); f.threads.forEach((x) => lazies.add(x)); f.worklets.forEach((x) => lazies.add(x)); }
    const out = new Set(), given = new Set();
    for (const p of scripts) for (const name of this.read(p).given.keys()) { const q = this.propertyPath(name); if (q && q !== p) given.add(q); }
    const from = (p) => { if (out.has(p) || roots.has(p) || !this.world.files.has(p)) return; out.add(p); this.read(p).statics.forEach(from); };
    for (const p of lazies) if (!statics.has(p) && !given.has(p)) from(p);
    const kept = scripts.filter((p) => !out.has(p));
    const back = (p) => { if (!out.delete(p)) return; this.read(p).statics.forEach(back); };
    for (const p of kept) this.read(p).statics.forEach(back);
    return out;
  }
  brings(root) { const set = this.lazies.get(root); if (!set) return []; const statics = this.staticsOf(root); return [...set].filter((p) => !statics.has(p) && !this.eager.has(p)).filter((p, i, all) => !all.some((q) => q !== p && this.staticsOf(q).has(p) && !this.staticsOf(p).has(q))); }
  staticsOf(root) { this.closures ??= new Map(); let s = this.closures.get(root); if (s) return s; s = new Set(); const stack = [root]; while (stack.length) { const p = stack.pop(); if (s.has(p)) continue; s.add(p); stack.push(...this.read(p).statics); } this.closures.set(root, s); return s; }
  absent() {
    const out = new Map(), here = new Set(this.paths.map(propertyOf));
    for (const path of this.paths) if (this.world.origin(path) !== "ours") for (const [name, line] of this.read(path).asked) if (!here.has(name) && name.includes("/") && !out.has(name)) out.set(name, { path, line, known: !!this.propertyPath(name) });
    return out;
  }
}
export { FRAME, INPUT, PER, isScript };
