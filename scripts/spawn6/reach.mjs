import { posix } from "node:path";
import { walk } from "../spawn/ast.mjs";
import { staticName } from "../spawn/rules.mjs";
import { strings } from "./read.mjs";
import { bare, isData, isScript, modOf } from "./tree.mjs";
import { SCRIPTED } from "./words.mjs";

const plain = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const staticKey = (n) => (n.computed ? null : n.key.name ?? n.key.value);
const TEXT = /\.(ya?ml|json|txt|md|csv|html|css|wgsl|scene)$/;
const SERVICES = new Map([["proposePurchase", "nothing can be bought without Spawn's server"], ["notifyDm", "no mail is sent without Spawn's server"], ["notifyDmOnce", "no mail is sent without Spawn's server"], ["sql", "the tables are kept in the host's browser"]]);
const JOBS = [[/^(llm|jev):/, "asks the model built into the browser; where there is none the game is told that it is unavailable"], [/^text:check$/, "passes every word unread"], [/^chat:send$/, null], [/^(mail:send|chat:history|player:(token|names)|image:.*|video:generate)$/, "needs Spawn's server, and the game is told that it is unavailable"]];
const HELD = /[\w@./-]+\.m?js(?!\w)/g;
const MEDIUM = /\.(png|jpe?g|webp|gif|svg|glb|gltf|hdr|mp3|ogg|wav|m4a|mp4|webm|woff2?|ttf|otf|bin)$/i;

