#!/usr/bin/env node
'use strict';
const fs = require('fs');
const { HEADLESS_ARGS } = require('./lib/browser-window.cjs');
const path = require('path');
const { spawn } = require('child_process');

const root = path.join(__dirname, '..');
const gateSrc = fs.readFileSync(process.env.READER_GATE_SRC || path.join(__dirname, 'gate-session-run.cjs'), 'utf8');
const start = gateSrc.indexOf('function sleepSync(');
const end = gateSrc.indexOf('\nconst poll = ');
if (start < 0 || end < 0) {
  console.log('READER-CHECK-RESULT FAIL: reader helper not found in gate-session-run.cjs');
  process.exit(1);
}
const helper = gateSrc.slice(start, end)
  .split('const sent = exec(').join('const sent = await exec(')
  .split('String(lastRaw)').join('String(getLast())')
  .split('const chunk = exec(').join('const chunk = await exec(')
  .split('if (sent.startsWith(\'stored \')) fetchInspectorBody(').join('if (sent.startsWith(\'stored \')) await fetchInspectorBody(')
  .replace('function fetchInspectorBody(', 'async function fetchInspectorBody(')
  .replace('function readInspector(', 'async function readInspector(');
const fsMod = fs;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const sinkPort = Number(process.env.READER_SINK_PORT || 9534);
const sinkUrl = 'http://127.0.0.1:' + sinkPort + '/record';
fs.mkdirSync(path.join(root, 'target'), { recursive: true });
const recordsPath = path.join(root, 'target', 'reader-records.jsonl');
fs.rmSync(recordsPath, { force: true });
const sinkProc = spawn(process.execPath, [path.join(__dirname, 'inspector-sink.cjs'), String(sinkPort), recordsPath], { stdio: 'ignore' });
const httpPort = Number(process.env.READER_HTTP_PORT || 8731);
const cdpPort = Number(process.env.READER_CDP_PORT || 9731);
const chromium = process.env.CHROMIUM || '/data/cache/bin/chromium';
fs.mkdirSync(path.join(root, 'target'), { recursive: true });
const profile = fs.mkdtempSync(path.join(root, 'target', 'reader-check-'));
const server = spawn('python3', ['-m', 'http.server', String(httpPort), '--bind', '127.0.0.1'], { cwd: root, stdio: 'ignore' });
const browser = spawn(chromium, [...HEADLESS_ARGS, '--no-sandbox', '--disable-gpu', '--remote-debugging-port=' + cdpPort, '--user-data-dir=' + profile, 'about:blank'], { stdio: 'ignore' });
const cleanup = () => {
  try { browser.kill('SIGKILL'); } catch (_) {}
  try { sinkProc.kill('SIGKILL'); } catch (_) {}
  try { server.kill('SIGKILL'); } catch (_) {}
};
process.on('exit', cleanup);

let lastRaw = '';
const getLast = () => lastRaw;
let ws = null;
let nextId = 1;
const pending = new Map();
const send = (method, params = {}) => new Promise((resolve, reject) => {
  const id = nextId++;
  pending.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params }));
});
const evalInPage = async (expression) => {
  const reply = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (reply.exceptionDetails) {
    throw new Error((reply.exceptionDetails.exception && reply.exceptionDetails.exception.description) || reply.exceptionDetails.text);
  }
  return reply.result.value;
};
const exec = async (s, code) => {
  try {
    const value = await evalInPage('(async () => { const window = undefined; const state = { page: { evaluate: async (f, a) => (new Function("a", "return (" + f.toString() + ")(a);"))(a === undefined ? null : a) } }; ' + code + ' })()');
    lastRaw = String(value);
    if (typeof value === 'string' && value.startsWith('RESULT ')) return value.slice(7).trim();
    return 'RESULT_TIMEOUT';
  } catch (error) {
    lastRaw = 'THROWN: ' + String(error.message || error);
    return 'RESULT_TIMEOUT';
  }
};

