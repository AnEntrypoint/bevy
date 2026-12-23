import { patternIds, walk, isFunction } from "./ast.mjs";

export class Unknown extends Error {}
const unknown = (what) => { throw new Unknown(what); };
const POISON = Symbol("unknown"), EMPTY = Symbol("undeclared");
const BREAK = { is: "break" }, CONTINUE = { is: "continue" };
const LIMIT = 4e6;

const SafeMath = Object.fromEntries(Object.getOwnPropertyNames(Math).filter((n) => n !== "random").map((n) => [n, Math[n]]));
const GLOBALS = {
  Math: SafeMath, Object, Array, Number, String, Boolean, JSON, Map, Set, WeakMap, WeakSet, Symbol, RegExp, BigInt, Error, TypeError, RangeError, Proxy, Reflect, Promise, Intl,
  Infinity, NaN, undefined, isNaN, isFinite, parseInt, parseFloat, encodeURIComponent, decodeURIComponent, encodeURI, decodeURI,
  ArrayBuffer, DataView, Uint8Array, Uint8ClampedArray, Uint16Array, Uint32Array, Int8Array, Int16Array, Int32Array, Float32Array, Float64Array, BigInt64Array, BigUint64Array, Iterator: globalThis.Iterator,
};
const REFUSED = new Set(["constructor", "__proto__", "__defineGetter__", "__defineSetter__"]);
const BINARY = {
  "+": (a, b) => a + b, "-": (a, b) => a - b, "*": (a, b) => a * b, "/": (a, b) => a / b, "%": (a, b) => a % b, "**": (a, b) => a ** b,
  "|": (a, b) => a | b, "&": (a, b) => a & b, "^": (a, b) => a ^ b, "<<": (a, b) => a << b, ">>": (a, b) => a >> b, ">>>": (a, b) => a >>> b,
  "==": (a, b) => a == b, "!=": (a, b) => a != b, "===": (a, b) => a === b, "!==": (a, b) => a !== b, "<": (a, b) => a < b, ">": (a, b) => a > b, "<=": (a, b) => a <= b, ">=": (a, b) => a >= b,
  in: (a, b) => a in b, instanceof: (a, b) => a instanceof b,
};

class Frame {
  constructor(up) { this.up = up; this.cells = new Map(); this.self = up?.self; }
  holder(b) { for (let f = this; f; f = f.up) if (f.cells.has(b)) return f; return null; }
}

export class Evaluator {
  constructor(world, more = null) { this.world = world; this.more = more; this.modules = new Map(); this.steps = 0; this.made = new Map(); }

  module(path) {
    let m = this.modules.get(path);
    if (m) return m;
    const source = this.world.module(path);
    m = { path, source, frame: new Frame(null), done: false, names: null };
    this.modules.set(path, m);
    const { ast, scopes } = source;
    TEXTS.set(ast, source.text);
    for (const b of scopes.bindings) if (b.scope === scopes.top) m.frame.cells.set(b, b.kind === "var" ? undefined : EMPTY);
    this.functions(ast.body, m.frame);
    const outer = this.steps;
    for (const s of ast.body) {
      this.steps = 0;
      try { this.statement(s.type === "ExportNamedDeclaration" && s.declaration ? s.declaration : s, m.frame); }
      catch (error) { this.poison(s, m.frame, error); }
    }
    this.steps = outer;
    m.done = true;
    return m;
  }

  poison(node, frame, error) {
    const spoil = (id) => { const b = id.binding, f = b && frame.holder(b); if (f && !(b.kind === "const" && !["object", "function"].includes(typeof f.cells.get(b)) && f.cells.get(b) !== EMPTY)) { f.cells.set(b, POISON); (frame.why ??= new Map()).set(b, error.message); } };
    const root = (n) => { while (n.type === "MemberExpression" || n.type === "ChainExpression" || n.type === "CallExpression") n = n.object ?? n.expression ?? n.callee; return n; };
    if (node.type === "ExportNamedDeclaration" || node.type === "ExportDefaultDeclaration") node = node.declaration ?? node;
    if (isFunction(node)) return;
    walk(node, (n) => {
      if (n.type === "VariableDeclarator") for (const id of patternIds(n.id)) { const f = id.binding && frame.holder(id.binding); if (f && f.cells.get(id.binding) === EMPTY) spoil(id); }
      if (n.type === "AssignmentExpression" || n.type === "UpdateExpression") { const t = n.left ?? n.argument; for (const id of t.type.endsWith("Pattern") ? patternIds(t) : [root(t)]) if (id.type === "Identifier") spoil(id); }
      if (n.type === "CallExpression" && n.callee.type === "MemberExpression") { const r = root(n.callee); if (r.type === "Identifier") spoil(r); }
      if (n.type === "CallExpression") for (const a of n.arguments) if (a.type === "Identifier") spoil(a);
    });
  }

