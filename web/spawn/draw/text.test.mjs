import test from 'node:test';
import assert from 'node:assert/strict';
import { joined, parse, words } from './text.mjs';

const said = (text) => joined(words(text).words);

test('a comparison a driver would read as a template list is put in parentheses', () => {
  assert.equal(said('a(mz<24.72,mz>16.34)'), 'a((mz) < 24.72, mz > 16.34)');
});

test('a type written after a wrapping call stays a template list', () => {
  const list = words('vec3f(bitcast<f32>(x))').words;
  list[2] = 'f32(' + list[2];
  list[list.length - 2] += ')';
  assert.equal(joined(list), 'vec3f(f32(bitcast < f32 >(x )))');
});

test('a wrapped name compared before a greater-than stays inside its wrapping call', () => {
  const list = words('a(mz<2,mz>1)').words;
  list[2] = 'f32(' + list[2];
  list[4] += ')';
  assert.equal(joined(list), 'a(f32((mz) < 2), mz > 1)');
});

test('a let that is written again is a var, and a pointer stays a let', () => {
  const { items } = parse('fn f() { let a = 1.0; let b = vec2f(0.0); let p = &q; let c = 2u; let d = 1; a = mix(a, 1.0, 0.5); b.x += 1.0; p.x = 1.0; c >>= 1u; let e = d + 1; }', 't');
  const out = joined(items[0].words);
  for (const name of ['a', 'b', 'c']) assert.match(out, new RegExp('var ' + name + ' ='));
  for (const name of ['p', 'd', 'e']) assert.match(out, new RegExp('let ' + name + ' ='));
});
