import { children, isFunction, patternIds, walk } from "./ast.mjs";

export const DEVICE = new Set(["me", "pointer", "pointers", "canvas", "mainCamera", "pad", "storage"]);
export const THINGS = new Set(["having", "changed", "gone", "near", "intersecting", "crossed"]);
const KEEPS_THINGS = new Set(["filter", "slice", "sort", "toSorted", "reverse", "toReversed", "concat"]);
const PLAIN_METHODS = new Set(("push pop shift unshift splice slice concat join reverse sort toSorted toReversed fill indexOf lastIndexOf includes at flat copyWithin subarray keys values entries set get has add clear next " +
  "charCodeAt codePointAt charAt split replace replaceAll trim trimStart trimEnd startsWith endsWith toLowerCase toUpperCase padStart padEnd match matchAll test exec repeat toFixed toString localeCompare normalize substring substr toPrecision " +
  "forEach map filter find findIndex findLast findLastIndex some every reduce reduceRight flatMap " +
  "writeBuffer decode encode getContext fillRect beginPath moveTo lineTo arc stroke save restore translate rotate scale fillText measureText getImageData putImageData drawImage createLinearGradient addColorStop clearRect closePath bezierCurveTo quadraticCurveTo setTransform createPattern createRadialGradient createImageData").split(" "));
const PLAIN_GLOBALS = new Set("Math Number String Boolean Object Array JSON Symbol BigInt Reflect Promise Intl parseInt parseFloat isNaN isFinite having changed gone near intersecting crossed typed worldPosition groupOf hasAuthority Date atob btoa performance console queueMicrotask structuredClone encodeURIComponent decodeURIComponent".split(" "));
const JUMPS = new Set(["ReturnStatement", "BreakStatement", "ContinueStatement", "ThrowStatement"]);
const LOOPS = new Set(["ForStatement", "ForInStatement", "ForOfStatement", "WhileStatement", "DoWhileStatement"]);

export const staticName = (n) => (n.type !== "MemberExpression" ? null : !n.computed ? n.property.name ?? null : n.property.type === "Literal" ? String(n.property.value) : null);
const bare = (n) => { while (n.type === "ChainExpression" || n.type === "ParenthesizedExpression") n = n.expression; return n; };
const rootOf = (n) => { n = bare(n); while (n.type === "MemberExpression") n = bare(n.object); return n; };

