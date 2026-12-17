window.__rafCalls = [];
const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window);
window.requestAnimationFrame = (callback) => nativeRequestAnimationFrame((time) => {
  const startMs = Date.now();
  const startPerf = performance.now();
  const frame = { lag: startPerf - time, cpu: 0, done: null };
  try {
    return callback(time);
  } finally {
    frame.cpu = performance.now() - startPerf;
    window.__frameTiming.push(frame);
    if (window.__frameTiming.length > 240) window.__frameTiming.shift();
    if (window.__gpuDevice) window.__gpuDevice.queue.onSubmittedWorkDone().then(() => { frame.done = performance.now() - startPerf; });
    const endMs = Date.now();
    if (endMs - startMs > 20 && window.__rafCalls.length < 16) window.__rafCalls.push({ startMs, endMs });
  }
});
const rafLog = { frames: 0, gaps: [], last: null, samples: [] };
const displayInfo = () => {
  const canvas = document.getElementById('bevy-canvas');
  const samples = rafLog.samples;
  const intervals = [];
  for (let i = 1; i < samples.length; i += 1) intervals.push(samples[i] - samples[i - 1]);
  intervals.sort((a, b) => a - b);
  const median = intervals.length ? intervals[Math.floor(intervals.length / 2)] : null;
  return {
    clearOnly: new URLSearchParams(location.search).get('clearonly') === '1',
    devicePixelRatio: window.devicePixelRatio,
    cssWidth: canvas ? canvas.clientWidth : null,
    cssHeight: canvas ? canvas.clientHeight : null,
    backingWidth: canvas ? canvas.width : null,
    backingHeight: canvas ? canvas.height : null,
    presentMode: 'AutoVsync (Bevy default; the window config does not set present_mode)',
    medianIntervalMs: median,
    refreshHz: median ? 1000 / median : null,
    frameTiming: (() => {
      const recent = (window.__frameTiming || []).slice(-120);
      const med = (values) => { const sorted = values.slice().sort((a, b) => a - b); return sorted.length ? sorted[Math.floor(sorted.length / 2)] : null; };
      const dones = recent.map((f) => f.done).filter((v) => v !== null);
      return { n: recent.length, lagMedian: med(recent.map((f) => f.lag)), cpuMedian: med(recent.map((f) => f.cpu)), doneMedian: med(dones), doneMax: dones.length ? Math.max(...dones) : null, doneCount: dones.length };
    })(),
    sampleCount: intervals.length,
  };
};
window.__rafLog = rafLog;
const rafTick = (time) => {
  const epoch = performance.timeOrigin + time;
  rafLog.frames += 1;
  rafLog.samples.push(epoch);
  if (rafLog.samples.length > 121) rafLog.samples.shift();
  if (rafLog.last !== null) {
    const gap = epoch - rafLog.last;
    if (gap > 40 && rafLog.gaps.length < 64) rafLog.gaps.push({ at: rafLog.last, gapMs: gap });
  }
  rafLog.last = epoch;
  requestAnimationFrame(rafTick);
};
requestAnimationFrame(rafTick);
const gcLog = { gc: 0, gcMs: 0, lastGc: null, longTasks: 0, longTaskMs: 0, longTaskStarts: [] };
window.__gcLog = gcLog;
for (const type of ['gc', 'longtask']) {
  try {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        if (entry.entryType === 'gc') {
          gcLog.gc += 1; gcLog.gcMs += entry.duration; gcLog.lastGc = { epochStart: performance.timeOrigin + entry.startTime, durMs: entry.duration };
        } else if (entry.entryType === 'longtask') {
          gcLog.longTasks += 1; gcLog.longTaskMs += entry.duration;
          if (gcLog.longTaskStarts.length < 32) gcLog.longTaskStarts.push({ epochStart: performance.timeOrigin + entry.startTime, durMs: entry.duration });
        }
      }
    }).observe({ type, buffered: true });
  } catch (error) { gcLog.error = (gcLog.error || '') + type + ':' + String(error) + ';'; }
}
setInterval(() => {
  const el = document.getElementById('app-status');
  if (el) el.setAttribute('data-gc', JSON.stringify({ ...gcLog, raf: rafLog, display: displayInfo(), timestampQuery: window.__timestampQuery ?? null, gpuCalls: window.__gpuCallsSnapshot ?? null, heapUsed: performance.memory ? performance.memory.usedJSHeapSize : null }));
}, 1000);
const statusEl = document.getElementById('app-status');
const errorEl = document.getElementById('boot-error');
const statusJson = document.getElementById('status-json');
const showError = (label, error) => {
  const detail = error && (error.stack || error.message || String(error));
  errorEl.style.display = 'block';
  errorEl.textContent = `${label}: ${detail}`;
  statusEl.dataset.webgpu = 'unavailable';
  statusEl.dataset.appReady = 'false';
  statusEl.dataset.blocker = label;
  statusEl.textContent = `WebGPU WASM blocked: ${label}`;
  console.error(`[bevy-wasm] ${label}`, error || '');
};
fetch('./status.json?t=' + Date.now(), { cache: 'no-store' })
  .then((r) => r.ok ? r.json() : Promise.reject(new Error('HTTP ' + r.status)))
  .then((data) => { statusJson.textContent = JSON.stringify(data, null, 2); })
  .catch((e) => { statusJson.textContent = 'status fallback unavailable: ' + e; });
