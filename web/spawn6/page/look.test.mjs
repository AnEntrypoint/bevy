import test from 'node:test';
import assert from 'node:assert/strict';
import { lockOf, makeLook } from './look.mjs';

const own = { lookSensitivity: 1, invertY: false };
test('mouse to the right turns the view to the right and mouse up looks up', () => {
  const look = makeLook(own), out = {};
  look.camera = { orientation: { source: 'look' }, sensitivity: 3 };
  look.pixels(100, -100, false);
  assert.ok(Math.abs(look.view.yaw + 0.18) < 1e-9);
  assert.ok(Math.abs(look.view.pitch - 0.18) < 1e-9);
  look.take(out);
  assert.ok(Math.abs(out.lookX - 0.06) < 1e-9);
  look.take(out);
  assert.equal(out.lookX, 0);
});
test('pitch keeps to the limits, a script may set it', () => {
  const look = makeLook(own);
  look.camera = { orientation: { source: 'look' }, minPitch: -0.5, maxPitch: 0.5 };
  look.pixels(0, 100000, false);
  assert.equal(look.view.pitch, -0.5);
  look.write('pitch', 2);
  assert.equal(look.view.pitch, 0.5);
});
test('a camera that does not take its look from the player leaves it alone', () => {
  const look = makeLook(own);
  look.camera = { orientation: { source: 'script' } };
  look.pixels(100, 100, false);
  assert.deepEqual({ ...look.view }, { yaw: 0, pitch: 0 });
  assert.equal(look.isHeld, false);
});
test('pointerLock words', () => {
  assert.equal(lockOf(undefined, false), 'locked');
  assert.equal(lockOf(undefined, true), 'free');
  assert.equal(lockOf(false, false), 'free');
  assert.equal(lockOf('drag', false), 'any');
  assert.equal(lockOf({ drag: 'right' }, false), 2);
});
