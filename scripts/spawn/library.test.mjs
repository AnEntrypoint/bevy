import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { Library } from "./library.mjs";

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