if (new URLSearchParams(location.search).get('adapter') === 'software' && typeof navigator !== 'undefined' && 'gpu' in navigator) {
  const requestAdapter = navigator.gpu.requestAdapter.bind(navigator.gpu);
  navigator.gpu.requestAdapter = (options) => requestAdapter({ ...options, forceFallbackAdapter: true });
}
const focusElement = HTMLElement.prototype.focus;
HTMLElement.prototype.focus = function (options) {
  return focusElement.call(this, this instanceof HTMLCanvasElement ? { ...options, preventScroll: true } : options);
};
const hasWebGpu = typeof navigator !== 'undefined' && 'gpu' in navigator;
if (hasWebGpu) {
  navigator.gpu.requestAdapter().then((adapter) => { window.__timestampQuery = Boolean(adapter && adapter.features && adapter.features.has('timestamp-query')); }).catch(() => { window.__timestampQuery = false; });
}
statusEl.dataset.webgpu = hasWebGpu ? 'available' : 'unavailable';
if (!hasWebGpu) {
  statusEl.textContent = 'navigator.gpu unavailable: fallback status shown';
  showError('navigator.gpu unavailable', 'Chromium requires WebGPU; try --enable-unsafe-webgpu --enable-features=Vulkan,UseSkiaRenderer --use-angle=vulkan');
} else {
  statusEl.textContent = 'WebGPU detected; checking for a GPU adapter…';
  const adapter = await navigator.gpu.requestAdapter().catch(() => null);
  window.__adapterFeatures = adapter ? [...adapter.features] : null;
  if (!adapter) {
    showError('no WebGPU adapter', 'navigator.gpu.requestAdapter returned no adapter, so Bevy cannot start its renderer (it would panic with "Unable to find a GPU"). Check the browser GPU settings or the adapter selector in the URL, then reload.');
  } else {
    statusEl.textContent = 'WebGPU detected; loading Bevy WASM…';
    try {
      window.__pipelineStats.builds.push({ label: 'bootImportBegin', phase: 'call', t: Date.now() });
      const module = await import('./bevy-jayzee-wasm.js');
      window.__pipelineStats.builds.push({ label: 'bootImportEnd', phase: 'call', t: Date.now() });
      window.__pipelineStats.builds.push({ label: 'bootModuleInitBegin', phase: 'call', t: Date.now() });
      await module.default();
      window.__pipelineStats.builds.push({ label: 'bootModuleInitEnd', phase: 'call', t: Date.now() });
      if (typeof module.start !== 'function') throw new Error('wasm-bindgen glue did not export start()');
      window.__pipelineStats.builds.push({ label: 'bootStartCall', phase: 'call', t: Date.now() });
      module.start();
      console.log('[bevy-wasm] start() returned');
    } catch (error) {
      showError('wasm boot failed', error);
    }
  }
}