  exported(path, name) {
    const m = this.module(path), e = m.source.exports.names.get(name);
    if (!e) {
      for (const star of m.source.exports.stars) { const to = this.world.resolve(star, path); if (to && this.world.hasExport(to, name)) return this.exported(to, name); }
      return undefined;
    }
    if (e.from !== undefined) { const to = this.world.resolve(e.from, path); if (!to) unknown(e.from); return e.imported === "*" ? this.namespace(to) : this.exported(to, e.imported); }
    if (e.value) return e.value.binding ? this.read(e.value.binding, m.frame) : isFunction(e.value) || e.value.type !== "Identifier" ? this.expression(e.value, m.frame) : this.expression(e.value, m.frame);
    return this.read(m.source.scopes.top.names.get(e.local), m.frame);
  }

  namespace(path) {
    const m = this.module(path);
    if (m.names) return m.names;
    const names = this.world.exportNames(path), self = this;
    return (m.names = new Proxy({}, {
      get: (_, k) => (typeof k === "string" && names.has(k) ? self.exported(path, k) : undefined),
      has: (_, k) => names.has(k), ownKeys: () => [...names],
      getOwnPropertyDescriptor: (_, k) => (names.has(k) ? { enumerable: true, configurable: true, value: self.exported(path, k) } : undefined),
    }));
  }

  read(b, frame) {
    const f = frame.holder(b);
    if (b.kind === "import") {
      const importer = f ? [...this.modules.values()].find((m) => m.frame === f) : null, to = importer && this.world.resolve(b.from, importer.path);
      if (!to) unknown(b.from);
      return b.imported === "*" ? this.namespace(to) : this.exported(to, b.imported);
    }
    if (!f) unknown(b.name);
    const v = f.cells.get(b);
    if (v === EMPTY || v === POISON) unknown(b.name);
    return v;
  }

  note(node, text) { if (text.startsWith("cdn/")) { const s = this.made.get(node); if (s) s.add(text); else this.made.set(node, new Set([text])); } return text; }

  tick() { if (++this.steps > LIMIT) unknown("a loop too long to read"); }

  functions(body, frame) {
    for (let s of body) {
      if (s.type === "ExportNamedDeclaration" || s.type === "ExportDefaultDeclaration") s = s.declaration;
      if (s?.type === "FunctionDeclaration" && s.id) frame.cells.set(s.id.binding, this.closure(s, frame));
    }
  }

  closure(node, frame) {
    if (node.async || node.generator) return () => unknown("an async function or a generator");
    const self = this, arrow = node.type === "ArrowFunctionExpression";
    const call = (that, args) => {
      self.tick();
      const f = new Frame(frame);
      if (!arrow) f.self = { value: that, args };
      if (node.type === "FunctionExpression" && node.id) f.cells.set(node.id.binding, made);
      node.params.forEach((p, i) => self.bind(p.type === "RestElement" ? p.argument : p, p.type === "RestElement" ? args.slice(i) : args[i], f));
      if (node.body.type !== "BlockStatement") return self.expression(node.body, f);
      const done = self.block(node.body.body, f);
      return done?.is === "return" ? done.value : undefined;
    };
    const made = arrow ? (...args) => call(undefined, args) : function (...args) { return call(this, args); };
    Object.defineProperty(made, "name", { value: node.id?.name ?? "" });
    Object.defineProperty(made, "length", { value: node.params.length });
    made.toString = () => self.sourceOf(node);
    SOURCES.set(made, { node, frame });
    return made;
  }

  sourceOf(node) { let n = node; while (n.up) n = n.up; const text = TEXTS.get(n); return text === undefined ? unknown("the text of a function") : text.slice(node.start, node.end); }

