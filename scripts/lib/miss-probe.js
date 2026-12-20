const page = await context.newPage();
await page.addInitScript(() => {
  const rec = { present: [], raf: [], events: [], on: true };
  window.__missProbe = rec;
  const note = (kind, extra) => { rec.events.push([performance.now(), kind, extra || 0]); };
  const nativeRaf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => nativeRaf((time) => { const start = performance.now(); callback(time); rec.raf.push([start, performance.now() - start]); });
  const wrap = (proto, name, measure) => {
    if (!proto || !proto[name]) return;
    const original = proto[name];
    proto[name] = function () { note(name, measure ? measure(arguments) : 0); return original.apply(this, arguments); };
  };
  const device = window.GPUDevice && window.GPUDevice.prototype;
  for (const name of ['createBuffer', 'createBindGroup', 'createTexture', 'createTextureView', 'createSampler', 'createShaderModule', 'createRenderPipeline', 'createComputePipeline', 'createRenderPipelineAsync', 'createComputePipelineAsync', 'createCommandEncoder', 'createQuerySet']) wrap(device, name, name === 'createBuffer' ? (args) => args[0].size : null);
  const queue = window.GPUQueue && window.GPUQueue.prototype;
  wrap(queue, 'writeBuffer', (args) => (args[4] !== undefined ? args[4] : (args[2] && args[2].byteLength) || 0));
  wrap(queue, 'writeTexture', (args) => (args[1] && args[1].byteLength) || 0);
  rec.uploads = [];
  if (queue && queue.writeTexture) {
    const write = queue.writeTexture;
    queue.writeTexture = function (destination, data, layout, size) {
      const bytes = (data && data.byteLength) || 0;
      if (bytes >= 65536) rec.uploads.push([performance.now(), 'write', bytes, (destination.texture && destination.texture.label) || '', destination.texture ? destination.texture.width + 'x' + destination.texture.height + 'x' + destination.texture.depthOrArrayLayers + ' ' + destination.texture.format + ' mip' + (destination.mipLevel || 0) : '']);
      return write.apply(this, arguments);
    };
  }
  if (device && device.createTexture) {
    const create = device.createTexture;
    device.createTexture = function (descriptor) {
      const size = descriptor.size;
      rec.uploads.push([performance.now(), 'create', 0, descriptor.label || '', JSON.stringify(size) + ' ' + descriptor.format + ' mips' + (descriptor.mipLevelCount || 1)]);
      return create.apply(this, arguments);
    };
  }
  wrap(queue, 'submit', (args) => (args[0] || []).length);
  wrap(window.GPUBuffer && window.GPUBuffer.prototype, 'mapAsync');
  wrap(window.GPUBuffer && window.GPUBuffer.prototype, 'destroy');
  wrap(window.GPUTexture && window.GPUTexture.prototype, 'createView');
  const context = window.GPUCanvasContext && window.GPUCanvasContext.prototype;
  if (context) {
    const current = context.getCurrentTexture;
    context.getCurrentTexture = function () { rec.present.push(performance.now()); return current.apply(this, arguments); };
  }
  const NativeWorker = window.Worker;
  rec.busy = [];
  window.Worker = function (...args) {
    const worker = new NativeWorker(...args);
    const started = new Map();
    worker.addEventListener('message', (event) => {
      const data = event.data;
      note('workerMessage', data && data.bytes ? data.bytes.byteLength : 0);
      if (data && started.has(data.id)) { rec.busy.push([started.get(data.id), performance.now()]); started.delete(data.id); }
    });
    const post = worker.postMessage.bind(worker);
    worker.postMessage = (message, transfer) => { note('workerPost', 0); if (message && message.id !== undefined) started.set(message.id, performance.now()); return post(message, transfer); };
    return worker;
  };
  window.Worker.prototype = NativeWorker.prototype;
  const handler = Object.getOwnPropertyDescriptor(NativeWorker.prototype, 'onmessage') || Object.getOwnPropertyDescriptor(EventTarget.prototype, 'onmessage');
  if (handler && handler.set) {
    Object.defineProperty(NativeWorker.prototype, 'onmessage', {
      configurable: true,
      get() { return handler.get.call(this); },
      set(fn) { handler.set.call(this, fn && function (event) { const start = performance.now(); const result = fn.call(this, event); note('workerHandler', performance.now() - start); return result; }); },
    });
  }
  try { new PerformanceObserver((list) => { for (const entry of list.getEntries()) rec.events.push([entry.startTime, 'longtask', entry.duration]); }).observe({ type: 'longtask', buffered: true }); } catch (_) {}
});
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  if (await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true')) break;
  await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, 10000));
