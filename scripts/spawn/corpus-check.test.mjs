import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { faults, gamesIn } from "./corpus-check.mjs";

test("a gap, a missing part, a stand-in and a fall back to an older library each fail a game", () => {
  assert.deepEqual(faults({ gaps: [], missing: [{ path: "a.js", line: 2, what: "cdn/x.png", mention: true }], later: [] }, "- 3 files in the site"), []);
  assert.deepEqual(faults({ gaps: [{ path: "a.js", line: 3, what: "the name cpu: nobody provides it" }], missing: [{ path: "b.js", line: 1, what: "cdn/y.png" }], later: [{ at: "media/1.png", names: ["cdn/z.png"] }] }, "- it leaves 1 thing. Converted with cached build o1 instead, the newest one here"), [
    "gap: a.js:3 the name cpu: nobody provides it",
    "missing: b.js:1 cdn/y.png",
    "stand-in: cdn/z.png",
    "gap: it leaves 1 thing. Converted with cached build o1 instead, the newest one here",
  ]);
});

test("an asset that is only not in the cache is named apart from a gap", () => {
  assert.deepEqual(faults({ gaps: [{ path: "a.js", line: 1, what: "cdn/x.png: not in the cache, and --offline forbids to fetch it" }] }), ["unfetched: a.js:1 cdn/x.png"]);
});

test("only folders that hold a Spawn game are checked", () => {
  const root = mkdtempSync(join(tmpdir(), "spawn-corpus-"));
  for (const [path, text] of [["one/world.yml", "tools: []\n"], ["two/notes.txt", "no game"], ["three/.spawn/engine.yaml", "semver: 6.1.0\n"]]) {
    mkdirSync(join(root, path, ".."), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  assert.deepEqual(gamesIn(root), [join(root, "one"), join(root, "three")]);
  rmSync(root, { recursive: true, force: true });
});
