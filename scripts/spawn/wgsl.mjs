import { analyse, exportsOf, isFunction, parse, patternIds, walk } from "./ast.mjs";
import { Evaluator, sourceOfFunction } from "./evaluate.mjs";

const RESERVED = new Set(("alias break case const const_assert continue continuing default diagnostic discard else enable false fn for if let loop override requires return struct switch true var while NULL Self abstract active alignas alignof as asm asm_fragment async attribute auto await become binding_array cast catch class co_await co_return co_yield coherent column_major common compile compile_fragment concept const_cast consteval constexpr constinit crate debugger decltype delete demote demote_to_helper do dynamic_cast enum explicit export extends extern external fallthrough filter final finally friend from fxgroup get goto groupshared highp impl implements import inline instanceof interface layout lowp macro macro_rules match mediump meta mod module move mut mutable namespace new nil noexcept noinline nointerpolation noperspective null nullptr of operator package packoffset partial pass patch pixelfragment precise precision premerge priv protected pub public readonly ref regardless register reinterpret_cast require resource restrict self set shared sizeof smooth snorm static static_assert static_cast std subroutine super target template this thread_local throw trait try type typedef typeid typename typeof union unless unorm unsafe unsized use using varying virtual volatile wgsl where with writeonly yield " +
  "abs acos acosh all any array asin asinh atan atan2 atanh atomic bitcast bool ceil clamp cos cosh countOneBits cross degrees determinant distance dot dpdx dpdy exp exp2 f16 f32 faceForward floor fma fract frexp fwidth i32 inverseSqrt ldexp length log log2 mat2x2f mat3x3f mat4x4f max min mix modf normalize pow ptr quantizeToF16 radians reflect refract reverseBits round sampler saturate select sign sin sinh sqrt step tan tanh transpose trunc u32 vec2 vec2f vec2i vec2u vec3 vec3f vec3i vec3u vec4 vec4f vec4i vec4u jsInt").split(" "));

const HELPERS = {
  jsInt: "fn jsInt(v: f32) -> i32 { let t = trunc(v); if (abs(t) < 2147483648.0) { return i32(t); } return bitcast<i32>(u32(t - floor(t / 4294967296.0) * 4294967296.0)); }",
  jsSquare: "fn jsSquare(v: f32) -> f32 { return v * v; }",
  jsCube: "fn jsCube(v: f32) -> f32 { return v * v * v; }",
  jsPowEven: "fn jsPowEven(v: f32, n: f32) -> f32 { return pow(abs(v), n); }",
  jsPowOdd: "fn jsPowOdd(v: f32, n: f32) -> f32 { return sign(v) * pow(abs(v), n); }",
};
const INTS = new Set(["lit", "cnt", "i32"]), isInt = (t) => INTS.has(t) || t === "u32", isNumber = (t) => isInt(t) || t === "f32";
const isVector = (t) => /^vec[234]f$/.test(t), isArray = (t) => t.startsWith("array<"), wide = (t) => (isVector(t) ? +t[3] : isArray(t) ? +t.slice(t.lastIndexOf(",") + 1, -1) : 0);
const elementOf = (t) => (isVector(t) ? "f32" : t.slice(6, t.lastIndexOf(",")));
const listOf = (t, n) => (t === "f32" && n > 1 && n < 5 ? `vec${n}f` : `array<${t}, ${n}>`);
const written = (t) => (t === "cnt" || t === "lit" ? "i32" : t);
const float = (v) => { if (Number.isNaN(v)) throw new Refused("NaN"); if (v === Infinity || v > 3.4028234663852886e38) return "3.4028234e38"; if (v === -Infinity || v < -3.4028234663852886e38) return "(-3.4028234e38)"; let s = String(Object.is(v, -0) ? 0 : v); if (!/[.e]/.test(s)) s += ".0"; return v < 0 ? `(${s})` : s; };
const int = (v) => { v |= 0; return v === -2147483648 ? "(-2147483647 - 1)" : v < 0 ? `(${v})` : String(v); };
const hash = (text) => { let h = 0x811c9dc5; for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 0x01000193); return (h >>> 0).toString(36); };
const BITS = new Set(["|", "&", "^", "<<", ">>"]), COMPARES = new Set(["<", ">", "<=", ">=", "===", "!==", "==", "!="]), ARITHMETIC = new Set(["+", "-", "*", "/", "%", "**"]);
const TYPED = [[Uint32Array, "u32"], [Uint8Array, "u32"], [Uint16Array, "u32"], [Int32Array, "i32"], [Int16Array, "i32"], [Int8Array, "i32"], [Float32Array, "f32"], [Float64Array, "f32"]];

export class Refused extends Error { constructor(message, node) { super(message); Object.defineProperty(this, "node", { value: node }); } }

function join(a, b, node) {
  if (!a || a === b) return b ?? a;
  if (!b) return a;
  if (isInt(a) && isInt(b)) { if (a === "u32" || b === "u32") { const o = a === "u32" ? b : a; return o === "lit" ? "u32" : "f32"; } return a === "i32" || b === "i32" ? "i32" : "cnt"; }
  if (isNumber(a) && isNumber(b)) return "f32";
  if (a === "bool" && isNumber(b)) return b; if (b === "bool" && isNumber(a)) return a;
  throw new Refused(`a value is a ${a} here and a ${b} there`, node);
}

export class Translator {
  constructor(evaluator, buffersOf = () => null) { this.evaluator = evaluator; this.buffersOf = buffersOf; this.done = new Map(); this.entries = new Map(); }

