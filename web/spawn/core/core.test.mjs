import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { test } from 'node:test';
import { engine } from './engine.mjs';
import * as memory from './memory.mjs';
import { plain, SIDE } from './plain.mjs';
import { adds, law, run, site } from './run.mjs';
import { lay, fill, tick, frame } from './start.mjs';
import * as world from './world.mjs';

const { changedAt, crossedAt, destroy, drop, goneAt, havingAt, intersectingAt, nearAt, spawnAt, time, typedAt, within, worldPosition } = world;

const PROPERTIES = {
  at: 'position', size: { is: 'vec3f', starts: [1, 1, 1] }, rotation: 'rotation', color: 'color', velocity: 'vec3f', player: 'player', text: 'text', ends: 'time', parted: 'bool',
  'bone/rest': { x: 'f32', y: 'f32', z: 'f32' }, 'sight/from': { space: 'u32', by: 'vec3f', rest: 'vec3f', turn: 'f32' },
  'way/walks': { to: 'position', after: 'thing', pace: { is: 'f32', min: 0, max: 5, starts: 2 }, steps: 'u8', signed: 'i16', kind: ['slow', 'fast'], legs: 'f32[4]', stops: 'thing[]', names: 'text[]', since: 'since29', turn: 'quat', spots: 'vec3f[2]' },
  way: { on: 'bool' },
  steer: { move: 'stick', jump: 'button', power: 'range' },
  mine: 'f32', tally: 'i32', wide: 'f32[2000]',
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
  ...(name === 'way/walks' ? { requires: ['velocity'], starts: { steps: 3, legs: [1, 2] } } : {}),
  ...(name === 'steer' ? { starts: { move: ['KeyA', 'KeyD', 'KeyS', 'KeyW'], jump: 'Space', power: [5, 1, 9] } } : {}),
})]));

const solo = () => ({ runs: () => 1, before() {}, after() {}, grow() {} });

async function begin(game = {}, net = solo()) {
  await lay({ name: 'test', tools: [], parts: {}, properties: properties(), types: TYPES, blocks: [], places: {}, media: {}, order: [], load: {}, ...game }, { net });
  await fill();
  run.rule = 1;
}

let line = 0;
const here = () => site('t.js', (line += 1), line);
const list = (of) => [...of];

test('every kind of field keeps what is written, clamped to its type', async () => {
  await begin();
  const s = here();
  const other = spawnAt(s, {});
  const t = spawnAt(s, { at: [2, 1, -9, 100000.25], 'way/walks': { after: other, stops: [other, other], names: ['a', 'b'], to: [1, 2, 3, 4] } });
  assert.equal(t.way, undefined);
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
  assert.equal(t.note, 4);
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
  assert.equal(nothing.way?.walks?.pace ?? nothing['way/walks'].pace, 2);
  destroy(t);
  assert.equal(t.tally, 1);
  assert.equal(havingAt(here(), 'tally').length, 1);
  t.at.y += law(2);
  assert.equal(t.at.y, 5);
  assert.deepEqual(calls.shift(), ['lawed', memory.byName.get('at').id, t.valueOf(), 3]);
  run.rule = 2;
  t.tally += adds(3);
  assert.deepEqual(calls.shift(), ['added', memory.byName.get('tally').id, t.valueOf(), 0, 3]);
  t.tally = 8;
  assert.deepEqual(calls.shift(), ['claim', t.valueOf()]);
  const seen = [];
  memory.drain((kind, id, row) => seen.push([kind, kind === 0 ? memory.props[id].name : id, row]));
  assert.ok(seen.some(([kind, name]) => kind === 0 && name === 'tally'));
  t.at.y += law(1);
  const after = [];
  memory.drain((...a) => after.push(a));
  assert.deepEqual(after, []);
  const own = spawnAt(here(), { mine: 1 });
  assert.equal(memory.rowOfThing(own), -1);
  assert.equal(memory.rowOfThing(t), t.valueOf());
});

test('blocks, tools, steps and the clock', async () => {
  const order = [];
  const step = function step(t, dt) { order.push(['each', t.valueOf(), dt]); };
  const load = {
    'walker.js': async () => { run.rule = 3; world.module('walker.js', { step(dt) { order.push(['tool', dt]); } }, {}); },
    'tally.js': async () => { world.module('tally.js', { step, schema: 'i32' }, {}); },
  };
  await begin({ tools: [{ path: 'walker.js' }], order: ['walker.js', 'tally.js'], load, blocks: [{ file: 'a.yml', name: 'one', line: 1, props: { tally: 2, 'way/walks': { after: 'two' } } }, { file: 'a.yml', name: 'two', line: 2, props: { at: ['one', 1, 2, 3] } }] });
  tick();
  assert.deepEqual(order.map(([name]) => name), ['each', 'tool']);
  assert.ok(Math.abs(time.now - 1 / 60) < 1e-9);
  const [one] = list(havingAt(here(), 'tally'));
  assert.equal(one['way/walks'].after.at.parent, one);
  memory.restart(() => false);
  const [again] = list(havingAt(here(), 'tally'));
  assert.equal(again, one);
  assert.equal(again.tally, 2);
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
  assert.equal(memory.hiddenRow[t.valueOf()], 1);
  assert.equal(world.groupOf(copy), 0);
  destroy(copy);
  assert.equal(memory.hiddenRow[t.valueOf()], 0);
});

test('lists in memory hold what the loops hold', async () => {
  await begin();
  const s = here();
  const t = spawnAt(s, { 'way/walks': { stops: [], names: [] } });
  for (let k = 0; k < 9; k += 1) t['way/walks'].stops.push(spawnAt(s, {}));
  frame(1);
  const prop = memory.byName.get('way/walks');
  const leaf = prop.leaves.find((one) => one.name === 'stops');
  const at = memory.address(prop.id, t.valueOf()) + leaf.offset;
  assert.equal(memory.views.u[at], 9);
  assert.equal(memory.views.u[memory.views.u[at + 1] + 8], memory.handleOf(t['way/walks'].stops[8].valueOf()));
  assert.equal(memory.listOf(at).length, 9);
});

const NAMES = [
  'at_word_', 'at', 'at_x', 'at_y', 'at_z', 'at_space', 'at_parent', 'at_cell', 'at_spot', 'rotation_word_', 'rotation', 'rotation_y', 'rotation_quat', 'size_word_', 'size', 'size_y', 'color_word_', 'color_l', 'bone_rest_word_',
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
