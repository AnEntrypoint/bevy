import test from 'node:test';
import assert from 'node:assert/strict';
import { onceEach } from './once.mjs';

const heavy = "fn heavy(a: f32) -> f32 {\n var s = a;\n" + " s += 1.0;\n".repeat(2000) + " return s + seen;\n }\n";

test('a heavy function asked twice of the same values is asked once', () => {
  const out = onceEach("var<private> seen: f32;\n" + heavy + "fn both(a: f32) -> f32 {\n if (a > 0.0) {\n return heavy(a) * 2.0;\n }\n return heavy(a);\n }\n");
  assert.equal(out.match(/heavy\(a\)/g).length, 1);
  assert.match(out, /let once_heavy = heavy\(a\);\n\s*if \(a > 0\.0\)/);
});

test('different values or a private it reads being written between keep both calls', () => {
  const differing = "var<private> seen: f32;\n" + heavy + "fn both(a: f32) -> f32 {\n return heavy(a) + heavy(a + 1.0);\n }\n";
  assert.equal(onceEach(differing), differing);
  const written = "var<private> seen: f32;\n" + heavy + "fn both(a: f32) -> f32 {\n let x = heavy(a);\n seen = x;\n return x + heavy(a);\n }\n";
  assert.equal(onceEach(written), written);
});
