import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";

const { stalled, sagged, gapped } = createRequire(import.meta.url)("./stalled.cjs");

test("a game whose frames all but stop is a failure", () => {
  assert.match(stalled([30, 30, 3, 4, 3, 2, 3, 30])[0], /3\.0 frames a second for 5 s, 2 s after/);
  assert.equal(stalled([60, 0, 0, 0, 0, 0]).length, 1);
});

test("a slow game, one long hitch and a run too short to judge are not", () => {
  assert.deepEqual(stalled([9, 10, 8, 9, 9, 10]), []);
  assert.deepEqual(stalled([30, 30, 0, 30, 30, 30]), []);
  assert.deepEqual(stalled([0, 0]), []);
});

test("frames that sag for as long as shaders are built are a failure, against the rate once they are built", () => {
  const frames = [...Array(10).fill(30), ...Array(20).fill(9), ...Array(20).fill(24)], building = [...Array(10).fill(0), ...Array(20).fill(100), ...Array(20).fill(0)];
  assert.match(sagged(frames, building)[0], /9\.0 a second for 10 s, 10 s after the reveal, against 24 once built/);
});

test("a heavier scene, a short dip and building that keeps the rate are not", () => {
  const building = [...Array(10).fill(0), ...Array(20).fill(50), ...Array(20).fill(0)];
  assert.deepEqual(sagged([...Array(10).fill(30), ...Array(40).fill(20)], building), []);
  assert.deepEqual(sagged([...Array(10).fill(30), ...Array(4).fill(8), ...Array(36).fill(30)], building), []);
});

test("one gap of more than two seconds between frames is a failure", () => {
  assert.match(gapped({ ms: 2400, at: 50000 })[0], /2\.4 s without a frame, 50 s after/);
  assert.deepEqual(gapped({ ms: 900, at: 0 }), []);
  assert.deepEqual(gapped(null), []);
});
