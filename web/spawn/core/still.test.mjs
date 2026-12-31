import assert from 'node:assert/strict';
import { test } from 'node:test';
import { state } from './memory.mjs';
import { lay, fill, tick, WARM_TICKS } from './start.mjs';
import { module } from './world.mjs';

async function begin(seen, device, players) {
  const net = { runs: () => 1, before() { seen.before += 1; }, after() { seen.after += 1; }, players };
  const load = { 'walker.js': async () => { module('walker.js', { step() { seen.steps += 1; } }, {}); } };
  await lay({ name: 'test', tools: [{ path: 'walker.js' }], parts: {}, properties: {}, types: {}, blocks: [], places: {}, media: {}, order: ['walker.js'], load }, { net, device: { fault: (error) => { throw error; }, beat() {}, still() {}, settle() {}, ...device } });
  await fill();
}

const counted = () => ({ before: 0, after: 0, steps: 0 });
const run = (many) => { for (let i = 0; i < many; i += 1) tick(); };

test('before the reveal the game clock stops after warming while the room is still served', async () => {
  const seen = counted();
  let shown = false;
  await begin(seen, { revealed: () => shown }, undefined);
  const from = state.tick;
  run(WARM_TICKS + 50);
  assert.equal(state.tick - from, WARM_TICKS);
  assert.equal(seen.steps, WARM_TICKS);
  assert.equal(seen.before, WARM_TICKS + 50);
  assert.equal(seen.after, WARM_TICKS + 50);
  shown = true;
  run(3);
  assert.equal(seen.steps, WARM_TICKS + 3);});

test('the clock keeps running before the reveal when others are in the room', async () => {
  const seen = counted();
  await begin(seen, { revealed: () => false }, { here: () => [1, 2] });
  run(WARM_TICKS + 10);
  assert.equal(seen.steps, WARM_TICKS + 10);
});
