'use strict';
const fs = require('fs');
const path = require('path');
const { chromium } = require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const { serve } = require('./static-serve.cjs');

const [outDir, band, ticksArg] = process.argv.slice(2);
if (!outDir || !band || !ticksArg) {
  console.error('usage: rts-capture-band.cjs <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>');
  process.exit(2);
}
const cdpUrl = process.env.CDP_URL;
if (!cdpUrl) {
  console.error('CAPTURE_REFUSED CDP_URL is required: browsers run through the playwriter project browser');
  process.exit(2);
}
const ticks = ticksArg.split(',').map(Number);
const pack = process.env.RTS_PACK || 'moba';

(async () => {
  fs.mkdirSync(outDir, { recursive: true });
  const srv = await serve(path.join(__dirname, '..'));
  const browser = await chromium.connectOverCDP(cdpUrl);
  const context = browser.contexts()[0] || (await browser.newContext());
  let captured = 0;
  for (const tick of ticks) {
    const page = await context.newPage();
    await page.bringToFront();
    const cdp = await context.newCDPSession(page);
    await cdp.send('Emulation.setDeviceMetricsOverride', { width: 2560, height: 1440, deviceScaleFactor: 1, mobile: false });
    const url = srv.url + '/web/wasm-rts/index.html?backend=webgl2&tick=' + tick + '&pack=' + pack + '&band=' + encodeURIComponent(band) + '&still=1' + (process.env.RTS_EXTRA || '');
    await page.goto(url, { waitUntil: 'commit', timeout: 120000 });
    await page.waitForFunction(() => window.__rtsReady === true, null, { timeout: 280000, polling: 500 });
    await page.waitForTimeout(Number(process.env.RTS_SETTLE_MS || 3000));
    const state = await page.evaluate(() => window.__rtsState);
    const shot = await cdp.send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: 2560, height: 1440, scale: 1 } });
    const name = 'tick-' + String(tick).padStart(4, '0');
    fs.writeFileSync(path.join(outDir, name + '.png'), Buffer.from(shot.data, 'base64'));
    fs.writeFileSync(path.join(outDir, name + '.json'), state);
    captured += 1;
    console.log('RTS_CAPTURED pack=' + pack + ' band=' + band + ' ' + name + ' ' + String(state).slice(0, 240));
    await page.close();
  }
  srv.close();
  console.log('CAPTURED ' + captured + ' of ' + ticks.length);
  process.exit(captured === ticks.length ? 0 : 5);
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