export class Rules {
  constructor(world, paths, properties, types) {
    this.world = world; this.paths = paths;
    this.names = new Set(Object.keys(properties)); this.fields = new Set(); this.inputs = new Map();
    this.tainted = new Set(); this.members = new Map(); this.returns = new Set(); this.plainly = new Set(); this.inside = new Map(); this.here = null; this.effects = new Set(); this.defs = new Map(); this.moves = false;
    for (const name of this.names) { const parts = name.split("/"); if (parts.length === 2) this.names.add(parts[1]); }
    const inputTypes = new Map(Object.entries(types).filter(([, t]) => t.input).map(([k, t]) => [k, new Set(Object.keys(t.fields))]));
    for (const [name, p] of Object.entries(properties)) {
      const schema = p.schema, last = name.split("/").at(-1);
      const see = (key, of) => { const is = typeof of === "string" ? of.replace(/\[.*$/, "") : of?.is, parts = inputTypes.get(is); this.fields.add(key); if (parts) this.inputs.set(key, new Set([...(this.inputs.get(key) ?? []), ...parts])); const own = types[is]; if (own) for (const k of Object.keys(own.fields)) this.fields.add(k); if (/^(vec|quat)/.test(is ?? "")) for (const k of "xyzw") this.fields.add(k); };
      if (schema && typeof schema === "object" && !Array.isArray(schema) && !("is" in schema && Object.keys(schema).every((k) => ["is", "starts", "min", "max"].includes(k)))) for (const [k, t] of Object.entries(schema)) see(k, t); else see(last, schema);
    }
    for (const k of ["x", "y", "z", "l", "c", "h", "space"]) this.fields.add(k);
  }

  def(path, b) {
    let d = this.defs.get(b);
    if (d === undefined) {
      const to = b.kind === "import" ? this.world.binding(path, b) : { path, binding: b };
      d = to?.binding ? { path: to.path, binding: to.binding } : to?.node ? { path: to.path, node: to.node } : null;
      this.defs.set(b, d);
    }
    return d;
  }
  functionOf(path, n) {
    n = bare(n);
    if (isFunction(n)) return n;
    if (n.type === "MemberExpression" && n.object.type === "Identifier" && n.object.binding?.kind === "import" && n.object.binding.imported === "*") {
      const to = this.world.resolve(n.object.binding.from, path), d = to && staticName(n) && this.world.definition(to, staticName(n));
      return d?.binding ? this.madeOf(d.binding) : d?.node && isFunction(d.node) ? d.node : null;
    }
    if (n.type !== "Identifier" || !n.binding) return null;
    const d = this.def(path, n.binding);
    return d?.binding ? this.madeOf(d.binding) : d?.node && isFunction(d.node) ? d.node : null;
  }
  madeOf(b) { if (b.kind === "function") return b.node; const init = b.declarator?.init; return b.kind === "const" && b.declarator.id.type === "Identifier" && init && isFunction(init) ? init : null; }

  mark(set, what) { if (!set.has(what)) { set.add(what); this.moves = true; } }
  isShared(b) { return b.scope.up === null && b.kind !== "import"; }
  own(b) { let s = this.inside.get(this.here); if (!s) this.inside.set(this.here, (s = new Set())); this.mark(s, b); }
  markValue(b, plainly) {
    if (!b) return;
    if (!this.isShared(b)) { this.mark(this.tainted, b); if (plainly) this.mark(this.plainly, b); return; }
    if (plainly || this.here?.type === "Program") { this.mark(this.tainted, b); this.mark(this.plainly, b); } else this.own(b);
  }
  markMember(b, name, plainly) { if (this.isShared(b) && !plainly) return this.own(b); let s = this.members.get(b); if (!s) this.members.set(b, (s = new Set())); this.mark(s, name); if (plainly) { let p = this.members.get(s); if (!p) this.members.set(s, (p = new Set())); this.mark(p, name); } return undefined; }
  isTainted(b, strict) {
    if (strict) return this.plainly.has(b) && !this.isShared(b);
    if (this.tainted.has(b)) return true;
    for (let f = this.here; f; f = f.up) if (this.inside.get(f)?.has(b)) return true;
    return false;
  }

  taint(n, path, strict = false) {
    if (!n) return false;
    switch (n.type) {
      case "Literal": case "FunctionExpression": case "ArrowFunctionExpression": case "FunctionDeclaration": case "ClassExpression": case "ThisExpression": case "MetaProperty": return false;
      case "Identifier": { if (!n.binding) return DEVICE.has(n.name); const d = this.def(path, n.binding); return this.isTainted(n.binding, strict) || (d?.binding && d.binding !== n.binding ? this.isTainted(d.binding, strict) : false); }
      case "MemberExpression": {
        const name = staticName(n), of = bare(n.object);
        if (name && of.type === "MemberExpression") { const f = staticName(of), parts = f && this.inputs.get(f.split("/").at(-1)); if (parts?.has(name)) return true; }
        if (of.type === "Identifier" && of.binding) {
          const d = this.def(path, of.binding)?.binding ?? of.binding, held = this.members.get(d);
          if (name && held?.has(name) && (!strict || (!this.isShared(d) && this.members.get(held)?.has(name)))) return true;
          if (name && this.inputs.get(of.name)?.has(name) && this.isInputAlias(d)) return true;
        }
        return this.taint(n.object, path, strict) || (n.computed && this.taint(n.property, path, strict));
      }
      case "CallExpression": case "NewExpression": {
        const f = this.functionOf(path, n.callee);
        if (f && (strict ? this.plainly : this.returns).has(f)) return true;
        if (n.callee.type === "MemberExpression" && this.taint(n.callee, path, strict)) return true;
        return n.arguments.some((a) => (isFunction(a) ? (strict ? this.plainly : this.returns).has(a) : this.taint(a, path, strict)));
      }
      case "Property": return (n.computed && this.taint(n.key, path, strict)) || this.taint(n.value, path, strict);
      default: for (const c of children(n)) if (this.taint(c, path, strict)) return true; return false;
    }
  }
  isInputAlias(b) {
    if (b.declarator?.id.type === "ObjectPattern") return true;
    const init = b.declarator?.init && bare(b.declarator.init), name = init && init.type === "MemberExpression" && staticName(init);
    return !!name && this.inputs.has(name.split("/").at(-1));
  }

  plain(b, deep = 0) {
    if (b.plain !== undefined) return b.plain;
    b.plain = false;
    const made = (n) => { n = n && bare(n); return !!n && (n.type === "ArrayExpression" || n.type === "ObjectExpression" || n.type === "NewExpression" || (n.type === "Identifier" && !!n.binding && deep < 4 && this.plain(n.binding, deep + 1)) || (n.type === "CallExpression" && n.callee.type === "MemberExpression" && ["Array", "Object", "Float32Array", "Float64Array", "Uint32Array", "Int32Array", "Uint8Array"].includes(n.callee.object.name))); };
    if (b.declarator?.id.type === "Identifier" && ["const", "let", "var"].includes(b.kind)) b.plain = made(b.declarator.init) && b.writes.every((w) => w.up?.type === "AssignmentExpression" && w.up.operator === "=" && made(w.up.right));
    return b.plain;
  }

  mayThing(n) {
    n = bare(n);
    if (n.type !== "MemberExpression") return false;
    const root = rootOf(n), names = [];
    for (let m = n; m.type === "MemberExpression"; m = bare(m.object)) names.push(staticName(m));
    if (root.type === "ThisExpression") return false;
    const direct = root.type === "Identifier" && root.binding && this.plain(root.binding), property = names.some((x) => x && (this.names.has(x) || x.includes("/")));
    if (direct && names.length < 3) return false;
    if (property) return true;
    if (names[0]) return this.fields.has(names[0]);
    const init = root.type === "Identifier" && root.binding?.declarator?.init && bare(root.binding.declarator.init);
    return !!init && init.type === "MemberExpression" && this.names.has(staticName(init)?.split("/").at(-1));
  }

  acts(n, path) {
    if (!n || isFunction(n)) return false;
    switch (n.type) {
      case "AssignmentExpression": if (n.left.type === "MemberExpression" && this.mayThing(n.left)) return true; break;
      case "UpdateExpression": if (this.mayThing(n.argument)) return true; break;
      case "UnaryExpression": if (n.operator === "delete") return true; break;
      case "CallExpression": {
        const c = bare(n.callee), f = this.functionOf(path, c);
        if (f) { if (this.effects.has(f)) return true; }
        else if (c.type === "Identifier") { if (c.binding || !PLAIN_GLOBALS.has(c.name)) return true; }
        else if (c.type === "MemberExpression") {
          const root = rootOf(c), name = staticName(c);
          if (!(root.type === "Identifier" && !root.binding && PLAIN_GLOBALS.has(root.name)) && !(name && PLAIN_METHODS.has(name))) return true;
        } else return true;
        if (n.arguments.some((a) => (isFunction(a) ? this.effects.has(a) : a.type === "Identifier" && this.functionOf(path, a) && this.effects.has(this.functionOf(path, a))))) return true;
        break;
      }
      case "NewExpression": if (n.callee.type !== "Identifier" || n.callee.binding) return true; break;
      case "AwaitExpression": case "YieldExpression": case "TaggedTemplateExpression": return true;
    }
    return children(n).some((c) => this.acts(c, path));
  }

  things(n, path, deep = 0) {
    n = n && bare(n);
    if (!n) return false;
    if (n.type === "CallExpression") {
      if (n.callee.type === "Identifier" && !n.callee.binding) return THINGS.has(n.callee.name) || n.callee.name === "withAuthority";
      return n.callee.type === "MemberExpression" && KEEPS_THINGS.has(staticName(n.callee)) && this.things(n.callee.object, path, deep);
    }
    if (n.type === "ArrayExpression") return n.elements.length === 1 && n.elements[0]?.type === "SpreadElement" && this.things(n.elements[0].argument, path, deep);
    if (n.type !== "Identifier" || !n.binding || deep > 3) return false;
    const d = this.def(path, n.binding), b = d?.binding;
    return b?.kind === "const" && b.declarator.id.type === "Identifier" && this.things(b.declarator.init, d.path, deep + 1);
  }

  isLeft(loop) {
    const label = loop.up?.type === "LabeledStatement" ? loop.up.label.name : null;
    const seek = (n, open) => {
      if (isFunction(n)) return false;
      if (n.type === "BreakStatement") return n.label ? n.label.name === label : open;
      return children(n).some((c) => seek(c, open && !LOOPS.has(n.type) && n.type !== "SwitchStatement"));
    };
    return seek(loop.body, true);
  }
  isWithin(loop, path) { for (let n = loop, up = n.up; up && !isFunction(n); n = up, up = n.up) if (up.type === "ForOfStatement" && !up.await && up.body === n && this.things(up.right, path)) return true; return false; }
  keepsRule(loop, path) {
    if (loop.type !== "ForOfStatement" || loop.await || !this.things(loop.right, path) || !this.isLeft(loop)) return false;
    if (this.isWithin(loop, path)) return false;
    for (let n = loop, up = n.up; up && !isFunction(n); n = up, up = n.up) {
      const list = up.type === "SwitchCase" ? up.consequent : Array.isArray(up.body) ? up.body : null;
      if (list && list.slice(list.indexOf(n) + 1).some((s) => this.acts(s, path))) return true;
      if (LOOPS.has(up.type) && this.acts(up.body, path)) return true;
      if (up.type === "SwitchStatement" && up.cases.slice(up.cases.indexOf(n) + 1).some((c) => this.acts(c, path))) return true;
      if (up.type === "TryStatement" && up.finalizer && up.finalizer !== n && this.acts(up.finalizer, path)) return true;
    }
    return false;
  }

  settle() {
    const units = [];
    for (const path of this.paths) { const { ast } = this.world.module(path); units.push([path, ast]); walk(ast, (n) => { if (isFunction(n)) units.push([path, n]); }); }
    this.units = units;
    let turns = 0;
    do {
      this.moves = false;
      for (const [path, fn] of units) {
        this.here = fn;
        const body = fn.type === "Program" ? fn.body : fn.body.type === "BlockStatement" ? fn.body.body : null;
        if (body) this.list(body, false, path, fn); else { this.expression(fn.body, false, path); this.answers(fn, fn.body, false, path); }
      }
      if (++turns > 60) throw new Error("the rules of who runs a line do not settle");
    } while (this.moves);
    do {
      this.moves = false;
      for (const [path, fn] of units) if ((this.here = fn).type !== "Program" && !this.effects.has(fn) && (children(fn.body).some((c) => this.acts(c, path)) || this.acts(fn.body, path))) this.mark(this.effects, fn);
    } while (this.moves);
    return turns;
  }

  answers(fn, n, on, path) { if (!on && !this.taint(n, path)) return; this.mark(this.returns, fn); if (n && this.taint(n, path, true)) this.mark(this.plainly, fn); }

  expression(n, on, path) {
    if (!n || isFunction(n)) return;
    const base = (m) => { const r = bare(m); return r.type === "Identifier" && r.binding ? this.def(path, r.binding)?.binding ?? r.binding : null; };
    if (n.type === "AssignmentExpression") {
      const is = on || this.taint(n.right, path);
      if (is) {
        const plainly = this.taint(n.right, path, true);
        if (n.left.type === "MemberExpression") { const b = base(n.left.object), name = staticName(n.left); if (b) { if (name) this.markMember(b, name, plainly); else if (b.kind !== "param") this.markValue(b, plainly); } }
        else for (const id of patternIds(n.left)) this.markValue(id.binding, plainly);
      }
    } else if (n.type === "UpdateExpression" && on && n.argument.type === "Identifier" && n.argument.binding) this.markValue(n.argument.binding, false);
    else if (n.type === "CallExpression" && n.callee.type === "MemberExpression" && ["push", "unshift", "add", "set"].includes(staticName(n.callee)) && (on || n.arguments.some((a) => this.taint(a, path)))) { const b = base(n.callee.object); if (b && b.kind !== "param") this.markValue(b, n.arguments.some((a) => this.taint(a, path, true))); }
    const gated = n.type === "LogicalExpression" || n.type === "ConditionalExpression";
    if (gated && !on && this.taint(n.type === "LogicalExpression" ? n.left : n.test, path)) { for (const c of children(n)) this.expression(c, true, path); return; }
    for (const c of children(n)) this.expression(c, on, path);
  }

  declare(d, on, path) {
    if (!d.init) return;
    this.expression(d.init, on, path);
    if (!on && d.id.type === "Identifier" && d.init.type === "ObjectExpression") {
      for (const p of d.init.properties) { if (p.type === "SpreadElement" ? this.taint(p, path) : p.computed && this.taint(p.value, path)) this.markValue(d.id.binding, true); else if (p.type !== "SpreadElement" && this.taint(p.value, path)) this.markMember(d.id.binding, String(p.key.name ?? p.key.value), this.taint(p.value, path, true)); }
      return;
    }
    if (on && d.init.type !== "ObjectExpression" ? true : this.taint(d.init, path)) for (const id of patternIds(d.id)) this.markValue(id.binding, this.taint(d.init, path, true));
  }

  list(body, on, path, fn) {
    let jumps = null;
    for (const s of body) { const out = this.statement(s, on || jumps !== null, path, fn); if (out) jumps = new Set([...(jumps ?? []), ...out]); }
    return jumps;
  }

  statement(s, on, path, fn) {
    if (!s) return null;
    switch (s.type) {
      case "ExpressionStatement": this.expression(s.expression, on, path); return null;
      case "VariableDeclaration": for (const d of s.declarations) this.declare(d, on, path); return null;
      case "ExportNamedDeclaration": case "ExportDefaultDeclaration": return s.declaration && !isFunction(s.declaration) && s.declaration.type !== "ClassDeclaration" ? s.declaration.type === "VariableDeclaration" ? this.statement(s.declaration, on, path, fn) : (this.expression(s.declaration, on, path), null) : null;
      case "ReturnStatement": this.expression(s.argument, on, path); this.answers(fn, s.argument, on, path); return on ? new Set(["return"]) : null;
      case "ThrowStatement": return on ? new Set(["return"]) : null;
      case "BreakStatement": return on ? new Set([s.label ? `label ${s.label.name}` : "break"]) : null;
      case "ContinueStatement": return on ? new Set([s.label ? `label ${s.label.name}` : "continue"]) : null;
      case "BlockStatement": return this.list(s.body, on, path, fn);
      case "IfStatement": { this.expression(s.test, on, path); const is = on || this.taint(s.test, path), a = this.statement(s.consequent, is, path, fn), b = this.statement(s.alternate, is, path, fn); return a || b ? new Set([...(a ?? []), ...(b ?? [])]) : null; }
      case "LabeledStatement": { const out = this.statement(s.body, on, path, fn); out?.delete(`label ${s.label.name}`); return out?.size ? out : null; }
      case "SwitchStatement": { this.expression(s.discriminant, on, path); const is = on || this.taint(s.discriminant, path); let all = null; for (const c of s.cases) { const out = this.list(c.consequent, is, path, fn); if (out) all = new Set([...(all ?? []), ...out]); } all?.delete("break"); return all?.size ? all : null; }
      case "TryStatement": { const outs = [this.statement(s.block, on, path, fn), s.handler && this.statement(s.handler.body, on, path, fn), s.finalizer && this.statement(s.finalizer, on, path, fn)].filter(Boolean); return outs.length ? new Set(outs.flatMap((o) => [...o])) : null; }
      default: {
        if (!LOOPS.has(s.type)) return null;
        let is = on || this.taint(s.test ?? null, path) || (s.right ? this.taint(s.right, path) : false);
        if (s.type === "ForStatement") { if (s.init?.type === "VariableDeclaration") this.statement(s.init, on, path, fn); else this.expression(s.init, on, path); this.expression(s.update, is, path); }
        this.expression(s.test ?? null, on, path); this.expression(s.right ?? null, on, path);
        if (s.left && is) for (const id of patternIds(s.left.type === "VariableDeclaration" ? s.left.declarations[0].id : s.left)) this.markValue(id.binding, s.right ? this.taint(s.right, path, true) : false);
        const out = this.statement(s.body, is, path, fn);
        out?.delete("break"); out?.delete("continue");
        return out?.size ? out : null;
      }
    }
  }
}

export { JUMPS, LOOPS, bare, rootOf };
