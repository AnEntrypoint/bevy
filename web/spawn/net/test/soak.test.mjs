import assert from 'node:assert/strict';
import { test } from 'node:test';
import { soak } from './soak.mjs';

const seeds = Number(process.env.SOAK_SEEDS ?? 12);
for (let seed = 1; seed <= seeds; seed += 1) {
  test(`soak ${seed}: everybody ends with the same world`, async () => {
    const { joined, left, added, whole, tally, wrong } = await soak(seed);
    assert.notEqual(joined, Infinity);
    assert.equal(left.filter((page) => page.net.isHost).length, 1);
    assert.equal(wrong.length, 0, `${wrong.length} differences, host ${left.find((page) => page.net.isHost).name}\n${wrong.slice(0, 12).join('\n')}`);
    if (whole) assert.equal(tally, added);
    for (const page of left) assert.equal(page.net.state().trouble, null);
  });
}
