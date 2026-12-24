'use strict';

const assert = require('node:assert/strict');
const os = require('node:os');
const { test } = require('node:test');
const { alignSamples, partOf, readProfile, sumGarbage, sumGraphics, sumMainThread, sumPictures } = require('./spawn-speed-sums.cjs');
const { isNoisy, speedDocument, speedLine } = require('./spawn-speed-table.cjs');

const HERE = 'http://127.0.0.1:1/';
const frame = (functionName, path = '', lineNumber = 9) => ({ functionName, url: path && HERE + path, lineNumber });

const profile = () => {
  const nodes = [
    { id: 1, callFrame: frame('(root)'), children: [2, 3, 4, 5, 6] },
    { id: 2, callFrame: frame('(idle)') },
    { id: 3, callFrame: frame('(garbage collector)') },
    { id: 4, callFrame: frame('speedMarkSpin') },
    { id: 5, callFrame: frame('tick', 'spawn/core/start.mjs'), children: [7, 8] },
    { id: 6, callFrame: frame('frame', 'spawn/draw/frame.mjs'), children: [10] },
    { id: 7, callFrame: frame('step', 'game/world/yard.js'), children: [11] },
    { id: 8, callFrame: frame('yard_step', 'spawn/engine/spawn.js'), children: [9] },
    { id: 9, callFrame: frame('wasm-function[7]', 'spawn/engine/spawn_bg.wasm') },
    { id: 10, callFrame: frame('draw_see', 'spawn/engine/spawn.js') },
    { id: 11, callFrame: frame('sort') },
  ];
  const samples = [4, 4, 7, 9, 10, 2, 3, 11, 2], deltas = [0, 10000, 10000, 2000, 3000, 4000, 1000, 5000, 2000];
  return { nodes, startTime: 5e6, endTime: 6e6, samples, timeDeltas: deltas };
};

test('a file of the page names the part that pays for it', () => {
  assert.equal(partOf(HERE + 'game/world/yard.js'), 'game');
  assert.equal(partOf(HERE + 'spawn/draw/frame.mjs'), 'draw/frame.mjs');
  assert.equal(partOf(HERE + 'spawn6/draw/fx.mjs'), 'draw/6 fx.mjs');
  assert.equal(partOf(HERE + 'spawn6/world/life.mjs'), 'core');
  assert.equal(partOf(HERE + 'spawn6/net/index.mjs'), 'net');
  assert.equal(partOf('https://a.example/'), null);
});

test('the main thread is split by who pays, and a tick is timed by the frame it ran in', () => {
  const samples = alignSamples(readProfile(profile(), ({ functionName }) => functionName), 100), at = 120;
  assert.equal(samples[0].at, 100);
  const main = sumMainThread(samples, { from: at, to: at + 1000, turns: [[at, 9, 1 / 60], [at + 9, 12, 1 / 60]] }, (file) => file === 'yard.js');
  assert.deepEqual(main.parts, { gc: 5, game: 4, 'draw wasm': 4, 'physics wasm': 3 });
  assert.deepEqual(main.gameFiles, { 'game yard.js': 4 });
  assert.equal(main.tick.count, 2);
  assert.ok(main.top.some(([name]) => name.startsWith('sort < step yard.js:10')));
});

test('a late picture is given its cause', () => {
  const at = (from, more) => ({ from: 0, to: 1000, presents: [0, 16, 100, 116], turns: [[0, 5, 0, 0, 0], [16, 5, 0, 0, 0], ...from], programs: [], tasks: [], ...more });
  assert.equal(sumPictures(at([[99, 5, 0, 0, 0]])).causes['off the main thread'], 1);
  assert.equal(sumPictures(at([[30, 65, 0, 0, 0]], { tasks: [[30, 65]] })).causes['main thread'], 1);
  assert.equal(sumPictures(at([[30, 65, 0, 0, 9e6]], { tasks: [[30, 65]] })).causes.upload, 1);
  assert.equal(sumPictures(at([], { programs: [[20, 50, 'createRenderPipeline']] })).causes['a program made'], 1);
  const { p50, worst, over33, over50 } = sumPictures(at([]));
  assert.deepEqual([p50, worst, over33, over50], [16, 84, 1, 1]);
});

test('graphics time is told per timed frame and pass, by the program that draws most', () => {
  const pass = (ms) => ({ kind: 'render', target: '9x9 rgba8unorm', ms, draws: 2, indirect: 1, triangles: 30, instances: 2, dispatches: 0, programs: { a: [1, 10], b: [1, 20] } });
  const got = sumGraphics([{ isTimed: true, passes: [pass(1), pass(2)] }, { isTimed: true, passes: [pass(3)] }, { isTimed: false, passes: [pass(null)] }], { b: 'the ground' });
  assert.equal(got.msPerFrame, 3);
  assert.equal(got.timedFrames, 2);
  assert.equal(got.byPass[0].name, 'render 9x9 rgba8unorm: the ground');
  assert.equal(got.draws, 3);
});

test('garbage is what the heap grew, not what it fell', () => {
  const got = sumGarbage({ from: 0, to: 1000, turns: [[0, 0, 0, 0], [0, 0, 0, 1024e3], [0, 0, 0, 0], [0, 0, 0, 1024e3]] });
  assert.deepEqual(got, { kbPerSecond: 2000, collections: 1 });
});

const speed = (gpu, load, p99) => ({ game: 'one', gpu, host: { loadBefore: load, loadAfter: load }, load: { wholeMs: 1, gzipMb: 2, wasmMs: 3 }, warm: { wholeMs: 4 }, pictures: { p50: 5, p99, worst: 7, over33: 8, over50: 9, causes: {} }, main: { busyMsPerSecond: 10, tick: { p50: 1, p99: 2 }, parts: { game: 3, 'draw/a.mjs': 1, 'draw/b.mjs': 2 }, pictures: { causes: { upload: 2 } } }, graphics: { msPerFrame: null }, garbage: { kbPerSecond: 1 }, memory: {} });

test('before and after stand side by side only for one graphics card and a quiet host', () => {
  const quiet = speedDocument([speed('amd', 0, 20)], new Map([['one', speed('amd', 0, 30)]]));
  assert.match(quiet, /30 → 20/);
  assert.match(quiet, /\| 3 → 3 \|/);
  const busy = os.cpus().length;
  assert.equal(isNoisy(speed('amd', busy, 1)), true);
  assert.match(speedDocument([speed('amd', busy, 20)], new Map([['one', speed('amd', 0, 30)]])), /not compared: this run had a busy host/);
  assert.throws(() => speedDocument([speed('amd', 0, 20)], new Map([['one', speed('nvidia', 0, 30)]])), /not compared/);
  assert.match(speedLine(speed('amd', 0, 20)), /GPU not known ms/);
});

test('a game measured with stand-ins is marked as too low and never set against one with its own files', () => {
  const lacking = { ...speed('amd', 0, 20), standIns: 13 }, whole = { ...speed('amd', 0, 30), standIns: 0 };
  assert.match(speedDocument([lacking]), /\| one \(13 stand-ins, too low\) \|/);
  assert.match(speedDocument([whole], new Map([['one', lacking]])), /not compared: the earlier run had 13 stand-ins and this one 0/);
  assert.doesNotMatch(speedDocument([whole]), /too low/);
  assert.match(speedLine(lacking), /WITH 13 STAND-INS, TOO LOW/);
});
