import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { test } from 'node:test';
import { seat, share } from './pages.mjs';

registerHooks({
  resolve(name, context, next) {
    const found = next(name, context);
    const page = /[?&]page=(\w+)/.exec(context.parentURL ?? '')?.[1];
    return page === undefined || !found.url.startsWith('file:') || !name.startsWith('.') ? found : { ...found, url: `${found.url.split('?')[0]}?page=${page}` };
  },
});

const DELAY = 40;
let clock = 0;
const flying = [];
const rooms = new Map();

class Wire {
  constructor(room) {
    Object.assign(this, { room, ids: new Map(), others: new Map(), changes: [], inbox: [], open: true });
    const here = rooms.get(room) ?? [];
    for (const other of here) {
      this.changes.push([this.idOf(other), true]);
      other.changes.push([other.idOf(this), true]);
    }
    rooms.set(room, [...here, this]);
  }

  idOf(other) {
    if (!this.ids.has(other)) {
      this.ids.set(other, this.ids.size + 1);
      this.others.set(this.ids.size, other);
    }
    return this.ids.get(other);
  }

  sendTo(peer, bytes) {
    const to = this.others.get(peer);
    const copy = bytes.slice();
    flying.push({ at: clock + DELAY, work: () => to.inbox.push([to.idOf(this), copy]) });
    return true;
  }

  sendUnreliable(peer, bytes) { return this.sendTo(peer, bytes); }
  takeChanges() { return this.changes.splice(0); }
  drain() { return this.inbox.splice(0); }
  leave() { this.open = false; }
}

const properties = Object.fromEntries(Object.entries({
  at: 'position', rotation: 'rotation', color: 'color', player: 'player',
  spots: { all: 'position[]' }, score: { points: 'u32', fuel: 'f32', label: 'text', by: 'thing', bag: 'thing[]', grid: 'f32[4]', kind: ['a', 'b'], when: 'since29', spots: 'vec3f[]' },
}).map(([name, schema]) => [name, { path: `${name}.js`, schema }]));
properties.purse = { path: 'purse.js', schema: { gold: 'i32' }, server: true };
properties.hand = { path: 'hand.js', schema: { card: 'u8' }, server: true, local: true };
properties.vault = { path: 'vault.js', schema: { disk: 'text' } };
const blocks = [
  { file: 'a.yml', name: 'board', line: 1, props: { score: { points: 1 } } },
  { file: 'a.yml', name: 'spinner', line: 2, props: { rotation: [0, 0, 0], at: [1, 0, 0, 0] } },
  { file: 'a.yml', name: 'you', line: 3, per: 'player', props: { at: [1, 0, 1, 0], score: {}, purse: { gold: 10 }, hand: {} } },
  { file: 'a.yml', name: 'vault', line: 4, per: ['player', 'room'], private: true, props: { vault: {} } },
];

const storage = () => {
  const kept = new Map();
  return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, String(value)), removeItem: (key) => kept.delete(key) };
};

async function open(name, room, step) {
  const [start, world, memory, runs, index, players, authority] = await Promise.all(['start', 'world', 'memory', 'run', '../net/index', '../net/players', '../net/authority'].map((file) => import(`./${file}.mjs?page=${name}`)));
  const page = { ...world, start, memory, run: runs.run, site: runs.site, law: runs.law, adds: runs.adds, authority };
  const browser = { local: storage(), database: null, href: `https://game.test/${room ? `?room=${room}` : ''}`, go() {}, again() {}, clock: () => clock, claim: null, wire: async ({ room: its }) => new Wire(its) };
  const create = async (raw, more) => {
    page.net = await index.createNet(raw, { game: 'test', build: 'b', browser, viewer: () => null, emit: world.emit, ...more });
    return Object.assign(Object.create(page.net), { runs: authority.runs, self: players.me });
  };
  const load = { 'rules.js': async () => { world.module('rules.js', { step: (dt) => step(page, dt) }, {}); } };
  seat(memory);
  await start.lay({ name: 'test', tools: [{ path: 'rules.js' }], parts: {}, properties, types: {}, blocks, order: ['rules.js'], load }, { net: { create } });
  share();
  await start.fill();
  const site = runs.site('t.js', 1, 0);
  page.all = (...names) => [...world.havingAt(site, ...names)];
  page.named = (key) => page.all('at').concat(page.all('score')).find((thing) => memory.keyOf(memory.rowOf(thing)) === key);
  page.mine = () => page.all('player', 'score').find((thing) => thing.player?.number === page.net.me);
  return page;
}

async function pass(pages, ms) {
  for (const until = clock + ms; clock < until;) {
    clock += 1000 / 60;
    for (let k = 0; k < flying.length;) if (flying[k].at <= clock) flying.splice(k, 1)[0].work(); else k += 1;
    for (const page of pages) page.start.tick();
    await new Promise((resolve) => { setImmediate(resolve); });
  }
}