  text(made, name) {
    const parts = new Map(), main = this.function(made, name);
    const add = (f) => { for (const h of f.helpers) if (!parts.has(h)) parts.set(h, HELPERS[h]); for (const [k, v] of f.constants) if (!parts.has(k)) parts.set(k, v); for (const c of f.calls) if (!parts.has(c.name)) { parts.set(c.name, null); add(c); parts.set(c.name, c.code); } };
    add(main); parts.set(main.name, main.code);
    const brought = new Map(), gather = (f) => { for (const c of f.calls) if (!brought.has(c.name)) { brought.set(c.name, c); gather(c); } };
    gather(main);
    return { text: [...parts.values()].join("\n"), runtime: main.runtime, returns: main.returns, params: main.params, brought: [...brought.values()].map((c) => [c.plain, c.made]) };
  }

  function(made, name) {
    const source = sourceOfFunction(made);
    if (!source) throw new Refused("a function whose text is not here");
    const kept = name ? this.entries : this.done, known = kept.get(source.node);
    if (known) { if (known.busy) throw new Refused("a function that calls itself", source.node); if (known.failed) throw known.failed; return known; }
    const own = name ?? `${plain(nameOf(source.node, made))}_${hash(this.evaluator.sourceOf(source.node))}`, entry = { busy: true };
    kept.set(source.node, entry);
    try { const result = new FunctionText(this, source, own, !name).result(); Object.assign(result, { made, plain: plain(nameOf(source.node, made)) }); kept.set(source.node, result); return result; }
    catch (error) { entry.busy = false; entry.failed = error instanceof Refused ? error : new Refused(error.message, source.node); throw entry.failed; }
  }
}

const nameOf = (node, made) => node.id?.name ?? (node.up?.type === "VariableDeclarator" && node.up.id.type === "Identifier" ? node.up.id.name : made.name || "f");
const plain = (n) => { let s = n.replace(/\$/g, "S_"); if (/^__/.test(s) || s === "_") s = `v${s}`; return RESERVED.has(s) ? `${s}_` : s; };

class FunctionText {
  constructor(translator, { node, frame }, name, within) {
    Object.assign(this, { translator, node, frame, name, within, types: new Map(), helpers: new Set(), constants: new Map(), calls: new Set(), runtime: [], constant: new Map(), renamed: new Map(), indent: "  " });
    if (node.async || node.generator) this.refuse("an async function or a generator", node);
    this.locals = new Set();
    walk(node, (n) => { if (n !== node && isFunction(n)) this.refuse("a function in a function", n); if (n.type === "Identifier" && n.binding && inside(n.binding.scope, node)) this.locals.add(n.binding); if (n.type === "VariableDeclarator") for (const id of patternIds(n.id)) this.locals.add(id.binding); });
    for (const p of node.params) for (const id of patternIds(p.type === "RestElement" ? this.refuse("a rest parameter", p) : p)) this.locals.add(id.binding);
  }
  refuse(what, node) { throw new Refused(what, node); }

  result() {
    const { node } = this, body = node.body.type === "BlockStatement" ? node.body.body : [{ type: "ReturnStatement", argument: node.body, loc: node.body.loc }];
    this.casts = new Set();
    this.params = node.params.map((p) => (p.type === "AssignmentPattern" ? p.left : p));
    this.paramTypes = this.params.map((p) => (p.type === "ArrayPattern" ? listOf("f32", p.elements.length) : p.type === "Identifier" ? null : this.refuse("this parameter", p)));
    let lead = 0;
    for (; lead < body.length; lead++) {
      const casts = this.castsOf(body[lead]);
      if (!casts) break;
      for (const [b, t] of casts) { this.types.set(b, t); this.paramTypes[b.index] = t; }
      this.casts.add(body[lead]);
    }
    this.params.forEach((p, i) => { if (!this.paramTypes[i]) this.paramTypes[i] = this.paramType(p.binding); if (p.type === "Identifier") this.types.set(p.binding, this.paramTypes[i]); else p.elements.forEach((e) => e && this.types.set(e.binding, "f32")); });
    this.returned = [];
    this.live = this.reached(body.filter((s) => !this.casts.has(s)));
    for (let turn = 0, before = ""; ; turn++) {
      this.cache = new Map(); this.returned = [];
      for (const s of this.live) this.infer(s);
      const now = [...this.types].map(([b, t]) => b.name + t).join();
      if (now === before) break;
      before = now;
      if (turn > 40) this.refuse("types that do not settle", node);
    }
    for (const [b, t] of this.types) if (t === "lit") this.types.set(b, "cnt");
    this.cache = new Map();
    let returns = null, bits = this.returned.length !== 0;
    for (const e of this.returned) { const t = this.type(e); if (!this.isBits(e) && t !== "lit") bits = false; returns = join(returns, t, e); }
    if (returns === null) this.refuse("a function that answers nothing", node);
    if (isNumber(returns)) returns = bits && this.returned.some((e) => this.isBits(e)) ? (returns === "u32" ? "u32" : "i32") : "f32";
    this.returns = returns;
    const written_ = this.params.filter((p) => p.type === "Identifier" && this.isWritten(p.binding)), lines = [];
    const params = this.params.map((p, i) => { const n = p.type === "Identifier" ? (written_.includes(p) ? `${this.local(p.binding)}_in` : this.local(p.binding)) : `p${i}_in`; return `${n}: ${written(this.paramTypes[i])}`; });
    for (const p of written_) lines.push(`  var ${this.local(p.binding)} = ${this.local(p.binding)}_in;`);
    this.params.forEach((p, i) => { if (p.type === "ArrayPattern") p.elements.forEach((e, k) => e && lines.push(`  let ${this.local(e.binding)} = p${i}_in[${k}];`)); });
    for (const s of this.live) this.statement(s, "  ", lines);
    if (!this.live.some((s) => this.answers(s))) lines.push(`  return ${written(returns)}();`);
    return { name: this.name, returns, params: this.paramTypes, defaults: node.params.map((p) => (p.type === "AssignmentPattern" ? p.right : null)), code: `fn ${this.name}(${params.join(", ")}) -> ${written(returns)} {\n${lines.join("\n")}\n}`, helpers: this.helpers, constants: this.constants, calls: this.calls, runtime: this.runtime };
  }

