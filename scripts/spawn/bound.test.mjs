import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { convert } from "./convert.mjs";

const lay = (files) => { const root = mkdtempSync(join(tmpdir(), "spawn-bound-")); for (const [path, text] of Object.entries(files)) { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), text); } return root; };
const model = (name) => "cdn/value." + name.repeat(64) + ".glb";

test("a bound model that nothing places is fetched at publish and never before the first frame", async () => {
  const game = lay({ "world.yml": "tools: []\n", "room.yml": "one:\n  stool: true\n", "stool.js": `export const schema = "bool";\nexport const model = "${model("a")}";\n`, "vase.js": `export const schema = "bool";\nexport const model = "${model("b")}";\n` });
  const out = mkdtempSync(join(tmpdir(), "spawn-bound-site-"));
  await convert(game, out, { offline: true, "without-engine": true, media: "remote", library: lay({}) });
  const said = JSON.parse(readFileSync(join(out, "media.json"), "utf8")), { default: load } = await import(join(out, "game/load.mjs"));
  assert.deepEqual(said.files.filter((f) => f.names.some((n) => n.endsWith(".glb"))).length, 2);
  assert.deepEqual([...said.first.media, ...Object.keys(load.media)].filter((at) => at.endsWith(".glb")), []);
  for (const dir of [game, out]) rmSync(dir, { recursive: true });
});