test('two pages hold one world', async () => {
  const lawful = (page, dt) => {
    for (const thing of page.all('rotation')) thing.rotation.y += page.law(dt);
  };
  const host = await open('host', null, lawful);
  await pass([host], 600);
  const room = new URL(host.net.invite()).searchParams.get('room');
  const guest = await open('guest', room, lawful);
  const pages = [host, guest];
  await pass(pages, 6000);
  assert.equal(guest.net.state().role, 'guest');
  assert.equal(host.all('player', 'score').length, 2);
  assert.equal(guest.all('player', 'score').length, 2);
  const s = guest.site('t.js', 2, 1);
  guest.run.rule = 2;
  const made = guest.spawnAt(s, { score: { points: 5, label: '7', by: guest.mine(), bag: [guest.mine(), guest.named('a.yml/board')], grid: [1, 2, 3, 4], kind: 'b', when: 2.5, spots: [[1, 2, 3], [4, 5, 6]] }, color: [0.5, 0.1, 200], at: [guest.mine(), 1, 2, 3] });
  await pass(pages, 1500);
  const there = host.all('score', 'color');
  assert.equal(there.length, 1);
  const { score, at, color } = there[0];
  assert.deepEqual([score.points, score.label, score.kind, score.when, [...score.grid]], [5, '7', 'b', 2.5, [1, 2, 3, 4]]);
  assert.equal(score.by.player.number, guest.net.me);
  assert.equal(score.bag[1], host.named('a.yml/board'));
  assert.deepEqual([...score.spots].map((spot) => [...spot]), [[1, 2, 3], [4, 5, 6]]);
  assert.equal(at.parent, score.by);
  assert.deepEqual([at.x, at.y, at.z], [1, 2, 3]);
  assert.ok(Math.abs(color.h - 200) < 1);
  made.score.points = 9;
  made.score.grid[2] = 8;
  made.score.bag.push(null);
  for (const page of pages) {
    page.run.rule = 2;
    const board = page.named('a.yml/board');
    board.score.points += page.adds(10);
  }
  await pass(pages, 2500);
  assert.equal(score.points, 9);
  assert.equal(score.grid[2], 8);
  assert.equal(score.bag.length, 3);
  assert.equal(host.named('a.yml/board').score.points, 21);
  assert.equal(guest.named('a.yml/board').score.points, 21);
  const [a, b] = pages.map((page) => page.named('a.yml/spinner').rotation.y);
  assert.ok(Math.abs(a - b) < 0.1, `${a} ${b}`);
  assert.ok(Math.abs(host.time.now - guest.time.now) < 0.2);
  guest.run.rule = 2;
  guest.destroy(made);
  await pass(pages, 1500);
  assert.equal(host.all('score', 'color').length, 0);
  assert.equal(score.points, 0);
});

test('what is private, what the room keeps and lists of places', async () => {
  const rules = (page) => {
    for (const thing of page.all('hand')) {
      page.run.rule = page.authority.runs(thing);
      if (thing.hand.card === 0) thing.hand.card = 1 + (thing.player.number % 200);
      if (thing.purse.gold > 5) thing.purse.gold -= page.adds(1);
    }
  };
  const host = await open('keeper', null, rules);
  await pass([host], 600);
  const room = new URL(host.net.invite()).searchParams.get('room');
  const [one, two] = [await open('one', room, rules), await open('two', room, rules)];
  const pages = [host, one, two];
  await pass(pages, 8000);
  const has = (page, name) => page.all(name).filter((thing) => thing.player !== undefined);
  assert.deepEqual(pages.map((page) => page.all('hand').length), [3, 1, 1], 'a hand is told to its player alone');
  assert.deepEqual(pages.map((page) => page.all('purse').length), [3, 3, 3]);
  one.run.rule = 2;
  one.all('vault')[0].vault.disk = 'mine alone';
  const s = one.site('t.js', 9, 1);
  one.spawnAt(s, { spots: { all: [[1, 2, 3, 4], [one.mine(), 5, 6, 7]] } });
  await pass(pages, 2500);
  assert.ok(two.all('vault').every((thing) => thing.vault.disk === ''));
  assert.equal(two.all('vault').length, 1);
  for (const page of pages) {
    assert.ok(has(page, 'purse').every((thing) => thing.purse.gold === 5), 'the host took each to five');
    const [spots] = page.all('spots');
    assert.equal(spots.spots.all.length, 2);
    assert.deepEqual([...spots.spots.all[0]], [1, 2, 3, 4]);
    assert.equal(spots.spots.all[1][0].player.number, one.net.me);
    const mine = page.all('hand').find((thing) => thing.player.number === page.net.me);
    assert.equal(mine.hand.card, 1 + (page.net.me % 200));
  }
  for (const page of pages) page.net.leave();
});
