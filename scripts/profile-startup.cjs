#!/usr/bin/env node
'use strict';
const fs = require('fs');

const args = Object.fromEntries(process.argv.slice(2).map((a) => { const [k, ...v] = a.replace(/^--/, '').split('='); return [k, v.join('=')]; }));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function gatePort(gate) {
  try {
    const recorded = Number(fs.readFileSync(`${gate}/.playwriter/debug-port`, 'utf8').trim());
    if (recorded) return recorded;
  } catch (_) {}
  try {
    const target = fs.readlinkSync(`${gate}/chrome-profile/SingletonLock`);
    const pid = target.split('-').pop();
    const cmdline = fs.readFileSync(`/proc/${pid}/cmdline`, 'utf8').split('\0');
    const flag = cmdline.find((a) => a.startsWith('--remote-debugging-port='));
    return flag ? Number(flag.split('=')[1]) : null;
  } catch (_) {
    return null;
  }
}

function readNames(file) {
  if (!file || !fs.existsSync(file)) return null;
  const bytes = fs.readFileSync(file);
  const names = new Map();
  let at = 0;
  const leb = () => { let value = 0; let scale = 1; let byte; do { byte = bytes[at++]; value += (byte & 0x7f) * scale; scale *= 128; } while (byte & 0x80); return value; };
  while (at < bytes.length) {
    const id = bytes[at++];
    const size = leb();
    const end = at + size;
    if (id === 1) {
      const count = leb();
      for (let i = 0; i < count; i++) {
        const index = leb();
        const length = leb();
        names.set(index, bytes.subarray(at, at + length).toString('utf8'));
        at += length;
      }
    }
    at = end;
  }
  return names;
}

function shorten(name) {
  return name.replace(/::h[0-9a-f]{16}$/, '').replace(/<[^<>]*>/g, (m) => (m.length > 60 ? '<..>' : m));
}

function analyze(profile, names, minSpanMs) {
  const nodes = new Map(profile.nodes.map((n) => [n.id, n]));
  const parent = new Map();
  for (const n of profile.nodes) for (const c of n.children || []) parent.set(c, n.id);
  const label = (n) => {
    const f = n.callFrame;
    let name = f.functionName || '(anonymous)';
    const m = /^\$?func(\d+)$|^wasm-function\[(\d+)\]$/.exec(name);
    if (m && names) name = names.get(Number(m[1] || m[2])) || name;
    return shorten(name);
  };
  const labels = new Map(profile.nodes.map((n) => [n.id, label(n)]));
  const stackOf = new Map();
  const stack = (id) => {
    if (stackOf.has(id)) return stackOf.get(id);
    const out = [];
    for (let cur = id; cur !== undefined; cur = parent.get(cur)) out.push(labels.get(cur));
    stackOf.set(id, out);
    return out;
  };
  const times = [];
  let t = profile.startTime;
  for (const d of profile.timeDeltas) { t += d; times.push(t); }
  const idle = (id) => labels.get(id) === '(idle)';
  const spans = [];
  let begin = -1;
  for (let i = 0; i < profile.samples.length; i++) {
    const busy = !idle(profile.samples[i]) && (i === 0 || times[i] - times[i - 1] < 20000);
    if (busy && begin < 0) begin = i;
    if ((!busy || i === profile.samples.length - 1) && begin >= 0) {
      const end = busy ? i : i - 1;
      const ms = (times[end] - times[begin]) / 1000;
      if (ms >= minSpanMs) spans.push({ begin, end, ms });
      begin = -1;
    }
  }
  const summarize = (span) => {
    const inclusive = new Map();
    const self = new Map();
    for (let i = span.begin; i <= span.end; i++) {
      const dt = ((i + 1 < times.length ? times[i + 1] : times[i]) - times[i]) / 1000;
      const s = stack(profile.samples[i]);
      self.set(s[0], (self.get(s[0]) || 0) + dt);
      for (const name of new Set(s)) inclusive.set(name, (inclusive.get(name) || 0) + dt);
    }
    const top = (m, n) => [...m.entries()].sort((a, b) => b[1] - a[1]).slice(0, n).map(([name, ms]) => ({ ms: Math.round(ms), name }));
    return { atMs: Math.round((times[span.begin] - profile.startTime) / 1000), ms: Math.round(span.ms), inclusive: top(inclusive, Number(args.top || 60)), self: top(self, 25) };
  };
  return { samples: profile.samples.length, spans: spans.sort((a, b) => b.ms - a.ms).slice(0, Number(args.spans || 4)).map(summarize) };
}

