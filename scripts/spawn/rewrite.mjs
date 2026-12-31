import { posix } from "node:path";
import { children, isFunction, patternIds, walk } from "./ast.mjs";
import { JUMPS, LOOPS, bare, rootOf, staticName } from "./rules.mjs";

const SITED = new Set(["having", "changed", "gone", "near", "intersecting", "crossed", "typed", "spawn"]);
const KEYED = new Set(["MemberExpression", "Property", "MethodDefinition", "PropertyDefinition"]);
const HOT = new Set(["AssignmentExpression", "UpdateExpression"]);

export const relative = (from, to) => { const r = posix.relative(posix.dirname(from), to); return r.startsWith(".") ? r : `./${r}`; };

export class Edits {
  constructor(text) { this.text = text; this.items = []; this.n = 0; }
  before(node, text, more = 0, size = node.end - node.start + more) { this.items.push({ at: node.start, end: node.start, text, side: 1, size, n: this.n++ }); }
  after(node, text, more = 0, size = node.end - node.start + more) { this.items.push({ at: node.end, end: node.end, text, side: 0, size, n: this.n++ }); }
  at(position, text, side = 1, size = 0) { this.items.push({ at: position, end: position, text, side, size, n: this.n++ }); }
  replace(from, to, text) { this.items.push({ at: from, end: to, text, side: 2, size: 0, n: this.n++ }); }
  done() {
    this.items.sort((a, b) => a.at - b.at || a.side - b.side || (a.side === 0 ? a.size - b.size : b.size - a.size) || a.n - b.n);
    let out = "", on = 0;
    for (const e of this.items) {
      if (e.at < on) throw new Error(`two changes of one place: ${this.text.slice(e.at, e.at + 60)}`);
      out += this.text.slice(on, e.at) + e.text; on = e.end;
    }
    return out + this.text.slice(on);
  }
}

export function stripComments(edits, comments, text) {
  for (const c of comments) {
    const breaks = "\n".repeat((text.slice(c.start, c.end).match(/\n/g) ?? []).length);
    edits.replace(c.start, c.end, breaks || (/\s/.test(text[c.start - 1] ?? " ") || /\s/.test(text[c.end] ?? " ") ? "" : " "));
  }
}

class Page {
  constructor(options) {
    Object.assign(this, options);
    this.m = this.world.module(this.path); this.ast = this.m.ast; this.text = this.m.text; this.edits = new Edits(this.text);
    this.sites = []; this.used = new Set(); this.core = new Set(); this.turn = 0; this.touched = new Set();
    const taken = new Set(); for (const b of this.m.scopes.bindings) taken.add(b.name); for (const k of this.m.scopes.free.keys()) taken.add(k);
    let mark = "$"; while ([...taken].some((n) => n.startsWith(mark) && /^\$+(run|runs|adds|law|drop|within|random|site|module|later|held|caught|woke|z|m|[rtsgh]\d*|having|changed|gone|near|intersecting|crossed|typed|spawn)(At)?$/.test(n))) mark += "$";
    this.mark = mark;
  }
  core_(name) { this.core.add(name); return this.mark + name; }
  site(node) { this.sites.push(node.loc.start.line); return `${this.mark}s${this.sites.length - 1}`; }
  fault(node, what) { this.report.push({ path: this.path, line: node.loc.start.line, what }); }

