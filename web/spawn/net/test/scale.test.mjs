import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Table, roomOf } from './table.mjs';

const THINGS = 20000;
const MOVERS = 1000;
const TICK_LIMIT_MS = Number(process.env.TICK_LIMIT_MS ?? 4);
const schema = [
  { name: 'at', fields: [['at', 'position']] },
  { name: 'rotation', fields: [['value', 'vec3f']] },
  { name: 'player', fields: [['value', 'player']] },
  { name: 'score', fields: [['points', 'u32'], ['fuel', 'f32'], ['label', 'text']] },
];
const blocks = [
  ...Array.from({ length: THINGS }, (_, i) => ({ key: `t${i}`, has: { at: { at: [1, i % 200, 0, Math.floor(i / 200)] }, rotation: {}, score: {} } })),
  { key: 'you', per: true, has: { at: { at: [1, 1, 0, 1] }, player: {} } },
];

test('20,000 things with 1,000 moving cost little of a frame on both sides', async () => {
  const table = new Table({ delay: 30, rate: 250000 });
  const host = await table.open('host', { schema, blocks });
  const guest = await table.open('guest', { schema, blocks, room: roomOf(host), viewer: () => [1, 0, 0, 0] });
  await table.until(() => guest.net.replica.up !== null, 20000);
  host.tick = () => {
    for (let i = 0; i < MOVERS; i += 1) {
      const row = host.net.replica.rowOf(0, i * 20 + 1);
      host.memory.set(row, 'at', 'at', [1, i % 200, Math.sin(table.time / 500 + i), i / 200]);
    }
  };
  const spent = new Map([[host, []], [guest, []]]);
  for (const [page, times] of spent) {
    const { before, after } = page.net;
    let open = 0;
    page.net.before = () => {
      const at = performance.now();
      before();
      open = performance.now() - at;
    };
    page.net.after = () => {
      const at = performance.now();
      after();
      times.push(open + performance.now() - at);
    };
  }
  await table.run(8000);
  for (const [page, times] of spent) {
    const late = times.slice(-240).sort((a, b) => a - b);
    const mean = late.reduce((a, b) => a + b) / late.length;
    console.log(`${page.name}: mean ${mean.toFixed(2)} ms, p95 ${late[Math.floor(late.length * 0.95)].toFixed(2)} ms, worst ${late.at(-1).toFixed(2)} ms`);
    assert.ok(mean < TICK_LIMIT_MS, `${page.name} ${mean} ms`);
  }
  console.log(JSON.stringify(host.net.state().links));
});

test('20,000 changed things reach a joiner in pieces while the game goes on', async () => {
  const table = new Table({ delay: 40, loss: 0.02, rate: 200000 });
  const host = await table.open('host', { schema, blocks });
  for (let i = 0; i < THINGS; i += 1) host.memory.set(host.net.replica.rowOf(0, i + 1), 'score', 'points', i + 7);
  await table.run(100);
  const guest = await table.open('guest', { schema, blocks, room: roomOf(host), viewer: () => [1, 0, 0, 0] });
  await table.until(() => guest.net.replica.up !== null, 20000);
  const points = (i) => guest.memory.get(guest.net.replica.rowOf(0, i + 1), 'score', 'points');
  const near = await table.until(() => points(0) === 7 && points(205) === 212, 20000);
  const all = await table.until(() => points(THINGS - 1) === THINGS + 6 && Array.from({ length: THINGS }, (_, i) => points(i)).every((value, i) => value === i + 7), 60000);
  console.log(`near after ${Math.round(near)} ms, all after ${Math.round(all)} ms`);
  assert.ok(near < 1000 && all < 20000, `${near} ${all}`);
});
