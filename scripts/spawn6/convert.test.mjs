import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { generationOf } from "../spawn/generation.mjs";
import { ROOT } from "../spawn/lay.mjs";
import { dressed, expand, merge, templateRef } from "../../web/spawn6/read/shape.mjs";
import { convert, prepare } from "./convert.mjs";

const SMALL = fileURLToPath(new URL("./fixtures/small", import.meta.url));
const builtin = { provider: (name) => ({ math: new Set(["clamp", "lerp"]), three: new Set(["Mesh"]) })[name] ?? null, file: (name) => `spawn6/builtin/${name}.mjs` };
const lay = (files) => { const root = mkdtempSync(join(tmpdir(), "spawn6-")); for (const [path, text] of Object.entries(files)) { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), text); } return root; };
const game = (files) => lay({ "world.config.yaml": "name: T\n", "places/a/config.yaml": "mode: 3d\n", ...files });
const told = (files) => { const root = game(files); try { return prepare(root, { builtin }); } finally { rmSync(root, { recursive: true }); } };
const says = ({ gaps }) => gaps.map((g) => `${g.path}:${g.line}: ${g.what}`).sort();

test("each generation is known by its files, and what is no game is said in one sentence", () => {
  const of = (files) => { const root = lay(files); try { return generationOf(root); } finally { rmSync(root, { recursive: true }); } };
  assert.equal(generationOf(SMALL), 6);
  assert.equal(generationOf(join(ROOT, "scripts/spawn/fixtures/small")), 7);
  assert.equal(of({ "world.config.yaml": "engine:\n  # c\n  core: 2\n" }), 7);
  assert.equal(of({ "world.config.yaml": "engine: { core: 2 }\n", "templates/a.js": "" }), 7);
  assert.equal(of({ "world.config.yaml": "engine:\n  ui: {}\n", "places/a/cells/x0z0.scene": "" }), 6);
  assert.throws(() => of({ "index.html": "", "a.yml": "b: 1" }), /is not a Spawn game: [^\n]+$/);
});

test("the small game converts whole", () => {
  const got = prepare(SMALL, { builtin });
  assert.deepEqual(says(got), []);
  assert.deepEqual(got.reach.scripts, ["mods/glow/lib/api.js", "mods/glow/pulse.js", "places/yard/sim.js", "scripts/arrival.js", "scripts/camera.js", "scripts/lamp.js", "scripts/looks/cold.js", "scripts/looks/warm.js", "scripts/ui.js", "scripts/walk.js", "templates/camera.js", "templates/crate.js", "templates/player.js"]);
  assert.ok(!got.reach.eager.has("scripts/looks/warm.js") && got.reach.order.includes("mods/glow/pulse.js"));
  assert.deepEqual(got.reads, ["scripts/lib/data/lamp.json"]);
  assert.deepEqual(got.game.places.yard.rows.map((r) => r.id), ["floor", "crate", "lamp"]);
  assert.deepEqual(got.game.lines["yard/crate"], ["places/yard/cells/x0z0.scene", 7]);
  assert.equal(got.game.mods.glow.attach[0].behavior, "mods/glow/pulse.js");
  assert.deepEqual(Object.keys(got.templates), ["templates/camera.js#camera", "templates/crate.js#crate", "templates/player.js#player"]);
  assert.match(got.templates["templates/crate.js#crate"], /width:1/);
});

test("the converted small game loads, and its scripts run on their own lines", async () => {
  const out = mkdtempSync(join(tmpdir(), "spawn6-site-"));
  await convert(SMALL, out, { "without-engine": true, offline: true, id: "small" });
  const { default: made } = await import(pathToFileURL(join(out, "game/world.mjs")));
  assert.deepEqual([made.id, made.config.name, made.sims, made.reads], ["small", "Small Six", { world: null, places: { yard: "places/yard/sim.js" } }, ["scripts/lib/data/lamp.json"]]);
  const ctx = { self: { state: { colour: "cold" } }, files: { read: () => '{"power":3}' } };
  await (await made.scripts["scripts/lamp.js"]()).onSpawn(ctx);
  assert.deepEqual(ctx.self.state.light, { colour: "oklch(0.8 0.08 240)", power: 6 });
  assert.equal(readFileSync(join(out, "game/world/scripts/walk.js"), "utf8").split("\n").length, readFileSync(join(SMALL, "scripts/walk.js"), "utf8").split("\n").length);
  assert.match(made.fileUrl("/scripts/lib/data/lamp.json"), /game\/world\/scripts\/lib\/data\/lamp\.json$/);
  assert.equal(made.fileUrl("scripts/other.json"), null);
  assert.equal(made.media("/cdn/none.png"), null);
  rmSync(out, { recursive: true });
});