  isDt(n) { return n.type === "Identifier" && n.binding?.kind === "param" && (n.name === "dt" || (n.binding.fn.type === "FunctionDeclaration" && n.binding.fn.id?.name === "step" && n.binding.fn.up?.type === "ExportNamedDeclaration" && n.binding.index === n.binding.fn.params.length - 1)); }
  waitsForDt(fn) { const last = fn.params.at(-1); return fn.type === "FunctionDeclaration" && fn.id?.name === "step" && fn.up?.type === "ExportNamedDeclaration" && last?.type === "Identifier" && (fn.params.length > 1 || last.name === "dt" || !this.m.exports.names.has("schema")); }
  degree(n, deep = 0) {
    n = bare(n);
    if (deep > 8) return null;
    const of = (m) => this.degree(m, deep + 1);
    switch (n.type) {
      case "Literal": return typeof n.value === "number" ? 0 : null;
      case "Identifier": if (this.isDt(n)) return 1; if (!n.binding) return n.name === "time" ? 0 : null; if (n.binding.kind === "const" && n.binding.declarator.id.type === "Identifier") return n.binding.declarator.init && !n.binding.declarator.up.up.type.startsWith("ForOf") ? (n.binding.scope.up === null ? 0 : of(n.binding.declarator.init)) : 0; return n.binding.kind === "import" || n.binding.kind === "const" ? 0 : null;
      case "MemberExpression": return children(n).every((c) => !this.calls(c)) ? 0 : null;
      case "UnaryExpression": return n.operator === "-" || n.operator === "+" ? of(n.argument) : null;
      case "ConditionalExpression": { const a = of(n.consequent), b = of(n.alternate); return !this.calls(n.test) && a === b ? a : a === 0 && n.consequent.value === 0 ? b : b === 0 && n.alternate.value === 0 ? a : null; }
      case "BinaryExpression": { const a = of(n.left), b = of(n.right); if (a === null || b === null) return null; if (n.operator === "*") return a + b < 2 ? a + b : null; if (n.operator === "/") return b === 0 ? a : null; return n.operator === "+" || n.operator === "-" ? (a === b ? a : null) : a + b === 0 ? 0 : null; }
      case "CallExpression": return n.callee.type === "MemberExpression" && n.callee.object.name === "Math" && !n.callee.object.binding && staticName(n.callee) !== "random" && n.arguments.every((a) => of(a) === 0) ? 0 : null;
      default: return null;
    }
  }
  calls(n) { let is = false; walk(n, (m) => { if (m.type === "CallExpression" || m.type === "NewExpression" || HOT.has(m.type)) is = true; }); return is; }
  isWord(n) { n = bare(n); return n.type === "TemplateLiteral" || (n.type === "Literal" && typeof n.value === "string") || (n.type === "BinaryExpression" && n.operator === "+" && (this.isWord(n.left) || this.isWord(n.right))); }

