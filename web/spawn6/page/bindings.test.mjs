import test from 'node:test';
import assert from 'node:assert/strict';
import { codesOf, compile, labelOf } from './bindings.mjs';

test('key names of a config become key codes', () => {
  assert.deepEqual(codesOf(' '), ['Space']);
  assert.deepEqual(codesOf('shift'), ['ShiftLeft', 'ShiftRight']);
  assert.deepEqual(codesOf('e'), ['KeyE']);
  assert.deepEqual(codesOf('F8'), ['F8']);
  assert.deepEqual(codesOf('ArrowUp'), ['ArrowUp']);
  assert.deepEqual(codesOf('tab'), []);
});
test('axes take pairs of keys and the left stick, actions take pad buttons in order', () => {
  const told = [], bound = compile({ axes: { moveX: { keys: 'a/d/left/right' }, moveZ: { keys: 's/w' } }, actions: { jump: { keys: ['space'] }, use: { keys: 'e', gamepad: 'a' }, map: { keys: ['Tab'] } } }, { tell: (text) => told.push(text) });
  assert.equal(bound.axis.get('moveX').pairs.length, 2);
  assert.deepEqual(bound.axis.get('moveZ').pad, { stick: 1, sign: -1 });
  assert.equal(bound.action.get('use').pad, 0);
  assert.equal(bound.action.get('jump').pad, 1);
  assert.match(told[0], /map.*Tab.*kept by the browser/);
});
test('a label names the key, the button or the finger', () => {
  const bound = compile({ actions: { jump: { keys: ['space'] } }, axes: { moveX: { keys: 'a/d' } } });
  assert.equal(labelOf(bound, 'actions', 'jump', 'keyboard'), 'Space');
  assert.equal(labelOf(bound, 'actions', 'jump', 'gamepad'), 'A');
  assert.equal(labelOf(bound, 'actions', 'jump', 'touch'), 'JUMP');
  assert.equal(labelOf(bound, 'axes', 'moveX', 'keyboard'), 'A/D');
  assert.equal(labelOf(bound, 'actions', 'none', 'keyboard'), null);
});
test('a rebound key replaces the keys of the game', () => {
  const bound = compile({ actions: { jump: { keys: ['space'] } } }, { rebound: { jump: ['KeyJ'] } });
  assert.deepEqual(bound.action.get('jump').codes, ['KeyJ']);
});
