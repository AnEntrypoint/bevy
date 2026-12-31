import assert from 'node:assert/strict';
import { test } from 'node:test';
import { hasAuthority, runs, withAuthority } from '../authority.mjs';
import { offer } from '../desk.mjs';
import * as people from '../players.mjs';
import { Table, roomOf } from './table.mjs';
import { makeRoom } from '../room.mjs';

const schema = [
  { name: 'at', fields: [['at', 'position']] },
  { name: 'rotation', fields: [['value', 'vec3f']] },
  { name: 'player', fields: [['value', 'player']] },
  { name: 'score', fields: [['points', 'u32'], ['fuel', 'f32'], ['label', 'text'], ['by', 'thing'], ['bag', 'u32[]'], ['grid', 'f32[40]'], ['mine', 'u8', { local: true }]] },
  { name: 'spin', fields: [['turn', 'f32']] },
  { name: 'glow', local: true, fields: [['on', 'u8']] },
];
const blocks = [
  { key: 'board', has: { score: { points: 0, fuel: 1 } } },
  { key: 'crate', has: { at: { at: [1, 0, 0, 0] }, rotation: { value: [0, 0, 0] } } },
  { key: 'wheel', has: { spin: { turn: 0 } } },
  { key: 'you', per: true, has: { at: { at: [1, 1, 0, 1] }, rotation: { value: [0, 0, 0] }, score: { points: 0 }, player: {} } },
];
const named = (page, key) => page.memory.keys.findIndex((other, row) => other === key && page.memory.alive[row]);
const fileRow = (page, n) => page.net.replica.rowOf(0, n + 1);
const you = (page) => page.net.replica.rowOf(page.net.me, 2147483648 + 3);
const seen = (page, of) => page.net.replica.rowOf(of.net.me, 2147483648 + 3);
const same = (page, other, row) => other.net.replica.rowOf(page.net.replica.ida[row], page.net.replica.idn[row]);
const isGuest = (page) => page.net.state().role === 'guest' && page.net.session.host !== null && !page.net.waits();
const start = (page) => {
  page.memory.set(you(page), 'player', 'value', page.net.me);
  return page;
};
const slow = { delay: 300, jitter: 40, loss: 0.1, rate: 5000, meet: 2500 };

const pair = async (options = {}, more = {}) => {
  const table = new Table(options);
  const host = start(await table.open('host', { schema, blocks, ...more }));
  await table.run(500);
  const guest = start(await table.open('guest', { schema, blocks, room: roomOf(host), ...more }));
  assert.notEqual(await table.until(() => isGuest(guest) && host.net.replica.links.size === 1, 20000), Infinity);
  return { table, host, guest };
};

