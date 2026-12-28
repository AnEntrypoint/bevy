import { fetchWhole, pumpPool, workersWanted } from './planet-host.mjs';
import { startPlanetLoad } from './planet-load.mjs';
const planetLoad = startPlanetLoad(import.meta.url);
globalThis.__keepGpuLabels = ['labels', 'inspector'].some((key) => new URLSearchParams(location.search).has(key));
window.__planetAsset = (name) => fetchWhole(name, import.meta.url, planetLoad.open);
window.__rafCalls = [];
window.__frameTiming = [];
const hookQuery = new URLSearchParams(location.search);
const playing = hookQuery.get('play') === '1' || Boolean(hookQuery.get('room'));
if (playing) document.body.classList.add('playing');
const RENDER_SCALES = [1, 0.85, 0.75, 0.67];
const SCALE_WINDOW_MS = 2000;
const SCALE_SETTLE_MS = 4000;
const SLOW_FRAME_MS = 22;
const SCALE_GAIN_NEEDED = 0.95;
const SLOW_SHARE_DOWN = 0.15;
const SLOW_SHARE_UP = 0.02;
const FIRST_RAISE_WAIT_MS = 12000;
const LONGEST_RAISE_WAIT_MS = 120000;
const installRenderScale = () => {
  const NativeResizeObserver = window.ResizeObserver;
  if (!NativeResizeObserver || !window.GPUCanvasContext) return;
  const asked = Number(hookQuery.get('scale'));
  const fixed = asked >= 0.25 && asked <= 1 ? asked : null;
  if (fixed === 1 || (fixed === null && (!playing || hookQuery.has('pose')))) return;
  let scale = fixed ?? 1;
  let watched = null;
  const gameCanvas = (element) => element?.id === 'bevy-canvas';
  const scaled = (entry) => {
    const size = entry.devicePixelContentBoxSize?.[0];
    if (!gameCanvas(entry.target) || !size) return entry;
    const box = { inlineSize: Math.round(size.inlineSize * scale), blockSize: Math.round(size.blockSize * scale) };
    return { target: entry.target, contentRect: entry.contentRect, borderBoxSize: entry.borderBoxSize, contentBoxSize: entry.contentBoxSize, devicePixelContentBoxSize: [box] };
  };
  window.ResizeObserver = class extends NativeResizeObserver {
    constructor(callback) {
      super((entries, observer) => callback(entries.map(scaled), observer));
    }

    observe(target, options) {
      if (gameCanvas(target)) watched = { observer: this, target, options };
      super.observe(target, options);
    }
  };
  const show = () => { document.documentElement.dataset.renderScale = String(scale); };
  show();
  if (fixed !== null) return;
  let step = 0;
  let last = 0;
  let readyAt = null;
  let began = 0;
  let frames = 0;
  let slow = 0;
  let badWindows = 0;
  let calmMs = 0;
  let raiseWaitMs = FIRST_RAISE_WAIT_MS;
  let raisedAt = -Infinity;
  let trial = null;
  let heldUntil = 0;
  const restart = (now) => { began = now; frames = 0; slow = 0; };
  const move = (next, now) => {
    step = next;
    scale = RENDER_SCALES[step];
    badWindows = 0;
    calmMs = 0;
    show();
    if (watched) {
      watched.observer.unobserve(watched.target);
      watched.observer.observe(watched.target, watched.options);
    }
    restart(now + SCALE_WINDOW_MS);
  };
  const presented = (now) => {
    const gap = now - last;
    last = now;
    if (readyAt === null && document.getElementById('app-status')?.dataset.appReady === 'true') readyAt = now;
    if (readyAt === null || now - readyAt < SCALE_SETTLE_MS || document.hidden || gap > 1000) { restart(now); return; }
    if (now < began) return;
    frames += 1;
    if (gap > SLOW_FRAME_MS) slow += 1;
    const span = now - began;
    if (span < SCALE_WINDOW_MS) return;
    const share = slow / frames;
    const meanMs = span / frames;
    restart(now);
    if (trial !== null) {
      if (meanMs <= trial.meanMs * SCALE_GAIN_NEEDED) trial = null;
      else if (step < RENDER_SCALES.length - 1) {
        move(step + 1, now);
        return;
      } else {
        heldUntil = now + LONGEST_RAISE_WAIT_MS;
        move(trial.step, now);
        trial = null;
        return;
      }
    }
    if (share > SLOW_SHARE_DOWN) {
      calmMs = 0;
      badWindows += 1;
      if (badWindows < 2 || step === RENDER_SCALES.length - 1 || now < heldUntil) return;
      if (now - raisedAt < 3 * FIRST_RAISE_WAIT_MS) raiseWaitMs = Math.min(LONGEST_RAISE_WAIT_MS, raiseWaitMs * 2);
      trial = { step, meanMs };
      move(step + 1, now);
      return;
    }
    badWindows = 0;
    calmMs = share < SLOW_SHARE_UP ? calmMs + span : 0;
    if (step > 0 && calmMs >= raiseWaitMs) {
      raisedAt = now;
      move(step - 1, now);
    }
  };
  const acquire = GPUCanvasContext.prototype.getCurrentTexture;
  GPUCanvasContext.prototype.getCurrentTexture = function () {
    if (gameCanvas(this.canvas)) presented(performance.now());
    return acquire.call(this);
  };
};
installRenderScale();
const bootHooks = hookQuery.get('boothooks') !== '0' && (hookQuery.get('boothooks') === '1' || hookQuery.get('gputimer') === '1' || hookQuery.has('inspector'));
const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window);
let bevyFrameSerial = 0;
const wrappedRequestAnimationFrame = (callback) => nativeRequestAnimationFrame((time) => {
  bevyFrameSerial += 1;
  const startPerf = performance.now();
  const frame = { lag: startPerf - time, cpu: 0, done: null };
  try {
    return callback(time);
  } finally {
    frame.cpu = performance.now() - startPerf;
    window.__frameTiming.push(frame);
    if (window.__frameTiming.length > 240) window.__frameTiming.shift();
    if (afterBevyFrame) afterBevyFrame();
    if (window.__gpuDevice) window.__gpuDevice.queue.onSubmittedWorkDone().then(() => { frame.done = performance.now() - startPerf; });
    if (frame.cpu > 20 && window.__rafCalls.length < 16) {
      const startMs = performance.timeOrigin + startPerf;
      window.__rafCalls.push({ startMs: Math.round(startMs), endMs: Math.round(startMs + frame.cpu) });
    }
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
  nativeRequestAnimationFrame(rafTick);
};
let bootHooksInstalled = false;
const installBootHooks = () => {
  if (bootHooksInstalled || hookQuery.get('boothooks') === '0') return;
  bootHooksInstalled = true;
  window.requestAnimationFrame = wrappedRequestAnimationFrame;
  nativeRequestAnimationFrame(rafTick);
};
if (bootHooks) installBootHooks();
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
const wasmMemoryMb = () => (window.__wasmMemory ? Math.round(window.__wasmMemory.buffer.byteLength / 1048576) : null);
const showTrap = (message) => {
  if (window.__bevyPanic) {
    if (statusEl.dataset.blocker !== 'wasm panic') showError('wasm panic', window.__bevyPanic);
    return true;
  }
  if (!/unreachable/i.test(message)) return false;
  showError('wasm trap', `${message} with no Rust panic message (an allocation failure aborts without one; wasm memory is ${wasmMemoryMb()} MB)`);
  return true;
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
      bootMark('bootImportBegin');
      const module = await import('./bevy-jayzee-wasm.js');
      bootMark('bootImportEnd');
      bootMark('bootModuleInitBegin');
      const compiled = await WebAssembly.compileStreaming(planetLoad.open('bevy-jayzee-wasm_bg.wasm')).catch((error) => { console.warn('[bevy-wasm] streaming load failed: ' + error); return null; });
      const exports = compiled ? await module.default({ module_or_path: compiled }) : await module.default();
      if (compiled) startPumpWorkers(compiled, module);
      window.__wasmMemory = exports && exports.memory;
      window.__wasmTable = exports && exports.__wbindgen_externrefs;
      bootMark('bootModuleInitEnd');
      if (typeof module.start !== 'function') throw new Error('wasm-bindgen glue did not export start()');
      if (playing) {
        const [{ openPlanetRoom }, { installPlanetSound }] = await Promise.all([import('./planet-room.mjs'), import('./planet-sound.mjs')]);
        installPlanetSound();
        openPlanetRoom({ query: hookQuery, stage: document.querySelector('#stage'), canvas: document.querySelector('#bevy-canvas') });
      }
      bootMark('bootStartCall');
      module.start();
      console.log('[bevy-wasm] start() returned');
    } catch (error) {
      if (!showTrap(String(error && error.message || error))) showError('wasm boot failed', error);
    }
  }
}