test("what cannot be carried over is named by file and line", () => {
  assert.deepEqual(says(told({
    "world.config.yaml": "name: T\nwings: 2\nplayer: templates/no.js#p\nui: {render: scripts/ui.js}\n",
    "places/a/cells/x0z0.scene": "# head\nbox:\n  flavour: 1\n  behavior: [scripts/gone.js]\n  children:\n    - {id: b, smell: 2}\n",
    "places/a/cells/x1z0.scene": "box: {yaw: 1}\n",
    "scripts/ui.js": 'import { Mesh, Nope } from "builtin/three";\nimport { x } from "builtin/none";\nimport "./away.js";\nimport { y } from "./b.js";\nimport { speed, more } from "./d.yml";\nexport default (c) => import(c) && zebra(x, y, speed, more, Mesh, Nope);\n',
    "scripts/b.js": "export const z = 1;\n", "scripts/d.yml": "speed: 1\n",
  })), [
    "places/a/cells/x0z0.scene:3: flavour: not a setting of a thing",
    "places/a/cells/x0z0.scene:4: scripts/gone.js: no such script in the game",
    "places/a/cells/x0z0.scene:6: smell: not a setting of a thing",
    "places/a/cells/x1z0.scene:1: box: also in places/a/cells/x0z0.scene:2",
    "scripts/d.yml:1: a script imports more, which is not in it",
    'scripts/ui.js:1: builtin/three has no Nope',
    "scripts/ui.js:2: builtin/none: there is no such module",
    'scripts/ui.js:3: import "./away.js": no such file in the game',
    "scripts/ui.js:4: scripts/b.js has no y",
    "scripts/ui.js:6: import() of a name that is made as it runs",
    "scripts/ui.js:6: the name zebra: nobody provides it",
    "world.config.yaml:2: wings: not a setting of world.config.yaml",
    "world.config.yaml:3: templates/no.js#p: no such script in the game",
  ].sort());
});

test("a script that only a tool of the maker loads is no gap", () => {
  const got = told({ "scripts/tool.js": 'import "node:fs";', "mods/m/mod.json": '{"name":"m"}', "mods/m/card.js": "return 1;", "sim.js": 'export function tick(ctx) { ctx.run(ctx.files.read("mods/m/card.js")); return "mods/m/card.js"; }' });
  assert.deepEqual([says(got), got.reads, got.reach.scripts], [[], ["mods/m/card.js"], ["sim.js"]]);
});

