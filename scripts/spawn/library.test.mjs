import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { Library, openCached, openLibrary } from "./library.mjs";
import { unexported } from "./convert.mjs";
import { World, worldPathOf } from "./world.mjs";

test("a file a library file imports is fetched even when the list leaves it out", async () => {
  const root = mkdtempSync(join(tmpdir(), "library-")), door = { "light/light.js": 'import { a } from "./pages.mjs";\nimport "./gone.js";', "light/pages.mjs": 'export { b } from "../sky/b.js";', "sky/b.js": "export const b = 1;" }, found = [];
  const library = new Library(root, ["light/light.js"], async (name) => { if (!(name in door)) throw new Error(`library/${name}: the door handed out nothing`); return door[name]; });
  library.found = (name) => found.push(name);
  try {
    await library.need([...library.paths.keys()]);
    assert.deepEqual(found, ["sky/b.js", "light/pages.mjs"]);
    assert.deepEqual([...library.paths.values()].sort(), ["light/light.js", "light/pages.mjs", "sky/b.js"]);
    assert.equal(String(library.bytes([...library.paths.keys()].find((p) => p.endsWith("b.js")))), "export const b = 1;");
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test("a file held for a build is the build's, also when the list was not told of it", () => {
  const cache = mkdtempSync(join(tmpdir(), "library-")), root = join(cache, "o1");
  try {
    mkdirSync(join(root, "light"), { recursive: true });
    writeFileSync(join(root, ".names.json"), '["light/light.js"]');
    for (const name of ["light.js", "pages.mjs"]) writeFileSync(join(root, "light", name), "export const a = 1;");
    assert.deepEqual([...openCached(cache).paths.values()].sort(), ["light/light.js", "light/pages.mjs"]);
  } finally { rmSync(cache, { recursive: true, force: true }); }
});

const FILLER = Array.from({ length: 100 }, (_, i) => `z/f${i}.js`);

function doorOf(files) {
  const state = { stamp: "aaa", files }, real = globalThis.fetch;
  globalThis.fetch = async (url, options) => {
    assert.match(String(url), /\/agent\/verb\/eject$/);
    const name = JSON.parse(options.body).args[0].slice("library/".length);
    if (name === "index") return new Response(JSON.stringify({ text: [...Object.keys(state.files), ...FILLER].map((n) => `\`library/${n}\``).join(" ") }));
    const text = state.files[name];
    return new Response(JSON.stringify({ files: text === undefined ? [] : [{ path: worldPathOf(name), text: `// ejected from library/${name} of Spawn's build ${state.stamp}. Yours now: delete it to undo.\n${text}` }] }));
  };
  return { state, close: () => { globalThis.fetch = real; } };
}

async function opened(run) {
  const root = mkdtempSync(join(tmpdir(), "library-")), tokenFile = join(root, "token"), cache = join(root, "cache");
  writeFileSync(tokenFile, "t");
  const door = doorOf({ "geometry/held.js": "export const a = 1;", "geometry/residency.js": 'import { a } from "./held.js";' });
  try { await run({ door: door.state, open: () => openLibrary({ game: root, cache, world: "w", tokenFile }), cache }); } finally { door.close(); rmSync(root, { recursive: true, force: true }); }
}

test("a library that changed is fetched again, and nothing of the old build is mixed in", () => opened(async ({ door, open }) => {
  const first = await open();
  await first.need(["geometry/held.js"]);
  door.stamp = "bbb";
  door.files["geometry/held.js"] = "export const a = 1, feedback = 2;";
  const second = await open();
  assert.equal(second.build, "bbb");
  assert.equal(second.here("geometry/held.js"), false);
  await second.need(["geometry/held.js"]);
  assert.equal(String(second.bytes("geometry/held.js")), "export const a = 1, feedback = 2;");
}));

test("a library that moves while a conversion runs is told, not mixed", () => opened(async ({ door, open }) => {
  const library = await open();
  await library.need(["geometry/held.js"]);
  door.stamp = "bbb";
  await assert.rejects(library.need(["geometry/residency.js"]), (error) => error.moved === true);
  assert.equal(library.here("geometry/residency.js"), false);
}));

test("an import of a name its target does not export is a gap", () => {
  const game = mkdtempSync(join(tmpdir(), "game-"));
  try {
    writeFileSync(join(game, "held.js"), "export const a = 1; export default a;");
    writeFileSync(join(game, "all.js"), 'export * from "./held.js";');
    writeFileSync(join(game, "use.js"), 'import held, { a, feedback } from "./all.js";\nimport one from "./held.js";\nimport * as every from "./held.js";\nexport { a as b, gone } from "./held.js";');
    const found = unexported(new World(game, new Library(game, [])), ["use.js"]);
    assert.deepEqual(found.map((f) => [f.line, f.what.match(/imports (\S+)/)[1]]), [[1, "default"], [1, "feedback"], [4, "gone"]]);
  } finally { rmSync(game, { recursive: true, force: true }); }
});
