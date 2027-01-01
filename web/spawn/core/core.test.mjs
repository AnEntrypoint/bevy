import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { readFile, writeFile } from 'node:fs/promises';
import { test } from 'node:test';
import { engine } from './engine.mjs';
import * as memory from './memory.mjs';
import { plain, SIDE } from './plain.mjs';
import { raw } from './raw.mjs';
import { adds, law, run, site } from './run.mjs';
import { lay, fill, tick, frame } from './start.mjs';
import * as world from './world.mjs';
import * as weak from './weak.mjs';

const { changedAt, crossedAt, destroy, drop, goneAt, havingAt, intersectingAt, nearAt, spawnAt, time, typedAt, within, worldPosition } = world;

const PROPERTIES = {
  at: 'position', size: { is: 'vec3f', starts: [1, 1, 1] }, rotation: 'rotation', color: 'color', velocity: 'vec3f', player: 'player', text: 'text', ends: 'time', parted: 'bool',
  'bone/rest': { x: 'f32', y: 'f32', z: 'f32' }, 'sight/from': { space: 'u32', by: 'vec3f', rest: 'vec3f', turn: 'f32' },
  'way/walks': { to: 'position', after: 'thing', pace: { is: 'f32', min: 0, max: 5, starts: 2 }, steps: 'u8', signed: 'i16', kind: ['slow', 'fast'], legs: 'f32[4]', stops: 'thing[]', names: 'text[]', since: 'since29', turn: 'quat', spots: 'vec3f[2]' },
  way: { on: 'bool' },
  steer: { move: 'stick', jump: 'button', power: 'range' },
  lit: 'vec4f', mine: 'f32', tally: 'i32', wide: 'f32[2000]',
};
const TYPES = {
  stick: { keyLeft: 'key', keyRight: 'key', keyBack: 'key', keyForward: 'key', right: 'f32', forward: 'f32' },
  button: { keys: 'key', held: 'u1', pressed: 'u1', released: 'u1', time: 'since29', quiet: 'u1' },
  range: { value: 'f32', min: 'f32', max: 'f32' },
};
const facts = (schema, more = {}) => ({ path: 'p.js', schema, ...more });
const properties = () => Object.fromEntries(Object.entries(PROPERTIES).map(([name, schema]) => [name, facts(schema, {
  path: `${name}.js`,
  ...(name === 'mine' ? { local: true } : {}),
  ...(name === 'lit' ? { local: ['it'] } : {}),
  ...(name === 'way/walks' ? { requires: ['velocity'], starts: { steps: 3, legs: [1, 2] } } : {}),
  ...(name === 'steer' ? { starts: { move: ['KeyA', 'KeyD', 'KeyS', 'KeyW'], jump: 'Space', power: [5, 1, 9] } } : {}),
})]));

const solo = () => ({ runs: () => 1, before() {}, after() {}, grow() {} });

async function begin(game = {}, net = solo(), draw = null, device = null) {
  await lay({ name: 'test', tools: [], parts: {}, properties: properties(), types: TYPES, blocks: [], places: {}, media: {}, order: [], load: {}, ...game }, { net, draw, device });
  await fill();
  run.rule = 1;
}

let line = 0;
const here = () => site('t.js', (line += 1), line);
const list = (of) => [...of];

test('a thread that never laid a world can load a game file that spawns as it loads', async () => {
  const code = `const [world, { run }] = await Promise.all([import(${JSON.stringify(new URL('./world.mjs', import.meta.url).href)}), import(${JSON.stringify(new URL('./run.mjs', import.meta.url).href)})]);
    run.rule = 3;
    const made = world.spawnAt({ path: 't.js', line: 1, n: 1 }, { size: 2 });
    made.color = 'red';
    process.stdout.write(JSON.stringify(made));`;
  const { stdout } = await promisify(execFile)(process.execPath, ['--input-type=module', '-e', code]);
  assert.deepEqual(JSON.parse(stdout), { size: 2, color: 'red' });
});

test('every kind of field keeps what is written, clamped to its type', async () => {
  await begin();
  const s = here();
  const other = spawnAt(s, {});
  const t = spawnAt(s, { at: [2, 1, -9, 100000.25], 'way/walks': { after: other, stops: [other, other], names: ['a', 'b'], to: [1, 2, 3, 4] } });
  assert.equal(t.way.on, undefined);
  const w = t['way/walks'];
  assert.deepEqual([...t.at], [2, 1, -9, 100000.25]);
  assert.equal(w.steps, 3);
  w.steps = 300;
  assert.equal(w.steps, 255);
  w.steps -= 256;
  assert.equal(w.steps, 0);
  w.signed = -40000;
  assert.equal(w.signed, -32768);
  w.pace = 9;
  assert.equal(w.pace, 5);
  assert.equal(w.kind, 'slow');
  w.kind = 'fast';
  assert.equal(w.kind, 'fast');
  assert.throws(() => { w.kind = 'none'; }, /slow, fast/);
  assert.deepEqual([...w.legs], [1, 2, 0, 0]);
  w.legs[3] = 7;
  w.legs[4] = 8;
  assert.deepEqual([...w.legs], [1, 2, 0, 7]);
  assert.equal(w.after, other);
  assert.deepEqual([...w.stops], [other, other]);
  w.names.push('c');
  assert.deepEqual([...w.names], ['a', 'b', 'c']);
  w.since = Number.MIN_VALUE;
  assert.equal(w.since, Number.MIN_VALUE);
  assert.equal(w.to.z, 4);
  assert.deepEqual([...w.turn], [0, 0, 0, 1]);
  destroy(other);
  assert.equal(w.after, null);
  assert.deepEqual([...w.stops], [null, null]);
  assert.deepEqual([...t.velocity], [0, 0, 0]);
  t.text = 'one';
  t.text += ' two';
  assert.equal(t.text, 'one two');
  assert.throws(() => spawnAt(s, { 'way/walks': { paces: 1 } }), /no field paces/);
  assert.equal(t.note, undefined);
  t.note = 4;
  t.note += 1;
  const noted = spawnAt(s, { note: 'its own' });
  assert.deepEqual([t.note, noted.note, other.note, within('note', t), within('note', other), (5).note], [5, 'its own', undefined, true, false, undefined]);
  assert.throws(() => { (5).note = 1; }, /is no thing/);
  assert.throws(() => { (5).remark = 1; }, TypeError);
  assert.equal(world.standin(t).note, 5);
  drop(t, 'note');
  assert.deepEqual([t.note, within('note', t)], [undefined, false]);
  destroy(noted);
  assert.equal(noted.note, 'its own');
  drop(t, 'text');
  assert.deepEqual([within('way/walks', t), within('text', t), t.text], [true, false, undefined]);
  t.text = '';
  assert.throws(() => { w.after = {}; }, /holds a thing or null/);
  t.wide = [];
  t.wide[1999] = 3;
  assert.equal(t.wide[1999], 3);
});