  expression(n, on) {
    if (!n) return;
    if (isFunction(n)) { this.function(n); return; }
    if (n.type === "ClassExpression" || n.type === "ClassDeclaration") { for (const c of children(n)) this.expression(c, on); return; }
    const { edits, rules } = this;
    switch (n.type) {
      case "Identifier": this.free(n); return;
      case "Property": if (n.shorthand) { const id = n.value.type === "AssignmentPattern" ? n.value.left : n.value; if (id.type === "Identifier" && !id.binding) this.free(id); if (n.value.type === "AssignmentPattern") this.expression(n.value.right, on); return; } break;
      case "AssignmentExpression":
        if ((n.operator === "+=" || n.operator === "-=") && n.left.type === "MemberExpression" && rules.mayThing(n.left) && !this.isWord(n.right)) {
          const law = !on && this.degree(n.right) === 1;
          edits.before(n, `${this.mark}z(`); edits.after(n, ")");
          edits.before(n.right, `${this.core_(law ? "law" : "adds")}(`, 0.1); this.closes(n.right, n.end);
          this.used.add("z"); this.core.add("run");
        }
        break;
      case "UpdateExpression":
        if (n.argument.type === "MemberExpression" && rules.mayThing(n.argument)) {
          const sign = n.operator[0], value = n.prefix || n.up?.type === "ExpressionStatement" || (n.up?.type === "ForStatement" && n.up.update === n) || n.up?.type === "SequenceExpression";
          if (n.prefix) edits.replace(n.start, n.argument.start, ""); else edits.replace(n.argument.end, n.end, "");
          edits.at(n.start, value ? `${this.mark}z(` : `(${this.mark}z(`, 1, n.end - n.start);
          edits.at(n.end, ` ${sign}= ${this.core_("adds")}(1))${value ? "" : ` ${sign === "+" ? "-" : "+"} 1)`}`, 0, n.end - n.start);
          this.used.add("z"); this.core.add("run");
        }
        break;
      case "UnaryExpression":
        if (n.operator === "delete") {
          const a = bare(n.argument), name = staticName(a);
          if (a.type === "MemberExpression" && (a.computed && name === null ? !this.isOwn(a.object) : rules.names.has(name) || name.includes("/"))) {
            if (n.argument.type === "ChainExpression") {
              if (a.object.type !== "Identifier") { this.fault(n, "delete of an optional chain whose owner is not a plain name"); break; }
              edits.before(n, `(${a.object.name} == null || ${this.core_("drop")}(`);
              edits.replace(n.start, a.object.start, ""); edits.after(n, "))");
            } else { edits.replace(n.start, a.object.start, `${this.core_("drop")}(`); edits.after(n, ")"); }
            if (a.computed) { edits.replace(a.object.end, a.property.start, ", "); edits.replace(a.property.end, n.end, ""); this.expression(a.property, on); } else edits.replace(a.object.end, n.end, `, ${JSON.stringify(name)}`);
            this.expression(a.object, on);
            return;
          }
        }
        break;
      case "BinaryExpression":
        if (n.operator === "in" && n.left.type !== "PrivateIdentifier") {
          const l = bare(n.left);
          if (!this.isOwn(n.right) || (l.type === "Literal" && (rules.names.has(String(l.value)) || String(l.value).includes("/")))) {
            edits.before(n, `${this.core_("within")}(`); edits.after(n, ")");
            const between = this.text.slice(n.left.end, n.right.start), k = between.search(/\bin\b/);
            edits.replace(n.left.end + k, n.left.end + k + 2, ",");
          }
        }
        break;
      case "MemberExpression":
        if (n.object.type === "Identifier" && n.object.name === "Math" && !n.object.binding && staticName(n) === "random") { edits.replace(n.start, n.end, this.core_("random")); return; }
        break;
      case "CallExpression":
        if (n.callee.type === "Identifier" && !n.callee.binding && SITED.has(n.callee.name)) {
          edits.replace(n.callee.start, n.callee.end, this.core_(`${n.callee.name}At`));
          const open = this.text.indexOf("(", n.callee.end);
          edits.replace(open, open + 1, `(${this.site(n)}${n.arguments.length ? ", " : ""}`);
          for (const a of n.arguments) this.expression(a, on);
          return;
        }
        if (n.callee.type === "MemberExpression" && staticName(n.callee) === "forEach" && rules.things(n.callee.object, this.path) && isFunction(n.arguments[0] ?? n)) { this.expression(n.callee, on); this.function(n.arguments[0], !on); for (const a of n.arguments.slice(1)) this.expression(a, on); return; }
        break;
      case "ImportExpression": {
        const to = n.source.type === "Literal" ? this.world.resolve(n.source.value, this.path) : null;
        if (!to) { this.fault(n, n.source.type === "Literal" ? `import("${n.source.value}"): no such file` : "import() of a name that is made as it runs"); break; }
        const brings = this.brings?.(to) ?? [];
        edits.replace(n.start, n.end, `${this.core_("later")}(${JSON.stringify(to)}, () => ${brings.length ? `Promise.all([import(${JSON.stringify(this.link(to))}), ${brings.map((b) => `import(${JSON.stringify(this.link(b))})`).join(", ")}]).then((m) => m[0])` : `import(${JSON.stringify(this.link(to))})`})`);
        return;
      }
      case "AwaitExpression": this.waking(n); break;
    }
    for (const c of children(n)) if (!(c === (n.property ?? n.key) && !n.computed && KEYED.has(n.type))) this.expression(c, on);
  }
  waking(n) {
    const size = n.end - n.start, back = this.entry ? `,${this.entry}` : "";
    this.edits.at(n.start, `${this.core_("woke")}(${this.core_("held")}(),`, 1, size);
    this.edits.at(n.start + "await".length, ` ${this.core_("caught")}(`, 1, size);
    this.edits.at(n.end, `${back}))`, 0, size);
  }
  closes(right, end) { this.edits.at(end, ")", 0, 0); }
  isOwn(n) { n = bare(n); return n.type === "Identifier" && !!n.binding && this.rules.plain(n.binding) || n.type === "ObjectExpression"; }
  link(to) { return relative(this.out(this.path), this.out(to)); }

  free(n) {
    if (n.binding) return;
    if (this.names[n.name]) { this.used.add(n.name); return; }
    if (!(n.name in globalThis) && !this.browser.has(n.name)) this.unknown.push({ path: this.path, line: n.loc.start.line, name: n.name });
  }

  function(n, gate = false) {
    const here = this.rules.here;
    this.rules.here = n;
    this.inner(n, gate);
    this.rules.here = here;
  }
  inner(n, gate) {
    if (n.generator) { const entry = this.entry; this.entry = null; this.quiet = (this.quiet ?? 0) + 1; for (const p of n.params) this.pattern(p); if (n.body.type === "BlockStatement") for (const s of n.body.body) this.loose(s); else this.expression(n.body, true); this.quiet--; this.entry = entry; return; }
    const was = [this.base, this.thing, this.touches, this.inTop, this.quiet, this.keeps, this.entry];
    this.keeps = null; this.entry = null;
    this.base = this.mark + "r"; this.thing = this.mark + "t"; this.touches = false; this.inTop = false; this.quiet = 0;
    for (const p of n.params) this.pattern(p);
    if (this.waitsForDt(n)) { this.edits.after(n.params.at(-1), `=${this.mark}run.dt`); this.core.add("run"); }
    const size = n.end - n.start, first = n.params[0], turn = gate && first?.type === "Identifier" && this.rules.effects.has(n), kept = this.hasKept(n.body), first_ = kept ? `${this.mark}q` : `${this.mark}r`, waits = n.async && n.body.type === "BlockStatement" && this.hasAwait(n.body), keep = `const ${first_}=${this.mark}run.rule,${this.mark}t=${this.mark}run.thing;${kept ? `let ${this.mark}r=${first_};` : ""}try{`, back = `}finally{${this.mark}run.rule=${first_};${this.mark}run.thing=${this.mark}t}`;
    const head = turn ? `${this.mark}run.rule=${this.mark}runs(${this.mark}run.thing=${first.name});` : "";
    if (turn) { this.core.add("run"); this.core.add("runs"); }
    if (n.body.type === "BlockStatement") {
      if (waits) this.entry = `${first_},${this.mark}t`;
      this.list(n.body.body, false);
      if (this.touches || turn || waits) { this.edits.at(n.body.start + 1, keep + head, 1, size); this.edits.at(n.body.end - 1, back, 0, size); this.core.add("run"); }
    } else {
      const act = this.rules.taint(n.body, this.path) && this.rules.acts(n.body, this.path);
      this.expression(n.body, act);
      if (act || turn) {
        this.core.add("run");
        const arrow = this.arrowEnd(n);
        this.edits.at(arrow, `{${keep}${head}${act ? `${this.mark}run.rule=2;` : ""}return `, 1, size); this.edits.at(n.end, `;${back}}`, 0, size - 1);
      }
    }
    [this.base, this.thing, this.touches, this.inTop, this.quiet, this.keeps, this.entry] = was;
  }
  hasAwait(root) { let found = false; walk(root, (m) => { if (found || (isFunction(m) && m !== root)) return false; if (m.type === "AwaitExpression") found = true; }); return found; }
  hasKept(root) { let found = false; walk(root, (m) => { if (found || (isFunction(m) && m !== root)) return false; if (m.type === "ForOfStatement" && this.rules.keepsRule(m, this.path)) found = true; }); return found; }
  arrowEnd(n) {
    let at = n.body.start;
    const text = this.text;
    for (let i = at - 1; i > n.start; i--) if (text[i] === ">" && text[i - 1] === "=") { const gap = text.slice(i + 1, at); if (/^[\s(]*$/.test(gap.replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, ""))) { at = i + 1; break; } }
    return at;
  }
  pattern(p) {
    if (!p) return;
    if (p.type === "AssignmentPattern") { this.pattern(p.left); this.expression(p.right, false); }
    else if (p.type === "ObjectPattern") for (const q of p.properties) { if (q.computed) this.expression(q.key, false); this.pattern(q.type === "RestElement" ? q.argument : q.value); }
    else if (p.type === "ArrayPattern") p.elements.forEach((e) => this.pattern(e));
    else if (p.type === "RestElement") this.pattern(p.argument);
    else if (p.type === "MemberExpression") this.expression(p, false);
  }
  loose(s) {
    if (!s) return;
    if (isFunction(s)) { this.function(s); return; }
    this.nodes(s, true, (c) => this.loose(c));
  }
  nodes(s, on, visit) {
    if (s.type === "VariableDeclaration") { for (const d of s.declarations) { this.pattern(d.id); if (d.init) this.expression(d.init, on); } return; }
    for (const c of children(s)) if (/Statement$|Declaration$|^SwitchCase$|^CatchClause$/.test(c.type) || isFunction(c)) visit(c); else if (/Pattern$/.test(c.type)) this.pattern(c); else if (!(s.label === c)) this.expression(c, on);
  }

  list(body, on) {
    let open = null, jumps = null;
    const close = (last) => { if (open) { if (!JUMPS.has(last.type)) this.edits.after(last, `;${this.mark}run.rule=${this.base};`); open = null; } };
    let last = null;
    for (const s of body) {
      const dark = jumps !== null, own = !on && (dark || this.dark(s)) && this.rules.acts(s, this.path) && !isFunction(s) && !this.isExport(s);
      if (own && !open) { this.edits.before(s, `${this.mark}run.rule=2;`, 0.25); this.core.add("run"); this.touches = true; open = s; }
      else if (!own && open && this.rules.acts(s, this.path)) close(last);
      const out = this.statement(s, on || dark || own, true);
      if (out) jumps = new Set([...(jumps ?? []), ...out]);
      if (open) last = s;
    }
    close(last);
    return jumps;
  }
  isExport(s) { return s.type.startsWith("Export") || s.type === "ImportDeclaration"; }
  dark(s) {
    const { rules, path } = this;
    switch (s.type) {
      case "ExpressionStatement": return rules.taint(s.expression, path);
      case "VariableDeclaration": return s.declarations.some((d) => rules.taint(d.init, path));
      case "ReturnStatement": case "ThrowStatement": return rules.taint(s.argument, path);
      case "IfStatement": case "WhileStatement": case "DoWhileStatement": return rules.taint(s.test, path);
      case "ForStatement": return rules.taint(s.test, path);
      case "ForOfStatement": case "ForInStatement": return rules.taint(s.right, path);
      case "SwitchStatement": return rules.taint(s.discriminant, path);
      case "LabeledStatement": return this.dark(s.body);
      default: return false;
    }
  }
  alone(s, on) {
    if (!s) return null;
    if (s.type === "BlockStatement") return this.statement(s, on, true);
    const mine = !on && this.dark(s) && this.rules.acts(s, this.path);
    if (mine) { this.edits.before(s, `{${this.mark}run.rule=2;`, 0.25); this.edits.after(s, JUMPS.has(s.type) ? "}" : `;${this.mark}run.rule=${this.base};}`, 0.25); this.core.add("run"); this.touches = true; }
    return this.statement(s, on || mine, false);
  }

  statement(s, on, listed) {
    if (!s) return null;
    const { rules, path, edits } = this;
    if (isFunction(s)) { this.function(s); return null; }
    switch (s.type) {
      case "ImportDeclaration": return null;
      case "ExportNamedDeclaration": case "ExportDefaultDeclaration":
        if (s.declaration) { if (/Declaration$/.test(s.declaration.type)) this.statement(s.declaration, on, true); else this.expression(s.declaration, on); }
        else if (!s.source) for (const p of s.specifiers) this.free(p.local);
        return null;
      case "ClassDeclaration": this.expression(s, on); return null;
      case "ReturnStatement": case "ThrowStatement": this.expression(s.argument, on); return on ? new Set(["return"]) : null;
      case "BreakStatement": this.leaves(s); return on ? new Set([s.label ? `label ${s.label.name}` : "break"]) : null;
      case "ContinueStatement": return on ? new Set([s.label ? `label ${s.label.name}` : "continue"]) : null;
      case "BlockStatement": return this.list(s.body, on);
      case "IfStatement": {
        const is = on || rules.taint(s.test, path); this.expression(s.test, on);
        const a = this.alone(s.consequent, is), b = this.alone(s.alternate, is);
        return a || b ? new Set([...(a ?? []), ...(b ?? [])]) : null;
      }
      case "LabeledStatement": { const out = this.statement(s.body, on, false, s); out?.delete(`label ${s.label.name}`); return out?.size ? out : null; }
      case "SwitchStatement": { const is = on || rules.taint(s.discriminant, path); this.expression(s.discriminant, on); let all = null; for (const c of s.cases) { this.expression(c.test, on); const out = this.list(c.consequent, is); if (out) all = new Set([...(all ?? []), ...out]); } all?.delete("break"); return all?.size ? all : null; }
      case "TryStatement": {
        const outs = [this.list(s.block.body, on)];
        if (s.handler) { this.pattern(s.handler.param); const from = s.handler.body.start + 1; if (this.touches && !on) edits.at(from, `${this.mark}run.rule=${this.base};`, 1, 1); outs.push(this.list(s.handler.body.body, on)); }
        if (s.finalizer) { if (this.touches && !on) edits.at(s.finalizer.start + 1, `${this.mark}run.rule=${this.base};`, 1, 1); outs.push(this.list(s.finalizer.body, on)); }
        const all = outs.filter(Boolean); return all.length ? new Set(all.flatMap((o) => [...o])) : null;
      }
      default:
        if (!LOOPS.has(s.type)) { this.nodes(s, on, (c) => this.statement(c, on, false)); return null; }
        return this.loop(s, on, listed);
    }
  }

  loop(s, on, listed) {
    const { rules, path, edits, mark } = this, whole = s.up?.type === "LabeledStatement" ? s.up : s, is = on || rules.taint(s.test ?? null, path) || (s.right ? rules.taint(s.right, path) : false);
    if (s.type === "ForStatement") { if (s.init?.type === "VariableDeclaration") this.nodes(s.init, on, () => {}); else this.expression(s.init, on); this.expression(s.update, is); }
    if (s.left) { if (s.left.type === "VariableDeclaration") this.pattern(s.left.declarations[0].id); else this.pattern(s.left); }
    this.expression(s.test ?? null, on); this.expression(s.right ?? null, on);
    const of = s.type === "ForOfStatement" && !s.await && rules.things(s.right, path) && !this.quiet && (rules.acts(s.body, path) || (!is && rules.keepsRule(s, path))), was = [this.base, this.thing, this.touches];
    const head = s.body.type === "BlockStatement" ? s.body.start + 1 : null, keeps = this.keeps;
    const nested = of && !is && rules.isWithin(s, path);
    this.keeps = of ? { loop: s, label: s.up?.type === "LabeledStatement" ? s.up.label.name : null, to: !is && rules.keepsRule(s, path) ? `${mark}run.rule=${this.base}=${mark}g${this.turn}` : null } : keeps;
    let out;
    if (of) {
      const k = this.turn++, id = s.left.type === "VariableDeclaration" ? s.left.declarations[0].id : s.left;
      let name = id.name, more = "";
      if (id.type !== "Identifier") { name = `${mark}h${k}`; edits.replace(id.start, id.end, name); more = `${s.left.kind ?? ""} ${this.text.slice(id.start, id.end)}=${name};`; edits.items = edits.items.filter((e) => e.text === name || e.at < id.start || e.at >= id.end || e.end > id.end); }
      let holds = false;
      walk(s.body, (m) => { if (holds || isFunction(m)) return false; if (m.type === "ForOfStatement" && !m.await && rules.things(m.right, path)) holds = true; });
      if (holds && id.type === "Identifier") more = `const ${mark}h${k}=${name};`;
      if (holds) this.thing = `${mark}h${k}`;
      if (!nested) this.base = `${mark}g${k}`;
      this.touches = false; this.core.add("run");
      const begin = is || nested ? `${mark}run.thing=${name};` : `let ${mark}g${k}=${mark}run.rule=${mark}runs(${mark}run.thing=${name});`;
      if (!is && !nested) this.core.add("runs");
      if (head === null) { edits.before(s.body, `{${more}${begin}`, 0.5); edits.after(s.body, ";}", 0.5); } else edits.at(head, more + begin, 1, s.body.end - s.body.start + 0.5);
      out = this.alone(s.body, is);
      [this.base, this.thing] = was; this.touches = true;
      const back = is || nested ? `;${mark}run.thing=${this.thing};` : `;${mark}run.rule=${this.base};${mark}run.thing=${this.thing};`;
      if (listed || (whole !== s && this.isListed(whole))) edits.after(whole, back); else { edits.before(whole, "{", 0.25); edits.after(whole, back + "}", 0.25); }
    } else {
      this.touches = false;
      out = this.alone(s.body, is);
      if (this.touches && !is) {
        const set = `${mark}run.rule=${this.base};`;
        if (head !== null) edits.at(head, set, 1, s.body.end - s.body.start + 0.5);
        if (listed || (whole !== s && this.isListed(whole))) edits.after(whole, ";" + set); else { edits.before(whole, "{", 0.25); edits.after(whole, `;${set}}`, 0.25); }
      }
      this.touches ||= was[2];
    }
    this.keeps = keeps;
    out?.delete("break"); out?.delete("continue");
    return out?.size ? out : null;
  }
  leaves(s) {
    const { keeps } = this;
    if (!keeps?.to) return;
    let to = s.up;
    if (s.label) { if (s.label.name !== keeps.label) return; } else { while (!LOOPS.has(to.type) && to.type !== "SwitchStatement") to = to.up; if (to !== keeps.loop) return; }
    this.edits.before(s, `{${keeps.to};`, 0.1); this.edits.after(s, "}", 0.1);
  }
  isListed(s) { return s.up?.type === "BlockStatement" || s.up?.type === "Program" || s.up?.type === "SwitchCase"; }

  write() {
    const { edits, mark, path } = this;
    this.thing = "null"; this.entry = null; this.inTop = true; this.rules.here = this.ast; this.touches = false; this.keeps = null;
    const kept = this.hasKept(this.ast);
    this.base = kept ? `${mark}r` : "3";
    if (kept) this.lines = `${this.lines ?? ""}let ${mark}r=3;`;
    stripComments(edits, this.m.comments, this.text);
    this.list(this.ast.body, false);
    walk(this.ast, (n) => { if ((n.type === "ImportDeclaration" || n.type === "ExportNamedDeclaration" || n.type === "ExportAllDeclaration") && n.source) { const to = this.world.resolve(n.source.value, path); if (to) edits.replace(n.source.start, n.source.end, JSON.stringify(this.link(to))); else this.fault(n, `import from "${n.source.value}": no such file`); return false; } return n.type === "Program"; });
    this.lines = (this.lines ?? "") + placeWgsl(edits, this.wgsl);
    const by = new Map(), take = (name, as, from) => { const list = by.get(from) ?? []; list.push(name === as ? name : `${name} as ${as}`); by.set(from, list); };
    this.core.add("run"); this.core.add("module");
    if (this.sites.length) this.core.add("site");
    for (const name of this.used) if (name !== "z") take(name, name, this.names[name]);
    for (const name of this.core) take(name, mark + name, this.rewrites[name] ?? this.names[name]);
    let head = "";
    for (const [from, list] of by) head += `import{${list.sort().join(",")}}from${JSON.stringify(relative(this.out(path), `spawn/${from}`))};`;
    head += `import*as ${mark}m from${JSON.stringify("./" + posix.basename(path))};${mark}run.rule=3;`;
    if (this.used.has("z")) head += `const ${mark}z=(v)=>{${mark}run.add=0;return v};`;
    if (this.sites.length) head += `const ${this.sites.map((line, i) => `${mark}s${i}=${mark}site(${JSON.stringify(path)},${line},${i})`).join(",")};`;
    return head + (this.lines ?? "") + edits.done() + `
;${mark}run.rule=2;${mark}module(${JSON.stringify(path)},${mark}m,${JSON.stringify(this.facts)});
`;
  }
}

