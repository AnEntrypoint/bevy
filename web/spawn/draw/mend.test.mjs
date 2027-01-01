import test from "node:test";
import assert from "node:assert/strict";
import { mend } from "./mend.mjs";
import { makeProgram, settlePrograms } from "./programs.mjs";
import { desk } from "./desk.mjs";

const HEAD = "struct S { v: vec4f }\n@group(1) @binding(0) var<uniform> u: S;\nfn f(a: u32, b: vec4f) -> vec4f { ", TAIL = " return b; }\n";
const mended = (body) => mend(HEAD + body + TAIL).slice(HEAD.length, -TAIL.length);

test("a product or a sum beside a bit operator is bracketed, which the shader language asks for", () => {
  assert.equal(mended("let x = a * 3u ^ 5u;"), "let x = (a * 3u) ^ 5u;");
  assert.equal(mended("let x = 5u ^ a * 3u;"), "let x = 5u ^ (a * 3u);");
  assert.equal(mended("let x = a * 7u ^ a * 9u ^ a;"), "let x = (a * 7u) ^ (a * 9u) ^ a;");
  assert.equal(mended("let x = a + 3u ^ a >> 2u;"), "let x = (a + 3u) ^ (a >> 2u);");
  assert.equal(mended("var x = a; x ^= a * 7u ^ a;"), "var x = a; x ^= (a * 7u) ^ a;");
  assert.equal(mended("let x = f32(a * 3u ^ 5u);"), "let x = f32((a * 3u) ^ 5u);");
});

test("a number compared with a vector is written as a vector of its size", () => {
  assert.equal(mended("let x = b > 0.5;"), "let x = b > vec4<f32>(0.5);");
  assert.equal(mended("let x = b.xyz <= 1.0;"), "let x = b.xyz <= vec3<f32>(1.0);");
  assert.equal(mended("let x = 0.5 < u.v;"), "let x = vec4<f32>(0.5) < u.v;");
  assert.equal(mended("return select(b, b * 0.0, b > 0.5);"), "return select(b, b * 0.0, b > vec4<f32>(0.5));");
});

test("a shader already written that way is left as it is", () => {
  for (const said of ["let x = (a * 3u) ^ 5u;", "let x = b > vec4f(0.5);", "let x = b * 0.5;"]) assert.equal(mended(said), said);
});

test("a program the device refuses is mended once and built again, and is not told lost", () => {
  const states = new Map(), asked = [];
  desk.engine = { draw_program: (id, state, wgsl) => { asked.push(wgsl); states.set(id, 0); }, draw_program_state: (id) => states.get(id), draw_drop: () => {} };
  const said = HEAD + "let x = a * 3u ^ 5u; let y = b > 0.5;" + TAIL, one = makeProgram("m", said, "a");
  states.set(one.id, 2);
  settlePrograms();
  assert.deepEqual(asked, [said, mend(said)]);
  assert.equal(one.done, false);
  states.set(one.id, 1);
  settlePrograms();
  assert.equal(one.isReady, true);
  assert.equal(one.isLost, false);
});
