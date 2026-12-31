import { readOklch } from "./math.mjs";

export class Expr {
  constructor(k, fields) { this.k = k; Object.assign(this, fields); }
}

const call = (f, ...a) => new Expr("call", { f, a: a.map(node) });
const isVec = (v) => Array.isArray(v) && v.length >= 2 && v.length <= 4;

export function linearOf([L, C, H]) {
  const h = (H * Math.PI) / 180, a = C * Math.cos(h), b = C * Math.sin(h);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s].map((v) => Math.max(0, v));
}

export function node(v) {
  if (v instanceof Expr) return v;
  if (typeof v === "number") {
    if (!Number.isFinite(v)) throw new Error("an effect number is not a number: give every param a default");
    return new Expr("num", { v });
  }
  if (typeof v === "string") {
    const c = readOklch(v);
    if (!c) throw new Error(`an effect value cannot be the text "${v}"`);
    return new Expr("vec", { c: linearOf(c).map(node) });
  }
  if (isVec(v)) return new Expr("vec", { c: v.map(node) });
  if (v && typeof v === "object" && "x" in v) return new Expr("vec", { c: [node(v.x ?? 0), node(v.y ?? 0), node(v.z ?? 0)] });
  throw new Error("an effect value must be a number, a vector, a colour or an expression");
}

for (const f of ["add", "sub", "mul", "div", "neg", "min", "max", "mix", "cross", "clamp01", "saturate", "normalize", "length", "sin", "cos", "atan2", "fract", "floor", "step", "smoothstep", "abs", "mod", "pow", "sqrt", "dot", "yaw"]) {
  Expr.prototype[f] = function (...a) { return call(f, this, ...a); };
}
Expr.prototype.to = function (g) { return new Expr("range", { a: this, b: node(g) }); };
for (const [name, i] of [["x", 0], ["y", 1], ["z", 2]]) Object.defineProperty(Expr.prototype, name, { get() { return call("part", this, i); } });

export const vec3 = (x = 0, y = 0, z = 0) => new Expr("vec", { c: [node(x), node(y), node(z)] });
export const rgb = vec3;
export const hdr = vec3;
export const range = (min, max) => new Expr("range", { a: node(min), b: node(max) });
export const curve = (...keys) => new Expr("curve", { keys: keys.map(([t, v]) => [t, node(v)]) });
export const envelope = (...keys) => new Expr("envelope", { keys: keys.map(([t, v]) => [t, node(v)]) });
export const attr = (n) => new Expr("attr", { n });
export const count = (n) => new Expr("count", { n: typeof n === "string" ? n : n.name });
export const parent = (n) => new Expr("parent", { n });
export const entity = (id) => new Expr("entity", { id: typeof id === "string" ? id : id.id });
export const noise = (input) => call("noise", input);
export const curl = (freq = 1) => call("curl", freq);
export const cone = (deg = 15) => call("cone", deg);
export const sphereDir = () => call("sphereDir");
export const time = () => call("time");
export const floorHeight = () => call("floorHeight");
export const wind = () => call("wind");
export const field = (spec) => new Expr("field", { spec });
export const flicker = (hz = 8, amount = 0.15) => call("flicker", hz, amount);
export const firelight = (slowHz = 1.2, fastHz = 2) => call("firelight", slowHz, fastHz);
export const spin = (maxRps = 1) => call("spin", maxRps);
export const gravity = () => call("gravity");
export const up = (speed = 1) => call("up", speed);
export const buoyancy = (k = 1) => call("buoyancy", k);
export const drag = (k = 1) => call("drag", k);
export const blast = (speed = 1) => call("blast", speed);
export const radial = (speed = 1) => call("radial", speed);
export const attract = (strength = 1) => call("attract", strength);
export const vortex = (strength = 1, axis = [0, 1, 0]) => call("vortex", strength, axis);
export const force = (f) => call("force", f);
export const circle = () => call("circle");
export const orbit = ({ radius = 1, rps = 1, phase = 0, around = [0, 0, 0], axis = [0, 1, 0] } = {}) => call("orbit", radius, rps, phase, around, axis);
export const seek = (target, speed = 1) => call("seek", target, speed);
export const along = ({ points, t, around = [0, 0, 0] }) => new Expr("along", { points: pointsOf(points), t: node(t), around: node(around) });

const pointsOf = (points) => (typeof points === "string" || points instanceof Expr ? points : points.map((p) => (Array.isArray(p) ? p.map(Number) : [p.x, p.y ?? 0, p.z])));