async function capture() {
  const gate = args.gate || '/data/workspace/tmp/gate-nv-bevy';
  const port = Number(args.port || gatePort(gate));
  if (!port) throw new Error(`no debugging port for ${gate}`);
  let version = null;
  const until = Date.now() + Number(args.waitMs || 60000);
  while (!version && Date.now() < until) {
    try { version = await (await fetch(`http://127.0.0.1:${port}/json/version`, { signal: AbortSignal.timeout(3000) })).json(); } catch (_) { await sleep(500); }
  }
  if (!version) throw new Error(`no browser on port ${port}`);
  const ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  let nextId = 0;
  const pending = new Map();
  ws.onmessage = (message) => {
    const msg = JSON.parse(message.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message)); else resolve(msg.result);
    }
  };
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++nextId;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify(sessionId ? { id, method, params, sessionId } : { id, method, params }));
  });
  let targetId;
  if (args.attachUrl) {
    let hit = null;
    for (let waited = 0; !hit && waited < 900; waited += 2) {
      const { targetInfos } = await send('Target.getTargets');
      hit = targetInfos.filter((t) => t.type === 'page' && t.url.includes(args.attachUrl)).pop() || null;
      if (!hit) await sleep(2000);
    }
    if (!hit) throw new Error('no page whose URL contains ' + args.attachUrl);
    targetId = hit.targetId;
  } else {
    ({ targetId } = await send('Target.createTarget', { url: 'about:blank' }));
  }
  const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
  const on = (method, params) => send(method, params, sessionId);
  await on('Page.enable');
  await on('Runtime.enable');
  await on('Profiler.enable');
  await on('Profiler.setSamplingInterval', { interval: Number(args.intervalUs || (args.attachUrl ? 1000 : 200)) });
  await on('Profiler.start');
  const started = Date.now();
  await on('Emulation.setFocusEmulationEnabled', { enabled: true }).catch(() => {});
  await on('Page.bringToFront').catch(() => {});
  if (!args.attachUrl) await on('Page.navigate', { url: args.url });
  const seconds = Number(args.seconds || 40);
  let readyAt = null;
  if (args.attachUrl) {
    const until = Date.now() + 900000;
    let ready = false;
    while (!ready && Date.now() < until) {
      const r = await on('Runtime.evaluate', { expression: 'document.getElementById("app-status")?.dataset.appReady === "true"', returnByValue: true }).catch(() => null);
      ready = !!(r && r.result && r.result.value === true);
      if (!ready) await sleep(1000);
    }
    readyAt = Date.now();
    await sleep(Number(args.delayAfterReadyMs || 0));
    await sleep(seconds * 1000);
  }
  while (!args.attachUrl && Date.now() - started < seconds * 1000) {
    await sleep(500);
    const r = await on('Runtime.evaluate', { expression: 'window.__BEVY_WASM_READY === true || document.body?.dataset?.appReady === "true" || document.documentElement?.dataset?.appReady === "true"', returnByValue: true }).catch(() => null);
    if (r && r.result && r.result.value === true && readyAt === null) readyAt = Date.now();
    if (readyAt !== null && Date.now() - readyAt > Number(args.afterReadyMs || 4000)) break;
  }
  const { profile } = await on('Profiler.stop');
  const marks = await on('Runtime.evaluate', { expression: 'JSON.stringify({ boot: window.__bootMarks || null, ready: window.__BEVY_WASM_READY === true, timeOrigin: performance.timeOrigin })', returnByValue: true }).catch(() => null);
  if (!args.attachUrl) await send('Target.closeTarget', { targetId }).catch(() => {});
  ws.close();
  return { profile, readyMs: readyAt === null ? null : readyAt - started, page: marks && marks.result ? marks.result.value : null };
}

async function main() {
  const out = args.out || '/tmp/startup-profile';
  let profile;
  let meta = {};
  if (args.analyze) {
    profile = JSON.parse(fs.readFileSync(args.analyze, 'utf8'));
  } else {
    const captured = await capture();
    profile = captured.profile;
    meta = { readyMs: captured.readyMs, page: captured.page };
    fs.writeFileSync(`${out}.cpuprofile`, JSON.stringify(profile));
  }
  const report = { ...meta, ...analyze(profile, readNames(args.names), Number(args.minSpanMs || 50)) };
  fs.writeFileSync(`${out}.summary.json`, JSON.stringify(report, null, 1));
  for (const span of report.spans) {
    console.log(`PROFILE-SPAN at=${span.atMs}ms ms=${span.ms}`);
    for (const row of span.inclusive) console.log(`  incl ${String(row.ms).padStart(6)} ${row.name}`);
    for (const row of span.self) console.log(`  self ${String(row.ms).padStart(6)} ${row.name}`);
  }
}

main().catch((error) => { console.error('PROFILE-ERROR', error.message); process.exit(1); });
