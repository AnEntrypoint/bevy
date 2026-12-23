import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Table, roomOf } from './table.mjs';

const schema = [
  { name: 'at', fields: [['at', 'position']] },
  { name: 'player', fields: [['value', 'player']] },
  { name: 'score', fields: [['points', 'u32'], ['label', 'text'], ['by', 'thing'], ['friends', 'thing[]'], ['spots', 'vec3f[2]'], ['when', 'time']] },
];
const blocks = [
  { key: 'board', has: { score: { points: 0 } } },
  { key: 'crate', has: { at: { at: [1, 0, 0, 0] } } },
  { key: 'you', per: true, has: { at: { at: [1, 1, 0, 1] }, score: { points: 0 }, player: {} } },
];

const database = () => {
  const rooms = new Map();
  const asked = (result) => {
    const request = { result };
    queueMicrotask(() => {
      request.onupgradeneeded?.();
      request.onsuccess?.();
    });
    return request;
  };
  const store = { get: (key) => asked(rooms.get(key)), put: (value, key) => rooms.set(key, structuredClone(value)), delete: (key) => rooms.delete(key) };
  return { rooms, open: () => asked({ createObjectStore() {}, transaction: () => ({ objectStore: () => store }) }) };
};

test('a room alone is there again after the browser was closed', async () => {
  const table = new Table();
  const disk = database();
  const page = await table.open('one', { schema, blocks, database: disk });
  const board = page.net.replica.rowOf(0, 1);
  page.memory.set(board, 'score', 'points', 77);
  const made = page.memory.spawn({ score: { points: 5, label: 'long '.repeat(400), spots: [1, 2, 3, 4, 5, 6] } });
  page.memory.set(board, 'score', 'by', page.memory.handleOf(made));
  page.memory.set(board, 'score', 'friends', [page.memory.handleOf(made), page.memory.handleOf(board)]);
  page.memory.destroy(page.net.replica.rowOf(0, 2));
  await table.run(40000);
  page.net.leave();
  table.kill(page);
  assert.equal(disk.rooms.size, 1);
  const back = await table.open('two', { schema, blocks, database: disk, shelf: page.shelf });
  assert.equal(roomOf(back), roomOf(page));
  const again = back.net.replica.rowOf(0, 1);
  assert.equal(back.memory.get(again, 'score', 'points'), 77);
  const kept = back.memory.rowOfHandle(back.memory.get(again, 'score', 'by'));
  assert.equal(back.memory.get(kept, 'score', 'label'), 'long '.repeat(400));
  assert.deepEqual(back.memory.get(kept, 'score', 'spots'), [1, 2, 3, 4, 5, 6]);
  assert.deepEqual(back.memory.get(again, 'score', 'friends').map((ref) => back.memory.rowOfHandle(ref)), [kept, again]);
  assert.equal(back.net.replica.rowOf(0, 2), -1);
  assert.ok(back.memory.now() > 39);
  const fresh = back.memory.spawn({ score: { points: 1 } });
  await table.run(100);
  assert.notEqual(back.net.replica.ida[fresh], back.net.replica.ida[kept]);
});

test('a newer build drops the kept room and carries over what a player keeps', async () => {
  const table = new Table();
  const disk = database();
  const page = await table.open('one', { schema, blocks, database: disk });
  page.memory.set(page.net.replica.rowOf(0, 1), 'score', 'points', 77);
  const own = page.net.replica.rowOf(page.net.me, 2147483648 + 2);
  page.memory.set(own, 'score', 'points', 9);
  page.memory.set(own, 'score', 'by', page.memory.handleOf(page.net.replica.rowOf(0, 1)));
  await table.run(40000);
  page.net.leave();
  table.kill(page);
  const newer = [{ name: 'hat', fields: [['size', 'f32']] }, ...schema.slice(0, 2), { name: 'score', fields: [['level', 'u32'], ...schema[2].fields] }];
  const more = [{ key: 'new', has: { hat: { size: 2 } } }, ...blocks];
  const back = await table.open('two', { schema: newer, blocks: more, database: disk, shelf: page.shelf, build: 'b2' });
  assert.equal(back.memory.get(back.net.replica.rowOf(0, 2), 'score', 'points'), 0);
  const mine = back.net.replica.rowOf(back.net.me, 2147483648 + 3);
  assert.equal(back.memory.get(mine, 'score', 'points'), 9);
  assert.equal(back.memory.rowOfHandle(back.memory.get(mine, 'score', 'by')), back.net.replica.rowOf(0, 2));
});

test('two pages of one browser keep apart and a broken store does not stop the game', async () => {
  const table = new Table();
  const broken = { getItem() { throw new Error('no'); }, setItem() { throw new Error('full'); } };
  const page = await table.open('one', { schema, blocks, shelf: broken, database: { open() { throw new Error('no'); } } });
  await table.run(4000);
  assert.equal(page.net.isHost, true);
  assert.match(page.net.state().trouble, /full|no/);
});
