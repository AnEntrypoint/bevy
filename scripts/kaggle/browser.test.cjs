'use strict';
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const { test } = require('node:test');
const { EnvironmentFault, flat, openBrowser, waitForAdapter, watchPages } = require('./browser.cjs');

const T4 = { name: 'nvidia turing', software: false };
const NONE = { missing: 'requestAdapter gives null' };
const answers = (...list) => {
  let asked = 0;
  return async () => list[Math.min(asked++, list.length - 1)];
};
const quick = { withinMs: 40, rest: () => new Promise((done) => setTimeout(done, 5)), state: async () => 'devices none' };

class FakePage extends EventEmitter {
  constructor(state) {
    super();
    this.state = state;
    this.closed = false;
  }
  async evaluate() { return this.state; }
  async close() { this.closed = true; }
}
const openPage = async (state) => {
  const context = { newPage: async () => new FakePage(state) };
  const pages = watchPages(context, { name: 'nvidia turing', attempts: 2 });
  return { pages, page: await context.newPage() };
};

test('the first null after a launch is asked again in the same browser', async () => {
  const adapter = await waitForAdapter({}, { ...quick, ask: answers(NONE, NONE, T4) });
  assert.equal(adapter.name, 'nvidia turing');
  assert.equal(adapter.attempts, 3);
});

test('a machine without an adapter is an environment fault that says what was seen', async () => {
  await assert.rejects(waitForAdapter({}, { ...quick, ask: answers(NONE) }), (error) => error instanceof EnvironmentFault && /requestAdapter gives null; devices none/.test(error.message));
});

test('a software adapter is not taken for the GPU', async () => {
  await assert.rejects(waitForAdapter({}, { ...quick, ask: answers({ name: 'google swiftshader', software: false }) }), /only the software adapter google swiftshader/);
  await assert.rejects(waitForAdapter({}, { ...quick, ask: answers({ name: 'other', software: true }) }), EnvironmentFault);
});

test('a browser that never gives an adapter is closed and started once more', async () => {
  const closed = [];
  let launched = 0;
  const launch = async () => {
    const id = ++launched;
    return { id, close: async () => closed.push(id) };
  };
  const { browser } = await openBrowser(launch, { ...quick, ask: async (asked) => (asked.id === 2 ? T4 : NONE) });
  assert.equal(browser.id, 2);
  assert.deepEqual(closed, [1]);
});

test('a browser that does not start is an environment fault', async () => {
  await assert.rejects(openBrowser(async () => { throw new Error('no such file'); }, quick), (error) => error instanceof EnvironmentFault && /no such file/.test(error.message));
});

test('an unready page tells its blocker, adapter, failed requests and console after it closed', async () => {
  const { pages, page } = await openPage({ ready: false, blocker: 'wasm boot failed', detail: 'wasm boot failed: HTTP 404', status: 'blocked', panic: null });
  page.emit('console', { type: () => 'error', text: () => 'boot stopped' });
  page.emit('response', { status: () => 404, url: () => 'http://127.0.0.1/web/scan/planet-trees.bin' });
  page.emit('response', { status: () => 404, url: () => 'http://127.0.0.1/web/scan/status.json?t=1' });
  await page.close();
  pages.stop();
  const why = pages.why();
  assert.ok(page.closed);
  for (const part of ['wasm boot failed: HTTP 404', 'nvidia turing', '404 http://127.0.0.1/web/scan/planet-trees.bin', 'boot stopped']) assert.ok(why.includes(part), part + ' is missing in ' + why);
  assert.ok(!why.includes('status.json'));
});

test('a page that loses the adapter is an environment fault, any other blocker is not', async () => {
  const lost = await openPage({ ready: false, blocker: 'no WebGPU adapter', detail: null, status: null, panic: null });
  await assert.rejects(lost.pages.adapterLost, EnvironmentFault);
  const broken = await openPage({ ready: false, blocker: 'wasm panic', detail: null, status: null, panic: 'panicked at x' });
  const first = await Promise.race([broken.pages.adapterLost.catch(() => 'fault'), new Promise((done) => setTimeout(done, 1500, 'still judged'))]);
  broken.pages.stop();
  assert.equal(first, 'still judged');
});

test('a reason never reads as a verdict or as JSON', () => {
  assert.equal(flat('x FAIL y\n PASS {"a":1}', 100), 'x fail y pass ("a":1)');
});
