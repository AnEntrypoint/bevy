const fs = require('fs');
const { decodePng } = require('/workspace/oscraft/scripts/reference/png.mjs');
const [url, dbgPort, outDir] = process.argv.slice(2);
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const log = (m) => { fs.appendFileSync(`${outDir}/capture.log`, `${new Date().toISOString()} ${m}\n`); console.log(m); };
const SETTLE_DEADLINE_MS = 360000;
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  page.on('pageerror', (err) => log(`PAGEERROR ${String(err.message).slice(0, 300)}`));
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  const readAttr = (n) => page.evaluate((name) => document.getElementById('app-status')?.getAttribute(name) ?? null, n).catch(() => 'EVAL');
  await page.waitForFunction(() => document.getElementById('app-status')?.getAttribute('data-app-ready') === 'true', null, { timeout: 240000, polling: 500 });
  log('APP_READY');
  const start = Date.now();
  let last = null;
  for (;;) {
    const pending = await readAttr('data-unsettled');
    if (pending !== last) { log(`UNSETTLED ${pending ?? '(absent)'}`); last = pending; }
    if (pending === null || pending === '' || pending === 'EVAL') break;
    if (Date.now() - start > SETTLE_DEADLINE_MS) { log(`SETTLE_DEADLINE still pending: ${pending}`); fs.writeFileSync(`${outDir}/settle-failed.txt`, pending + '\n'); await browser.close().catch(() => {}); process.exit(4); }
    await new Promise((r) => setTimeout(r, 5000));
  }
  log('SETTLED');
  const adapterInfo = await page.evaluate(async () => {
    if (!navigator.gpu) return { error: 'no navigator.gpu' };
    const a = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
    if (!a) return { error: 'requestAdapter null' };
    const i = a.info ?? {};
    return { vendor: i.vendor ?? '', architecture: i.architecture ?? '', device: i.device ?? '', description: i.description ?? '' };
  }).catch((e) => ({ error: e.message }));
  log(`ADAPTER ${JSON.stringify(adapterInfo)}`);
  fs.writeFileSync(`${outDir}/adapter.json`, JSON.stringify(adapterInfo, null, 2) + '\n');
  await page.waitForTimeout(3000);
  const shot = `${outDir}/ridge-nvidia.png`;
  await page.screenshot({ path: shot });
  const img = decodePng(shot);
  let sum = 0, n = 0, bright = 0;
  for (let y = 0; y < img.h; y += 4) for (let x = 0; x < img.w; x += 4) { const o = x * img.ch; const l = (img.rows[y][o] + img.rows[y][o + 1] + img.rows[y][o + 2]) / 3; sum += l; n++; if (l > 20) bright++; }
  const mean = sum / n;
  log(`STILL ${shot} mean_luma ${mean.toFixed(1)} bright_fraction ${(bright / n).toFixed(3)}`);
  fs.writeFileSync(`${outDir}/still-check.txt`, `mean_luma ${mean.toFixed(1)}\nbright_fraction ${(bright / n).toFixed(3)}\nblack ${mean < 5 ? 'yes' : 'no'}\n`);
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
  log('CAPTURE_DONE');
})().catch((e) => { fs.appendFileSync(`${outDir}/capture.log`, `FAILED ${e.message}\n`); console.error('CAPTURE_FAILED', e.message); process.exit(1); });
