import * as acorn from "./vendor/acorn.mjs";

export function parse(text, path, comments = null) {
  try {
    return acorn.parse(text, { ecmaVersion: "latest", sourceType: "module", allowAwaitOutsideFunction: true, locations: true, ...(comments ? { onComment: comments } : {}) });
  } catch (error) {
    throw new Error(`${path}: ${error.message}`);
  }
}

const SKIP = new Set(["type", "start", "end", "loc", "binding", "up", "scope", "raw", "value", "name", "operator", "kind", "regex", "bigint", "kids"]);
const isNode = (v) => v !== null && typeof v === "object" && typeof v.type === "string";

export function children(node) {
  if (node.kids) return node.kids;
  const out = [];
  for (const key in node) {
    if (SKIP.has(key) && !(key === "value" && isNode(node.value))) continue;
    const v = node[key];
    if (Array.isArray(v)) { for (const item of v) if (isNode(item)) out.push(item); }
    else if (isNode(v)) out.push(v);
  }
  node.kids = out;
  return out;
}

export function walk(node, enter, leave) {
  if (enter(node) === false) return;
  for (const child of children(node)) walk(child, enter, leave);
  if (leave) leave(node);
}

export const isFunction = (n) => n.type === "FunctionDeclaration" || n.type === "FunctionExpression" || n.type === "ArrowFunctionExpression";

export function patternIds(pattern, out = []) {
  if (!pattern) return out;
  switch (pattern.type) {
    case "Identifier": out.push(pattern); break;
    case "ObjectPattern": for (const p of pattern.properties) patternIds(p.type === "RestElement" ? p.argument : p.value, out); break;
    case "ArrayPattern": for (const e of pattern.elements) patternIds(e, out); break;
    case "AssignmentPattern": patternIds(pattern.left, out); break;
    case "RestElement": patternIds(pattern.argument, out); break;
  }
  return out;
}

class Scope {
  constructor(up, node, fn) { this.up = up; this.node = node; this.fn = fn; this.names = new Map(); }
  find(name) { for (let s = this; s; s = s.up) { const b = s.names.get(name); if (b) return b; } return null; }
}

