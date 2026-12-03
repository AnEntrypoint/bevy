const fs = require('fs');
const probe = process.argv.includes('--probe');
const [url, dbgPort, outDir] = process.argv.slice(2).filter((a) => a !== '--probe');
const { chromium } = require(process.env.PLAYWRIGHT_CORE || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  await page.waitForFunction(() => document.getElementById('app-status')?.getAttribute('data-app-ready') === 'true', null, { timeout: 240000, polling: 500 });
  await page.waitForFunction(() => !!document.getElementById('app-status')?.getAttribute('data-adapter'), null, { timeout: 120000, polling: 500 }).catch(() => {});
  const adapter = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-adapter') ?? null);
  await page.waitForFunction(() => document.getElementById('app-status')?.dataset.flightDone === 'true' || document.getElementById('app-status')?.dataset.poseSettled === 'true', null, { timeout: 280000, polling: 1000 });
  const shotAdapter = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-adapter') ?? null);
  if (!shotAdapter && !adapter) { console.error('CAPTURE_FAILED no adapter attribute on #app-status'); process.exit(1); }
  await page.screenshot({ path: `${outDir}/ridge-nvidia.png`, fullPage: false });
  fs.writeFileSync(`${outDir}/adapter.txt`, String(shotAdapter ?? adapter) + '\n');
  console.log('ADAPTER', adapter);
  if (probe) { await browser.close().catch(() => {}); console.log('PROBE_OK'); return; }
  console.log('SHOT', `${outDir}/ridge-nvidia.png`);
  await page.close();
  await browser.close().catch(() => {});
})().catch((e) => { console.error('CAPTURE_FAILED', e.message); process.exit(1); });