  castsOf(s) {
    if (s.type !== "ExpressionStatement") return null;
    const list = s.expression.type === "SequenceExpression" ? s.expression.expressions : [s.expression], out = [];
    for (const e of list) {
      if (e.type !== "AssignmentExpression" || e.operator !== "=" || e.left.type !== "Identifier" || e.left.binding?.kind !== "param" || e.right.type !== "BinaryExpression") return null;
      const { left, right, operator } = e.right;
      if (left.type !== "Identifier" || left.binding !== e.left.binding || right.value !== 0 || !(operator === "|" || operator === ">>>")) return null;
      out.push([e.left.binding, operator === "|" ? "i32" : "u32"]);
    }
    return out;
  }

  paramType(b) {
    let most = 0, type = null;
    walk(this.node, (n) => {
      if (n.type === "MemberExpression" && n.object.type === "Identifier" && n.object.binding === b && n.computed) { const k = this.fold(n.property); most = Math.max(most, k && typeof k.value === "number" ? k.value + 1 : 2); }
      if (n.type === "CallExpression") n.arguments.forEach((a, i) => { if (a.type === "Identifier" && a.binding === b && !this.isDead(n)) { const f = this.callee(n); const t = f?.params[i]; if (t && !isNumber(t)) { type = type && wide(type) > wide(t) ? type : t; } } });
    });
    if (type && wide(type) >= most) return type;
    if (!most && this.within && b.refs.length && b.refs.every((r) => this.asBits(r))) return "i32";
    return most ? listOf("f32", Math.max(2, most)) : "f32";
  }

  asBits(r) {
    const u = r.up;
    if (u?.type === "BinaryExpression") return BITS.has(u.operator) || u.operator === ">>>";
    if (u?.type !== "CallExpression" || u.callee === r) return false;
    if (this.isDead(u)) return true;
    const m = this.native(u);
    if (m !== null) return m === "imul" || m === "clz32";
    const t = this.callee(u).params[u.arguments.indexOf(r)];
    return t === "i32" || t === "u32";
  }
  isWritten(b) { return b.writes.some((w) => { let n = w; while (n && n.type !== "ExpressionStatement") n = n.up; return !(n && this.casts.has(n)); }) || b.refs.some((r) => { let n = r; while (n.up?.type === "MemberExpression" && n.up.object === n) n = n.up; return n !== r && ((n.up?.type === "AssignmentExpression" && n.up.left === n) || (n.up?.type === "UpdateExpression")); }); }
  local(b) {
    let n = this.renamed.get(b);
    if (!n) { n = plain(b.name); if (n === this.name) n += "_"; this.renamed.set(b, n); }
    return n;
  }

  fold(n) {
    let r = this.constant.get(n);
    if (r !== undefined) return r;
    let own = false;
    walk(n, (m) => { if (own) return false; if (m.type === "Identifier" && m.binding && this.locals.has(m.binding)) own = true; });
    if (own) r = null;
    else {
      const changes = changing(n);
      if (changes) r = null; else { const t = this.translator.evaluator.try(() => this.translator.evaluator.expression(n, this.frame)); r = t.error ? null : { value: t.value }; if (t.error) this.why = t.error; }
    }
    this.constant.set(n, r);
    return r;
  }

  answers(s) {
    if (!s) return false;
    if (s.type === "ReturnStatement") return true;
    if (s.type === "BlockStatement") return s.body.some((x) => this.answers(x));
    if (s.type !== "IfStatement") return false;
    const c = this.fold(s.test);
    return c ? this.answers(c.value ? s.consequent : s.alternate) : this.answers(s.consequent) && this.answers(s.alternate);
  }
  reached(list) { const end = list.findIndex((s) => this.answers(s)); return end < 0 ? list : list.slice(0, end + 1); }

  isDead(n) {
    for (let u = n.up; n !== this.node && u; n = u, u = u.up) {
      if (u.type === "IfStatement" && n !== u.test) { const c = this.fold(u.test); if (c && n !== (c.value ? u.consequent : u.alternate)) return true; }
      if (u.type === "BlockStatement" && !this.reached(u.body).includes(n)) return true;
    }
    return false;
  }

  callee(call) {
    const c = call.callee;
    if (c.type === "MemberExpression" && c.object.type === "Identifier" && c.object.name === "Math" && !c.object.binding) return null;
    const f = this.fold(c);
    if (!f || typeof f.value !== "function") this.refuse(`a call of ${this.words(c)}, which is not known before the game runs${this.why ? ` (${this.why.message})` : ""}`, call);
    const made = this.translator.function(f.value);
    this.calls.add(made);
    return made;
  }
  words(n) { try { return this.translator.evaluator.sourceOf(n).slice(0, 60); } catch { return n.type; } }
  native(call) { const c = call.callee; return c.type === "MemberExpression" && c.object.type === "Identifier" && c.object.name === "Math" && !c.object.binding ? c.property.name : null; }

  valueType(v, node) {
    if (typeof v === "number") return Number.isInteger(v) && Math.abs(v) <= 4294967295 && !Object.is(v, -0) ? "lit" : "f32";
    if (typeof v === "boolean") return "bool";
    const typed = TYPED.find(([k]) => v instanceof k);
    if (typed) return `array<${typed[1]}, ${v.length}>`;
    if (Array.isArray(v) && v.length) { const of = v.map((e) => this.valueType(e, node)); const all = of.every((t) => isNumber(t)) ? "f32" : of.every((t) => t === of[0]) ? of[0] : this.refuse("a list of unlike things", node); return listOf(all, v.length); }
    return this.refuse(`a constant that is ${v === null ? "null" : typeof v}`, node);
  }
  valueText(v, t) {
    if (t === "bool") return String(v);
    if (typeof v === "number") return t === "u32" ? `${v >>> 0}u` : t === "f32" ? float(v) : int(v);
    const e = elementOf(t);
    return `${t}(${Array.from(v, (x) => this.valueText(x, e)).join(", ")})`;
  }