class Shape {
  constructor(shape, fields) { this.shape = shape; Object.assign(this, fields); }
}
const shape = (name, defaults) => (opts = {}) => {
  const out = { ...defaults, ...opts };
  for (const key of ["r", "radius", "length", "angle", "thickness", "sweep", "jitter", "lift"]) if (out[key] !== undefined) out[key] = node(out[key]);
  return new Shape(name, out);
};
export const disc = shape("disc", { r: 1, jitter: 0, lift: 0 });
export const sphere = shape("sphere", { radius: 1, lift: 0 });
export const box = shape("box", { halfExtents: [1, 1, 1], lift: 0 });
export const arc = shape("arc", { radius: 1, angle: Math.PI / 2, lift: 0 });
export const line = shape("line", { length: 1, axis: [1, 0, 0], lift: 0 });
export const point = shape("point", { lift: 0 });
export const path = (points, { lift = 0, plane = "xz", size = 1, viewBox = null } = {}) => new Shape("path", { points: pointsOf(points), lift: node(lift), plane, size, viewBox });

const sink = (kind, exprs, defaults) => (opts = {}) => {
  const out = { kind, ...defaults, ...opts };
  for (const key of exprs) if (out[key] !== undefined && out[key] !== null) out[key] = node(out[key]);
  if (out.params) out.params = Object.fromEntries(Object.entries(out.params).map(([k, v]) => [k, node(v)]));
  return out;
};
export const sprite = sink("sprite", ["glow"], { texture: "soft-disc", blend: "alpha", align: "full", stretch: 0, soft: 0, lit: false });
export const mesh = sink("mesh", [], { shape: "box", dims: [1, 1, 1], blend: "alpha" });
export const ribbon = sink("ribbon", ["width", "color"], { length: 1, segments: 16, facing: "camera", blend: "alpha" });
export const light = sink("light", ["color", "intensity", "radius"], { color: [1, 1, 1], intensity: 1, radius: 5, perParticle: false });
export const sheet = (url, opts = {}) => ({ sheet: url, ...opts });

export function when(what, opts = {}) {
  if (what?.pulse !== undefined || what?.event === "pulse") return { when: { on: "pulse", name: what.pulse ?? what.name }, ...opts };
  if (what?.pop === undefined) throw new Error("when() takes a population's dies or lives");
  return { when: { on: what.on, pop: what.pop }, ...(typeof opts === "number" ? { probability: opts } : opts) };
}

const pair = (v) => (v === undefined || v === null ? null : v instanceof Expr && v.k === "range" ? [v.a.v, v.b.v] : Array.isArray(v) ? [v[0], v[1]] : typeof v === "number" ? [v, v] : [v.v, v.v]);
const nodes = (map) => Object.fromEntries(Object.entries(map ?? {}).filter(([, v]) => v !== undefined).map(([k, v]) => [k, node(v)]));
const BINDINGS = ["accel", "pos", "vel", "color", "alpha", "size", "rotation", "aspect", "frame", "erode", "uvOffset"];
const KNOWN = new Set([...BINDINGS, "spawn", "on", "at", "count", "wrap", "delay", "window", "space", "floor", "bounce", "collide", "lifetime", "init", "inherit", "attrs", "inheritVelocity", "maxParticles", "render", "life"]);

export function pop(name, def) {
  for (const key of Object.keys(def)) if (!KNOWN.has(key)) throw new Error(`pop ${name}: no field ${key}`);
  const spawn = def.spawn ?? {}, sinks = def.render === undefined ? [] : Array.isArray(def.render) ? def.render : [def.render];
  const out = {
    name,
    on: spawn.on ?? def.on ?? null,
    rate: spawn.rate === undefined ? null : node(spawn.rate),
    burst: spawn.burst ? { count: pair(spawn.burst.count ?? 1), every: pair(spawn.burst.every) } : null,
    when: spawn.when ? { ...(spawn.when.event ? { on: spawn.when.event, name: spawn.when.name } : spawn.when), count: pair(spawn.count ?? 1), probability: spawn.probability ?? 1, rate: spawn.rate === undefined ? null : node(spawn.rate) } : null,
    count: def.count === undefined ? null : node(def.count),
    wrap: def.wrap ?? null, delay: def.delay ?? 0, window: def.window ?? null, space: def.space ?? null,
    floor: def.floor ?? null, bounce: def.bounce === undefined ? null : node(def.bounce), collide: def.collide ?? null,
    lifetime: pair(def.lifetime ?? def.life), init: nodes(def.init), inherit: nodes(def.inherit), attrs: nodes(def.attrs),
    inheritVelocity: def.inheritVelocity ?? 0, max: def.maxParticles ?? null, render: sinks,
  };
  if (out.when) out.rate = null;
  for (const key of BINDINGS) out[key] = def[key] === undefined ? null : node(def[key]);
  Object.defineProperties(out, { dies: { value: { pop: name, on: "dies" } }, lives: { value: { pop: name, on: "lives" } } });
  for (const n of ["p", "v", "age", "life", "size", "rand", "normal"]) if (!(n in out)) Object.defineProperty(out, n, { value: new Expr("parent", { n }) });
  return out;
}

