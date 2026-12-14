'use strict';
const { chromium } = require('playwright-core');
const out = process.argv[2];
const url = process.argv[3];
(async () => {
  const browser = await chromium.launch({ headless: true, executablePath: '/data/cache/bin/chromium', args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--ignore-gpu-blocklist'] });
  const logs = [];
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
    const page = await context.newPage();
    page.on('console', (m) => logs.push('console ' + m.type() + ' ' + m.text().slice(0, 240)));
    page.on('pageerror', (e) => logs.push('pageerror ' + String(e).slice(0, 240)));
    page.on('response', (r) => { if (r.status() >= 400) logs.push('http ' + r.status() + ' ' + r.url().slice(0, 160)); });
    await page.goto(url, { waitUntil: 'load', timeout: 120000 });
    await page.waitForFunction(() => document.body && document.body.dataset.appReady === 'true', null, { timeout: 240000, polling: 1000 }).catch((e) => logs.push('appReady wait: ' + String(e).slice(0, 120)));
    await page.waitForTimeout(8000);
    await page.screenshot({ path: out + '-1-start.png' });
    await page.mouse.click(116, 107);
    await page.waitForTimeout(3000);
    await page.screenshot({ path: out + '-2-filled.png' });
    await page.mouse.click(116, 149);
    await page.waitForTimeout(25000);
    await page.screenshot({ path: out + '-3-match.png' });
    console.log('LIVE_DONE');
  } catch (e) {
    logs.push('script: ' + String(e).slice(0, 300));
  } finally {
    console.log(JSON.stringify(logs.slice(0, 60), null, 1));
    await browser.close();
  }
})();
