const fs = require('fs');
const cfg = __CONFIG__;
const page = await context.newPage();
state.page = page;
await page.setViewportSize({ width: 960, height: 540 });
await page.goto(cfg.url, { waitUntil: 'load', timeout: 120000 });
await page.waitForSelector('canvas', { timeout: 240000 });
await page.waitForTimeout(cfg.settleMs);
const adapter = await page.evaluate(async () => {
  if (!navigator.gpu) return { error: 'no navigator.gpu' };
  const a = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
  if (!a) return { error: 'requestAdapter null' };
  const i = a.info ?? {};
  return { vendor: i.vendor ?? '', architecture: i.architecture ?? '', device: i.device ?? '' };
}).catch((e) => ({ error: e.message }));
await page.screenshot({ path: cfg.shot });
fs.writeFileSync(cfg.json, JSON.stringify({ adapter }, null, 2) + '\n');
await page.close();
'DONE ' + JSON.stringify(adapter);