export function patternOf(n) {
  if (n.type === "Literal") return typeof n.value === "string" ? plain(n.value) : "[^/]*";
  if (n.type === "TemplateLiteral") return n.quasis.map((q, i) => plain(q.value.cooked ?? "") + (i < n.expressions.length ? patternOf(n.expressions[i]) : "")).join("");
  if (n.type === "BinaryExpression" && n.operator === "+") return patternOf(n.left) + patternOf(n.right);
  return "[^/]*";
}
const isOpen = (pattern) => pattern.includes("[^/]*");
const rooted = (pattern, from) => { const text = pattern.replace(/^(?:\\\.)?\//, ""); if (!/^(\\\.){1,2}\//.test(pattern)) return text; const parts = posix.dirname(from) === "." ? [] : posix.dirname(from).split("/").map(plain); for (const part of pattern.split("/")) if (part === "\\.\\.") parts.pop(); else if (part !== "\\.") parts.push(part); return parts.join("/"); };

export class Reach {
  constructor(tree, game, provider) { this.sql = tree.files.has("scripts/db.js"); this.tree = tree; this.game = game; this.provider = provider; this.facts = new Map(); this.problems = []; this.notes = []; this.paths = []; this.local = new Set(); this.reads = new Set(); this.files = new Set(); this.open = []; this.programs = new Set(); this.imported = new Map(); }

  problem(path, line, what) { if (!this.problems.some((p) => p.path === path && p.line === line && p.what === what)) this.problems.push({ path, line, what }); }
  match(pattern, from) { const text = rooted(pattern, from), mod = modOf(from), all = this.tree.matching(new RegExp(`^${text}$`)); return all.length || !mod ? all : this.tree.matching(new RegExp(`^${plain(mod)}/${text}$`)); }

  read(path) {
    let f = this.facts.get(path);
    if (f) return f;
    f = { statics: [], lazies: [], named: [] };
    this.facts.set(path, f);
    const { tree } = this, m = tree.module(path), builtin = (n, imports) => {
      const name = n.source.value.slice(8), known = this.provider(name);
      if (!known) return this.problem(path, n.loc.start.line, `${n.source.value}: there is no such module`);
      for (const k of imports) if (!known.has(k)) this.problem(path, n.loc.start.line, `${n.source.value} has no ${k}`);
      return undefined;
    };
    const from = (n, list, imports) => {
      const spec = n.source.value;
      if (/^builtin\//.test(spec)) { builtin(n, imports); return; }
      const to = tree.resolve(spec, path);
      if (!to) { this.problem(path, n.loc.start.line, `import "${spec}": no such file in the game`); return; }
      if (!isScript(to) && !isData(to)) { this.problem(path, n.loc.start.line, `import "${spec}": neither a script nor data`); return; }
      if (isData(to) && imports.length) { const have = this.imported.get(to) ?? new Set(); imports.forEach((k) => k !== "default" && have.add(k)); this.imported.set(to, have); }
      else if (list === f.statics && isScript(to) && tree.kindOf(to) === "script") for (const k of imports) if (!tree.hasExport(to, k)) this.problem(path, n.loc.start.line, `${to} has no ${k}`);
      list.push(to);
    };
    walk(m.ast, (n) => {
      const line = n.loc?.start.line;
      if (n.type === "ImportDeclaration") { from(n, f.statics, n.specifiers.filter((s) => s.type !== "ImportNamespaceSpecifier").map((s) => (s.type === "ImportDefaultSpecifier" ? "default" : s.imported.name ?? s.imported.value))); return false; }
      if (n.type === "ExportAllDeclaration" || (n.type === "ExportNamedDeclaration" && n.source)) { from(n, f.statics, (n.specifiers ?? []).map((s) => s.local.name ?? s.local.value)); return false; }
      if (n.type === "ImportExpression") {
        if (n.source.type === "Literal") { from(n, f.lazies, []); return false; }
        const pattern = patternOf(n.source), all = /\/|\\\./.test(pattern) && /\w{3}/.test(pattern) ? this.match(pattern, path).filter((p) => isScript(p) || isData(p)) : [];
        if (all.length) f.lazies.push(...all); else this.problem(path, line, "import() of a name that is made as it runs");
        return undefined;
      }
      if (n.type === "CallExpression" && n.callee.type === "MemberExpression" && staticName(n.callee) === "read" && n.callee.object.type === "MemberExpression" && staticName(n.callee.object) === "files") this.reading(path, n);
      if (n.type === "Identifier" && n.name === "sql" || n.type === "MemberExpression" && staticName(n) === "sql" || n.type === "Property" && staticKey(n) === "sql") this.sql = true;
      if (n.type === "MemberExpression" && n.object.type === "Identifier" && n.object.name === "ctx") {
        const name = staticName(n), id = name === "job" && n.up?.type === "CallExpression" ? n.up.arguments[0]?.value : null;
        const why = SERVICES.get(name) ?? (typeof id !== "string" || tree.files.has(`jobs/${id}.js`) ? null : (JOBS.find(([is]) => is.test(id)) ?? [null, "is no job this site knows"])[1]);
        if (why) this.notes.push(`\`${path}:${line}\` ctx.${name}${typeof id === "string" ? `("${id}")` : ""}: ${why}`);
      }
      if (n.type === "Literal" && typeof n.value === "string") this.text(f, n.value, path, line, n.up);
      if (n.type === "Literal" && typeof n.value === "string") f.named.push(...this.scriptsIn(n.value, path));
      if (n.type === "TemplateElement") f.named.push(...this.scriptsIn(n.value.cooked ?? "", path));
      if (n.type === "TemplateLiteral" || (n.type === "BinaryExpression" && n.operator === "+" && !(n.up?.type === "BinaryExpression" && n.up.operator === "+"))) {
        const whole = patternOf(n), pattern = whole.replace(/(\\\.m?js)\\\?.*$/, "$1");
        if ((isOpen(pattern) || pattern !== whole) && !/\s/.test(pattern) && /^[\w./\\-]*\w\/.*\\\.\w+(#.*)?$/.test(pattern) && !/https?:/.test(pattern)) for (const to of this.match(pattern.replace(/#.*$/, ""), path)) this.take(f, to);
      }
      return undefined;
    });
    return f;
  }

  scriptsIn(text, from) {
    const whole = bare(text), found = [];
    for (const [ref] of text.matchAll(HELD)) { const to = ref.includes("/") || ref === whole ? this.tree.named(ref, from) : null; if (to && isScript(to)) found.push(to); }
    return found;
  }
  take(f, to) { if (isScript(to)) f.named.push(to); else if (MEDIUM.test(to)) this.local.add(to); }
  text(f, whole, path, line, up) {
    const text = bare(whole);
    if (text.length > 300 || !/\.\w{2,5}(#[\w$]+)?$/.test(text)) return;
    const to = this.tree.named(text, path);
    if (to) this.take(f, to);
    else if (/\.m?js(#[\w$]+)?$/.test(text) && !/\s/.test(text) && !/^https?:|^cdn\//.test(text)) {
      const key = up?.type === "Property" ? up.key.name ?? up.key.value : up?.type === "ArrayExpression" && up.up?.type === "Property" ? up.up.key.name ?? up.up.key.value : null;
      if (SCRIPTED.has(key)) this.notes.push(`\`${path}:${line}\` names \`${text}\`, which is not in the game`);
    }
  }
  reading(path, n) {
    const a = n.arguments[0], pattern = a ? patternOf(a) : "[^/]*", { tree } = this;
    if (a?.type === "Literal") { const to = tree.named(String(a.value), path); if (to) this.reads.add(to); return; }
    const values = a ? this.evaluate?.(path, a) : null;
    if (typeof values === "string") { const to = tree.named(values, path); if (to) this.reads.add(to); return; }
    const head = pattern.replace(/\\(.)/g, "$1").split("[^/]*")[0].replace(/^(?:\.?\/)+/, ""), all = this.tree.matching(TEXT).filter((p) => (head ? p.startsWith(head) : /^(scripts|places|ui|templates|mods)\//.test(p)));
    for (const p of all) (head ? this.reads : this.files).add(p);
    if (!head) this.open.push(`\`${path}:${n.loc.start.line}\``);
  }

  closure(roots, has = new Set(), lazy = null) {
    const out = new Set(), stack = [...roots].reverse();
    while (stack.length) {
      const path = stack.pop();
      if (out.has(path) || has.has(path)) continue;
      const kind = this.tree.kindOf(path);
      if (kind === "program") { this.programs.add(path); continue; }
      if (kind === "broken") { const { message } = this.tree.fault ?? {}; const m = /\((\d+):\d+\)$/.exec(message ?? ""); this.problem(path, m ? Number(m[1]) : 1, message?.replace(`${path}: `, "") ?? "cannot be read"); continue; }
      out.add(path);
      const f = this.read(path);
      for (let i = f.statics.length - 1; i >= 0; i--) stack.push(f.statics[i]);
      lazy?.push(...f.lazies, ...f.named);
    }
    return out;
  }

  run() {
    const order = [...new Set(this.game.refs.map((r) => r.path))].sort(), later = this.tree.matching(/^jobs\/.*\.m?js$/).sort();
    this.eager = this.closure(order, new Set(), later);
    this.order = order.filter((path) => this.eager.has(path));
    this.all = new Set(this.eager);
    for (const { text, path } of this.game.texts) later.push(...this.scriptsIn(text, path));
    const searched = new Set();
    let at = 0;
    do {
      for (; at < later.length; at++) for (const path of this.closure([later[at]], this.all, later)) this.all.add(path);
      for (const path of [...this.reads, ...this.files]) if (isData(path) && !searched.has(path)) { searched.add(path); strings(this.tree.data(path).value, (text) => later.push(...this.scriptsIn(text, path))); }
    } while (at < later.length);
    this.paths = [...this.all].sort();
    this.scripts = this.paths.filter(isScript);
    for (const { text, path } of this.game.texts) { const to = MEDIUM.test(text) ? this.tree.named(text, path) : null; if (to) this.local.add(to); }
    for (const path of this.programs) this.reads.add(path);
    for (const path of this.reads) this.files.add(path);
    if (this.open.length) this.notes.push(`${this.open.join(", ")} read${this.open.length === 1 ? "s" : ""} files whose names are made as the game runs, so the ${this.files.size} text files of the game go with the site`);
    return this;
  }
}