  bind(p, v, frame) {
    switch (p.type) {
      case "Identifier": frame.cells.set(p.binding, v); break;
      case "AssignmentPattern": this.bind(p.left, v === undefined ? this.expression(p.right, frame) : v, frame); break;
      case "ObjectPattern": this.object(p, v, (q, w) => this.bind(q, w, frame), frame); break;
      case "ArrayPattern": this.array(p, v, (q, w) => this.bind(q, w, frame)); break;
      default: unknown(p.type);
    }
  }
  object(p, v, to, frame) {
    const seen = new Set();
    for (const q of p.properties) {
      if (q.type === "RestElement") { to(q.argument, Object.fromEntries(Object.entries(v).filter(([k]) => !seen.has(k)))); continue; }
      const k = q.computed ? this.expression(q.key, frame) : q.key.name ?? q.key.value;
      seen.add(String(k)); to(q.value, v[k]);
    }
  }
  array(p, v, to) { const all = Array.isArray(v) ? v : [...v]; p.elements.forEach((e, i) => { if (e) to(e.type === "RestElement" ? e.argument : e, e.type === "RestElement" ? all.slice(i) : all[i]); }); }

  assign(p, v, frame) {
    switch (p.type) {
      case "Identifier": { const f = p.binding && frame.holder(p.binding); if (!f) unknown(p.name); f.cells.set(p.binding, v); break; }
      case "MemberExpression": { const o = this.expression(p.object, frame); if (o === null || o === undefined || Object.values(GLOBALS).includes(o)) unknown("a write to nothing"); o[this.key(p, frame)] = v; break; }
      case "AssignmentPattern": this.assign(p.left, v === undefined ? this.expression(p.right, frame) : v, frame); break;
      case "ObjectPattern": this.object(p, v, (q, w) => this.assign(q, w, frame), frame); break;
      case "ArrayPattern": this.array(p, v, (q, w) => this.assign(q, w, frame)); break;
      default: unknown(p.type);
    }
  }

  block(body, frame) {
    for (const s of body) for (const b of s.type === "VariableDeclaration" ? s.declarations.flatMap((d) => patternIds(d.id)) : []) if (!frame.cells.has(b.binding)) frame.cells.set(b.binding, s.kind === "var" ? undefined : EMPTY);
    this.functions(body, frame);
    for (const s of body) { const done = this.statement(s, frame); if (done) return done; }
    return undefined;
  }

  loop(s, label, turn) {
    for (;;) {
      this.tick();
      const done = turn();
      if (done === true) return undefined;
      if (!done) continue;
      if (done.is === "break") return done.label && done.label !== label ? done : undefined;
      if (done.is === "continue") { if (done.label && done.label !== label) return done; continue; }
      return done;
    }
  }

