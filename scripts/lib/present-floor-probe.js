const page = await context.newPage();
await page.addInitScript(() => {
  const rec = { raf: [], busy: [], present: [] };
  window.__floorRec = rec;
  const nativeRaf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => nativeRaf((time) => { const start = performance.now(); rec.raf.push(start); callback(time); rec.busy.push(performance.now() - start); });
  const proto = window.GPUCanvasContext && window.GPUCanvasContext.prototype;
  if (proto) { const original = proto.getCurrentTexture; proto.getCurrentTexture = function () { rec.present.push(performance.now()); return original.apply(this, arguments); }; }
});
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  const ready = await page.evaluate(() => window.__floorReady === true || document.getElementById('app-status')?.dataset.appReady === 'true');
  if (ready) break;
  await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, Number(probeEnv.WARM_MS || 10000)));
const from = await page.evaluate(() => performance.now());
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 40000)));
const result = await page.evaluate((start) => {
  const rec = window.__floorRec;
  const pct = (xs, p) => { const s = xs.slice().sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(p * s.length))] : null; };
  const summary = (xs) => ({ n: xs.length, p50: +(pct(xs, 0.5) ?? 0).toFixed(2), p99: +(pct(xs, 0.99) ?? 0).toFixed(2), max: +Math.max(0, ...xs).toFixed(2) });
  const intervals = (ts) => { const kept = ts.filter((t) => t >= start); const out = []; for (let k = 1; k < kept.length; k++) out.push(kept[k] - kept[k - 1]); return out; };
  const presented = intervals(rec.present);
  const pumpFrames = window.__pumpFrames || null;
  let pump = null;
  if (pumpFrames) { const ms = []; for (let k = 1; k < pumpFrames.length; k += 2) if (pumpFrames[k - 1] >= start) ms.push(pumpFrames[k]); pump = { records: ms.length, ...summary(ms), mean: ms.length ? +(ms.reduce((a, b) => a + b, 0) / ms.length).toFixed(3) : null, tail: pumpFrames.slice(-6) }; }
  return { raf: summary(intervals(rec.raf)), presented: summary(presented), over16: presented.filter((x) => x > 16.7).length, over33: presented.filter((x) => x > 33.4).length, busy: summary(rec.busy.slice(-presented.length)), adapter: window.__floorAdapter || null, pump, workers: window.__pumpWorkers ? { ready: window.__pumpWorkers.ready, count: (window.__pumpWorkers.workers || []).length, built: window.__pumpWorkers.built, failures: (window.__pumpWorkers.failures || []).slice(0, 3) } : null, dataPump: document.getElementById('app-status')?.getAttribute('data-pump') || null, panic: window.__bevyPanic || null };
}, from);
await page.close();
return 'RESULT ' + JSON.stringify(result);
