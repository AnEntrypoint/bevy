import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fetchAssets } from "./assets.mjs";
import { judge, namesIn, onlyNames, owe, page, usageOf, withShapes, wordsOf } from "./capabilities.mjs";
import { unread } from "./convert.mjs";
import { Evaluator } from "./evaluate.mjs";
import { accountOf, siteId, titleOf } from "./lay.mjs";
import { Library } from "./library.mjs";
import { startOrder } from "./order.mjs";
import { plainPicture } from "./pictures.mjs";
import { publish } from "./publish-media.mjs";
import { Reach } from "./reach.mjs";
import { readGame } from "./read.mjs";
import { wantsSql } from "./report.mjs";
import { World } from "./world.mjs";

const temp = () => mkdtempSync(join(tmpdir(), "spawn-carry-"));
const lay = (files) => { const root = temp(); for (const [path, text] of Object.entries(files)) { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), text); } return root; };
const opened = (files) => { const root = lay(files), held = temp(), world = new World(root, Library.local(held)); return { world, evaluator: new Evaluator(world), done: () => { rmSync(root, { recursive: true }); rmSync(held, { recursive: true }); } }; };

test("a game without a name of its own is called after the folder it is written to", () => {
  assert.deepEqual(["/a/junkers", "/a/wild-walkers/", "/a/my_first game", "/"].map(titleOf), ["Junkers", "Wild Walkers", "My First Game", "Untitled"]);
});

test("whose a thing is and what is private are passed on, and a private thing of everyone is refused", () => {
  const g = opened({ "world.yml": "tools: [a]\n", "a.js": "", "hand.yml": "one:\n  per: player\ntwo:\n  per: [player, room]\n  private: true\nthree:\n  private: true\nfour:\n  per: [room]\n", "database.sql": "create table t (a);\n", "world.config.yaml": "name: N\nachievements:\n  first: {title: First}\nsell: {hat: 5}\n" });
  const game = readGame(g.world), of = (name) => game.blocks.find((b) => b.name === name);
  assert.deepEqual(["one", "two", "three"].map((n) => [of(n).per, of(n).private]), [["player", false], [["player", "room"], true], [null, true]]);
  assert.equal(game.database, "create table t (a);\n");
  assert.deepEqual(game.config.achievements, { first: { title: "First" } });
  assert.deepEqual(game.problems.map((p) => [p.path, p.line, p.runs]), [["world.config.yaml", 4, false], ["hand.yml", 7, true], ["hand.yml", 9, true]]);
  g.done();
});

test("what nobody reads in a property file is said, and what another file imports is not", () => {
  const g = opened({ "feat.js": "export const schema = 'bool';\nexport const milestone = true;\nexport const shared = 2;\nexport const starts = true;\nexport const go = () => 1;\n", "a.js": 'import { shared } from "./feat.js";\nexport const free = shared;\n' });
  assert.deepEqual(unread(g.world, ["feat.js", "a.js"]).map((p) => [p.path, p.line, p.what.split(":")[0]]), [["feat.js", 2, "milestone"]]);
  g.done();
});

test("SQL comes along only for a game that asks for it", async () => {
  const of = (text) => { const g = opened({ "world.yml": "tools: [a]\n", "a.js": `export const schema = "bool";\n${text}` }), got = wantsSql(g.world, ["a.js"], g.evaluator); g.done(); return got; };
  assert.equal(of("export const job = { sql: 'select 1' };"), true);
  assert.equal(of("export const job = { score: 'n' };"), false);
});

test("the tools of a maker that no game file reaches are no fault", async () => {
  const g = opened({ "world.yml": "tools: [a]\n", "a.js": "export function step() {}", "exam/tool.js": 'import "node:fs"; import "./gone.js";' }), reach = await new Reach(g.world, g.evaluator, readGame(g.world)).run();
  assert.deepEqual([reach.paths, reach.problems], [["a.js"], []]);
  g.done();
});