for (const [name, options] of [['quick', {}], ['slow', slow]]) {
  test(`${name}: a page alone plays at once and a joiner sees what was done before`, async () => {
    const table = new Table(options);
    const host = start(await table.open('host', { schema, blocks }));
    assert.equal(host.net.isHost, true);
    assert.equal(host.net.mine[named(host, 'board')], 1);
    host.memory.set(fileRow(host, 0), 'score', 'label', 'first');
    host.memory.set(fileRow(host, 0), 'score', 'bag', [3, 1, 4]);
    const grid = Array.from({ length: 40 }, (_, i) => i / 3);
    host.memory.set(fileRow(host, 0), 'score', 'grid', grid);
    const made = host.memory.spawn({ at: { at: [1, 5, 6, 7] }, score: { label: 'x'.repeat(5000) } });
    host.memory.set(fileRow(host, 0), 'score', 'by', host.memory.handleOf(made));
    host.memory.destroy(fileRow(host, 1));
    await table.run(300);
    const guest = start(await table.open('guest', { schema, blocks, room: roomOf(host) }));
    guest.memory.set(fileRow(guest, 0), 'score', 'label', 'before joining');
    const stray = guest.memory.spawn({ score: { points: 9 } });
    assert.equal(guest.net.isHost, true);
    assert.notEqual(await table.until(() => isGuest(guest) && same(host, guest, made) > 0 && guest.memory.get(same(host, guest, made), 'score', 'label').length === 5000, 30000), Infinity);
    await table.run(3000);
    const board = fileRow(guest, 0);
    assert.equal(guest.memory.get(board, 'score', 'label'), 'first');
    assert.deepEqual(guest.memory.get(board, 'score', 'bag'), [3, 1, 4]);
    assert.deepEqual(guest.memory.get(board, 'score', 'grid'), grid.map(Math.fround));
    assert.equal(guest.memory.rowOfHandle(guest.memory.get(board, 'score', 'by')), same(host, guest, made));
    assert.equal(fileRow(guest, 1), -1);
    assert.deepEqual(guest.memory.get(same(host, guest, made), 'at', 'at'), [1, 5, 6, 7]);
    assert.equal(guest.memory.having('score').length, 4);
    assert.ok(stray > 0);
    assert.ok(seen(host, guest) > 0 && seen(guest, host) > 0);
    assert.equal(host.net.mine[seen(host, guest)], 0);
    assert.equal(guest.net.mine[you(guest)], 1);
    assert.equal(guest.net.mine[board], 0);
    assert.equal(guest.net.players.at(host.net.me).here, true);
  });

  test(`${name}: += adds across players and = keeps what others added meanwhile`, async () => {
    const { table, host, guest } = await pair(options);
    const third = start(await table.open('third', { schema, blocks, room: roomOf(host) }));
    await table.until(() => isGuest(third), 20000);
    await table.run(3000);
    let added = 0;
    for (let round = 0; round < 60; round += 1) {
      for (const page of [host, guest, third]) {
        page.memory.add(fileRow(page, 0), 'score', 'points', 1);
        page.memory.add(you(host) > 0 && page !== host ? seen(page, host) : you(host), 'score', 'points', 2);
        added += 1;
      }
      await table.run(50);
    }
    await table.run(8000);
    for (const page of [host, guest, third]) {
      assert.equal(page.memory.get(fileRow(page, 0), 'score', 'points'), added);
      assert.equal(page.memory.get(page === host ? you(host) : seen(page, host), 'score', 'points'), added * 2);
    }
    for (let round = 0; round < 40; round += 1) {
      const own = you(guest);
      guest.memory.set(own, 'score', 'points', guest.memory.get(own, 'score', 'points') + 5);
      host.memory.add(seen(host, guest), 'score', 'points', 1);
      third.memory.add(seen(third, guest), 'score', 'points', 1);
      await table.run(80);
    }
    await table.run(8000);
    assert.equal(guest.memory.get(you(guest), 'score', 'points'), 40 * 7);
    assert.equal(host.memory.get(seen(host, guest), 'score', 'points'), 40 * 7);
    assert.equal(third.memory.get(seen(third, guest), 'score', 'points'), 40 * 7);
  });

  test(`${name}: a thing is its writer's until it rests, one device runs its rule, and moves glide`, async () => {
    const { table, host, guest } = await pair(options);
    await table.run(2000);
    const [at, there] = [fileRow(guest, 1), fileRow(host, 1)];
    let rules = 0;
    let steps = 0;
    let largest = 0;
    let last = null;
    guest.tick = () => {
      if (steps >= 240) return;
      steps += 1;
      guest.memory.set(at, 'at', 'at', [1, steps * 0.1, 0, 0]);
    };
    host.tick = () => {
      if (host.net.mine[there] && guest.net.mine[at]) rules += 1;
      const x = host.memory.get(there, 'at', 'at')[1];
      if (last !== null) largest = Math.max(largest, Math.abs(x - last));
      last = x;
    };
    await table.run(3000);
    assert.equal(guest.net.mine[at], 1);
    assert.equal(host.net.mine[there], 0);
    assert.ok(rules < 120, `${rules} ticks with two writers`);
    assert.ok(host.memory.get(there, 'at', 'at')[1] > 5);
    await table.run(12000);
    assert.ok(largest < 0.6, `a step of ${largest} m`);
    assert.equal(guest.net.mine[at], 0);
    assert.equal(host.net.mine[there], 1);
    assert.deepEqual(host.memory.get(there, 'at', 'at'), guest.memory.get(at, 'at', 'at'));
    assert.ok(Math.abs(guest.memory.get(at, 'at', 'at')[1] - 24) < 1e-6);
  });

  test(`${name}: another player's '=' lands on a thing its writer keeps moving`, async () => {
    const { table, host, guest } = await pair(options);
    guest.tick = () => guest.memory.set(you(guest), 'at', 'at', [1, table.time / 1000, 0, 0]);
    await table.run(3000);
    host.memory.set(seen(host, guest), 'score', 'label', 'hit');
    await table.run(3000);
    assert.equal(guest.memory.get(you(guest), 'score', 'label'), 'hit');
    assert.equal(host.memory.get(seen(host, guest), 'score', 'label'), 'hit');
    assert.equal(guest.net.mine[you(guest)], 1);
  });

  test(`${name}: the host leaves, a guest goes on with everything, and a law stays in step`, async () => {
    const { table, host, guest } = await pair(options);
    await table.run(3000);
    for (const page of [host, guest]) page.tick = () => page.memory.law(fileRow(page, 2), 'spin', 'turn', 0.01);
    const third = start(await table.open('third', { schema, blocks, room: roomOf(host), tick: (page) => page.memory.law(fileRow(page, 2), 'spin', 'turn', 0.01) }));
    await table.until(() => isGuest(third), 20000);
    host.memory.set(fileRow(host, 0), 'score', 'label', 'kept');
    guest.memory.add(fileRow(guest, 0), 'score', 'points', 7);
    await table.run(5000);
    const turns = [host, guest, third].map((page) => page.memory.get(fileRow(page, 2), 'spin', 'turn'));
    assert.ok(Math.max(...turns) - Math.min(...turns) < 0.12, turns.join(' '));
    table.kill(host);
    assert.notEqual(await table.until(() => [guest, third].filter((page) => page.net.isHost).length === 1 && [guest, third].filter(isGuest).length === 1, 40000), Infinity);
    guest.memory.add(fileRow(guest, 0), 'score', 'points', 1);
    third.memory.add(fileRow(third, 0), 'score', 'points', 1);
    await table.run(20000);
    for (const page of [guest, third]) {
      assert.equal(page.memory.get(fileRow(page, 0), 'score', 'label'), 'kept');
      assert.equal(page.memory.get(fileRow(page, 0), 'score', 'points'), 9);
      assert.equal(seen(page, host), -1);
      assert.ok(seen(guest, third) > 0 && seen(third, guest) > 0);
    }
  });
}

