#!/usr/bin/env node
'use strict';
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');

const root = path.join(__dirname, '..');
const gateSrc = fs.readFileSync(process.env.READER_GATE_SRC || path.join(__dirname, 'gate-session-run.cjs'), 'utf8');
const start = gateSrc.indexOf('function readJsonVia(');
const end = gateSrc.indexOf('\nconst poll = ');
if (start < 0 || end < 0) {
  console.log('READER-CHECK-RESULT FAIL: reader helper not found in gate-session-run.cjs');
  process.exit(1);
}
const helper = gateSrc.slice(start, end)
  .replace('function readJsonVia(', 'async function readJsonVia(')
  .split('exec(s, ').join('await exec(s, ')
  .split('String(lastRaw)').join('String(getLast())');
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const httpPort = Number(process.env.READER_HTTP_PORT || 8731);
const cdpPort = Number(process.env.READER_CDP_PORT || 9731);
const chromium = process.env.CHROMIUM || '/data/cache/bin/chromium';
fs.mkdirSync(path.join(root, 'target'), { recursive: true });
const profile = fs.mkdtempSync(path.join(root, 'target', 'reader-check-'));
const server = spawn('python3', ['-m', 'http.server', String(httpPort), '--bind', '127.0.0.1'], { cwd: root, stdio: 'ignore' });
const browser = spawn(chromium, ['--headless=new', '--no-sandbox', '--disable-gpu', '--remote-debugging-port=' + cdpPort, '--user-data-dir=' + profile, 'about:blank'], { stdio: 'ignore' });
const cleanup = () => {
  try { browser.kill('SIGKILL'); } catch (_) {}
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

const tabs = ['Performance', 'GPU Passes', 'Frame Graph', 'Scene', 'Memory', 'Textures', 'Multiplayer', 'Log', 'Jobs', 'Terrain', 'Fields', 'World', 'ECS', 'Physics', 'Vibes', 'Parameters', 'Diagnostic'];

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
  await evalInPage('setTimeout(() => { window.__gpuCallsSnapshot = { frames: 60, render: { main_opaque_pass_3d: { calls: 780, indirect: 0, instances: 0, triangles: 0 } }, compute: { veg_cull: { calls: 540, indirect: 0 } }, gpuMs: {}, gpuTimingEnabled: false }; }, 3000); true');
  const { readJsonVia, prepTab, prepStartup } = new Function('exec', 'getLast', helper + '; return { readJsonVia, prepTab, prepStartup };')(exec, getLast);
  const results = [];
  for (const t of tabs) {
    const rec = await readJsonVia(null, prepTab(t), 'tab ' + t);
    if (rec.error) results.push({ tab: t, ok: false, error: rec.error, raw: rec.raw });
    else results.push({ tab: t, ok: rec.tab === t && Array.isArray(rec.metrics) && rec.metrics.length > 0 && rec.gc !== null, metrics: rec.metrics ? rec.metrics.length : 0 });
  }
  const startup = await readJsonVia(null, prepStartup, 'startup');
  results.push({ tab: 'startup', ok: !startup.error, error: startup.error, raw: startup.raw });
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
