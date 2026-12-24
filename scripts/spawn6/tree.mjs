import { extname, posix } from "node:path";
import { analyse, exportsOf, parse } from "../spawn/ast.mjs";
import { Library } from "../spawn/library.mjs";
import { literal } from "../spawn/literal.mjs";
import { World } from "../spawn/world.mjs";
import { readYaml } from "../spawn/yaml.mjs";

const SCRIPT = /\.m?js$/, DATA = /\.(ya?ml|json)$/;
export const bare = (text) => text.replace(/(\.m?js)\?[^#\s]*/, "$1");
export const isScript = (path) => SCRIPT.test(path);
export const isData = (path) => DATA.test(path);
export const modOf = (path) => path.match(/^mods\/[^/]+(?=\/)/)?.[0] ?? null;

export class Tree extends World {
  constructor(game) { super(game, new Library("", [])); this.said = new Map(); this.kinds = new Map(); }

  data(path) {
    let said = this.said.get(path);
    if (!said) {
      const text = this.text(path);
      if (/\.json$/.test(path)) { try { said = { value: JSON.parse(text), line: () => 1 }; } catch (error) { throw new Error(`${path}: ${error.message}`); } } else said = readYaml(text, path);
      this.said.set(path, said);
    }
    return said;
  }

  dataOf(text, path) { return readYaml(text, path); }

  module(path) {
    if (!isData(path)) return super.module(path);
    let m = this.modules.get(path);
    if (!m) {
      const text = `export default ${literal(this.data(path).value)};\n`, ast = parse(text, path);
      m = { path, text, ast, comments: [], scopes: analyse(ast), exports: exportsOf(ast), origin: "game", data: true };
      this.modules.set(path, m);
    }
    return m;
  }

  kindOf(path) {
    let kind = this.kinds.get(path);
    if (kind) return kind;
    if (isData(path)) kind = "data";
    else if (!isScript(path)) kind = "file";
    else {
      try { this.module(path); kind = "script"; }
      catch (error) {
        kind = "broken";
        if (/'return' outside of function/.test(error.message)) { try { parse(`(async()=>{${this.text(path)}\n})`, path); kind = "program"; } catch { kind = "broken"; } }
        if (kind === "broken") this.fault = error;
      }
    }
    this.kinds.set(path, kind);
    return kind;
  }

  find(spec, from) {
    const at = (path) => (path.startsWith("..") ? null : [path, ...(extname(path) ? [] : [`${path}.js`, `${path}.mjs`])].find((p) => this.files.has(p)) ?? null);
    if (/^builtin\//.test(spec)) return null;
    if (/^\.\.?\//.test(spec)) return at(posix.normalize(posix.join(posix.dirname(from), spec)));
    const bare = posix.normalize(spec.replace(/^\/+/, "")), mod = modOf(from);
    return (mod && at(`${mod}/${bare}`)) || at(bare);
  }

  named(ref, from) {
    const path = ref.replace(/[#?].*$/, "");
    if (!/^[\w./@ -]+\.\w+$/.test(path)) return null;
    const root = posix.normalize(path.replace(/^(?:\.?\/)+/, "")), mod = modOf(from);
    if (this.files.has(root)) return root;
    if (/^\.\.?\//.test(path)) return this.resolve(path, from);
    return mod && this.files.has(`${mod}/${root}`) ? `${mod}/${root}` : null;
  }
  matching(pattern) { return [...this.files].filter((path) => pattern.test(path)); }
}
