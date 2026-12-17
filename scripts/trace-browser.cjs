#!/usr/bin/env node
'use strict';
const fs = require('fs');

const args = Object.fromEntries(process.argv.slice(2).map((a) => a.replace(/^--/, '').split('=')));
const gateStatePort = (() => { try { return Number(fs.readFileSync(process.env.TRACE_STATE_DEBUG_PORT || '/data/workspace/tmp/gate-nv-bevy/.playwriter/debug-port', 'utf8')) || null; } catch (_) { return null; } })();
const port = Number(args.port || process.env.TRACE_PORT || gateStatePort || 10030);
const seconds = Number(args.seconds || 170);
const out = args.out || '/tmp/browser-trace';
const deadlineMs = Number(args.waitMs || 90000);
const categories = args.categories || 'devtools.timeline,disabled-by-default-devtools.timeline,v8.execute,toplevel,blink.user_timing,loading';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitForBrowser() {
  const until = Date.now() + deadlineMs;
  while (Date.now() < until) {
    try {
      const version = await (await fetch(`http://127.0.0.1:${port}/json/version`, { signal: AbortSignal.timeout(3000) })).json();
      if (version.webSocketDebuggerUrl) return version.webSocketDebuggerUrl;
    } catch (_) {}
    await sleep(500);
  }
  return null;
}

function summarize(events) {
  const t0 = events.reduce((min, e) => (typeof e.ts === 'number' ? Math.min(min, e.ts) : min), Infinity);
  const complete = events.filter((e) => e.ph === 'X' && typeof e.dur === 'number');
  const longest = complete.filter((e) => e.dur >= 40000).sort((a, b) => b.dur - a.dur).slice(0, 30).map((e) => ({
    name: e.name, pid: e.pid, tid: e.tid, durMs: +(e.dur / 1000).toFixed(1), atMs: +((e.ts - t0) / 1000).toFixed(0),
    fn: e.args && e.args.data ? (e.args.data.functionName || e.args.data.url || e.args.data.reason || null) : null,
  }));
  const byName = {};
  for (const e of complete) if (e.dur >= 4000) byName[e.name] = (byName[e.name] || 0) + e.dur / 1000;
  const msByName = Object.entries(byName).sort((a, b) => b[1] - a[1]).slice(0, 20).map(([name, ms]) => [name, +ms.toFixed(0)]);
  const runTaskByPid = {};
  for (const e of complete) if (e.name === 'RunTask') runTaskByPid[e.pid] = (runTaskByPid[e.pid] || 0) + e.dur / 1000;
  const gcMs = complete.filter((e) => /GC/.test(e.name)).reduce((sum, e) => sum + e.dur / 1000, 0);
  return {
    events: events.length, longTasks: complete.filter((e) => e.dur >= 40000).length,
    runTaskMsByPid: Object.entries(runTaskByPid).sort((a, b) => b[1] - a[1]).slice(0, 5).map(([pid, ms]) => [pid, +ms.toFixed(0)]),
    msByName, gcMs: +gcMs.toFixed(0), longest,
  };
}

async function main() {
  const url = await waitForBrowser();
  if (!url) {
    fs.writeFileSync(`${out}.summary.json`, JSON.stringify({ error: 'no browser on port ' + port }));
    console.log('TRACE-NODE {"error":"no browser"}');
    return;
  }
  const ws = new WebSocket(url);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  let nextId = 0;
  const pending = new Map();
  const completeWaiters = [];
  ws.onmessage = (message) => {
    const msg = JSON.parse(message.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message)); else resolve(msg.result);
    } else if (msg.method === 'Tracing.tracingComplete') {
      completeWaiters.forEach((resolve) => resolve(msg.params));
    }
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const id = ++nextId;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
  const complete = new Promise((resolve) => completeWaiters.push(resolve));
  await send('Tracing.start', { categories, transferMode: 'ReturnAsStream', streamFormat: 'json' });
  await sleep(seconds * 1000);
  await send('Tracing.end');
  const { stream } = await complete;
  const parts = [];
  for (;;) {
    const chunk = await send('IO.read', { handle: stream, size: 1 << 20 });
    parts.push(chunk.base64Encoded ? Buffer.from(chunk.data, 'base64') : Buffer.from(chunk.data, 'utf8'));
    if (chunk.eof) break;
  }
  await send('IO.close', { handle: stream });
  ws.close();
  const raw = Buffer.concat(parts);
  fs.writeFileSync(`${out}.json`, raw);
  console.log('TRACE-NODE ' + JSON.stringify({ file: `${out}.json`, bytes: raw.length }));
}

main().catch((error) => {
  fs.writeFileSync(`${out}.summary.json`, JSON.stringify({ error: String(error && error.stack || error) }));
  console.log('TRACE-NODE {"error":' + JSON.stringify(String(error && error.message || error)) + '}');
});
