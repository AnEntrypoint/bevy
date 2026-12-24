'use strict';
const fs = require('fs');
const { HEADLESS } = require('./lib/browser-window.cjs');
const path = require('path');
const { chromium } = require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const { serve } = require('./static-serve.cjs');

const root = path.join(__dirname, '..');
const wgsl = fs.readFileSync(path.join(root, 'src', 'platform', 'shaders', 'helpers.wgsl'), 'utf8') + '\n' + fs.readFileSync(path.join(root, 'src', 'platform', 'shaders', 'terrain.wgsl'), 'utf8');
const vendorPattern = { amd: /amd|radeon/i, nvidia: /nvidia/i }[(process.env.EXPECT_GPU || '').toLowerCase()];

(async () => {
  const results = [];
  const check = (name, cond) => results.push([name, !!cond]);
  const srv = await serve(root);
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium',
    headless: HEADLESS,
    args: ['--no-sandbox', '--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'],
  });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(srv.url + '/web/platform/gpu.html');
    check('the page script loaded', (await page.evaluate(() => typeof window.PlatformGpu)) === 'object');
    const r = await page.evaluate((src) => window.PlatformGpu.drawTerrainQuad(src), wgsl);
    check('the terrain shader compiles and draws on the device', !r.error && Array.isArray(r.pixel));
    if (r.error) process.stdout.write('gpu error: ' + r.error + '\n');
    process.stdout.write('adapter ' + JSON.stringify(r.adapter || {}) + '\n');
    check('the drawn adapter is the expected GPU (' + (process.env.EXPECT_GPU || 'unset') + ')', !!vendorPattern && vendorPattern.test(JSON.stringify(r.adapter || {})));
    const n = [0, 1, 0];
    const light = [0.3, 1.0, 0.2];
    const dot = Math.max(0, (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / Math.hypot(...light));
    const shade = 0.2 + 0.8 * dot;
    const expected = [0.35, 0.6, 0.3].map((c) => c * shade * 255);
    if (r.pixel) {
      check('the drawn pixel matches the shader formula (lit, shared helper)', expected.every((e, k) => Math.abs(r.pixel[k] - e) <= 4));
      process.stdout.write('pixel ' + r.pixel.join(',') + ' expected ' + expected.map((e) => Math.round(e)).join(',') + '\n');
    }
    await page.goto(srv.url + '/web/game/index.html');
    const splash = await page.evaluate(() => document.querySelectorAll('[id*="splash" i],[class*="splash" i]').length);
    check('the game loader page has no splash element', splash === 0);
    check('no page errors', errors.length === 0);
  } finally {
    await browser.close();
    await srv.close();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'PLATFORM_GPU_PASS ' + results.length + '\n' : 'PLATFORM_GPU_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('PLATFORM_GPU_FAIL ' + e.stack + '\n'); process.exit(1); });