  buffer(n) {
    if (n.type !== "Identifier" || !n.binding || this.locals.has(n.binding)) return null;
    return this.translator.buffersOf(n, this.frame);
  }

  type(n) {
    let t = this.cache.get(n);
    if (t === undefined) { t = this.typeOf(n); this.cache.set(n, t); }
    return t;
  }
  typeOf(n) {
    if (n.type === "Identifier" && n.binding && this.locals.has(n.binding)) return this.types.get(n.binding) ?? null;
    const b = this.buffer(n); if (b) return `array<${b}, 0>`;
    const f = this.fold(n);
    if (f && typeof f.value !== "function" && f.value !== undefined && f.value !== null) return this.valueType(f.value, n);
    if (f && (f.value === undefined || f.value === null)) this.refuse("undefined or null as a number", n);
    switch (n.type) {
      case "Identifier": return this.runtimeNumber(n) ? "f32" : null;
      case "MemberExpression": { if (!n.computed) { if (n.property.name === "length") return "lit"; this.refuse(`the field ${n.property.name}`, n); } const o = this.type(n.object); if (!o) return null; if (!isVector(o) && !isArray(o)) this.refuse("an index into a number", n); return elementOf(o); }
      case "UnaryExpression": { if (n.operator === "!") return "bool"; if (n.operator === "~") return "i32"; if (n.operator !== "-" && n.operator !== "+") this.refuse(n.operator, n); const t = this.type(n.argument); return t === null ? null : t === "bool" ? "lit" : t === "u32" ? (n.operator === "+" ? "u32" : "f32") : t === "i32" ? "cnt" : t; }
      case "BinaryExpression": {
        if (COMPARES.has(n.operator)) return "bool";
        if (n.operator === ">>>") return "u32"; if (BITS.has(n.operator)) return "i32";
        if (!ARITHMETIC.has(n.operator)) this.refuse(n.operator, n);
        return this.arithmetic(n.operator, this.type(n.left), this.type(n.right), n);
      }
      case "LogicalExpression": { const a = this.type(n.left), b = this.type(n.right); return n.operator === "??" ? a : a === "bool" && b === "bool" ? "bool" : join(a, b, n); }
      case "ConditionalExpression": { const c = this.fold(n.test); if (c) return this.type(c.value ? n.consequent : n.alternate); return join(this.type(n.consequent), this.type(n.alternate), n); }
      case "ArrayExpression": { const of = n.elements.map((e) => (!e || e.type === "SpreadElement" ? this.refuse("a spread or a hole in a list", n) : this.type(e))); if (of.includes(null)) return null; const all = of.every((t) => isNumber(t) || t === "bool") ? "f32" : of.every((t) => t === of[0]) ? of[0] : this.refuse("a list of unlike things", n); return listOf(all, of.length); }
      case "SequenceExpression": return this.type(n.expressions.at(-1));
      case "CallExpression": {
        const m = this.native(n);
        if (m === null) return this.callee(n).returns;
        const args = n.arguments.map((a) => (a.type === "SpreadElement" ? this.refuse("a spread", a) : this.type(a)));
        if (m === "imul" || m === "clz32") return "i32";
        if (["abs", "min", "max", "floor", "ceil", "round", "trunc", "sign"].includes(m)) { if (args.includes(null)) return args.find((a) => a === "f32") ?? null; if (args.every((t) => INTS.has(t) || t === "bool")) return args.every((t) => t === "lit") ? "lit" : "cnt"; if (args.every((t) => t === "u32" || t === "lit")) return "u32"; }
        return "f32";
      }
      default: return this.refuse(n.type, n);
    }
  }
  arithmetic(op, a, b) {
    if (op === "/" || op === "**") return "f32";
    if (a === null || b === null) return a === "f32" || b === "f32" ? "f32" : null;
    if (a === "bool") a = "lit"; if (b === "bool") b = "lit";
    if (!isNumber(a) || !isNumber(b)) throw new Refused("arithmetic on a list");
    if (INTS.has(a) && INTS.has(b)) return "cnt";
    return op === "%" && isInt(a) && isInt(b) && a !== "cnt" && b !== "cnt" ? "u32" : "f32";
  }
  isBits(n) {
    if (n.type === "BinaryExpression") return n.operator === ">>>" || BITS.has(n.operator);
    if (n.type === "UnaryExpression") return n.operator === "~";
    if (n.type === "ConditionalExpression") return [n.consequent, n.alternate].every((e) => this.isBits(e) || this.type(e) === "lit") && [n.consequent, n.alternate].some((e) => this.isBits(e));
    if (n.type === "Identifier") return n.binding && this.locals.has(n.binding) && ["i32", "u32"].includes(this.types.get(n.binding));
    if (n.type === "CallExpression") { const m = this.native(n); return m === "imul" || m === "clz32" || (m === null && ["i32", "u32"].includes(this.callee(n).returns)); }
    return false;
  }
  runtimeNumber(n) {
    if (!n.binding || n.binding.scope !== this.translator.root?.scope) this.refuse(`${n.name}, which is not known before the game runs`, n);
    return true;
  }

