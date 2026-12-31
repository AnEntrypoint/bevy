import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import { marks } from './jobs.mjs';
import { rowOf, state } from './memory.mjs';
import { run, site } from './run.mjs';
import { statementsOf, Tables } from './sql.mjs';
import { lay, fill, tick } from './start.mjs';
import { module, spawnAt, destroy } from './world.mjs';

Object.assign(globalThis, { require: createRequire(import.meta.url), __dirname: import.meta.dirname });
const kit = async () => (await import('../../vendor/sqlite/sql.mjs')).default({ wasmBinary: await readFile(new URL('../../vendor/sqlite/sql.wasm', import.meta.url)) });
const shelfOf = (bytes = null) => ({ bytes, read: async () => shelfOf.last ?? bytes, async write(next) { this.bytes = next; } });
const storeOf = () => {
  const kept = new Map();
  return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value) };
};
const SIGNED = { self: 'ab', isHost: true, runs: () => 1, grow() {}, made() {}, busy() {}, claim() {} };
const DONE = { done: 'bool', error: 'text' };
const streamsShelf = () => {
  const kept = new Map();
  return { kept, read: async (key) => kept.get(key) ?? null, write: async (key, value) => { kept.set(key, structuredClone(value)); } };
};

async function begin(jobs, more = {}) {
  const properties = Object.fromEntries(Object.entries(jobs).map(([name, [schema]]) => [name, { path: `${name}.js`, schema: { ...schema, ...DONE } }]));
  const load = Object.fromEntries(Object.entries(jobs).map(([name, [, job]]) => [`${name}.js`, async () => module(`${name}.js`, { job }, { game: true })]));
  const faults = [];
  await lay({ name: 'test', tools: [], parts: {}, properties, types: {}, blocks: [], order: Object.keys(load), load, database: more.database ?? null, config: more.config ?? {} }, {
    net: { runs: () => 1, before() {}, after() {} }, device: { fault: (error) => faults.push(error.message), beat() {}, still() {}, settle() {} },
    jobs: { id: 'test', shelf: shelfOf(), kit, store: storeOf(), ...more.jobs },
  });
  await fill();
  run.rule = 2;
  return faults;
}

const s = site('t.js', 1, 0);
async function until(check) {
  for (let k = 0; k < 400; k += 1) {
    tick();
    run.rule = 2;
    if (check()) return;
    await new Promise((done) => { setTimeout(done, 5); });
  }
  assert.fail('it never came');
}

test('statements end at a semicolon outside words, notes and triggers', () => {
  assert.deepEqual(statementsOf("create table a (x text default ';'); -- one; two\ninsert into a values ('it''s;');/* ; */\ncreate trigger t after insert on a begin delete from a; end; select 1"), [
    "create table a (x text default ';')", "-- one; two\ninsert into a values ('it''s;')", '/* ; */\ncreate trigger t after insert on a begin delete from a; end', 'select 1',
  ]);
});

test('sql: one transaction, bound fields, a check refuses all of it, the tables stay', async () => {
  const database = 'create table purse (who text primary key, gold integer not null check (gold >= 0));';
  const shelf = shelfOf();
  const faults = await begin({
    trade: [{ from: 'text', to: 'text', gold: 'i32', rows: 'text', changes: 'u32' }, { sql: ['update purse set gold = gold + {gold} where who = {to}', 'update purse set gold = gold - {gold} where who = {from}'] }],
    open: [{ who: 'text', gold: 'i32', changes: 'u32' }, { sql: 'insert into purse values ({who}, {gold})' }],
    look: [{ who: 'text', gold: 'i32', rows: 'text' }, { sql: 'select gold from purse where who = {who}' }],
  }, { database, jobs: { shelf } });
  const odd = "o'neil; drop table purse";
  const a = spawnAt(s, { open: { who: 'a', gold: 10 } });
  const b = spawnAt(s, { open: { who: odd, gold: 0 } });
  await until(() => a.open.done && b.open.done);
  assert.deepEqual([a.open.error, a.open.changes, b.open.error], ['', 1, '']);
  const good = spawnAt(s, { trade: { from: 'a', to: odd, gold: 7 } });
  await until(() => good.trade.done);
  assert.equal(good.trade.changes, 2);
  const bad = spawnAt(s, { trade: { from: 'a', to: odd, gold: 7 } });
  await until(() => bad.trade.done);
  assert.equal(bad.trade.error, 'refused');
  const seen = spawnAt(s, { look: { who: odd } });
  await until(() => seen.look.done);
  assert.deepEqual([seen.look.gold, seen.look.rows], [7, '[{"gold":7}]']);
  assert.deepEqual(faults, []);
  await new Promise((done) => { setTimeout(done, 1100); });
  const again = new Tables({ text: `${database} insert into purse values ('late', 1)`, shelf: { read: async () => shelf.bytes, write: async () => {} }, kit });
  assert.deepEqual((await again.run([{ text: 'select who, gold from purse order by gold', values: [] }])).rows, [{ who: 'late', gold: 1 }, { who: 'a', gold: 3 }, { who: odd, gold: 7 }]);
  await assert.rejects(new Tables({ text: 'create nonsense', shelf: { read: async () => null, write: async () => {} }, kit }).open(), /database.sql: statement 1/);
});

