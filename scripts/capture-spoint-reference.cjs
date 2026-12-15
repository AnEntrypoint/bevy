'use strict';
const fs = require('fs');
const { decodePng } = require('/workspace/oscraft/scripts/reference/png.mjs');
const [url, dbgPort, outDir, name] = process.argv.slice(2);
const { chromium } = require('playwright-core');
const log = (m) => { fs.appendFileSync(outDir + '/spoint-capture.log', new Date().toISOString() + ' ' + m + '\n'); console.log(m); };
(async () => {
  const browser = await chromium.connectOverCDP('http://127.0.0.1:' + dbgPort);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  page.on('pageerror', (err) => log('PAGEERROR ' + String(err.message).slice(0, 300)));
  await page.setViewportSize({ width: Number(process.env.SPOINT_W || 960), height: Number(process.env.SPOINT_H || 540) });
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  await page.waitForSelector('canvas', { timeout: 240000 });
  log('CANVAS');
  await page.waitForTimeout(Number(process.env.SPOINT_SETTLE_MS || 60000));
  const adapter = await page.evaluate(async () => {
    if (!navigator.gpu) return { error: 'no navigator.gpu' };
    const a = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
    if (!a) return { error: 'requestAdapter null' };
    const i = a.info ?? {};
    return { vendor: i.vendor ?? '', architecture: i.architecture ?? '', device: i.device ?? '' };
  }).catch((e) => ({ error: e.message }));
  log('ADAPTER ' + JSON.stringify(adapter));
  fs.writeFileSync(outDir + '/spoint-adapter.json', JSON.stringify(adapter, null, 2) + '\n');
  const shot = outDir + '/spoint-' + name + '.png';
  await page.screenshot({ path: shot });
  const img = decodePng(shot);
  let sum = 0, n = 0;
  for (let y = 0; y < img.h; y += 4) for (let x = 0; x < img.w; x += 4) { const o = x * img.ch; sum += (img.rows[y][o] + img.rows[y][o + 1] + img.rows[y][o + 2]) / 3; n++; }
  log('STILL ' + shot + ' mean_luma ' + (sum / n).toFixed(1));
  await page.close().catch(() => {});
  log('SPOINT_CAPTURE_DONE');
})().catch((e) => { log('FAILED ' + e.message); console.error('SPOINT_CAPTURE_FAILED', e.message); process.exit(1); });
