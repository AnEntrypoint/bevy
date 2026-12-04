const fs = require('fs');
const [dbgPort, outDir] = process.argv.slice(2);
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  const page = await context.newPage();
  await page.goto('about:blank');
  const probe = await page.evaluate(() => {
    const out = {};
    for (const kind of ['webgl', 'webgl2']) {
      const c = document.createElement('canvas'); c.width = 64; c.height = 64;
      const gl = c.getContext(kind);
      if (!gl) { out[kind] = null; continue; }
      const d = gl.getExtension('WEBGL_debug_renderer_info');
      out[kind] = { renderer: d ? gl.getParameter(d.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER), version: gl.getParameter(gl.VERSION) };
    }
    out.webgpu = !!navigator.gpu;
    return out;
  });
  const cdp = await page.context().newCDPSession(page);
  const info = await cdp.send('SystemInfo.getInfo').catch((e) => ({ error: e.message }));
  const gpu = info.gpu ? { devices: info.gpu.devices, featureStatus: info.gpu.featureStatus, driverBugWorkarounds: info.gpu.driverBugWorkarounds, auxAttributes: info.gpu.auxAttributes } : info;
  fs.writeFileSync(`${outDir}/gpu-probe.json`, JSON.stringify({ probe, gpu }, null, 2));
  console.log('PROBE', JSON.stringify(probe));
  console.log('GPU_DEVICES', JSON.stringify(info.gpu ? info.gpu.devices : info.error));
  console.log('FEATURE_STATUS', JSON.stringify(info.gpu ? info.gpu.featureStatus : null).slice(0, 1200));
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
})().catch((e) => { console.error('FAILED ' + e.message); process.exit(1); });