export function analyse(program) {
  const free = new Map(), top = new Scope(null, program, program), bindings = [];
  const declare = (scope, id, kind, more) => {
    let b = scope.names.get(id.name);
    if (!b) { b = { name: id.name, kind, id, scope, refs: [], writes: [], ...more }; scope.names.set(id.name, b); bindings.push(b); }
    id.binding = b;
    return b;
  };
  const functionScope = (s) => { while (s.node !== s.fn) s = s.up; return s; };
  const hoist = (body, scope) => {
    for (const s of body) {
      const d = s.type === "ExportNamedDeclaration" || s.type === "ExportDefaultDeclaration" ? s.declaration : s;
      if (!d) continue;
      if ((d.type === "FunctionDeclaration" || d.type === "ClassDeclaration") && d.id) declare(scope, d.id, d.type === "FunctionDeclaration" ? "function" : "class", { node: d });
      else if (d.type === "VariableDeclaration" && d.kind !== "var") declares(d, scope);
      else if (d.type === "ImportDeclaration") for (const p of d.specifiers) declare(scope, p.local, "import", { from: d.source.value, imported: p.type === "ImportSpecifier" ? p.imported.name ?? p.imported.value : p.type === "ImportDefaultSpecifier" ? "default" : "*" });
    }
  };
  const declares = (d, scope) => { for (const v of d.declarations) for (const id of patternIds(v.id)) declare(scope, id, d.kind, { declarator: v, node: v }); };
  const hoistVars = (node, scope) => walk(node, (n) => {
    if (n !== node && isFunction(n)) return false;
    if (n.type === "VariableDeclaration" && n.kind === "var") declares(n, scope);
  });
  const refer = (node, scope, write) => {
    const b = scope.find(node.name);
    if (b) { node.binding = b; b.refs.push(node); if (write) b.writes.push(node); }
    else { const list = free.get(node.name); if (list) list.push(node); else free.set(node.name, [node]); }
  };
  const target = (p, scope) => {
    if (!p) return;
    switch (p.type) {
      case "Identifier": refer(p, scope, true); break;
      case "ObjectPattern": for (const q of p.properties) { if (q.type === "RestElement") target(q.argument, scope); else { if (q.computed) visit(q.key, scope); target(q.value, scope); } } break;
      case "ArrayPattern": for (const e of p.elements) target(e, scope); break;
      case "AssignmentPattern": target(p.left, scope); visit(p.right, scope); break;
      case "RestElement": target(p.argument, scope); break;
      default: visit(p, scope);
    }
  };
  const defaults = (p, scope) => {
    if (!p) return;
    if (p.type === "AssignmentPattern") { defaults(p.left, scope); visit(p.right, scope); }
    else if (p.type === "ObjectPattern") for (const q of p.properties) { if (q.type === "RestElement") continue; if (q.computed) visit(q.key, scope); defaults(q.value, scope); }
    else if (p.type === "ArrayPattern") for (const e of p.elements) defaults(e, scope);
  };
  const visit = (n, scope) => {
    if (!n) return;
    n.scope = scope;
    if (isFunction(n)) {
      const s = new Scope(scope, n, n);
      if (n.type === "FunctionExpression" && n.id) declare(s, n.id, "function", { node: n });
      for (const p of n.params) for (const id of patternIds(p)) declare(s, id, "param", { fn: n, index: n.params.indexOf(p) });
      for (const p of n.params) { p.up = n; defaults(p, s); }
      if (n.body.type === "BlockStatement") { hoist(n.body.body, s); hoistVars(n.body, s); n.body.scope = s; for (const c of n.body.body) { c.up = n.body; visit(c, s); } n.body.up = n; }
      else { n.body.up = n; visit(n.body, s); }
      return;
    }
    const each = (inner = scope) => { for (const c of children(n)) { c.up = n; visit(c, inner); } };
    switch (n.type) {
      case "Identifier": refer(n, scope, false); return;
      case "BlockStatement": case "StaticBlock": { const s = new Scope(scope, n, scope.fn); hoist(n.body, s); n.scope = s; each(s); return; }
      case "SwitchStatement": { const s = new Scope(scope, n, scope.fn); hoist(n.cases.flatMap((c) => c.consequent), s); n.discriminant.up = n; visit(n.discriminant, scope); for (const c of n.cases) { c.up = n; visit(c, s); } return; }
      case "ForStatement": case "ForInStatement": case "ForOfStatement": {
        const s = new Scope(scope, n, scope.fn), head = n.type === "ForStatement" ? n.init : n.left;
        if (head && head.type === "VariableDeclaration") { if (head.kind !== "var") declares(head, s); head.up = n; visit(head, s); }
        else if (n.type !== "ForStatement") { head.up = n; target(head, s); }
        else if (head) { head.up = n; visit(head, s); }
        for (const c of n.type === "ForStatement" ? [n.test, n.update, n.body] : [n.right, n.body]) if (c) { c.up = n; visit(c, s); }
        return;
      }
      case "CatchClause": { const s = new Scope(scope, n, scope.fn); for (const id of patternIds(n.param)) declare(s, id, "catch", {}); n.body.up = n; visit(n.body, s); return; }
      case "ClassDeclaration": case "ClassExpression": {
        let s = scope;
        if (n.type === "ClassExpression" && n.id) { s = new Scope(scope, n, scope.fn); declare(s, n.id, "class", { node: n }); }
        if (n.superClass) { n.superClass.up = n; visit(n.superClass, s); }
        n.body.up = n; for (const m of n.body.body) { m.up = n.body; visit(m, s); }
        return;
      }
      case "MethodDefinition": case "PropertyDefinition": if (n.computed) { n.key.up = n; visit(n.key, scope); } if (n.value) { n.value.up = n; visit(n.value, scope); } return;
      case "VariableDeclaration": for (const v of n.declarations) { v.up = n; v.scope = scope; defaults(v.id, scope); if (v.init) { v.init.up = v; visit(v.init, scope); } } return;
      case "AssignmentExpression": n.left.up = n; n.right.up = n; target(n.left, scope); if (n.operator !== "=" && n.left.type === "Identifier") n.left.reads = true; visit(n.right, scope); return;
      case "UpdateExpression": n.argument.up = n; target(n.argument, scope); return;
      case "MemberExpression": n.object.up = n; visit(n.object, scope); if (n.computed) { n.property.up = n; visit(n.property, scope); } return;
      case "Property": if (n.computed) { n.key.up = n; visit(n.key, scope); } n.value.up = n; visit(n.value, scope); return;
      case "LabeledStatement": n.body.up = n; visit(n.body, scope); return;
      case "BreakStatement": case "ContinueStatement": case "ImportDeclaration": return;
      case "MetaProperty": return;
      case "ExportNamedDeclaration":
        if (n.declaration) { n.declaration.up = n; visit(n.declaration, scope); }
        else if (!n.source) for (const p of n.specifiers) { p.local.up = p; p.up = n; refer(p.local, scope, false); }
        return;
      case "ExportAllDeclaration": return;
      default: each();
    }
  };
  hoist(program.body, top);
  hoistVars(program, top);
  program.scope = top;
  for (const s of program.body) { s.up = program; visit(s, top); }
  return { top, free, bindings };
}

export function exportsOf(program) {
  const out = new Map(), stars = [];
  for (const s of program.body) {
    if (s.type === "ExportNamedDeclaration") {
      if (s.declaration) {
        const d = s.declaration;
        if (d.type === "VariableDeclaration") { for (const v of d.declarations) for (const id of patternIds(v.id)) out.set(id.name, { local: id.name, declarator: v, node: s }); }
        else out.set(d.id.name, { local: d.id.name, node: s });
      } else for (const p of s.specifiers) {
        const exported = p.exported.name ?? p.exported.value, local = p.local.name ?? p.local.value;
        out.set(exported, s.source ? { from: s.source.value, imported: local, node: s } : { local, node: s });
      }
    } else if (s.type === "ExportDefaultDeclaration") out.set("default", { value: s.declaration, node: s });
    else if (s.type === "ExportAllDeclaration") {
      if (s.exported) out.set(s.exported.name ?? s.exported.value, { from: s.source.value, imported: "*", node: s });
      else stars.push(s.source.value);
    }
  }
  return { names: out, stars };
}
