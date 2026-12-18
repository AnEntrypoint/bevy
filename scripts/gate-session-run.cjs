'use strict';
const { spawnSync } = require('child_process');
const probe = require('./wasm-frame-probe.cjs');
const pageErrors = require('./lib/page-errors.cjs');
const poseMatrix = require('./lib/pose-matrix.cjs');
const pw = '/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project';

function sh(args, env, timeout = 120000) {
  return spawnSync(args[0], args.slice(1), { env, encoding: 'utf8', timeout, maxBuffer: 64 * 1024 * 1024 });
}

function session(projectDir) {
  const env = { ...process.env, PLAYWRITER_PROJECT_DIR: projectDir };
  const made = sh([pw, 'session'], env);
  const m = /Session (\d+) created/.exec(made.stdout || '');
  if (!m) throw new Error('SESSION_FAILED ' + (made.stdout || '') + (made.stderr || ''));
  return { id: m[1], env };
}

let lastRaw = '';

function collectErrors(s, name) {
  const raw = exec(s, pageErrors.COLLECT_CODE, 60000);
  let verdict;
  try {
    verdict = pageErrors.errorVerdict(JSON.parse(raw));
  } catch (_) {
    verdict = { count: 1, lines: ['collect failed: ' + String(raw).slice(0, 200)], pass: false };
  }
  process.stderr.write('PAGE_ERRORS ' + name + ' ' + JSON.stringify(verdict) + '\n');
  return verdict;
}

function startPoseCode(url, attachLines) {
  return `
await context.addInitScript({ content: ${JSON.stringify(probe.RECORDER)} });
await context.addInitScript({ content: ${JSON.stringify(probe.MARKS)} });
await context.addInitScript({ content: ${JSON.stringify(pageErrors.GPU_HOOK_SOURCE)} });
const page = await context.newPage();
state.page = page;
${attachLines}
await page.setViewportSize({ width: 960, height: 736 });
state.nav = page.goto(${JSON.stringify(url)}, { waitUntil: 'load', timeout: 120000 }).then(() => 'ok', e => String(e));
return 'RESULT started';
`;
}

function exec(s, code, timeoutMs) {
  for (let attempt = 1; ; attempt++) {
    const result = execOnce(s, code, timeoutMs);
    if (result !== 'RESULT_TIMEOUT' || attempt >= 3 || !/ensureConnection|PlaywrightExecutor|ECONNREFUSED|connection/i.test(lastRaw)) return result;
    process.stderr.write('RETRY connection attempt ' + attempt + '\n');
    sleepSync(5000);
  }
}

function execOnce(s, code, timeoutMs) {
  const pageTimeout = timeoutMs ? ['--timeout', String(Math.max(1000, Number(timeoutMs) - 5000))] : [];
  const r = sh(['playwriter', '-s', s.id, ...pageTimeout, '-e', code], s.env, Number(timeoutMs || process.env.EXEC_TIMEOUT_MS || 60000));
  const out = (r.stdout || '') + (r.stderr || '');
  lastRaw = out.slice(-2000);
  const line = out.split('\n').find(l => l.includes('RESULT ')) || '';
  const at = line.indexOf('RESULT ');
  if (at < 0) return 'RESULT_TIMEOUT';
  return line.slice(at + 7).trim();
}

