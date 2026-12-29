import assert from "node:assert/strict";
import test from "node:test";
import { caughtUp , rebound } from "./ejected.mjs";

test("a file taken out of the library gets the pictures the library's file of today has beside it, and the passes it can draw them with", () => {
  const kept = 'import { eye } from "lib/eye";\nexport const textures = { old: { size: [1, 1] } };\nexport const overs = 1;\nexport const passes = [];\nexport const shader = "fn cast() {}";';
  const now = 'import { short, SIDE } from "./now.js";\nconst own = 2;\nexport const textures = { old: { size: [2, 2] }, fresh: { size: [SIDE, SIDE] }, hidden: { size: own } };\nexport const passes = [{ target: "fresh", shader: "cast", camera: [overs], quicker: short }, { target: "fresh", shader: "unwritten" }, { target: "old", shader: "cast" }];';
  const made = caughtUp(kept, now);
  assert.equal(made.slice(kept.length).trim(), 'import { SIDE as SIDE } from "./now.js";\nimport { short as short } from "./now.js";\nObject.assign(textures, { fresh: { size: [SIDE, SIDE] } });\npasses.push({ target: "fresh", shader: "cast", camera: [overs], quicker: short });');
  assert.equal(caughtUp("export const textures = make();", now), "export const textures = make();");
});

test("a function that reads what nothing provides any more is taken from today's library, and the copy's own stay", () => {
  const kept = "export const shader = `\nvar<uniform> oldRows: array<vec4f, 2>;\nfn row_(k: i32) -> vec3f { return oldRows[k].rgb; }\nfn skyOn(n: vec3f) -> vec3f { return row_(0); }\nfn mine(n: vec3f) -> vec3f { return skyOn(n); }\n`;\n";
  const now = "export const shader = `\nvar<uniform> newRows: array<vec4f, 1>;\nfn skyOn(n: vec3f) -> vec3f { return newRows[0].rgb; }\n`;\n";
  const made = rebound(kept, now, new Set());
  assert.match(made, /var<uniform> newRows/);
  assert.match(made, /fn skyOn\(n: vec3f\) -> vec3f \{ return newRows\[0\]\.rgb; \}/);
  assert.match(made, /fn mine/);
  assert.equal(rebound(kept, now, new Set(["oldRows"])), kept);
});