test('everybody who opens the plain link is in the first room, and a world kept from before gives way to the one that runs', async () => {
  const table = new Table();
  const first = start(await table.open('first', { schema, blocks }));
  await table.run(10000);
  first.memory.set(fileRow(first, 0), 'score', 'points', 5);
  await table.run(16000);
  table.kill(first);
  const host = start(await table.open('host', { schema, blocks }));
  host.memory.set(fileRow(host, 0), 'score', 'points', 7);
  await table.run(10000);
  const back = start(await table.open('back', { schema, blocks, shelf: first.shelf }));
  assert.equal(back.net.waits(), false);
  assert.notEqual(await table.until(() => isGuest(back) && host.net.replica.links.size === 1, 20000), Infinity);
  await table.run(1000);
  assert.equal(host.net.isHost, true);
  assert.equal(back.memory.get(fileRow(back, 0), 'score', 'points'), 7);
  assert.deepEqual([host.net.room.name, back.net.room.name, roomOf(host)], ['main', 'main', 'main']);
});

test('a party is asked for, joined from the menu, seen by everybody and left', async () => {
  const { table, host, guest } = await pair();
  const desks = [host, guest].map((page) => {
    const desk = { menu: new Map(), opens: new Map() };
    offer(page.net, { own: {}, heard: () => {}, menu: { add: (label, run) => desk.menu.set(label, run) }, opens: desk.opens, toast: () => {}, on: () => {} });
    return desk;
  });
  const there = (page, of) => page.net.players.at(of.net.me);
  assert.equal(there(host, guest).party, null);
  desks[0].opens.get('spawn:party')(`add/${there(host, guest).id}`);
  await table.run(1000);
  const [label, join] = [...desks[1].menu].find(([name]) => name.startsWith('Join '));
  assert.ok(label);
  join();
  await table.run(1000);
  for (const page of [host, guest]) {
    const party = there(page, host).party;
    assert.equal(party.size, 2);
    assert.equal(party.id, there(page, host).id);
    assert.equal(String(party.leader), party.id);
    assert.equal(there(page, guest).party.id, party.id);
  }
  desks[1].opens.get('spawn:party')('leave');
  await table.run(1000);
  for (const page of [host, guest]) assert.equal(there(page, host).party, null);
});