function sleepSync(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}
const INSPECTOR_TABS = ['Performance', 'GPU Passes', 'Frame Graph', 'Scene', 'Memory', 'Textures', 'Multiplayer', 'Log', 'Jobs', 'Terrain', 'Fields', 'World', 'ECS', 'Physics', 'Vibes', 'Parameters', 'Diagnostic'];
const HOOK_WAIT_MS = 60000;
function inspectorPage(args) {
  const tabs = args[0];
  const sink = args[1];
  const hookWaitMs = args[2];
  const read = (n) => document.getElementById('app-status')?.getAttribute(n) ?? null;
  const text = (id) => document.getElementById(id)?.textContent ?? null;
  const hasWindow = () => Boolean(window.__gpuCallsSnapshot && window.__gpuCallsSnapshot.frames >= 60);
  const build = (waitedMs) => {
    const gc = window.__gpuCallsSnapshot ?? null;
    const veg = read('data-veg');
    const atlas = read('data-atlas-cull');
    const thrown = [];
    const onError = (e) => { thrown.push(String(e.message || e.error || 'error event')); };
    window.addEventListener('error', onError);
    const records = tabs.map((tab) => {
      const before = thrown.length;
      const button = document.querySelector('[data-tab="' + tab + '"]');
      if (!button) return { tab, error: 'the inspector has no button for ' + tab };
      button.click();
      const title = text('inspector-tab-title');
      if (thrown.length > before) return { tab, error: 'rendering ' + tab + ' threw: ' + thrown.slice(before).join(' | ').slice(0, 300) };
      if (title !== tab) return { tab, error: 'after the click the panel title reads ' + JSON.stringify(title) };
      const metrics = [...document.querySelectorAll('#inspector-metrics [data-metric], #inspector-strip [data-metric], #inspector-bars [data-bar]')].map((el) => ({ name: el.dataset.metric || el.dataset.bar, text: el.textContent.trim() }));
      return { tab, title, note: text('inspector-note'), metrics, gc, veg, atlas };
    });
    window.removeEventListener('error', onError);
    const startup = { startup: read('data-startup'), frames: read('data-startup-frames'), pipelines: window.__pipelineStats ?? null, pipelineSlow: window.__pipelineSlow ?? null };
    return { tab: 'inspector', waitedMs, hookFrames: gc ? gc.frames : null, hookWindow: hasWindow(), records, startup };
  };
  return (async () => {
    const started = Date.now();
    while (!hasWindow() && Date.now() - started < hookWaitMs) await new Promise((r) => setTimeout(r, 100));
    const body = JSON.stringify(build(Date.now() - started));
    window.__inspectorBody = body;
    return 'stored ' + body.length;
  })();
}
function prepInspector(sinkUrl) {
  return `return 'RESULT ' + await state.page.evaluate(${inspectorPage.toString()}, [${JSON.stringify(INSPECTOR_TABS)}, ${JSON.stringify(sinkUrl)}, ${HOOK_WAIT_MS}]);`;
}
function sinkEntry(fsModule, recordsPath) {
  let text = '';
  try { text = fsModule.readFileSync(recordsPath, 'utf8'); } catch (_) { return null; }
  for (const line of text.split('\n')) {
    if (!line) continue;
    try { const entry = JSON.parse(line); if (entry.tab === 'inspector') return entry; } catch (_) {}
  }
  return null;
}
function fetchInspectorBody(fsModule, s, recordsPath, length) {
  let body = '';
  for (let at = 0; at < length; at += 4000) {
    const chunk = exec(s, `const part = await state.page.evaluate((r) => JSON.stringify(window.__inspectorBody.slice(r[0], r[1])), [${at}, ${at + 4000}]); return 'RESULT ' + part;`, 60000);
    if (chunk === 'RESULT_TIMEOUT') return;
    body += JSON.parse(chunk);
  }
  fsModule.writeFileSync(recordsPath, body + '\n');
}
function readInspector(fsModule, s, sinkUrl, recordsPath) {
  const sent = exec(s, prepInspector(sinkUrl), HOOK_WAIT_MS + 60000);
  if (sent.startsWith('stored ')) fetchInspectorBody(fsModule, s, recordsPath, Number(sent.slice(7)));
  const exitText = String(lastRaw).split('\n').filter(Boolean).slice(-3).join(' | ').slice(0, 400);
  const entry = sinkEntry(fsModule, recordsPath);
  if (entry) return { entry, sent };
  if (sent === 'RESULT_TIMEOUT') return { error: 'the inspector evaluate returned no RESULT line and posted nothing to the sink; output tail: ' + exitText };
  return { error: 'the inspector evaluate returned ' + JSON.stringify(sent).slice(0, 200) + ' and the sink holds no inspector record' };
}

const poll = (cond, label) => `
let ok = false;
for (let i = 0; i < 16 && !ok; i++) { ok = await state.page.evaluate(${cond}).catch(() => false); if (!ok) await new Promise(r => setTimeout(r, 500)); }
return 'RESULT ' + (ok ? '${label}_READY' : '${label}_WAIT');
`;

function planetRun(projectDir, url, doneAttr, shot, name) {
  return planetOne(session(projectDir), url, doneAttr, shot, name);
}

