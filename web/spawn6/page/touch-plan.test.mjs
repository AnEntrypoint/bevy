import test from 'node:test';
import assert from 'node:assert/strict';
import { compile } from './bindings.mjs';
import { fromCentre, makeGestures, placeButtons, planOf } from './touch-plan.mjs';

const bound = compile({ axes: { moveX: { keys: 'a/d' }, moveZ: { keys: 's/w' } }, actions: { studio: { keys: ['f8'] }, jump: { keys: ['space'] }, dash: { touch: { gesture: 'double-tap' }, keys: ['q'] } } });
test('a game that says nothing gets a stick and its buttons, jump first', () => {
  const { surface } = planOf(undefined, bound);
  assert.deepEqual(surface.sticks, [{ x: 'moveX', y: 'moveZ' }]);
  assert.deepEqual(surface.buttons.map((button) => button.action), ['jump', 'studio']);
  assert.equal(surface.gestures['double-tap'], 'dash');
});
test('a surface that names what is not there says so and drops it', () => {
  const plan = planOf({ surfaces: { default: { buttons: [{ action: 'fly' }, { action: 'jump' }] } } }, bound);
  assert.equal(plan.surface.buttons.length, 1);
  assert.match(plan.diagnostics[0], /no fly/);
});
test('no two buttons cover each other or leave a small phone', () => {
  const { placed } = placeButtons(Array.from({ length: 8 }, (_, at) => ({ action: 'a' + at })), { width: 667, height: 375, safe: [0, 0, 21, 0], rail: { x: 615, y: 8, width: 44, height: 44 } });
  for (const a of placed) {
    assert.ok(a.x >= 0 && a.y >= 0 && a.x + a.size <= 667 && a.y + a.size <= 354);
    for (const b of placed) if (a !== b) assert.ok(Math.hypot(a.x + a.size / 2 - b.x - b.size / 2, a.y + a.size / 2 - b.y - b.size / 2) >= (a.size + b.size) / 2 - 1, a.button.action + ' over ' + b.button.action);
  }
});
test('a stick pushed up is plus one on y', () => {
  const { x, y } = fromCentre(0, -60, 48);
  assert.ok(Math.abs(x) < 1e-9 && Math.abs(y - 1) < 1e-9);
  assert.equal(fromCentre(2, 0, 48).size, 0);
});
test('a finger held still holds, and lets go when it lifts', () => {
  const sent = [];
  let due = null;
  const gestures = makeGestures((gesture, how) => sent.push(gesture + ' ' + how), (gesture) => gesture === 'hold', (run) => { due = run; return 1; }, () => { due = null; });
  gestures.down(1, 10, 10, 0, true);
  due();
  gestures.up(1, 500);
  assert.deepEqual(sent, ['hold hold', 'hold free']);
});
