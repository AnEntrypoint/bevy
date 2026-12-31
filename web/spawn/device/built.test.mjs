import test from "node:test";
import assert from "node:assert/strict";
import { nameOf, words } from "./built.mjs";

test("the chip is named from what the browser tells", () => {
  assert.equal(nameOf({ vendor: "amd", architecture: "rdna-2", device: "", description: "" }), "amd rdna-2");
  assert.equal(nameOf({ vendor: "nvidia", description: "RTX 3060" }), "RTX 3060");
  assert.equal(nameOf({ vendor: "", architecture: "" }), "");
  assert.equal(nameOf(null), "");
});

test("the line says how long the full picture took, or what is still building", () => {
  assert.equal(words({ standIns: 0, building: 0, lost: [] }, "amd rdna-2", 8420), "Graphics chip: amd rdna-2. Full picture after 8.4 s");
  assert.equal(words({ standIns: 3, building: 5, lost: [] }, "", 0), "Graphics chip: this browser does not say. Still building: 3 stand-ins");
  assert.equal(words({ standIns: 0, building: 0, lost: ["a"] }, "x", 1000), "Graphics chip: x. Full picture after 1.0 s, 1 parts could not be built");
});
