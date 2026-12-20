const page = await context.newPage();
await page.addInitScript(() => {
  const rec = { on: false, frame: 0, calls: [] };
  window.__frameCalls = rec;
  const label = (value) => (value && value.label) || '';
  const wrap = (proto, name, describe) => {
    if (!proto || !proto[name]) return;
    const original = proto[name];
    proto[name] = function () {
      if (rec.on) {
        const entry = { frame: rec.frame, name, detail: describe(this, arguments) };
        if (name === 'mapAsync' || name === 'createBuffer') entry.stack = String(new Error().stack).split('\n').slice(2, 9).map((line) => line.trim().replace(/^at /, '').replace(/\(.*?(wasm-function\[\d+\]).*\)/, '$1').replace(/https?:\/\/[^ )]*\//g, '')).join(' < ');
        rec.calls.push(entry);
      }
      return original.apply(this, arguments);
    };
  };
  const device = window.GPUDevice && window.GPUDevice.prototype;
  const queue = window.GPUQueue && window.GPUQueue.prototype;
  wrap(device, 'createBuffer', (self, args) => [label(args[0]), args[0].size, args[0].usage, !!args[0].mappedAtCreation].join(' '));
  wrap(device, 'createBindGroup', (self, args) => label(args[0]));
  wrap(device, 'createTexture', (self, args) => label(args[0]));
  wrap(device, 'createTextureView', (self, args) => label(args[0]));
  wrap(device, 'createCommandEncoder', (self, args) => label(args[0]));
  wrap(queue, 'writeBuffer', (self, args) => label(args[0]) + ' ' + (args[4] !== undefined ? args[4] : (args[2] && args[2].byteLength)));
  wrap(queue, 'submit', (self, args) => (args[0] || []).map(label).join(','));
  wrap(queue, 'onSubmittedWorkDone', () => '');
  wrap(window.GPUBuffer && window.GPUBuffer.prototype, 'mapAsync', (self) => label(self) + ' ' + self.size + ' ' + self.usage);
  wrap(window.GPUBuffer && window.GPUBuffer.prototype, 'destroy', (self) => label(self) + ' ' + self.size);
  wrap(window.GPUCommandEncoder && window.GPUCommandEncoder.prototype, 'copyBufferToBuffer', (self, args) => label(args[0]) + '>' + label(args[2]));
  wrap(window.GPUCommandEncoder && window.GPUCommandEncoder.prototype, 'beginRenderPass', (self, args) => label(args[0]));
  wrap(window.GPUCommandEncoder && window.GPUCommandEncoder.prototype, 'beginComputePass', (self, args) => label(args[0]));
  wrap(window.GPUCommandEncoder && window.GPUCommandEncoder.prototype, 'resolveQuerySet', () => '');
  wrap(device, 'createSampler', (self, args) => label(args[0]));
  wrap(window.GPUTexture && window.GPUTexture.prototype, 'createView', (self, args) => label(self) + ' > ' + label(args[0]));
  wrap(window.GPUCommandEncoder && window.GPUCommandEncoder.prototype, 'finish', () => '');
  for (const proto of [window.GPURenderPassEncoder && window.GPURenderPassEncoder.prototype, window.GPUComputePassEncoder && window.GPUComputePassEncoder.prototype]) {
    if (!proto) continue;
    for (const name of ['setBindGroup', 'setPipeline', 'setVertexBuffer', 'setIndexBuffer', 'draw', 'drawIndexed', 'drawIndirect', 'drawIndexedIndirect', 'dispatchWorkgroups', 'dispatchWorkgroupsIndirect', 'setViewport', 'setScissorRect', 'setPushConstants', 'end', 'setBlendConstant', 'setStencilReference']) wrap(proto, name, () => '');
  }
  const context = window.GPUCanvasContext && window.GPUCanvasContext.prototype;
  if (context) {
    const current = context.getCurrentTexture;
    context.getCurrentTexture = function () { rec.frame += 1; if (rec.on) rec.calls.push({ frame: rec.frame, name: 'getCurrentTexture', detail: '' }); return current.apply(this, arguments); };
    const configure = context.configure;
    context.configure = function (descriptor) { window.__configureDescriptor = JSON.stringify({ format: descriptor.format, alphaMode: descriptor.alphaMode, usage: descriptor.usage, viewFormats: descriptor.viewFormats, colorSpace: descriptor.colorSpace, toneMapping: descriptor.toneMapping }); return configure.apply(this, arguments); };
  }
});
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  const ready = await page.evaluate(() => window.__floorReady === true || document.getElementById('app-status')?.dataset.appReady === 'true');
  if (ready) break;
  await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, 8000));
await page.evaluate(() => { window.__frameCalls.on = true; });
await new Promise((r) => setTimeout(r, 1000));
const result = await page.evaluate(() => {
  const rec = window.__frameCalls;
  rec.on = false;
  const frames = new Set(rec.calls.map((c) => c.frame));
  const counts = {};
  for (const c of rec.calls) { const key = c.name + ' | ' + c.detail; counts[key] = (counts[key] || 0) + 1; }
  const stacks = {};
  for (const c of rec.calls) if (c.stack) { const key = c.name + ' | ' + c.detail.split(' ')[0]; stacks[key] = stacks[key] || c.stack; }
  const perFrame = Object.entries(counts).map(([k, n]) => [k, +(n / Math.max(1, frames.size)).toFixed(2)]).sort((a, b) => b[1] - a[1]);
  const one = rec.calls.filter((c) => c.frame === [...frames][Math.floor(frames.size / 2)]).map((c) => c.name + ' ' + c.detail);
  const keep = /^(createBuffer|mapAsync|destroy|createTexture|createBindGroup|createSampler|createView|submit|createCommandEncoder) /;
  const commands = {};
  for (const c of rec.calls) if (/^(set|draw|dispatch|end$|writeBuffer|writeTexture|copy|finish|begin)/.test(c.name)) commands[c.name] = (commands[c.name] || 0) + 1;
  const short = (key) => key.replace(/bevy_render::render_resource::/g, '').replace(/bevy_pbr::/g, 'pbr::').slice(0, 110);
  return { frames: frames.size, commandsPerFrame: Object.fromEntries(Object.entries(commands).map(([k, v]) => [k, +(v / frames.size).toFixed(1)])), perFrame: perFrame.filter(([k]) => keep.test(k)).map(([k, v]) => v + ' ' + short(k)).slice(0, 45) };
});
await page.close();
return 'RESULT ' + JSON.stringify(result);
