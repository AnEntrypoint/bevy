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
  for (const act of ["n[0] += 1u;", "n[n[1]] = 1u;", "seen = a;", "discard;", "atomicAdd(&m, 1u);", "let p = &n[0]; *p = 1u;"]) {
    const acting = "fn heavy(a: f32) -> f32 {\n var s = a;\n " + act + "\n" + long + " return s;\n }\n";
    kept(module_(acting + "fn both(a: f32) -> f32 {\n let x = heavy(a);\n return x + heavy(a);\n }\n"));
    kept(module_(acting.replace("fn heavy", "fn inner") + "fn heavy(a: f32) -> f32 {\n return inner(a);\n }\nfn both(a: f32) -> f32 {\n let x = heavy(a);\n return x + heavy(a);\n }\n"));
  }
});
