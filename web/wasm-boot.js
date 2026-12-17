const rafLog = { frames: 0, gaps: [], last: null };
window.__rafLog = rafLog;
const rafTick = (time) => {
  const epoch = performance.timeOrigin + time;
  rafLog.frames += 1;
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
  if (el) el.setAttribute('data-gc', JSON.stringify({ ...gcLog, raf: rafLog, timestampQuery: window.__timestampQuery ?? null, gpuCalls: window.__gpuCallsSnapshot ?? null, heapUsed: performance.memory ? performance.memory.usedJSHeapSize : null }));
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
      const module = await import('./bevy-jayzee-wasm.js');
      await module.default();
      if (typeof module.start !== 'function') throw new Error('wasm-bindgen glue did not export start()');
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

window.__installGpuHooks = () => {
  if (window.__gpuHooksInstalled || typeof GPURenderPassEncoder === 'undefined' || typeof GPUCommandEncoder === 'undefined') return;
  window.__gpuHooksInstalled = true;
  const current = { render: {}, compute: {} };
  const empty = () => ({ calls: 0, indirect: 0, instances: 0, triangles: 0 });
  const row = (table, label) => table[label] || (table[label] = empty());
  const labelOf = (desc) => (desc && desc.label) || 'unlabeled';
  const beginRender = GPUCommandEncoder.prototype.beginRenderPass;
  GPUCommandEncoder.prototype.beginRenderPass = function (desc) {
    const pass = beginRender.call(this, desc);
    pass.__hookLabel = labelOf(desc);
    return pass;
  };
  const beginCompute = GPUCommandEncoder.prototype.beginComputePass;
  GPUCommandEncoder.prototype.beginComputePass = function (desc) {
    const pass = beginCompute.call(this, desc);
    pass.__hookLabel = labelOf(desc);
    return pass;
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
  let framesAtStart = rafLog.frames;
  setInterval(() => {
    const frames = rafLog.frames - framesAtStart;
    framesAtStart = rafLog.frames;
    window.__gpuCallsSnapshot = { frames, render: current.render, compute: current.compute };
    current.render = {};
    current.compute = {};
  }, 1000);
};
const bootQuery = new URLSearchParams(location.search);
if (bootQuery.get('inspector') === '1' || bootQuery.has('inspector')) window.__installGpuHooks();
