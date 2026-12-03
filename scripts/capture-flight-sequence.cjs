const fs = require('fs');
const [url, dbgPort, outDir, count, gapMs] = process.argv.slice(2);
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const log = (m) => { fs.appendFileSync(`${outDir}/sequence.log`, `${new Date().toISOString()} ${m}\n`); console.log(m); };
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  await page.waitForFunction(() => document.getElementById('app-status')?.getAttribute('data-app-ready') === 'true', null, { timeout: 240000, polling: 500 });
  const adapter = await page.evaluate(async () => { const a = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }); const i = a?.info ?? {}; return `${i.vendor ?? ''} ${i.architecture ?? ''}`.trim(); }).catch((e) => `error ${e.message}`);
  fs.writeFileSync(`${outDir}/adapter.txt`, adapter + '\n');
  log(`ADAPTER ${adapter}`);
  for (let k = 0; k < Number(count); k++) {
    const flightDone = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-flight-done') ?? 'no').catch(() => 'eval');
    const shot = `${outDir}/frame-${String(k).padStart(2, '0')}.png`;
    await page.screenshot({ path: shot });
    log(`FRAME ${k} ${shot} flight_done=${flightDone}`);
    if (flightDone === 'true') break;
    await new Promise((r) => setTimeout(r, Number(gapMs)));
  }
  log('SEQUENCE_DONE');
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
})().catch((e) => { log(`FAILED ${e.message}`); console.error(e.message); process.exit(1); });