test('composite fields, their starts and typed()', async () => {
  await begin();
  const t = spawnAt(here(), { steer: {} });
  assert.equal(t.steer.power.value, 5);
  assert.equal(t.steer.power.max, 9);
  assert.notEqual(t.steer.move.keyLeft, 0);
  assert.notEqual(t.steer.jump.keys, 0);
  t.steer.jump.held = 1;
  t.steer.move.right = 0.5;
  const [button] = list(typedAt(here(), 'button'));
  assert.equal(button.held, 1);
  assert.equal(button.thing, t);
  assert.equal(button.name, 'jump');
  assert.equal(button, t.steer.jump);
});

test('a schema that says only is has a field of that name, and one with options beside it is one value', async () => {
  await begin({ properties: {
    ...properties(),
    'deep/hull': facts({ is: 'bool' }, { path: 'deep/hull.js', starts: { is: true } }),
    'deep/shape': facts({ is: ['ring', 'box'], fade: 'f32' }, { path: 'deep/shape.js' }),
    'deep/span': facts({ is: 'f32', min: 'f32' }, { path: 'deep/span.js' }),
    'deep/pace': facts({ is: 'f32', min: 0, max: 4, starts: 2 }, { path: 'deep/pace.js' }),
  } });
  const t = spawnAt(here(), { 'deep/hull': {}, 'deep/shape': { is: 'box' }, 'deep/span': { is: 3, min: 1 }, 'deep/pace': 9 });
  assert.equal(t.deep.hull.is, true);
  t.deep.hull.is = false;
  assert.equal(t.deep.hull.is, false);
  assert.deepEqual([t.deep.shape.is, t.deep.shape.fade], ['box', 0]);
  assert.deepEqual([t.deep.span.is, t.deep.span.min], [3, 1]);
  assert.equal(t.deep.pace, 4);
  assert.equal(memory.byName.get('deep/pace').leaf.starts, 2);
  for (const name of ['deep_hull_is', 'deep_shape_is', 'deep_span_min', 'deep_pace']) assert.match(world.wgslOf(name) ?? '', new RegExp(`fn ${name}\\(`));
});

test('giving, taking and asking for a property', async () => {
  await begin();
  const t = spawnAt(here(), { way: { on: true } });
  assert.equal(t.way.on, true);
  assert.equal(t.way.walks, undefined);
  t.way.walks = {};
  assert.equal(t.way.walks.pace, 2);
  assert.equal(within('way/walks', t), true);
  const held = t.way.walks;
  drop(t.way, 'walks');
  assert.equal(within('way/walks', t), false);
  assert.equal(t['way/walks'], undefined);
  held.pace = 4;
  t.size = [2, 3, 4];
  assert.equal(t.size.y, 3);
  t.size = undefined;
  assert.equal(t.size, undefined);
  destroy(t);
  assert.equal(t.way, undefined);
  assert.equal(spawnAt(here(), { 'way/walks': {} })['way/walks'].pace, 2);
  t.size = [1, 1, 1];
  assert.equal(t.size, undefined);
});

test('having is live and a loop skips what ended in it', async () => {
  await begin();
  const s = here();
  const all = havingAt(here(), 'size', { not: 'color' });
  const three = [1, 2, 3].map(() => spawnAt(s, { size: [1, 1, 1] }));
  assert.equal(all.length, 3);
  three[1].color = [1, 0, 0];
  assert.deepEqual(list(all), [three[0], three[2]]);
  const seen = [];
  for (const t of all) {
    seen.push(t);
    destroy(three[2]);
    spawnAt(s, { size: [1, 1, 1] });
  }
  assert.deepEqual(seen, [three[0]]);
  assert.deepEqual(list(havingAt(here(), 'nothing')), []);
  world.module('t.js', {}, { game: true });
  assert.throws(() => list(havingAt(here(), 'nothing')), /t\.js:\d+: no file is named nothing/);
});

test('changed gives each once after it is made and after each write', async () => {
  await begin();
  const s = here();
  const t = spawnAt(s, { size: [1, 1, 1], tally: 0 });
  const u = spawnAt(s, { size: [1, 1, 1] });
  const at = here();
  const both = here();
  const ask = () => list(changedAt(at, 'size'));
  assert.deepEqual(ask(), [t, u]);
  assert.deepEqual(ask(), []);
  t.size.x = 1;
  t.size.y = 2;
  assert.deepEqual(ask(), [t]);
  for (const one of changedAt(both, 'size', 'tally')) assert.equal(one, t);
  u.tally = 1;
  assert.deepEqual(list(changedAt(both, 'size', 'tally')), [u]);
  t.size.x = 5;
  u.size.x = 5;
  for (const one of changedAt(at, 'size')) {
    assert.equal(one, t);
    break;
  }
  assert.deepEqual(ask(), [u]);
  const field = here();
  t['way/walks'] = {};
  assert.deepEqual(list(changedAt(field, 'way/walks.pace')), [t]);
  t['way/walks'].steps = 9;
  assert.deepEqual(list(changedAt(field, 'way/walks.pace')), []);
  t['way/walks'].pace = 1;
  assert.deepEqual(list(changedAt(field, 'way/walks.pace')), [t]);
});

test('a law is heard only with a grain, and a grain hears its multiples', async () => {
  await begin();
  const t = spawnAt(here(), { at: [1, 0, 0, 0] });
  const rider = spawnAt(here(), { at: [t, 1, 0, 0] });
  const [plain, any, metre] = [here(), here(), here()];
  list(changedAt(plain, 'at'));
  list(changedAt(any, 0, 'at'));
  list(changedAt(metre, 1, 'at'));
  t.at.x += law(0.25);
  assert.equal(run.add, 0);
  assert.deepEqual(list(changedAt(plain, 'at')), []);
  assert.deepEqual(list(changedAt(any, 0, 'at')), [t, rider]);
  assert.deepEqual(list(changedAt(metre, 1, 'at')), []);
  t.at.x += law(1);
  assert.deepEqual(list(changedAt(metre, 1, 'at')), [t, rider]);
});

