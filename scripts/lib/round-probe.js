const page = await context.newPage();
await page.addInitScript(() => {
  const presents = [];
  window.__roundPresents = presents;
  const context = window.GPUCanvasContext && window.GPUCanvasContext.prototype;
  if (context) {
    const current = context.getCurrentTexture;
    context.getCurrentTexture = function () { presents.push(performance.now()); return current.apply(this, arguments); };
  }
});
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
let ready = false;
while (Date.now() < readyBy) {
  ready = await page.evaluate(() => window.__floorReady === true || document.getElementById('app-status')?.dataset.appReady === 'true');
  if (ready) break;
  await new Promise((r) => setTimeout(r, 250));
}
const pageQuery = new URL(probeEnv.URL).searchParams;
const settleMs = Number(pageQuery.get('_settle') ?? probeEnv.SETTLE_MS ?? 8000);
const holdMs = Number(pageQuery.get('_hold') ?? probeEnv.HOLD_MS ?? 15000);
await new Promise((r) => setTimeout(r, settleMs));
const from = await page.evaluate(() => performance.now());
await new Promise((r) => setTimeout(r, holdMs));
const to = await page.evaluate(() => performance.now());
await new Promise((r) => setTimeout(r, 400));
const result = await page.evaluate(([start, end]) => {
  const presents = window.__roundPresents.filter((t) => t >= start && t <= end);
  const intervals = presents.slice(1).map((t, k) => t - presents[k]);
  const sorted = intervals.slice().sort((a, b) => a - b);
  const at = (p) => (sorted.length ? +sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))].toFixed(2) : null);
  return { n: intervals.length, p50: at(0.5), p99: at(0.99), max: sorted.length ? +sorted[sorted.length - 1].toFixed(1) : null, missed: intervals.filter((dt) => dt > 25).length, over33: intervals.filter((dt) => dt > 33.4).length, over50: intervals.filter((dt) => dt > 50).length, panic: window.__bevyPanic || null };
}, [from, to]);
await page.close();
return 'RESULT ' + JSON.stringify({ ready, ...result });
