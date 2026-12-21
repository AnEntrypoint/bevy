const page = await context.newPage();
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  if (await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true' || window.__floorReady === true)) break;
  await new Promise((r) => setTimeout(r, 250));
}
await new Promise((r) => setTimeout(r, Number(probeEnv.SETTLE_MS || 2000)));
await page.evaluate(() => {
  const ring = new Array(400).fill(null);
  let slot = 0;
  const gaps = [];
  let last = performance.now();
  const channel = new MessageChannel();
  channel.port1.onmessage = () => {
    const now = performance.now();
    gaps.push(now - last);
    ring[slot] = Array.from({ length: 1500 }, (_, i) => ({ i, slot }));
    slot = (slot + 1) % ring.length;
    last = performance.now();
    channel.port2.postMessage(0);
  };
  channel.port2.postMessage(0);
  window.__gapLog = gaps;
});
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 30000)));
const result = await page.evaluate(() => {
  const gaps = window.__gapLog.slice(50);
  const sorted = [...gaps].sort((a, b) => b - a);
  return { messages: gaps.length, over5: gaps.filter((g) => g > 5).length, over10: gaps.filter((g) => g > 10).length, top: sorted.slice(0, 12).map((g) => +g.toFixed(1)), sumOver5: +gaps.filter((g) => g > 5).reduce((a, b) => a + b, 0).toFixed(0) };
});
await page.close();
return 'RESULT ' + JSON.stringify(result);
