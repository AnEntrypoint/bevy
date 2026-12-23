import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { test } from 'node:test';
import { openReal, roomOf, Table } from './table.mjs';

registerHooks({
  resolve(asked, context, next) {
    const found = next(asked, context);
    const page = /[?&]page=(\w+)/.exec(context.parentURL ?? '')?.[1];
    return page && found.url.startsWith('file:') && !found.url.includes('?') ? { ...found, url: `${found.url}?page=${page}` } : found;
  },
});

const facts = (schema) => ({ path: 'p.js', schema });
const game = {
  properties: Object.fromEntries(Object.entries({
    at: 'position', rotation: 'rotation', color: 'color', player: 'player', velocity: 'vec3f',
    score: { points: 'i32', fuel: 'f32', label: 'text', by: 'thing', friends: 'thing[]', names: 'text[]', kind: ['slow', 'fast'], ready: 'bool', when: 'time', legs: 'f32[4]', to: 'position', turn: 'quat' },
  }).map(([name, schema]) => [name, { ...facts(schema), path: `${name}.js` }])),
  blocks: [
    { file: 'world.yml', name: 'board', line: 1, props: { score: { points: 0, label: 'board' } } },
    { file: 'world.yml', name: 'crate', line: 2, props: { at: [1, 0, 0, 0] } },
    { file: 'world.yml', name: 'you', line: 3, per: 'player', props: { at: [1, 1, 0, 1], score: { points: 0 } } },
  ],
};

let names = 0;
const site = { path: 't.js', line: 1, n: 1, asked: null, others: null, listed: false };
const row = (page, n) => page.net.replica.rowOf(0, n);
const thing = (page, at) => page.memory.thingAt(at);
const twin = (from, to, its) => {
  const at = from.memory.rowOf(its);
  return thing(to, to.net.replica.rowOf(from.net.replica.ida[at], from.net.replica.idn[at]));
};
const mine = (page) => page.memory.things.find((its) => its && page.net.replica.isKept(page.memory.rowOf(its)));
const pair = async (options = {}, more = {}) => {
  names += 1;
  const table = new Table(options);
  const host = await openReal(table, `host${names}`, { game, ...more });
  await table.run(500);
  const guest = await openReal(table, `guest${names}`, { game, room: roomOf(host), ...more });
  assert.notEqual(await table.until(() => guest.net.state().role === 'guest' && guest.net.session.host !== null && !guest.net.waits(), 20000), Infinity);
  await table.run(1000);
  return { table, host, guest };
};
const calm = (...pages) => { for (const page of pages) assert.deepEqual(page.faults, []); };

for (const [name, options] of [['quick', {}], ['slow', { delay: 300, jitter: 40, loss: 0.1, rate: 5000, meet: 2500 }]]) {
  test(`${name}: every kind of field reaches the other page's memory`, async () => {
    const { table, host, guest } = await pair(options);
    const board = thing(host, row(host, 1));
    const made = host.world.spawnAt(site, { at: [2, 1, -9, 100000.25], rotation: [0, 1, 0], color: [1, 0.5, 0.25], score: { points: -7, label: 'höhe', by: board, friends: [board], names: ['a', 'b'], kind: 'fast', ready: true, legs: [1, 2, 3, 4], to: [1, 2, 3, 4] } });
    made.score.friends.push(made);
    await table.run(6000);
    const its = twin(host, guest, made);
    assert.ok(its);
    assert.deepEqual([...its.at], [2, 1, -9, 100000.25]);
    assert.ok(Math.abs(its.rotation.y - 1) < 1e-4);
    assert.deepEqual([its.score.points, its.score.label, its.score.kind, its.score.ready], [-7, 'höhe', 'fast', true]);
    assert.deepEqual([...its.score.legs], [1, 2, 3, 4]);
    assert.deepEqual([...its.score.names], ['a', 'b']);
    assert.equal(its.score.by, thing(guest, row(guest, 1)));
    assert.deepEqual([...its.score.friends], [thing(guest, row(guest, 1)), its]);
    guest.run.rule = 2;
    its.score.label = 'from the guest';
    its.score.names.push('c');
    await table.run(6000);
    assert.equal(made.score.label, 'from the guest');
    assert.deepEqual([...made.score.names], ['a', 'b', 'c']);
    host.world.destroy(made);
    await table.run(6000);
    assert.equal(guest.memory.rowOf(its), 0);
    calm(host, guest);
  });
}

test('+= from both pages adds up, and a world rule writes on one page only', async () => {
  const { table, host, guest } = await pair();
  const boards = [host, guest].map((page) => thing(page, row(page, 1)));
  for (let k = 0; k < 10; k += 1) {
    [host, guest].forEach((page, i) => {
      page.run.rule = 2;
      boards[i].score.points += page.adds(i + 1);
      page.run.add = 0;
    });
    await table.run(100);
  }
  await table.run(3000);
  assert.deepEqual(boards.map((board) => board.score.points), [30, 30]);
  assert.equal([host, guest].filter((page, i) => page.authority.runs(boards[i]) === 1).length, 1);
  [host, guest].forEach((page, i) => {
    page.run.rule = page.authority.runs(boards[i]);
    boards[i].score.fuel = i + 5;
    page.run.rule = 2;
  });
  await table.run(3000);
  assert.deepEqual(boards.map((board) => board.score.fuel), [5, 5]);
  calm(host, guest);
});

