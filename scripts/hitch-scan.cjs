#!/usr/bin/env node
'use strict';
const fs = require('fs');
const { readNames, labeler } = require('./lib/wasm-names.cjs');

const args = Object.fromEntries(process.argv.slice(2).map((a) => { const [k, ...v] = a.replace(/^--/, '').split('='); return [k, v.join('=')]; }));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function gatePort(gate) {
  try {
    const recorded = Number(fs.readFileSync(`${gate}/.playwriter/debug-port`, 'utf8').trim());
    if (recorded) return recorded;
  } catch (_) {}
  try {
    const target = fs.readlinkSync(`${gate}/chrome-profile/SingletonLock`);
    const pid = target.split('-').pop();
    const cmdline = fs.readFileSync(`/proc/${pid}/cmdline`, 'utf8').split('\0');
    const flag = cmdline.find((a) => a.startsWith('--remote-debugging-port='));
    return flag ? Number(flag.split('=')[1]) : null;
  } catch (_) {
    return null;
  }
}


function hook() {
  const rec = { present: [], raf: [], gpu: [], longtask: [], holes: [] };
  window.__hitch = rec;
  setInterval(() => {
    try {
      const lod = JSON.parse(document.getElementById('app-status')?.dataset.planetState || '{}').lod;
      if (lod && typeof lod.holes === 'number') rec.holes.push([performance.now(), lod.holes, lod.visibleLeaves, typeof lod.overlaps === 'number' ? lod.overlaps : null, typeof lod.nearDeficit === 'number' ? lod.nearDeficit : null, typeof lod.nearStalled === 'number' ? lod.nearStalled : null]);
    } catch (error) {}
  }, 1000);
  const nativeRaf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => nativeRaf((time) => {
    const start = performance.now();
    try { callback(time); } finally { rec.raf.push([start, performance.now() - start]); }
  });
  const wrap = (proto, name, size) => {
    if (!proto || !proto[name]) return;
    const original = proto[name];
    proto[name] = function () {
      const start = performance.now();
      const result = original.apply(this, arguments);
      const label = /Pipeline|ShaderModule/.test(name) && arguments[0] && arguments[0].label;
      rec.gpu.push([start, name, size ? size(arguments) : 0, performance.now() - start, label || '']);
      return result;
    };
  };
  const device = window.GPUDevice && window.GPUDevice.prototype;
  for (const name of ['createRenderPipeline', 'createComputePipeline', 'createRenderPipelineAsync', 'createComputePipelineAsync', 'createShaderModule', 'createBindGroupLayout', 'createPipelineLayout']) wrap(device, name);
  wrap(device, 'createBuffer', (a) => (a[0] && a[0].size) || 0);
  wrap(device, 'createTexture', (a) => {
    const size = a[0] && a[0].size;
    if (!size) return 0;
    const [w, h, d] = Array.isArray(size) ? [size[0], size[1] || 1, size[2] || 1] : [size.width, size.height || 1, size.depthOrArrayLayers || 1];
    return w * h * d * 4;
  });
  const queue = window.GPUQueue && window.GPUQueue.prototype;
  wrap(queue, 'writeBuffer', (a) => (a[4] !== undefined ? a[4] : (a[2] && a[2].byteLength) || 0));
  wrap(queue, 'writeTexture', (a) => (a[1] && a[1].byteLength) || 0);
  wrap(queue, 'submit', (a) => (a[0] || []).length);
  wrap(window.GPUBuffer && window.GPUBuffer.prototype, 'mapAsync');
  const context = window.GPUCanvasContext && window.GPUCanvasContext.prototype;
  if (context) {
    const current = context.getCurrentTexture;
    context.getCurrentTexture = function () { rec.present.push(performance.now()); return current.apply(this, arguments); };
  }
  try { new PerformanceObserver((list) => { for (const entry of list.getEntries()) rec.longtask.push([entry.startTime, entry.duration]); }).observe({ type: 'longtask', buffered: true }); } catch (_) {}
  function hitchMarkSpin() { const start = performance.now(); while (performance.now() - start < 30) {} return start; }
  window.__hitchMark = hitchMarkSpin;
}

