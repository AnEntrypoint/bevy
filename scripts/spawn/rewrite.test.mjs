import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { pathToFileURL } from "node:url";
import * as contract from "../../web/spawn/core/contract.mjs";
import { build } from "./build.mjs";
import { Library } from "./library.mjs";
import { readGame } from "./read.mjs";
import { Rules } from "./rules.mjs";
import { World } from "./world.mjs";

const CORE = {
  "core/run.mjs": `export * from "${pathToFileURL(join(import.meta.dirname, "../../web/spawn/core/run.mjs")).href}";`,
  "net/authority.mjs": 'export const mine = new Set(); export const runs = (t) => (t === null || mine.has(t) ? 1 : 0); export const hasAuthority = (t) => mine.has(t);',
  "core/world.mjs": 'import { run } from "./run.mjs"; export const log = []; export const things = []; export const modules = new Map(); export const time = { now: 1, scale: 1 };\n' +
    'export const thing = (name, fields) => { const make = (o, at) => new Proxy(o, { set(q, k, v) { log.push([at + "." + String(k), run.rule, run.add, run.thing?.name ?? null]); run.add = 0; q[k] = v; return true; }, get(q, k) { const v = q[k]; return v && typeof v === "object" && !(v instanceof Set) && k !== "raw" ? (v.view ??= make(v, at + "." + String(k))) : v; } }); const t = make({ name, ...fields }, name); things.push(t); return t; };\n' +
    'export const havingAt = (site, ...names) => things.filter((t) => names.every((n) => typeof n !== "string" || n.split("/").reduce((o, k) => o?.[k], t) !== undefined)); export const changedAt = havingAt, goneAt = havingAt, crossedAt = havingAt; export const nearAt = (site, t, r, ...names) => havingAt(site, ...names);\n' +
    'export const spawnAt = (site, what) => { log.push(["spawn", run.rule, site.path + ":" + site.line, run.thing?.name ?? null]); return what; }; export const destroy = (t) => log.push(["destroy " + t.name, run.rule, 0, run.thing?.name ?? null]);\n' +
    'export const drop = (o, k) => { log.push(["drop " + k, run.rule, 0, run.thing?.name ?? null]); delete o[k]; return true; }; export const within = (k, o) => { log.push(["within " + k, run.rule, 0, null]); return k in o; }; export const random = () => 0.5; export const handlers = []; export const on = (name, fn) => { handlers.push(fn); };\n' +
    'export const module = (path, exports, facts) => { modules.set(path, { exports, facts, rule: run.rule }); }; export const later = async (path, load) => load(); export const having = havingAt, changed = havingAt, gone = havingAt, near = nearAt; export { Date as Date };\nconst Date = globalThis.Date;',
  "net/players.mjs": 'export let me = null; export const setMe = (t) => { me = t; };',
  "device/device.mjs": 'export const pointer = { down: false, x: 0 }; export const canvas = { width: 10, height: 10 };',
  "draw/gpu.mjs": 'export const mainCamera = null; export const gpu = {};',
};

async function made(files, core = {}, names = contract.names) {
  const root = mkdtempSync(join(tmpdir(), "spawn-rewrite-")), game = join(root, "in"), site = join(root, "out");
  const lay = (dir, all) => { for (const [path, text] of all) { mkdirSync(dirname(join(dir, path)), { recursive: true }); writeFileSync(join(dir, path), text); } };
  lay(game, Object.entries(files));
  lay(site, Object.entries({ ...CORE, ...core }).map(([path, text]) => ["spawn/" + path, text]));
  writeFileSync(join(site, "package.json"), '{"type":"module"}');
  const world = new World(game, new Library(root, [])), said = readGame(world);
  const got = await build({ world, game: said, names, rewriteFrom: contract.rewriteFrom, out: (p) => `game/world/${p}`, threadOut: (p) => `game/worker/${p}` });
  lay(site, got.files);
  const load = (path) => import(pathToFileURL(join(site, path)).href);
  const { run } = await load("spawn/core/run.mjs");
  Object.assign(run, { rule: 2, add: 0, thing: null, dt: 0 });
  return { got, said, load, world: await load("spawn/core/world.mjs"), run, players: await load("spawn/net/players.mjs"), authority: await load("spawn/net/authority.mjs"), device: await load("spawn/device/device.mjs"), done: () => rmSync(root, { recursive: true, force: true }), text: (path) => got.files.get(`game/world/${path}`) };
}