test("a surface whose list is not here is fetched by the published site, with a grey one in its place until then", async () => {
  const cache = temp(), names = new Map([["cdn/wall.png.pbr.json", {}], ["cdn/floor.png.pbr.json", {}], ["cdn/wave.glb", {}]]);
  const got = await fetchAssets(names, { cache, offline: true, remote: true, sidecars: new Set(["cdn/floor.png.pbr.json"]), maybe: new Set(["cdn/wave.glb"]), known: new Map([["cdn/wave.glb", 77]]) }), later = Object.fromEntries(got.later.map((f) => [f.names[0], f]));
  assert.deepEqual([got.missing, got.failed], [[], []]);
  assert.deepEqual(["cdn/wall.png.pbr.json", "cdn/floor.png.pbr.json", "cdn/wave.glb"].map((n) => [later[n].kind, later[n].optional ?? false, got.media[n] !== undefined]), [["set", false, true], ["set", true, false], ["file", true, false]]);
  const { basecolor } = JSON.parse(got.files.get(got.media["cdn/wall.png.pbr.json"])).maps;
  assert.deepEqual([got.sets, got.files.has(basecolor)], [[got.media["cdn/wall.png.pbr.json"]], true]);
  rmSync(cache, { recursive: true });
});

const tools = (() => { try { execFileSync(process.env.CWEBP ?? "cwebp", ["-version"], { stdio: "ignore" }); return true; } catch { return false; } })();
test("publishing fetches the list of a surface and then its pictures", { skip: !tools && "cwebp is not here" }, async (t) => {
  const at = `media/${"a".repeat(24)}.json`, none = `media/${"b".repeat(24)}.json`, from = "https://source.invalid/core/cdn/wall.png.pbr.json", asked = [];
  const grey = `media/${"c".repeat(24)}.png`, root = lay({ "index.html": "", [at]: JSON.stringify({ maps: { basecolor: grey } }), [grey]: "", "game/media.mjs": `export default ${JSON.stringify({ "cdn/wall.png.pbr.json": at, [grey]: grey })};\n`, "media.json": JSON.stringify({ sets: [at], first: { code: ["index.html"], media: [at] }, files: [{ names: ["cdn/wall.png.pbr.json"], at, from, bytes: null, kind: "set" }, { names: ["cdn/no.png.pbr.json"], at: none, from: "https://source.invalid/core/cdn/no.png.pbr.json", bytes: null, kind: "set", optional: true }] }) });
  t.mock.method(globalThis, "fetch", async (url) => { asked.push(String(url)); return String(url).endsWith("no.png.pbr.json") ? new Response(null, { status: 404 }) : String(url).endsWith(".json") ? Response.json({ maps: { basecolor: "https://pictures.invalid/b.png", normal: "cdn/n.png" } }) : new Response(plainPicture([9, 9, 9, 255], 4)); });
  await publish(root, {});
  assert.deepEqual(asked.sort(), ["https://pictures.invalid/b.png", "https://source.invalid/core/cdn/n.png", "https://source.invalid/core/cdn/no.png.pbr.json", from].sort());
  const media = JSON.parse(readFileSync(join(root, "game/media.mjs"), "utf8").replace(/^export default |;\s*$/g, "")), set = JSON.parse(readFileSync(join(root, media["cdn/wall.png.pbr.json"]), "utf8"));
  for (const picture of [set.maps.basecolor, set.maps.normal]) assert.ok(picture !== grey && existsSync(join(root, picture)) && media[picture] === picture, picture);
  assert.equal(media["cdn/no.png.pbr.json"], undefined);
  rmSync(root, { recursive: true });
});

