const page = await context.newPage();
await page.addInitScript(() => {
  const rec = { raf: [], busy: [], longTasks: [] };
  window.__bakeProbe = rec;
  const nativeRaf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => nativeRaf((time) => { const start = performance.now(); rec.raf.push(start); callback(time); rec.busy.push(performance.now() - start); });
  try { new PerformanceObserver((list) => { for (const entry of list.getEntries()) rec.longTasks.push([entry.startTime, entry.duration]); }).observe({ type: 'longtask', buffered: true }); } catch (_) {}
});
await page.setViewportSize({ width: 960, height: 600 });
const opened = Date.now();
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
let readyMs = null;
while (Date.now() - opened < 150000) {
  const ready = await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true');
  if (ready) { readyMs = Date.now() - opened; break; }
  await new Promise((r) => setTimeout(r, 250));
}
let settledMs = null;
while (Date.now() - opened < 240000) {
  const state = await page.evaluate(() => ({ unsettled: document.getElementById('app-status')?.dataset.unsettled, climate: (window.__startupBakes || []).some((bake) => bake.name === 'climate'), panic: window.__bevyPanic || null }));
  if (state.panic) break;
  if (state.climate && state.unsettled === '') { settledMs = Date.now() - opened; break; }
  await new Promise((r) => setTimeout(r, 250));
}
const result = await page.evaluate(() => {
  const rec = window.__bakeProbe;
  const bake = (window.__startupBakes || []).find((entry) => entry.name === 'climate') || null;
  const frames = window.__pumpFrames || [];
  const epoch = (t) => performance.timeOrigin + t;
  const within = (t) => bake && epoch(t) >= bake.startMs && epoch(t) <= bake.endMs;
  let pumpMs = 0;
  for (let k = 1; k < frames.length; k += 2) if (within(frames[k - 1])) pumpMs += frames[k];
  const busy = rec.raf.map((t, k) => [t, rec.busy[k]]).filter(([t]) => within(t));
  const intervals = busy.slice(1).map(([t], k) => t - busy[k][0]);
  const sorted = intervals.slice().sort((a, b) => a - b);
  const longest = rec.longTasks.filter(([t]) => within(t)).map(([, d]) => d);
  return {
    bake: bake && { startMs: Math.round(bake.startMs), ms: Math.round(bake.endMs - bake.startMs) },
    pumpMsDuringBake: Math.round(pumpMs),
    rafBusyMsDuringBake: Math.round(busy.reduce((sum, [, d]) => sum + d, 0)),
    rafDuringBake: { n: intervals.length, p50: sorted.length ? +sorted[Math.floor(sorted.length / 2)].toFixed(1) : null, p99: sorted.length ? +sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.99))].toFixed(1) : null },
    longTasksDuringBake: { n: longest.length, maxMs: longest.length ? Math.round(Math.max(...longest)) : 0 },
    workers: window.__pumpWorkers ? { ready: window.__pumpWorkers.ready, built: window.__pumpWorkers.built, failures: (window.__pumpWorkers.failures || []).slice(0, 3) } : null,
    unsettled: document.getElementById('app-status')?.dataset.unsettled ?? null,
    panic: window.__bevyPanic || null,
  };
});
const shot = probeEnv.SHOT ? await page.screenshot({ path: probeEnv.SHOT }).then(() => probeEnv.SHOT).catch(() => null) : null;
await page.close();
return 'RESULT ' + JSON.stringify({ readyMs, settledMs, shot, ...result });
