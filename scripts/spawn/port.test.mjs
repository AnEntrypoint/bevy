import test from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sourceOf, unpublishable } from "./port.mjs";

test("a game page on Spawn names its repository, anything else is a folder", () => {
  assert.equal(sourceOf("https://www.spawn.co/@some-one/a-game@dev").clone, "https://git.spawn.co/@some-one/a-game.git");
  assert.equal(sourceOf("/games/a-game").folder, "/games/a-game");
});

test("secrets and private files are never published", () => {
  const dir = mkdtempSync(join(tmpdir(), "port-"));
  mkdirSync(join(dir, "game"));
  writeFileSync(join(dir, "game", "fine.js"), "export const a = 1;");
  writeFileSync(join(dir, "game", "CLAUDE.md"), "notes");
  writeFileSync(join(dir, "game", "key.js"), "const k = 'sak_" + "0".repeat(32) + "';");
  writeFileSync(join(dir, "game", "held.js"), "word-that-is-held-by-us");
  assert.equal(unpublishable(dir, ["word-that-is-held-by-us"]).length, 3);
  rmSync(dir, { recursive: true, force: true });
});
