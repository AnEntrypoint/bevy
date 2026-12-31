import test from "node:test";
import assert from "node:assert/strict";
import { parse } from "./ast.mjs";
import { unsaidWords } from "./shader-words.mjs";

const found = (text) => unsaidWords([{ path: "a.js", ast: parse(text, "a.js") }]).map((one) => one.name);

test("a shader word nobody says is named", () => {
  assert.deepEqual(found("export const s = `fn lit(a: f32) -> f32 { return a * moonLift_ + linearLevel_x; }`;"), ["moonLift_"]);
});

test("words the code declares, builds from parts, or the engine says are not named", () => {
  assert.deepEqual(found("function side_(u) {}\nexport const s = (k) => `fn limp${k}_(i: u32) {} var<private> own_: f32; fn a() { let b = own_ + limpR_(1u) + side_(1.0) + screenOutput_ + f32(isPick_) + seen__said; }`;"), []);
});