const from = await page.evaluate(() => performance.now());
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 30000)));
const result = await page.evaluate((start) => {
  const rec = window.__missProbe;
  const pump = window.__pumpFrames || [];
  const presents = rec.present.filter((t) => t >= start);
  const kinds = [...new Set(rec.events.map((e) => e[1]))];
  const intervals = [];
  for (let k = 1; k < presents.length; k++) {
    const [a, b] = [presents[k - 1], presents[k]];
    const row = { at: a, dt: b - a, counts: {}, sums: {}, raf: 0, pump: 0 };
    for (const [t, kind, extra] of rec.events) if (t >= a && t < b) { row.counts[kind] = (row.counts[kind] || 0) + 1; row.sums[kind] = (row.sums[kind] || 0) + extra; }
    for (const [t, d] of rec.raf) if (t >= a && t < b) row.raf += d;
    for (let p = 1; p < pump.length; p += 2) if (pump[p - 1] >= a && pump[p - 1] < b) row.pump += pump[p];
    row.workerBusy = 0;
    for (const [s, e] of rec.busy) row.workerBusy += Math.max(0, Math.min(e, b) - Math.max(s, a - 16));
    intervals.push(row);
  }
  const missed = intervals.filter((r) => r.dt > 25);
  const normal = intervals.filter((r) => r.dt <= 25);
  const mean = (rows, f) => rows.length ? +(rows.reduce((s, r) => s + f(r), 0) / rows.length).toFixed(2) : null;
  const features = {};
  for (const kind of kinds) {
    features[kind] = { missedCount: mean(missed, (r) => r.counts[kind] || 0), normalCount: mean(normal, (r) => r.counts[kind] || 0), missedSum: mean(missed, (r) => r.sums[kind] || 0), normalSum: mean(normal, (r) => r.sums[kind] || 0), missedWith: missed.filter((r) => r.counts[kind]).length, normalWith: normal.filter((r) => r.counts[kind]).length };
  }
  const prev = (rows) => rows.map((r) => intervals[intervals.indexOf(r) - 1]).filter(Boolean);
  const bigUpload = (r) => rec.uploads.some(([t]) => t >= r.at - 20 && t < r.at + r.dt);
  const causes = { upload: 0, pump: 0, longRaf: 0, none: 0 };
  for (const r of missed) {
    if (bigUpload(r)) causes.upload++;
    else if (r.pump > 2 || (intervals[intervals.indexOf(r) - 1] || {}).pump > 2) causes.pump++;
    else if (r.raf > 12) causes.longRaf++;
    else causes.none++;
  }
  const uploadsIn = rec.uploads.filter(([t]) => t >= start);
  const uploadSummary = {};
  for (const [, kind, bytes, label, shape] of uploadsIn) { const key = kind + ' ' + label + ' ' + shape; uploadSummary[key] = uploadSummary[key] || [0, 0]; uploadSummary[key][0]++; uploadSummary[key][1] += bytes; }
  const uploadsMissed = uploadsIn.filter(([t]) => missed.some((r) => t >= r.at - 20 && t < r.at + r.dt)).length;
  return {
    n: intervals.length, missed: missed.length,
    p99: (() => { const s = intervals.map((r) => r.dt).sort((x, y) => x - y); return s.length ? +s[Math.floor(s.length * 0.99)].toFixed(2) : null; })(),
    raf: { missed: mean(missed, (r) => r.raf), normal: mean(normal, (r) => r.raf), missedPrev: mean(prev(missed), (r) => r.raf) },
    pump: { missed: mean(missed, (r) => r.pump), normal: mean(normal, (r) => r.pump), missedPrev: mean(prev(missed), (r) => r.pump) },
    workerBusy: { missed: mean(missed, (r) => r.workerBusy), normal: mean(normal, (r) => r.workerBusy), missedIdle: missed.filter((r) => r.workerBusy === 0).length, normalIdle: normal.filter((r) => r.workerBusy === 0).length },
    causes, uploadsMissed, uploadsTotal: uploadsIn.length, uploads: Object.entries(uploadSummary).slice(0, 25),
    featuresKept: Object.fromEntries(Object.entries(features).filter(([k]) => /write|createTexture|createBuffer|worker/.test(k))),
    worstDt: missed.slice().sort((x, y) => y.dt - x.dt).slice(0, 12).map((r) => [+r.dt.toFixed(1), +r.raf.toFixed(1), +r.pump.toFixed(1), bigUpload(r) ? 'U' : '-']),
    worstDetail: missed.sort((x, y) => y.dt - x.dt).slice(0, 0).map((r) => ({ dt: +r.dt.toFixed(1), raf: +r.raf.toFixed(1), pump: +r.pump.toFixed(1), c: r.counts, s: Object.fromEntries(Object.entries(r.sums).filter(([k]) => /write|create|worker|long/.test(k)).map(([k, v]) => [k, Math.round(v)])) })),
  };
}, from);
await page.close();
return 'RESULT ' + JSON.stringify(result);
