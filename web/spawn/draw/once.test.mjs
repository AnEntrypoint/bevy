import test from 'node:test';
import assert from 'node:assert/strict';
import { onceEach } from './once.mjs';

const long = " s += 1.0;\n".repeat(2000);
const heavy = "fn heavy(a: f32) -> f32 {\n var s = a;\n" + long + " return s + seen;\n }\n";
const kept = (source) => assert.equal(onceEach(source), source);
const module_ = (functions) => "var<private> seen: f32;\n@group(0) @binding(0) var<storage, read_write> n: array<u32>;\n" + functions;

test('a heavy function asked twice of the same values in one block is asked once', () => {
  const out = onceEach(module_(heavy + "fn both(a: f32) -> f32 {\n let x = heavy(a) * 2.0;\n return x + heavy(a);\n }\n"));
  assert.equal(out.match(/heavy\(a\)/g).length, 1);
  assert.match(out, /let once_heavy = heavy\(a\);\n\s*let x = once_heavy/);
});

test('calls under different control flow keep their own', () => {
  kept(module_(heavy + "fn both(a: f32) -> f32 {\n if (a > 0.0) {\n return heavy(a) * 2.0;\n }\n return heavy(a);\n }\n"));
});

test('different values or something it reads being written between keep both calls', () => {
  kept(module_(heavy + "fn both(a: f32) -> f32 {\n return heavy(a) + heavy(a + 1.0);\n }\n"));
  kept(module_(heavy + "fn both(a: f32) -> f32 {\n let x = heavy(a);\n seen = x;\n return x + heavy(a);\n }\n"));
  const counted = "fn heavy(a: f32) -> f32 {\n var s = a;\n" + long + " return s + f32(n[0]);\n }\n";
  kept(module_(counted + "fn both(a: f32) -> f32 {\n let x = heavy(a);\n n[u32(a) + n[1]] = 2u;\n return x + heavy(a);\n }\n"));
});

test('a function that does something is called as often as written', () => {
  for (const act of ["n[0] += 1u;", "n[n[1]] = 1u;", "seen += a;", "seen = seen * 5.0 + a;", "discard;", "atomicAdd(&m, 1u);", "let p = &n[0]; *p = 1u;"]) {
    const acting = "fn heavy(a: f32) -> f32 {\n var s = a;\n " + act + "\n" + long + " return s;\n }\n";
    kept(module_(acting + "fn both(a: f32) -> f32 {\n let x = heavy(a);\n return x + heavy(a);\n }\n"));
    kept(module_(acting.replace("fn heavy", "fn inner") + "fn heavy(a: f32) -> f32 {\n return inner(a);\n }\nfn both(a: f32) -> f32 {\n let x = heavy(a);\n return x + heavy(a);\n }\n"));
  }
});

const twice = "fn both(a: f32) -> f32 {\n let x = heavy(a);\n return x + heavy(a);\n }\n";
const writing = (first) => "var<private> cache: f32;\nvar<private> seen: f32;\nfn heavy(a: f32) -> f32 {\n var s = a;\n " + first + "\n" + long + " return s + cache;\n }\n";
const shares = (source) => assert.ok(onceEach(source).includes("let once_heavy = heavy(a);"), "not shared");
const keeps = (source) => assert.ok(onceEach(source) === source, "shared");

test('a private value written whole before it is read is a cache and the call is shared', () => {
  shares(writing("cache = a * 2.0;") + twice);
  shares("var<private> cache: f32;\nfn fill(a: f32) {\n cache = a;\n }\nfn heavy(a: f32) -> f32 {\n fill(a);\n var s = cache;\n" + long + " return s;\n }\n" + twice);
});

test('a random number state is read before it is written, so each call stays', () => {
  const dice = "var<private> state: u32;\nfn roll() -> f32 {\n state = state * 1664525u + 1013904223u;\n return f32(state);\n }\nfn heavy(a: f32) -> f32 {\n var s = a + roll();\n" + long + " return s;\n }\n";
  keeps(dice + twice);
});

test('a memo, a conditional write and a partial write read back are not proven and stay', () => {
  keeps("var<private> has: bool;\nvar<private> cache: f32;\nfn heavy(a: f32) -> f32 {\n if (has) { return cache; }\n var s = a;\n" + long + " cache = s; has = true;\n return s;\n }\n" + twice);
  keeps(writing("if (a > 0.0) { cache = a; }") + twice);
  keeps("var<private> cache: vec2f;\nfn heavy(a: f32) -> f32 {\n cache.x = a;\n var s = cache.y;\n" + long + " return s;\n }\n" + twice);
  keeps("var<private> cache: f32;\nfn heavy(cache: f32) -> f32 {\n var s = cache;\n" + long + " return s;\n }\nfn other() { cache = cache + 1.0; }\nfn both(a: f32) -> f32 {\n let x = heavy(a);\n other();\n return x + heavy(a);\n }\n");
});

test('a cache that something else touches between the calls keeps both', () => {
  keeps(writing("cache = a;") + "fn both(a: f32) -> f32 {\n let x = heavy(a);\n cache = 1.0;\n return x + heavy(a);\n }\n");
  keeps(writing("cache = a;") + "fn both(a: f32) -> f32 {\n let x = heavy(a);\n let y = x + cache;\n return y + heavy(a);\n }\n");
  keeps(writing("cache = a;") + "fn both(a: f32) -> f32 {\n let y = cache + heavy(a);\n return y + heavy(a);\n }\n");
});
