const page = await context.newPage();
await page.addInitScript(() => {
  const rec = { on: false, frames: 0, passes: {} };
  window.__passList = rec;
  const encoder = window.GPUCommandEncoder && window.GPUCommandEncoder.prototype;
  for (const name of ['beginRenderPass', 'beginComputePass']) {
    const original = encoder[name];
    encoder[name] = function (descriptor) {
      if (rec.on) {
        const attachments = descriptor && descriptor.colorAttachments ? descriptor.colorAttachments.filter(Boolean).map((a) => a.loadOp).join('+') : '';
        const depth = descriptor && descriptor.depthStencilAttachment ? 'depth:' + descriptor.depthStencilAttachment.depthLoadOp : '';
        const key = name.replace('begin', '') + ' ' + ((descriptor && descriptor.label) || '?') + ' ' + attachments + ' ' + depth;
        rec.passes[key] = (rec.passes[key] || 0) + 1;
      }
      return original.apply(this, arguments);
    };
  }
  const context = window.GPUCanvasContext && window.GPUCanvasContext.prototype;
  const current = context.getCurrentTexture;
  context.getCurrentTexture = function () { if (rec.on) rec.frames += 1; return current.apply(this, arguments); };
});
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  if (await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true')) break;
  await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, Number(probeEnv.SETTLE_MS || 10000)));
await page.evaluate(() => { window.__passList.on = true; });
await new Promise((r) => setTimeout(r, 3000));
const result = await page.evaluate(() => {
  const rec = window.__passList;
  rec.on = false;
  return { frames: rec.frames, perFrame: Object.entries(rec.passes).map(([k, v]) => [k, +(v / Math.max(1, rec.frames)).toFixed(2)]).sort((a, b) => b[1] - a[1]) };
});
await page.close();
return 'RESULT ' + JSON.stringify(result);