  assignType(b, t, node) { if (t) this.types.set(b, join(this.types.get(b), t, node)); else if (!this.types.has(b)) this.types.set(b, null); }
  infer(n) {
    if (!n) return;
    switch (n.type) {
      case "BlockStatement": for (const s of this.reached(n.body)) this.infer(s); return;
      case "ExpressionStatement": this.inferWrites(n.expression); return;
      case "VariableDeclaration": for (const d of n.declarations) {
        if (d.id.type === "Identifier") { if (d.init) this.assignType(d.id.binding, this.type(d.init), d); }
        else if (d.id.type === "ArrayPattern") { const t = this.type(d.init); if (t) for (const e of d.id.elements) if (e) { if (e.type !== "Identifier") this.refuse("this pattern", e); this.assignType(e.binding, elementOf(t), e); } }
        else this.refuse("an object taken apart", d);
      } return;
      case "ReturnStatement": if (!n.argument) this.refuse("a return of nothing", n); this.returned.push(n.argument); this.type(n.argument); return;
      case "IfStatement": { const c = this.fold(n.test); if (c) return this.infer(c.value ? n.consequent : n.alternate); this.type(n.test); this.infer(n.consequent); this.infer(n.alternate); return; }
      case "ForStatement": if (n.init?.type === "VariableDeclaration") this.infer(n.init); else if (n.init) this.inferWrites(n.init); if (n.update) this.inferWrites(n.update); this.infer(n.body); return;
      case "WhileStatement": case "DoWhileStatement": this.infer(n.body); return;
      case "SwitchStatement": for (const c of n.cases) for (const s of c.consequent) this.infer(s); return;
      case "BreakStatement": case "ContinueStatement": if (n.label) this.refuse("a label", n); return;
      case "EmptyStatement": return;
      default: this.refuse(n.type, n);
    }
  }
  inferWrites(e) {
    switch (e.type) {
      case "SequenceExpression": for (const x of e.expressions) this.inferWrites(x); return;
      case "UpdateExpression": if (e.argument.type === "Identifier") this.assignType(e.argument.binding, "lit", e); return;
      case "AssignmentExpression": {
        if (e.left.type !== "Identifier") { if (e.left.type === "ArrayPattern") this.refuse("a list assigned to a pattern", e); return; }
        if (!this.locals.has(e.left.binding)) this.refuse(`a write to ${e.left.name}, which is not its own`, e);
        const right = this.type(e.right), op = e.operator.slice(0, -1);
        if (!op) return this.assignType(e.left.binding, right, e);
        if (!(ARITHMETIC.has(op) || BITS.has(op) || op === ">>>")) this.refuse(e.operator, e);
        const was = this.types.get(e.left.binding);
        this.assignType(e.left.binding, op === ">>>" ? "u32" : BITS.has(op) ? "i32" : isInt(was ?? "") && isInt(right ?? "") && op !== "/" && op !== "**" ? (was === "u32" ? "u32" : "cnt") : was === null || right === null ? right : this.arithmetic(op, was, right), e);
        return;
      }
      case "ConditionalExpression": this.inferWrites(e.consequent); this.inferWrites(e.alternate); return;
      case "LogicalExpression": this.inferWrites(e.right); return;
      default: this.refuse("a line that does nothing a shader can", e);
    }
  }

  convert(text, from, to) {
    from = written(from); to = written(to);
    if (from === to) return text;
    if (from === "bool") return to === "f32" ? `select(0.0, 1.0, ${text})` : to === "u32" ? `select(0u, 1u, ${text})` : `select(0, 1, ${text})`;
    if (to === "bool") return `(${text} != ${from === "f32" ? "0.0" : from === "u32" ? "0u" : "0"})`;
    if (to === "f32") return `f32(${text})`;
    if (from === "f32") { this.helpers.add("jsInt"); return to === "u32" ? `bitcast<u32>(jsInt(${text}))` : `jsInt(${text})`; }
    if (isInt(from) && isInt(to)) return `bitcast<${to}>(${text})`;
    if (isVector(from) && isVector(to) && wide(from) > wide(to)) return `(${text}).${"xyzw".slice(0, wide(to))}`;
    throw new Refused(`a ${from} where a ${to} stands`);
  }

  expr(n, want) {
    const t = this.type(n);
    if (t === null) this.refuse("a value of no known type", n);
    want = want ? written(want) : written(t);
    const f = this.fold(n);
    if (f && typeof f.value === "number") return this.valueText(want === "f32" ? f.value : want === "u32" ? f.value >>> 0 : want === "bool" ? !!f.value : f.value | 0, want);
    if (f && typeof f.value === "boolean") return want === "bool" ? String(f.value) : this.valueText(+f.value, want);
    if (f && typeof f.value === "object" && f.value !== null) return this.constantName(n, f.value, t);
    if ((want === "i32" || want === "u32") && n.type === "BinaryExpression" && ["+", "-", "*"].includes(n.operator) && isInt(this.type(n.left)) && isInt(this.type(n.right))) return `(${this.expr(n.left, want)} ${n.operator} ${this.expr(n.right, want)})`;
    if ((want === "i32" || want === "u32") && n.type === "UnaryExpression" && n.operator === "-" && isInt(this.type(n.argument))) return want === "i32" ? `(-${this.expr(n.argument, "i32")})` : `bitcast<u32>(-${this.expr(n.argument, "i32")})`;
    if (want === "bool" && t !== "bool") return this.convert(this.natural(n, t), t, "bool");
    return this.convert(this.natural(n, t, want), t, want);
  }
  constantName(n, value, t) {
    const text = this.valueText(value, t), base = n.type === "Identifier" ? n.name : n.type === "MemberExpression" && !n.computed ? n.property.name : "list", name = `${plain(base)}_${hash(text)}`;
    this.constants.set(name, `const ${name}: ${t} = ${text};`);
    return name;
  }
  index(n) { const f = this.fold(n); if (f) return String(f.value); const t = this.type(n); return t === "f32" ? `i32(${this.expr(n, "f32")})` : this.expr(n, t === "u32" ? "u32" : "i32"); }