const CATEGORIES = [
  ['pipeline', /PipelineCache|ShaderCache|naga::|wesl|process_queue|create_render_pipeline|create_compute_pipeline|createRenderPipeline|createComputePipeline|createShaderModule|prepare_shaders_between_frames|SpecializedRenderPipelines|SpecializedComputePipelines|specialize/],
  ['bake', /timed_bake|bake_|::layers::|climate|clump|build_tree_assets|impostor|decode_layers/],
  ['upload', /write_buffer|writeBuffer|writeTexture|write_texture|create_buffer|createBuffer|createTexture|create_texture|allocator::|RawBufferVec|BufferVec|copy_sliced|copy_to|prepare_assets/],
  ['streaming', /planet_lod::(?!atlas_render)|planet_veg::stream|planet_veg::gpu::store|decode_patch|decode_placed|offload|planet_water|web_task|yield_slice/],
  ['physics', /avian3d/],
  ['render', /bevy_render|bevy_pbr|bevy_core_pipeline|planet_veg::gpu|planet_sky|atlas_render|wgpu|GPU[A-Z]/],
  ['ecs', /bevy_ecs|bevy_app|bevy_asset|bevy_transform|bevy_camera|bevy_light|bevy_time/],
];

function analyze(profile, page, label, marks) {
  const nodes = new Map(profile.nodes.map((n) => [n.id, n]));
  const parent = new Map();
  for (const n of profile.nodes) for (const c of n.children || []) parent.set(c, n.id);
  const info = new Map();
  const nodeInfo = (id) => {
    if (info.has(id)) return info.get(id);
    const stack = [];
    for (let cur = id; cur !== undefined; cur = parent.get(cur)) stack.push(label(nodes.get(cur).callFrame));
    const leaf = stack[0];
    const system = stack.find((name) => name.startsWith('system ')) || null;
    const joined = stack.join(' | ');
    let category = 'other';
    if (leaf === '(idle)') category = 'idle';
    else if (leaf === '(garbage collector)') category = 'gc';
    else if (leaf === '(program)') category = 'browser';
    else for (const [name, re] of CATEGORIES) if (re.test(joined)) { category = name; break; }
    const top = stack[stack.length - 2] || leaf;
    const value = { leaf, system, category, top, mark: joined.includes('hitchMarkSpin') };
    info.set(id, value);
    return value;
  };
  const times = [];
  let t = profile.startTime;
  for (const d of profile.timeDeltas) { t += d; times.push(t); }
  const markSamples = [];
  for (let i = 0; i < profile.samples.length; i++) if (nodeInfo(profile.samples[i]).mark) markSamples.push(times[i] / 1000);
  if (!markSamples.length) throw new Error('no calibration mark in the profile');
  const firstRun = markSamples.filter((x) => x < markSamples[0] + 100);
  const lastRun = markSamples.filter((x) => x > markSamples[markSamples.length - 1] - 100);
  const offset = firstRun[0] - marks[0];
  const drift = lastRun[0] - marks[1] - offset;
  const samples = profile.samples.map((id, i) => ({ at: times[i] / 1000 - offset, ms: (profile.timeDeltas[i + 1] || 0) / 1000, ...nodeInfo(id) }));
  const presents = page.present.filter((x) => x >= marks[0] + 40 && x <= marks[1]);
  const intervals = presents.slice(1).map((b, k) => ({ a: presents[k], b, dt: b - presents[k] }));
  const sorted = intervals.map((r) => r.dt).sort((x, y) => y - x);
  const top1 = sorted.length ? sorted[Math.floor(sorted.length * 0.01)] : Infinity;
  const pick = (r) => r.dt > 33.4 || r.dt >= top1;
  const hitches = [];
  let s0 = 0;
  for (const r of intervals) {
    if (!pick(r)) continue;
    while (s0 < samples.length && samples[s0].at < r.a) s0++;
    const byCat = {};
    const bySystem = {};
    const byLeaf = {};
    let busy = 0;
    for (let i = s0; i < samples.length && samples[i].at < r.b; i++) {
      const s = samples[i];
      byCat[s.category] = (byCat[s.category] || 0) + s.ms;
      if (s.category === 'idle') continue;
      busy += s.ms;
      const key = s.system || s.top;
      bySystem[key] = (bySystem[key] || 0) + s.ms;
      byLeaf[s.leaf] = (byLeaf[s.leaf] || 0) + s.ms;
    }
    const events = {};
    const labels = [];
    for (const [at, name, size, dur, gpuLabel] of page.gpu) {
      if (at < r.a - 5 || at >= r.b) continue;
      const e = events[name] || (events[name] = { n: 0, bytes: 0, ms: 0 });
      e.n++; e.bytes += size; e.ms += dur;
      if (gpuLabel) labels.push(gpuLabel);
    }
    const raf = page.raf.filter(([at]) => at >= r.a && at < r.b).reduce((sum, [, d]) => sum + d, 0);
    let pump = 0;
    for (let k = 1; k < page.pump.length; k += 2) if (page.pump[k - 1] > r.a && page.pump[k - 1] <= r.b + 5) pump += page.pump[k];
    const gpu = page.gpuSamples.filter(([at]) => at >= r.a - 20 && at < r.b).reduce((m, [, total]) => Math.max(m, total), 0);
    const longtask = page.longtask.filter(([at, d]) => at < r.b && at + d > r.a).reduce((m, [, d]) => Math.max(m, d), 0);
    const cats = Object.entries(byCat).filter(([k]) => k !== 'idle').sort((x, y) => y[1] - x[1]);
    const label = busy < 0.4 * r.dt ? (gpu > 0.6 * r.dt ? 'gpu' : 'offthread') : cats[0][0];
    const round = (o) => Object.fromEntries(Object.entries(o).sort((x, y) => y[1] - x[1]).slice(0, 5).map(([k, v]) => [k.slice(0, 120), +v.toFixed(1)]));
    hitches.push({ pipelines: labels.slice(0, 12), at: +(r.a - marks[0]).toFixed(0), dt: +r.dt.toFixed(1), label, busy: +busy.toFixed(1), raf: +raf.toFixed(1), pump: +pump.toFixed(1), gpu: +gpu.toFixed(1), longtask: +longtask.toFixed(0), cats: round(byCat), systems: round(bySystem), leaves: round(byLeaf), events: Object.fromEntries(Object.entries(events).filter(([name, e]) => !/writeBuffer|submit/.test(name) || e.bytes > 1e6 || e.n > 60).map(([k, e]) => [k, { n: e.n, mb: +(e.bytes / 1e6).toFixed(2), ms: +e.ms.toFixed(1) }])) });
  }
  const byLabel = {};
  for (const h of hitches) {
    const l = byLabel[h.label] || (byLabel[h.label] = { n: 0, over33: 0, over50: 0, worst: 0 });
    l.n++; if (h.dt > 33.4) l.over33++; if (h.dt > 50) l.over50++; l.worst = Math.max(l.worst, h.dt);
  }
  const gc = [];
  let run = null;
  for (const s of samples) {
    if (s.at < marks[0] || s.at > marks[1]) continue;
    if (s.category === 'gc') {
      if (run && s.at - run.end < 2) run.end = s.at + s.ms;
      else { if (run) gc.push(run.end - run.start); run = { start: s.at, end: s.at + s.ms }; }
    } else if (run && s.at - run.end >= 2) { gc.push(run.end - run.start); run = null; }
  }
  if (run) gc.push(run.end - run.start);
  const compiles = page.gpu.filter(([at, name]) => name === 'createShaderModule' && at >= marks[0] && at <= marks[1]).length;
  const asc = intervals.map((r) => r.dt).sort((x, y) => x - y);
  const q = (p) => (asc.length ? +asc[Math.min(asc.length - 1, Math.floor(p * asc.length))].toFixed(2) : null);
  return {
    n: intervals.length, p50: q(0.5), p99: q(0.99), max: asc.length ? +asc[asc.length - 1].toFixed(1) : null,
    over33: intervals.filter((r) => r.dt > 33.4).length, over50: intervals.filter((r) => r.dt > 50).length, top1: +top1.toFixed(1),
    calibration: { offsetMs: +offset.toFixed(1), driftMs: +drift.toFixed(1) }, byLabel,
    compiles, gcPauses10: gc.filter((ms) => ms >= 10).length, gcMaxMs: gc.length ? +Math.max(...gc).toFixed(1) : 0, gcMs: +gc.reduce((a, b) => a + b, 0).toFixed(1),
    hitches: hitches.sort((x, y) => y.dt - x.dt),
  };
}

