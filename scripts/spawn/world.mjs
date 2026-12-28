import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, extname, join, posix } from "node:path";
import { analyse, exportsOf, parse } from "./ast.mjs";

export const worldPathOf = (name) => (name.includes("/") ? name : `lib/${name}`);
export const propertyOf = (path) => (path.startsWith("lib/") && path.split("/").length === 2 ? path.slice(4) : path).replace(/\.m?js$/, "");

export function listFiles(root) {
  const out = [];
  const read = (dir) => {
    for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
      if (entry.name.startsWith(".")) continue;
      const path = dir ? `${dir}/${entry.name}` : entry.name;
      if (entry.isDirectory()) read(path); else if (entry.isFile() || (entry.isSymbolicLink() && statSync(join(root, path)).isFile())) out.push(path);
    }
  };
  read("");
  return out.sort();
}

export function gameFiles(root) {
  try {
    const out = execFileSync("git", ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "."], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], maxBuffer: 1 << 28 });
    const held = out.split("\0").filter((path) => path && !path.split("/").some((part) => part.startsWith("."))), here = new Set(listFiles(root));
    if (held.length) return held.filter((path) => here.has(path)).sort();
  } catch { return listFiles(root); }
  return listFiles(root);
}

export class World {
  constructor(game, library, replaced = new Map()) {
    this.game = game; this.library = library; this.replaced = replaced;
    this.files = new Set(gameFiles(game));
    this.modules = new Map(); this.known = new Map(); this.names = new Map(); this.amended = new Map();
  }
  origin(path) { if (this.files.has(path)) return "game"; const r = this.replaced.get(path); return r ? (r.file ? "ours" : "library") : this.library.has(path) ? "library" : null; }
  librarySource(path) { return this.replaced.get(path)?.library ?? path; }
  has(path) { return this.origin(path) !== null; }
  bytes(path) {
    const origin = this.origin(path);
    if (origin === "game") return this.amended.get(path) ?? readFileSync(join(this.game, path));
    if (origin === "ours") return readFileSync(this.replaced.get(path).file);
    if (origin === "library") return this.library.bytes(this.librarySource(path));
    throw new Error(`${path}: no such file in the game or the library`);
  }
  text(path) { return this.bytes(path).toString("utf8"); }

  module(path) {
    let m = this.modules.get(path);
    if (!m) {
      const text = this.text(path), comments = [], ast = parse(text, path, comments), scopes = analyse(ast);
      m = { path, text, ast, comments, scopes, exports: exportsOf(ast), origin: this.origin(path) };
      this.modules.set(path, m);
    }
    return m;
  }

  first(candidates) { return candidates.find((c) => this.files.has(c)) ?? candidates.find((c) => this.has(c)) ?? null; }
  resolve(spec, from) {
    const key = `${spec}\n${/^\.\.?\//.test(spec) ? dirname(from) : ""}`;
    let r = this.known.get(key);
    if (r === undefined) { r = this.find(spec, from); this.known.set(key, r); }
    return r;
  }
  find(spec, from) {
    if (/^\.\.?\//.test(spec)) { const path = posix.normalize(posix.join(posix.dirname(from), spec)); return path.startsWith("..") ? null : this.first(extname(path) ? [path] : [path, `${path}.js`, `${path}.mjs`]); }
    if (spec.startsWith("lib/")) {
      const name = spec.slice(4), last = name.split("/").at(-1);
      if (/\.\w+$/.test(name)) return this.first([spec, name]);
      return this.first([`${name}/${last}.js`, `${name}/${last}.mjs`, `lib/${name}.js`, `lib/${name}.mjs`, ...(name.includes("/") ? [`${name}.js`, `${name}.mjs`] : [])]);
    }
    return /\.\w+$/.test(spec) ? this.first([spec]) : this.first([`${spec}.js`, `${spec}.mjs`]);
  }
  property(name) { return this.first([`${name}.js`, ...(name.includes("/") ? [] : [`lib/${name}.js`])]); }

  exportNames(path) {
    let n = this.names.get(path);
    if (n) return n;
    this.names.set(path, (n = new Set()));
    const e = this.module(path).exports;
    for (const k of e.names.keys()) n.add(k);
    for (const s of e.stars) { const to = this.resolve(s, path); if (to && /\.m?js$/.test(to)) for (const k of this.exportNames(to)) if (k !== "default") n.add(k); }
    return n;
  }
  hasExport(path, name) { return this.exportNames(path).has(name); }

  definition(path, name, seen = new Set()) {
    if (seen.has(path + "\n" + name)) return null;
    seen.add(path + "\n" + name);
    const m = this.module(path), e = m.exports.names.get(name);
    if (!e) { for (const s of m.exports.stars) { const to = this.resolve(s, path), d = to && this.definition(to, name, seen); if (d) return d; } return null; }
    if (e.from !== undefined) { const to = this.resolve(e.from, path); return !to ? null : e.imported === "*" ? { path: to, namespace: true } : this.definition(to, e.imported, seen); }
    if (e.value) return { path, node: e.value };
    return this.binding(path, m.scopes.top.names.get(e.local), seen);
  }
  binding(path, b, seen = new Set()) {
    if (!b) return null;
    if (b.kind !== "import") return { path, binding: b };
    const to = this.resolve(b.from, path);
    return !to ? null : b.imported === "*" ? { path: to, namespace: true } : this.definition(to, b.imported, seen);
  }
}
