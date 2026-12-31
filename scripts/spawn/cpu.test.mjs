import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { unwritten } from "./convert.mjs";
import { Library } from "./library.mjs";
import { World } from "./world.mjs";

const lay = (files) => { const root = mkdtempSync(join(tmpdir(), "spawn-cpu-")); for (const [path, text] of Object.entries(files)) { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), text); } return root; };

test("a C source is carried over only where a library file asks for one that bevy has written", () => {
  const written = 'export const a = () => cpu("./arc.c")();', other = 'export const b = () => cpu("./pose.c")();';
  const game = lay({ "own.js": 'export const c = () => cpu("./arc.c");' }), held = lay({ "boxes/lays.mjs": written, "motion/motion.js": other });
  const world = new World(game, Library.local(held)), head = 'import{cpu}from"../../spawn/device/cpu.mjs";\n';
  const made = new Map(["boxes/lays.mjs", "motion/motion.js", "own.js"].map((path) => [`game/world/${path}`, head]));
  assert.deepEqual(unwritten(world, made).map((g) => g.path), ["motion/motion.js", "own.js"]);
  rmSync(game, { recursive: true }); rmSync(held, { recursive: true });
});
