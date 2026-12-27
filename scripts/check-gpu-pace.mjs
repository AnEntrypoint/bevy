import assert from 'node:assert/strict';
import { test } from 'node:test';
import { paceDrawing } from '../web/game/gpu-pace.mjs';

const turn = () => new Promise((resolve) => setImmediate(resolve));

async function computer() {
  const [waiting, rests, timers] = [[], [], []];
  let time = 0;
  class Adapter {
    async requestDevice() {
      return { queue: { submitted: 0, submit() { this.submitted += 1; }, onSubmittedWorkDone: () => new Promise((resolve) => waiting.push(resolve)) } };
    }
  }
  paceDrawing((resting) => rests.push(resting), { Adapter, now: () => time, later: (run, ms) => timers.push({ run, ms }) });
  const { queue } = await new Adapter().requestDevice();
  return {
    queue,
    rests,
    timers,
    pass() {
      const { run, ms } = timers.shift();
      time += ms;
      run();
    },
    async draw(submits = 1) {
      for (let made = 0; made < submits; made += 1) queue.submit([]);
      await turn();
    },
    async finish(ms) {
      time += ms;
      waiting.shift()();
      await turn();
    },
  };
}

test('the first frame is waited for, because nothing is known of the computer yet', async () => {
  const { draw, finish, rests } = await computer();
  await draw();
  assert.deepEqual(rests, [true]);
  await finish(400);
  assert.deepEqual(rests, [true, false]);
});

test('a slow computer has one unfinished frame at a time', async () => {
  const { draw, finish, rests } = await computer();
  for (let frame = 0; frame < 3; frame += 1) {
    await draw(4);
    await finish(400);
  }
  assert.deepEqual(rests, [true, false, true, false, true, false]);
});

test('a computer that needs a second for a frame draws nothing for as long again, so other work gets its turn', async () => {
  const { draw, finish, pass, rests, timers } = await computer();
  await draw();
  await finish(4000);
  assert.deepEqual([rests, timers.map(({ ms }) => ms)], [[true], [4000]]);
  pass();
  assert.deepEqual(rests, [true, false]);
});

test('a quick computer draws on until three frames wait', async () => {
  const { draw, finish, rests } = await computer();
  await draw();
  await finish(8);
  rests.length = 0;
  await draw();
  await draw();
  assert.deepEqual(rests, []);
  await draw();
  assert.deepEqual(rests, [true]);
  await finish(8);
  assert.deepEqual(rests, [true, false]);
});

test('every submit still reaches the queue, and a browser without WebGPU is left alone', async () => {
  const { draw, queue } = await computer();
  await draw(5);
  await draw(2);
  assert.equal(queue.submitted, 7);
  paceDrawing(() => assert.fail('nothing to pace'), { Adapter: undefined });
});
