'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { test } = require('node:test');
const vm = require('node:vm');
const { askedInPage, factsOf6, factsOf7, sumDraws } = require('./spawn-asked-page.cjs');
const { isComplete, judgeAsked, standInsOf } = require('./spawn-asked.cjs');

const LEGS = 'legs.js', SHEET = 'media/sheet.png', at = (z, more) => ({ at: [1, 0, 0, z, 0, 0, 0], size: { x: 1, y: 1, z: 1 }, ...more });
const drawn = (words, instances, seen) => ({ words: [words], instances, seen, isSeen: seen > 0 });

function page7({ things, draws, part: more = {}, form: formMore = {}, unit: unitMore = {}, picture: pictureMore = {} }) {
  const prop = {}, form = { reach: [0.5, 0.5, 0.5], levels: [{ count: 36, placed: [] }], path: null, ...formMore }, rows = new Map(things.map((_, k) => [k + 1, form]));
  const part = { path: LEGS, id: 1, e: {}, prop, property: 'leg', kind: 'each', isHidden: false, isBool: false, one: null, rows, ...more };
  const unit = { p: { entry: 'fragment', label: 'main', targets: ['colour'] }, part: { path: LEGS }, pick: false, lost: '', now: { program: { wgsl: 'legs' }, reads: ['sheet'] }, isReady: true, ...unitMore };
  const main = { at: { space: 1, x: 0, y: 0, z: 0 }, fov: 1, see: new Float64Array([1, 0, 0, 0, 0, 0, 1, 500, 0, -1, 0, 0, 1, 0]) };
  const kit = {
    frame: { live: { main } }, units: { units: new Set([unit]), entryOf: () => (more.isIdle ? null : [1]) }, meshes: { parts: new Map([[LEGS, part]]) }, models: { models: new Map([['lost.glb', { is: false }]]) },
    textures: { textures: new Map([['colour', { said: {} }], ['sheet', { path: LEGS, said: { source: 'sheet.png' }, ...pictureMore }]]), formatOf: () => 'rgba8unorm' }, desk: { desk: { owed: 0 }, joinPath: (from, to) => to },
    memory: { eachRow: (_, visit) => things.forEach((_, k) => visit(k + 1)), thingAt: (row) => things[row - 1], hiddenRow: things.reduce((all, thing, k) => ({ ...all, [k + 1]: thing.isHidden }), {}), open: (thing) => thing.is, keyOf: () => 'leg', worldPlace: (row, out) => { out.set(things[row - 1].at); return true; } },
    site: { site: { media: { 'sheet.png': SHEET } }, placeOf: (name) => ({ name }) }, mend: { mend: (words) => words },
  };
  return factsOf7(kit, draws, 4, sumDraws);
}

const legs = Array.from({ length: 28 }, () => at(5)), standIns = [{ at: SHEET, name: 'sheet.png' }];

test('legs cut from a stand-in are named with how many leave nothing, and fail a complete site', () => {
  const facts = page7({ things: legs, draws: [drawn('legs', 28, 4)] });
  assert.deepEqual([facts[0].asked, facts[0].instances, facts[0].seen], [28, 28, 4]);
  const whole = judgeAsked(facts, { standIns, isComplete: true });
  assert.equal(whole.is, false);
  assert.match(whole.said, /legs\.js shows a stand-in of sheet\.png, and 24 of its 28 leave no pixel/);
  const offline = judgeAsked(facts, { standIns, isComplete: false });
  assert.equal(offline.is, true);
  assert.match(offline.standIns, /1 files .* stand-ins.*too low.*24 of its 28/);
  assert.doesNotMatch(offline.standIns, /\n/);
});

test('the same legs with their own picture pass', () => {
  const judged = judgeAsked(page7({ things: legs, draws: [drawn('legs', 28, 28)] }), { isComplete: true });
  assert.deepEqual([judged.is, judged.standIns, judged.empty], [true, '', '']);
});

test('a part asked for that no draw shows is named', () => {
  const says = (given) => judgeAsked(page7({ things: legs, draws: [], ...given })).said;
  assert.match(says({}), /legs\.js: it reaches no draw/);
  assert.match(says({ unit: { lost: 'key', now: null, isReady: false } }), /was refused/);
  assert.match(says({ unit: { part: { path: 'other.js' } } }), /no pass draws it/);
  assert.match(says({ form: { levels: [null] } }), /its mesh was never made/);
  assert.match(says({ part: { e: { model: 'lost.glb' } }, form: { path: 'lost.glb' } }), /its model did not come/);
  assert.match(says({ picture: { isLost: true } }), /its picture sheet did not come/);
  assert.match(says({ things: [at(NaN)] }), /its place, turn or size is no number \(leg\)/);
  assert.match(says({ things: [at(5, { size: { x: Infinity, y: 1, z: 1 } })] }), /no number/);
});

