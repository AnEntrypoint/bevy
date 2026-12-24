import { scriptPath } from "../read/shape.mjs";

const builtins = /^builtin\//;

export class Scripts {
  constructor(site, fault) {
    this.site = site;
    this.fault = fault;
    this.modules = new Map();
    this.coming = new Map();
    this.names = new WeakMap();
    this.loose = new Map();
    this.counters = [];
    this.arrived = [];
  }

  split(ref) {
    const text = scriptPath(typeof ref === "string" ? ref : ref?.script ?? ""), cut = text.indexOf("?");
    if (cut < 0) return { path: text, params: null };
    const params = {};
    for (const [key, value] of new Map(text.slice(cut + 1).split("&").map((p) => { const i = p.indexOf("="); return i < 0 ? [p, "true"] : [p.slice(0, i), decodeURIComponent(p.slice(i + 1))]; }))) params[key] = value !== "" && !Number.isNaN(+value) ? +value : value === "true" ? true : value === "false" ? false : value;
    return { path: text.slice(0, cut), params };
  }

  known(path) { return Object.hasOwn(this.site.scripts, path); }
  get(path) { return this.modules.get(path) ?? null; }

  need(path) {
    const module = this.modules.get(path);
    if (module === undefined && !builtins.test(path)) this.load(path);
    return module ?? null;
  }

  load(path) {
    if (this.modules.has(path)) return Promise.resolve(this.modules.get(path));
    let coming = this.coming.get(path);
    if (coming !== undefined) return coming;
    const open = this.site.scripts[path];
    if (open === undefined) coming = Promise.reject(new Error(`${path}: no such script in the game`));
    else coming = Promise.resolve().then(open).then((module) => { this.put(path, module); return module; });
    coming = coming.catch((error) => { this.modules.set(path, null); this.fault(error, { script: path, hook: "import" }); return null; });
    this.coming.set(path, coming);
    return coming;
  }

  put(path, module) {
    this.modules.set(path, module);
    for (const [key, rule] of Object.entries(module.scopes ?? {})) if (rule?.merge === "counter") this.counters.push({ kind: key.split(".")[0] === "world" ? "world" : "place", parts: key.split(".").slice(1) });
    this.arrived.push(path);
  }

  counts(row, path) {
    if (this.counters.length === 0) return false;
    const parts = path.split(".");
    return this.counters.some((c) => {
      const own = c.kind === row.kind ? c.parts : c.parts[0] === "players" && row.kind === "player" ? c.parts.slice(2) : c.parts[0] === "objects" && row.kind === "object" && (c.parts[1] === "*" || c.parts[1] === row.name) ? c.parts.slice(2) : null;
      return own !== null && own.length === parts.length && own.every((p, i) => p === "*" || p === parts[i]);
    });
  }

  refOf(fn, path) {
    let ref = this.names.get(fn);
    if (ref !== undefined) return ref;
    const module = path === null ? null : this.modules.get(path);
    for (const name in module ?? {}) if (module[name] === fn) { ref = `${path}#${name}`; break; }
    if (ref === undefined) { ref = `${path ?? ""}#~${this.loose.size}`; this.loose.set(ref, fn); }
    this.names.set(fn, ref);
    return ref;
  }

  clipOf(ref) {
    const loose = this.loose.get(ref);
    if (loose !== undefined) return loose;
    const at = ref.indexOf("#");
    return at < 0 ? null : this.need(scriptPath(ref.slice(0, at)))?.[ref.slice(at + 1)] ?? null;
  }
}