function planetBatch(projectDir, runs) {
  const s = session(projectDir);
  return runs.map((run) => planetOne(s, run.url, run.doneAttr, run.shot, run.name));
}

function settleProbe(s, maxMs) {
  const code = "const cap = " + Number(maxMs) + "; const until = Date.now() + cap; let last = 'unknown'; while (Date.now() < until) { last = await state.page.evaluate(() => { const el = document.getElementById('app-status'); return el ? (el.getAttribute('data-unsettled') || 'none') : 'no-status'; }); if (last === 'none') return 'RESULT ' + JSON.stringify({ settled: true, unsettled: 'none' }); await new Promise((resolve) => setTimeout(resolve, 3000)); } return 'RESULT ' + JSON.stringify({ settled: false, unsettled: last });";
  const out = exec(s, code, maxMs + 60000);
  try { return JSON.parse(out); } catch (_) { return { settled: false, unsettled: out.slice(0, 200) }; }
}

function planetOne(s, url, doneAttr, shot, name) {
  const deadline = Date.now() + Number(process.env.POSE_DEADLINE_MS || 330000);
  const live = () => Date.now() < deadline;
  const started = Date.now();
  const phase = (label) => process.stderr.write('PHASE ' + name + ' ' + label + ' ' + (Date.now() - started) + 'ms\n');
  const TRACE_START = process.env.TRACE_OUT ? "if (true) { const trCdp = await context.newCDPSession(page); state.trEvents = []; trCdp.on('Tracing.dataCollected', (e) => { for (const ev of e.value) state.trEvents.push(ev); }); await trCdp.send('Tracing.start', { categories: 'devtools.timeline,disabled-by-default-devtools.timeline,v8.execute,toplevel,blink.user_timing,loading', transferMode: 'ReportEvents' }); state.trCdp = trCdp; }\n" : '';
  exec(s, `
await context.addInitScript({ content: ${JSON.stringify(probe.RECORDER)} });
await context.addInitScript({ content: ${JSON.stringify(probe.MARKS)} });
await context.addInitScript({ content: ${JSON.stringify(pageErrors.GPU_HOOK_SOURCE)} });
const page = await context.newPage();
state.page = page;
${pageErrors.ATTACH_LINES}
${TRACE_START}await page.setViewportSize({ width: 960, height: 736 });
state.nav = page.goto(${JSON.stringify(url)}, { waitUntil: 'load', timeout: 120000 }).then(() => 'ok', e => String(e));
return 'RESULT started';
`, 30000);
  let step = 0;
  while (step++ < 200 && live()) {
    const r = exec(s, poll("() => document.getElementById('app-status')?.dataset.appReady === 'true'", 'APP'));
    if (r.includes('APP_READY')) break;
  }
  if (process.env.STABLE_SHOT === '1') {
    exec(s, "await state.page.setViewportSize({ width: 960, height: 1000 }); return 'RESULT pinned';");
    exec(s, "await new Promise(r => setTimeout(r, 1500)); return 'RESULT settled';");
  } else for (let fit = 0; fit < 6 && live(); fit++) {
    const cur = exec(s, `const d = await state.page.evaluate(() => { const c = document.querySelector('canvas'); if (!c) return null; const b = c.getBoundingClientRect(); return { w: b.width, h: b.height, vh: window.innerHeight }; }); return 'RESULT ' + JSON.stringify(d);`);
    const d = cur.startsWith('{') ? JSON.parse(cur) : null;
    if (!d || Math.abs(d.h - 540) < 1) break;
    exec(s, `await state.page.setViewportSize({ width: 960, height: ${'${Math.round(d.vh + (540 - d.h))}'} }); return 'RESULT fitted';`);
    exec(s, `await new Promise(r => setTimeout(r, 1500)); return 'RESULT settled';`);
  }
  if (process.env.STABLE_SHOT === '1') exec(s, "await state.page.evaluate(() => { document.documentElement.style.overflow = 'hidden'; document.body.style.overflow = 'hidden'; }); return 'RESULT hidden';");
  phase('app-ready');
  exec(s, `await state.page.evaluate(${JSON.stringify('(' + probe.INSTALL + ')()')}); return 'RESULT installed';`);
  const fixedSeconds = doneAttr.startsWith('fixed:') ? Number(doneAttr.slice(6)) : 0;
  while (!fixedSeconds && step++ < 400 && live()) {
    const r = exec(s, poll(`() => document.getElementById('app-status')?.dataset[${JSON.stringify(doneAttr)}] === 'true'`, 'DONE'));
    if (r.includes('DONE_READY')) break;
    if (step % 6 === 0) process.stderr.write('UNSETTLED ' + name + ' ' + (Date.now() - started) + 'ms ' + exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-unsettled') : null; return v || 'none'; });`) + '\n');
  }
  exec(s, `await state.page.evaluate(() => { window.__idleTs = []; const f = t => { window.__idleTs.push(t); if (window.__idleTs.length < 200000) requestAnimationFrame(f); }; requestAnimationFrame(f); }); return 'RESULT collecting';`);
  if (process.env.STABLE_SHOT === '1' && !fixedSeconds) {
    const pre = settleProbe(s, Number(process.env.SETTLE_MAX_MS || 240000));
    process.stderr.write('SETTLE-PRE ' + name + ' ' + JSON.stringify(pre) + '\n');
    if (!pre.settled) return { name, error: 'UNSETTLED', unsettled: pre.unsettled };
  }
  for (let i = 0; i < (fixedSeconds ? Math.ceil(fixedSeconds / 7.5) : (process.env.STABLE_SHOT === '1' ? 1 : 0)); i++) {
    exec(s, `await new Promise(r => setTimeout(r, 7500)); return 'RESULT waited';`);
    const sections = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-frame-sections') : null; return v || 'none'; });`);
    process.stderr.write('SECTIONS ' + name + ' ' + (Date.now() - started) + 'ms ' + sections + '\n');
    const render = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-frame-render') : null; return v || 'none'; });`);
    process.stderr.write('RENDER ' + name + ' ' + (Date.now() - started) + 'ms ' + render + '\n');
    const planetInFlight = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-planet-state') : null; return v || 'none'; });`);
    process.stderr.write('PLANET-WINDOW ' + name + ' ' + (Date.now() - started) + 'ms ' + planetInFlight + '\n');
    const updateWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-frame-update') : null; return v || 'none'; });`);
    process.stderr.write('UPDATE-WINDOW ' + name + ' ' + (Date.now() - started) + 'ms ' + updateWin + '\n');
    const vegWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-veg') : null; return v || 'none'; });`);
    process.stderr.write('VEG-WINDOW ' + name + ' ' + vegWin + '\n');
    const instWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-instanced') : null; return v || 'none'; });`);
    process.stderr.write('INSTANCED-WINDOW ' + name + ' ' + instWin + '\n');
    const cullWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-atlas-cull') : null; return v || 'none'; });`);
    process.stderr.write('ATLAS-CULL-WINDOW ' + name + ' ' + cullWin + '\n');
    const schedWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-sched') : null; return v || 'none'; });`);
    process.stderr.write('SCHED-WINDOW ' + name + ' ' + schedWin + '\n');
    const spikesWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-spikes') : null; return v || 'none'; });`);
    process.stderr.write('SPIKES-WINDOW ' + name + ' ' + spikesWin + '\n');
    const gcWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-gc') : null; return v || 'none'; });`);
    process.stderr.write('GC-WINDOW ' + name + ' ' + gcWin + '\n');
    const pumpWin = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-pump') : null; return v || 'none'; });`);
    process.stderr.write('PUMP-WINDOW ' + name + ' ' + pumpWin + '\n');
    if (i === 0) {
      const sinkFs = require('fs');
      const sinkPath = require('path');
      const { spawn: sinkSpawn } = require('child_process');
      const sinkPort = Number(process.env.INSPECTOR_SINK_PORT || 9533);
      const sinkUrl = 'http://127.0.0.1:' + sinkPort + '/record';
      const sinkRecords = sinkPath.join(process.env.FAST_OUT || '/workspace/tmp/bevy/next', 'inspector-records-' + name + '.jsonl');
      sinkFs.mkdirSync(sinkPath.dirname(sinkRecords), { recursive: true });
      sinkFs.rmSync(sinkRecords, { force: true });
      const sinkProc = sinkSpawn(process.execPath, [sinkPath.join(__dirname, 'inspector-sink.cjs'), String(sinkPort), sinkRecords], { stdio: 'ignore' });
      for (let waited = 0; waited < 10000 && !sinkFs.existsSync(sinkRecords); waited += 100) sleepSync(100);
      const read = sinkFs.existsSync(sinkRecords) ? readInspector(sinkFs, s, sinkUrl, sinkRecords) : { error: 'the inspector sink did not start listening on port ' + sinkPort + ' within 10 s' };
      if (read.error) {
        process.stderr.write('INSPECTOR-READ ' + name + ' ' + JSON.stringify({ error: read.error }) + '\n');
        for (const t of INSPECTOR_TABS) process.stderr.write('INSPECTOR-TAB ' + name + ' ' + JSON.stringify({ tab: t, error: read.error }) + '\n');
        process.stderr.write('STARTUP-READ ' + name + ' ' + JSON.stringify({ error: read.error }) + '\n');
      } else {
        const e = read.entry;
        process.stderr.write('INSPECTOR-READ ' + name + ' ' + JSON.stringify({ sent: read.sent, waitedMs: e.waitedMs, hookFrames: e.hookFrames, hookWindow: e.hookWindow, records: e.records.length }) + '\n');
        for (const rec of e.records) process.stderr.write('INSPECTOR-TAB ' + name + ' ' + JSON.stringify(rec) + '\n');
        process.stderr.write('STARTUP-READ ' + name + ' ' + JSON.stringify(e.startup) + '\n');
      }
      sinkProc.kill();
      if (process.env.INSPECTOR_SHOT) {
        let shot = 'RESULT_TIMEOUT';
        for (let attempt = 0; attempt < 3 && shot === 'RESULT_TIMEOUT'; attempt++) {
          shot = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const b = document.querySelector('[data-tab="Performance"]'); if (b) b.click(); return 'ok'; }).then(() => state.page.locator('#render-inspector').screenshot({ path: ${JSON.stringify(process.env.INSPECTOR_SHOT)}, timeout: 120000 })).then(() => 'saved', (e) => 'error ' + String(e).slice(0, 200));`, 240000);
        }
        process.stderr.write('INSPECTOR-SHOT ' + name + ' ' + shot + '\n');
      }
    }
  }
  if (process.env.TRACE_OUT) {
    const summary = exec(s, "const cdp = state.trCdp; const done = new Promise((r) => cdp.once('Tracing.tracingComplete', r)); await cdp.send('Tracing.end'); await Promise.race([done, new Promise((r) => setTimeout(r, 30000))]); const ev = state.trEvents || []; state.trEvents = []; const t0 = ev.reduce((m, e) => Math.min(m, typeof e.ts === 'number' ? e.ts : Infinity), Infinity); const durs = ev.filter((e) => e.ph === 'X' && typeof e.dur === 'number' && e.dur >= 40000); const topLong = durs.slice().sort((a, b) => b.dur - a.dur).slice(0, 25).map((e) => ({ name: e.name, durMs: +(e.dur / 1000).toFixed(1), atMs: +((e.ts - t0) / 1000).toFixed(0), fn: e.args && e.args.data ? (e.args.data.functionName || e.args.data.url || e.args.data.reason || null) : null })); const byName = {}; for (const e of ev) { if (e.ph === 'X' && typeof e.dur === 'number' && e.dur >= 4000) byName[e.name] = (byName[e.name] || 0) + e.dur / 1000; } const msByName = Object.entries(byName).sort((a, b) => b[1] - a[1]).slice(0, 14).map(([n, ms]) => [n, +ms.toFixed(0)]); const gcMs = ev.filter((e) => e.ph === 'X' && /GC/.test(e.name)).reduce((sum, e) => sum + e.dur / 1000, 0); return 'RESULT ' + JSON.stringify({ events: ev.length, longTasks: durs.length, msByName, gcMs: +gcMs.toFixed(0), topLong });");
    process.stderr.write('TRACE-SUMMARY ' + name + ' ' + summary + '\n');
  }
  phase('settled');
  const planetAtSettle = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-planet-state') : null; return v || 'none'; });`);
  process.stderr.write('PLANET ' + name + ' settled ' + planetAtSettle + '\n');
  const renderSettle = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-frame-render') : null; return v || 'none'; });`);
  process.stderr.write('RENDER-SETTLE ' + name + ' ' + renderSettle + '\n');
  const schedSettle = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-sched') : null; return v || 'none'; });`);
  process.stderr.write('SCHED-SETTLE ' + name + ' ' + schedSettle + '\n');
  const sectionsAtSettle = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const a = el ? el.getAttribute('data-frame-sections') : null; const b = el ? el.getAttribute('data-frame-render') : null; return (a || 'none') + ' ' + (b || 'none'); });`);
  process.stderr.write('IDLE-WINDOW ' + name + ' ' + sectionsAtSettle + '\n');
  const startupSettle = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-startup') : null; return v || 'none'; });`);
  process.stderr.write('STARTUP ' + name + ' ' + startupSettle + '\n');
  const updateSettle = exec(s, `return 'RESULT ' + await state.page.evaluate(() => { const el = document.getElementById('app-status'); const v = el ? el.getAttribute('data-frame-update') : null; return v || 'none'; });`);
  process.stderr.write('UPDATE-SETTLE ' + name + ' ' + updateSettle + '\n');
  const tabText = exec(s, `return 'RESULT ' + await state.page.evaluate(async () => { const out = {}; for (const t of ['Terrain', 'Jobs', 'Frame Graph', 'GPU Passes', 'Memory', 'Textures', 'World', 'Fields', 'Physics', 'Vibes', 'Multiplayer']) { const b = document.querySelector('[data-tab="' + t + '"]'); if (b) { b.click(); await new Promise(r => setTimeout(r, 300)); } out[t] = document.getElementById('inspector-note')?.textContent ?? 'none'; } return JSON.stringify(out); });`);
  process.stderr.write('INSPECTOR ' + name + ' ' + tabText + '\n');
  exec(s, `await new Promise(r => setTimeout(r, 9000)); return 'RESULT held';`);
  phase('held');
  if (process.env.STABLE_SHOT === '1' && !fixedSeconds) {
    const settle = settleProbe(s, Number(process.env.SETTLE_MAX_MS || 240000));
    process.stderr.write('SETTLE ' + name + ' ' + JSON.stringify(settle) + '\n');
    if (!settle.settled) return { name, error: 'UNSETTLED', unsettled: settle.unsettled };
  }
  let res = 'RESULT_TIMEOUT';
  for (let t = 0; t < 30 && res === 'RESULT_TIMEOUT'; t++) res = exec(s, `
const stats = await state.page.evaluate(${JSON.stringify('(' + probe.STATS + ')()')});
const gaps = await state.page.evaluate(${JSON.stringify('(' + probe.GAPS + ')()')});
const adapter = await state.page.evaluate(async () => { const a = navigator.gpu && await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }); const i = a && a.info ? a.info : {}; return { vendor: i.vendor || '', architecture: i.architecture || '', device: i.device || '' }; }).catch(e => ({ error: e.message }));
await state.page.locator('canvas').first().screenshot({ path: ${JSON.stringify(shot)}, timeout: 120000 });
const cvs = await state.page.evaluate(() => { const c = document.querySelector('canvas'); return c ? { w: c.width, h: c.height, cw: c.clientWidth, ch: c.clientHeight } : null; });
const idle = await state.page.evaluate(() => { const raf = (window.__idleTs || []).slice(5); const d = []; for (let i = 1; i < raf.length; i++) d.push(raf[i] - raf[i - 1]); d.sort((a, b) => a - b); const p = q => d.length ? d[Math.min(d.length - 1, Math.floor(q * d.length))] : null; return { n: d.length, p50: p(0.5), p99: p(0.99), max: d.length ? d[d.length - 1] : null }; });
return 'RESULT ' + JSON.stringify({ name: ${JSON.stringify(name)}, adapter, stats, idle, canvas: cvs, gaps: Array.isArray(gaps) ? gaps.slice(0, 20) : gaps });
`);
  const pageVerdict = collectErrors(s, name);
  exec(s, `await state.page.close().catch(() => {}); return 'RESULT closed';`);
  phase('stats');
  if (res === 'RESULT_TIMEOUT') return { name, error: 'RESULT_TIMEOUT', raw: lastRaw.slice(-800), pageErrors: pageVerdict };
  return { ...JSON.parse(res), pageErrors: pageVerdict };
}

