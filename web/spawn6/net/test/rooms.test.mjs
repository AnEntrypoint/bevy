import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import { database, lookOf, open, roomNamed, Table } from './table.mjs';

const NETS = { quick: { delay: 20 }, slow: { delay: 120, jitter: 40, loss: 0.05, seed: 11 } };

const together = async (net, count = 3, more = {}) => {
  const table = new Table(net);
  const host = await open(table, 'host', more);
  const pages = [host];
  for (let i = 1; i < count; i += 1) pages.push(await open(table, `guest${i}`, { room: roomNamed(host), ...more }));
  await table.run(2000);
  return { table, host, pages, guests: pages.slice(1) };
};
const agree = (pages) => {
  for (const page of pages.slice(1)) assert.equal(lookOf(page), lookOf(pages[0]), page.name);
};

for (const [name, net] of Object.entries(NETS)) {
  test(`${name}: who comes late sees what was done, and everybody sees everybody`, async () => {
    const table = new Table(net);
    const host = await open(table, 'host');
    host.world.write('crate', 'state.hp', 40);
    host.world.write('@world', 'state.round', 3);
    host.world.write('@place/main', 'state.open', true);
    host.world.destroy('lamp');
    const made = host.world.spawn({ feetPosition: [1, 2, 3], state: { owner: 'x' } });
    host.world.spawn({ feetPosition: [1, 2, 3], audience: 'local', state: {} });
    await table.run(500);
    const guest = await open(table, 'guest', { room: roomNamed(host) });
    await table.run(1500);
    assert.equal(guest.rooms.isHost, false);
    assert.equal(guest.world.get('crate', 'state.hp'), 40);
    assert.equal(guest.world.get('@world', 'state.round'), 3);
    assert.equal(guest.world.get('@place/main', 'state.open'), true);
    assert.equal(guest.world.row('lamp'), null);
    assert.deepEqual(guest.world.feetOf(made), [1, 2, 3]);
    assert.deepEqual(guest.world.players(), [host.id(), guest.id()].sort());
    assert.equal(guest.world.row(host.id()).account.displayName, 'host');
    assert.equal(guest.world.row(guest.id()).account.arrival.kind, 'join');
    agree([host, guest]);
  });

  test(`${name}: two hits at once both land, the last other write stands, and a write keeps its order`, async () => {
    const { table, host, pages, guests: [one, two] } = await together(net);
    one.world.write('crate', 'state.hp', 90);
    two.world.write('crate', 'state.hp', 75);
    host.world.write('crate', 'state.hp', 95);
    one.world.write('crate', 'state.by', 'one');
    two.world.write('crate', 'state.by', 'two');
    one.world.write(one.id(), 'state.score', 10);
    await table.run(100);
    one.world.write(one.id(), 'state.score', 11);
    two.world.write('crate', 'state.bag', { a: 1, b: { c: 2 } });
    two.world.write('crate', 'state.bag.b.c', 3);
    await table.run(3000);
    for (const page of pages) {
      assert.equal(page.world.get('crate', 'state.hp'), 60, page.name);
      assert.equal(page.world.get(one.id(), 'state.score'), 11, page.name);
      assert.deepEqual(page.world.get('crate', 'state.bag'), { a: 1, b: { c: 3 } });
    }
    agree(pages);
    host.world.write(one.id(), 'state.score', 21);
    one.world.write(one.id(), 'state.score', 12);
    await table.run(3000);
    for (const page of pages) assert.equal(page.world.get(one.id(), 'state.score'), 22, page.name);
  });

  test(`${name}: many writes from every page end alike everywhere`, async () => {
    const { table, pages } = await together(net);
    let turn = 0;
    const sums = { crate: 100, ball: 0 };
    for (const page of pages) page.world.write('ball', 'state.n', 0);
    await table.run(2000);
    for (const page of pages) page.tick = ({ world }) => {
      turn += 1;
      if (turn % 7 === 0) {
        world.write('crate', 'state.hp', world.get('crate', 'state.hp') + 1);
        sums.crate += 1;
      }
      if (turn % 11 === 0) world.write('ball', `state.k${turn % 3}`, turn);
      if (turn % 31 === 0) world.spawn({ feetPosition: [turn % 50, 0, 0], state: { turn } });
      if (turn % 97 === 0) world.destroy([...world.byId.values()].filter((row) => row.kind === 'object' && row.id.includes('-')).at(0)?.id);
    };
    await table.run(6000);
    for (const page of pages) page.tick = () => {};
    await table.run(4000);
    for (const page of pages) assert.equal(page.world.get('crate', 'state.hp'), sums.crate, page.name);
    agree(pages);
  });

  test(`${name}: a body moves smoothly on the other pages and stands where it stopped`, async () => {
    const { table, host, guests: [one, two] } = await together(net);
    let x = 0;
    one.tick = ({ world }) => {
      x += 0.06;
      world.move(one.id(), [x, 0, 0], [3.6, 0, 0]);
    };
    await table.run(1500);
    const steps = [];
    let last = two.world.feetOf(one.id())[0];
    two.tick = ({ world }) => {
      const [now] = world.feetOf(one.id());
      steps.push(now - last);
      last = now;
    };
    await table.run(3000);
    assert.ok(Math.max(...steps) < 0.5, `a step of ${Math.max(...steps)}`);
    assert.ok(x - last < 3.6, `${x - last} m behind`);
    assert.ok(last > 5);
    one.tick = () => {};
    await table.run(2500);
    for (const page of [host, two]) assert.ok(Math.abs(page.world.feetOf(one.id())[0] - x) < 1e-6, page.name);
    assert.equal(host.rooms.state().moving, 0);
    assert.equal(host.rooms.state().gliding, 0);
  });

  test(`${name}: the host leaves and the room goes on with everything`, async () => {
    const { table, host, guests } = await together(net);
    const made = guests[0].world.spawn({ feetPosition: [4, 4, 4], state: { mine: true } });
    guests[1].world.write('crate', 'state.hp', 70);
    host.world.write('@world', 'state.round', 9);
    await table.run(1500);
    table.kill(host);
    guests[0].world.write('crate', 'state.hp', guests[0].world.get('crate', 'state.hp') - 5);
    assert.notEqual(await table.until(() => guests.filter((page) => page.rooms.isHost).length === 1 && guests.some((page) => page.rooms.state().role === 'guest'), 40000), Infinity);
    await table.run(20000);
    for (const page of guests) {
      assert.equal(page.world.get('crate', 'state.hp'), 65, page.name);
      assert.equal(page.world.get('@world', 'state.round'), 9);
      assert.deepEqual(page.world.feetOf(made), [4, 4, 4]);
      assert.deepEqual(page.world.players(), guests.map((other) => other.id()).sort());
      assert.ok(page.world.reassigns > 0);
    }
    agree(guests);
    assert.equal(guests.filter((page) => page.rooms.runsProgram('main')).length, 1);
  });
}

