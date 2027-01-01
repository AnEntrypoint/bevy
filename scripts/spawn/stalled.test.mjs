import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";

const { stalled } = createRequire(import.meta.url)("./stalled.cjs");

test("a game whose frames all but stop is a failure", () => {
  assert.match(stalled([30, 30, 3, 4, 3, 2, 3, 30])[0], /3\.0 frames a second for 5 s, 2 s after/);
  assert.equal(stalled([60, 0, 0, 0, 0, 0]).length, 1);
});

test("a slow game, one long hitch and a run too short to judge are not", () => {
  assert.deepEqual(stalled([9, 10, 8, 9, 9, 10]), []);
  assert.deepEqual(stalled([30, 30, 0, 30, 30, 30]), []);
  assert.deepEqual(stalled([0, 0]), []);
});