  statement(s, frame, label) {
    this.tick();
    switch (s.type) {
      case "ExpressionStatement": this.expression(s.expression, frame); return undefined;
      case "VariableDeclaration": for (const d of s.declarations) { if (d.init || s.kind !== "var") { const v = d.init ? this.expression(d.init, frame) : undefined; for (const id of patternIds(d.id)) if (!frame.holder(id.binding)) frame.cells.set(id.binding, EMPTY); this.declare(d.id, v, frame); } } return undefined;
      case "FunctionDeclaration": case "EmptyStatement": case "ImportDeclaration": case "ExportNamedDeclaration": case "ExportAllDeclaration": case "ExportDefaultDeclaration": return undefined;
      case "ReturnStatement": return { is: "return", value: s.argument ? this.expression(s.argument, frame) : undefined };
      case "BlockStatement": return this.block(s.body, new Frame(frame));
      case "IfStatement": return this.expression(s.test, frame) ? this.statement(s.consequent, frame) : s.alternate ? this.statement(s.alternate, frame) : undefined;
      case "BreakStatement": return s.label ? { is: "break", label: s.label.name } : BREAK;
      case "ContinueStatement": return s.label ? { is: "continue", label: s.label.name } : CONTINUE;
      case "LabeledStatement": { const done = this.statement(s.body, frame, s.label.name); return done?.is === "break" && done.label === s.label.name ? undefined : done; }
      case "WhileStatement": return this.loop(s, label, () => (this.expression(s.test, frame) ? this.statement(s.body, frame) : true));
      case "DoWhileStatement": { let first = true; return this.loop(s, label, () => (first || this.expression(s.test, frame) ? ((first = false), this.statement(s.body, frame)) : true)); }
      case "ForStatement": {
        let f = new Frame(frame), begun = false;
        if (s.init) s.init.type === "VariableDeclaration" ? this.statement(s.init, f) : this.expression(s.init, f);
        return this.loop(s, label, () => {
          if (begun) { const next = new Frame(frame); for (const [k, v] of f.cells) next.cells.set(k, v); f = next; if (s.update) this.expression(s.update, f); }
          begun = true;
          return s.test && !this.expression(s.test, f) ? true : this.statement(s.body, f);
        });
      }
      case "ForOfStatement": case "ForInStatement": {
        const of = this.expression(s.right, frame), it = (s.type === "ForInStatement" ? Object.keys(of ?? {}) : of)[Symbol.iterator]();
        return this.loop(s, label, () => {
          const n = it.next(); if (n.done) return true;
          const f = new Frame(frame);
          if (s.left.type === "VariableDeclaration") this.bind(s.left.declarations[0].id, n.value, f); else this.assign(s.left, n.value, f);
          return this.statement(s.body, f);
        });
      }
      case "SwitchStatement": {
        const v = this.expression(s.discriminant, frame), f = new Frame(frame); let on = s.cases.findIndex((c) => c.test && this.expression(c.test, f) === v); if (on < 0) on = s.cases.findIndex((c) => !c.test);
        for (let i = on; i >= 0 && i < s.cases.length; i++) { const done = this.block(s.cases[i].consequent, f); if (done) return done.is === "break" && !done.label ? undefined : done; }
        return undefined;
      }
      case "TryStatement":
        try { return this.block(s.block.body, new Frame(frame)); }
        catch (e) { if (e instanceof Unknown || !s.handler) throw e; const f = new Frame(frame); if (s.handler.param) this.bind(s.handler.param, e, f); return this.block(s.handler.body.body, f); }
        finally { if (s.finalizer) this.block(s.finalizer.body, new Frame(frame)); }
      case "ThrowStatement": throw this.expression(s.argument, frame);
      default: return unknown(s.type);
    }
  }

  declare(p, v, frame) {
    if (p.type === "Identifier") { frame.holder(p.binding).cells.set(p.binding, v); return; }
    const inner = new Frame(frame); this.bind(p, v, inner); for (const [b, w] of inner.cells) frame.holder(b).cells.set(b, w);
  }

  key(n, frame) { const k = n.computed ? this.expression(n.property, frame) : n.property.name ?? unknown("a private name"); if (REFUSED.has(k)) unknown(k); return typeof k === "symbol" ? k : typeof k === "number" ? k : String(k); }

