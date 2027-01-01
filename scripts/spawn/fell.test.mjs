import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";

const { fell } = createRequire(import.meta.url)("./fell.cjs");
const walk = (...heights) => heights.map((y, i) => [1, 0, y, i]);

test("a player who drops through a floor and stays down is a failure", () => {
  assert.equal(fell(walk(0.9, 0.9, -1.4, -6.1, -6.1)).length, 1);
  assert.equal(fell([...walk(0.9, 0.9), null, ...walk(-6.1)]).length, 1);
  assert.match(fell(walk(0.9, -2, -6.1))[0], /dropped 7\.0 m/);
});

test("steps, jumps, slopes, being moved elsewhere and other spaces are not falls", () => {
  assert.deepEqual(fell(walk(0.9, 2.1, 0.9, 0.2, -1.8)), []);
  assert.deepEqual(fell(walk(9, 2, 9)), []);
  assert.deepEqual(fell([[1, 0, 20, 0], [1, 40, 1, 0], [1, 40, 1, 1]]), []);
  assert.deepEqual(fell([[2, 0, 20, 0], [1, 0, 1, 0]]), []);
  assert.deepEqual(fell([]), []);
});
