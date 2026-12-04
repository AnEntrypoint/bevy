const fs = require('fs');
const [url, dbgPort, outDir, gapMs] = process.argv.slice(2);
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const log = (m) => { fs.appendFileSync(`${outDir}/pair.log`, `${new Date().toISOString()} ${m}\n`); console.log(m); };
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
    if (Date.now() - start > 360000) {
      const bake = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-tree-bake') ?? 'absent').catch(() => 'eval');
      log(`SETTLE_DEADLINE still pending: ${pending} tree_bake: ${bake}`);
      if (process.env.ALLOW_UNSETTLED !== '1') { await browser.close().catch(() => {}); process.exit(4); }
      fs.writeFileSync(`${outDir}/unsettled.txt`, pending + '\n');
      break;
    }
    await new Promise((r) => setTimeout(r, 5000));
  }
  const flight = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-flight-done') ?? 'absent').catch(() => 'EVAL');
  log(`SETTLED flight_done=${flight}`);
  for (const k of [0, 1]) {
    if (k === 1) await new Promise((r) => setTimeout(r, Number(gapMs)));
    const shot = `${outDir}/pair-${k}.png`;
    await page.screenshot({ path: shot });
    log(`PAIR ${k} ${shot}`);
  }
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
  log('PAIR_DONE');
})().catch((e) => { fs.appendFileSync(`${outDir}/pair.log`, `FAILED ${e.message}\n`); console.error(e.message); process.exit(1); });