test('what a player keeps follows them through a reload and into another room', async () => {
  const { table, host, guest } = await pair();
  guest.memory.set(you(guest), 'score', 'points', 42);
  guest.memory.set(you(guest), 'score', 'label', 'mine');
  const pet = guest.memory.spawn({ player: { value: guest.net.me }, score: { points: 5 } });
  guest.memory.set(you(guest), 'score', 'by', guest.memory.handleOf(pet));
  await table.run(1000);
  assert.equal(host.memory.get(seen(host, guest), 'score', 'points'), 42);
  guest.net.room.rejoin();
  assert.equal(guest.went, 'again');
  await table.run(1000);
  assert.equal(seen(host, guest), -1);
  const back = await table.open('back', { schema, blocks, room: roomOf(host), shelf: guest.shelf });
  assert.equal(back.net.me, guest.net.me);
  assert.equal(back.memory.get(you(back), 'score', 'points'), 42);
  await table.until(() => isGuest(back), 10000);
  await table.run(1000);
  assert.equal(back.memory.get(you(back), 'score', 'label'), 'mine');
  assert.equal(host.memory.get(seen(host, back), 'score', 'points'), 42);
  const row = host.memory.rowOfHandle(host.memory.get(seen(host, back), 'score', 'by'));
  assert.equal(host.memory.get(row, 'score', 'points'), 5);
  assert.equal(host.memory.having('player').length, 3);
});

test('a host that reloads takes its seat again in the room that went on', async () => {
  const { table, host, guest } = await pair();
  host.memory.set(fileRow(host, 0), 'score', 'points', 11);
  await table.run(1000);
  host.net.room.rejoin();
  await table.run(1000);
  assert.equal(guest.net.isHost, true);
  guest.memory.add(fileRow(guest, 0), 'score', 'points', 1);
  const back = await table.open('back', { schema, blocks, shelf: host.shelf });
  await table.until(() => isGuest(back), 10000);
  await table.run(1000);
  assert.equal(back.memory.get(fileRow(back, 0), 'score', 'points'), 12);
  assert.equal(guest.net.isHost, true);
});

test('a hidden host hands the room over and nobody loses anything', async () => {
  const { table, host, guest } = await pair();
  const made = host.memory.spawn({ score: { points: 3 } });
  await table.run(1000);
  host.net.hidden(true);
  await table.until(() => guest.net.isHost && isGuest(host), 10000);
  await table.run(2000);
  assert.equal(guest.memory.get(same(host, guest, made), 'score', 'points'), 3);
  guest.memory.set(same(host, guest, made), 'score', 'points', 4);
  await table.run(1000);
  assert.equal(host.memory.get(made, 'score', 'points'), 4);
});

const ranked = async (costs, settle = () => {}) => {
  const { table, host, guest } = await pair();
  const third = start(await table.open('third', { schema, blocks, room: roomOf(host) }));
  await table.until(() => isGuest(third), 20000);
  const made = host.memory.spawn({ score: { points: 3 } });
  await table.run(1000);
  await settle(table);
  [host, guest, third].forEach((page, at) => table.costs.set(page, costs[at]));
  await table.run(20000);
  return { table, host, guest, third, made };
};

test('a new room moves to the player who reaches everyone with the least delay, once, and keeps what was made', async () => {
  const { table, host, guest, third, made } = await ranked([200, 40, 120]);
  assert.deepEqual([host, guest, third].map((page) => page.net.isHost), [false, true, false]);
  assert.equal(guest.memory.get(same(host, guest, made), 'score', 'points'), 3);
  table.costs.set(third, 1);
  await table.run(30000);
  assert.equal(guest.net.isHost, true);
});

test('two players share one link, so no difference in delay moves their room, and hiding still does', async () => {
  const { table, host, guest } = await pair();
  table.costs.set(host, 500);
  table.costs.set(guest, 1);
  await table.run(30000);
  assert.deepEqual([host.net.isHost, guest.net.isHost], [true, false]);
  host.net.hidden(true);
  await table.until(() => guest.net.isHost && isGuest(host), 10000);
});

test('a room stays where it is when nobody is clearly better, and after its first minute', async () => {
  const close = await ranked([60, 40, 50]);
  assert.equal(close.host.net.isHost, true);
  const late = await ranked([40, 40, 40], (table) => table.run(1000));
  await late.table.run(60000);
  late.table.costs.set(late.guest, 1);
  late.table.costs.set(late.host, 500);
  await late.table.run(30000);
  assert.equal(late.host.net.isHost, true);
});

