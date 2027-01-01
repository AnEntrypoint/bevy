import test from 'node:test';
import assert from 'node:assert/strict';
import { asOneSite } from './one-site.mjs';

const long = " s += 1.0;\n".repeat(2000);
const dice = "var<private> state: u32;\nfn heavy(a: f32, b: vec2<f32>) -> f32 {\n state = state * 5u + 1u;\n var s = a + b.x + f32(state);\n" + long + " return s;\n }\n";
const roomOf = (body, more = "") => dice + more + "fn room(k: f32) -> f32 {\n" + body + " }\n@fragment fn fragment_() -> @location(0) vec4f {\n return vec4f(room(1.0));\n }\n";
const branches = " if (k > 1.0) {\n let near = k * 2.0;\n return heavy(near, vec2<f32>(k, 1.0)) * near;\n }\n var x = 0.0;\n if (k > 0.5) { x = heavy(k, vec2<f32>(1.0, k)); }\n return x + heavy(k + 1.0, vec2<f32>(0.0));\n";
const calls = (text) => text.match(/(?<!fn )\bheavy\(/g).length;
const kept = (source) => assert.ok(asOneSite(source) === source, "changed");

test('a heavy function asked at several places of one tree is written out once', () => {
  const out = asOneSite(roomOf(branches));
  assert.equal(calls(out), 1);
  assert.match(out, /var<private> join_got_: array<f32, 3>;/);
  assert.match(out, /var<private> join_in1_: vec2<f32>;/);
  assert.match(out, /fn room\(k: f32\) -> f32 \{\n join_have_ = 0u;/);
});

test('places inside functions the tree calls are gathered too', () => {
  const trim = "fn trim(k: f32) -> f32 {\n return heavy(k, vec2<f32>(k)) * 0.5;\n }\n";
  const out = asOneSite(roomOf(" let a = trim(k);\n return a + heavy(a, vec2<f32>(a));\n", trim));
  assert.equal(calls(out), 1);
  assert.match(out, /let join_1_ = trim\(k\); if \(join_want_\) \{ return f32\(\); \}/);
});

test('a tree that could not be run again is left as written', () => {
  kept(roomOf(" state = 2u;\n let x = heavy(k, vec2<f32>(k));\n return x + heavy(x, vec2<f32>(x));\n"));
  kept(roomOf(" let x = heavy(k, vec2<f32>(k));\n return x + heavy(x, vec2<f32>(x)) + f32(state);\n"));
  kept(roomOf(" let x = heavy(k, vec2<f32>(k)) + fwidth(k);\n return x + heavy(x, vec2<f32>(x));\n"));
  kept(roomOf(" var x = 0.0;\n for (var i = 0; i < 2; i++) { x += heavy(k, vec2<f32>(k)); }\n return x + heavy(x, vec2<f32>(x));\n"));
  kept(roomOf(" let x = heavy(k, vec2<f32>(k));\n if (k > 0.0 && heavy(x, vec2<f32>(x)) > 0.0) { return 1.0; }\n return x;\n"));
  kept(roomOf(" if (k > 0.0) { return 1.0; } else if (heavy(k, vec2<f32>(k)) > 0.0) { return 2.0; }\n return heavy(k, vec2<f32>(k));\n"));
  kept("@group(0) @binding(0) var<storage, read_write> n: array<u32>;\n" + roomOf(" n[0] += 1u;\n let x = heavy(k, vec2<f32>(k));\n return x + heavy(x, vec2<f32>(x));\n"));
});

test('a scratch value the tree writes before reading may be written again', () => {
  const place = "var<private> stood: f32;\nfn place(k: f32) -> f32 {\n stood = k * 2.0;\n return stood;\n }\n";
  const out = asOneSite(roomOf(" let at = place(k);\n let x = heavy(at, vec2<f32>(k));\n return x + heavy(x, vec2<f32>(x));\n", place));
  assert.equal(calls(out), 1);
});

test('a shader of many functions is rewritten without holding the frame', () => {
  const heavies = Array.from({ length: 4 }, (_, i) => "fn large" + i + "(a: f32) -> f32 {\n var s = a;\n" + long + " return s;\n }\n").join("");
  const askers = Array.from({ length: 1500 }, (_, i) => "fn asker" + i + "(k: f32) -> f32 {\n return large" + (i % 4) + "(k);\n }\n").join("");
  const source = heavies + askers;
  const from = performance.now();
  kept(source);
  assert.ok(performance.now() - from < 1500, Math.round(performance.now() - from) + " ms");
});

test('one place, a light function or an entry that holds the places stays as written', () => {
  kept(roomOf(" return heavy(k, vec2<f32>(k));\n"));
  kept("fn light(a: f32) -> f32 { return a; }\nfn room(k: f32) -> f32 { return light(k) + light(k + 1.0); }\n");
  kept(dice + "@fragment fn fragment_() -> @location(0) vec4f {\n let x = heavy(1.0, vec2<f32>(1.0));\n return vec4f(x + heavy(x, vec2<f32>(x)));\n }\n");
});