test('crossed is made, written, or into another cell', async () => {
  await begin();
  const t = spawnAt(here(), { at: [1, 1, 1, 1], tally: 0 });
  const s = here();
  assert.deepEqual(list(crossedAt(s, 'at', 'tally')), [t]);
  t.at.x = 2;
  assert.deepEqual(list(crossedAt(s, 'at', 'tally')), []);
  t.at.x = 9;
  assert.deepEqual(list(crossedAt(s, 'at', 'tally')), [t]);
  t.tally = 4;
  assert.deepEqual(list(crossedAt(s, 'at', 'tally')), [t]);
});

test('gone gives what ended with its last values', async () => {
  await begin();
  const s = here();
  const at = here();
  const t = spawnAt(s, { 'way/walks': { pace: 3, names: ['x'] }, size: [4, 4, 4] });
  assert.deepEqual(list(goneAt(at, 'way/walks')), []);
  destroy(t);
  let count = 0;
  for (const one of goneAt(at, 'way/walks')) {
    assert.equal(one, t);
    assert.equal(one['way/walks'].pace, 3);
    assert.deepEqual([...one['way/walks'].names], ['x']);
    assert.equal(one.bone.rest, undefined);
    count += 1;
  }
  assert.equal(count, 1);
  assert.equal(t['way/walks'], undefined);
  assert.deepEqual(list(goneAt(at, 'way/walks')), []);
});

test('near, intersecting and riding', async () => {
  await begin();
  const s = here();
  const a = spawnAt(s, { at: [1, 0, 0, 0], rotation: [0, Math.PI / 2, 0] });
  const b = spawnAt(s, { at: [a, 0, 0, -10] });
  const c = spawnAt(s, { at: [2, 0, 0, 0] });
  const out = new Float64Array(7);
  assert.equal(worldPosition(b, out), true);
  assert.ok(Math.hypot(out[1] + 10, out[2], out[3]) < 1e-5, String([...out]));
  assert.ok(Math.abs(out[4] - Math.PI / 2) < 1e-6);
  const n = here();
  assert.deepEqual(nearAt(n, a, 1, 'at'), [a]);
  assert.deepEqual(nearAt(n, [1, -10, 0, 0], 1, 'at'), [b]);
  a.at.x = 5;
  assert.deepEqual(nearAt(n, [1, -5, 0, 0], 1, 'at'), [b]);
  assert.deepEqual(nearAt(n, [2, 0, 0, 0], 100, 'at'), [c]);
  assert.deepEqual(intersectingAt(here(), [1, 5, -3, 0, 5, 3, 0], 'at'), [a]);
  assert.deepEqual(intersectingAt(here(), [1, 5.4, 0, 0, 2], 'at'), [a]);
  assert.equal(b.at.parent, a);
  assert.equal(b.at.space, 1);
  destroy(a);
  assert.equal(worldPosition(b, out), false);
  assert.equal(b.at.parent, null);
});

test('who listens is told what near, intersecting and having are asked', async () => {
  await begin();
  const t = spawnAt(here(), { at: [1, 10, 0, 0] });
  const told = [];
  world.world.onAsked = (region, names) => told.push([region, names]);
  try {
    nearAt(here(), t, 2, 'size', { not: ['color', 'mine'] });
    world.near([3, 1, 2, 3], 1);
    intersectingAt(here(), [1, 5, 0, 0, -5, 1, 2, 1], 'at');
    intersectingAt(here(), [1, 0, 0, 0, 8], 'at');
    list(havingAt(here(), 'size', { not: 'color' }));
  } finally {
    world.world.onAsked = null;
  }
  nearAt(here(), t, 2, 'at');
  assert.deepEqual(told, [
    [[1, 8, -2, -2, 12, 2, 2], ['size', 'color', 'mine']],
    [[3, 0, 1, 2, 2, 3, 4], []],
    [[1, -6, -1, -1, 6, 2, 3], ['at']],
    [[1, 0, 0, 0, 8, 8, 8], ['at']],
    [null, ['size', 'color']],
  ]);
});

test('rotation keeps its angles and its quaternion as one', async () => {
  await begin();
  const t = spawnAt(here(), { rotation: [0.3, 0.6, -0.2] });
  const { qx, qy, qz, qw } = t.rotation;
  const u = spawnAt(here(), { rotation: [qx, qy, qz, qw] });
  for (const k of [0, 1, 2]) assert.ok(Math.abs(u.rotation[k] - t.rotation[k]) < 1e-6);
  t.rotation.y = 0;
  t.rotation.x = 0;
  t.rotation.z = 0;
  assert.equal(t.rotation.qw, 1);
  const heard = here();
  list(changedAt(heard, 'rotation'));
  [t.rotation.qx, t.rotation.qy, t.rotation.qz, t.rotation.qw] = [qx, qy, qz, qw];
  assert.deepEqual([t.rotation.qx, t.rotation.qy, t.rotation.qz, t.rotation.qw], [qx, qy, qz, qw]);
  for (const k of [0, 1, 2]) assert.ok(Math.abs(u.rotation[k] - t.rotation[k]) < 1e-6);
  t.rotation.qw = 2;
  assert.equal(t.rotation.qw, 2);
  assert.deepEqual(list(changedAt(heard, 'rotation')), [t]);
});

test('things have one order, a name, and values that stay on this device', async () => {
  await begin({ blocks: [{ file: 'a.yml', name: 'one', line: 1, props: { tally: 1 } }] });
  const s = here();
  const [made, after] = [spawnAt(s, { tally: 2, lit: [1, 0, 0, 1] }), spawnAt(s, { tally: 3 })];
  const one = list(havingAt(here(), 'tally')).find((thing) => thing.tally === 1);
  assert.deepEqual([world.madeBefore(one, made), world.madeBefore(made, one), world.madeBefore(made, after), world.madeBefore(made, made)], [true, false, true, false]);
  assert.equal(memory.keyOf(memory.rowOf(one)), 'a.yml/one');
  const lit = memory.byName.get('lit');
  assert.deepEqual([lit.local, lit.leaf.shared, [...made.lit].length], [false, false, 4]);
  assert.equal(world.on('made', {}), true);
});