test('room.reset, room.remove, a full room, shared values and chat', async () => {
  const { table, host, guest } = await pair();
  host.memory.set(fileRow(host, 0), 'score', 'points', 11);
  const made = host.memory.spawn({ score: { points: 3 } });
  guest.memory.set(you(guest), 'score', 'points', 8);
  await table.run(1000);
  assert.ok(same(host, guest, made) > 0);
  const [a, n] = [host.net.replica.ida[made], host.net.replica.idn[made]];
  guest.net.room.reset();
  await table.run(2000);
  assert.equal(isGuest(guest), true);
  assert.ok(host.memory.now() < 3);
  assert.ok(Math.abs(host.memory.now() - guest.memory.now()) < 0.1);
  for (const page of [host, guest]) {
    assert.equal(page.net.replica.rowOf(a, n), -1);
    assert.equal(page.memory.get(fileRow(page, 0), 'score', 'points'), 0);
  }
  assert.equal(guest.memory.get(you(guest), 'score', 'points'), 8);
  assert.equal(host.memory.get(seen(host, guest), 'score', 'points'), 8);
  assert.equal(await guest.net.chat.say('hello'), null);
  host.net.share('door', 5);
  await table.run(1000);
  assert.equal(guest.net.session.shared.get('door'), 5);
  host.net.room.maxPlayers = 2;
  await table.run(500);
  assert.equal(guest.net.room.maxPlayers, 2);
  const third = start(await table.open('third', { schema, blocks, room: roomOf(host) }));
  await table.run(3000);
  assert.match(third.went, /room=.*-2/);
  host.net.room.remove(guest.net.players.at(guest.net.me));
  await table.run(1000);
  assert.ok(guest.went.includes('room='));
});

test('on a slow link what is near comes first and the budget is kept', async () => {
  const crowd = Array.from({ length: 400 }, (_, i) => ({ key: `c${i}`, has: { at: { at: [1, i * 4, 0, 0] } } }));
  const all = [...blocks.slice(0, 3), blocks[3], ...crowd];
  const table = new Table(slow);
  const host = start(await table.open('host', { schema, blocks: all }));
  const guest = start(await table.open('guest', { schema, blocks: all, room: roomOf(host), viewer: () => [1, 0, 0, 0] }));
  await table.until(() => isGuest(guest), 20000);
  host.tick = () => { for (let i = 0; i < 400; i += 1) host.memory.set(fileRow(host, i + 4), 'at', 'at', [1, i * 4, table.time / 1000, 0]); };
  await table.run(15000);
  const from = table.roads.get('host>guest').bytes;
  await table.run(10000);
  const used = (table.roads.get('host>guest').bytes - from) / 10;
  assert.ok(used < 6500 && used > 2500, `${used} B/s`);
  const late = (i) => host.memory.get(fileRow(host, i + 4), 'at', 'at')[2] - guest.memory.get(fileRow(guest, i + 4), 'at', 'at')[2];
  const mean = (a, b) => Array.from({ length: b - a }, (_, i) => late(a + i)).reduce((x, y) => x + y) / (b - a);
  assert.ok(mean(0, 5) < 1.6, `near ${mean(0, 5)} s`);
  assert.ok(mean(0, 5) < mean(200, 260) / 2, `far ${mean(200, 260)} s`);
  assert.ok(host.net.state().links[0].rtt < 1800, `rtt ${host.net.state().links[0].rtt}`);
});

test('a player who plays alone from now on keeps the world as it stood', async () => {
  const { table, host, guest } = await pair();
  host.memory.set(fileRow(host, 0), 'score', 'points', 6);
  await table.run(1000);
  guest.net.room.solo = true;
  await table.run(6000);
  assert.equal(guest.net.isHost, true);
  assert.equal(guest.memory.get(fileRow(guest, 0), 'score', 'points'), 6);
  assert.equal(seen(host, guest), -1);
  assert.equal(host.net.state().players, 1);
});

test('a packet that cannot be read makes the guest join anew and stops nobody', async () => {
  const { table, host, guest } = await pair();
  const told = console.error;
  console.error = () => {};
  const { applyRecord } = guest.net.replica;
  guest.net.replica.applyRecord = () => {
    guest.net.replica.applyRecord = applyRecord;
    throw new TypeError('broken');
  };
  host.memory.set(fileRow(host, 0), 'score', 'points', 31);
  await table.run(2000);
  console.error = told;
  assert.equal(guest.memory.get(fileRow(guest, 0), 'score', 'points'), 31);
  assert.match(guest.net.state().trouble, /broken/);
});

