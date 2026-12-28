import assert from "node:assert/strict";
import test from "node:test";
import { parse } from "./ast.mjs";
import { classify, document, membersOf } from "./support.mjs";

test("an API is native before it is library, shim, away or missing", () => {
  const have = { runtime: new Set(["a"]), library: new Set(["a", "b"]), converter: new Set(["b", "c"]), stays: new Set(["c", "d"]) };
  assert.deepEqual(["a", "b", "c", "d", "e"].map((n) => classify(n, have)), ["native", "library", "shim", "away", "missing"]);
});

test("members of an engine object are read to two levels, through optional chains", () => {
  const found = membersOf(parse("ctx.world.time; ctx?.self.state.hidden; other.x;", "a.js"), (n) => n.name === "ctx").map((c) => c.join("."));
  assert.deepEqual([...new Set(found)].sort(), ["ctx.self", "ctx.self.state", "ctx.world", "ctx.world.time"]);
});

test("the table holds one row for an API, with every game that uses it", () => {
  const { rows, text } = document([{ name: "one", generation: 7, uses: [{ api: "me", is: "native" }, { api: "me", is: "native" }] }, { name: "two", generation: 7, uses: [{ api: "me", is: "native" }, { api: "gone", is: "missing" }] }]);
  assert.deepEqual(rows.map((r) => [r.api, r.is, [...r.games]]), [["gone", "missing", ["two"]], ["me", "native", ["one", "two"]]]);
  assert.match(text, /\| 7 \| 1 \| 0 \| 0 \| 0 \| 1 \| 2 \|/);
});
