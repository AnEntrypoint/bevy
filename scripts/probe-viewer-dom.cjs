const fs = require('fs');
const [url, dbgPort, outDir] = process.argv.slice(2);
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const log = (m) => { fs.appendFileSync(`${outDir}/probe.log`, m + '\n'); console.log(m); };
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  page.on('console', (msg) => log(`CONSOLE ${msg.type()} ${msg.text().slice(0, 300)}`));
  page.on('pageerror', (err) => log(`PAGEERROR ${String(err.message).slice(0, 300)}`));
  await page.goto(url, { waitUntil: 'load', timeout: 120000 }).catch((e) => log(`GOTO ${e.message}`));
  const snap = async (label) => {
    const s = await page.evaluate(() => { const el = document.getElementById('app-status'); if (!el) return 'NO_APP_STATUS'; return Array.from(el.attributes).map((a) => `${a.name}=${a.value.slice(0, 80)}`).join(' | '); }).catch((e) => `EVAL ${e.message}`);
    log(`SNAP ${label} ${s}`);
    return s;
  };
  for (let t = 0; t < 40; t++) {
    await new Promise((r) => setTimeout(r, 5000));
    const s = await snap(`t${t * 5}s`);
    if (String(s).includes('data-app-ready')) break;
  }
  const adapter = await page.evaluate(() => document.getElementById('app-status')?.getAttribute('data-adapter') ?? null).catch(() => 'EVAL');
  log(`ADAPTER_ATTR ${adapter}`);
  await page.screenshot({ path: `${outDir}/probe-still.png` }).catch((e) => log(`SHOT ${e.message}`));
  log('PROBE_DOM_DONE');
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
})().catch((e) => { log(`FAILED ${e.message}`); process.exit(1); });