test('a thing is a number that names it alone', async () => {
  await begin();
  const s = here();
  const [t, on] = [spawnAt(s, { tally: 4, at: [1, 1, 2, 3], way: { on: true } }), spawnAt(s, {})];
  assert.equal(typeof t, 'number');
  assert.ok(t > 131071 && t < 2 ** 30);
  assert.equal(`${t}`, String(+t));
  assert.equal(new Set([t, on, t]).size, 2);
  on.at = [t, 0, 0, 1];
  assert.equal(on.at.parent, t);
  assert.equal(on.at[0], t);
  assert.equal(on.at.space, 1);
  on.at.space = 1;
  assert.equal(on.at.parent, null);
  on.at.space = t;
  assert.equal(on.at.parent, t);
  on.at = [77777, 1, 0, 0];
  assert.deepEqual([on.at.space, on.at.parent], [77777, null]);
  assert.deepEqual(list(nearAt(here(), t, 1)), [t]);
  assert.deepEqual(list(intersectingAt(here(), [t, 0, 0, 0, 0, 0, 5, 0.1], 'tally')), [t]);
  assert.deepEqual([(0).at, (5).at, (131073.5).at, (2 ** 31).at, NaN.at, (5).way], [undefined, undefined, undefined, undefined, undefined, undefined]);
  const wide = [];
  memory.lens.on = (thing, name, value) => { wide.push([thing, name]); return value; };
  assert.deepEqual([t.tally, t.at.x, t.way.on], [4, 1, true]);
  memory.lens.on = null;
  assert.deepEqual(wide, [[t, 'tally'], [t, 'at'], [t, 'way']]);
  destroy(t);
  assert.deepEqual([t.tally, t.at, memory.rowOf(t)], [undefined, undefined, 0]);
  t.tally = 3;
  assert.equal(t.tally, undefined);
  const seen = new Set([t, on]);
  for (let k = 0; k < 3000; k += 1) {
    const next = spawnAt(s, {});
    assert.ok(!seen.has(next));
    seen.add(next);
    destroy(next);
    memory.rest();
  }
  assert.ok(memory.state.high < 1100);
  assert.throws(() => memory.begin({ toFixed: facts('f32') }, {}), /every number has that/);
});

test('weak lists take things and objects', async () => {
  await begin();
  const s = here();
  const [t, on, key] = [spawnAt(s, {}), spawnAt(s, {}), {}];
  const map = new weak.WeakMap([[t, 1], [key, 2]]);
  assert.equal(map.set(on, 3), map);
  assert.deepEqual([map.get(t), map.get(key), map.get(on), map.get(5), map.has(on), map.has({})], [1, 2, 3, undefined, true, false]);
  assert.deepEqual([map.delete(on), map.delete(on), map.has(on)], [true, false, false]);
  assert.throws(() => map.set(5, 1), TypeError);
  assert.throws(() => map.set('a', 1), TypeError);
  const set = new weak.WeakSet([t, key]);
  assert.deepEqual([set.has(t), set.has(key), set.has(on)], [true, true, false]);
  assert.deepEqual([new weak.WeakRef(t).deref(), new weak.WeakRef(key).deref()], [t, key]);
  assert.throws(() => new weak.WeakRef(5), TypeError);
  assert.ok(map instanceof WeakMap);
  destroy(t);
  assert.equal(map.get(t), 1);
  const ref = new weak.WeakRef(on);
  destroy(on);
  assert.equal(ref.deref(), undefined);
  memory.rest();
  for (let k = 0; k < 5000; k += 1) {
    const next = spawnAt(s, {});
    map.set(next, k);
    destroy(next);
    memory.rest();
  }
  assert.equal(map.get(t), undefined);
  assert.equal(ref.deref(), undefined);
});

test('a line of another device does nothing here', async () => {
  const calls = [];
  const net = { ...solo(), replica: { ida: [], idn: [], alive: [] }, players: { at: (n) => ({ number: n }) }, me: 7, made: (row, origin) => calls.push(['made', origin]), claim: (row) => calls.push(['claim', row]), added: (...a) => calls.push(['added', ...a]), lawed: (...a) => calls.push(['lawed', ...a]) };
  await begin({}, net);
  const t = spawnAt(here(), { tally: 1, at: [1, 2, 3, 4] });
  assert.deepEqual(calls.shift(), ['made', undefined]);
  run.rule = 0;
  t.tally = 5;
  const nothing = spawnAt(here(), { tally: 9, 'way/walks': {} });
  assert.equal(nothing.tally, 9);
  assert.equal(nothing['way/walks'].pace, 2);
  assert.equal(within('way/walks', nothing), true);
  nothing.tally += 1;
  nothing['way/walks'].pace = 3;
  assert.deepEqual([nothing.tally, nothing['way/walks'].pace], [10, 3]);
  drop(nothing, 'tally');
  assert.equal(nothing.tally, undefined);
  destroy(t);
  assert.equal(t.tally, 1);
  assert.equal(havingAt(here(), 'tally').length, 1);
  t.at.y += law(2);
  assert.equal(t.at.y, 5);
  assert.deepEqual(calls.shift(), ['lawed', memory.byName.get('at').id, memory.rowOf(t), 3]);
  run.rule = 2;
  t.tally += adds(3);
  assert.deepEqual(calls.shift(), ['added', memory.byName.get('tally').id, memory.rowOf(t), 0, 3]);
  t.tally = 8;
  assert.deepEqual(calls.shift(), ['claim', memory.rowOf(t)]);
  const seen = [];
  memory.drain((kind, id, row) => seen.push([kind, kind === 0 ? memory.props[id].name : id, row]));
  assert.ok(seen.some(([kind, name]) => kind === 0 && name === 'tally'));
  t.at.y += law(1);
  const after = [];
  memory.drain((...a) => after.push(a));
  assert.deepEqual(after, []);
  const own = spawnAt(here(), { mine: 1 });
  assert.equal(memory.rowOfThing(own), -1);
  assert.equal(memory.rowOfThing(t), memory.rowOf(t));
});