export function fx(...pops) {
  const opts = pops.length > 0 && pops[0] && pops[0].render === undefined && pops[0].name === undefined ? pops.shift() : {};
  const names = new Set();
  for (const one of pops) {
    if (names.has(one.name)) throw new Error(`two populations are called ${one.name}`);
    names.add(one.name);
  }
  for (const one of pops) if (one.when?.pop && !names.has(one.when.pop)) throw new Error(`pop ${one.name} waits for ${one.when.pop}, which is not there`);
  return { fx: 1, follow: opts.follow ?? null, pops };
}

const CALLS = {
  cone, sdir: sphereDir, blast, ci: circle, up, grav: gravity, buoy: buoyancy, drag, radial, attract, vortex, force, hdr, rgb, vec3, spin, curl, noise, flick: flicker, fire: firelight, time, floorh: floorHeight, wind,
  orbit: (radius, rps, phase, around, axis) => orbit({ radius, rps, phase, around, axis }), seek,
  sphereDir, circle, gravity, buoyancy, flicker, firelight, floorHeight,
};
const METHODS = { sin: "sin", cos: "cos", abs: "abs", floor: "floor", fract: "fract", sqrt: "sqrt", neg: "neg", norm: "normalize", len: "length", min: "min", max: "max", mix: "mix", cross: "cross", dot: "dot", step: "step", smooth: "smoothstep", normalize: "normalize", length: "length", smoothstep: "smoothstep", mod: "mod", pow: "pow", atan2: "atan2", yaw: "yaw", x: "x", y: "y", z: "z" };
const TOKEN = /oklch\([^)]*\)|\.\.|\d+(?:\.\d+)?|\.\d+|[A-Za-z_][\w-]*|[-+*/()<>,:|$%#@?.;=~^]/y;

class Reader {
  constructor(text) {
    this.text = text;
    this.jsons = [];
    text = text.replace(/\bjs\s*(?=[{[])/g, "js ").replace(/\bjs ([{[])/g, "js$1");
    for (let from = text.search(/\bjs[{[]/); from >= 0; from = text.search(/\bjs[{[]/)) { const end = closing(text, from + 2); this.jsons.push(literal(text.slice(from + 2, end))); text = text.slice(0, from) + "js_" + (this.jsons.length - 1) + text.slice(end); }
    this.tokens = [];
    this.at = 0;
    TOKEN.lastIndex = 0;
    let i = 0;
    while (i < text.length) {
      if (/\s/.test(text[i])) { i++; continue; }
      TOKEN.lastIndex = i;
      const m = TOKEN.exec(text);
      if (!m) throw new Error(`cannot read "${text.slice(i, i + 12)}"`);
      this.tokens.push(m[0]);
      i = TOKEN.lastIndex;
    }
  }
  get next() { return this.tokens[this.at]; }
  take(t) { if (this.next !== t) return false; this.at++; return true; }
  need(t) { if (!this.take(t)) throw new Error(`expected ${t} ${this.next === undefined ? "at the end" : `before ${this.next}`} in ${this.text}`); }
  whole() {
    const v = this.value();
    if (this.at < this.tokens.length) throw new Error(`did not expect ${this.next} in ${this.text}`);
    return v;
  }
  value(inVec = false) {
    return this.take("?") ? this.choice(() => this.chain(inVec)) : this.chain(inVec);
  }
  choice(one) {
    const cases = [];
    while (/^[A-Za-z]/.test(this.next ?? "") && this.tokens[this.at + 1] === ":") {
      const name = this.tokens[this.at++];
      this.at++;
      cases.push([name, one()]);
      this.need("|");
    }
    return new Expr("tier", { cases, or: one() });
  }
  chain(inVec) {
    if (inVec) return this.sum();
    const keys = [this.key()];
    while (this.take(">")) keys.push(this.key());
    if (keys.length === 1) {
      if (keys[0][0] !== null) throw new Error(`a single key in ${this.text}`);
      return keys[0][1];
    }
    if (keys[0][0] === null) keys[0][0] = 0;
    if (keys[keys.length - 1][0] === null) keys[keys.length - 1][0] = 1;
    for (let i = 1; i < keys.length - 1; i++) {
      if (keys[i][0] !== null) continue;
      let j = i;
      while (keys[j][0] === null) j++;
      for (let k = i; k < j; k++) keys[k][0] = keys[i - 1][0] + ((keys[j][0] - keys[i - 1][0]) * (k - i + 1)) / (j - i + 1);
    }
    return new Expr("curve", { keys });
  }
  key() {
    const one = this.sum();
    if (this.next === ":" && one.k === "num") { this.at++; return [one.v, this.sum()]; }
    return [null, one];
  }
  sum() {
    let v = this.product();
    for (;;) {
      if (this.take("+")) v = v.add(this.product());
      else if (this.take("-")) v = v.sub(this.product());
      else return v;
    }
  }
  product() {
    let v = this.spread();
    for (;;) {
      if (this.take("*")) v = v.mul(this.spread());
      else if (this.take("/")) v = v.div(this.spread());
      else return v;
    }
  }
  spread() {
    const a = this.signed();
    return this.take("..") ? new Expr("range", { a, b: this.signed() }) : a;
  }
  signed() {
    if (!this.take("-")) return this.post();
    const v = this.post();
    return v.k === "num" ? node(-v.v) : v.neg();
  }
  post() {
    let v = this.atom();
    while (this.next === "." || this.next === "~" || this.next === "^") {
      const mark = this.tokens[this.at++];
      if (mark === "~") { v = v.clamp01(); continue; }
      if (mark === "^") { const less = this.take("-"), by = this.atom(); v = v.pow(less ? by.neg() : by); continue; }
      const name = this.tokens[this.at++], method = METHODS[name];
      if (!method) throw new Error(`no .${name}() in ${this.text}`);
      if (name.length === 1) { v = v[method]; continue; }
      v = v[method](...(this.take("(") ? this.list(")") : []));
    }
    return v;
  }
  list(end) {
    const out = [];
    if (this.take(end)) return out;
    do out.push(this.value(end === ">")); while (this.take(","));
    this.need(end);
    return out;
  }
  atom() {
    const t = this.tokens[this.at++];
    if (t === undefined) throw new Error(`${this.text} ends too soon`);
    if (/^[\d.]/.test(t) && t !== "." && t !== "..") return node(+t);
    if (t.startsWith("oklch(")) return node(t);
    if (t === "(") { const v = this.value(); this.need(")"); return v; }
    if (t === "<") {
      const c = this.list(">");
      return c.length === 1 ? c[0] : new Expr("vec", { c });
    }
    if (t === "?") return this.choice(() => this.sum());
    if (JSONS.test(t)) return this.given(+t.slice(3));
    if (t === "$") return attr(this.tokens[this.at++]);
    if (t === "#") return count(this.tokens[this.at++]);
    if (t === "%") {
      const n = this.tokens[this.at++];
      if (!this.take("|")) return new Expr("param", { n, or: null });
      const or = this.signed();
      if (this.next === "," && this.vecDefault()) {
        const c = [or];
        while (this.take(",")) c.push(this.signed());
        return new Expr("param", { n, or: new Expr("vec", { c }) });
      }
      return new Expr("param", { n, or });
    }
    if (t === "along" || t === "field") {
      this.need("(");
      const given = this.atom();
      if (t === "field") { this.need(")"); return field(given.of); }
      const { pts, points, ...rest } = Array.isArray(given.of) ? { pts: given.of } : given.of, at = this.take(",") ? this.value() : time();
      const around = this.take(",") ? this.value() : rest.around ?? [0, 0, 0];
      this.need(")");
      return along({ points: pts ?? points, t: at, around });
    }
    if (t === "env" || t === "envelope") { this.need("("); const v = this.value(); this.need(")"); return new Expr("envelope", { keys: v.k === "curve" ? v.keys : [[0, v]] }); }
    if (t === "entity" || t === "parent") { this.need("("); const n = this.tokens[this.at++]; this.need(")"); return t === "entity" ? entity(n) : parent(n); }
    if (CALLS[t]) return CALLS[t](...(this.take("(") ? this.list(")") : []));
    throw new Error(`${t} is no effect word in ${this.text}`);
  }
  given(at) { return { of: this.jsons[at] }; }
  vecDefault() { return this.tokens[this.at - 4] === "<" || this.tokens[this.at - 5] === "<"; }
}

const JSONS = /^js_\d+$/;
function closing(text, from) {
  let depth = 0;
  for (let i = from; i < text.length; i++) { if ("{[".includes(text[i])) depth++; else if ("}]".includes(text[i]) && --depth === 0) return i + 1; }
  throw new Error(`${text.slice(from, from + 12)} has no end`);
}
const read = (text) => new Reader(text).whole();

function split(text, mark) {
  const out = [], open = [];
  let from = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "(" || c === "{" || c === "[" || c === "<") open.push(c);
    else if (c === ")" || c === "}" || c === "]") open.pop();
    else if (c === ">") { if (open.at(-1) === "<") open.pop(); }
    else if (open.length === 0 && (mark === " " ? /\s/.test(c) : c === mark)) { if (i > from) out.push(text.slice(from, i)); from = i + 1; }
  }
  if (from < text.length) out.push(text.slice(from));
  return out.map((s) => s.trim()).filter(Boolean);
}

const constant = (text) => { const v = read(text); return v.k === "num" ? v.v : v; };
const inside = (text) => { const i = text.indexOf("("); return [text.slice(0, i < 0 ? text.length : i), i < 0 ? "" : text.slice(i + 1, text.lastIndexOf(")"))]; };
const literal = (text) => JSON.parse(text.slice(text.search(/[{[]/)).replace(/([{,]\s*)([A-Za-z_]\w*)\s*:/g, '$1"$2":').replace(/(^|[^\d])\.(\d)/g, "$10.$2"));

function shapeIn(text) {
  const m = /^(.*\))\.c\((.*)\)$/.exec(text), lift = m ? read(m[2]) : 0;
  const [name, body] = inside(m ? m[1] : text), a = body && !body.startsWith("js") ? split(body, ",").map(read) : [];
  if (name === "disc") return disc({ r: a[0] ?? 1, lift });
  if (name === "sphere") return sphere({ radius: a[0] ?? 1, lift });
  if (name === "box") return box({ halfExtents: a.length === 1 ? [a[0], a[0], a[0]] : a, lift });
  if (name === "arc") return arc({ radius: a[0] ?? 1, angle: a[1] ?? Math.PI / 2, thickness: a[2], sweep: a[3], lift });
  if (name === "line") return line({ length: a[0] ?? 1, axis: a.length > 1 ? a.slice(1, 4) : [1, 0, 0], lift });
  if (name === "point") return point({ lift });
  if (name === "path") { const { pts, points, ...rest } = literal(body); return path(pts ?? points, { ...rest, lift }); }
  throw new Error(`no shape ${name}`);
}

const word = (text) => (/^(true|false)$/.test(text) ? text === "true" : /^-?[\d.]+$/.test(text) ? +text : /^[<$%(]/.test(text) ? read(text) : text);
const SLOTS = {
  sprite: ["texture", "blend", "align", "stretch", "soft"],
  light: ["color", "intensity", "radius"],
  rib: ["length", "width", "segments"],
  ribbon: ["length", "width", "segments"],
  mesh: ["shape", "dims", "align"],
};
const MAKERS = { sprite, light, rib: ribbon, ribbon, mesh };

function sinkIn(text) {
  const [name, body] = inside(text), slots = SLOTS[name];
  if (!slots) throw new Error(`no sink ${name}`);
  const opts = {};
  let i = 0;
  for (const arg of split(body, ",")) {
    const m = /^([A-Za-z]\w*)=(.*)$/s.exec(arg);
    const key = m ? m[1] : slots[i++], raw = m ? m[2] : arg;
    if (key === undefined) throw new Error(`${name}() has no slot for ${arg}`);
    if (key === "params") opts.params = Object.fromEntries(split(raw, ";").map((p) => { const c = p.indexOf(":"); return [p.slice(0, c), read(p.slice(c + 1))]; }));
    else if (["color", "intensity", "radius", "width", "glow"].includes(key)) opts[key] = read(raw);
    else if (raw.includes(";")) opts[key] = split(raw, ";").map(Number);
    else if (key === "axis" || (key === "facing" && raw.startsWith("<")) || (key === "dims" && raw.startsWith("<"))) opts[key] = raw.replace(/[<>]/g, "").split(",").map(Number);
    else opts[key] = word(raw);
  }
  return MAKERS[name](opts);
}

function varies(v) {
  if (!v || typeof v !== "object") return false;
  if (v.k === "curve" || v.k === "envelope" || (v.k === "attr" && v.n === "age")) return true;
  if (v.k === "call" && ["flicker", "firelight", "noise", "time", "wind", "floorHeight"].includes(v.f)) return true;
  return (v.a !== undefined && (Array.isArray(v.a) ? v.a.some(varies) : varies(v.a) || varies(v.b))) || (v.c?.some(varies) ?? false) || (v.cases?.some(([, x]) => varies(x)) ?? false);
}

const BOUND = { acc: "accel", pos: "pos", p: "pos", vel: "vel", col: "color", a: "alpha", sz: "size", rot: "rotation", asp: "aspect", aspect: "aspect", frame: "frame", erode: "erode", uv: "uvOffset" };
const PLAIN = { space: "space", floor: "floor", collide: "collide" };

function popIn(line) {
  const [name, ...pairs] = split(line, " "), def = { init: {}, attrs: {}, inherit: {}, spawn: {} };
  for (const one of pairs) {
    const eq = one.indexOf("=");
    if (eq < 1) throw new Error(`pop ${name}: ${one} is no key=value`);
    const key = one.slice(0, eq), text = one.slice(eq + 1);
    if (key === "on" && text.startsWith("@")) {
      const [, from, p, n] = /^@([\w-]+)(?:\?([\d.]+))?(?:\*(\d+))?$/.exec(text) ?? [];
      if (!from) throw new Error(`pop ${name}: cannot read on=${text}`);
      def.spawn.when = { on: "dies", pop: from };
      if (p !== undefined) def.spawn.probability = +p;
      if (n !== undefined) def.spawn.count = +n;
    } else if (key === "on" || key === "at") def.spawn.on = shapeIn(text);
    else if (key === "rate") def.spawn.rate = read(text);
    else if (key === "n") def.count = read(text);
    else if (key === "burst") def.spawn.burst = { ...def.spawn.burst, count: pair(read(text)) };
    else if (key === "every") def.spawn.burst = { ...def.spawn.burst, every: pair(read(text)) };
    else if (key === "life") def.lifetime = pair(read(text));
    else if (key === "wrap") def.wrap = split(text, ";").map(Number);
    else if (key === "window") def.window = split(text, ";").map(Number);
    else if (key === "delay") def.delay = constant(text);
    else if (key === "bounce") def.bounce = read(text);
    else if (key === "iv") def.inheritVelocity = constant(text);
    else if (key === "max") def.maxParticles = constant(text);
    else if (key === "inh") for (const part of split(text, ";")) { const c = part.indexOf(":"); def.inherit[c < 0 ? part : part.slice(0, c)] = c < 0 ? parent(part) : read(part.slice(c + 1)); }
    else if (key === "r") def.render = split(text, "+").map(sinkIn);
    else if (PLAIN[key]) {
      const said = /^bounce\((.*)\)$/.exec(text);
      def[PLAIN[key]] = said ? "bounce" : text;
      if (said) def.bounce = read(said[1]);
    }
    else if (BOUND[key]) def[BOUND[key]] = read(text);
    else { const v = read(text); (key !== "v" && varies(v) ? def.attrs : def.init)[key] = v; }
  }
  if (def.spawn.on === undefined && def.spawn.rate === undefined && !def.spawn.burst && !def.spawn.when && def.count === undefined) throw new Error(`pop ${name} has no rate, burst, n or on=@…`);
  return pop(name, def);
}

export function readProgram(text) {
  const lines = text.replace(/([^\n])\n[ \t]+(?=[^\s/])/g, (all, last) => last + " ").split("\n"), pops = [], opts = {};
  let begun = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].replace(/(^|\s)\/\/.*$/, "").trim();
    if (!line) continue;
    try {
      if (!begun) {
        const [head, ...rest] = split(line, " ");
        if (head !== "fx") throw new Error('an effect begins with the line "fx"');
        for (const one of rest) { const [k, v] = one.split("="); opts[k] = v; }
        begun = true;
      } else if (line.startsWith("pop ")) pops.push(popIn(line.slice(4)));
      else throw new Error(`${line.split(/\s/)[0]} begins no line of an effect`);
    } catch (error) {
      throw new Error(`effect line ${i + 1}: ${error.message}`);
    }
  }
  return fx(opts, ...pops);
}
