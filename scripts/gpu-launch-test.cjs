'use strict';
const path = require('path');
const { HEADLESS } = require('./lib/browser-window.cjs');
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const { serve } = require('./static-serve.cjs');
const gpuArgs = ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'];
(async () => {
  const srv = await serve(path.join(__dirname, '..'));
  const browser = await chromium.launch({ executablePath: '/data/cache/bin/chromium', headless: HEADLESS, args: ['--no-proxy-server', '--no-sandbox', ...gpuArgs], env: { ...process.env } });
  const context = await browser.newContext();
  const mode = process.env.LAUNCH_MODE || 'plain';
  if (mode === 'warm') {
    const warm = await context.newPage();
    await warm.goto(srv.url + '/web/gpu-probe.html', { waitUntil: 'load' });
    await warm.evaluate(async () => { const a = navigator.gpu && (await navigator.gpu.requestAdapter()); return !!a; });
    await warm.close();
  }
  const results = [];
  for (const role of ['host', 'joiner']) {
    const page = await context.newPage();
    await page.goto(srv.url + '/web/gpu-probe.html', { waitUntil: 'load' });
    results.push(role + '=' + await page.evaluate(async () => { const a = navigator.gpu && (await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' })); return a && a.info ? a.info.vendor : String(a); }));
  }
  process.stdout.write('LAUNCH ' + mode + ' ' + results.join(' ') + '\n');
  await browser.close(); await srv.close();
})().catch((e) => { process.stdout.write('LAUNCH_FAIL ' + e.message + '\n'); process.exit(1); });