test("after publishing every name is the hash of its bytes, lists of surfaces too, and the page is told so", async (t) => {
  const hashed = (bytes) => createHash("sha256").update(bytes).digest("hex").slice(0, 24), at = `media/${"a".repeat(24)}.json`, model = `media/${"b".repeat(24)}.glb`, glb = Buffer.from("glTF\x02\0\0\0\x0c\0\0\0", "latin1");
  const root = lay({ "index.html": "", [at]: JSON.stringify({ maps: { shape: model } }), [model]: "stand-in", "game/site.mjs": "export default { settings: {}, lasting: false, media, previews, load };\n", "game/media.mjs": `export default ${JSON.stringify({ "cdn/wall.png.pbr.json": at, "cdn/m.glb": model })};\n`, "media.json": JSON.stringify({ sets: [at], first: { code: ["index.html"], media: [at] }, files: [{ names: ["cdn/m.glb"], at: model, from: "https://source.invalid/core/cdn/m.glb", bytes: null, kind: "file" }] }) });
  t.mock.method(globalThis, "fetch", async () => new Response(glb));
  await publish(root, {});
  const media = JSON.parse(readFileSync(join(root, "game/media.mjs"), "utf8").replace(/^export default |;\s*$/g, "")), said = JSON.parse(readFileSync(join(root, "media.json"), "utf8")), set = media["cdn/wall.png.pbr.json"];
  for (const name of Object.values(media)) assert.equal(name.slice(6, 30), hashed(readFileSync(join(root, name))), name);
  assert.deepEqual([JSON.parse(readFileSync(join(root, set), "utf8")).maps.shape, said.sets, said.first.media], [media["cdn/m.glb"], [set], [set]]);
  assert.ok(!existsSync(join(root, at)) && !existsSync(join(root, model)));
  assert.match(readFileSync(join(root, "game/site.mjs"), "utf8"), /lasting: true, media/);
  rmSync(root, { recursive: true });
});

test("a site keeps the id it was made with when the game no longer says where it came from, and a given id or an origin wins", () => {
  const out = temp(), bare = temp();
  mkdirSync(join(out, "game"));
  writeFileSync(join(out, "game/site.mjs"), 'export default { id: "abc123", build: "b", name: "Junk", description: "", media };\n');
  assert.deepEqual([siteId(undefined, bare, out, "Junk"), siteId("given", bare, out, "Junk"), siteId(undefined, bare, out, "Other").length, siteId(undefined, bare, temp(), "Junk")], ["abc123", "given", 12, createHash("sha256").update("Junk").digest("hex").slice(0, 12)]);
  const git = (...words) => execFileSync("git", ["-C", bare, ...words], { stdio: "ignore" });
  git("init"); git("remote", "add", "origin", "https://example.invalid/@a/game");
  assert.notEqual(siteId(undefined, bare, out, "Junk"), "abc123");
});

test("the maker's account is known from where the game came from, and nothing is hidden without one", () => {
  const root = temp(), git = (...words) => execFileSync("git", ["-C", root, ...words], { stdio: "ignore" });
  git("init"); assert.equal(accountOf(root), null);
  git("remote", "add", "origin", "https://example.invalid/@some.one/game"); assert.equal("by SOME.ONE and someXone".replace(accountOf(root), "maker"), "by maker and someXone");
  rmSync(root, { recursive: true });
});

test("a reference's names, a game's words and a runtime's give the state of a feature", () => {
  assert.deepEqual([...namesIn('ctx.self.touching.wallLeft\nwalk(from: Vec3, opts?: { radius?: number, step? }): { ok: boolean } // not.this "nor.this"')], ["self", "touching", "wallLeft", "walk", "radius", "ok"]);
  const words = (text) => wordsOf([["a.js", text]]), areas = [{ generation: 6, area: "Walks", names: ["walk", "radius", "wallLeft"] }, { generation: 6, area: "Swims", names: ["swim"] }];
  const [walks, swims] = judge({ areas, games: [{ name: "g", generation: 6, words: words("walk({ radius: 1 }).wallLeft") }], runtime: { 6: words("const walk = 1, radius = 2;"), 7: new Map() }, tests: { 6: words("walk()"), 7: new Map() } });
  assert.deepEqual([walks.state, walks.missing, walks.users[0].lacks, walks.witness, swims.state, swims.users], ["partly", ["wallLeft"], ["wallLeft"], ["a.js"], "missing", []]);
  assert.match(page([walks], [], []), /\| Walks \| 3 \| g \(3\) \| partly \| \*\*wallLeft\*\* \|  \| a\.js \|/);
});

test("what a game uses is kept as the reference's own names and counts, never as the game's words", () => {
  const areas = [{ generation: 6, area: "Walks", names: ["walk", "radius", "swim"] }, { generation: 7, area: "Old", names: ["secret"] }];
  const said = [{ generation: 6, feature: "Walking", finds: "walk\\(", files: "\\.js$" }, { generation: 6, feature: "Unused", finds: "fly" }, { generation: 7, feature: "Old", finds: "walk" }];
  assert.deepEqual(usageOf({ name: "g", generation: 6, files: [["a.js", "const secret = 1; walk({ radius: secret }); walk();"], ["b.yaml", "walk("]] }, areas, said), { name: "g", generation: 6, asked: 3, names: ["radius", "walk"], told: { Walking: 2 } });
});

