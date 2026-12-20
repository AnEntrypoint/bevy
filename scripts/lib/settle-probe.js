const page = await context.newPage();
await page.setViewportSize({ width: 960, height: 600 });
const opened = Date.now();
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
let settledMs = null;
let last = null;
while (Date.now() - opened < Number(probeEnv.HOLD_MS || 120000)) {
  last = await page.evaluate(() => ({ ready: document.getElementById('app-status')?.dataset.appReady, unsettled: document.getElementById('app-status')?.dataset.unsettled, panic: window.__bevyPanic || null }));
  if (last.panic) break;
  if (last.ready === 'true' && last.unsettled === '') { settledMs = Date.now() - opened; break; }
  await new Promise((r) => setTimeout(r, 500));
}
const state = settledMs !== null ? null : await page.evaluate(() => {
  const d = document.getElementById('app-status')?.dataset || {};
  return {
    keys: Object.keys(d).filter((k) => /tree|veg|bake|pump|unsettled|stage/i.test(k)).map((k) => k + '=' + String(d[k]).slice(0, 400)),
    bakes: (window.__startupBakes || []).map((b) => b.name + ':' + Math.round(b.endMs - b.startMs)),
    workers: window.__pumpWorkers ? { ready: window.__pumpWorkers.ready, built: window.__pumpWorkers.built, pending: window.__pumpWorkers.pending.size, failures: window.__pumpWorkers.failures } : null,
    visibility: document.visibilityState,
  };
});
await page.close();
return 'RESULT ' + JSON.stringify({ settledMs, last, state });
