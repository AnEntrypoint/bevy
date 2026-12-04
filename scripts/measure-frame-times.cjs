const fs = require('fs');
const [url, dbgPort, outDir, seconds] = process.argv.slice(2);
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const pct = (sorted, p) => sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length))] : NaN;
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  await page.waitForFunction(() => document.getElementById('app-status')?.getAttribute('data-app-ready') === 'true', null, { timeout: 240000, polling: 500 });
  const start = Date.now();
  let settled = false;
  for (;;) {
    const pending = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-unsettled') ?? '').catch(() => 'EVAL');
    if (pending === '') { settled = true; break; }
    if (Date.now() - start > 360000) { console.log(`SETTLE_DEADLINE ${pending}`); break; }
    await new Promise((r) => setTimeout(r, 5000));
  }
  const cdp = process.env.TRACE_OUT ? await page.context().newCDPSession(page) : null;
  const traceEvents = [];
  if (cdp) {
    cdp.on('Tracing.dataCollected', (e) => traceEvents.push(...e.value));
    await cdp.send('Tracing.start', { categories: 'devtools.timeline,disabled-by-default-devtools.timeline,disabled-by-default-devtools.timeline.frame,blink,cc,viz,gpu,toplevel,rail', transferMode: 'ReportEvents' });
  }
  const wallStart = Date.now();
  const samples = await page.evaluate((secs) => new Promise((resolve) => {
    const out = []; let last = null; const t0 = performance.now();
    const pendingNow = () => document.getElementById('app-status')?.getAttribute('data-unsettled') ?? '';
    const step = (t) => { if (last !== null) out.push({ dt: t - last, pending: pendingNow() }); last = t; if (t - t0 < secs * 1000) requestAnimationFrame(step); else resolve(out); };
    requestAnimationFrame(step);
  }), Number(seconds));
  if (cdp) {
    const complete = new Promise((resolve) => cdp.once('Tracing.tracingComplete', resolve));
    await cdp.send('Tracing.end');
    await complete;
    fs.writeFileSync(process.env.TRACE_OUT, JSON.stringify({ traceEvents }));
  }
  const deltas = samples.map((s) => s.dt);
  const sorted = [...deltas].sort((a, b) => a - b);
  const summary = { url, settled, frames: deltas.length, p50: pct(sorted, 50), p99: pct(sorted, 99), max: sorted[sorted.length - 1] ?? NaN, mean: deltas.reduce((s, v) => s + v, 0) / Math.max(1, deltas.length) };
  fs.writeFileSync(`${outDir}/frames.json`, JSON.stringify({ summary, wallStart, deltas, pending: samples.map((s) => s.pending) }));
  fs.writeFileSync(`${outDir}/summary.json`, JSON.stringify(summary, null, 2));
  console.log(`FRAMES ${summary.frames} p50 ${summary.p50.toFixed(2)} p99 ${summary.p99.toFixed(2)} max ${summary.max.toFixed(2)} settled ${settled}`);
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
})().catch((e) => { console.error('FAILED ' + e.message); process.exit(1); });
