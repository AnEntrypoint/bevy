'use strict';
const fs = require('fs');
const { RECORDER, MARKS, INSTALL, STATS, GAPS } = require('./wasm-frame-probe.cjs');
const [url, dbgPort, outDir, name] = process.argv.slice(2);
const { chromium } = require('playwright-core');
const log = (m) => { fs.appendFileSync(outDir + '/frame-time.log', new Date().toISOString() + ' ' + m + '\n'); console.log(m); };
(async () => {
  const browser = await chromium.connectOverCDP('http://127.0.0.1:' + dbgPort);
  const context = browser.contexts()[0] ?? await browser.newContext();
  await context.addInitScript({ content: RECORDER });
  await context.addInitScript({ content: MARKS });
  const page = await context.newPage();
  page.on('pageerror', (err) => log('PAGEERROR ' + String(err.message).slice(0, 300)));
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  await page.waitForFunction(() => document.getElementById('app-status')?.dataset.appReady === 'true', null, { timeout: 240000, polling: 200 });
  await page.evaluate('(' + INSTALL + ')()');
  log('APP_READY');
  await page.waitForFunction(() => document.getElementById('app-status')?.dataset.flightDone === 'true', null, { timeout: 280000, polling: 1000 });
  const stats = await page.evaluate('(' + STATS + ')()');
  const gaps = await page.evaluate('(' + GAPS + ')()');
  const adapter = await page.evaluate(async () => {
    const a = navigator.gpu && await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
    const i = a && a.info ? a.info : {};
    return { vendor: i.vendor || '', architecture: i.architecture || '', device: i.device || '' };
  }).catch((e) => ({ error: e.message }));
  fs.writeFileSync(outDir + '/frame-time-' + name + '.json', JSON.stringify({ name, adapter, stats, gaps: Array.isArray(gaps) ? gaps.slice(0, 20) : gaps }, null, 2) + '\n');
  log('FRAME_TIME_DONE ' + JSON.stringify(adapter));
  await page.close().catch(() => {});
})().catch((e) => { log('FRAME_TIME_FAILED ' + e.message); console.error('FRAME_TIME_FAILED', e.message); process.exit(1); });