const PIECE = 'export const schema = { hp: "f32", go: "stick", fire: "button", x: "f32" };\n';
const INPUT = 'export const value = { stick: { right: "f32", forward: "f32" }, button: { held: "u1", pressed: "u1" } };\nexport function step() {}\n';
const base = (step, more = {}) => ({ "world.yml": "tools: [rule]\n", "piece.js": PIECE, "input/input.js": INPUT, "rule.js": step, "use.js": 'export const schema = "bool";\n', ...more });

test("a loop runs its lines for the things this device rules, and puts the rule back", async () => {
  const g = await made(base('export function step(dt) {\n  for (const t of having("piece")) {\n    t.piece.hp = 1;\n    if (t.piece.x > 5) continue;\n    t.piece.hp += 2;\n    t.piece.x += 3 * dt;\n  }\n}\n'));
  const a = g.world.thing("a", { piece: { hp: 0, x: 0 } }), b = g.world.thing("b", { piece: { hp: 0, x: 9 } });
  g.authority.mine.add(a);
  const { step } = await g.load("game/world/rule.js");
  g.run.rule = 7; g.run.thing = b;
  step(0.5);
  assert.deepEqual(g.world.log, [["a.piece.hp", 1, 0, "a"], ["a.piece.hp", 1, 1, "a"], ["a.piece.x", 1, 2, "a"], ["b.piece.hp", 0, 0, "b"]]);
  assert.deepEqual([g.run.rule, g.run.thing, g.run.add], [7, b, 0]);
  assert.equal(a.piece.x, 1.5);
  g.done();
});

test("what follows a question about this device is its player's act", async () => {
  const g = await made(base('export function step(dt) {\n  for (const t of having("piece")) {\n    t.piece.x = 1;\n    if (t !== me) continue;\n    t.piece.hp = 2;\n  }\n  for (const t of having("piece")) t.piece.x = t.piece.go.right;\n  for (const t of having("piece")) { const far = t.piece.fire.pressed ? 1 : 0; if (far) t.piece.hp = 4; t.piece.x = 6; }\n}\n'));
  const a = g.world.thing("a", { piece: { hp: 0, x: 0, go: { right: 3 }, fire: { pressed: true } } }), b = g.world.thing("b", { piece: { hp: 0, x: 0, go: { right: 0 }, fire: { pressed: false } } });
  g.players.setMe(a); g.authority.mine.add(b);
  (await g.load("game/world/rule.js")).step(0.1);
  assert.deepEqual(g.world.log.map((l) => l.slice(0, 2)), [["a.piece.x", 0], ["a.piece.hp", 2], ["b.piece.x", 1], ["a.piece.x", 2], ["b.piece.x", 2], ["a.piece.hp", 2], ["a.piece.x", 0], ["b.piece.x", 1]]);
  g.done();
});