test('one page runs each thing: its player, the holder of a claim until it rests, else the host', async () => {
  const { table, host, pages, guests: [one, two] } = await together(NETS.quick);
  const runs = (id) => pages.filter((page) => page.rooms.runs(page.world.row(id))).map((page) => page.name);
  assert.deepEqual(runs('ball'), ['host']);
  assert.deepEqual(runs(one.id()), ['guest1']);
  one.world.write('crate', 'controller', one.id());
  await table.run(500);
  assert.deepEqual(runs('crate'), ['guest1']);
  assert.equal(two.rooms.simulatedBy(two.world.row('crate')), one.rooms.clientId);
  const cart = one.world.spawn({ parent: one.id(), feetPosition: [0, 1, 0], state: {} });
  await table.run(500);
  assert.deepEqual(runs(cart), ['guest1']);
  two.rooms.claim(two.world.row('ball'));
  let x = 10;
  two.tick = ({ world }) => {
    x += 0.05;
    world.move('ball', [x, 0, 0], [3, 0, 0]);
  };
  await table.run(2000);
  assert.deepEqual(runs('ball'), ['guest2']);
  assert.ok(host.world.feetOf('ball')[0] > 14);
  two.tick = () => {};
  await table.run(3000);
  assert.deepEqual(runs('ball'), ['host']);
  assert.ok(pages.every((page) => Math.abs(page.world.feetOf('ball')[0] - x) < 1e-6));
  one.rooms.claim(one.world.row('ball'));
  two.rooms.claim(two.world.row('ball'));
  await table.run(300);
  assert.equal(runs('ball').length, 1);
  assert.equal(two.rooms.simulatedBy(two.world.row('ball')), host.rooms.simulatedBy(host.world.row('ball')));
});