test('what is hidden, off, far, behind, elsewhere, without size or empty does not fail', () => {
  const passes = (given) => { const judged = judgeAsked(page7({ things: legs, draws: [], ...given })); assert.equal(judged.is, true, judged.said); };
  passes({ things: [at(5, { isHidden: true })] });
  passes({ things: [at(5, { is: false })], part: { isBool: true } });
  passes({ things: [at(4000)] });
  passes({ things: [at(-5)] });
  passes({ things: [at(5, { at: [2, 0, 0, 5, 0, 0, 0] })] });
  passes({ things: [at(5, { size: { x: 0, y: 0, z: 0 } })] });
  passes({ part: { isHidden: true } });
  passes({ form: { levels: [{ count: 0, placed: [] }] } });
  passes({ part: { isIdle: true } });
  passes({ unit: { p: { entry: 'castShadow', label: 'shadow', targets: [] } } });
});

function page6({ blocks, draws, entry = {}, count = 36 }) {
  const rows = new Float32Array(20 * blocks.length);
  blocks.forEach(({ matrix = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0] }, k) => rows.set(matrix, 20 * k));
  const its = { place: 'yard', look: { kind: { where: 'yard/leg' } }, mesh: { levels: [{ parts: [{ count }] }] }, entries: { mainfalse: { entry: { program: { ready: true, lost: null, words: 'legs' }, ...entry } } } };
  const things = { HIDDEN: 2, UNSEEN: 16, ordered: [its], rows: { data: rows }, eachBlock: (_, visit) => blocks.forEach((block, k) => visit({ flags: 0, layers: 1, first: k, count: 1, ball: new Float32Array([0, 0, 5, 1]), near: 0, far: 100, ...block })) };
  return factsOf6({ things, view: { main: { place: 'yard', layers: 1, eye: [0, 0, 0], small: 0.002, planes: [0, 0, 1, 0] } }, counts: { owed: 0 } }, draws, sumDraws);
}

test('a sixth generation game is judged by the same rules', () => {
  const says = (given) => judgeAsked(page6({ blocks: [{}, {}], draws: [], ...given }));
  assert.match(says({}).said, /yard\/leg: it reaches no draw/);
  assert.match(says({ entry: { program: { ready: false, lost: 'refused', words: 'legs' } } }).said, /refused/);
  assert.match(says({ blocks: [{ matrix: Array(12).fill(NaN) }] }).said, /its matrix is no number/);
  assert.match(says({ draws: [drawn('legs', 2, 1)] }).empty, /yard\/leg: 1 of 2/);
  for (const given of [{ draws: [drawn('legs', 2, 2)] }, { blocks: [{ flags: 2 }] }, { blocks: [{ flags: 16 }] }, { blocks: [{ layers: 2 }] }, { blocks: [{ far: 2 }] }, { blocks: [{ matrix: Array(12).fill(0) }] }, { blocks: [{ ball: [0, 0, -5, 1] }] }, { count: 0 }]) assert.equal(says(given).is, true, JSON.stringify(given));
});

test('stand-ins are read from the list of the site, by its word or by their size', (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'asked-')), put = (name, text) => { fs.mkdirSync(path.dirname(path.join(root, name)), { recursive: true }); fs.writeFileSync(path.join(root, name), text); };
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const files = [{ names: ['a.png'], at: 'media/a.png', bytes: 9000 }, { names: ['b.png'], at: 'media/b.png', bytes: 3 }, { names: ['c.png'], at: 'media/c.png', bytes: 9 }];
  put('media/a.png', 'tiny'); put('media/b.png', 'own'); put('media/set.json', JSON.stringify({ maps: { basecolor: 'media/a.png' } }));
  put('media.json', JSON.stringify({ sets: ['media/set.json'], files })); put('game/site.mjs', 'export default { lasting: false, media };');
  assert.deepEqual(standInsOf(root).map((one) => one.at), ['media/a.png', 'media/set.json']);
  assert.equal(isComplete(root), false);
  put('media.json', JSON.stringify({ sets: [], files, standIns: ['media/c.png'] })); put('game/site.mjs', 'export default { lasting: true, media };');
  assert.deepEqual(standInsOf(root), [{ at: 'media/c.png', name: 'c.png' }]);
  assert.equal(isComplete(root), true);
  put('media.json', JSON.stringify({ sets: [], files, standIns: [] }));
  assert.deepEqual(standInsOf(root), []);
});

