'use strict';

const hitchInPage = () => {
  const rec = globalThis.__hitch = { rafs: [], presents: [], gpu: [], long: [], states: [] };
  const now = () => performance.now();
  const SMALL_UPLOAD = 65536;
  const wrap = (proto, name, make) => { if (proto && typeof proto[name] === 'function') proto[name] = make(proto[name]); };
  const timed = (kind, bytesOf) => (real) => function (...given) {
    const bytes = bytesOf ? bytesOf(given) : 0;
    if (bytesOf && bytes < SMALL_UPLOAD) return real.apply(this, given);
    const entry = { kind, at: now(), ms: 0, end: 0, bytes };
    rec.gpu.push(entry);
    const made = real.apply(this, given);
    entry.ms = now() - entry.at;
    if (made && typeof made.then === 'function') made.then(() => { entry.end = now(); }, () => { entry.end = now(); });
    else entry.end = entry.at + entry.ms;
    return made;
  };
  const wide = (size) => (Array.isArray(size) ? [size[0], size[1] ?? 1, size[2] ?? 1] : [size.width, size.height ?? 1, size.depthOrArrayLayers ?? 1]);
  if (globalThis.GPUDevice) {
    wrap(GPUDevice.prototype, 'createShaderModule', timed('shader'));
    for (const name of ['createRenderPipeline', 'createComputePipeline', 'createRenderPipelineAsync', 'createComputePipelineAsync']) wrap(GPUDevice.prototype, name, timed('pipeline'));
    wrap(GPUQueue.prototype, 'writeBuffer', timed('upload', ([, , data, from, size]) => (size ?? data.byteLength - (from ?? 0))));
    wrap(GPUQueue.prototype, 'writeTexture', timed('upload', ([, data, layout, size]) => { const [w, h, d] = wide(size); return (layout.bytesPerRow ?? w * 4) * (layout.rowsPerImage ?? h) * d; }));
    wrap(GPUQueue.prototype, 'copyExternalImageToTexture', timed('upload', ([, , size]) => { const [w, h] = wide(size); return w * h * 4; }));
    wrap(GPUBuffer.prototype, 'mapAsync', timed('readback'));
    wrap(GPUCanvasContext.prototype, 'getCurrentTexture', (real) => function () { const at = now(); if (at - (rec.presents.at(-1) ?? -9) > 2) rec.presents.push(at); return real.call(this); });
  }
  wrap(globalThis, 'createImageBitmap', timed('decode'));
  wrap(globalThis.BaseAudioContext?.prototype, 'decodeAudioData', timed('decode'));
  for (const name of ['compile', 'compileStreaming', 'instantiate', 'instantiateStreaming']) wrap(WebAssembly, name, timed('wasm'));
  try {
    new PerformanceObserver((list) => {
      for (const one of list.getEntries()) rec.long.push({ at: one.startTime, ms: one.duration, scripts: (one.scripts ?? []).map((s) => ({ ms: s.duration, invoker: s.invoker, url: s.sourceURL, name: s.sourceFunctionName, layoutMs: s.forcedStyleAndLayoutDuration })) });
    }).observe({ type: 'long-animation-frame' });
  } catch { rec.noLong = true; }
  const beat = () => { if (document.visibilityState === 'visible') rec.rafs.push(now()); requestAnimationFrame(beat); };
  requestAnimationFrame(beat);
  setInterval(() => { const is = globalThis.__spawnDrawing?.(); if (is) rec.states.push({ at: now(), building: is.building, standIns: is.standIns, textures: is.textures?.left.length ?? 0, models: is.models?.left.length ?? 0 }); }, 500);
  function hitchMarkSpin() { const from = now(); while (now() - from < 100); return from; }
  rec.mark = hitchMarkSpin;
  rec.take = () => {
    const out = { presents: rec.presents, rafs: rec.rafs, gpu: rec.gpu, long: rec.long, states: rec.states };
    rec.presents = rec.presents.slice(-1); rec.rafs = rec.rafs.slice(-1); rec.gpu = rec.gpu.filter((one) => !one.end); rec.long = []; rec.states = [];
    return out;
  };
};

module.exports = { hitchInPage };