test('request: fields filled in, json keys into fields, no answer is said', async () => {
  const server = createServer((asked, answer) => {
    let body = '';
    asked.on('data', (part) => { body += part; });
    asked.on('end', () => {
      answer.writeHead(asked.url === '/none' ? 404 : 200, { 'content-type': 'application/json' });
      answer.end(JSON.stringify({ level: 3, name: 'theirs', got: `${asked.method} ${asked.url} ${body} ${asked.headers['x-of'] ?? ''}` }));
    });
  });
  await new Promise((done) => { server.listen(0, '127.0.0.1', done); });
  const base = `http://127.0.0.1:${server.address().port}`;
  await begin({
    ask: [{ name: 'text', status: 'u16', body: 'text', level: 'f32', got: 'text' }, { request: { url: `${base}/of?q={name}`, method: 'POST', headers: { 'x-of': '{name}' }, body: { its: '{name}' } } }],
    plain: [{ path: 'text', status: 'u16', body: 'text' }, { request: '{path}' }],
    signed: [{ status: 'u16' }, { request: { url: base, headers: { token: '{me.token}' } } }],
  });
  const t = spawnAt(s, { ask: { name: 'a&b' } });
  const none = spawnAt(s, { plain: { path: `${base}/none` } });
  const shut = spawnAt(s, { plain: { path: 'http://127.0.0.1:1/' } });
  const wrong = spawnAt(s, { plain: { path: 'file:///etc/hosts' } });
  const token = spawnAt(s, { signed: {} });
  const ended = spawnAt(s, { plain: { path: base } });
  tick();
  run.rule = 2;
  destroy(ended);
  await until(() => [t.ask, none.plain, shut.plain, wrong.plain, token.signed].every((its) => its.done));
  assert.deepEqual([t.ask.status, t.ask.level, t.ask.name, t.ask.got], [200, 3, 'a&b', 'POST /of?q=a%26b {"its":"a&b"} a&b']);
  assert.deepEqual([none.plain.status, none.plain.error, shut.plain.error, wrong.plain.error, token.signed.error], [404, '', 'blocked', 'refused', 'refused']);
  assert.equal(rowOf(ended), 0);
  t.ask.name = 'c';
  t.ask.done = false;
  await until(() => t.ask.done);
  assert.match(t.ask.got, /q=c /);
  server.close();
});

test('milestones, scores and stats are kept in the browser, what needs a server says lost', async () => {
  const told = [];
  await begin({
    feat: [{ name: 'text', step: 'u8' }, { milestone: true }],
    best: [{ board: 'text', value: 'f32' }, { score: true }],
    tally: [{ name: 'text', value: 'f32' }, { stat: true }],
    words: [{ typed: 'text', checked: 'text' }, { check: '{typed}' }],
    her: [{ line: 'text', file: 'text' }, { voice: { speaker: 'x', line: '{line}' } }],
    ask: [{ answer: 'text' }, { prompt: { system: 'x', user: 'y', output: ['answer'] } }],
    party: [{ rooms: 'text', players: 'u32' }, { rooms: true }],
  }, { config: { achievements: { first: { name: 'First', description: 'you came' } }, leaderboards: { lap: { direction: 'asc' } } }, jobs: { toast: (text) => told.push(text) } });
  const all = [
    spawnAt(s, { feat: { name: 'first', step: 1 } }), spawnAt(s, { feat: { name: 'first', step: 4 } }), spawnAt(s, { best: { board: 'lap', value: 9 } }), spawnAt(s, { best: { board: 'lap', value: 7 } }), spawnAt(s, { best: { board: 'lap', value: 8 } }),
    spawnAt(s, { tally: { name: 'hits', value: 2 } }), spawnAt(s, { tally: { name: 'hits', value: 3 } }), spawnAt(s, { words: { typed: 'hello' } }), spawnAt(s, { her: { line: 'x' } }), spawnAt(s, { ask: {} }), spawnAt(s, { party: {} }),
  ];
  const names = ['feat', 'best', 'tally', 'words', 'her', 'ask', 'party'];
  const viewOf = (thing) => thing[names.find((name) => thing[name] !== undefined)];
  await until(() => all.every((thing) => viewOf(thing).done));
  assert.deepEqual(told, ['First: you came']);
  assert.deepEqual(marks(), { milestones: { first: 4 }, stats: { hits: 5 }, scores: { lap: 7 } });
  assert.deepEqual([all[7].words.checked, all[8].her.error, all[9].ask.error, all[10].party.players], ['hello', 'lost', 'lost', 1]);
});