window.addEventListener('error', (event) => {
  if (statusEl.dataset.appReady === 'true') return;
  const message = event.message || (event.error && event.error.message) || 'unknown browser error';
  if (/RuntimeError|unreachable|WebGPU|wasm/i.test(message)) {
    showError('headless WebGPU runtime failed', `${message}; use a normal browser with a working WebGPU surface`);
  }
});
window.addEventListener('unhandledrejection', (event) => {
  if (statusEl.dataset.appReady === 'true') return;
  showError('headless WebGPU runtime failed', `${event.reason || 'unknown rejection'}; use a normal browser with a working WebGPU surface`);
});

window.__pipelineStats = { shader: { count: 0, ms: 0, max: 0 }, render: { count: 0, ms: 0, max: 0 }, compute: { count: 0, ms: 0, max: 0 }, renderAsync: { count: 0, ms: 0, max: 0 }, computeAsync: { count: 0, ms: 0, max: 0 }, submits: { count: 0, cpuMaxMs: 0, firstDoneMs: [] } };
window.__pipelineStats.rafCalls = window.__rafCalls;
window.__startupBakes = [];
window.__pipelineStats.bakes = window.__startupBakes;
window.__pipelineStats.longTasks = gcLog.longTaskStarts;
window.__pipelineStats.builds = [];
window.__frameTiming = [];
window.__pipelineSlow = [];
const recordCreation = (kind, args, ms) => {
  const stats = window.__pipelineStats[kind];
  stats.count += 1;
  stats.ms += ms;
  stats.max = Math.max(stats.max, ms);
  const list = window.__pipelineSlow;
  list.push({ kind, label: (args[0] && args[0].label) || null, ms: Math.round(ms * 100) / 100, atMs: Date.now() });
  list.sort((x, y) => y.ms - x.ms);
  if (list.length > 10) list.length = 10;
};
if (typeof GPUDevice !== 'undefined') {
  const timed = (name, kind, isAsync) => {
    const original = GPUDevice.prototype[name];
    if (!original) return;
    GPUDevice.prototype[name] = function (...args) {
      const t0 = performance.now();
      if (isAsync) {
        return original.apply(this, args).then((value) => {
          recordCreation(kind, args, performance.now() - t0);
          return value;
        });
      }
      try {
        return original.apply(this, args);
      } finally {
        recordCreation(kind, args, performance.now() - t0);
      }
    };
  };
  timed('createShaderModule', 'shader', false);
  timed('createRenderPipeline', 'render', false);
  timed('createComputePipeline', 'compute', false);
  timed('createRenderPipelineAsync', 'renderAsync', true);
  timed('createComputePipelineAsync', 'computeAsync', true);
}
window.__pipelineStats.slowCalls = [];
const attributeSlowCalls = (owner, proto) => {
  if (!proto) return;
  for (const name of Object.getOwnPropertyNames(proto)) {
    if (name === 'constructor') continue;
    const descriptor = Object.getOwnPropertyDescriptor(proto, name);
    if (!descriptor || typeof descriptor.value !== 'function') continue;
    const original = descriptor.value;
    Object.defineProperty(proto, name, { ...descriptor, value: function (...args) {
      const t0 = performance.now();
      try {
        return original.apply(this, args);
      } finally {
        const ms = performance.now() - t0;
        if (ms > 20) {
          const list = window.__pipelineStats.slowCalls;
          list.push({ call: owner + '.' + name, ms: Math.round(ms * 100) / 100, atMs: Date.now() });
          list.sort((x, y) => y.ms - x.ms);
          if (list.length > 10) list.length = 10;
        }
      }
    } });
  }
};
if (typeof GPUDevice !== 'undefined') {
  attributeSlowCalls('GPUDevice', GPUDevice.prototype);
  attributeSlowCalls('GPUQueue', GPUQueue.prototype);
  attributeSlowCalls('GPUCommandEncoder', GPUCommandEncoder.prototype);
  attributeSlowCalls('GPURenderPassEncoder', GPURenderPassEncoder.prototype);
  attributeSlowCalls('GPUComputePassEncoder', GPUComputePassEncoder.prototype);
  attributeSlowCalls('GPUBuffer', GPUBuffer.prototype);
  attributeSlowCalls('GPUTexture', GPUTexture.prototype);
  attributeSlowCalls('GPUAdapter', GPUAdapter.prototype);
}
if (typeof GPUCanvasContext !== 'undefined') attributeSlowCalls('GPUCanvasContext', GPUCanvasContext.prototype);
if (typeof GPUQueue !== 'undefined') {
  const submit = GPUQueue.prototype.submit;
  GPUQueue.prototype.submit = function (...args) {
    const submits = window.__pipelineStats.submits;
    const t0 = performance.now();
    const result = submit.apply(this, args);
    submits.count += 1;
    submits.cpuMaxMs = Math.max(submits.cpuMaxMs, performance.now() - t0);
    if (submits.firstDoneMs.length < 8) {
      this.onSubmittedWorkDone().then(() => {
        submits.firstDoneMs.push(Math.round(performance.now() - t0));
      });
    }
    return result;
  };
}
if (typeof GPUAdapter !== 'undefined' && GPUAdapter.prototype.requestDevice) {
  const requestDevice = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = function (...args) {
    return requestDevice.apply(this, args).then((device) => { window.__gpuDevice = device; return device; });
  };
}
const TIMING_SLOTS = 128;
const timingByEncoder = new WeakMap();
const timestampsOn = () => Boolean(window.__gpuDevice && window.__gpuDevice.features && window.__gpuDevice.features.has('timestamp-query'));
const pendingTimingReads = [];
window.__installGpuHooks = () => {
  if (window.__gpuHooksInstalled || typeof GPURenderPassEncoder === 'undefined' || typeof GPUCommandEncoder === 'undefined') return;
  window.__gpuHooksInstalled = true;
  const current = { render: {}, compute: {}, gpuMs: {} };
  const empty = () => ({ calls: 0, indirect: 0, instances: 0, triangles: 0 });
  const row = (table, label) => table[label] || (table[label] = empty());
  const labelOf = (desc) => (desc && desc.label) || 'unlabeled';
  const timingFor = (encoder) => {
    let timing = timingByEncoder.get(encoder);
    if (!timing) { timing = { spans: [], querySet: null }; timingByEncoder.set(encoder, timing); }
    return timing;
  };
  const withTimestamps = (encoder, desc) => {
    if (!timestampsOn() || (desc && desc.timestampWrites)) return desc;
    const timing = timingFor(encoder);
    const begin = timing.spans.length * 2;
    if (begin + 2 > TIMING_SLOTS) return desc;
    if (!timing.querySet) timing.querySet = window.__gpuDevice.createQuerySet({ type: 'timestamp', count: TIMING_SLOTS });
    timing.spans.push({ label: labelOf(desc), begin, end: begin + 1 });
    return { ...(desc || {}), timestampWrites: { querySet: timing.querySet, beginningOfPassWriteIndex: begin, endOfPassWriteIndex: begin + 1 } };
  };
  const beginRender = GPUCommandEncoder.prototype.beginRenderPass;
  GPUCommandEncoder.prototype.beginRenderPass = function (desc) {
    const pass = beginRender.call(this, withTimestamps(this, desc));
    pass.__hookLabel = labelOf(desc);
    return pass;
  };
  const beginCompute = GPUCommandEncoder.prototype.beginComputePass;
  GPUCommandEncoder.prototype.beginComputePass = function (desc) {
    const pass = beginCompute.call(this, withTimestamps(this, desc));
    pass.__hookLabel = labelOf(desc);
    return pass;
  };
  const finish = GPUCommandEncoder.prototype.finish;
  GPUCommandEncoder.prototype.finish = function (...args) {
    const timing = timingByEncoder.get(this);
    if (timing && timing.spans.length && timing.querySet && window.__gpuDevice) {
      const device = window.__gpuDevice;
      const count = timing.spans.length * 2;
      const bytes = count * 8;
      const resolve = device.createBuffer({ size: bytes, usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC });
      const read = device.createBuffer({ size: bytes, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
      this.resolveQuerySet(timing.querySet, 0, count, resolve, 0);
      this.copyBufferToBuffer(resolve, 0, read, 0, bytes);
      pendingTimingReads.push({ read, device, spans: timing.spans });
    }
    return finish.apply(this, args);
  };
  const hook = (proto, name, record) => {
    const original = proto[name];
    proto[name] = function (...args) {
      record(this.__hookLabel || 'unlabeled', args);
      return original.apply(this, args);
    };
  };
  const direct = (label, args) => {
    const r = row(current.render, label);
    const count = args[0] ?? 0;
    const instances = args[1] ?? 1;
    r.calls += 1;
    r.instances += instances;
    r.triangles += Math.floor(count / 3) * instances;
    r.byCount = r.byCount || {};
    r.byCount[count] = (r.byCount[count] || 0) + 1;
  };
  const indirectRender = (label) => {
    const r = row(current.render, label);
    r.calls += 1;
    r.indirect += 1;
  };
  hook(GPURenderPassEncoder.prototype, 'draw', direct);
  hook(GPURenderPassEncoder.prototype, 'drawIndexed', direct);
  hook(GPURenderPassEncoder.prototype, 'drawIndirect', indirectRender);
  hook(GPURenderPassEncoder.prototype, 'drawIndexedIndirect', indirectRender);
  hook(GPUComputePassEncoder.prototype, 'dispatchWorkgroups', (label) => { row(current.compute, label).calls += 1; });
  hook(GPUComputePassEncoder.prototype, 'dispatchWorkgroupsIndirect', (label) => {
    const r = row(current.compute, label);
    r.calls += 1;
    r.indirect += 1;
  });
  setInterval(() => {
    for (const entry of pendingTimingReads) {
      if (entry.started) continue;
      entry.started = true;
      entry.device.queue.onSubmittedWorkDone()
        .then(() => entry.read.mapAsync(GPUMapMode.READ))
        .then(() => {
          const values = new BigInt64Array(entry.read.getMappedRange().slice(0));
          entry.read.unmap();
          for (const span of entry.spans) {
            const ms = Number(values[span.end] - values[span.begin]) / 1e6;
            if (ms >= 0) current.gpuMs[span.label] = (current.gpuMs[span.label] || 0) + ms;
          }
          entry.done = true;
        })
        .catch(() => { entry.done = true; });
    }
    for (let i = pendingTimingReads.length - 1; i >= 0; i -= 1) if (pendingTimingReads[i].done) pendingTimingReads.splice(i, 1);
  }, 50);
  let framesAtStart = rafLog.frames;
  setInterval(() => {
    const frames = rafLog.frames - framesAtStart;
    framesAtStart = rafLog.frames;
    window.__gpuCallsSnapshot = { frames, render: current.render, compute: current.compute, gpuMs: current.gpuMs, gpuTimingEnabled: timestampsOn() };
    current.render = {};
    current.compute = {};
    current.gpuMs = {};
  }, 1000);
};
const bootQuery = new URLSearchParams(location.search);
if (bootQuery.get('inspector') === '1' || bootQuery.has('inspector')) window.__installGpuHooks();