  natural(n, t) {
    switch (n.type) {
      case "Identifier":
        if (n.binding && this.locals.has(n.binding)) return this.local(n.binding);
        { const b = this.buffer(n); if (b) return n.name; }
        this.runtimeNumber(n); if (!this.runtime.includes(n.name)) this.runtime.push(n.name); return `\u0001${n.name}\u0002`;
      case "MemberExpression": if (!n.computed && n.property.name === "length") return String(wide(this.type(n.object)) || this.refuse("the length of a buffer", n)); return `${this.natural_(n.object)}[${this.index(n.property)}]`;
      case "UnaryExpression":
        if (n.operator === "!") return `!${this.expr(n.argument, "bool")}`;
        if (n.operator === "~") return `(~${this.expr(n.argument, "i32")})`;
        return n.operator === "-" ? `(-${this.expr(n.argument, t)})` : this.expr(n.argument, t);
      case "BinaryExpression": return this.binary(n, t);
      case "LogicalExpression":
        if (n.operator === "??") return this.expr(n.left, t);
        if (t === "bool") return `(${this.expr(n.left, "bool")} ${n.operator} ${this.expr(n.right, "bool")})`;
        return n.operator === "&&" ? `select(${this.expr(n.left, t)}, ${this.expr(n.right, t)}, ${this.expr(n.left, "bool")})` : `select(${this.expr(n.right, t)}, ${this.expr(n.left, t)}, ${this.expr(n.left, "bool")})`;
      case "ConditionalExpression": { const c = this.fold(n.test); if (c) return this.expr(c.value ? n.consequent : n.alternate, t); if (isArray(t)) this.refuse("a choice between two long lists", n); return `select(${this.expr(n.alternate, t)}, ${this.expr(n.consequent, t)}, ${this.expr(n.test, "bool")})`; }
      case "ArrayExpression": { const e = elementOf(t); return `${t}(${n.elements.map((x) => this.expr(x, e)).join(", ")})`; }
      case "CallExpression": return this.call(n, t);
      default: return this.refuse(n.type, n);
    }
  }
  natural_(n) { const f = this.fold(n), t = this.type(n); if (this.buffer(n)) return n.name; return f ? this.constantName(n, f.value, t) : this.natural(n, t); }

  binary(n, t) {
    const { operator: op, left, right } = n;
    if (op === ">>>") return `(${this.expr(left, "u32")} >> ${this.shift(right)})`;
    if (op === "<<" || op === ">>") return `(${this.expr(left, "i32")} ${op} ${this.shift(right)})`;
    if (BITS.has(op)) { const zero = this.fold(right); if (op === "|" && zero?.value === 0) return this.expr(left, "i32"); return `(${this.expr(left, "i32")} ${op} ${this.expr(right, "i32")})`; }
    if (COMPARES.has(op)) {
      const o = op === "===" ? "==" : op === "!==" ? "!=" : op, nothing = [left, right].find((e) => { const f = this.fold(e); return f && (f.value === undefined || f.value === null); });
      if (nothing) return o === "==" ? "false" : "true";
      const a = this.type(left), b = this.type(right), at = a === "bool" && b === "bool" ? "bool" : join(a === "bool" ? "lit" : a, b === "bool" ? "lit" : b, n);
      if (!isNumber(at) && at !== "bool") this.refuse("two lists compared", n);
      if (at === "u32" && [left, right].some((e) => this.fold(e)?.value < 0)) return `(${this.expr(left, "f32")} ${o} ${this.expr(right, "f32")})`;
      return `(${this.expr(left, at)} ${o} ${this.expr(right, at)})`;
    }
    if (op === "**") return this.power(left, right);
    return `(${this.expr(left, t)} ${op} ${this.expr(right, t)})`;
  }
  shift(n) { const f = this.fold(n); if (f) return `${f.value & 31}u`; return `(${this.expr(n, "u32")} & 31u)`; }
  power(a, b) {
    const f = this.fold(b), x = this.expr(a, "f32");
    if (f && Number.isInteger(f.value)) {
      if (f.value === 1) return x;
      if (f.value === 0) return "1.0";
      const helper = f.value === 2 ? "jsSquare" : f.value === 3 ? "jsCube" : f.value % 2 === 0 ? "jsPowEven" : "jsPowOdd";
      this.helpers.add(helper);
      return f.value === 2 || f.value === 3 ? `${helper}(${x})` : `${helper}(${x}, ${float(f.value)})`;
    }
    return `pow(${x}, ${this.expr(b, "f32")})`;
  }