test('a prompt grows as the browser\'s model writes it, odds are numbers', async () => {
  const told = [];
  globalThis.LanguageModel = {
    availability: async (how) => (told.push(how), 'available'),
    create: async (how) => (told.push(how), {
      async *promptStreaming(text) { yield 'to '; yield text; },
      prompt: async (text, { responseConstraint }) => JSON.stringify(Object.fromEntries(Object.keys(responseConstraint.properties).map((name) => [name, name === 'say' ? 'hi' : 0.25]))),
    }),
  };
  try {
    await begin({
      ask: [{ q: 'text', answer: 'text' }, { prompt: { system: 'x', user: '{q}', output: ['answer'], conversation: '{q}' } }],
      both: [{ say: 'text', much: 'f32' }, { prompt: { user: 'x', output: ['say', 'much'] } }],
      fair: [{ words: 'text', kind: 'f32', cruel: 'f32' }, { odds: { tone: { type: 'choice', instructions: 'how', criteria: { kind: 'warm', cruel: 'cold' } } } }],
    });
    const [a, b, c] = [spawnAt(s, { ask: { q: 'you' } }), spawnAt(s, { both: {} }), spawnAt(s, { fair: { words: 'x' } })];
    await until(() => a.ask.done && b.both.done && c.fair.done);
    assert.deepEqual([a.ask.answer, b.both.say, b.both.much, c.fair.kind, c.fair.cruel], ['to you', 'hi', 0.25, 0.25, 0.25]);
    assert.equal(told.length, 6);
    for (const how of told) assert.deepEqual(how.expectedOutputs, [{ type: 'text', languages: ['en'] }]);
  } finally {
    delete globalThis.LanguageModel;
  }
});

test('a socket gives its newest word, a notification is shown or its refusal said', async () => {
  const sockets = [];
  const shown = [];
  const was = { WebSocket: globalThis.WebSocket, Notification: globalThis.Notification };
  globalThis.WebSocket = class { constructor(url) { this.url = url; sockets.push(this); } close() { this.isShut = true; } };
  globalThis.Notification = class { static permission = 'granted'; constructor(title, { body }) { shown.push([title, body]); } };
  try {
    await begin({
      feed: [{ of: 'text', body: 'text', price: 'f32' }, { request: 'wss://prices.test/{of}' }],
      ring: [{ text: 'text', link: 'text', after: 'f32' }, { notify: true }],
    });
    const first = spawnAt(s, { feed: { of: 'a' } });
    const bell = spawnAt(s, { ring: { text: 'come', after: 0.02 } });
    await until(() => sockets.length === 1 && bell.ring.done);
    assert.equal(first.feed.done, false);
    sockets[0].onmessage({ data: '{"price":4}' });
    await until(() => first.feed.done);
    sockets[0].onmessage({ data: '{"price":5}' });
    const second = spawnAt(s, { feed: { of: 'a' } });
    await until(() => second.feed.done);
    assert.deepEqual([sockets.length, sockets[0].url, first.feed.price, second.feed.price, second.feed.of], [1, 'wss://prices.test/a', 4, 5, 'a']);
    assert.deepEqual([shown, bell.ring.error], [[['test', 'come']], '']);
    const third = spawnAt(s, { feed: { of: 'b' } });
    await until(() => sockets.length === 2);
    sockets[1].onclose();
    globalThis.Notification.permission = 'denied';
    const mute = spawnAt(s, { ring: { text: 'x' } });
    await until(() => third.feed.done && mute.ring.done);
    assert.deepEqual([third.feed.error, mute.ring.error], ['lost', 'blocked']);
    await begin({});
    assert.equal(sockets[0].isShut, true);
  } finally {
    Object.assign(globalThis, was);
  }
});

