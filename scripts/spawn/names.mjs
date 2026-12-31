import { isFunction, walk } from "./ast.mjs";
import { Unknown } from "./evaluate.mjs";

const NAME = /(?<=^|["'(,=[]|(?:url\(|src=)\s*)\/?cdn\/[\w.%/@+-]+(?:\?[^\s"'`()<>\\]*)?/g;
const isStart = (n) => (n.type === "TemplateLiteral" ? n.quasis[0].value.cooked : n.type === "Literal" && typeof n.value === "string" ? n.value : "") ?? "";
const EXTENSION = /\.\w{2,5}(?:\.pbr\.json|\.rig)?(?:\?.*)?$/;

const INTRODUCED = /(?:["']|url\(|src=)\s*$/;
const inProse = (s, at) => at > 0 && !INTRODUCED.test(s.slice(Math.max(0, at - 16), at)) && s.trim().split(/\s+/, 13).length > 12;

export class AssetNames {
  constructor(world, evaluator) { this.world = world; this.evaluator = evaluator; this.found = new Map(); this.open = []; }
  add(name, path, line, mention = false) {
    name = name.replace(/^\//, "").replace(/[.,;:]+$/, "");
    if (!EXTENSION.test(name)) return false;
    const had = this.found.get(name);
    if (!had || had.mention && !mention) this.found.set(name, mention ? { path, line, mention } : { path, line });
    return true;
  }
  text(text, path, line) { for (const m of text.matchAll(NAME)) this.add(m[0], path, line, inProse(text, m.index)); }

  module(path) {
    const m = this.world.module(path), begins = [];
    walk(m.ast, (n) => {
      const line = n.loc.start.line;
      if (n.type === "Literal" && typeof n.value === "string") this.text(n.value, path, line);
      if (n.type === "TemplateLiteral") {
        n.quasis.forEach((q, i) => { const s = q.value.cooked ?? "", last = i === n.quasis.length - 1; for (const f of s.matchAll(NAME)) if (last || f.index + f[0].length < s.length) this.add(f[0], path, line, inProse(s, f.index)); if (!last && /(?<![\w./-])\/?cdn\/[\w.%/-]*$/.test(s)) begins.push(n); });
      }
      if (n.type === "BinaryExpression" && n.operator === "+" && !(n.up?.type === "BinaryExpression" && n.up.operator === "+" && n.up.left === n)) { let l = n; while (l.type === "BinaryExpression" && l.operator === "+") l = l.left; if (/^\/?cdn\/[\w.%/-]*$/.test(isStart(l)) && isStart(l) !== "" ) begins.push(n); }
    });
    if (!m.text.includes("cdn/") && !/\bsum|\bbin\b/.test(m.text)) return;
    const held = this.evaluator.module(path);
    for (const v of held.frame.cells.values()) this.value(v, path, 1, new Set(), 0);
    for (const n of new Set(begins)) this.built(n, path, held);
  }

  value(v, path, line, seen, deep) { try { this.look(v, path, line, seen, deep); } catch (error) { if (!(error instanceof Unknown)) throw error; } }
  look(v, path, line, seen, deep) {
    if (typeof v === "string") { if (v.length < 4000) this.text(v, path, line); return; }
    if (v === null || typeof v !== "object" || seen.has(v) || deep > 6 || ArrayBuffer.isView(v)) return;
    seen.add(v);
    if (seen.size > 200000) return;
    if (v instanceof Map) { for (const [k, x] of v) { this.value(k, path, line, seen, deep + 1); this.value(x, path, line, seen, deep + 1); } return; }
    if (v instanceof Set || Array.isArray(v)) { for (const x of v) this.value(x, path, line, seen, deep + 1); return; }
    if (Object.getPrototypeOf(v) === Object.prototype) for (const { value: x } of Object.values(Object.getOwnPropertyDescriptors(v))) this.value(x, path, line, seen, deep + 1);
  }

  built(n, path, held) {
    const line = n.loc.start.line, got = this.evaluator.try(() => this.evaluator.expression(n, held.frame));
    if (typeof got.value === "string" && this.add(got.value, path, line)) return;
    this.tables(n, held);
    const made = this.evaluator.made.get(n);
    if (made) { for (const name of made) this.add(name, path, line); return; }
    this.open.push({ path, line, node: n, text: this.world.module(path).text.slice(n.start, n.end) });
  }

  tables(n, held) {
    let fn = n;
    while (fn && !(isFunction(fn) && (fn.up?.type === "VariableDeclarator" || fn.type === "FunctionDeclaration") && fn.scope?.up === null)) fn = fn.up;
    const id = fn && (fn.id ?? fn.up.id);
    if (!id?.binding || fn.params.length === 0 || fn.async) return;
    const call = this.evaluator.try(() => this.evaluator.read(id.binding, held.frame)).value, keys = new Set();
    if (typeof call !== "function") return;
    walk(fn, (m) => { if (m.type !== "Identifier" || !m.binding || (m.binding.scope.up !== null)) return; const v = this.evaluator.try(() => this.evaluator.read(m.binding, held.frame)).value; if (v && typeof v === "object") for (const k of v instanceof Map ? v.keys() : Object.keys(v)) if (keys.size < 50000) keys.add(k); });
    for (const k of keys) this.evaluator.try(() => call(k));
  }
}