function spointRun(projectDir, url, settleMs, shot, name) {
  const s = session(projectDir);
  exec(s, `
const page = await context.newPage();
state.page = page;
await page.setViewportSize({ width: 960, height: 540 });
state.nav = page.goto(${JSON.stringify(url)}, { waitUntil: 'load', timeout: 120000 }).then(() => 'ok', e => String(e));
return 'RESULT started';
`);
  let step = 0;
  while (step++ < 200) {
    const r = exec(s, poll("() => !!document.querySelector('canvas')", 'CANVAS'));
    if (r.includes('CANVAS_READY')) break;
  }
  const settleRounds = Math.ceil(settleMs / 8000);
  for (let i = 0; i < settleRounds; i++) exec(s, `await new Promise(r => setTimeout(r, 7500)); return 'RESULT settle';`);
  const res = exec(s, `
const adapter = await state.page.evaluate(async () => { if (!navigator.gpu) return { error: 'no navigator.gpu' }; const a = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }); if (!a) return { error: 'requestAdapter null' }; const i = a.info ?? {}; return { vendor: i.vendor ?? '', architecture: i.architecture ?? '', device: i.device ?? '' }; }).catch(e => ({ error: e.message }));
await state.page.evaluate(() => { const a = window.__timeOfDayApi; if (a) { a.setPaused(true); a.setFraction(0.3); } });
await state.page.locator('canvas').first().screenshot({ path: ${JSON.stringify(shot)} });
return 'RESULT ' + JSON.stringify({ name: ${JSON.stringify(name)}, adapter });
`);
  exec(s, `await state.page.close().catch(() => {}); return 'RESULT closed';`);
  return JSON.parse(res);
}

