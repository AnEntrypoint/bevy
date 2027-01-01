import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fetchAssets, worldFiles } from "./assets.mjs";
import { analyse, parse } from "./ast.mjs";
import { convert, readArguments, ROOT } from "./convert.mjs";
import { Evaluator } from "./evaluate.mjs";
import { Library } from "./library.mjs";
import { firstFiles, pageAhead, startingCode } from "./lay.mjs";
import { literal } from "./literal.mjs";
import { AssetNames } from "./names.mjs";
import { ask, keep, sha } from "./net.mjs";
import { Reach } from "./reach.mjs";
import { readGame } from "./read.mjs";
import { writeSite } from "./site.mjs";
import { functionToWgsl } from "./wgsl.mjs";
import { World } from "./world.mjs";
import { brotliDecompressSync } from "node:zlib";
import { filesIn } from "../../web/spawn/device/parcel.mjs";

const lay = (files) => { const root = mkdtempSync(join(tmpdir(), "spawn-convert-")); for (const [path, text] of Object.entries(files)) { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), text); } return root; };
const opened = (files, library = {}) => { const game = lay(files), held = lay(library), world = new World(game, Library.local(held)); return { game, world, evaluator: new Evaluator(world), done: () => { rmSync(game, { recursive: true }); rmSync(held, { recursive: true }); } }; };

