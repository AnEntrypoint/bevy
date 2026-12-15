'use strict';
const path = require('path');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core'); } })();
const { serve } = require('./static-serve.cjs');
const gpuArgs = ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'];
const launch = { executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium', headless: process.env.WITNESS_HEADFUL !== '1' };
(async () => {
  const env = { ICD: process.env.VK_ICD_FILENAMES || '(unset)', DISPLAY: process.env.DISPLAY || '(unset)', chromium: launch.executablePath, args: gpuArgs.join(' ') };
  process.stdout.write('PROBE_ENV ' + JSON.stringify(env) + '\n');
  const srv = await serve(path.join(__dirname, '..'));
  const browser = await chromium.launch({ ...launch, args: ['--no-proxy-server', '--no-sandbox', ...gpuArgs, '--disable-features=WebRtcHideLocalIpsWithMdns'], env: { ...process.env } });
  let failed = false;
  try {
    const context = await browser.newContext();
    for (const role of ['host', 'joiner']) {
      const page = await context.newPage();
      await page.goto(srv.url + '/web/gpu-probe.html', { waitUntil: 'load', timeout: 60000 });
      const result = await page.evaluate(async () => {
        if (!navigator.gpu) return { gpu: false };
        const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }).catch((e) => 'error ' + e.message);
        return { gpu: true, adapter: adapter && adapter.info ? adapter.info.vendor : String(adapter) };
      });
      process.stdout.write('PROBE_PAGE ' + role + ' ' + JSON.stringify(result) + '\n');
      if (!result.gpu || !result.adapter || typeof result.adapter !== 'string' || result.adapter.startsWith('error') || result.adapter === 'null') failed = true;
    }
    const gpuPage = await context.newPage();
    await gpuPage.goto('chrome://gpu', { waitUntil: 'load', timeout: 60000 }).catch(() => {});
    await new Promise((r) => setTimeout(r, 3000));
    const lines = await gpuPage.evaluate(() => document.body.innerText.split('\n').filter((l) => /webgpu|vulkan|gpu compositing/i.test(l)).slice(0, 12)).catch((e) => ['chrome://gpu unreadable ' + e.message]);
    process.stdout.write('PROBE_CHROME_GPU ' + JSON.stringify(lines) + '\n');
  } finally {
    await browser.close();
    await srv.close();
  }
  process.stdout.write(failed ? 'PROBE_FAIL no WebGPU adapter on a page\n' : 'PROBE_PASS\n');
  process.exit(failed ? 1 : 0);
})().catch((e) => { process.stdout.write('PROBE_FAIL ' + e.stack + '\n'); process.exit(1); });
