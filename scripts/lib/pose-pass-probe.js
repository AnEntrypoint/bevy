const page = await context.newPage();
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const settleBy = Date.now() + Number(probeEnv.SETTLE_MS || 240000);
let settled = false;
while (Date.now() < settleBy) {
  settled = await page.evaluate(() => document.getElementById('app-status')?.dataset.poseSettled === 'true');
  if (settled) break;
  await new Promise((r) => setTimeout(r, 1000));
}
await new Promise((r) => setTimeout(r, 3000));
const from = await page.evaluate(() => performance.now());
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 12000)));
const result = await page.evaluate((start) => {
  const samples = (window.__gpuPassTimer?.samples || []).filter((s) => s.at >= start);
  const passes = {};
  for (const s of samples) for (const [label, ms] of Object.entries(s.passes)) passes[label] = (passes[label] || 0) + ms / samples.length;
  const totals = samples.map((s) => s.total).sort((a, b) => a - b);
  for (const label of Object.keys(passes)) passes[label] = +passes[label].toFixed(3);
  return { samples: samples.length, totalP50: totals.length ? +totals[Math.floor(totals.length / 2)].toFixed(3) : null, passes, panic: window.__bevyPanic || null };
}, from);
await page.close();
return 'RESULT ' + JSON.stringify({ settled, ...result });
