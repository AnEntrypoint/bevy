import assert from 'node:assert/strict';
import test from 'node:test';
import { rumbleOf } from './effects.mjs';

test('a plain kind stays a plain buzz', () => { assert.equal(rumbleOf({ kind: 'light' }), null); assert.equal(rumbleOf({ kind: 'light', duration: 30 }), null); });
test('dual-rumble carries its delay and strengths, held to what a pad takes', () => {
  assert.deepEqual(rumbleOf({ kind: 'dual-rumble', startDelay: 50, duration: 9000, strongMagnitude: 2, weakMagnitude: 0.25 }), { type: 'dual-rumble', effect: { startDelay: 50, duration: 5000, strongMagnitude: 1, weakMagnitude: 0.25 } });
});
test('triggers rumble alone unless the body is asked for too', () => {
  assert.deepEqual(rumbleOf({ kind: 'trigger-rumble', leftTrigger: 0.5 }), { type: 'trigger-rumble', effect: { startDelay: 0, duration: 200, strongMagnitude: 0, weakMagnitude: 0, leftTrigger: 0.5, rightTrigger: 0 } });
});