test('an event goes to the page it is for, or to all but the one that sent it', async () => {
  const { table, host, pages, guests: [one, two] } = await together(NETS.quick);
  const names = (page) => page.world.heard.map((event) => event.name);
  one.rooms.event({ id: '1', name: 'hit', to: 'crate' });
  one.rooms.event({ id: '2', name: 'gift', to: two.id() });
  two.rooms.event({ id: '3', name: 'boom', audience: { kind: 'nearby', radius: 9 } });
  host.rooms.event({ id: '4', name: 'told', audience: { kind: 'player', id: one.id() } });
  two.rooms.event({ id: '5', name: 'psst', audience: { kind: 'player', id: one.id() } });
  await table.run(1000);
  assert.deepEqual(names(host).sort(), ['boom', 'hit']);
  assert.deepEqual(names(one).sort(), ['boom', 'psst', 'told']);
  assert.deepEqual(names(two), ['gift']);
  const ids = pages.flatMap((page) => [page.rooms.newId(), page.rooms.newId()]);
  assert.equal(new Set(ids).size, ids.length);
});

test('one clock, and the same player at the same spot after a reload', async () => {
  const { table, host, guests: [one, two] } = await together(NETS.slow);
  await table.run(6000);
  assert.ok(Math.abs(one.rooms.now() - host.rooms.now()) < 60 && Math.abs(two.rooms.now() - host.rooms.now()) < 60);
  one.world.move(one.id(), [7, 0, 2]);
  await table.run(1000);
  const id = one.id();
  one.rooms.leave();
  table.kill(one);
  await table.run(1500);
  assert.equal(host.world.row(id), null);
  const again = await open(table, 'again', { room: roomNamed(host), shelf: one.shelf, state: { coins: 5 } });
  await table.run(1500);
  assert.equal(again.id(), id);
  assert.equal(again.world.row(id).account.arrival.kind, 'rejoin');
  assert.deepEqual(again.world.feetOf(id), [7, 0, 2]);
  for (const page of [host, two]) {
    assert.deepEqual(page.world.feetOf(id), [7, 0, 2]);
    assert.equal(page.world.get(id, 'state.coins'), 5);
  }
});

test('a room alone is there again after the browser was closed; another build begins anew', async () => {
  const table = new Table();
  const disk = database();
  const page = await open(table, 'one', { disk });
  page.world.write('crate', 'state.hp', 12);
  page.world.write('@world', 'state.round', 4);
  await table.run(500);
  page.rooms.leave();
  table.kill(page);
  await table.run(500);
  const back = await open(table, 'back', { disk, shelf: page.shelf });
  assert.equal(back.world.get('crate', 'state.hp'), 12);
  assert.equal(back.world.get('@world', 'state.round'), 4);
  back.rooms.leave();
  table.kill(back);
  const newer = await open(table, 'newer', { disk, shelf: page.shelf, build: 'b2' });
  assert.equal(newer.world.get('crate', 'state.hp'), 100);
});

test('a hidden host hands the room over and a game for one player opens no wire', async () => {
  const { table, host, guests } = await together(NETS.quick);
  host.rooms.hidden(true);
  assert.notEqual(await table.until(() => !host.rooms.isHost && guests.some((page) => page.rooms.isHost), 20000), Infinity);
  await table.run(2000);
  agree([host, ...guests]);
  const single = await open(new Table(), 'single', { config: { engine: { networking: { mode: 'singleplayer' } } } });
  assert.equal(single.wire, null);
  assert.equal(single.rooms.invite(), null);
  assert.equal(single.rooms.isHost, true);
});

test('an invited page finds nobody and begins alone', async () => {
  const table = new Table();
  const page = await open(table, 'alone', { room: 'empty' });
  assert.ok(page.ready && page.rooms.isHost);
  assert.ok(table.time < 10000);
  assert.deepEqual(page.world.players(), [page.id()]);
});