const press = 'export const pointer = { down: true };';
test("a rule is put back after a return, a throw and a nested call", async () => {
  const g = await made(base('const hit = (t) => { if (pointer.down) t.piece.hp = 5; t.piece.x = 1; };\nexport function first() { for (const t of having("piece")) { hit(t); return t.name; } }\nexport function broken() { for (const t of having("piece")) { if (t.piece.x) throw new Error("no"); } }\nexport function step(dt) { for (const t of having("piece")) for (const o of near(t, 3, "piece")) { if (o === t) continue; o.piece.x = 2; } }\n'), { "device/device.mjs": press });
  const a = g.world.thing("a", { piece: { hp: 0, x: 0 } }), b = g.world.thing("b", { piece: { hp: 0, x: 0 } });
  g.authority.mine.add(b); const rule = await g.load("game/world/rule.js");
  g.run.rule = 1;
  assert.equal(rule.first(), "a");
  assert.deepEqual(g.world.log.splice(0).map((l) => l.slice(0, 2)), [["a.piece.hp", 2], ["a.piece.x", 0]]);
  assert.throws(() => rule.broken()); assert.equal(g.run.rule, 1); assert.equal(g.run.thing, null);
  rule.step(0.1);
  assert.deepEqual(g.world.log.map((l) => [l[0], l[1], l[3]]), [["b.piece.x", 0, "b"], ["a.piece.x", 1, "a"]]);
  g.done();
});

const late = 'export const gates = []; export const wait = () => new Promise((ok, no) => gates.push({ ok, no }));\n';
const next = () => new Promise((ok) => setImmediate(ok));

test("a line after an await runs on the device that ran the line before it", async () => {
  const g = await made(base('import { wait } from "./wait.js";\nexport async function step() {\n  for (const t of having("piece")) {\n    t.piece.x = 1;\n    await wait();\n    t.piece.x = 2;\n    if (pointer.down) t.piece.hp = 3;\n    t.piece.x = 4;\n  }\n}\nexport async function broken() { for (const t of having("piece")) { try { await wait(); } catch (e) { t.piece.x = 5; } } }\n', { "wait.js": late }), { "device/device.mjs": press });
  const a = g.world.thing("a", { piece: { hp: 0, x: 0 } }), b = g.world.thing("b", { piece: { hp: 0, x: 0 } });
  g.authority.mine.add(a);
  const rule = await g.load("game/world/rule.js"), { gates } = await g.load("game/world/wait.js");
  g.run.rule = 1;
  const done = rule.step();
  assert.deepEqual([g.run.rule, g.run.thing], [1, null]);
  g.run.rule = 3;
  gates.shift().ok();
  await next();
  assert.deepEqual([g.run.rule, g.run.thing], [2, null]);
  gates.shift().ok();
  await done;
  assert.deepEqual(g.world.log.map((l) => [l[0], l[1], l[3]]), [["a.piece.x", 1, "a"], ["a.piece.x", 1, "a"], ["a.piece.hp", 2, "a"], ["a.piece.x", 1, "a"], ["b.piece.x", 0, "b"], ["b.piece.x", 0, "b"], ["b.piece.hp", 2, "b"], ["b.piece.x", 0, "b"]]);
  g.world.log.length = 0;
  g.run.rule = 1; g.run.thing = null;
  const failed = rule.broken();
  gates.shift().no(new Error("no"));
  await next();
  gates.shift().no(new Error("no"));
  await failed;
  assert.deepEqual(g.world.log.map((l) => [l[0], l[1], l[3]]), [["a.piece.x", 1, "a"], ["b.piece.x", 0, "b"]]);
  g.done();
});

test("overlapping async steps and arrows keep their own rule, and an await keeps its value", async () => {
  const g = await made(base('import { wait } from "./wait.js";\nexport const one = async (t) => { const v = await wait(); t.piece.x = v; return (await (v + 1)) + await(v); };\nexport function step() {}\n', { "wait.js": late }));
  const a = g.world.thing("a", { piece: { x: 0 } });
  const rule = await g.load("game/world/rule.js"), { gates } = await g.load("game/world/wait.js");
  g.run.rule = 1; g.run.thing = a;
  const first = rule.one(a);
  g.run.rule = 0; g.run.thing = null;
  const second = rule.one(a);
  gates.shift().ok(5);
  gates.shift().ok(7);
  assert.deepEqual([await first, await second], [11, 15]);
  assert.deepEqual(g.world.log.map((l) => [l[1], l[3]]), [[1, "a"], [0, null]]);
  g.done();
});