test("what is no feature is left out, an open row has an owner and a sentence, and what is away on purpose is said", () => {
  assert.deepEqual(onlyNames([{ generation: 6, area: "FieldLayerHandle", names: ["chunkKey"] }, { generation: 6, area: "ObjectSpec", names: ["ObjectPropertiesSpec", "id"] }, { generation: 7, area: "ObjectSpec", names: ["ObjectPropertiesSpec"] }]).map((a) => a.names), [["id"], ["ObjectPropertiesSpec"]]);
  const row = (area, state, missing) => ({ generation: 6, area, state, missing, part: "World6" }), rows = [row("a", "partly", ["x"]), row("b", "partly", ["x", "y"]), row("c", "there, untested", []), row("d", "there and tested", []), row("e", "there, untested", [])];
  const { silent, done } = owe(rows, [{ generation: 6, area: "a", owner: "Rooms", owes: "no server", stays: ["x"] }, { generation: 6, area: "b", owner: "Draw6", owes: "y", stays: ["x"] }, { generation: 6, area: "d", owner: "Draw6", owes: "old" }, { generation: 6, area: "e", owner: "Page6", witness: "check.cjs" }]);
  assert.deepEqual([rows.map((r) => [r.part, r.state]), silent, done], [[["Rooms", "away on purpose"], ["Draw6", "partly"], ["World6", "there, untested"], ["World6", "there and tested"], ["Page6", "there and tested"]], ["Spawn 6, c"], ["Spawn 6, d"]]);
});

test("a fuller reference adds only names the table lacks, to the part it belongs to or to one of its own", () => {
  const shape = (name, body) => `#### SHAPES.${name}\n\n\`\`\`ts\n${body}\n\`\`\`\n`, text = shape("Walks", "Walks = {\n  walk?: number   // not: this\n  hop?: number\n}") + shape("Swims", "Swims = {\n  hop: number\n  dive: number\n}");
  assert.deepEqual(withShapes([{ generation: 6, area: "Walks", names: ["walk"] }], text), [{ generation: 6, area: "Walks", names: ["walk", "hop"] }, { generation: 6, area: "Swims", names: ["hop", "dive"] }]);
});

test("a name the runtime handles without spelling it counts only when a test spells it, and drawing seen by no GPU is said", () => {
  const row = (area, missing, tried, witness = []) => ({ generation: 6, area, names: ["x", "y", "z"], state: "partly", missing, tried, witness, part: "Draw6" }), rows = [row("a", ["x"], ["x"], ["web/spawn6/draw/a.test.mjs"]), row("b", ["x"], []), row("c", ["x", "y"], ["x", "y"], ["web/spawn6/world/a.test.mjs"])];
  const said = (area, built) => ({ generation: 6, area, owner: "Draw6", owes: "o", built });
  owe(rows, [said("a", ["x"]), said("b", ["x"]), said("c", ["x"])]);
  assert.deepEqual(rows.map((r) => [r.state, r.missing]), [["there, tested in node only", []], ["partly", ["x"]], ["partly", ["y"]]]);
});

test("files that import each other start in an order in which nothing is used too early", () => {
  const g = opened({ "a.js": 'import "./b.js"; export const SIDE = 4; export const go = () => 1;', "b.js": 'import { SIDE, go } from "./a.js"; export const later = () => go(); const make = () => ({ size: SIDE }); export const t = make();', "c.js": 'import "./a.js";', "x.js": 'import { Y } from "./y.js"; export const X = Y;', "y.js": 'import { X } from "./x.js"; export const Y = X;' });
  assert.deepEqual(startOrder(g.world, ["c.js", "a.js", "b.js"]), { order: ["b.js", "c.js", "a.js"], early: [] });
  assert.deepEqual(startOrder(g.world, ["x.js"]).early.map((e) => [e.path, e.name, e.to]), [["y.js", "X", "x.js"]]);
  g.done();
});
