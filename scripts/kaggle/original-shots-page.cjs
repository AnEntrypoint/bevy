'use strict';
const { chromium } = require('playwright-core');
const { writeFileSync } = require('node:fs');

const [, , address, out] = process.argv;
const SOFTWARE = ['--no-sandbox', '--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--use-angle=vulkan', '--use-vulkan=swiftshader', '--use-webgpu-adapter=swiftshader', '--enable-unsafe-swiftshader'];
const WITHIN_MS = 900000;
const SHOT_MS = 240000;
const pause = (ms) => new Promise((done) => setTimeout(done, ms));

(async () => {
  const seen = { address, console: [], shots: {} };
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true, args: SOFTWARE });
  const began = Date.now();
  const save = () => writeFileSync(out + '.json', JSON.stringify(seen, null, 1));
  try {
    const page = await browser.newPage({ viewport: { width: 960, height: 540 } });
    page.on('console', (message) => { if (seen.console.length < 60) seen.console.push(message.text().slice(0, 240)); });
    const shot = async (name) => {
      await page.screenshot({ path: out + '-' + name + '.jpg', type: 'jpeg', quality: 82, timeout: SHOT_MS });
      seen.shots[name] = { atMs: Date.now() - began, clock: new Date().toISOString(), frames: await page.evaluate(() => window.__framesSeen ?? null) };
      save();
    };
    await page.addInitScript(() => { window.__framesSeen = 0; const step = () => { window.__framesSeen++; requestAnimationFrame(step); }; requestAnimationFrame(step); });
    await page.goto(address, { waitUntil: 'domcontentloaded', timeout: WITHIN_MS });
    await page.waitForSelector('html.spawn-world-shown', { state: 'attached', timeout: WITHIN_MS }).catch((error) => { seen.fault = error.message.slice(0, 300); });
    seen.shownMs = Date.now() - began;
    await shot('start');
    await pause(10000);
    await shot('soon');
    await pause(20000);
    await shot('later');
    await page.mouse.move(480, 270);
    await page.keyboard.down('KeyW');
    await pause(5000);
    await page.keyboard.up('KeyW');
    await shot('walked');
    await page.mouse.down({ button: 'right' });
    await page.mouse.move(680, 270, { steps: 8 });
    await page.mouse.up({ button: 'right' });
    await pause(3000);
    await shot('turned');
  } catch (error) {
    seen.fault = String(error.message).slice(0, 400);
  } finally {
    save();
    await browser.close().catch(() => null);
  }
})();