  expression(n, frame) {
    this.tick();
    switch (n.type) {
      case "Literal": return n.regex ? new RegExp(n.regex.pattern, n.regex.flags) : n.value;
      case "TemplateLiteral": { let out = n.quasis[0].value.cooked; n.expressions.forEach((e, i) => { const v = this.expression(e, frame); if (typeof v === "symbol") unknown("a symbol"); out += v + n.quasis[i + 1].value.cooked; }); return this.note(n, out); }
      case "TaggedTemplateExpression": { const f = this.expression(n.tag, frame), text = n.quasi.quasis.map((q) => q.value.cooked); text.raw = n.quasi.quasis.map((q) => q.value.raw); return f(text, ...n.quasi.expressions.map((e) => this.expression(e, frame))); }
      case "Identifier": if (n.binding) return this.read(n.binding, frame); if (this.more && Object.hasOwn(this.more, n.name)) return this.more[n.name]; if (Object.hasOwn(GLOBALS, n.name)) return GLOBALS[n.name]; return unknown(n.name);
      case "ThisExpression": return frame.self ? frame.self.value : undefined;
      case "ArrayExpression": { const out = []; for (const e of n.elements) { if (!e) out.length++; else if (e.type === "SpreadElement") out.push(...this.expression(e.argument, frame)); else out.push(this.expression(e, frame)); } return out; }
      case "ObjectExpression": {
        const out = {};
        for (const p of n.properties) {
          if (p.type === "SpreadElement") { Object.assign(out, this.expression(p.argument, frame)); continue; }
          const k = p.computed ? this.expression(p.key, frame) : p.key.name ?? p.key.value;
          if (p.kind === "init") { if (k === "__proto__") Object.setPrototypeOf(out, this.expression(p.value, frame)); else out[k] = this.expression(p.value, frame); }
          else Object.defineProperty(out, k, { [p.kind]: this.closure(p.value, frame), enumerable: true, configurable: true });
        }
        return out;
      }
      case "FunctionExpression": case "ArrowFunctionExpression": return this.closure(n, frame);
      case "SequenceExpression": { let v; for (const e of n.expressions) v = this.expression(e, frame); return v; }
      case "ConditionalExpression": return this.expression(this.expression(n.test, frame) ? n.consequent : n.alternate, frame);
      case "LogicalExpression": { const a = this.expression(n.left, frame); return n.operator === "&&" ? a && this.expression(n.right, frame) : n.operator === "||" ? a || this.expression(n.right, frame) : a ?? this.expression(n.right, frame); }
      case "BinaryExpression": { const v = BINARY[n.operator](this.expression(n.left, frame), this.expression(n.right, frame)); return typeof v === "string" ? this.note(n, v) : v; }
      case "UnaryExpression": {
        if (n.operator === "typeof" && n.argument.type === "Identifier" && !n.argument.binding && !Object.hasOwn(GLOBALS, n.argument.name)) return unknown(n.argument.name);
        if (n.operator === "delete") { const o = this.expression(n.argument.object, frame); return delete o[this.key(n.argument, frame)]; }
        const v = this.expression(n.argument, frame);
        switch (n.operator) { case "-": return -v; case "+": return +v; case "!": return !v; case "~": return ~v; case "typeof": return typeof v; case "void": return undefined; }
        return unknown(n.operator);
      }
      case "AssignmentExpression": {
        if (n.operator === "=") { const v = this.expression(n.right, frame); this.assign(n.left, v, frame); return v; }
        const was = this.expression(n.left, frame), op = n.operator.slice(0, -1);
        if (op === "&&" ? !was : op === "||" ? was : op === "??" ? was !== null && was !== undefined : false) return was;
        const v = BINARY[op] ? BINARY[op](was, this.expression(n.right, frame)) : this.expression(n.right, frame); this.assign(n.left, v, frame); return v;
      }
      case "UpdateExpression": { const was = this.expression(n.argument, frame), v = n.operator === "++" ? was + 1 : was - 1; this.assign(n.argument, v, frame); return n.prefix ? v : was; }
      case "ChainExpression": { try { return this.expression(n.expression, frame); } catch (e) { if (e === SHORT) return undefined; throw e; } }
      case "MemberExpression": {
        const o = this.expression(n.object, frame);
        if (o === null || o === undefined) { if (n.optional) throw SHORT; unknown("a field of nothing"); }
        return o[this.key(n, frame)];
      }
      case "CallExpression": {
        const c = n.callee; let that, f;
        if (c.type === "MemberExpression") { that = this.expression(c.object, frame); if (that === null || that === undefined) { if (c.optional) throw SHORT; unknown("a call on nothing"); } f = that[this.key(c, frame)]; }
        else f = this.expression(c, frame);
        if (f === undefined || f === null) { if (n.optional) throw SHORT; }
        if (typeof f !== "function") unknown("a call of what is no function");
        if (f === Function || f === Function.prototype.constructor) unknown("made code");
        return f.apply(that, this.args(n.arguments, frame));
      }
      case "NewExpression": { const f = this.expression(n.callee, frame); if (typeof f !== "function" || f === Function || f === Promise) unknown("new"); return new f(...this.args(n.arguments, frame)); }
      default: return unknown(n.type);
    }
  }
  args(list, frame) { const out = []; for (const a of list) if (a.type === "SpreadElement") out.push(...this.expression(a.argument, frame)); else out.push(this.expression(a, frame)); return out; }

  try(fn) { const was = this.steps; this.steps = 0; try { return { value: fn() }; } catch (error) { return { error }; } finally { this.steps = was; } }
}
const SHORT = Symbol("short");
const SOURCES = new WeakMap(), TEXTS = new WeakMap();
export const sourceOfFunction = (f) => SOURCES.get(f);