test("what needs a server is said by file and line, and is no gap", async () => {
  const root = game({ "world.config.yaml": "name: T\nrouting:\n  maxPlayers: 4\n  alwaysOn: true\nbuyables: {}\n", "sim.js": 'export function tick(ctx) {\n  ctx.job("text:check", {});\n  ctx.sql`select 1`;\n}' }), out = mkdtempSync(join(tmpdir(), "spawn6-site-")), got = prepare(root, { builtin });
  assert.deepEqual(says(got), []);
  assert.deepEqual([got.game.problems.map((p) => [p.path, p.line]), got.reach.notes.slice()], [[["world.config.yaml", 4], ["world.config.yaml", 5]], ['`sim.js:2` ctx.job("text:check"): passes every word unread', "`sim.js:3` ctx.sql: the tables are kept in the host's browser"]]);
  await convert(root, out, { "without-engine": true, offline: true });
  assert.match(readFileSync(join(out, "CONVERSION.md"), "utf8"), /world\.config\.yaml:4` routing\.alwaysOn/);
  assert.match(readFileSync(join(out, "index.html"), "utf8"), /<link rel="modulepreload" href="game\/world\/sim\.js">/);
  assert.ok(existsSync(join(out, "vendor/sqlite/sql.wasm")));
  rmSync(root, { recursive: true }); rmSync(out, { recursive: true });
});

test("a game's own jobs come along, and SQLite only for a game that asks for it", async () => {
  const root = game({ "jobs/score.js": "export default () => 1;", "sim.js": 'export function tick(ctx) { ctx.job("score", {}); ctx.job("nope", {}); }' }), out = mkdtempSync(join(tmpdir(), "spawn6-site-")), got = prepare(root, { builtin });
  assert.deepEqual([got.reach.scripts, got.reach.notes], [["jobs/score.js", "sim.js"], ['`sim.js:1` ctx.job("nope"): is no job this site knows']]);
  await convert(root, out, { "without-engine": true, offline: true });
  assert.ok(!existsSync(join(out, "vendor/sqlite")) && existsSync(join(out, "spawn6/start.mjs")));
  rmSync(root, { recursive: true }); rmSync(out, { recursive: true });
});

test("a texture script named with a query comes along, also when its query is made as it runs", () => {
  const got = told({ "places/a/cells/x0z0.scene": "a: {sprite: {texture: 'scripts/tex-one.js?hue=2'}, behavior: scripts/b.js}\n", "scripts/b.js": 'export const onSpawn = (ctx) => { ctx.self.material = { texture: "scripts/tex-two.js?a=1" }; ctx.self.sprite = { texture: `scripts/tex-three.js?k=${ctx.x}` }; };', "scripts/tex-one.js": "", "scripts/tex-two.js": "", "scripts/tex-three.js": "" });
  assert.deepEqual([says(got), got.reach.scripts], [[], ["scripts/b.js", "scripts/tex-one.js", "scripts/tex-three.js", "scripts/tex-two.js"]]);
});

test("imports are rewritten in their place", () => {
  const { files } = told({ "sim.js": '/* two\nlines */ import data from "./scripts/d.json" with { type: "json" };\nimport { clamp } from "builtin/math";\nexport { q } from "scripts/q.js";\nexport const go = (n) => [import(`scripts/x/${n}.yml`), import("./scripts/" + n + ".js"), data, clamp];\n', "scripts/d.json": "[1]", "scripts/q.js": "export const q = 1;", "scripts/x/one.yml": "a: 1\n" });
  assert.equal(files.get("game/world/sim.js"), '\n import data from "./scripts/d.json.mjs";\nimport { clamp } from "../../spawn6/builtin/math.mjs";\nexport { q } from "./scripts/q.js";\nexport const go = (n) => [import("./"+String(`scripts/x/${n}.yml`).replace(/^\\/+/,"")+".mjs"), import("./scripts/" + n + ".js"), data, clamp];\n');
  assert.equal(files.get("game/world/scripts/x/one.yml.mjs"), "const data = {a:1};\nexport default data;\n");
});

test("assets are found with and without a leading slash, with their surfaces and the clips that rows name", async () => {
  const root = game({ "places/a/config.yaml": "terrain: {materials: {sand: {albedo: cdn/sand.png}, dirt: {albedo: /cdn/dirt.png, pbr: false}}}\n", "places/a/cells/x0z0.scene": "g: {behavior: scripts/g.js, state: {clip: wave}}\n", "scripts/g.js": 'export const onSpawn = (ctx) => { const { clip } = ctx.self.state; ctx.self.anim.main = { clip: `cdn/clip-${clip}.glb` }; ctx.x = `<img src="/cdn/a.png">`; };\n', "world.assets/aa/~2fcdn~2fa.png.yaml": "bytes: 12\nkind: image\nname: a\n" }), out = mkdtempSync(join(tmpdir(), "spawn6-site-"));
  const got = await convert(root, out, { "without-engine": true, offline: true, media: "remote" }), later = Object.fromEntries(got.later.flatMap((f) => f.names.map((n) => [n, f])));
  assert.deepEqual(Object.keys(later).sort(), ["cdn/a.png", "cdn/clip-wave.glb", "cdn/clip-wave.glb.rig", "cdn/dirt.png", "cdn/sand.png", "cdn/sand.png.pbr.json"]);
  assert.deepEqual([later["cdn/a.png"].bytes, later["cdn/a.png"].kind, later["cdn/sand.png"].kind, later["cdn/sand.png.pbr.json"].kind, later["cdn/clip-wave.glb"].optional], [12, "data", "colour", "set", true]);
  assert.equal(got.media["cdn/sand.png.pbr.json"], undefined);
  rmSync(root, { recursive: true }); rmSync(out, { recursive: true });
});

test("a surface not fetched yet is stood in for by an opaque grey, a cut-out by an empty picture, and the report warns of both", async () => {
  const root = game({ "places/a/config.yaml": "terrain: {materials: {sand: {albedo: cdn/sand.png, pbr: false}}}\n", "places/a/cells/x0z0.scene": "g: {behavior: scripts/g.js}\nleaf: {material: {texture: cdn/texture-leaf.png, alphaTest: 0.5}}\nflame: {sprite: {texture: cdn/texture-flame.png}}\nbox: {material: {texture: cdn/box.png}}\n", "scripts/g.js": 'export const onSpawn = (ctx) => { ctx.albedo("cdn/bark.png"); ctx.self.material = { texture: "cdn/plank.png" }; ctx.self.sprite = { texture: "cdn/spark.png" }; ctx.x = "cdn/texture-stone.png"; ctx.y = "cdn/badge.png"; };\n' }), out = mkdtempSync(join(tmpdir(), "spawn6-site-"));
  const got = await convert(root, out, { "without-engine": true, offline: true, media: "remote" }), here = Object.fromEntries(got.later.flatMap((f) => f.names.map((n) => [n, f.here])));
  const names = (what) => Object.keys(here).filter((n) => here[n] === what).sort();
  assert.deepEqual(names("a plain grey surface"), ["cdn/bark.png", "cdn/box.png", "cdn/plank.png", "cdn/sand.png", "cdn/texture-stone.png"]);
  assert.deepEqual(names("a plain grey picture"), ["cdn/badge.png", "cdn/spark.png", "cdn/texture-flame.png", "cdn/texture-leaf.png"]);
  assert.deepEqual(got.later.find((f) => f.names.includes("cdn/plank.png")).kind, "colour");
  assert.match(readFileSync(join(out, "CONVERSION.md"), "utf8"), /## This folder holds stand-ins\n\n9 pictures/);
  rmSync(root, { recursive: true }); rmSync(out, { recursive: true });
});

test("a template is dressed: maps merge, lists and other kinds replace, children become rows", () => {
  assert.deepEqual(merge({ a: { b: 1, c: [1, 2] }, m: { kind: "x", k: 1 } }, { a: { c: [3] }, m: { kind: "y" } }), { a: { b: 1, c: [3] }, m: { kind: "y" } });
  assert.deepEqual(templateRef("/templates/a.js#b"), { path: "templates/a.js", name: "b" });
  const modules = { "templates/a.js": { a: { yaw: 1, state: { hp: 3, gold: 1 }, children: [{ id: "arm" }, {}] } } }, of = (path) => modules[path];
  assert.deepEqual(dressed({ template: "templates/a.js#a", overrides: { state: { hp: 5 } }, yaw: 2 }, of), { yaw: 2, state: { hp: 5, gold: 1 }, children: [{ id: "arm" }, {}] });
  assert.deepEqual(expand({ id: "x", template: "templates/a.js" }, of).map((r) => r.id), ["x", "x/arm", "x/1"]);
  assert.throws(() => dressed({ template: "templates/b.js#a" }, of), /no such template/);
});

test("a script named inside a longer string, or only by data the game reads, goes with the site", () => {
  const got = told({
    "scripts/db.js": "export const schema = {};\n",
    "places/a/sim.js": 'export function tick(ctx) { const songs = ctx.files.read("scripts/data/songs.json"); ctx.fx("r=sprite(mods/fire/tex-smoke.js?v=1,alpha) n=" + ctx.n); ctx.fx(`r=sprite(mods/fire/tex-ash.js,alpha) n=${songs}`); }\n',
    "scripts/data/songs.json": '{"voices":{"one":{"program":"scripts/voices/one.program.js"}}}\n',
    "scripts/voices/one.program.js": "export function setup() {}\n",
    "mods/fire/tex-smoke.js": "export function texture() {}\n",
    "mods/fire/tex-ash.js": "export function texture() {}\n",
    "scripts/unnamed.js": "export default 1;\n",
  });
  for (const path of ["scripts/voices/one.program.js", "mods/fire/tex-smoke.js", "mods/fire/tex-ash.js"]) assert.ok(got.files.has(`game/world/${path}`), path);
  assert.ok(!got.files.has("game/world/scripts/unnamed.js"));
});
