const fs = require('fs');
const { HEADLESS } = require('./lib/browser-window.cjs');
const path = require('path');

const { chromium } = require(process.env.PLAYWRIGHT_DIR || '/config/.bun/install/cache/playwright-core/1.64.1@@@1');

const [outDir, lanesArg] = process.argv.slice(2);
const base = process.env.RTS_BASE || 'http://127.0.0.1:8092/web/wasm/index.html';
const ticks = Array.from({ length: 21 }, (_, index) => index * 64);
const lanes = (lanesArg || '4.5,12.5,20.5').split(',');
const flags = fs.readFileSync('/data/cache/bin/browser-hwaccel-flags', 'utf8').trim().split(/\s+/);

(async () => {
  const browser = await chromium.launch({ executablePath: '/data/cache/bin/chromium', args: flags, headless: HEADLESS });
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 2 });
  for (const lane of lanes) {
    const dir = path.join(outDir, `lane-${lane}`);
    fs.mkdirSync(dir, { recursive: true });
    for (const tick of ticks) {
      const name = `tick-${String(tick).padStart(4, '0')}`;
      const page = await context.newPage();
      await page.goto(`${base}?backend=webgl2&tick=${tick}&lane=${lane}&still=1`, { waitUntil: 'load', timeout: 120000 });
      await page.waitForFunction(() => window.__rtsReady === true, null, { timeout: 280000, polling: 500 });
      const state = await page.evaluate(() => window.__rtsState);
      await page.locator('canvas').first().screenshot({ path: path.join(dir, `${name}.png`) });
      fs.writeFileSync(path.join(dir, `${name}.json`), state);
      await page.close();
      console.log(`RTS_CAPTURED lane=${lane} ${name} ${state}`);
    }
  }
  await browser.close();
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
