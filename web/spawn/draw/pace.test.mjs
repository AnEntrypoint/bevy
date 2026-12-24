import assert from "node:assert/strict";
import { test } from "node:test";
import { isBehind } from "./pace.mjs";

test("a frame waits for a device that is behind, not for one whose word comes late", () => {
  assert.equal(isBehind(undefined, 0, true), false);
  assert.equal(isBehind(2, 900, true), false);
  assert.equal(isBehind(4, 16, true), false);
  assert.equal(isBehind(3, 60, true), true);
  assert.equal(isBehind(4, 62, false), false);
  assert.equal(isBehind(3, 300, false), true);
  assert.equal(isBehind(13, 1, true), true);
});