test('blocks, tools, steps and the clock', async () => {
  const order = [];
  const step = function step(t, dt) { order.push(['each', memory.rowOf(t), dt]); };
  const load = {
    'walker.js': async () => { run.rule = 3; world.module('walker.js', { step(dt) { order.push(['tool', dt, run.dt]); } }, {}); },
    'tally.js': async () => { world.module('tally.js', { step, schema: 'i32' }, {}); },
  };
  await begin({ tools: [{ path: 'walker.js' }], order: ['walker.js', 'tally.js'], load, blocks: [{ file: 'a.yml', name: 'one', line: 1, props: { tally: 2, 'way/walks': { after: 'two' } } }, { file: 'a.yml', name: 'two', line: 2, props: { at: ['one', 1, 2, 3] } }] });
  tick();
  assert.deepEqual(order.map(([name]) => name), ['each', 'tool']);
  assert.equal(order[1][2], order[1][1]);
  assert.ok(order[1][2] > 0);
  assert.ok(Math.abs(time.now - 1 / 60) < 1e-9);
  const [one] = list(havingAt(here(), 'tally'));
  assert.equal(one['way/walks'].after.at.parent, one);
  memory.restart(() => false);
  const [again] = list(havingAt(here(), 'tally'));
  assert.equal(again, one);
  assert.equal(again.tally, 2);
});

for (const [when, ends] of [['as a tick hears the room', 'before'], ['between two frames', 'outside']]) {
  test(`an invited page draws the room once ahead of its first step: told ${when}`, async () => {
    let waits = true;
    let isTold = false;
    const calls = [];
    const load = { 'walker.js': async () => { world.module('walker.js', { step() { calls.push('step'); } }, {}); } };
    const net = { ...solo(), waits: () => waits, before() { calls.push('before'); if (isTold) waits = false; }, after() { calls.push('after'); } };
    await begin({ tools: [{ path: 'walker.js' }], order: ['walker.js'], load }, net, { frame() { calls.push('picture'); } });
    for (const name of ['tick', 'flush', 'frame', 'draw']) world.on(name, () => { calls.push(name); });
    frame(1e6);
    frame(1e6 + 17);
    assert.deepEqual([...new Set(calls)], ['before', 'after']);
    calls.length = 0;
    if (ends === 'before') isTold = true;
    else waits = false;
    frame(1e6 + 67);
    assert.deepEqual(calls, ['before', 'picture']);
    calls.length = 0;
    frame(1e6 + 84);
    assert.deepEqual(calls, ['before', 'step', 'tick', 'flush', 'after', 'frame', 'draw', 'picture']);
  });
}

const edging = async () => {
  const hand = { queue: [], down: 0, was: 0, dx: 0, next: 0, calls: [] };
  const device = {
    beat() { hand.calls.push('beat'); hand.was = hand.down; hand.down = hand.queue.shift() ?? hand.down; hand.dx = hand.next; hand.next = 0; },
    still() { hand.calls.push('still'); hand.was = hand.down; hand.dx = 0; },
    settle() {},
    fault(error) { throw error; },
  };
  const s = here();
  const load = {
    'input/input.js': async () => {
      world.module('input/input.js', { step() {
        hand.calls.push('tick');
        hand.turned = (hand.turned ?? 0) + hand.dx;
        for (const button of typedAt(s, 'button')) {
          const { held } = button;
          button.held = hand.down;
          button.pressed = hand.down > held ? 1 : 0;
          button.released = hand.down < held ? 1 : 0;
        }
      } }, {});
    },
  };
  await begin({ order: ['input/input.js'], load, properties: { ...properties(), steer: facts(PROPERTIES.steer, { path: 'steer.js' }), 'input/input': facts('bool', { path: 'input/input.js' }) } }, solo(), null, device);
  const t = spawnAt(here(), { steer: {} });
  return { hand, t };
};

for (const [name, apart, rest] of [['30 pictures a second', 1000 / 30, 2], ['60 pictures a second', 1000 / 60, 1], ['144 pictures a second', 1000 / 144, 1], ['12 pictures a second', 1000 / 12, 5]]) {
  test(`a press, its release and the hand's way are seen once at ${name}`, async () => {
    const { hand, t } = await edging();
    const seen = { pressed: 0, released: 0, ticked: 0, moved: 0 };
    world.on('frame', () => { seen.pressed += t.steer.jump.pressed; seen.released += t.steer.jump.released; seen.moved += hand.dx; });
    world.on('tick', () => { seen.ticked += t.steer.jump.pressed; });
    let ms = 1e6;
    frame(ms);
    for (let i = 0; i < 12; i += 1) frame((ms += apart));
    Object.assign(seen, { pressed: 0, released: 0, ticked: 0, moved: 0 });
    hand.turned = 0;
    for (let turn = 1; turn <= 3; turn += 1) {
      hand.queue.push(1);
      hand.next += 5;
      for (let i = 0; i < 12; i += 1) frame((ms += apart));
      hand.queue.push(0);
      for (let i = 0; i < 12; i += 1) frame((ms += apart));
      assert.deepEqual(seen, { pressed: turn, released: turn, ticked: turn, moved: 5 * turn });
      assert.equal(hand.turned, 5 * turn);
    }
    hand.calls.length = 0;
    for (let i = 0; i < 12; i += 1) {
      hand.calls.length = 0;
      frame((ms += apart));
      const ticks = hand.calls.filter((call) => call === 'tick').length;
      assert.ok(ticks <= rest);
      const expected = ticks === 0 ? ['still'] : ticks === 1 ? ['beat', 'tick'] : ['still', ...Array(ticks - 1).fill('tick'), 'beat', 'tick'];
      assert.deepEqual(hand.calls, expected);
    }
  });
}

test('an edge covered in a frame without a tick is there again after it, and what a hearer writes stays', async () => {
  const { t } = await edging();
  frame(1e6);
  frame(1e6 + 17);
  const seen = [];
  let writes = false;
  world.on('frame', () => { seen.push(t.steer.jump.pressed); if (writes) t.steer.jump.released = 1; });
  t.steer.jump.pressed = 1;
  frame(1e6 + 18);
  assert.deepEqual(seen, [0]);
  assert.equal(t.steer.jump.pressed, 1);
  writes = true;
  frame(1e6 + 19);
  assert.deepEqual(seen, [0, 0]);
  assert.deepEqual([t.steer.jump.pressed, t.steer.jump.released], [1, 1]);
  world.on('frame', () => { destroy(t); });
  frame(1e6 + 20);
  assert.equal(memory.rowOf(t), 0);
});

test('a frame says whether its picture was whole and whether to go on', async () => {
  const said = [];
  const device = { fault() {}, beat() {}, still() {}, settle: (isWhole = true) => { said.push(isWhole); return said.length < 3; } };
  let breaks = false;
  await begin({}, solo(), { frame() { if (breaks) throw new Error('no picture'); } }, device);
  const on = [frame(1000)];
  breaks = true;
  on.push(frame(1016), frame(1033));
  assert.deepEqual([said, on], [[true, false, false], [true, true, false]]);
});

