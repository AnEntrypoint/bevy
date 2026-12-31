import assert from 'node:assert/strict';
import { test } from 'node:test';
import { roomOf, Table } from './table.mjs';

const PER = 2147483648;
const schemaOf = (server) => [
  { name: 'player', fields: [['value', 'player']] },
  { name: 'score', fields: [['points', 'u32'], ['label', 'text']] },
  ...(server ? [{ name: 'dealt', server: true, fields: [['card', 'u8']] }] : []),
];
const blocks = [
  { key: 'board', has: { score: { points: 0 } } },
  { key: 'you', per: true, has: { score: { points: 0 }, player: {} } },
  { key: 'vault', per: true, keep: 'room', private: true, has: { score: { points: 0, label: '' }, player: {} } },
  { key: 'pad', per: true, keep: 'slot', has: { score: { points: 3 }, player: {} } },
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

const own = (page, block, of = page) => page.net.replica.rowOf(of.net.me, PER + block);
const start = (page) => {
  for (const block of [1, 2, 3]) page.memory.set(own(page, block), 'player', 'value', page.net.me);
  return page;
};
const isGuest = (page) => page.net.state().role === 'guest' && !page.net.waits();

async function three(server) {
  const table = new Table();
  const schema = schemaOf(server);
  const host = start(await table.open('host', { schema, blocks }));
  await table.run(10000);
  const guest = start(await table.open('guest', { schema, blocks, room: roomOf(host) }));
  const third = start(await table.open('third', { schema, blocks, room: roomOf(host) }));
  assert.notEqual(await table.until(() => isGuest(guest) && isGuest(third), 20000), Infinity);
  return { table, host, guest, third, schema };
}

const heardWords = (table, word) => {
  const heard = [];
  const { carry } = table;
  table.carry = (from, to, bytes, sure) => {
    if (new TextDecoder('latin1').decode(bytes).includes(word)) heard.push([from.page.name, to?.page.name]);
    return carry.call(table, from, to, bytes, sure);
  };
  return heard;
};

test('a private thing is told to nobody when no rule of the room can write it', async () => {
  const { table, host, guest, third } = await three(false);
  const heard = heardWords(table, 'secretword');
  guest.memory.set(own(guest, 2), 'score', 'label', 'secretword');
  host.memory.set(own(host, 2), 'score', 'label', 'secretword');
  await table.run(3000);
  assert.deepEqual(heard, []);
  for (const page of [host, third]) assert.equal(own(page, 2, guest), -1);
  assert.equal(own(guest, 2, host), -1);
  assert.ok(own(host, 1, guest) > 0 && own(third, 1, guest) > 0);
  assert.equal(guest.net.mine[own(guest, 2)], 1);
});

test('with a rule of the room a private thing goes to the host alone, and its owner brings it to the next host', async () => {
  const { table, host, guest, third } = await three(true);
  const heard = heardWords(table, 'secretword');
  guest.memory.set(own(guest, 2), 'score', 'label', 'secretword');
  await table.run(3000);
  assert.equal(host.memory.get(own(host, 2, guest), 'score', 'label'), 'secretword');
  assert.equal(host.memory.keyOf(own(host, 2, guest)), 'vault');
  assert.equal(own(third, 2, guest), -1);
  assert.ok(heard.length > 0 && heard.every(([from, to]) => from === 'guest' && to === 'host'));
  host.memory.set(own(host, 2, guest), 'score', 'points', 5);
  await table.run(2000);
  assert.equal(guest.memory.get(own(guest, 2), 'score', 'points'), 5);
  table.kill(host);
  assert.notEqual(await table.until(() => [guest, third].filter((page) => page.net.isHost).length === 1 && [guest, third].filter(isGuest).length === 1, 40000), Infinity);
  await table.run(20000);
  const [ruler, other] = guest.net.isHost ? [guest, third] : [third, guest];
  assert.equal(guest.memory.get(own(guest, 2), 'score', 'label'), 'secretword');
  assert.ok(own(ruler, 2, other) > 0);
  assert.equal(own(other, 2, ruler), -1);
});

test('a host that hands the room over forgets what it knew of the others', async () => {
  const { table, host, guest, third } = await three(true);
  assert.ok(own(host, 2, third) > 0);
  host.net.hidden(true);
  assert.notEqual(await table.until(() => isGuest(host), 20000), Infinity);
  await table.run(3000);
  for (const other of [guest, third]) assert.equal(own(host, 2, other), -1);
  assert.ok(own(host, 2) > 0);
});

test('a thing kept per room stays in its room, one kept per player follows, and the room save holds no private thing', async () => {
  const table = new Table();
  const schema = schemaOf(true);
  const disk = database();
  const page = start(await table.open('one', { schema, blocks, database: disk }));
  page.memory.set(own(page, 1), 'score', 'points', 8);
  page.memory.set(own(page, 2), 'score', 'label', 'secretword');
  await table.run(40000);
  page.net.leave();
  table.kill(page);
  const home = [...disk.rooms.entries()].filter(([key]) => !key.startsWith('own:'));
  assert.equal(home.length, 1);
  assert.ok(!new TextDecoder('latin1').decode(home[0][1].bytes).includes('secretword'));
  const away = await table.open('away', { schema, blocks, database: disk, shelf: page.shelf, room: 'elsewhere' });
  assert.equal(away.memory.get(own(away, 1), 'score', 'points'), 8);
  assert.equal(away.memory.get(own(away, 2), 'score', 'label'), '');
  away.net.leave();
  table.kill(away);
  const back = await table.open('back', { schema, blocks, database: disk, shelf: page.shelf });
  assert.equal(back.memory.get(own(back, 2), 'score', 'label'), 'secretword');
});

test('only the thing that changed is written, and room.slot brings what each slot kept', async () => {
  const table = new Table();
  const disk = database();
  const page = start(await table.open('one', { schema: schemaOf(false), blocks, database: disk }));
  await table.run(4000);
  const written = [];
  const { set } = disk.rooms;
  disk.rooms.set = (key, value) => {
    written.push(key);
    return set.call(disk.rooms, key, value);
  };
  page.memory.set(own(page, 3), 'score', 'points', 11);
  await table.run(4000);
  const things = written.filter((key) => key.startsWith('own:'));
  assert.equal(things.length, 1);
  assert.match(things[0], /slot:0:pad$/);
  page.net.room.slot = 1;
  await table.run(1000);
  assert.equal(page.memory.get(own(page, 3), 'score', 'points'), 3);
  page.memory.set(own(page, 3), 'score', 'points', 21);
  await table.run(4000);
  page.net.room.slot = 0;
  await table.run(1000);
  assert.equal(page.memory.get(own(page, 3), 'score', 'points'), 11);
});

test('a property only its player may see goes from the host to that player, and what the host writes on a player\'s thing counts', async () => {
  const table = new Table();
  const schema = [...schemaOf(true), { name: 'hand', server: true, secret: true, fields: [['word', 'text']] }];
  const dealt = blocks.map((block) => (block.key === 'you' ? { ...block, has: { ...block.has, dealt: { card: 0 }, hand: { word: '' } } } : block));
  const open = async (name, more = {}) => start(await table.open(name, { schema, blocks: dealt, ...more }));
  const host = await open('host');
  const [guest, third] = [await open('guest', { room: roomOf(host) }), await open('third', { room: roomOf(host) })];
  assert.notEqual(await table.until(() => isGuest(guest) && isGuest(third) && own(host, 1, guest) > 0, 20000), Infinity);
  await table.run(1000);
  const heard = heardWords(table, 'acesandkings');
  host.memory.set(own(host, 1, guest), 'hand', 'word', 'acesandkings');
  host.memory.set(own(host, 1, guest), 'dealt', 'card', 7);
  await table.run(6000);
  assert.equal(guest.memory.get(own(guest, 1), 'hand', 'word'), 'acesandkings');
  assert.equal(guest.memory.get(own(guest, 1), 'dealt', 'card'), 7);
  assert.equal(third.memory.get(own(third, 1, guest), 'dealt', 'card'), 7);
  assert.notEqual(third.memory.get(own(third, 1, guest), 'hand', 'word'), 'acesandkings');
  assert.ok(heard.length > 0 && heard.every(([, to]) => to !== 'third'));
});

test('the world says a line in the chat, and a thing knows who made it', async () => {
  const { table, host, guest, third } = await three(false);
  const row = guest.memory.spawn({ score: { points: 1, label: 'mine' } });
  const lines = [];
  third.net.session.events.chat = (told) => lines.push(third.net.chat.line(told));
  assert.equal(guest.net.tell('the gate is open'), null);
  await table.run(2000);
  assert.deepEqual([lines[0].by, lines[0].name, lines[0].text], [null, '', 'the gate is open']);
  const there = host.memory.having('score').find((at) => host.memory.get(at, 'score', 'label') === 'mine');
  assert.equal(host.net.makerOf(there).number, guest.net.me);
  assert.equal(guest.net.makerOf(row).number, guest.net.me);
});