async function lookAtFake({ width = 960, height = 540, instances = 28, passes = 2, error = null } = {}) {
  const seen = { submits: 0, held: 0, most: 0, textures: 0, queries: new Set(), twice: 0, offsets: [] };
  class GPUTexture {
    constructor(said) { const [w, h] = said.size; Object.assign(this, { width: w, height: h, format: said.format, sampleCount: said.sampleCount ?? 1 }); this.bytes = w * h * this.sampleCount * 16; seen.textures += 1; seen.held += this.bytes; seen.most = Math.max(seen.most, seen.held); }
    createView() { return {}; }
    destroy() { seen.held -= this.bytes; }
  }
  class GPURenderPassEncoder {
    setPipeline() {} setBindGroup(...given) { seen.offsets.push(given[2]); } setVertexBuffer() {} setIndexBuffer() {} setViewport() {} setScissorRect() {} setBlendConstant() {} draw() {} drawIndexed() {} drawIndirect() {} drawIndexedIndirect() {} end() {}
    beginOcclusionQuery(at) { if (seen.queries.has(at)) seen.twice += 1; seen.queries.add(at); }
    endOcclusionQuery() {}
  }
  class GPUCommandEncoder { beginRenderPass() { return new GPURenderPassEncoder(); } resolveQuerySet() {} copyBufferToBuffer() {} finish() { return {}; } }
  class GPUQueue { submit() { seen.submits += 1; if (seen.submits > 500) throw new Error('it submits without end'); } }
  class GPUDevice {
    constructor() { this.queue = new GPUQueue(); }
    createShaderModule() { return {}; }
    createRenderPipeline() { return {}; }
    async createRenderPipelineAsync() { return {}; }
    createTexture(said) { return new GPUTexture(said); }
    createQuerySet() { return { destroy() {} }; }
    createCommandEncoder() { return new GPUCommandEncoder(); }
    pushErrorScope() {}
    async popErrorScope() { return error; }
    createBuffer({ size }) { return { destroy() {}, async mapAsync() {}, getMappedRange: () => new BigUint64Array(size / 8).fill(1n).buffer }; }
  }
  const ticks = [], page = vm.createContext({ GPUTexture, GPURenderPassEncoder, GPUCommandEncoder, GPUQueue, GPUDevice, GPUTextureUsage: {}, GPUBufferUsage: {}, GPUMapMode: {}, setTimeout, clearTimeout, requestAnimationFrame: (run) => ticks.push(run) });
  vm.runInContext('(' + String(askedInPage) + ')()', page);
  const device = new GPUDevice(), module = device.createShaderModule({ code: 'legs' }), flat = device.createRenderPipeline({ vertex: { module } }), deep = device.createRenderPipeline({ vertex: { module }, depthStencil: { depthCompare: 'greater' } });
  const colour = new GPUTexture({ size: [width, height], format: 'rgba16float' }).createView(), depth = new GPUTexture({ size: [width, height], format: 'depth32float' }).createView();
  const own = seen.held;
  let isOver = false, read = 0;
  const memory = new Proxy(new Uint32Array(100000).map((_, k) => k), { get: (its, key) => { read += typeof key === 'string' && /^\d+$/.test(key) ? 1 : 0; return its[key]; } });
  const looked = page.__askedDraws().finally(() => { isOver = true; });
  looked.catch(() => {});
  for (let frame = 0; frame < 100 && !isOver; frame += 1) {
    for (const run of ticks.splice(0)) run();
    const encoder = device.createCommandEncoder();
    for (let nth = 0; nth < passes; nth += 1) {
      const pass = encoder.beginRenderPass({ colorAttachments: [{ view: colour }], ...(nth ? {} : { depthStencilAttachment: { view: depth } }) });
      pass.setPipeline(nth ? flat : deep);
      pass.setBindGroup(0, {}, memory, 1000, 2);
      pass.draw(36, instances);
      pass.end();
    }
    device.queue.submit([encoder.finish()]);
    await new Promise(setImmediate);
  }
  seen.left = seen.held - own;
  seen.read = read;
  seen.most -= own;
  return { seen, looked };
}

test('the look at a frame does not look at itself and gives its memory back', async () => {
  const { seen, looked } = await lookAtFake({ passes: 6 }), draws = await looked;
  assert.equal(draws.length, 6);
  assert.ok(draws.every((draw) => draw.isSeen && draw.instances === 28 && draw.seen === 28));
  assert.equal(seen.queries.size, 6 * 29);
  assert.equal(seen.twice, 0);
  assert.equal(seen.textures, 4);
  assert.ok(seen.read < 200, seen.read + ' words read');
  assert.ok(seen.offsets.some((one) => Array.isArray(one) && one.join() === '1000,1001'));
  assert.equal(seen.left, 0);
});

test('a look that would need too much graphics memory says so and takes none', async () => {
  const { seen, looked } = await lookAtFake({ width: 8192, height: 8192 });
  await assert.rejects(looked, /more than 256 MB of graphics memory/);
  assert.equal(seen.left, 0);
  assert.equal(seen.most, 0);
});

test('a draw the device refuses to repeat is an error, not a part without pixels', async () => {
  const { seen, looked } = await lookAtFake({ error: { message: 'the depth formats differ' } });
  await assert.rejects(looked, /could not be repeated: the depth formats differ/);
  assert.equal(seen.left, 0);
});

test('a picture made by passes alone is said to have no parts, and its refused pass is named', () => {
  const none = { things: [], draws: [], part: { rows: new Map() } }, bare = judgeAsked(page7(none));
  assert.deepEqual([bare.is, bare.said], [true, 'no part is in view, so only the programs of the passes were judged']);
  const lost = judgeAsked(page7({ ...none, unit: { part: null, lost: 'key', now: null, isReady: false } }));
  assert.equal(lost.is, false);
  assert.match(lost.said, /the pass 'main': its program was refused/);
});