function cameraRun(projectDir, url, name) {
  const fs = require('fs');
  const path = require('path');
  const poseJs = fs.readFileSync(path.join(__dirname, 'gate', 'spoint-pose.js'), 'utf8');
  const s = session(projectDir);
  exec(s, `
const page = await context.newPage();
state.page = page;
await page.setViewportSize({ width: 960, height: 540 });
state.nav = page.goto(${JSON.stringify(url)}, { waitUntil: 'load', timeout: 120000 }).then(() => 'ok', e => String(e));
return 'RESULT started';
`);
  for (let step = 0; step < 300; step++) {
    const r = exec(s, poll("() => !!window.__spointBoot && !!window.__camera", 'BOOT'));
    if (r.includes('BOOT_READY')) break;
  }
  let res = 'RESULT_TIMEOUT';
  for (let t = 0; t < 30 && res === 'RESULT_TIMEOUT'; t++) {
    res = exec(s, `
const pose = await state.page.evaluate(${JSON.stringify('(' + poseJs + ')()')});
const data = await state.page.evaluate(() => {
  const c = window.__camera;
  const f = window.__terrain && window.__terrain.frame;
  const q = c.quaternion;
  return {
    boot: window.__spointBoot ? { error: window.__spointBoot.error ?? null } : null,
    position: [c.position.x, c.position.y, c.position.z],
    quaternion: [q.x, q.y, q.z, q.w],
    fov: c.fov, near: c.near, far: c.far,
    where: window.__spoint ? window.__spoint.where() : null,
    centreWorld: f && f.localToWorld ? f.localToWorld(0, 0, 0) : null,
    dirAtOrigin: f && f.localToDir ? f.localToDir(0, 0, 0) : null,
  };
});
return 'RESULT ' + JSON.stringify({ name: ${JSON.stringify(name)}, pose, data });
`);
  }
  exec(s, `await state.page.close().catch(() => {}); return 'RESULT closed';`);
  return JSON.parse(res);
}