  call(n, t) {
    const m = this.native(n), args = n.arguments;
    if (m === null) {
      const f = this.callee(n);
      return `${f.name}(${f.params.map((p, i) => { if (args[i]) return this.expr(args[i], p); const d = f.defaults[i]; if (d?.type === "Literal" && typeof d.value === "number") return this.valueText(d.value, written(p)); return this.refuse(`a call of ${f.name} without its argument ${i + 1}`, n); }).join(", ")})`;
    }
    const x = (i, w = "f32") => (args[i] ? this.expr(args[i], w) : this.refuse(`Math.${m} without its argument ${i + 1}`, n));
    const all = (w) => args.map((a) => this.expr(a, w));
    switch (m) {
      case "imul": return `(${x(0, "i32")} * ${x(1, "i32")})`;
      case "clz32": return `i32(countLeadingZeros(${x(0, "u32")}))`;
      case "min": case "max": { const list = all(t); if (!list.length) this.refuse(`Math.${m} of nothing`, n); return list.reduceRight((b, a) => `${m}(${a}, ${b})`); }
      case "abs": case "sign": return t === "u32" ? x(0, t) : `${m}(${x(0, t)})`;
      case "floor": case "ceil": case "trunc": return t === "f32" ? `${m}(${x(0)})` : x(0, t);
      case "round": return t === "f32" ? `floor(${x(0)} + 0.5)` : x(0, t);
      case "fround": return x(0);
      case "sqrt": case "sin": case "cos": case "tan": case "asin": case "acos": case "atan": case "exp": case "log2": case "sinh": case "cosh": case "tanh": case "asinh": case "acosh": case "atanh": return `${m}(${x(0)})`;
      case "log": return `log(${x(0)})`;
      case "log10": return `(log(${x(0)}) * 0.4342944819032518)`;
      case "log1p": return `log(1.0 + ${x(0)})`;
      case "expm1": return `(exp(${x(0)}) - 1.0)`;
      case "cbrt": return `(sign(${x(0)}) * pow(abs(${x(0)}), 0.3333333333333333))`;
      case "atan2": return `atan2(${x(0)}, ${x(1)})`;
      case "pow": return this.power(args[0], args[1]);
      case "hypot": if (args.length === 1) return `abs(${x(0)})`; if (args.length > 4) this.refuse("Math.hypot of more than four", n); return `length(vec${args.length}f(${all("f32").join(", ")}))`;
      default: return this.refuse(`Math.${m}`, n);
    }
  }

  statement(n, pad, out) {
    switch (n.type) {
      case "EmptyStatement": return;
      case "BlockStatement": out.push(pad + "{"); for (const s of this.reached(n.body)) this.statement(s, pad + "  ", out); out.push(pad + "}"); return;
      case "VariableDeclaration": for (const d of n.declarations) this.declares(d, pad, out); return;
      case "ExpressionStatement": this.effect(n.expression, pad, out); return;
      case "ReturnStatement": out.push(`${pad}return ${this.expr(n.argument, this.returns)};`); return;
      case "BreakStatement": out.push(pad + "break;"); return;
      case "ContinueStatement": out.push(pad + "continue;"); return;
      case "IfStatement": {
        const c = this.fold(n.test);
        if (c) { const s = c.value ? n.consequent : n.alternate; if (s) this.statement(s.type === "BlockStatement" ? s : { type: "BlockStatement", body: [s] }, pad, out); return; }
        out.push(`${pad}if ${this.test(n.test)} {`); this.inner(n.consequent, pad, out);
        if (n.alternate) { out.push(pad + "} else {"); this.inner(n.alternate, pad, out); }
        out.push(pad + "}"); return;
      }
      case "WhileStatement": out.push(`${pad}while ${this.test(n.test)} {`); this.inner(n.body, pad, out); out.push(pad + "}"); return;
      case "DoWhileStatement": out.push(pad + "loop {"); this.inner(n.body, pad, out); out.push(`${pad}  continuing { break if !${this.test(n.test)}; }`); out.push(pad + "}"); return;
      case "ForStatement": {
        out.push(pad + "{"); const p = pad + "  ";
        if (n.init) this.statement(n.init.type === "VariableDeclaration" ? n.init : { type: "ExpressionStatement", expression: n.init }, p, out);
        out.push(p + "loop {"); if (n.test) out.push(`${p}  if !${this.test(n.test)} { break; }`);
        this.inner(n.body, p, out);
        if (n.update) { out.push(p + "  continuing {"); this.effect(n.update, p + "    ", out); out.push(p + "  }"); }
        out.push(p + "}"); out.push(pad + "}"); return;
      }
      case "SwitchStatement": return this.switch(n, pad, out);
      default: this.refuse(n.type, n);
    }
  }
  test(n) { const t = this.expr(n, "bool"); return t.startsWith("(") && t.endsWith(")") && balanced(t) ? t : `(${t})`; }
  inner(s, pad, out) { if (s.type === "BlockStatement") for (const x of this.reached(s.body)) this.statement(x, pad + "  ", out); else this.statement(s, pad + "  ", out); }
  switch(n, pad, out) {
    const name = `on_${this.renamed.size}_`, t = this.type(n.discriminant) === "f32" ? "f32" : "i32";
    out.push(pad + "{", `${pad}  let ${name} = ${this.expr(n.discriminant, t)};`);
    let tests = [], first = true, fallback = null;
    n.cases.forEach((c, i) => {
      if (c.test) tests.push(`${name} == ${this.expr(c.test, t)}`); else { fallback = c; if (i !== n.cases.length - 1) this.refuse("a default that is not last", c); }
      if (!c.consequent.length && i < n.cases.length - 1) return;
      const last = c.consequent.at(-1), body = last?.type === "BreakStatement" ? c.consequent.slice(0, -1) : c.consequent;
      if (last && !ends(c.consequent) && last.type !== "BreakStatement" && i < n.cases.length - 1) this.refuse("a case that runs on into the next", c);
      for (const s of body) walk(s, (x) => { if (/^(For|While|DoWhile)/.test(x.type)) return false; if (x.type === "BreakStatement") this.refuse("a break in the middle of a case", x); });
      out.push(c.test ? `${pad}  ${first ? "" : "} else "}if (${tests.join(" || ")}) {` : first ? `${pad}  {` : `${pad}  } else {`);
      for (const s of body) this.statement(s, pad + "    ", out);
      tests = []; first = false;
    });
    out.push(pad + "  }", pad + "}");
  }
  declares(d, pad, out) {
    if (d.id.type === "ArrayPattern") {
      const t = this.type(d.init), all = `${d.id.elements.filter(Boolean).map((e) => this.local(e.binding)).join("_") || "none"}_of`;
      out.push(`${pad}let ${all} = ${this.expr(d.init, t)};`);
      d.id.elements.forEach((e, i) => { if (e) this.declare(e.binding, this.convert(`${all}[${i}]`, elementOf(t), this.types.get(e.binding)), pad, out); });
      return;
    }
    const b = d.id.binding, t = this.types.get(b);
    if (!t) { if (b.refs.length === 0) return; this.refuse(`${b.name}, whose type is not known`, d); }
    this.declare(b, d.init ? this.expr(d.init, t) : null, pad, out);
  }
  declare(b, text, pad, out) {
    const t = written(this.types.get(b));
    out.push(this.isWritten(b) || text === null ? `${pad}var ${this.local(b)}: ${t}${text === null ? "" : ` = ${text}`};` : `${pad}let ${this.local(b)}: ${t} = ${text};`);
  }
  effect(e, pad, out) {
    switch (e.type) {
      case "SequenceExpression": for (const x of e.expressions) this.effect(x, pad, out); return;
      case "UpdateExpression": { const { place, t } = this.place(e.argument); out.push(`${pad}${place} = ${place} ${e.operator[0]} ${this.valueText(1, written(t))};`); return; }
      case "ConditionalExpression": out.push(`${pad}if ${this.test(e.test)} {`); this.effect(e.consequent, pad + "  ", out); out.push(pad + "} else {"); this.effect(e.alternate, pad + "  ", out); out.push(pad + "}"); return;
      case "LogicalExpression": if (e.operator === "??") this.refuse("??", e); out.push(`${pad}if ${e.operator === "&&" ? "" : "!"}${this.test(e.left)} {`); this.effect(e.right, pad + "  ", out); out.push(pad + "}"); return;
      case "AssignmentExpression": {
        const { place, t } = this.place(e.left);
        if (e.operator === "=") { out.push(`${pad}${place} = ${this.expr(e.right, t)};`); return; }
        const op = e.operator.slice(0, -1), whole = { type: "BinaryExpression", operator: op, left: e.left, right: e.right, start: e.start, end: e.end };
        out.push(`${pad}${place} = ${this.expr(whole, t)};`); return;
      }
      default: this.refuse("a line that does nothing a shader can", e);
    }
  }
  place(n) {
    if (n.type === "Identifier") { if (!this.locals.has(n.binding)) this.refuse(`a write to ${n.name}, which is not its own`, n); return { place: this.local(n.binding), t: this.types.get(n.binding) }; }
    if (n.type !== "MemberExpression" || !n.computed) this.refuse("a write to a field", n);
    let root = n; while (root.type === "MemberExpression") root = root.object;
    if (root.type !== "Identifier" || !this.locals.has(root.binding) || root.binding.kind === "param") this.refuse("a write into what is not its own", n);
    const o = this.type(n.object); return { place: `${n.object.type === "Identifier" ? this.local(n.object.binding) : this.place(n.object).place}[${this.index(n.property)}]`, t: elementOf(o) };
  }
}

