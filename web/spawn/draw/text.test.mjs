import test from 'node:test';
import assert from 'node:assert/strict';
import { joined, words } from './text.mjs';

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