window.addEventListener('error', (event) => {
  const message = event.message || (event.error && event.error.message) || 'unknown browser error';
  if (showTrap(message) || statusEl.dataset.appReady === 'true') return;
  if (/RuntimeError|WebGPU|wasm/i.test(message)) showError('WebGPU runtime error', message);
});
window.addEventListener('unhandledrejection', (event) => {
  const reason = String(event.reason && (event.reason.message || event.reason) || 'unknown rejection');
  if (showTrap(reason) || statusEl.dataset.appReady === 'true') return;
  showError('unhandled promise rejection', reason);
});

window.__pipelineStats = { shader: { count: 0, ms: 0, max: 0 }, render: { count: 0, ms: 0, max: 0 }, compute: { count: 0, ms: 0, max: 0 }, renderAsync: { count: 0, ms: 0, max: 0 }, computeAsync: { count: 0, ms: 0, max: 0 }, submits: { count: 0, cpuMaxMs: 0, firstDoneMs: [] } };
window.__pipelineStats.rafCalls = window.__rafCalls;
window.__startupBakes = [];
window.__pipelineStats.bakes = window.__startupBakes;
window.__pipelineStats.longTasks = gcLog.longTaskStarts;
window.__pipelineStats.builds = window.__bootMarks || (window.__bootMarks = []);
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
const installSlowCallAttribution = () => {
  if (typeof GPUDevice === 'undefined') return;
  for (const owner of ['GPUDevice', 'GPUQueue', 'GPUCommandEncoder', 'GPURenderPassEncoder', 'GPUComputePassEncoder', 'GPUBuffer', 'GPUTexture', 'GPUAdapter', 'GPUCanvasContext']) {
    if (typeof window[owner] !== 'undefined') attributeSlowCalls(owner, window[owner].prototype);
  }
};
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
const DEVICE_LOSS_KEY = 'planet-device-lost-at';
const DEVICE_LOSS_RELOAD_GAP_MS = 60000;
const recoverFromDeviceLoss = ({ reason, message }) => {
  const lastLoss = Number(sessionStorage.getItem(DEVICE_LOSS_KEY)) || 0;
  sessionStorage.setItem(DEVICE_LOSS_KEY, String(Date.now()));
  showError('gpu device lost', `${reason}: ${message}`);
  if (Date.now() - lastLoss > DEVICE_LOSS_RELOAD_GAP_MS) location.reload();
};
if (typeof GPUAdapter !== 'undefined' && GPUAdapter.prototype.requestDevice) {
  const requestDevice = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = function (...args) {
    return requestDevice.apply(this, args).then((device) => {
      window.__gpuDevice = device;
      device.lost.then(recoverFromDeviceLoss);
      return device;
    });
  };
}
const TIMING_SLOTS = 128;
const TIMING_POOL = 16;
const SAMPLE_EVERY_FRAMES = Number(new URLSearchParams(location.search).get('gpusample')) || 8;
const SAMPLE_EVERY_MS = 400;
const timingByEncoder = new WeakMap();
const timestampsOn = () => Boolean(window.__gpuDevice && window.__gpuDevice.features && window.__gpuDevice.features.has('timestamp-query'));
let afterBevyFrame = null;
const passTimer = { window: { gpuMs: {}, sampled: 0 }, samples: [] };
window.__gpuPassTimer = passTimer;
const PASS_SAMPLES_KEPT = 4096;
const passLabelOf = (desc) => (desc && desc.label) || 'unlabeled';
const installPassTimer = () => {
  if (window.__passTimerInstalled || typeof GPUCommandEncoder === 'undefined') return;
  window.__passTimerInstalled = true;
  const labelOf = passLabelOf;
  const pool = { device: null, free: [], made: 0 };
  const acquireSlot = (device) => {
    if (pool.device !== device) {
      for (const slot of pool.free) { slot.querySet.destroy(); slot.resolve.destroy(); slot.read.destroy(); }
      pool.free = [];
      pool.made = 0;
      pool.device = device;
    }
    if (pool.free.length) return pool.free.pop();
    if (pool.made >= TIMING_POOL) return null;
    pool.made += 1;
    const bytes = TIMING_SLOTS * 8;
    return {
      device,
      querySet: device.createQuerySet({ type: 'timestamp', count: TIMING_SLOTS }),
      resolve: device.createBuffer({ size: bytes, usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC }),
      read: device.createBuffer({ size: bytes, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ }),
    };
  };
  const releaseSlot = (slot) => {
    if (slot.device === pool.device) pool.free.push(slot);
    else { slot.querySet.destroy(); slot.resolve.destroy(); slot.read.destroy(); }
  };
  const sampling = { serial: -1, sample: null, lastSerial: -Infinity, lastAt: -Infinity };
  const sampleForFrame = () => {
    if (sampling.serial !== bevyFrameSerial) {
      sampling.serial = bevyFrameSerial;
      const now = performance.now();
      const due = bevyFrameSerial - sampling.lastSerial >= SAMPLE_EVERY_FRAMES || now - sampling.lastAt >= SAMPLE_EVERY_MS;
      sampling.sample = due ? { serial: bevyFrameSerial, at: now, reads: [], open: new Set(), failed: false, closed: false } : null;
      if (due) { sampling.lastSerial = bevyFrameSerial; sampling.lastAt = now; }
    }
    return sampling.sample;
  };
  const withTimestamps = (encoder, desc) => {
    if (!timestampsOn() || (desc && desc.timestampWrites)) return desc;
    const sample = sampleForFrame();
    if (!sample || sample.failed || sample.closed) return desc;
    let timing = timingByEncoder.get(encoder);
    if (!timing) {
      const slot = acquireSlot(window.__gpuDevice);
      if (!slot) { sample.failed = true; return desc; }
      timing = { spans: [], slot, sample };
      timingByEncoder.set(encoder, timing);
      sample.open.add(timing);
    }
    const begin = timing.spans.length * 2;
    if (begin + 2 > TIMING_SLOTS) { sample.failed = true; return desc; }
    timing.spans.push({ label: labelOf(desc), begin, end: begin + 1 });
    return { ...(desc || {}), timestampWrites: { querySet: timing.slot.querySet, beginningOfPassWriteIndex: begin, endOfPassWriteIndex: begin + 1 } };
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
    if (timing) {
      timingByEncoder.delete(this);
      const { slot, sample } = timing;
      sample.open.delete(timing);
      const count = timing.spans.length * 2;
      this.resolveQuerySet(slot.querySet, 0, count, slot.resolve, 0);
      this.copyBufferToBuffer(slot.resolve, 0, slot.read, 0, count * 8);
      if (sample.closed) {
        const done = slot.device.queue.onSubmittedWorkDone();
        done.then(() => releaseSlot(slot), () => releaseSlot(slot));
      } else {
        sample.reads.push(timing);
      }
    }
    return finish.apply(this, args);
  };
  afterBevyFrame = () => {
    const sample = sampling.sample;
    if (!sample || sample.closed || sample.serial !== bevyFrameSerial) return;
    sample.closed = true;
    if (sample.open.size) sample.failed = true;
    for (const timing of sample.open) timing.slot.device.queue.onSubmittedWorkDone().then(() => releaseSlot(timing.slot), () => releaseSlot(timing.slot));
    sample.open.clear();
    if (!sample.reads.length) return;
    const device = sample.reads[0].slot.device;
    device.queue.onSubmittedWorkDone()
      .then(() => Promise.all(sample.reads.map((timing) => timing.slot.read.mapAsync(GPUMapMode.READ, 0, timing.spans.length * 16))))
      .then(() => {
        const frameMs = {};
        for (const timing of sample.reads) {
          const values = new BigInt64Array(timing.slot.read.getMappedRange(0, timing.spans.length * 16));
          for (const span of timing.spans) {
            const ms = Number(values[span.end] - values[span.begin]) / 1e6;
            if (ms >= 0) frameMs[span.label] = (frameMs[span.label] || 0) + ms;
          }
          timing.slot.read.unmap();
        }
        if (!sample.failed) {
          let total = 0;
          for (const [label, ms] of Object.entries(frameMs)) {
            passTimer.window.gpuMs[label] = (passTimer.window.gpuMs[label] || 0) + ms;
            total += ms;
          }
          passTimer.window.sampled += 1;
          passTimer.samples.push({ serial: sample.serial, at: sample.at, total, passes: frameMs });
          if (passTimer.samples.length > PASS_SAMPLES_KEPT) passTimer.samples.shift();
        }
      })
      .catch(() => {})
      .finally(() => {
        for (const timing of sample.reads) {
          if (timing.slot.read.mapState === 'mapped') timing.slot.read.unmap();
          releaseSlot(timing.slot);
        }
      });
  };
};
window.__installGpuHooks = () => {
  if (window.__gpuHooksInstalled || typeof GPURenderPassEncoder === 'undefined' || typeof GPUCommandEncoder === 'undefined') return;
  window.__gpuHooksInstalled = true;
  installBootHooks();
  installPassTimer();
  installSlowCallAttribution();
  const current = { render: {}, compute: {} };
  const empty = () => ({ calls: 0, indirect: 0, instances: 0, triangles: 0 });
  const row = (table, label) => table[label] || (table[label] = empty());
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
  let lastGpuMsPerFrame = {};
  setInterval(() => {
    const frames = rafLog.frames - framesAtStart;
    framesAtStart = rafLog.frames;
    const sampled = passTimer.window.sampled;
    if (sampled > 0) {
      lastGpuMsPerFrame = {};
      for (const [label, ms] of Object.entries(passTimer.window.gpuMs)) lastGpuMsPerFrame[label] = ms / sampled;
    }
    const gpuMs = {};
    for (const [label, ms] of Object.entries(lastGpuMsPerFrame)) gpuMs[label] = ms * frames;
    window.__gpuCallsSnapshot = { frames, render: current.render, compute: current.compute, gpuMs, gpuSampledFrames: sampled, gpuTimingEnabled: timestampsOn() };
    current.render = {};
    current.compute = {};
    passTimer.window = { gpuMs: {}, sampled: 0 };
  }, 1000);
};
const bootQuery = new URLSearchParams(location.search);
if (bootQuery.get('gapprobe') === '1') {
  const gaps = [];
  window.__gapProbe = gaps;
  let last = performance.now();
  const channel = new MessageChannel();
  channel.port1.onmessage = () => {
    const now = performance.now();
    if (now - last > 3) {
      gaps.push([Math.round(now), +(now - last).toFixed(1)]);
      if (gaps.length > 20000) gaps.shift();
    }
    last = performance.now();
    channel.port2.postMessage(0);
  };
  channel.port2.postMessage(0);
}
if (bootQuery.get('gputimer') === '1') installPassTimer();
if (bootQuery.get('inspector') === '1' || bootQuery.has('inspector')) window.__installGpuHooks();

function startPumpWorkers(compiled, app) {
  const query = new URLSearchParams(location.search);
  const seedText = query.get('seed');
  const seed = seedText !== null && /^[0-9]+$/.test(seedText) ? Number(seedText) : undefined;
  const { pool, open } = pumpPool(app);
  window.__pumpWorkers = pool;
  open({ module: compiled, glue: new URL('./bevy-jayzee-wasm.js', import.meta.url), worker: new URL('./pump-worker.js', import.meta.url), wanted: workersWanted(query), seed });
}

function bootMark(label) {
  (window.__bootMarks || (window.__bootMarks = [])).push({ label, phase: 'call', t: Date.now() });
}
