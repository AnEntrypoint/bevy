const page = await context.newPage();
const variant = new URL(probeEnv.URL).searchParams.get('_gc') || '';
await page.addInitScript((variant) => {
  const counts = { register: 0, unregister: 0, registries: 0, weakRefs: 0 };
  window.__gcCounts = counts;
  if (variant === 'nofr') {
    window.FinalizationRegistry = undefined;
    return;
  }
  const Native = window.FinalizationRegistry;
  if (Native) {
    const register = Native.prototype.register;
    const unregister = Native.prototype.unregister;
    Native.prototype.register = function () { counts.register++; return register.apply(this, arguments); };
    Native.prototype.unregister = function () { counts.unregister++; return unregister.apply(this, arguments); };
    window.FinalizationRegistry = function (callback) { counts.registries++; return new Native(callback); };
    window.FinalizationRegistry.prototype = Native.prototype;
  }
  counts.wrappers = 0;
  const wrapCount = (proto, names) => { if (!proto) return; for (const name of names) { const original = proto[name]; if (!original) continue; proto[name] = function () { counts.wrappers++; return original.apply(this, arguments); }; } };
  wrapCount(window.GPUDevice && window.GPUDevice.prototype, ['createCommandEncoder', 'createBindGroup', 'createBuffer', 'createTexture', 'createSampler']);
  wrapCount(window.GPUCommandEncoder && window.GPUCommandEncoder.prototype, ['beginRenderPass', 'beginComputePass', 'finish']);
  wrapCount(window.GPUTexture && window.GPUTexture.prototype, ['createView']);
  wrapCount(window.GPUCanvasContext && window.GPUCanvasContext.prototype, ['getCurrentTexture']);
  const NativeWeakRef = window.WeakRef;
  if (NativeWeakRef) {
    window.WeakRef = function (target) { counts.weakRefs++; return new NativeWeakRef(target); };
    window.WeakRef.prototype = NativeWeakRef.prototype;
  }
}, variant);
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  if (await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true' || window.__floorReady === true)) break;
  await new Promise((r) => setTimeout(r, 250));
}
await new Promise((r) => setTimeout(r, Number(probeEnv.SETTLE_MS || 2000)));
let cover = null;
if (variant === 'background' || variant === 'foreground' || variant === 'gcbare' || variant.startsWith('paused')) {
  await page.evaluate(() => {
    window.__heldGarbage = [];
    setInterval(() => {
      window.__heldGarbage.push(Array.from({ length: 200000 }, (_, i) => ({ i })));
      if (window.__heldGarbage.length > 4) window.__heldGarbage.shift();
    }, 1000);
  });
  if (variant === 'background') {
    cover = await context.newPage();
    await cover.goto('about:blank');
    await cover.bringToFront();
    await new Promise((r) => setTimeout(r, 2000));
  }
  if (variant.startsWith('paused')) {
    await page.evaluate(() => {
      window.__pausedFrames = 0;
      window.requestAnimationFrame = () => { window.__pausedFrames += 1; return 0; };
    });
    await new Promise((r) => setTimeout(r, 1000));
    await page.evaluate((variant) => {
      if (variant.includes('table') && window.__wasmTable) for (let i = 0; i < window.__wasmTable.length; i++) { try { window.__wasmTable.set(i, null); } catch (e) {} }
      if (variant.includes('device') && window.__gpuDevice) window.__gpuDevice.destroy();
      if (variant.includes('canvas')) for (const canvas of document.querySelectorAll('canvas')) { canvas.width = 1; canvas.height = 1; canvas.remove(); }
    }, variant);
  }
}
const hiddenAtStart = await page.evaluate(() => document.hidden);
const before = await page.evaluate(() => ({ ...window.__gcCounts, at: performance.now() }));
const cdp = await page.context().newCDPSession(page);
const events = [];
cdp.on('Tracing.dataCollected', (message) => { for (const event of message.value) events.push(event); });
const complete = new Promise((resolve) => cdp.on('Tracing.tracingComplete', resolve));
await cdp.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { recordMode: 'recordContinuously', includedCategories: variant === 'gcbare' ? ['disabled-by-default-v8.gc', '__metadata'] : variant === 'gconly' || variant === 'background' || variant === 'foreground' || variant.startsWith('paused') ? ['v8', 'disabled-by-default-v8.gc'] : variant === 'around' ? ['v8', 'disabled-by-default-v8.gc', 'toplevel', 'devtools.timeline', 'blink', 'disabled-by-default-v8.gc_stats'] : ['v8', 'devtools.timeline', 'disabled-by-default-v8.gc', 'blink_gc', 'disabled-by-default-blink_gc', 'blink', 'toplevel', 'v8.wasm', 'disabled-by-default-v8.wasm.detailed', 'disabled-by-default-cppgc'] } });
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 20000)));
await cdp.send('Tracing.end');
await complete;
const after = await page.evaluate(() => ({ ...window.__gcCounts, buildSteps: window.__buildSteps ?? null, typeRegistrations: window.__typeRegistrations || null, instance: window.__heldInstance ? 'held' : window.__instanceError || null, instanceMemoryMB: window.__heldInstance && window.__heldInstance.exports.memory ? +(window.__heldInstance.exports.memory.buffer.byteLength / 1048576).toFixed(0) : null, at: performance.now(), memoryMB: window.__wasmMemory ? +(window.__wasmMemory.buffer.byteLength / 1048576).toFixed(0) : null, table: window.__wasmTable ? window.__wasmTable.length : null, ready: document.getElementById('app-status')?.dataset.appReady === 'true', panic: window.__bevyPanic || null }));
const hiddenAtEnd = await page.evaluate(() => [document.hidden, window.__pausedFrames ?? null, document.getElementById('app-status')?.dataset.frames ?? null]);
if (cover) await cover.close();
await page.close();
const seconds = (after.at - before.at) / 1000;
const threads = new Map();
for (const e of events) if (e.ph === 'M' && e.name === 'thread_name') threads.set(e.pid + ':' + e.tid, e.args.name);
const main = events.filter((e) => threads.get(e.pid + ':' + e.tid) === 'CrRendererMain' && e.ph === 'X' && e.dur);
const sum = (name) => { const xs = main.filter((e) => e.name === name).map((e) => e.dur / 1000); return { n: xs.length, ms: +xs.reduce((a, b) => a + b, 0).toFixed(1), max: xs.length ? +Math.max(...xs).toFixed(1) : 0 }; };
const per = (k) => +((after[k] - before[k]) / seconds).toFixed(1);
const gcs = main.filter((e) => e.name === 'MinorGC' || e.name === 'MajorGC');
const byKind = { minor: [], major: [] };
for (const e of main.filter((x) => x.name === 'V8.GC_HEAP_EXTERNAL_EPILOGUE')) {
  const owner = gcs.filter((g) => g.ts <= e.ts + e.dur && e.ts - (g.ts + g.dur) < 50000).sort((a, b) => b.ts - a.ts)[0];
  (owner && owner.name === 'MajorGC' ? byKind.major : byKind.minor).push(e.dur / 1000);
}
const longestEpilogue = main.filter((x) => x.name === 'V8.GC_HEAP_EXTERNAL_EPILOGUE').sort((a, b) => b.dur - a.dur)[0];
const inside = longestEpilogue ? events.filter((x) => x.pid === longestEpilogue.pid && x.tid === longestEpilogue.tid && x.ph === 'X' && x.ts >= longestEpilogue.ts && x.ts + (x.dur || 0) <= longestEpilogue.ts + longestEpilogue.dur && x !== longestEpilogue).sort((a, b) => b.dur - a.dur).slice(0, 14).map((x) => [x.name, x.cat, +((x.dur || 0) / 1000).toFixed(2)]) : [];
const around = longestEpilogue ? events.filter((x) => x.pid === longestEpilogue.pid && x.tid === longestEpilogue.tid && x.ph === 'X' && x !== longestEpilogue && x.ts <= longestEpilogue.ts && x.ts + (x.dur || 0) >= longestEpilogue.ts + longestEpilogue.dur).sort((a, b) => (b.dur || 0) - (a.dur || 0)).map((x) => [x.name, +((x.dur || 0) / 1000).toFixed(1), JSON.stringify(x.args || {}).slice(0, 220)]) : [];
const majors = main.filter((x) => x.name === 'MajorGC').slice(0, 3).map((x) => JSON.stringify(x.args || {}).slice(0, 300));
const kind = (xs) => ({ n: xs.length, ms: +xs.reduce((a, b) => a + b, 0).toFixed(1), max: xs.length ? +Math.max(...xs).toFixed(1) : 0 });
return 'RESULT ' + JSON.stringify({ buildSteps: after.buildSteps, types: after.typeRegistrations, hidden: [hiddenAtStart, hiddenAtEnd], around, majors, instance: after.instance, instanceMemoryMB: after.instanceMemoryMB, inside, variant, seconds: +seconds.toFixed(1), wrappersPerS: per('wrappers'), epilogueMinor: kind(byKind.minor), epilogueMajor: kind(byKind.major), registerPerS: per('register'), unregisterPerS: per('unregister'), weakRefsPerS: per('weakRefs'), registries: after.registries, memoryMB: after.memoryMB, table: after.table, ready: after.ready, panic: after.panic, epilogue: sum('V8.GC_HEAP_EXTERNAL_EPILOGUE'), minor: sum('MinorGC'), major: sum('MajorGC') });