test('hearers rest until a loop of theirs is owed a thing', async () => {
  await begin();
  const s = here();
  let calls = 0;
  let heard = 0;
  const ear = world.on('draw', () => {
    calls += 1;
    for (const _ of changedAt(s, 'size')) heard += 1;
    return 'loop';
  });
  frame(1000);
  frame(1001);
  assert.equal(calls, 1);
  const t = spawnAt(here(), { size: [1, 1, 1] });
  frame(1002);
  assert.deepEqual([calls, heard], [2, 1]);
  ear.wake();
  frame(1003);
  assert.equal(calls, 3);
  let watched = 0;
  world.watch(t, (thing, ended) => { watched += ended ? 10 : 1; });
  frame(1004);
  assert.equal(watched, 0);
  t.size.x = 3;
  t.size.x = 4;
  frame(1005);
  assert.equal(watched, 1);
  destroy(ear);
  frame(1006);
  assert.equal(calls, 4);
});

test('Math.random is the same for a thing in a tick and moves on', async () => {
  await begin();
  const got = [];
  const load = { 'walker.js': async () => { world.module('walker.js', { step() { got.push(world.random(), world.random()); } }, {}); } };
  for (let k = 0; k < 2; k += 1) {
    await begin({ tools: [{ path: 'walker.js' }], order: ['walker.js'], load });
    tick();
    tick();
  }
  assert.deepEqual(got.slice(0, 4), got.slice(4));
  assert.equal(new Set(got.slice(0, 4)).size, 4);
});

test('standin hides what it stands for until it ends', async () => {
  await begin();
  const t = spawnAt(here(), { size: [1, 2, 3], at: [1, 0, 0, 0] });
  const copy = world.standin(t);
  assert.equal(copy.size.z, 3);
  assert.equal(memory.hiddenRow[memory.rowOf(t)], 1);
  assert.equal(world.groupOf(copy), 0);
  destroy(copy);
  assert.equal(memory.hiddenRow[memory.rowOf(t)], 0);
});

test('things of one player: per lists, private, and laying them anew', async () => {
  const block = (more) => ({ file: 'v.yml', name: 'vault', line: 4, props: { tally: 3, text: 'laid' }, ...more });
  const netOf = () => ({ replica: {}, me: 7, self: 7, isHost: true, runs: () => 1, before() {}, after() {}, grow() {}, claim() {}, made(row, origin) { this.last = origin ?? this.last; } });
  const net = netOf();
  await begin({ blocks: [block({ name: 'all', props: {} }), block({ per: ['player', 'room'], private: true }), block({ name: 'deep', per: ['player', 'slot'] }), block({ name: 'you', per: 'player' })] }, net);
  assert.deepEqual([0, 1, 2, 3].map(raw.perOf), [null, { key: 'v.yml/vault', keep: 'room', private: true }, { key: 'v.yml/deep', keep: 'slot', private: false }, { key: 'v.yml/you', keep: 'player', private: false }]);
  assert.deepEqual(net.last, { per: 3, player: 7 });
  const mine = list(havingAt(here(), 'tally'));
  assert.equal(mine.length, 3);
  const [vault] = mine;
  assert.ok(mine.every(world.perPlayer));
  run.rule = 2;
  vault.tally = 9;
  vault.lit = [1, 1, 1, 1];
  raw.refill(memory.rowOf(vault));
  assert.deepEqual([vault.tally, vault.text, vault.lit], [3, 'laid', undefined]);
  const other = raw.makeThing(1);
  assert.deepEqual([world.perPlayer(memory.things[other]), raw.keyOf(other)], [true, 'v.yml/vault']);
  assert.throws(() => raw.makeThing(0), /no block 0/);
  await assert.rejects(begin({ blocks: [block({ private: true })] }, netOf()), /v.yml:4: vault: private: true goes with/);
  await assert.rejects(begin({ blocks: [block({ per: 'player', private: true })] }, netOf()), /private: true goes with/);
  await assert.rejects(begin({ blocks: [block({ per: ['room'] })] }, netOf()), /per: \["room"\]: it is player/);
});

test('a property that is a folder too gives the folder where a thing lacks it', async () => {
  await begin();
  const s = here();
  const [walks, both, none] = [spawnAt(s, { 'way/walks': { pace: 1 } }), spawnAt(s, { way: { on: true }, 'way/walks': { pace: 3 } }), spawnAt(s, {})];
  assert.deepEqual([walks.way.walks.pace, walks.way.on, both.way.on, both.way.walks.pace, none.way], [1, undefined, true, 3, undefined]);
  assert.equal(walks.way, walks.way);
  walks.way.walks.pace = 4;
  assert.equal(walks['way/walks'].pace, 4);
  assert.deepEqual([list(havingAt(here(), 'way')), list(havingAt(here(), 'way/walks'))], [[both], [walks, both]]);
  drop(both, 'way/walks');
  drop(both, 'way');
  assert.equal(both.way, undefined);
  walks.way = { on: true };
  assert.deepEqual([walks.way.on, walks.way.walks.pace], [true, 4]);
  drop(walks, 'way');
  const ends = here();
  list(goneAt(ends, 'way/walks'));
  destroy(walks);
  const last = [];
  for (const thing of goneAt(ends, 'way/walks')) last.push(thing.way.walks.pace);
  assert.deepEqual([last, walks.way], [[4], undefined]);
});

test('what stands somewhere comes first of the things of one player', async () => {
  const net = { replica: {}, me: 7, self: 7, isHost: true, runs: () => 1, before() {}, after() {}, grow() {}, claim() {}, made() {} };
  const block = (name, props) => ({ file: 'a.yml', name, line: 1, per: 'player', props });
  await begin({ blocks: [block('award', { tally: 1 }), block('you', { at: [1, 0, 0, 0] }), block('late', { tally: 2 })] }, net);
  assert.deepEqual(list(havingAt(here(), 'player')).map((thing) => memory.keyOf(memory.rowOf(thing))), ['a.yml/you', 'a.yml/award', 'a.yml/late']);
});

