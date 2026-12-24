import test from 'node:test';
import assert from 'node:assert/strict';
import { ruleOf, makeUtilities } from './utilities.mjs';
import { busOf, choose, cutOf, headOf, loudAt, musicPlan, nearOf, pathThrough, bend, placeIn } from './audio-plan.mjs';
import { fillPanel, readPanel } from './panels.mjs';
import { mediaIn } from './hud.mjs';
import { factsOf } from './tags.mjs';
import { makeKept } from './kept.mjs';
import { compile } from '../builtin/vibe.mjs';

test('utility classes become css once each', () => {
  const its = makeUtilities();
  assert.equal(its.learn('<div class="flex p-4 bg-red-500/50 hover:text-white w-[37px]">'), true);
  assert.equal(its.learn('<div class="flex">'), false);
  const text = its.text();
  for (const part of ['display:flex', 'padding:1rem', '37px', ':hover']) assert.ok(text.includes(part), part);
  assert.ok(!ruleOf('no-such-class'));
});
test('a late joiner hears a clip where it stands now', () => {
  assert.equal(headOf({ time: 2, timeAt: 1000, pitch: 2 }, 4000), 8);
  assert.equal(headOf({ time: 2, timeAt: 1000, paused: true }, 4000), 2);
  const loop = { loop: true, loopStart: 4, loopEnd: 6 }, cut = cutOf(loop, 10);
  assert.deepEqual(cut, { last: 10, start: 4, stop: 6 });
  assert.equal(placeIn(3, loop, cut), 3);
  assert.equal(placeIn(9, loop, cut), 5);
  assert.equal(placeIn(11, {}, cutOf({}, 10)), null);
});
test('a sound is full near by and silent at its reach', () => {
  assert.equal(loudAt(1, 2, 10), 1);
  assert.equal(loudAt(6, 2, 10), 0.5);
  assert.equal(loudAt(11, 2, 10), 0);
  assert.deepEqual([nearOf(undefined, 6), nearOf(undefined, 12), nearOf(undefined, 60), nearOf(2, 60)], [3, 4, 10, 2]);
});
test('buses by name, music by layer and by player', () => {
  assert.equal(busOf('cdn/music-night-1a2b.mp3'), 'Music');
  assert.equal(busOf('cdn/hit.mp3'), 'SFX');
  assert.equal(busOf('cdn/hit.mp3', 'UI'), 'UI');
  const world = { layers: { main: { ref: 'a' }, drums: { ref: 'b' } } };
  assert.deepEqual(Object.keys(musicPlan(world)), ['main', 'drums']);
  assert.deepEqual(Object.keys(musicPlan(world, { music: 'c' })), ['drums', '@music']);
});
test('the loudest and most wanted voices are kept', () => {
  const voices = [{ loud: 0.1, born: 1 }, { loud: 0.9, born: 2 }, { loud: 0.05, born: 3, priority: 5 }];
  assert.equal(choose(voices, 2), 2);
  assert.deepEqual(voices.map((voice) => voice.born), [3, 2, 1]);
});
test('a panel fills its fields, filters and flags and escapes what a player typed', () => {
  const panel = readPanel('<b id="buy" disabled="{{ state.sold }}">{{ state.price | fixed 2 }} {{ state.name | upper }}</b>');
  assert.deepEqual(panel.reads, ['state.sold', 'state.price', 'state.name']);
  assert.equal(fillPanel(panel, { state: { sold: false, price: 3, name: '<i>' } }), '<b id="buy">3.00 &lt;I&gt;</b>');
  assert.equal(fillPanel(panel, { state: { sold: true, price: 3, name: 'x' } }), '<b id="buy" disabled="">3.00 X</b>');
  assert.throws(() => readPanel('{{ state.a | shout }}'), /no filter "shout"/);
});
test('files of the game are named by their address on the site', () => {
  const media = (ref) => 'game/media/' + ref.replace(/^\/?cdn\//, '');
  assert.equal(mediaIn('<img src="cdn/a.png"><i style="background:url(/cdn/b.png)">', media), '<img src="game/media/a.png"><i style="background:url(game/media/b.png)">');
});
test('a name tag gets escaped facts', () => {
  const facts = factsOf({ id: 'player/1', data: { displayName: '<b>Al' } }, { distance: 90, few: false, earshot: 40, hot: false });
  assert.equal(facts.name, '&lt;b&gt;Al');
  assert.equal(facts.earshot, false);
  assert.equal(facts.depth, 1);
});
test('a player is kept once a second, a second tab apart and a third without a seat not at all', async () => {
  const local = new Map(), writes = [];
  let due = null, clock = 0, seat = 0;
  const kept = makeKept({ id: 'g', seat: () => seat, tell: assert.fail, now: () => clock, later: (run) => { due = run; return 1; }, stop() {}, local: { getItem: (key) => local.get(key) ?? null, setItem: (key, value) => { writes.push(key); local.set(key, value); }, removeItem: (key) => local.delete(key) }, large: { read: async () => undefined, write: async () => {} } });
  kept.write({ a: 1 }); kept.write({ a: 2 });
  due();
  assert.deepEqual(writes, ['spawn6:g:player']);
  assert.deepEqual(await kept.read(), { state: { a: 2 } });
  seat = 1;
  assert.equal(await kept.read(), null);
  seat = null;
  kept.write({ a: 3 });
  kept.flush();
  assert.equal(writes.length, 1);
});
test('a vibe pattern gives its events by cycle', async () => {
  const { note } = await import('../builtin/vibe.mjs');
  const its = compile({ pattern: () => note('c4 e4') }, {}, { bpm: 120 }), events = its.events(0, 1);
  assert.equal(its.cps, 0.5);
  assert.deepEqual(events.map((event) => [event.at, event.value.note]), [[0, 60], [0.5, 64]]);
});
test('a sound behind a door is heard from the door, as far off as its whole way', () => {
  const door = { at: [3, 0, 0], exit: [100, 0, 0] }, ear = [0, 0, 0], out = [104, 3, 0];
  assert.equal(pathThrough(door, ear, out), 8);
  bend(door, ear, out);
  assert.deepEqual(out, [8, 0, 0]);
  const at = [100, 0, 2];
  bend({ at: [0, 0, 0], exit: [100, 0, 0] }, ear, at);
  assert.deepEqual(at, [0, 0, -2]);
});