const balanced = (t) => { let d = 0; for (let i = 0; i < t.length; i++) { if (t[i] === "(") d++; else if (t[i] === ")" && --d === 0) return i === t.length - 1; } return false; };
const inside = (scope, node) => { for (let s = scope; s; s = s.up) if (s.node === node) return true; return false; };
const ends = (body) => { const s = body.at(-1); return !!s && (s.type === "ReturnStatement" || (s.type === "BlockStatement" && ends(s.body)) || (s.type === "IfStatement" && !!s.alternate && ends([s.consequent]) && ends([s.alternate]))); };

function changing(n) {
  let found = null;
  walk(n, (m) => {
    if (found || m.type !== "Identifier" || !m.binding) return;
    const b = m.binding;
    b.changes ??= { is: b.kind !== "import" && b.kind !== "function" && changesLater(b) };
    if (b.changes.is) found = b;
  });
  return found;
}
function changesLater(b) {
  const later = (n) => { for (let s = n.scope ?? n.up?.scope; s; s = s.up) if (s.fn !== b.scope.fn) return true; return false; };
  if (b.writes.some(later)) return true;
  return b.refs.some((r) => { let n = r; while (n.up?.type === "MemberExpression" && n.up.object === n) n = n.up; if (n === r) return false; const u = n.up; return ((u?.type === "AssignmentExpression" && u.left === n) || u?.type === "UpdateExpression") && later(r); });
}

export function functionToWgsl(source, name, scope = {}) {
  const text = `const ${name} = (${source.replace(/^(async\s+)?(?!function\b|async\b|\(|[\w$]+\s*=>)([\w$]+)\s*\(/, "function $2(")});`, ast = parse(text, name), scopes = analyse(ast);
  const world = { module: () => ({ ast, text, scopes, exports: exportsOf(ast) }), resolve: () => null, hasExport: () => false, exportNames: () => new Set() };
  const evaluator = new Evaluator(world, outer(scope));
  const translator = new Translator(evaluator), module = evaluator.module(name);
  translator.root = { scope: scopes.top };
  return translator.text(module.frame.cells.get(scopes.top.names.get(name)), name).text;
}
function outer(scope) {
  const out = {};
  for (const [k, v] of Object.entries(scope)) {
    if (typeof v !== "function" && !(v && typeof v === "object" && typeof v.source === "string")) { out[k] = v; continue; }
    const of = typeof v === "function" ? { source: v.toString(), scope } : v;
    Object.defineProperty(out, k, { enumerable: true, configurable: true, get() {
      const text = `const ${k} = (${of.source});`, ast = parse(text, k), scopes = analyse(ast), world = { module: () => ({ ast, text, scopes, exports: exportsOf(ast) }) };
      const inner = new Evaluator(world, of.scope === scope ? out : outer(of.scope ?? {})), value = inner.module(k).frame.cells.get(scopes.top.names.get(k));
      Object.defineProperty(out, k, { enumerable: true, value });
      return value;
    } });
  }
  return out;
}