test('what the room keeps is written by its host alone, and by an act', async () => {
  const given = { ...properties(), purse: facts({ gold: 'i32' }, { path: 'purse.js', server: true }), hand: facts({ card: 'u8' }, { path: 'hand.js', server: true, local: true }) };
  const judged = [];
  const net = { replica: {}, isHost: false, runs: () => 1, before() {}, after() {}, grow() {}, made() {}, added() {}, claim() {}, withAuthority: (its, judge) => judged.push([its, judge]) };
  await begin({ properties: given }, net);
  run.rule = 2;
  const t = spawnAt(here(), { purse: { gold: 5 }, hand: { card: 1 }, tally: 1 });
  run.rule = 1;
  t.purse.gold = 9;
  t.purse.gold += adds(1);
  t.tally = 2;
  drop(t, 'purse');
  assert.deepEqual([t.purse.gold, t.tally], [5, 2]);
  run.rule = 2;
  t.purse.gold = 6;
  assert.equal(t.purse.gold, 6);
  net.isHost = true;
  run.rule = 0;
  t.purse.gold = 8;
  t.tally = 7;
  assert.deepEqual([t.purse.gold, t.tally], [8, 2]);
  const loop = havingAt(here(), 'purse', 'tally');
  havingAt(here(), 'tally');
  assert.equal(judged.length, 1);
  assert.equal(judged[0][0], loop);
  assert.equal(judged[0][1](), true);
  const told = Object.fromEntries(raw.props().map((prop) => [prop.name, [prop.server, prop.secret, prop.fields.length]]));
  assert.deepEqual([told.purse, told.hand, told.tally], [[true, false, 1], [true, true, 1], [false, false, 1]]);
});

test('a growing list of positions crosses as three lists', async () => {
  await begin({ properties: { ...properties(), path: facts({ stops: 'position[]' }, { path: 'path.js' }) } });
  const s = here();
  const on = spawnAt(s, {});
  const [from, to] = [spawnAt(s, { path: {} }), spawnAt(s, { path: { stops: [[4, 1, 1, 1], [on, 2, 2, 2], [4, 0, 0, 0]] } })];
  from.path.stops = [[2, 1, 2, 3], [on, 4, 5, 6]];
  from.path.stops.push([3, 7, 8, 9.5]);
  memory.settleLists();
  const prop = raw.props().find(({ name }) => name === 'path');
  assert.deepEqual(prop.fields[0].cols.map(({ kind, n }) => [kind, n]), [['i32', 1], ['thing', 1], ['f64', 1]]);
  const lists = [0, 1, 2].map((k) => raw.list(prop, memory.rowOf(from), k));
  assert.deepEqual(lists, [[2, 0, 3], [0, on, 0], [1, 2, 3, 4, 5, 6, 7, 8, 9.5]]);
  lists.forEach((items, k) => raw.storeList(prop, memory.rowOf(to), k, items));
  memory.settleLists();
  assert.deepEqual([...to.path.stops], [[2, 1, 2, 3], [on, 4, 5, 6], [3, 7, 8, 9.5]]);
  [[1], [0], [1, 1, 1]].forEach((items, k) => raw.storeList(prop, memory.rowOf(to), k, items));
  assert.deepEqual([...to.path.stops], [[1, 1, 1, 1]]);
});

test('lists in memory hold what the loops hold', async () => {
  await begin();
  const s = here();
  const t = spawnAt(s, { 'way/walks': { stops: [], names: [] } });
  for (let k = 0; k < 9; k += 1) t['way/walks'].stops.push(spawnAt(s, {}));
  frame(1);
  const prop = memory.byName.get('way/walks');
  const leaf = prop.leaves.find((one) => one.name === 'stops');
  const at = memory.address(prop.id, memory.rowOf(t)) + leaf.offset;
  assert.equal(memory.views.u[at], 9);
  assert.equal(memory.views.u[memory.views.u[at + 1] + 8], memory.handleOf(memory.rowOf(t['way/walks'].stops[8])));
  assert.equal(memory.listOf(at).length, 9);
});

const NAMES = [
  'at_word_', 'at', 'at_x', 'at_y', 'at_z', 'at_space', 'at_parent', 'at_cell', 'at_spot', 'rotation_word_', 'rotation', 'rotation_y', 'rotation_quat', 'sight_from_word_', 'sight_from_space', 'sight_from_by', 'size_word_', 'size', 'size_y', 'color_word_', 'color_l', 'bone_rest_word_',
  'velocity_word_', 'velocity_z', 'way_walks_word_', 'way_walks_pace', 'way_walks_to', 'way_walks_to_x', 'way_walks_after', 'way_walks_steps', 'way_walks_signed', 'way_walks_kind', 'way_walks_legs', 'way_walks_legs_count', 'way_walks_stops',
  'way_walks_stops_count', 'way_walks_since', 'way_walks_turn', 'way_walks_spots', 'way_walks_spots_y', 'way_walks_count', 'way_walks_k', 'way_word_', 'way_on', 'steer_word_', 'steer_move_right', 'steer_jump_held', 'player_word_', 'player',
  'has_size', 'has_color', 'has_way_walks', 'has', 'thing_of_', 'turn_', 'spin_', 'rest_', 'space_', 'turned_', 'place_', 'sized_', 'tone_',
];

