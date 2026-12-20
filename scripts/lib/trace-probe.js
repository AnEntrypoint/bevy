const page = await context.newPage();
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  if (await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true')) break;
  await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, 10000));
const cdp = await page.context().newCDPSession(page);
const events = [];
cdp.on('Tracing.dataCollected', (message) => { for (const event of message.value) events.push(event); });
const complete = new Promise((resolve) => cdp.on('Tracing.tracingComplete', resolve));
await cdp.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { recordMode: 'recordContinuously', includedCategories: (probeEnv.CATEGORIES || 'benchmark,cc,viz,gpu,disabled-by-default-devtools.timeline.frame').split(',') } });
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 15000)));
await cdp.send('Tracing.end');
await complete;
await page.close();
const threads = new Map();
for (const e of events) if (e.ph === 'M' && e.name === 'thread_name') threads.set(e.pid + ':' + e.tid, e.args.name);
const open = new Map();
const slices = [];
for (const e of events) {
  if (e.ph !== 'b' && e.ph !== 'e') continue;
  const id = e.id || (e.id2 && (e.id2.local || e.id2.global)) || '';
  const key = e.cat + '|' + e.name + '|' + id + '|' + e.pid;
  if (e.ph === 'b') open.set(key, e);
  else { const begin = open.get(key); if (begin) { open.delete(key); slices.push({ name: e.name, id, start: begin.ts, end: e.ts, args: begin.args || {} }); } }
}
const reporters = slices.filter((s) => s.name === 'PipelineReporter');
const byState = {};
for (const r of reporters) {
  const info = r.args.chrome_frame_reporter || r.args.data || {};
  const state = String(info.state || info.frame_state || 'unknown');
  const reason = String(info.reason || '');
  const key = state + (reason ? ' ' + reason : '');
  byState[key] = byState[key] || { n: 0, stages: {} };
  byState[key].n++;
  for (const s of slices) {
    if (s === r || s.id !== r.id || s.start < r.start || s.end > r.end) continue;
    const entry = byState[key].stages[s.name] || (byState[key].stages[s.name] = [0, 0]);
    entry[0]++; entry[1] += (s.end - s.start) / 1000;
  }
}
for (const value of Object.values(byState)) value.stages = Object.fromEntries(Object.entries(value.stages).map(([k, [n, ms]]) => [k, +(ms / n).toFixed(2)]).sort((a, b) => b[1] - a[1]).slice(0, 12));
const busy = {};
for (const e of events) {
  if (e.ph !== 'X' || !e.dur) continue;
  const thread = threads.get(e.pid + ':' + e.tid) || String(e.tid);
  const key = thread + ' ' + e.name;
  busy[key] = busy[key] || [0, 0, 0];
  busy[key][0]++; busy[key][1] += e.dur / 1000; busy[key][2] = Math.max(busy[key][2], e.dur / 1000);
}
const seconds = Number(probeEnv.HOLD_MS || 15000) / 1000;
const gpuOnly = probeEnv.CATEGORIES ? Object.entries(busy).filter(([k]) => k.startsWith('CrGpuMain')) : Object.entries(busy);
const topBusy = gpuOnly.sort((a, b) => b[1][1] - a[1][1]).slice(0, 45).map(([k, [n, ms, max]]) => [k.slice(0, 90), n, +(ms / seconds).toFixed(2), +max.toFixed(1)]);
return 'RESULT ' + JSON.stringify(probeEnv.CATEGORIES ? { events: events.length, topBusy } : { events: events.length, reporters: reporters.length, byState, topBusy });