test('a job without done, or of no kind, is refused by its file', async () => {
  await assert.rejects(begin({ odd: [{}, { fly: true }] }), /odd.js: export const job says one of/);
  const properties = { odd: { path: 'odd.js', schema: { a: 'u8' } } };
  await lay({ name: 'test', tools: [], parts: {}, properties, types: {}, blocks: [], order: ['odd.js'], load: { 'odd.js': async () => module('odd.js', { job: { sql: 'select 1' } }, {}) } }, { net: { runs: () => 1, before() {}, after() {} } });
  await assert.rejects(fill(), /done: "bool"/);
});

test('data: a save is done once for its actionId, expect is compared, rows are read and watched, and it is kept', async () => {
  const fields = { patch: 'text', actionId: 'text', expect: 'text', changed: 'u32', conflict: 'bool', revision: 'text', checkpointPhase: 'u32', who: 'text' };
  const dataShelf = streamsShelf();
  const jobs = {
    save: [fields, { data: { scope: 'player', set: 'bag', op: 'save' } }],
    look: [{ keys: 'text', prefix: 'text', rows: 'text', next: 'text', revision: 'text', who: 'text' }, { data: { scope: 'player', set: 'bag', op: 'get' } }],
    watch: [{ since: 'text', events: 'text', revision: 'text', reset: 'bool', who: 'text' }, { data: { scope: 'player', set: 'bag', op: 'watch' } }],
    wall: [{ patch: 'text', area: 'text' }, { data: { scope: 'region', set: 'wall', op: 'save' } }],
  };
  const faults = await begin(jobs, { jobs: { dataShelf } });
  state.net = SIGNED;
  const make = (name, value) => spawnAt(s, { [name]: value });
  const first = make('save', { patch: '[["gold",5,"add"],["name","x"]]', actionId: 'a1' });
  await until(() => first.save.done);
  assert.equal(first.save.error, '');
  assert.deepEqual([first.save.changed, first.save.conflict, first.save.revision], [2, false, '1']);
  const run1 = async (name, value) => {
    const thing = make(name, value);
    await until(() => thing[name].done);
    return thing[name];
  };
  const watching = make('watch', { since: '1' });
  tick();
  run.rule = 2;
  const again = await run1('save', { patch: '[["gold",5,"add"],["name","x"]]', actionId: 'a1' });
  assert.deepEqual([again.changed, again.revision], [2, '1']);
  assert.equal(watching.watch.done, false);
  const late = await run1('save', { patch: '[["gold",1,"add"]]', expect: '0' });
  assert.deepEqual([late.changed, late.conflict, late.revision], [0, true, '1']);
  const more = await run1('save', { patch: '[["gold",2,"add"],["name",null]]', expect: '1' });
  assert.deepEqual([more.changed, more.revision], [2, '2']);
  await until(() => watching.watch.done);
  assert.deepEqual([watching.watch.events, watching.watch.revision, watching.watch.reset], ['[{"revision":"2","rows":[["gold",7],["name",null]]}]', '2', false]);
  const seen = await run1('look', { prefix: 'g' });
  assert.deepEqual([seen.rows, seen.next, seen.revision], ['[["gold",7]]', '', '2']);
  const bad = await run1('save', { patch: '{}' });
  assert.equal(bad.error, 'refused');
  const shared = await run1('wall', { patch: '[["a",1]]', area: 'n' });
  assert.equal(shared.error, 'refused');
  assert.deepEqual(faults, []);
  await begin(jobs, { jobs: { dataShelf } });
  state.net = SIGNED;
  const back = await run1('look', {});
  assert.deepEqual([back.rows, back.revision], ['[["gold",7]]', '2']);
  state.net = null;
});

test('sql durable: the same actionId gives its first reply and is not done twice', async () => {
  const faults = await begin({
    pay: [{ actionId: 'text', changes: 'u32', rows: 'text' }, { sql: { durable: ['update purse set gold = gold + 1', 'select gold from purse'] } }],
  }, { database: 'create table purse (gold integer); insert into purse values (0);' });
  const pay = async (actionId) => {
    const thing = spawnAt(s, { pay: { actionId } });
    await until(() => thing.pay.done);
    return thing.pay;
  };
  assert.equal((await pay('one')).rows, '[{"gold":1}]');
  assert.equal((await pay('one')).rows, '[{"gold":1}]');
  assert.equal((await pay('two')).rows, '[{"gold":2}]');
  assert.equal((await pay('')).error, 'refused');
  assert.deepEqual(faults, []);
});