test("the small fixture converts, and only parts of the page itself may lack", async () => {
  const out = mkdtempSync(join(tmpdir(), "spawn-site-"));
  const { gaps } = await convert(join(ROOT, "scripts/spawn/fixtures/small"), out, { offline: true, "without-engine": true, library: join(ROOT, "scripts/spawn/fixtures/small") });
  assert.deepEqual(gaps.filter((g) => !g.path.startsWith("web/")), []);
  for (const path of ["index.html", ".nojekyll", ".github/workflows/pages.yml", "README.md", "CONVERSION.md", "game/site.mjs", "game/load.mjs", "game/media.mjs", "game/world.mjs", "game/world/block.js", "spawn/device/page.mjs"]) assert.ok(existsSync(join(out, path)), path);
  const page = readFileSync(join(out, "index.html"), "utf8");
  assert.doesNotMatch(page, /\{\{|(?:src|href)="\//);
  const ahead = [...page.matchAll(/<link rel="modulepreload" href="([^"]+)"/g)].map((m) => m[1]), { default: load } = await import(join(out, "game/load.mjs"));
  const packed = load.pack.parts.flatMap((part) => filesIn(brotliDecompressSync(readFileSync(join(out, part.at)))));
  for (const file of packed) assert.ok(readFileSync(join(out, file.path)).equals(Buffer.from(file.bytes)), file.path);
  assert.deepEqual([...new Set([...ahead, ...packed.map((file) => file.path).filter((path) => !path.endsWith(".wasm"))])].sort(), [...Object.keys(load.code), "game/load.mjs"].sort()); assert.equal(new Set(ahead).size, ahead.length);
  assert.ok(packed.every((file) => !ahead.includes(file.path)) && existsSync(join(out, "spawn-sw.js")));
  const room = [...page.matchAll(/<link rel="(\w+)"(?: as="script")? fetchpriority="low" href="([^"]+)"/g)].map((m) => m[2]);
  for (const path of ["shell/net.mjs", "shell/seat-key.mjs", "vendor/wireweave/src/dtag.js", "vendor/xstate/dist/xstate.esm.js", "vendor/nostr-tools/nostr.bundle.js"]) assert.ok(room.includes(path) && existsSync(join(out, path)), path);
  assert.ok(room.every((path) => !ahead.includes(path)));
  const shipped = JSON.parse(readFileSync(join(out, "spawn-files.json"), "utf8")).filter((name) => name.startsWith("vendor/"));
  assert.deepEqual(shipped.filter((name) => /\.(test|check)\.|\.cjs|\.d\.m?ts$|\/(index|feedback-cli|terminal-guest)\.js$/.test(name)), []);
  for (const name of shipped.filter((name) => /\.m?js$/.test(name) && !/nostr\.bundle/.test(name))) for (const [, said] of readFileSync(join(out, name), "utf8").matchAll(/^(?:import|export)\b[^;"']*?["'](\.\.?\/[^"']+)["']/gm)) assert.ok(existsSync(join(out, dirname(name), said)), name + " imports " + said);
  assert.match(readFileSync(join(out, "game/site.mjs"), "utf8"), /lasting: true, media, previews, load/);
  for (const name of JSON.parse(readFileSync(join(out, "spawn-files.json"), "utf8"))) if (/^game\/.*\.m?js$/.test(name)) { const free = analyse(parse(readFileSync(join(out, name), "utf8"), name)).free; assert.deepEqual([...free.keys()].filter((k) => k.startsWith("$") || !(k in globalThis)), [], name); }
  rmSync(out, { recursive: true });
});

test("the page's table of sizes names what its modules load at the start and nothing that is asked for later", () => {
  const files = new Map(Object.entries({
    "index.html": '<link rel="stylesheet" href="spawn/device/page.css"><script type="module" src="spawn/device/page.mjs" onerror="x()"></script>',
    "spawn/device/page.css": "", "spawn/device/page.mjs": 'import "./a.mjs"; const w = await import("../../game/world.mjs"); const s = () => import("../core/sql.mjs"); import("../engine/spawn.js"); "import x from \\"./no.mjs\\"";',
    "spawn/device/a.mjs": 'export * from "../../vendor/kit/one.js"; export { b } from "./b.mjs";', "spawn/device/b.mjs": "export const b = 1;", "spawn/device/no.mjs": "", "spawn/core/sql.mjs": "",
    "spawn/engine/spawn.js": "", "spawn/engine/spawn_bg.wasm": Buffer.alloc(9), "vendor/kit/one.js": "", "vendor/kit/two.js": "",
    "game/world.mjs": 'export const all = () => import("./all.mjs"), load = { "late.js": () => import("./world/late.js") };', "game/all.mjs": 'import "./world/early.js";', "game/world/early.js": "", "game/world/late.js": "", "game/world/eager.js": "",
  }));
  assert.deepEqual(startingCode(files, ["game/world/eager.js", "game/world/not-a-script.yml"]), ["game/all.mjs", "game/world.mjs", "game/world/eager.js", "game/world/early.js", "index.html", "spawn/device/a.mjs", "spawn/device/b.mjs", "spawn/device/page.css", "spawn/device/page.mjs", "spawn/engine/spawn.js", "spawn/engine/spawn_bg.wasm", "vendor/kit/one.js"]);
});

test("the page names its whole start ahead, its own modules first and no module twice", () => {
  const files = new Map(Object.entries({ "index.html": '<head><link rel="modulepreload" href="spawn/b.mjs">\n</head><script type="module" src="spawn/page.mjs"></script>', "spawn/page.mjs": 'import "./b.mjs"; import "./a.mjs";', "spawn/a.mjs": 'import "./c.mjs";', "spawn/b.mjs": "", "spawn/c.mjs": "", "game/a.mjs": "", "game/site.mjs": "", "game/load.mjs": "" }));
  assert.deepEqual([...pageAhead(files, ["game/a.mjs", "game/site.mjs", "index.html", "spawn/a.mjs", "spawn/x.wasm"]).matchAll(/href="([^"]+)"/g)].map((m) => m[1]), ["spawn/b.mjs", "spawn/page.mjs", "spawn/a.mjs", "spawn/c.mjs", "game/site.mjs", "game/load.mjs", "game/a.mjs"]);
});

test("a game's file stands in the place of the library's", () => {
  const g = opened({ "world.yml": "tools: [lib/a, b, later c, deep/part]\n", "b.js": "", "c.js": "", "a/a.js": "", "lib/size.js": "" }, { "a/a.js": "", "size.js": "", "deep/part.js": "", "eye.mjs": "" });
  assert.equal(g.world.origin(g.world.resolve("lib/a", "world.yml")), "game");
  assert.equal(g.world.resolve("lib/eye", "b.js"), "lib/eye.mjs");
  assert.equal(g.world.origin(g.world.property("size")), "game");
  assert.deepEqual(readGame(g.world).tools.map((t) => [t.path, t.later]), [["a/a.js", false], ["b.js", false], ["c.js", true], ["deep/part.js", false]]);
  g.done();
});

test("only what a game reaches comes, and what is only asked for does not", async () => {
  const g = opened({ "world.yml": "tools: [lib/a]\n", "you.yml": "you:\n  on/given: 1\n" },
    { "a/a.js": 'import "./near.js"; export function step(dt) { for (const t of having("on/asked")) spawn({ "on/made": 1 }); import("./late.js"); new Worker("a/thread.js"); }', "a/near.js": "", "a/late.js": 'export const f = (t) => { t["on/later"] = 1; };', "a/thread.js": 'import "./deep.js";', "a/deep.js": "", "a/never.js": "", "on/given.js": 'export const schema = "f32"; export const requires = ["on/needed"];', "on/made.js": 'export const schema = "f32";', "on/asked.js": 'export const schema = "f32";', "on/later.js": 'export const schema = "f32";', "on/needed.js": 'export const schema = "bool";' });
  const said = readGame(g.world), reach = await new Reach(g.world, g.evaluator, said).run();
  assert.deepEqual([...reach.eager].sort(), ["a/a.js", "a/near.js", "on/given.js", "on/made.js", "on/needed.js"]);
  assert.deepEqual([...reach.lazies.get("a/late.js")].sort(), ["a/late.js", "on/later.js"]);
  assert.deepEqual(reach.brings("a/late.js"), ["on/later.js"]);
  assert.deepEqual([...reach.threads.get("a/thread.js")].sort(), ["a/deep.js", "a/thread.js"]);
  assert.deepEqual([...reach.absent().keys()], ["on/asked"]);
  g.done();
});

test("a word of a shader brings the folder that lists it, unless a reached file says it", async () => {
  const g = opened({ "world.yml": "tools: [a, b]\n", "a.js": 'export const shader = `fn fragment(c: VertexOutput) -> vec4f { let s = Paint(1.0); return own(s) + inner(s) + told_said(); }`;', "b.js": 'export const shader = "fn own(s: Paint) -> vec4f { return vec4f(); }";' },
    { "paint/paint.js": 'export const listed = ["Paint"]; export const shader = "struct Paint { a: f32 }";', "own/own.js": 'export const listed = ["own"]; export const shader = "fn own(a: f32) -> f32 { return a; }";', "told/told.js": 'export const listed = ["told"]; export const shader = "fn told() -> f32 { return 1.0; } fn inner(a: f32) -> f32 { return a; }";' });
  const reach = await new Reach(g.world, g.evaluator, readGame(g.world)).run();
  assert.deepEqual([...reach.eager].sort(), ["a.js", "b.js", "paint/paint.js"]);
  g.done();
});

test("asset names are read from text, tables and functions of a table", () => {
  const g = opened({ "a.js": 'const T = { one: "aa", two: "bb" };\nexport const at = (k) => "cdn/lib." + T[k] + ".bin";\nexport const all = ["x", "y"].map((n) => `cdn/${n}.png?q=1`);\nexport const css = "background:url(cdn/c.png) no-repeat";\nexport const why = "say it as cdn/name.glb";\nexport const open = (w) => files.bytes("cdn/" + w + ".mp3");\nconst b = () => files.bytes("notes/a.txt");\n', "notes/a.txt": "hello", "notes/b.txt": "no" });
  const names = new AssetNames(g.world, g.evaluator);
  names.module("a.js");
  assert.deepEqual([...names.found.keys()].sort(), ["cdn/c.png", "cdn/lib.aa.bin", "cdn/lib.bb.bin", "cdn/x.png?q=1", "cdn/y.png?q=1"]);
  assert.deepEqual(names.open.map((o) => o.line), [6]);
  assert.deepEqual([...worldFiles(g.world, ["a.js"], []).keys()], ["notes/a.txt"]);
  g.done();
});

test("a document a sentence only mentions is not shipped, one the game names is", () => {
  const g = opened({ "a.js": 'export const job = { ask: "first apply docs/agent.md and notes.txt" };\nexport const read = () => [files.bytes("docs/called.md"), "docs/named.md", "data in map.json"];\n', "docs/agent.md": "do", "notes.txt": "n", "docs/called.md": "c", "docs/named.md": "d", "docs/placed.md": "p", "map.json": "{}" });
  assert.deepEqual([...worldFiles(g.world, ["a.js"], [{ file: "b.yml", props: { sheet: "docs/placed.md" } }]).keys()].sort(), ["docs/called.md", "docs/named.md", "docs/placed.md", "map.json"]);
  g.done();
});

test("what a maker keeps for an agent is not shipped though a list of files names it, unless the game reads it", () => {
  const notes = ["AGENTS.md", "docs/CLAUDE.md.txt", "design.md", "architecture.txt", "workshop/card.json", "mods/kit/skills/make.md"];
  const g = opened({ "a.js": `export const all = ${JSON.stringify(notes)};\nexport const read = () => files.bytes("help.md");\n`, ...Object.fromEntries(notes.map((path) => [path, "n"])), "help.md": "h" });
  assert.deepEqual([...worldFiles(g.world, ["a.js"], []).keys()], ["help.md"]);
});

test("a busy door is asked again, an empty answer is a missing asset", async () => {
  let asked = 0;
  const server = createServer((_, answer) => { asked++; if (asked === 1) { answer.writeHead(503); answer.end(); } else { answer.writeHead(200); answer.end("ok"); } });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const got = await ask(`http://127.0.0.1:${server.address().port}/`);
  assert.equal(got.bytes.toString(), "ok"); assert.equal(asked, 2);
  server.close();
  const cache = mkdtempSync(join(tmpdir(), "spawn-assets-")), key = (name) => join(cache, sha(name).slice(0, 2), sha(name));
  keep(key("cdn/a.png"), Buffer.from("a")); keep(key("cdn/b.png"), Buffer.alloc(0));
  const held = await fetchAssets(new Map([["cdn/a.png", 1], ["cdn/b.png", 1], ["cdn/c.png", 1]]), { cache, offline: true });
  assert.deepEqual([Object.keys(held.media), held.missing, held.failed.map((f) => f.name), held.files.size], [["cdn/a.png"], ["cdn/b.png"], ["cdn/c.png"], 1]);
  rmSync(cache, { recursive: true });
});

test("a second conversion takes away what the first left and nothing else", () => {
  const out = lay({ "mine.txt": "keep" });
  assert.equal(writeSite(out, new Map([["a.js", "1"], ["b/c.js", "2"]])), 2);
  assert.equal(writeSite(out, new Map([["a.js", "1"]])), 0);
  assert.ok(existsSync(join(out, "a.js")) && existsSync(join(out, "mine.txt")) && !existsSync(join(out, "b/c.js")));
  rmSync(out, { recursive: true });
});

test("values are written as they are, and numbers in WGSL keep their bits", () => {
  assert.equal(literal({ a: [1, -0, Infinity, undefined], "b/c": 'x"', d: null }), '{a:[1,-0,Infinity,undefined],"b/c":"x\\"",d:null}');
  assert.throws(() => literal({ f() {} }));
  assert.match(functionToWgsl("(a, b) => Math.imul(a, b) ^ 7", "mixed"), /-> i32/);
  assert.throws(() => readArguments(["a"]), /node scripts/);
  assert.throws(() => readArguments(["a", "b", "--media=some"]), /all or remote/);
  assert.throws(() => readArguments(["a", "b", "--at-once", "0"]), /count/);
});

test("the code of a thread is part of the start, so it does not wait behind the pictures", () => {
  const files = new Map(Object.entries({ "index.html": '<script type="module" src="spawn/page.mjs"></script>', "spawn/page.mjs": "", "game/world/dig.js": 'import "../worker/dig.js";', "game/worker/dig.js": 'import "./lib/stone.js";', "game/worker/lib/stone.js": "" }));
  assert.deepEqual(firstFiles({ files, media: {}, cover: "", eager: [], out: (path) => path, names: new Map(), threads: ["game/world/dig.js"] }).code, ["game/worker/dig.js", "game/worker/lib/stone.js", "game/world/dig.js", "index.html", "spawn/page.mjs"]);
});
