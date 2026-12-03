const fs = require('fs');
const [url, dbgPort, outDir, name] = process.argv.slice(2);
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const log = (m) => { fs.appendFileSync(`${outDir}/capture.log`, `${new Date().toISOString()} ${m}\n`); console.log(m); };
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  await page.waitForFunction(() => document.getElementById('app-status')?.getAttribute('data-app-ready') === 'true', null, { timeout: 240000, polling: 500 });
  const start = Date.now();
  for (;;) {
    const pending = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-unsettled') ?? '').catch(() => 'EVAL');
    if (pending === '') break;
    if (Date.now() - start > 360000) { log(`SETTLE_DEADLINE still pending: ${pending}`); await browser.close().catch(() => {}); process.exit(4); }
    await new Promise((r) => setTimeout(r, 5000));
  }
  const adapter = await page.evaluate(async () => { const a = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }); const i = a?.info ?? {}; return { vendor: i.vendor ?? '', architecture: i.architecture ?? '' }; }).catch((e) => ({ error: e.message }));
  fs.writeFileSync(`${outDir}/adapter-${name}.json`, JSON.stringify(adapter, null, 2) + '\n');
  log(`ADAPTER ${JSON.stringify(adapter)}`);
  await page.waitForTimeout(3000);
  const shot = `${outDir}/${name}.png`;
  await page.screenshot({ path: shot });
  log(`SHOT ${shot}`);
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
})().catch((e) => { log(`FAILED ${e.message}`); console.error(e.message); process.exit(1); });
