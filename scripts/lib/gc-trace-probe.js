const page = await context.newPage();
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  if (await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true')) break;
  await new Promise((r) => setTimeout(r, 250));
}
await new Promise((r) => setTimeout(r, Number(probeEnv.SETTLE_MS || 2000)));
const cdp = await page.context().newCDPSession(page);
const events = [];
cdp.on('Tracing.dataCollected', (message) => { for (const event of message.value) events.push(event); });
const complete = new Promise((resolve) => cdp.on('Tracing.tracingComplete', resolve));
await cdp.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { recordMode: 'recordContinuously', includedCategories: ['v8', 'devtools.timeline', 'disabled-by-default-v8.gc', 'blink_gc'] } });
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 20000)));
await cdp.send('Tracing.end');
await complete;
await page.close();
const threads = new Map();
for (const e of events) if (e.ph === 'M' && e.name === 'thread_name') threads.set(e.pid + ':' + e.tid, e.args.name);
const main = events.filter((e) => threads.get(e.pid + ':' + e.tid) === 'CrRendererMain' && e.ph === 'X' && e.dur);
const gcNames = /^(MajorGC|MinorGC|V8\.GC_|BlinkGC|ThreadState::|V8\.GCScavenger|V8\.GCFinalizeMC|V8\.GCIncrementalMarking|CppGC|V8\.GC_MARK_COMPACTOR|V8\.GC_SCAVENGER)/;
const top = main.filter((e) => gcNames.test(e.name) || /GC/.test(e.name));
const byName = {};
for (const e of top) { const k = e.name; const v = byName[k] || (byName[k] = { n: 0, ms: 0, max: 0 }); v.n++; v.ms += e.dur / 1000; v.max = Math.max(v.max, e.dur / 1000); }
const longest = top.filter((e) => e.dur > 5000).sort((a, b) => b.dur - a.dur).slice(0, 10).map((e) => [e.name, +(e.dur / 1000).toFixed(1), JSON.stringify(e.args || {}).slice(0, 220)]);
const rows = Object.entries(byName).sort((a, b) => b[1].ms - a[1].ms).slice(0, 18).map(([k, v]) => [k, v.n, +v.ms.toFixed(1), +v.max.toFixed(1)]);
return 'RESULT ' + JSON.stringify({ events: events.length, rows, longest });
