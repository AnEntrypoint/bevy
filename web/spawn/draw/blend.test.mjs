import assert from "node:assert/strict";
import { test } from "node:test";
import { blendOf, stateOf, OVER } from "./programs.mjs";

const linked = { groups: [[], []], vertex: [], entries: ["fragment_"] };
const target = (said) => stateOf(linked, { targets: [{ format: "rgba16float", ...(blendOf(said) && { blend: blendOf(said) }) }] }).split("\n").find((line) => line.startsWith("target"));

test("a part that only says it blends is mixed by its alpha, never written over what is behind it", () => {
  for (const said of [true, "alpha", 1]) assert.equal(target(said), "target rgba16float 15 add src-alpha one-minus-src-alpha add one one-minus-src-alpha");
});

test("a part that names its factors keeps them and one that does not blend is solid", () => {
  const added = { color: { srcFactor: "src-alpha", dstFactor: "one" }, alpha: OVER.alpha };
  assert.equal(target(added), "target rgba16float 15 add src-alpha one add one one-minus-src-alpha");
  for (const none of [false, null, undefined]) assert.equal(target(none), "target rgba16float 15");
});
