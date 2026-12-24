import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { desk } from "./desk.mjs";
import { draw, target } from "./frame.mjs";

const calls = { begun: 0, shown: 0, sent: 0 }, engine = { open: 0, timed: false, lag: 0 };
desk.engine = new Proxy({ draw_open: () => engine.open, draw_begin() { calls.begun++; return engine.timed; }, draw_show() { calls.shown++; }, draw_submit() { calls.sent++; return 0; }, draw_program_state: () => 1, draw_texture: () => true, draw_group: () => true, draw_pass: () => true, draw_count: () => true, draw_lag: () => engine.lag }, { get: (its, name) => its[name] ?? (() => undefined) });
desk.limits = { maxTextureDimension2D: 8192, maxTextureDimension3D: 2048 };
Object.assign(desk, { quality: "low", frame: 0, wide: 64, high: 32, cssWide: 64, cssHigh: 32, ready: true });
desk.world = { view: null, localPlayer: () => null, now: () => 0, columns: {} };

test("every frame is drawn whatever draw_begin says about timing it", async () => {
  const { shared, readyKinds } = await import("./materials.mjs"), { Buffer } = await import("./gpu.mjs");
  readyKinds();
  for (const name of ["things", "seen", "looks", "bones", "scene", "lamps"]) shared[name] ??= new Buffer(4096);
  for (let k = 0; k < 32; k++) { engine.timed = k % 8 === 0; draw(1 / 120, 1); }
  assert.deepEqual([calls.begun >= 32, calls.shown], [true, 32]);
  assert.ok(target.hdr);
  engine.open = 3; engine.lag = 50; draw(1 / 120, 1); assert.equal(calls.shown, 33, "a word that comes late holds no frame back");
  engine.lag = 300; draw(1 / 120, 1); assert.equal(calls.shown, 33, "with three frames unfinished on a slow device it waits");
  engine.open = 2; draw(1 / 120, 1); assert.equal(calls.shown, 34);
});

test("nobody takes the answer of draw_begin for a word on drawing", () => {
  const here = new URL("./", import.meta.url);
  for (const file of readdirSync(here).filter((name) => name.endsWith(".mjs") && !name.endsWith(".test.mjs"))) assert.doesNotMatch(readFileSync(new URL(file, here), "utf8"), /[!=(&|?]\s*engine\.draw_begin\(/, file);
});
