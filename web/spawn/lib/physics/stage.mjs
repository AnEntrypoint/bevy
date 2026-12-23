import { registerHooks } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const OURS = dirname(fileURLToPath(import.meta.url));
const REPLACED = new Set(["core.js", "joints.js", "layout.js", "rest.js"]);
const ENGINE = "data:text/javascript,export let engine = null; export function setEngine(to) { engine = to; }";

export function opens(library) {
  const found = (path) => [path, resolve(path, path.split("/").pop() + ".js"), path + ".js", path + ".mjs"].find((file) => /\.m?js$/.test(file) && existsSync(file));
  registerHooks({
    resolve(name, context, next) {
      const from = context.parentURL ?? "", whose = /[?&]whose=(\w+)/.exec(from)?.[1];
      if (whose === undefined) return next(name, context);
      if (name === "spawn/core/engine.mjs") return { url: ENGINE, shortCircuit: true };
      const file = name.split("/").pop(), asker = dirname(fileURLToPath(from.split("?")[0]));
      const near = resolve(asker === OURS ? resolve(library, "physics") : asker, name);
      let path;
      if (name.startsWith("lib/")) path = found(resolve(library, name.slice(4)));
      else if (name.endsWith(".library.js")) path = resolve(library, "physics", file.replace(".library", ""));
      else path = near;
      if (whose === "ours" && !name.endsWith(".library.js") && path === resolve(library, "physics", file) && REPLACED.has(file)) path = resolve(OURS, file);
      if (path === undefined) throw new Error("no file for " + name + " asked by " + from);
      return { url: pathToFileURL(path).href + "?whose=" + whose, format: "module", shortCircuit: true };
    },
    load(url, context, next) {
      if (!/[?&]whose=/.test(url)) return next(url, context);
      return { format: "module", source: readFileSync(fileURLToPath(url.split("?")[0]), "utf8"), shortCircuit: true };
    },
  });
}

export async function physicsOf(whose, library) {
  const at = (file) => pathToFileURL(whose === "ours" && REPLACED.has(file) ? resolve(OURS, file) : resolve(library, "physics", file)).href + "?whose=" + whose;
  return { core: await import(at("core.js")), joints: await import(at("joints.js")) };
}

export class Stage {
  constructor({ core, joints }) {
    Object.assign(this, { core, joints, S: core.S, J: joints.J, list: [], held: [] });
    core.fresh();
    core.grow(core.S, core.BODY, 4096);
    core.S.cap = 4096;
    this.n = 1;
  }
  body(kind, shape, x, half, mass = 0, more = {}) {
    const { S, core } = this, i = this.n++;
    S.kind[i] = kind; S.shape[i] = shape; S.lock[i] = more.lock ?? 0; S.layer[i] = S.mask[i] = 1; S.born[i] = 1;
    S.x.set(x, i * 3); S.q.set([0, 0, 0, 1], i * 4); S.ext.set(half, i * 3);
    S.v.set(more.v ?? [0, 0, 0], i * 3); S.w.set(more.w ?? [0, 0, 0], i * 3);
    S.fr[i] = more.friction ?? 0.5; S.re[i] = more.bounce ?? 0; S.roll[i] = more.roll ?? 0;
    S.rad[i] = shape === core.BALL ? half[0] : shape === core.CAPSULE ? half[0] + half[1] : Math.hypot(...half);
    core.massOf(i, mass);
    this.list.push(i);
    return i;
  }
  joint(kind, a, b, at, axis, side, numbers = {}) {
    const { S, J, joints } = this, k = this.held.length, o = k * joints.JS;
    joints.reserve(k + 1);
    J.f.fill(0, o, o + joints.JS); J.on[k] = 0; J.a[k] = a; J.b[k] = b; J.kind[k] = kind;
    const from = (i) => at.map((c, n) => c - S.x[i * 3 + n]);
    J.f.set([...from(a), ...from(b), ...axis, ...(kind === joints.WHEEL ? side : axis), ...side, ...side, 0, 0, 0, 1], o);
    for (const [n, to] of Object.entries(numbers)) J.f[o + Number(n)] = to;
    this.held.push(k);
    return k;
  }
  step(dt = 1 / 60, parts = 2) {
    const { core, joints, S, list } = this;
    core.begin(); joints.begin();
    for (const i of list) core.active(i, S.kind[i] !== core.STATIC);
    for (const k of this.held) joints.active(k);
    core.sweep(list, list.length, dt);
    core.collide(dt);
    core.solve(dt, parts);
  }
  run(steps) { for (let k = 0; k < steps; k++) this.step(); }
  x(i) { return [...this.S.x.subarray(i * 3, i * 3 + 3)]; }
  v(i) { return [...this.S.v.subarray(i * 3, i * 3 + 3)]; }
}
