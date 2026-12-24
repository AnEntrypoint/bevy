'use strict';
const path = require('path');
const { HEADLESS } = require('./lib/browser-window.cjs');
const { chromium } = require('playwright-core');

const url = process.argv[2] || 'https://lanmower.github.io/oscraft/';
const out = path.resolve(process.argv[3] || path.join(require('os').tmpdir(), 'live-match'));
const chromePath = process.env.CHROME_PATH || undefined;
const results = [];
const check = (name, cond) => results.push([name, !!cond]);
const fill = { x: 116, y: 107 };
const start = { x: 116, y: 149 };

(async () => {
  const browser = await chromium.launch({ headless: HEADLESS, executablePath: chromePath, args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--ignore-gpu-blocklist'] });
  const errors = [];
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
    const page = await context.newPage();
    await require('./lib/game-renderer.cjs').watchPage(page);
    page.on('pageerror', (e) => errors.push(String(e).slice(0, 240)));
    await page.goto(url, { waitUntil: 'load', timeout: 120000 });
    const ready = await page.waitForFunction(() => document.body && document.body.dataset.appReady === 'true', null, { timeout: 240000, polling: 1000 }).then(() => true, () => false);
    check('the page reports appReady', ready);
    await page.waitForTimeout(8000);
    const lobby = await page.screenshot({ type: 'png' });
    await require('fs').promises.mkdir(out, { recursive: true });
    await require('fs').promises.writeFile(path.join(out, 'lobby.png'), lobby);
    await page.mouse.click(fill.x, fill.y);
    await page.waitForTimeout(3000);
    await page.mouse.click(start.x, start.y);
    await page.waitForTimeout(25000);
    const match = await page.screenshot({ type: 'png' });
    await require('fs').promises.writeFile(path.join(out, 'match.png'), match);
    check('the start click changed the screen (the match is drawn, not the lobby)', match.length > 20 * lobby.length);
    check('the match screenshot is not blank', match.length > 200000);
    check('no page error', errors.length === 0);
    if (errors.length) process.stdout.write('pageerrors ' + JSON.stringify(errors) + '\n');
  } catch (e) {
    check('the witness ran to the end (' + String(e).slice(0, 160) + ')', false);
  } finally {
    await browser.close();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'LIVE_MATCH_PASS ' + results.length + '\n' : 'LIVE_MATCH_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})();