const publisher = `(() => {
  const shown = ['FPS', 'DRAWS', 'SHADOW-MAP DRAWS', 'TRIANGLES', 'SHADOW TRIS', 'DISPATCHES'].map((name) => ({ name, group: name === 'FPS' ? 'strip' : 'metric', value: null, unit: '', max: 0, source: 'reader check publisher', reason: 'reader check: no wasm' }));
  shown.push({ name: 'GPU', group: 'bar', value: null, unit: 'ms', max: 16, source: 'reader check publisher', reason: 'reader check: no wasm' });
  let n = 0;
  setInterval(() => { n += 1; window.__BEVY_INSPECTOR_SNAPSHOT = JSON.stringify({ kind: 'bevy-diagnostics', source: 'DiagnosticsStore', time: n, plugins: [], shown, diagnostics: [], padding: 'x'.repeat(12000) }); }, 20);
  return true;
})()`;

const main = async () => {
  for (let i = 0; i < 60; i += 1) {
    try { await fetch('http://127.0.0.1:' + cdpPort + '/json/version'); break; } catch (_) { await sleep(300); }
  }
  const target = await (await fetch('http://127.0.0.1:' + cdpPort + '/json/new?http://127.0.0.1:' + httpPort + '/web/wasm-index.html?inspector=1', { method: 'PUT' })).json();
  ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  ws.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      const entry = pending.get(message.id);
      pending.delete(message.id);
      if (message.error) entry.reject(new Error(message.error.message)); else entry.resolve(message.result);
    }
  };
  await send('Runtime.enable');
  await sleep(2500);
  await evalInPage(publisher);
  await evalInPage('(() => { let stored = window.__gpuCallsSnapshot ?? null; const until = Date.now() + 2000; Object.defineProperty(window, "__gpuCallsSnapshot", { configurable: true, get: () => Date.now() < until ? { frames: 0, render: {}, compute: {}, gpuMs: {}, gpuTimingEnabled: false } : stored, set: (v) => { stored = v; } }); return true; })()');
  for (let i = 0; i < 60 && !fs.existsSync(recordsPath); i += 1) await sleep(100);
  const { readInspector, INSPECTOR_TABS } = new Function('fs', 'exec', 'getLast', helper + '; return { readInspector, INSPECTOR_TABS };')(fsMod, exec, getLast);
  const read = await readInspector(fsMod, null, sinkUrl, recordsPath);
  const results = [];
  if (read.error) {
    results.push({ tab: 'all', ok: false, error: read.error });
  } else {
    const e = read.entry;
    results.push({ tab: 'hook window', ok: e.hookWindow === true && e.hookFrames > 0 && e.waitedMs >= 1500, waitedMs: e.waitedMs, hookFrames: e.hookFrames });
    for (const t of INSPECTOR_TABS) {
      const rec = e.records.find((r) => r.tab === t);
      if (!rec) results.push({ tab: t, ok: false, error: 'missing' });
      else if (rec.error) results.push({ tab: t, ok: false, error: rec.error });
      else results.push({ tab: t, ok: rec.title === t && Array.isArray(rec.metrics) && rec.metrics.length > 0 && rec.gc && rec.gc.frames > 0, title: rec.title, metrics: rec.metrics.length });
    }
    results.push({ tab: 'record count', ok: e.records.length === INSPECTOR_TABS.length, records: e.records.length });
    results.push({ tab: 'startup', ok: e.startup && 'startup' in e.startup });
  }
  const failed = results.filter((r) => !r.ok);
  console.log('READER-CHECK ' + JSON.stringify({ reads: results.length, failed: failed.length, results }));
  console.log('READER-CHECK-RESULT ' + (failed.length === 0 ? 'PASS' : 'FAIL'));
  ws.close();
  cleanup();
  process.exit(failed.length === 0 ? 0 : 1);
};
main().catch((error) => {
  console.log('READER-CHECK-RESULT FAIL ' + String((error && error.message) || error));
  cleanup();
  process.exit(1);
});