test('on a slow link 200 moving things leave room for what must arrive', async () => {
  const files = Object.fromEntries(Array.from({ length: 200 }, (_, i) => [`thing${i}`, { feetPosition: [i, 0, 0], state: { hp: 9 } }]));
  const { table, host, guests: [guest] } = await together({ delay: 40, rate: 25000 }, 2, { files });
  let turn = 0;
  host.tick = ({ world }) => {
    turn += 1;
    for (let i = 0; i < 200; i += 1) world.move(`thing${i}`, [i, Math.sin(turn / 20 + i), 0], [0, 1, 0]);
  };
  await table.run(6000);
  const slow = [];
  for (let i = 0; i < 5; i += 1) {
    host.world.write('thing3', 'state.hp', i);
    slow.push(await table.until(() => guest.world.get('thing3', 'state.hp') === i, 5000));
    await table.run(400);
  }
  assert.ok(Math.max(...slow) < 900, slow.join());
  host.tick = () => {};
  await table.run(5000);
  agree([host, guest]);
});

test('a big world reaches a joiner while the game goes on, and costs little a frame', async () => {
  const files = Object.fromEntries(Array.from({ length: 2000 }, (_, i) => [`thing${i}`, { feetPosition: [i % 100, 0, i / 100], state: { hp: i, text: 'x'.repeat(100) } }]));
  const { table, host, guests: [guest] } = await together({ delay: 40, rate: 200000 }, 2, { files });
  let turn = 0;
  let spent = 0;
  host.tick = ({ world }) => {
    turn += 1;
    for (let i = 0; i < 300; i += 1) world.move(`thing${i}`, [i % 100, turn / 100, 0], [0, 0.6, 0]);
  };
  const { step } = host;
  host.step = () => {
    const began = process.cpuUsage();
    step();
    const { user, system } = process.cpuUsage(began);
    spent += (user + system) / 1000;
  };
  await table.run(5000);
  console.log(`300 movers: ${(spent / turn).toFixed(2)} ms a frame, ${Math.round(host.rooms.state().links[0].bytes / (table.time / 1000))} bytes a second`);
  host.tick = () => {};
  await table.run(4000);
  agree([host, guest]);
});

test('a page that prepares its picture for half a minute keeps its place in the room', async () => {
  const { table, host, guests: [guest, other] } = await together(NETS.quick);
  const { step } = guest;
  guest.step = () => {};
  host.world.write('crate', 'state.hp', 55);
  await table.run(30000);
  assert.ok(host.rooms.people().includes(guest.rooms.clientId));
  assert.ok(other.world.row(guest.id()));
  guest.step = step;
  await table.run(1000);
  assert.equal(guest.rooms.isHost, false);
  agree([host, guest, other]);
});

const HAND = { player: { state: { score: 0 }, children: [{ id: 'hand', feetPosition: [0, 1, 0], state: { held: true } }] } };

test('what a player holds stays with the player for who comes late, comes back, or takes the room over', async () => {
  const { table, host, guests: [one, two] } = await together(NETS.quick, 3, { config: HAND });
  one.world.write('lamp', 'parent', one.world.row(one.id()));
  one.world.move('lamp', [0, 2, 0]);
  await table.run(1000);
  const late = await open(table, 'late', { room: roomNamed(host), config: HAND });
  await table.run(1500);
  const all = [host, one, two, late];
  for (const page of all) {
    assert.equal(page.world.row('lamp').parent?.id, one.id(), page.name);
    assert.deepEqual(page.world.feetOf('lamp'), [0, 2, 0], page.name);
    for (const other of all) assert.equal(page.world.row(`${other.id()}/hand`)?.parent?.id, other.id(), `${other.name} on ${page.name}`);
    assert.deepEqual(page.world.faults, [], page.name);
  }
  agree(all);
  table.kill(host);
  assert.notEqual(await table.until(() => [one, two, late].filter((page) => page.rooms.isHost).length === 1, 40000), Infinity);
  await table.run(20000);
  for (const page of [one, two, late]) {
    assert.equal(page.world.row('lamp').parent?.id, one.id(), page.name);
    assert.ok(page.world.row(`${two.id()}/hand`), page.name);
    assert.equal(page.world.row(`${host.id()}/hand`), null, page.name);
  }
  agree([one, two, late]);
});