function traceRun(projectDir, url, seconds, name) {
  const s = session(projectDir);
  exec(s, `
const page = await context.newPage();
state.page = page;
await page.setViewportSize({ width: 960, height: 736 });
state.nav = page.goto(${JSON.stringify(url)}, { waitUntil: 'load', timeout: 120000 }).then(() => 'ok', e => String(e));
return 'RESULT started';
`);
  for (let step = 0; step < 200; step++) {
    const r = exec(s, poll("() => document.getElementById('app-status')?.dataset.appReady === 'true'", 'APP'));
    if (r.includes('APP_READY')) break;
  }
  const delayRounds = Math.ceil(Number(process.env.TRACE_DELAY_S || 0) / 8);
  for (let i = 0; i < delayRounds; i++) exec(s, `await new Promise(r => setTimeout(r, 7500)); return 'RESULT delay';`);
  exec(s, `
state.trace = [];
state.traceDone = false;
state.cdp = await context.newCDPSession(state.page);
state.cdp.on('Tracing.dataCollected', e => { for (const ev of e.value) state.trace.push(ev); });
state.cdp.on('Tracing.tracingComplete', () => { state.traceDone = true; });
await state.cdp.send('Tracing.start', { categories: 'devtools.timeline,blink.user_timing,gpu,disabled-by-default-devtools.timeline,disabled-by-default-gpu.dawn', transferMode: 'ReportEvents' });
return 'RESULT tracing';
`);
  const rounds = Math.ceil(seconds / 8);
  for (let i = 0; i < rounds; i++) exec(s, `await new Promise(r => setTimeout(r, 7500)); return 'RESULT waited';`);
  exec(s, `await state.cdp.send('Tracing.end'); for (let i = 0; i < 40 && !state.traceDone; i++) await new Promise(r => setTimeout(r, 250)); return 'RESULT ended ' + state.trace.length;`);
  const summary = exec(s, `
const frames = state.trace.filter(e => e.ph === 'X' && typeof e.dur === 'number');
const byName = {};
for (const e of frames) { const k = e.name; byName[k] = byName[k] || { n: 0, totalMs: 0, maxMs: 0 }; byName[k].n += 1; byName[k].totalMs += e.dur / 1000; byName[k].maxMs = Math.max(byName[k].maxMs, e.dur / 1000); }
const top = Object.entries(byName).sort((a, b) => b[1].totalMs - a[1].totalMs).slice(0, 15).map(([k, v]) => ({ name: k, n: v.n, totalMs: Math.round(v.totalMs), maxMs: Math.round(v.maxMs * 10) / 10 }));
const longest = frames.slice().sort((a, b) => b.dur - a.dur).slice(0, 12).map(e => ({ name: e.name, ms: Math.round(e.dur / 1000 * 10) / 10, tsMs: Math.round(e.ts / 1000), cat: e.cat }));
return 'RESULT ' + JSON.stringify({ name: ${JSON.stringify(name)}, events: state.trace.length, top, longest });
`);
  exec(s, `await state.page.close().catch(() => {}); return 'RESULT closed';`);
  return JSON.parse(summary);
}

