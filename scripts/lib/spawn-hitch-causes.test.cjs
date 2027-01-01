'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { categoryOf, hitchesOf, markedAt, samplesOf, tableOf } = require('./spawn-hitch-causes.cjs');

const frame = (name, url = '') => ({ name, url });

test('a stack is named by its most telling frame', () => {
  assert.equal(categoryOf([frame('scan', 'http://h/spawn/draw/once.mjs'), frame('tick', 'http://h/spawn/core/start.mjs')]), 'shader work on the main thread');
  assert.equal(categoryOf([frame('build', 'http://h/game/world/rock.js'), frame('fill', 'http://h/spawn/draw/meshes.mjs')]), 'mesh build');
  assert.equal(categoryOf([frame('step', 'http://h/game/world/rock.js'), frame('tick', 'http://h/spawn/core/start.mjs')]), 'game scripts');
  assert.equal(categoryOf([frame('(garbage collector)')]), 'garbage collection');
  assert.equal(categoryOf([frame('createRenderPipeline')]), 'shader work on the main thread');
});

test('profile samples are placed on the page clock', () => {
  const profile = { startTime: 5000000, nodes: [{ id: 1, callFrame: { functionName: '(root)', url: '', lineNumber: -1 }, children: [2, 3] }, { id: 2, callFrame: { functionName: 'hitchMarkSpin', url: '', lineNumber: 0 } }, { id: 3, callFrame: { functionName: 'step', url: 'http://h/game/a.js', lineNumber: 4 } }], samples: [2, 3], timeDeltas: [1000, 2000] };
  assert.equal(markedAt(profile), 5001);
  const samples = samplesOf(profile, 4901);
  assert.deepEqual(samples.map((one) => [one.at, one.category]), [[100, 'other script'], [102, 'game scripts']]);
});

test('a long frame is counted with its cause and a short one is not', () => {
  const samples = Array.from({ length: 100 }, (_, i) => ({ at: 32 + i, ms: 1, category: 'game scripts', label: 'step' }));
  const presents = [0, 16, 32, 132, 148, 248, 264];
  const gpu = [{ kind: 'pipeline', at: 150, end: 240, ms: 1, bytes: 0 }];
  const { found, frames } = hitchesOf({ presents, rafs: [], gpu, samples, phase: 'walk' });
  assert.equal(frames, 6);
  assert.deepEqual(found.map((one) => one.cause), ['game scripts', 'main thread idle while pipelines build']);
  assert.deepEqual(tableOf(found).map((row) => row.count), [1, 1]);
});
