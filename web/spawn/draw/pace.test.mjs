import assert from "node:assert/strict";
import { test } from "node:test";
import { isBehind, compileGate, slowness } from "./pace.mjs";

test("a frame waits for a device that is behind, not for one whose word comes late", () => {
  assert.equal(isBehind(undefined, 0, true), false);
  assert.equal(isBehind(2, 900, true), false);
  assert.equal(isBehind(4, 16, true), false);
  assert.equal(isBehind(3, 60, true), true);
  assert.equal(isBehind(4, 62, false), false);
  assert.equal(isBehind(3, 300, false), true);
  assert.equal(isBehind(13, 1, true), true);
});

test("frames drawn while the game is still being built are not judged, unless the building never ends", () => {
  const steady = compileGate();
  assert.equal(steady(false, 1), false);
  assert.equal(steady(false, 2), true);
  assert.equal(steady(true, 0.016), false);
  assert.equal(steady(false, 1), false);
  assert.equal(steady(false, 2), true);
  for (let i = 0; i < 180; i++) assert.equal(steady(true, 1), false);
  assert.equal(steady(true, 1), true);
});

test("a page is slow when most of its frames are, not for a burst of long ones", () => {
  const judge = slowness();
  let is = false;
  for (let i = 0; i < 240; i++) is = judge(i % 3 === 0 ? 0.5 : 0.016);
  assert.equal(is, false);
  for (let i = 0; i < 240; i++) is = judge(0.03);
  assert.equal(is, true);
  for (let i = 0; i < 240; i++) is = judge(0.02);
  assert.equal(is, true);
  for (let i = 0; i < 240; i++) is = judge(0.016);
  assert.equal(is, false);
});