function summarizeAllocations(heap, label, seconds) {
  const bySite = new Map();
  let total = 0;
  const walk = (node, parents) => {
    const name = label(node.callFrame);
    const chain = [name, ...parents].filter((n) => n !== '(root)').slice(0, 2).join(' < ');
    if (node.selfSize) {
      bySite.set(chain, (bySite.get(chain) || 0) + node.selfSize);
      total += node.selfSize;
    }
    for (const child of node.children || []) walk(child, [name, ...parents].slice(0, 3));
  };
  walk(heap.head, []);
  return { kbPerSecond: +(total / 1024 / seconds).toFixed(1), bySite: [...bySite.entries()].sort((a, b) => b[1] - a[1]).slice(0, 30).map(([site, bytes]) => [site.slice(0, 220), +(bytes / 1024 / seconds).toFixed(1)]) };
}

async function main() {
  const gate = args.gate || '/data/workspace/tmp/gate-nv-bevy';
  const port = Number(args.port || gatePort(gate));
  if (!port) throw new Error('no debugging port for ' + gate);
  let version = null;
  for (const until = Date.now() + 60000; !version && Date.now() < until;) {
    try { version = await (await fetch('http://127.0.0.1:' + port + '/json/version', { signal: AbortSignal.timeout(3000) })).json(); } catch (_) { await sleep(500); }
  }
  if (!version) throw new Error('no browser on port ' + port);
  const ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  let nextId = 0;
  const pending = new Map();
  ws.onmessage = (message) => {
    const msg = JSON.parse(message.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message)); else resolve(msg.result);
    }
  };
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++nextId;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify(sessionId ? { id, method, params, sessionId } : { id, method, params }));
  });
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
  const on = (method, params) => send(method, params, sessionId);
  const evaluate = async (expression) => {
    const r = await on('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.text + ' ' + JSON.stringify(r.exceptionDetails.exception || {}).slice(0, 300));
    return r.result.value;
  };
  try {
    await on('Page.enable');
    await on('Runtime.enable');
    await on('Profiler.enable');
    await on('Profiler.setSamplingInterval', { interval: Number(args.intervalUs || 500) });
    await on('Page.addScriptToEvaluateOnNewDocument', { source: '(' + hook.toString() + ')();' });
    await on('Emulation.setFocusEmulationEnabled', { enabled: true }).catch(() => {});
    await on('Emulation.setDeviceMetricsOverride', { width: 960, height: 600, deviceScaleFactor: 1, mobile: false }).catch(() => {});
    await on('Page.bringToFront').catch(() => {});
    await on('Page.navigate', { url: args.url });
    let ready = false;
    for (const until = Date.now() + 150000; !ready && Date.now() < until;) {
      ready = await evaluate('document.getElementById("app-status")?.dataset.appReady === "true" || Boolean(window.__bevyPanic)').catch(() => false);
      if (!ready) await sleep(100);
    }
    const readyMs = Math.round(await evaluate('performance.now()'));
    await sleep(Number(args.startAfterReadyMs || 0));
    const table0 = await evaluate('(window.__wasmTable && window.__wasmTable.length) || null');
    if (args.allocations) {
      await on('HeapProfiler.enable');
      await on('HeapProfiler.startSampling', { samplingInterval: Number(args.allocations) > 1 ? Number(args.allocations) : 8192, includeObjectsCollectedByMajorGC: true, includeObjectsCollectedByMinorGC: true });
    }
    await on('Profiler.start');
    const mark0 = await evaluate('window.__hitchMark()');
    await sleep(Number(args.seconds || 20) * 1000);
    const mark1 = await evaluate('window.__hitchMark()');
    const { profile } = await on('Profiler.stop');
    const heap = args.allocations ? (await on('HeapProfiler.stopSampling')).profile : null;
    const page = await evaluate('JSON.stringify({ holes: window.__hitch.holes, present: window.__hitch.present, raf: window.__hitch.raf, gpu: window.__hitch.gpu, longtask: window.__hitch.longtask, pump: Array.from(window.__pumpFrames || []), bakes: window.__startupBakes || [], gpuSamples: ((window.__gpuPassTimer && window.__gpuPassTimer.samples) || []).map((s) => [s.at, s.total]), panic: window.__bevyPanic || null, unsettled: document.getElementById("app-status")?.dataset.unsettled || null, ready: document.getElementById("app-status")?.dataset.appReady === "true" })');
    const data = JSON.parse(page);
    const table1 = await evaluate('(window.__wasmTable && window.__wasmTable.length) || null');
    const shaderKeys = await evaluate('window.__shaderKeys || ""');
    const unlistedShaderKeys = (await evaluate('window.__unlistedShaderKeys || ""')).split('\n').filter(Boolean);
    const shaderCacheEvents = (await evaluate('window.__shaderCacheEvents || ""')).split('\n').filter(Boolean);
    const physicsGate = await evaluate('(() => { try { return (s => s.physics ? { ...s.physics, typeRegistry: s.typeRegistry, atlasPeak: s.lod && s.lod.atlasPeak, atlasRefused: s.lod && s.lod.atlasRefused } : null)(JSON.parse(document.getElementById("app-status").dataset.planetState || "{}")); } catch (e) { return null; } })()');
    if (args.out && shaderKeys) fs.writeFileSync(args.out + '.keys.txt', shaderKeys);
    const allocations = heap ? summarizeAllocations(heap, labeler(readNames(args.names)), (mark1 - mark0) / 1000) : null;
    const counted = (data.holes || []).filter(([at, , visible]) => at >= readyMs + Number(args.holesWarmupMs || 5000) && visible > 0).map(([, holes, visible]) => holes / visible);
    const runs = counted.slice(2).map((_, index) => Math.min(...counted.slice(index, index + 3)));
    const overlapCounts = (data.holes || []).map((sample) => sample[3]).filter((count) => count !== null && count !== undefined);
    const nearAfter = (data.holes || []).filter((sample) => sample[0] >= readyMs + Number(args.nearWarmupMs || 15000) && sample[5] !== null && sample[5] !== undefined);
    const nearHeld = (column) => { const runs3 = nearAfter.slice(2).map((_, index) => Math.min(...nearAfter.slice(index, index + 3).map((sample) => sample[column]))); return runs3.length ? Math.max(...runs3) : null; };
    const terrainHoles = { nearPublished: nearAfter.length > 0, nearShort: nearAfter.filter((sample) => sample[4] > 0).length, nearSamples: nearAfter.length, nearSustained: nearHeld(4), nearStalled: nearHeld(5), overlapsPublished: overlapCounts.length > 0, overlapping: overlapCounts.filter((count) => count > 0).length, mostOverlaps: overlapCounts.length ? Math.max(...overlapCounts) : null, published: (data.holes || []).length > 0, samples: counted.length, worst: counted.length ? +Math.max(...counted).toFixed(4) : null, sustained: runs.length ? +Math.max(...runs).toFixed(4) : counted.length ? +Math.max(...counted).toFixed(4) : null };
    const result = { url: args.url, terrainHoles, unlistedShaderKeys, shaderCacheEvents, physicsGate, readyMs, allocations, externrefTable: [table0, table1], ready: data.ready, panic: data.panic, unsettledAtEnd: data.unsettled, ...analyze(profile, data, labeler(readNames(args.names)), [mark0, mark1]) };
    if (args.out) {
      fs.writeFileSync(args.out + '.json', JSON.stringify(result, null, 1));
      if (args.keepProfile) fs.writeFileSync(args.out + '.cpuprofile', JSON.stringify(profile));
    }
    const brief = { terrainHoles: result.terrainHoles, unlisted: result.unlistedShaderKeys.length, recompiled: result.shaderCacheEvents.filter((e) => e.includes('\trecompiled\t')).length, reused: result.shaderCacheEvents.filter((e) => e.includes('\treused\t')).length, physicsGate: result.physicsGate, allocations: result.allocations && { kbPerSecond: result.allocations.kbPerSecond, top: result.allocations.bySite.slice(0, 8) }, readyMs: result.readyMs, compiles: result.compiles, gcPauses10: result.gcPauses10, gcMaxMs: result.gcMaxMs, externrefTable: result.externrefTable, n: result.n, p50: result.p50, p99: result.p99, max: result.max, over33: result.over33, over50: result.over50, top1: result.top1, calibration: result.calibration, panic: result.panic, byLabel: result.byLabel, worst: result.hitches.slice(0, 8).map((h) => [h.at, h.dt, h.label, Object.keys(h.systems)[0] || '-']) };
    console.log('HITCH-SCAN ' + JSON.stringify(brief));
  } finally {
    const { targetInfos } = await send('Target.getTargets').catch(() => ({ targetInfos: [] }));
    const others = targetInfos.filter((t) => t.type === 'page' && t.targetId !== targetId);
    if (others.length) await send('Target.closeTarget', { targetId }).catch(() => {});
    else await on('Page.navigate', { url: 'about:blank' }).catch(() => {});
    ws.close();
  }
}

main().catch((error) => { console.log('HITCH-SCAN-ERROR ' + String((error && error.stack) || error).slice(0, 600)); process.exit(1); });