test('one link that goes silent is let go and finds its way back', async () => {
  const { table, host, guest } = await pair();
  await table.run(1000);
  table.cut = () => true;
  await table.run(60000);
  assert.equal(host.net.isHost && guest.net.isHost, true);
  host.memory.set(fileRow(host, 0), 'score', 'points', 3);
  table.cut = () => false;
  guest.net.hidden(true);
  guest.net.hidden(false);
  host.net.hidden(true);
  host.net.hidden(false);
  await table.run(15000);
  assert.equal([host, guest].filter((page) => page.net.isHost).length, 1);
  assert.equal(guest.memory.get(fileRow(guest, 0), 'score', 'points'), host.memory.get(fileRow(host, 0), 'score', 'points'));
});

test('a player who watches is nobody to the game and is counted as a watcher', async () => {
  const { table, host, guest } = await pair();
  assert.equal(people.me.number, guest.net.me);
  guest.net.room.spectating = true;
  await table.run(2000);
  assert.equal(people.me, null);
  assert.deepEqual(host.net.room.spectators.map((player) => player.number), [guest.net.me]);
  guest.net.room.spectating = false;
  await table.run(2000);
  assert.equal(people.me.number, guest.net.me);
  assert.equal(host.net.room.spectators.length, 0);
});

test('a chat channel that is only read refuses, and rules nobody can keep are refused aloud', async () => {
  const { host } = await pair();
  host.net.chat.channels = { news: false, all: true };
  assert.match(await host.net.chat.say('hi', 'news'), /only read/);
  assert.equal(await host.net.chat.say('hi', 'all'), null);
  assert.throws(() => { host.net.chat.channels = { bad: 'yes' }; }, /bad/);
});

test('a slow channel makes its players wait, and a channel that waits gives its notes to who arrives, also after all have left', async () => {
  const table = new Table();
  const lines = { host: [], guest: [], late: [] };
  const hearing = async (name, more = {}) => {
    const page = start(await table.open(name, { schema, blocks, ...more }));
    page.net.chat.channels = { wall: { waits: true, slow: 3 }, closed: { post: false } };
    const keep = page.net.chat.keep;
    const learn = page.net.chat.learn.bind(page.net.chat);
    page.net.chat.keep = (told) => { lines[name]?.push([told.text, true]); keep(told); };
    page.net.chat.learn = (told) => { const line = learn(told); if (line) lines[name].push([line.text, line.now]); return line; };
    return page;
  };
  const host = await hearing('host');
  await table.run(500);
  const guest = await hearing('guest', { room: roomOf(host) });
  await table.until(() => isGuest(guest), 20000);
  assert.equal(await guest.net.chat.say('note one', 'wall'), null);
  assert.match(await guest.net.chat.say('note two', 'wall'), /wait 3 s/);
  assert.match(await guest.net.chat.say('x', 'closed'), /only read/);
  await table.run(1000);
  assert.deepEqual(lines.host, [['note one', true]]);
  assert.deepEqual(lines.guest, [['note one', true]]);
  const late = await hearing('late', { room: roomOf(host) });
  await table.until(() => isGuest(late), 20000);
  await table.run(1000);
  assert.deepEqual(lines.late, [['note one', false]]);
  for (const page of [host, guest, late]) table.kill(page);
  const next = await table.open('next', { schema, blocks, shelf: host.shelf });
  assert.deepEqual(next.net.chat.recall().map((line) => [line.text, line.now]), [['note one', false]]);
});

test('who runs a line: the holder of a thing, the host for none, and what a loop said itself', async () => {
  const { guest } = await pair();
  const board = { row: fileRow(guest, 0) };
  const own = { row: you(guest) };
  assert.deepEqual([runs(null), runs(board), runs(own)], [0, 0, 1]);
  assert.deepEqual([hasAuthority(null), hasAuthority(board), hasAuthority(own)], [false, false, true]);
  assert.deepEqual([runs({ a: own }), runs({ a: board })], [1, 0]);
  const told = [];
  for (const thing of withAuthority([board, own], (its) => its === board)) told.push(runs(thing));
  assert.deepEqual(told, [1, 0]);
});

test('a device that names the groups it wants to hear is told that it hears them all', async () => {
  const room = makeRoom({ session: () => null, go: {}, memory: {}, isBuild: false });
  const list = [5, 9, 12], past = await room.hear(list, [4]);
  assert.deepEqual(list.slice(0, list.length - past), [5, 9, 12]);
  await assert.rejects(room.hear('5'), /room\.hear takes the list/);
});