test('the words of the accessors are those the shader check reads', async () => {
  await begin();
  const words = `struct Thing { row: u32 }\n@group(0) @binding(0) var<storage, read> fields_: array<u32>;\n${NAMES.map((name) => {
    const text = world.wgslOf(name);
    assert.ok(text?.includes(`fn ${name}(`), name);
    return text;
  }).join('')}`;
  assert.equal(world.wgslOf('way_walks_names'), null);
  assert.equal(world.wgslOf('way_walks_none'), null);
  assert.equal(memory.byName.get('way/walks').listed, true);
  const file = new URL('../../../crates/spawn/tests/accessors.wgsl', import.meta.url);
  if (process.env.WRITE_ACCESSORS === '1') await writeFile(file, words);
  assert.equal(await readFile(file, 'utf8'), words, 'run again with WRITE_ACCESSORS=1');
});

test('the engine reads the memory the page lays: the world both sides are asked about', async () => {
  const told = plain();
  const { memory_define: define } = told;
  let laid;
  told.memory_define = (words, names) => {
    laid = [Array.from(words), names];
    return define(words, names);
  };
  await lay({ name: 'test', tools: [], parts: {}, properties: properties(), types: TYPES, blocks: [], order: [], load: {} }, { net: solo(), engine: told });
  await fill();
  assert.equal(engine, told);
  run.rule = 1;
  let seed = 5;
  const any = (low, high) => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return Math.fround(low + (high - low) * (seed / 4294967296));
  };
  const s = here();
  const things = [];
  for (let k = 0; k < 150; k += 1) {
    const rides = k > 20 && k % 5 === 0;
    const spot = [any(-10, 10), any(-10, 10), any(-10, 10)];
    things.push(spawnAt(s, {
      at: rides ? [things[k - 7], ...spot.map((v) => v / 8)] : [k % 9 === 0 ? 2 : 1, ...spot],
      ...(k % 3 === 0 ? { rotation: [any(-3, 3), any(-1, 1), any(-3, 3)] } : {}),
      ...(k % 4 === 0 ? { size: [any(0.2, 6), any(0.2, 6), any(0.2, 6)] } : {}),
      ...(k % 11 === 0 ? { 'bone/rest': { x: any(-1, 1), y: 0.5, z: 0 } } : {}),
      ...(k % 2 === 0 ? { velocity: [1, 0, 0] } : {}),
    }));
  }
  for (let k = 3; k < 150; k += 17) destroy(things[k]);
  tick();
  const queued = Array.from(memory.views.s.subarray(0, SIDE.VERSIONS));
  const [side, arena] = [memory.views.s, memory.views.u].map((words) => Array.from(words).flatMap((word, at) => (word === 0 ? [] : [at, word])));
  assert.ok(queued[SIDE.QUEUED] >= 100);
  const names = ['at', 'velocity', 'size'].map((name) => memory.byName.get(name).id);
  const asked = [];
  for (let k = 0; k < 90; k += 1) {
    const shape = k % 3;
    const at = [any(-10, 10), any(-10, 10), any(-10, 10)];
    const numbers = [k % 7 === 0 ? 2 : 1, ...at, ...(shape === 0 ? [any(1, 12)] : shape === 1 ? [...at.map((v) => v + any(-15, 15)), any(0, 3)] : [any(1, 12)])];
    const withs = k % 2 === 0 ? [names[1]] : [];
    const without = k % 5 === 0 ? [names[2]] : [];
    memory.views.n.set(numbers);
    memory.views.s.set([...withs, ...without], SIDE.NAMES);
    const found = engine.memory_find(shape, withs.length, without.length);
    asked.push([shape, numbers.length, ...numbers, withs.length, ...withs, without.length, ...without, found, ...Array.from(memory.views.s.subarray(SIDE.FOUND, SIDE.FOUND + found)).sort((a, b) => a - b)]);
  }
  assert.ok(asked.reduce((sum, its) => sum + its.length, 0) > 90 * 11 + 300);
  const sides = [SIDE.NUMBERS, SIDE.NAMES, SIDE.VERSIONS, SIDE.LISTED, SIDE.STIRRED, SIDE.QUEUE, SIDE.FOUND, SIDE.WORDS];
  const words = [sides, [memory.views.u.length], laid[0], laid[1].split('\n'), side, arena, ...asked].map((its) => its.join(' ')).join('\n');
  const file = new URL('../../../crates/spawn/tests/world.txt', import.meta.url);
  if (process.env.WRITE_ACCESSORS === '1') await writeFile(file, `${words}\n`);
  assert.equal(await readFile(file, 'utf8'), `${words}\n`, 'run again with WRITE_ACCESSORS=1');
});

test('twenty thousand things', async (t) => {
  await begin();
  const s = here();
  const time_ = (name, work) => {
    const from = performance.now();
    work();
    const ms = performance.now() - from;
    t.diagnostic(`${name}: ${ms.toFixed(2)} ms`);
    return ms;
  };
  time_('spawn', () => { for (let k = 0; k < 20000; k += 1) spawnAt(s, { at: [1, k % 200, 0, k / 200], velocity: [1, 0, 0], tally: k }); });
  const [all, moved] = [here(), here()];
  list(changedAt(moved, 'at'));
  const step = () => { for (const thing of havingAt(all, 'at', 'velocity')) thing.at.x += thing.velocity.x * 0.016; };
  for (let k = 0; k < 30; k += 1) step();
  const loop = Math.min(...[1, 2, 3, 4, 5].map(() => time_('move', step)));
  let count = 0;
  time_('changed', () => { for (const _ of changedAt(moved, 'at')) count += 1; });
  assert.equal(count, 20000);
  time_('drain', () => memory.drain(() => {}));
  time_('destroy', () => { for (const thing of havingAt(all, 'at')) destroy(thing); });
  assert.ok(loop < 20, `moving 20000 things took ${loop} ms`);
});

test('a step that awaits is not entered again until what it waits for has come', async () => {
  const gates = [], wait = () => new Promise((ok, no) => gates.push({ ok, no })), errors = [];
  let seen = 0;
  await begin({ tools: [{ path: 'slow.js' }] }, solo(), null, { still() {}, beat() {}, settle: () => true, fault: (error) => errors.push(error.message) });
  world.module('slow.js', { step: async () => { seen += 1; await wait(); } }, { game: true });
  tick();
  tick();
  tick();
  assert.equal(seen, 1);
  gates.shift().ok();
  await new Promise((ok) => setImmediate(ok));
  tick();
  assert.equal(seen, 2);
  gates.shift().no(new Error('broke'));
  await new Promise((ok) => setImmediate(ok));
  tick();
  assert.equal(seen, 3);
  assert.deepEqual(errors, ['broke']);
});

test('a thing with a camera says which way it looks, and a thing with a place and no turn has one', async () => {
  await begin({ properties: { ...properties(), camera: facts('f32', { path: 'camera.js' }) } });
  const eye = spawnAt(here(), { camera: 1, at: [1, 0, 0, 0] });
  assert.deepEqual([...eye.rotation], [0, 0, 0]);
  assert.deepEqual([eye.forward.x, eye.forward.y, eye.forward.z].map((v) => v || 0), [0, 0, -1]);
  eye.rotation.y = Math.PI / 2;
  assert.ok(Math.abs(eye.forward.x + 1) < 1e-6 && Math.abs(eye.forward.z) < 1e-6);
  assert.ok(Math.abs(eye.right.z + 1) < 1e-6 && Math.abs(eye.up.y - 1) < 1e-6);
  const stone = spawnAt(here(), { at: [1, 0, 0, 0] });
  assert.equal(stone.forward, undefined);
});
