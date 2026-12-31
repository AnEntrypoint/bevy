import { test } from "node:test";
import assert from "node:assert/strict";
import { boardsOf, marksOf, scoreText } from "./boards.mjs";

const config = { achievements: { first: { name: "First", description: "Begin" }, secret: { name: "Secret", hidden: true }, later: {} }, leaderboards: { lap: { name: "Lap", direction: "asc", format: "time" }, coins: { direction: "desc" } } };

test("a time is told in minutes and seconds, any other score as a number", () => {
  assert.equal(scoreText(5.4, "time"), "0:05.40");
  assert.equal(scoreText(83.456, "time"), "1:23.46");
  assert.equal(scoreText(3723.5, "time"), "1:02:03.50");
  assert.equal(scoreText(59.999, "time"), "1:00.00");
  assert.equal(scoreText(12, undefined), (12).toLocaleString());
  assert.equal(scoreText("gold", "time"), "gold");
});

test("an achievement is earned by a milestone of its key, a hidden one shows only then", () => {
  const before = boardsOf(config, {});
  assert.deepEqual(before.achievements.map((a) => [a.name, a.earned]), [["First", false], ["later", false]]);
  assert.deepEqual(before.boards, [{ name: "Lap", best: null }, { name: "coins", best: null }]);
  const after = boardsOf(config, { milestones: { secret: 0 }, scores: { lap: 61, extra: 3 } });
  assert.deepEqual(after.achievements.map((a) => [a.name, a.earned]), [["First", false], ["Secret", true], ["later", false]]);
  assert.deepEqual(after.boards.map((b) => [b.name, b.best]), [["Lap", "1:01.00"], ["coins", null], ["extra", "3"]]);
});

test("there is nothing to show of a game that has no board and earned nothing", () => {
  assert.equal(boardsOf({ achievements: null, leaderboards: null }, { stats: { jumps: 3 } }), null);
  assert.equal(boardsOf(undefined, {}), null);
});

test("marks are read from the game's own key, and a browser that keeps nothing has none", () => {
  const asked = [];
  assert.deepEqual(marksOf(() => ({ getItem: (key) => { asked.push(key); return '{"scores":{"a":1}}'; } }), "abc"), { scores: { a: 1 } });
  assert.deepEqual(asked, ["spawn:abc:marks"]);
  assert.deepEqual(marksOf(() => { throw new Error("denied"); }, "abc"), {});
  assert.deepEqual(marksOf(() => ({ getItem: () => "not json" }), "abc"), {});
});
