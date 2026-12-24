import { readFile } from "node:fs/promises";
import { createRequire, registerHooks } from "node:module";
import { pathToFileURL, fileURLToPath } from "node:url";
import { resolve } from "node:path";

const here = resolve(fileURLToPath(import.meta.url), "../../.."), [site, ticks = "300", place] = process.argv.slice(2), base = pathToFileURL(resolve(site)).href;
registerHooks({ resolve(spec, context, next) { if (spec.startsWith("builtin/")) return next(`${pathToFileURL(here).href}/${spec.endsWith(".mjs") ? spec : `${spec}.mjs`}`, context); const out = next(spec, context); return out.url.startsWith(`${base}/spawn6/`) ? { ...out, url: `${pathToFileURL(here).href}${out.url.slice(base.length + 7)}` } : out; } });
Object.assign(globalThis, { require: createRequire(import.meta.url), __dirname: here });
const net = globalThis.fetch;
globalThis.fetch = async (url, ...rest) => (String(url).startsWith("file:") ? new Response(await readFile(fileURLToPath(String(url)))) : net(url, ...rest));
const { createWorld } = await import("../world.mjs"), module = await import(`${base}/game/world.mjs`), game = module.default ?? module.game ?? module.site ?? module, faults = [];
const warn = console.warn, error = console.error;
console.log = console.warn = console.error = () => {};
const world = createWorld(game, {});
world.onFault((f) => faults.push(f));
const began = performance.now();
await world.load();
world.begin();
const loaded = performance.now(), me = world.join({ clientId: "me", userId: "u1", displayName: "Me", isLocal: true });
const names = Object.keys(world.root.data.inputs?.actions ?? {}), told = { spawned: 0, destroyed: 0, moved: 0, changed: 0, events: {} };
world.subscribe((b) => { for (const key of ["spawned", "destroyed", "moved", "changed"]) told[key] += b[key].length; for (const e of b.events) told.events[e.name] = (told.events[e.name] ?? 0) + 1; });
if (place) { world.transfer(me, place, null); for (let i = 0; i < 20; i++) { world.step(); await new Promise((r) => setImmediate(r)); } }
const from = { ...world.feetOf(me) };
const spent = [];
for (let i = 0; i < +ticks; i++) {
  const held = {}, pressed = {}, released = {}, pressedAt = {};
  names.forEach((name, k) => { const at = (i + k * 7) % 90; held[name] = at < 10; pressed[name] = at === 0; released[name] = at === 10; pressedAt[name] = world.now(); });
  world.input("me", { axes: { moveX: Math.sin(i / 40), moveY: 1, lookX: 0.01, lookY: 0 }, held, pressed, released, pressedAt, actionData: {}, pointer: { x: 0.5, y: 0.5, down: false } });
  const at = performance.now();
  world.step();
  spent.push(performance.now() - at);
  world.frame(1 / 30, 1);
  if (i % 10 === 0) await new Promise((r) => setImmediate(r));
}
await new Promise((r) => setTimeout(r, 20));
spent.sort((a, b) => a - b);
const round = (v) => +v.toFixed(3), kinds = {};
for (const row of world.byId.values()) kinds[row.kind] = (kinds[row.kind] ?? 0) + 1;
process.stdout.write(`${JSON.stringify({ loadMs: round(loaded - began), rows: kinds, allPlaces: world.placeNames(), places: [...world.lots.keys()], from, to: world.feetOf(me), place: me.place, medianMs: round(spent[spent.length >> 1]), p99Ms: round(spent[Math.floor(spent.length * 0.99)]), worstMs: round(spent.at(-1)), told, camera: [...world.view.position].map(round), faults: faults.map((f) => ({ message: f.message, script: f.script, line: f.line, hook: f.hook, count: f.count, stack: f.stack?.split("\n").slice(1, 4) })) }, null, 1)}\n`);
process.exit(0);