test('a pose written by a page that does not run the thing holds, also when another guest runs it', async () => {
  const { table, host, pages, guests: [one, two] } = await together(NETS.quick);
  one.world.move('ball', [3, 4, 5]);
  await table.run(1500);
  for (const page of pages) assert.deepEqual(page.world.feetOf('ball'), [3, 4, 5], page.name);
  two.world.move(one.id(), [8, 0, 8]);
  await table.run(1500);
  for (const page of pages) assert.deepEqual(page.world.feetOf(one.id()), [8, 0, 8], page.name);
  assert.equal(host.rooms.state().moving, 0);
});

const CLOCKWORK = {
  onSpawn(ctx) { ctx.state.born = (ctx.state.born ?? 0) + 1; ctx.after(4, 'ring', { by: 2 }); },
  ring(ctx, { by }) { ctx.state.rang = (ctx.state.rang ?? 0) + by; },
  update(ctx, dt) { ctx.state.runs = (ctx.state.runs ?? 0) + 1; ctx.feetPosition.x += dt; },
  ears: { hit(ctx, { hard }) { ctx.state.hp -= hard; } },
};
const REFEREE = { cadence: '500ms', tick(ctx) { ctx.world.state.beats = (ctx.world.state.beats ?? 0) + 1; } };

test('scripts run on one page, are heard by all, and a timer set by the first host rings at the next', async () => {
  const more = { files: { robot: { feetPosition: [0, 0, 0], behavior: 'robot.js', state: { hp: 9 } } }, scripts: { 'robot.js': CLOCKWORK, 'sim.js': REFEREE }, sims: { world: 'sim.js' } };
  const { table, host, pages, guests } = await together(NETS.quick, 3, more);
  guests[0].world.world.life.emit(guests[0].world.world.pageContext(guests[0].world.row(guests[0].id())), 'hit', { hard: 4 });
  await table.run(600);
  for (const page of pages) {
    assert.equal(page.world.get('robot', 'state.hp'), 5, page.name);
    assert.equal(page.world.get('robot', 'state.born'), 1, page.name);
    assert.ok(Math.abs(page.world.get('@world', 'state.beats') - table.time / 500) < 3, page.name);
    assert.deepEqual(page.world.faults, [], page.name);
  }
  assert.ok(Math.abs(guests[1].world.feetOf('robot')[0] - host.world.feetOf('robot')[0]) < 0.5);
  host.world.write('robot', '~timers.late', { script: 'robot.js', hook: 'ring', at: host.world.world.timeOf('main') + 30, payload: { by: 10 } });
  await table.run(3000);
  assert.equal(guests[0].world.get('robot', 'state.rang'), 2);
  table.kill(host);
  await table.run(40000);
  const heir = guests.find((page) => page.rooms.isHost);
  assert.equal(heir.world.get('robot', 'state.rang'), 12);
  for (const page of guests) assert.equal(page.world.get('robot', 'state.hp'), 5, page.name);
});

test('a place that runs slower, or a page that stood still, keeps one time for all', async () => {
  const { table, host, guests: [one, two] } = await together(NETS.quick);
  host.world.write('@place/main', 'timeScale', 0.5);
  await table.run(6000);
  const { step } = two;
  two.step = () => {};
  await table.run(5000);
  two.step = step;
  await table.run(3000);
  const late = await open(table, 'late', { room: roomNamed(host) });
  await table.run(2500);
  for (const page of [one, two, late]) assert.ok(Math.abs(page.world.world.timeOf('main') - host.world.world.timeOf('main')) < 0.3, `${page.name} ${page.world.world.timeOf('main') - host.world.world.timeOf('main')}`);
});

test('an event from another page says who sent it, whatever the sender wrote', async () => {
  const { table, host, guests: [one, two] } = await together(NETS.quick);
  const send = (event) => one.rooms.event({ name: 'told', payload: {}, sourceId: two.id(), from: two.id(), place: 'main', ...event });
  send({ id: 'e1', to: '@world' });
  send({ id: 'e2', to: two.id() });
  await table.run(500);
  const heardBy = (page, id) => page.world.heard.filter((event) => event.id === id).map((event) => event.from);
  assert.deepEqual([heardBy(host, 'e1'), heardBy(two, 'e2'), heardBy(host, 'e2')], [[one.id()], [one.id()], []]);
  await table.run(2000);
  for (const page of [host, one, two]) for (const [name, value] of Object.entries(page.rooms.stats())) assert.ok(value > 0, `${page.name} ${name}`);
  one.world.write(one.id(), 'party', { id: 'p', leader: one.id(), size: 2 });
  await table.run(500);
  for (const page of [host, two]) assert.equal(page.world.get(one.id(), 'party.size'), 2);
});