test("a step called with nothing runs for the time of the tick", async () => {
  const g = await made(base('import { step as inner } from "./glue.js";\nexport function step() { inner(); }\n', { "glue.js": 'export const seen = [];\nexport function step(span) { seen.push(span); }\n', "piece.js": PIECE + 'export const seen = [];\nexport function step(t, dt) { seen.push([t, dt]); }\n', "one.js": 'export const schema = "bool";\nexport function step(t) { t.piece.x = 1; }\n', "use.yml": "a thing:\n  piece: {}\n  one: true\n" })), glue = await g.load("game/world/glue.js"), piece = await g.load("game/world/piece.js");
  g.run.dt = 0.25;
  (await g.load("game/world/rule.js")).step(); glue.step(2);
  piece.step(null); piece.step(null, 3);
  assert.deepEqual([glue.seen, piece.seen], [[0.25, 2], [[null, 0.25], [null, 3]]]);
  assert.doesNotMatch(g.text("one.js"), /run\.dt/);
  assert.deepEqual([g.got.facts.get("piece.js").step, g.got.facts.get("rule.js").step], ["each", "tool"]);
  g.done();
});

test("a thread asks again for a file that did not come, and says when its files are all here", async () => {
  const g = await made(base('export function step() { new Worker("thread.js"); }\n', { "thread.js": 'onmessage = () => import("./late.js");\n', "late.js": "export const late = 1;\n" }), { "device/device.mjs": "export class Worker {}\n" });
  assert.match(g.got.files.get("game/worker/thread.js"), /import\{again as \$again\}from"\.\.\/\.\.\/spawn\/device\/again\.mjs";onmessage = \(\) => \$again\(\(\)=>import\("\.\/late\.js"\)\);/);
  assert.match(g.text("thread.js"), /canvases\.mjs";\nimport"[^"]*spawn\/device\/started\.mjs";\nimport"[^"]*worker\/thread\.js";/);
  g.done();
});

test("weak keys take things on the page, and stay the browser's in a thread", async () => {
  const weak = Object.fromEntries(["WeakMap", "WeakSet", "WeakRef"].map((name) => [name, "core/weak.mjs"]));
  const g = await made(base('export const kept = new WeakMap();\nexport const own = (WeakSet) => new WeakSet();\nexport function step() { new Worker("thread.js"); }\n', { "thread.js": "const seen = new WeakMap();\nonmessage = (e) => seen.set(e, 1);\n" }), { "device/device.mjs": "export class Worker {}\n", "core/weak.mjs": "export class WeakMap extends Map {}\nexport class WeakSet extends Set {}\nexport class WeakRef {}\n" }, { ...contract.names, ...weak });
  const rule = await g.load("game/world/rule.js");
  assert.equal(rule.kept.set(7, "a thing").get(7), "a thing");
  assert.ok(rule.own(Array) instanceof Array);
  assert.doesNotMatch(g.got.files.get("game/worker/thread.js"), /import/);
  g.done();
});

test("a thing is asked for a property the game never reaches, and a dead branch of a shader function goes", async () => {
  const g = await made(base('import { ground } from "./said.js";\nexport const asks = (t) => "bones" in t;\nexport const own = () => { const o = { a: 1 }; return "a" in o; };\nexport const text = () => `${ground.wgsl}`;\nexport function step() {}\n', { "land.js": "export const size = 1;\n", "said.js": 'import * as GROUND from "./land.js";\nexport function ground(x) { if (GROUND.lies === undefined) return 0; return GROUND.lies(x); }\n' })), rule = await g.load("game/world/rule.js");
  assert.equal(rule.asks({ bones: 1 }), true); assert.equal(rule.own(), true);
  assert.deepEqual(g.world.log, [["within bones", 2, 0, null]]);
  assert.deepEqual(g.got.report, []);
  assert.match(rule.text(), /return 0/); assert.doesNotMatch(rule.text(), /lies/);
  g.done();
});

test("the outermost loop over things says who runs its lines, and leaving it keeps that until the function ends", async () => {
  const g = await made(base(`import { touches } from "./list.js";
export function step() {
  for (const t of having("piece")) { t.piece.hp = 1; for (const o of having("other")) { o.other.hp = 1; if (o.other.hp) break; } t.piece.hp = 2; }
  for (const c of touches) c.piece.hp = 3;
  for (const t of having("piece")) if (t.name === "b") { break; }
  for (const o of having("other")) o.other.hp = 4;
  g.last.piece.hp = 5;
}
export function quiet() { for (const t of having("piece")) { if (t.name === "b") break; } g.last.piece.hp = 6; }
export function ends() { for (const t of having("piece")) { if (t.name === "z") break; } g.last.piece.hp = 7; }
const g = globalThis.keeping = {};
`, { "list.js": 'export const touches = withAuthority([globalThis.touched], (c) => c.judge);\n' }), { "net/authority.mjs": CORE["net/authority.mjs"] + ' export const withAuthority = (list) => list;' });
  globalThis.touched = null;
  const rule = await g.load("game/world/rule.js"), list = await g.load("game/world/list.js"), a = g.world.thing("a", { piece: { hp: 0 } }), b = g.world.thing("b", { piece: { hp: 0 } }), o = g.world.thing("o", { other: { hp: 0 } });
  g.authority.mine.add(b); list.touches[0] = b; globalThis.keeping.last = a; g.run.rule = 1;
  g.world.log.length = 0; rule.step();
  assert.deepEqual(g.world.log, [["a.piece.hp", 0, 0, "a"], ["o.other.hp", 0, 0, "o"], ["a.piece.hp", 0, 0, "a"], ["b.piece.hp", 1, 0, "b"], ["o.other.hp", 1, 0, "o"], ["b.piece.hp", 1, 0, "b"], ["b.piece.hp", 1, 0, "b"], ["o.other.hp", 0, 0, "o"], ["a.piece.hp", 1, 0, null]]);
  assert.equal(g.run.rule, 1);
  g.authority.mine.delete(b); g.world.log.length = 0; rule.quiet(); rule.ends();
  assert.deepEqual(g.world.log, [["a.piece.hp", 0, 0, null], ["a.piece.hp", 1, 0, null]]);
  assert.equal(g.run.rule, 1);
  g.done();
});

test("a schema of is alone is a property with a field is, and one of is beside its options is one value", async () => {
  const types = { stick: { input: true, fields: { right: "f32" } } }, of = (schema) => new Rules(null, [], { "water/hull": { schema } }, types);
  assert.ok(of({ is: "bool" }).fields.has("is") && !of({ is: "bool" }).fields.has("hull"));
  assert.deepEqual([...of({ is: "stick" }).inputs.keys()], ["is"]);
  for (const one of [{ is: "f32", min: 0, max: 1 }, { is: "f32", has: "at" }, "f32", ["a", "b"]]) { const { fields } = of(one); assert.ok(fields.has("hull") && !fields.has("is"), JSON.stringify(one)); }
  assert.ok(of({ is: "bool", starts: "f32" }).fields.has("starts"));
  const g = await made(base('export function step() { for (const t of having("wet")) { const w = t.wet; w.is = 1; } }\n', { "wet.js": 'export const schema = { is: "bool" };\n' }));
  const a = g.world.thing("a", { wet: { is: 0 } }), b = g.world.thing("b", { wet: { is: 0 } });
  g.authority.mine.add(b); g.run.rule = 1;
  (await g.load("game/world/rule.js")).step();
  assert.deepEqual(g.world.log, [["a.wet.is", 0, 0, "a"], ["b.wet.is", 1, 0, "b"]]);
  g.done();
});

test("what draws a thing brings its size", async () => {
  const drawn = 'export const schema = "bool";\n', g = await made(base("export function step() {}\n", { "size.js": 'export const schema = "vec3f"; export const starts = [1, 1, 1];\n', "box.js": drawn + "export function mesh(m) {}\n", "quad.js": drawn + 'export const vertexCount = 6; export const requires = ["use"];\n', "ground.js": drawn + "export const chunkSize = 16; export function mesh(m) {}\n", "scene.yml": "a:\n  box: true\nb:\n  quad: true\nc:\n  ground: true\n" }));
  const { properties } = g.got;
  assert.deepEqual([properties.box.requires, properties.quad.requires, properties.ground.requires, properties.size.path], [["size"], ["use", "size"], undefined, "size.js"]);
  g.done();
});

test("delete, in, random, spawn, ++ and values of sums", async () => {
  const g = await made(base('export function step(dt) {\n  const t = [...having("piece")][0];\n  const n = t.piece.hp++, m = ++t.piece.hp, k = (t.piece.hp += 2);\n  const plain = { a: 1 }; delete plain.a; plain.q ??= 0; plain.q++;\n  const has = "piece" in t; delete t.use; delete t?.use;\n  spawn({ piece: { hp: Math.random() } });\n  return [n, m, k, has, plain.q, "z" in plain];\n}\n'));
  g.world.thing("a", { piece: { hp: 1, x: 0 }, use: true });
  assert.deepEqual((await g.load("game/world/rule.js")).step(0.1), [1, 3, 5, true, 1, false]);
  assert.deepEqual(g.world.log.map((l) => l[0]), ["a.piece.hp", "a.piece.hp", "a.piece.hp", "within piece", "drop use", "drop use", "spawn"]);
  assert.equal(g.world.log.at(-1)[2], "rule.js:6");
  g.done();
});

test("lines keep their numbers, comments go, and a later file brings its properties", async () => {
  const g = await made(base('// one\n/* two\n   three */ export function step(dt) {}\nexport const at = new Error("x").stack;\nexport const more = () => import("./more.js");\n', { "more.js": 'export const run = () => spawn({ "deep/thing": { a: 1 } });\n', "deep/thing.js": 'export const schema = { a: "f32" };\n' }));
  assert.match((await g.load("game/world/rule.js")).at, /rule\.js:4:/);
  assert.doesNotMatch(g.text("rule.js"), /one|two|three/);
  assert.deepEqual(g.world.modules.get("rule.js").facts, { step: "tool", game: true });
  assert.equal(g.got.report.length, 0); assert.equal(g.got.unknown.length, 0);
  assert.equal(typeof (await (await g.load("game/world/rule.js")).more()).run, "function");
  g.done();
});

test("a function is WGSL where its text is asked for, before the file's top runs", async () => {
  const g = await made(base('export const shader = `${mix.wgsl}`;\nfunction mix(a, b) { return ((a * 3) ^ b) >>> 1; }\nexport function step() {}\n'));
  assert.match((await g.load("game/world/rule.js")).shader, /fn mix\(a: f32, b: f32\) -> u32/);
  g.done();
});

test("shader text may call by its own name what a function brings along", async () => {
  const g = await made(base('const twice = (a) => a * 2, once = (a) => a + 1;\nconst both = (a) => twice(a) + once(a);\nexport const shader = `fn f() -> f32 { return both(1.0) + twice(2.0); } ${both.wgsl}`;\nexport function step() {}\n'));
  const { shader } = await g.load("game/world/rule.js");
  assert.equal(shader.match(/fn twice\(/g).length, 1);
  assert.match(shader, /fn twice_\w+\(/); assert.doesNotMatch(shader, /fn once\(/);
  g.done();
});

test("what nobody provides is said by file and line", async () => {
  const g = await made({ "world.yml": "tools: [rule, gone]\n", "rule.js": "export function step() {\n  frobnicate();\n}\n", "a.yml": "x:\n  nothing: 1\n" });
  assert.deepEqual(g.got.unknown.map((u) => [u.name, u.path, u.line]), [["frobnicate", "rule.js", 2]]);
  assert.deepEqual(g.said.problems.map((p) => p.path + ":" + p.line), ["world.yml:1", "a.yml:2"]);
  g.done();
});
