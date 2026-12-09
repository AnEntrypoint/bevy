'use strict';
const fs = require('fs');
const path = require('path');
const { chromium } = require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');

const root = path.join(__dirname, '..');
const wgsl = fs.readFileSync(path.join(root, 'src', 'platform', 'shaders', 'helpers.wgsl'), 'utf8') + '\n' + fs.readFileSync(path.join(root, 'src', 'platform', 'shaders', 'terrain.wgsl'), 'utf8');

(async () => {
  const results = [];
  const check = (name, cond) => results.push([name, !!cond]);
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium',
    headless: true,
    args: ['--no-sandbox', '--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'],
  });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto('file://' + path.join(root, 'web', 'platform', 'gpu.html'));
    const r = await page.evaluate((src) => window.PlatformGpu.drawTerrainQuad(src), wgsl);
    check('the terrain shader compiles and draws on the device', !r.error && Array.isArray(r.pixel));
    if (r.error) process.stdout.write('gpu error: ' + r.error + '\n');
    const n = [0, 1, 0];
    const light = [0.3, 1.0, 0.2];
    const ll = Math.hypot(...light);
    const dot = Math.max(0, (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / ll);
    const shade = 0.2 + 0.8 * dot;
    const expected = [0.35, 0.6, 0.3].map((c) => c * shade * 255);
    if (r.pixel) {
      const close = expected.every((e, k) => Math.abs(r.pixel[k] - e) <= 4);
      check('the drawn pixel matches the shader formula (lit, shared helper)', close);
      process.stdout.write('pixel ' + r.pixel.join(',') + ' expected ' + expected.map((e) => Math.round(e)).join(',') + '\n');
    }
    await page.goto('file://' + path.join(root, 'web', 'game', 'index.html'));
    const splash = await page.evaluate(() => document.querySelectorAll('[id*="splash" i],[class*="splash" i]').length);
    check('the game loader page has no splash element', splash === 0);
    check('no page errors', errors.length === 0);
  } finally {
    await browser.close();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'PLATFORM_GPU_PASS ' + results.length + '\n' : 'PLATFORM_GPU_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('PLATFORM_GPU_FAIL ' + e.stack + '\n'); process.exit(1); });