test('each player has one own thing, which names them on every page', async () => {
  const { table, host, guest } = await pair();
  await table.run(1000);
  const own = mine(guest);
  assert.equal(own.player, guest.players.me);
  const seen = twin(guest, host, own);
  assert.equal(seen.player.number, guest.net.me);
  assert.equal(host.memory.things.filter((its) => its && host.memory.rowOf(its) && its.player).length, 2);
  guest.net.leave();
  table.kill(guest);
  table.leave(guest.wire, 0);
  await table.run(8000);
  assert.equal(host.memory.rowOf(seen), 0);
  calm(host, guest);
});

test('a page that comes by a link takes its first step with the room before it, and is seen first where that step put it', async () => {
  names += 1;
  const table = new Table({ delay: 80, jitter: 20, loss: 0.05, meet: 1500 });
  const first = (page) => {
    if (page.stepped) return;
    page.stepped = true;
    page.saw = [...page.world.having('player')].length;
    const own = mine(page);
    page.run.rule = 2;
    own.at.x = 10 * page.saw;
  };
  const host = await openReal(table, `host${names}`, { game, tick: first });
  for (let k = 0; k < 300; k += 1) host.world.spawnAt(site, { at: [1, k, 0, 0], score: { points: k } });
  await table.run(500);
  const places = new Set();
  const guest = await openReal(table, `guest${names}`, { game, tick: first, room: roomOf(host) });
  assert.equal(guest.net.waits(), true);
  const { step } = host;
  host.step = () => {
    step();
    for (const its of host.world.having('player')) if (its.player.number === guest.net.me) places.add(Math.round(its.at.x));
  };
  await table.run(9000);
  assert.equal(guest.net.waits(), false);
  assert.deepEqual([host.saw, guest.saw], [1, 2]);
  assert.deepEqual([...places], [20]);
  assert.equal(guest.memory.things.filter((its) => its && guest.memory.rowOf(its) && its.score && its.at).length, 303 - 1);
  calm(host, guest);
});

test('a page whose link leads to an empty room begins alone', async () => {
  names += 1;
  const table = new Table({});
  const guest = await openReal(table, `guest${names}`, { game, room: 'nobody' });
  assert.ok(await table.until(() => !guest.net.waits(), 20000) < 12000);
  assert.equal(guest.net.state().role, 'host');
  calm(guest);
});

test('a reset lays the file things again on both pages, and what a player keeps returns after a reload', async () => {
  const { table, host, guest } = await pair();
  const [board, other] = [host, guest].map((page) => thing(page, row(page, 1)));
  board.score.points = 40;
  host.world.destroy(thing(host, row(host, 2)));
  const extra = host.world.spawnAt(site, { score: { points: 1 } });
  mine(host).score.points = 12;
  await table.run(2000);
  assert.equal(other.score.points, 40);
  host.net.room.reset();
  await table.run(4000);
  assert.equal(host.memory.rowOf(extra), 0);
  for (const page of [host, guest]) {
    assert.equal(thing(page, row(page, 1)).score.points, 0);
    assert.deepEqual([...thing(page, row(page, 2)).at], [1, 0, 0, 0]);
  }
  await table.run(4000);
  host.net.leave();
  table.kill(host);
  names += 1;
  const back = await openReal(table, `back${names}`, { game, shelf: host.shelf });
  await table.run(1000);
  assert.equal(mine(back).score.points, 12);
  calm(host, guest, back);
});

test('a loop that says itself who runs it does so for things that are numbers, and only while it walks', async () => {
  const { host, guest } = await pair();
  const { runs, withAuthority } = guest.authority;
  const board = thing(guest, row(guest, 1));
  const own = mine(guest);
  assert.equal(typeof board, 'number');
  assert.deepEqual([runs(board), runs(own), runs({ a: own, b: board }), runs({ a: board }), runs(null)], [0, 1, 1, 0, 0]);
  const list = [board, own];
  for (let turn = 0; turn < 20000; turn += 1) withAuthority(list, () => false);
  const told = [];
  for (const its of withAuthority(list, (one) => one === board)) {
    for (const inner of withAuthority([board, own], () => false)) assert.equal(runs(inner), 0);
    told.push(runs(its));
  }
  for (const its of withAuthority(list, (one) => one === board)) if (its === board) break;
  assert.deepEqual(told, [1, 0]);
  assert.deepEqual([runs(board), runs(own)], [0, 1]);
  calm(host, guest);
});