module.exports = { planetRun, planetBatch, spointRun, cameraRun, traceRun };
if (require.main === module) {
  const [mode, projectDir, url, arg, shot, name] = process.argv.slice(2);
  if (mode === 'pose-matrix') {
    const spec = JSON.parse(require('fs').readFileSync(url, 'utf8'));
    const matrixSession = session(projectDir);
    const res = poseMatrix.runPoseMatrix({ exec, sess: matrixSession, settleProbe, startPose: startPoseCode, base: spec.base, poses: spec.poses, gpu: spec.gpu, shotDir: spec.shotDir, log: (l) => process.stderr.write(l + '\n') });
    require('fs').writeFileSync(spec.out, JSON.stringify(res, null, 2));
    process.stdout.write('GATE_RUN ' + JSON.stringify({ name: 'matrix-' + spec.gpu, pass: res.pass, rows: res.rows.length, errors: res.errors.length }) + '\n');
    process.exit(0);
  }
  if (mode === 'planet-batch') {
    const runs = JSON.parse(require('fs').readFileSync(url, 'utf8'));
    const batchSession = session(projectDir);
    for (const run of runs) process.stdout.write('GATE_RUN ' + JSON.stringify(planetOne(batchSession, run.url, run.doneAttr, run.shot, run.name)) + '\n');
    process.exit(0);
  }
  const out = mode === 'trace' ? traceRun(projectDir, url, Number(arg), name) : mode === 'planet' ? planetRun(projectDir, url, arg, shot, name) : mode === 'camera' ? cameraRun(projectDir, url, name) : spointRun(projectDir, url, Number(arg), shot, name);
  process.stdout.write('GATE_RUN ' + JSON.stringify(out) + '\n');
}