test('the same id in two places is two things on every page', async () => {
  const cave = { config: { state: {}, worldBounds: { bottom: false } }, rows: [{ id: 'crate', feetPosition: [1, 0, 1], state: { hp: 7 } }, { id: 'seat', feetPosition: [2, 0, 2], state: {} }] };
  const { table, host, pages, guests: [one] } = await together(NETS.quick, 3, { places: { cave } });
  one.world.world.transfer(one.world.row(one.id()), 'cave', null);
  await table.run(1000);
  const [key, first] = ['cave', 'main'].map((place) => one.world.world.named('crate', place).id);
  assert.notEqual(key, first);
  one.world.write(key, 'state.hp', 5);
  host.world.write(first, 'state.hp', 60);
  one.world.move(key, [3, 0, 3]);
  await table.run(1500);
  const late = await open(table, 'late', { room: roomNamed(host), places: { cave } });
  await table.run(1500);
  for (const page of [...pages, late]) {
    assert.equal(page.world.get(key, 'state.hp'), 5, page.name);
    assert.equal(page.world.get(first, 'state.hp'), 60, page.name);
    assert.deepEqual(page.world.feetOf(key), [3, 0, 3], page.name);
  }
  agree([...pages, late]);
});

const tablesOf = async (held) => {
  Object.assign(globalThis, { require: createRequire(import.meta.url), __dirname: import.meta.dirname });
  const sqlite = await import('../../../vendor/sqlite/sql.mjs');
  const wasmBinary = readFileSync(new URL('../../../vendor/sqlite/sql.wasm', import.meta.url));
  return { pageKit: () => sqlite.default({ wasmBinary }), pageShelf: (id) => ({ read: async () => held.get(id) ?? null, write: async (bytes) => { held.set(id, bytes); } }) };
};

test('a guest writes into the tables of the host, and the next host has them', async () => {
  const table = new Table(NETS.quick);
  const said = 'ctx.sql`CREATE TABLE IF NOT EXISTS best (id TEXT, n INTEGER)` ctx.sql`INSERT INTO best VALUES (@caller, ${n})` ctx.sql`SELECT id, n FROM best ORDER BY n`';
  const pages = [];
  for (const name of ['host', 'one', 'two']) {
    const page = await open(table, name, { room: pages.length > 0 ? roomNamed(pages[0]) : null, scripts: { 'best.js': {} } });
    page.world.ports.tables = await tablesOf(new Map());
    page.world.world.site.source = async () => said;
    pages.push(page);
  }
  await table.run(2000);
  const { world: { world } } = pages[1];
  const answered = async (promise) => {
    let answer = null;
    promise.then((value) => { answer = { value }; }, (error) => { answer = { error }; });
    for (let tries = 0; tries < 400 && answer === null; tries += 1) {
      await table.run(50);
      await new Promise((done) => { setTimeout(done, 2); });
    }
    if (answer?.error) throw answer.error;
    return answer.value;
  };
  const ctxOf = (page) => page.world.world.pageContext(page.world.row(page.id()));
  const ctx = ctxOf(pages[1]), n = 7;
  await answered(ctx.sql`CREATE TABLE IF NOT EXISTS best (id TEXT, n INTEGER)`);
  await answered(ctx.sql`INSERT INTO best VALUES (@caller, ${n})`);
  for (let turn = 0; turn < 40; turn += 1) {
    await table.run(500);
    await new Promise((done) => { setTimeout(done, 5); });
  }
  table.kill(pages[0]);
  await table.run(30000);
  const heir = pages.slice(1).find((page) => page.rooms.isHost);
  const other = pages.slice(1).find((page) => page !== heir);
  assert.ok(heir);
  const { rows } = await answered(ctxOf(other).sql`SELECT id, n FROM best ORDER BY n`);
  assert.deepEqual(rows, [{ id: world.localPlayer().account.userId, n: 7 }]);
});