export function pageModule(options) { return new Page(options).write(); }

const wgslLine = (name, text, node) => (node.runtime ? `Object.defineProperty(${name},"wgsl",{get:()=>${text}});` : `${name}.wgsl=${text};`);

function placeWgsl(edits, wgsl) {
  let hoisted = "";
  for (const [name, text, node] of wgsl) if (node.kind === "function") hoisted += wgslLine(name, text, node); else edits.after(node.statement, ";" + wgslLine(name, text, node), 0.75);
  return hoisted;
}

export function threadModule({ world, path, names, out, report, provider, wgsl = [] }) {
  const m = world.module(path), edits = new Edits(m.text), used = new Set();
  const hoisted = placeWgsl(edits, wgsl);
  let asksLate = false;
  stripComments(edits, m.comments, m.text);
  for (const [name, nodes] of m.scopes.free) if (names[name]) used.add(name);
  walk(m.ast, (n) => {
    if (provider && n.type === "ImportExpression" && world.origin(path) !== "ours") { asksLate = true; edits.at(n.start, "$again(()=>"); edits.at(n.end, ")", 0); }
    if ((n.type === "ImportDeclaration" || n.type === "ExportNamedDeclaration" || n.type === "ExportAllDeclaration" || n.type === "ImportExpression") && n.source) {
      const own = n.source.type === "Literal" && n.source.value.startsWith("spawn/") && world.origin(path) === "ours", to = n.source.type !== "Literal" ? null : own ? n.source.value : world.resolve(n.source.value, path);
      if (own) edits.replace(n.source.start, n.source.end, JSON.stringify(relative(out(path), to)));
      else if (to) edits.replace(n.source.start, n.source.end, JSON.stringify(relative(out(path), out(to)))); else report.push({ path, line: n.loc.start.line, what: n.source.type === "Literal" ? `import from "${n.source.value}": no such file` : "import() of a name that is made as it runs, in a thread" });
    }
  });
  return (used.size ? `import{${[...used].sort().join(",")}}from${JSON.stringify(relative(out(path), `spawn/${provider}`))};` : "") + (asksLate ? `import{again as $again}from${JSON.stringify(relative(out(path), "spawn/device/again.mjs"))};` : "") + hoisted + edits.done();
}
