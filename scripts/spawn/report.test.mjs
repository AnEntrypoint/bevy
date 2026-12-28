import assert from "node:assert/strict";
import test from "node:test";
import { analyse, parse } from "./ast.mjs";
import { lacking, membersOf } from "./report.mjs";

test("a member of the engine's that the engine does not have stops the conversion", () => {
  const closed = new Map([["gpu", membersOf(parse("export const gpu = { mesh: 1, get limits() { return 2; }, dirty() {} };", "gpu.mjs"), "gpu")]]);
  const text = "gpu.mesh; gpu.limits; gpu.dirty(); gpu.a || 1; gpu.b?.(); gpu.c = 1; typeof gpu.d; gpu.gone(); gpu.gone(); { const gpu = {}; gpu.own; }", ast = parse(text, "x.js");
  analyse(ast);
  const found = lacking({ origin: () => "game", module: () => ({ ast }) }, ["x.js"], closed);
  assert.deepEqual(found.map((f) => f.what), ["gpu.gone: the engine has no such thing"]);
});
