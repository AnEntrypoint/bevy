import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { desk } from "./desk.mjs";
import { prepared, withoutTopLevels } from "./models.mjs";
import { reads } from "./unpack.mjs";

const levels = (w, h, count) => ({ w, h, levels: Array.from({ length: count }, (_, k) => k) });

test("a cap drops whole top mip levels and keeps block sizes a multiple of four", () => {
  assert.deepEqual(withoutTopLevels(levels(2048, 2048, 12), 1024), { w: 1024, h: 1024, levels: levels(0, 0, 12).levels.slice(1) });
  assert.equal(withoutTopLevels(levels(1024, 1024, 11), 1024).w, 1024);
  assert.equal(withoutTopLevels(levels(2048, 2048, 1), 1024).w, 2048);
  assert.equal(withoutTopLevels(levels(2048, 160, 12), 512).w, 512);
  assert.equal(withoutTopLevels({ ...levels(2048, 24, 12), isBlocks: true }, 512).w, 1024);
});

test("two models with the same map share one decoded picture", async () => {
  globalThis.require ??= createRequire(import.meta.url); globalThis.__dirname ??= ""; globalThis.__filename ??= ""; reads.bytes = async (url) => new Uint8Array(readFileSync(url));
  const bytes = new Uint8Array(readFileSync(new URL("../../../scripts/spawn/fixtures/water/models/basis.glb", import.meta.url)));
  const a = await prepared("a", bytes), b = await prepared("b", bytes.slice());
  assert.ok(a.pictures.size > 0);
  assert.equal([...a.pictures.values()][0], [...b.pictures.values()][0]);
  desk.features.add("texture-compression-bc"); const c = await prepared("c", bytes.slice()); desk.features.delete("texture-compression-bc");
  assert.notEqual([...c.pictures.values()][0], [...a.pictures.values()][0]);
});
