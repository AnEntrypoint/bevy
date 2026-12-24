'use strict';

const speedInPage = () => {
  const POOL = 6, QUERIES = 512, BLOCK = 32, EVERY = 3, HEADS = 60000;
  const BLOCKS = { bc1: 0.5, bc4: 0.5, bc: 1, astc: 1, 'etc2-rgb8': 0.5, 'etc2-rgba8': 1, eac: 1 };
  const rec = { isOn: false, isDeep: false, isMetered: false, presents: [], turns: [], programs: [], tasks: [], wasm: [], uploaded: 0, writes: 0, buffers: 0, bufferBytes: 0, textures: 0, textureBytes: 0, wholeAt: null, memory: null, shown: 0, frames: [], want: null, picture: null };
  globalThis.__speed = rec;
  rec.isEmpty = location.pathname.endsWith('/speed-empty.html');
  const now = () => performance.now();
  try { new PerformanceObserver((list) => { for (const { startTime, duration } of list.getEntries()) if (rec.tasks.length < HEADS) rec.tasks.push([startTime, duration]); }).observe({ type: 'longtask', buffered: true }); } catch { rec.tasks = null; }

  for (const name of ['compile', 'compileStreaming', 'instantiate', 'instantiateStreaming']) {
    const real = WebAssembly[name];
    if (!real) continue;
    WebAssembly[name] = async function (...given) {
      const from = now(), made = await real.apply(this, given);
      const instance = made.instance ?? made;
      rec.wasm.push([name, from, now(), Boolean(instance.exports?.draw_boot)]);
      const memory = Object.values(instance.exports ?? {}).find((one) => one instanceof WebAssembly.Memory);
      if (memory && (!rec.memory || memory.buffer.byteLength > rec.memory.buffer.byteLength)) rec.memory = memory;
      return made;
    };
  }

  const lookAtPicture = () => {
    const canvas = rec.want, small = new OffscreenCanvas(96, 54), brush = small.getContext('2d', { willReadFrequently: true });
    rec.want = null;
    brush.drawImage(canvas, 0, 0, 96, 54);
    const { data } = brush.getImageData(0, 0, 96, 54), seen = new Set();
    for (let i = 0; i < data.length; i += 4) seen.add((data[i] >> 3) << 10 | (data[i + 1] >> 3) << 5 | data[i + 2] >> 3);
    rec.picture = { colours: seen.size };
  };
  const ask = globalThis.requestAnimationFrame.bind(globalThis);
  globalThis.requestAnimationFrame = (work) => ask((ms) => {
    const shownBefore = rec.shown;
    const from = now(), clock = rec.isDeep ? globalThis.__roomView.clock() : 0;
    try { work(ms); } finally {
      if (rec.isOn) rec.turns.push([from, now() - from, rec.isDeep ? globalThis.__roomView.clock() - clock : 0, performance.memory?.usedJSHeapSize ?? 0, rec.uploaded]);
      if (rec.want && rec.shown > shownBefore) lookAtPicture();
      if (rec.isMetered) endFrame();
    }
  });
  if (typeof GPUDevice === 'undefined') return;

  const wrap = (proto, name, make) => { const real = proto[name]; if (real) proto[name] = make(real); };
  const shaders = new WeakMap(), pipes = new WeakMap(), views = new WeakMap(), sizes = new WeakMap();
  let device = null;
  const hashOf = (text) => { let hash = 2166136261; for (let i = 0; i < text.length; i += 1) hash = Math.imul(hash ^ text.charCodeAt(i), 16777619); return text.length + ':' + (hash >>> 0); };
  const gone = new FinalizationRegistry((held) => drop(held));
  const drop = (held) => {
    if (held.isGone) return;
    held.isGone = true;
    rec[held.kind + 's'] -= 1;
    rec[held.kind + 'Bytes'] -= held.bytes;
  };
  const keep = (thing, kind, bytes) => {
    const held = { kind, bytes, isGone: false };
    rec[kind + 's'] += 1;
    rec[kind + 'Bytes'] += bytes;
    sizes.set(thing, held);
    gone.register(thing, held);
    return thing;
  };
  const perPixel = (format) => {
    const packed = Object.keys(BLOCKS).find((name) => format.startsWith(name));
    if (packed) return BLOCKS[packed];
    if (/^(depth24|depth32float$|rgb10|rgb9|rg11)/.test(format)) return 4;
    if (format === 'depth16unorm') return 2;
    if (format === 'stencil8') return 1;
    if (format === 'depth32float-stencil8') return 5;
    const [, parts, bits] = /^(rgba|bgra|rg|r)(\d+)/.exec(format) ?? [null, 'rgba', '8'];
    return parts.length * Number(bits) / 8;
  };
  const wide = (size) => (typeof size[Symbol.iterator] === 'function' ? [...size] : [size.width, size.height, size.depthOrArrayLayers]).concat(1, 1, 1).slice(0, 3).map((n) => n ?? 1);
  const textureSize = (given) => {
    const [w, h, d] = wide(given.size), pixel = perPixel(given.format) * (given.sampleCount ?? 1), isDeep = given.dimension === '3d';
    let bytes = 0;
    for (let mip = 0; mip < (given.mipLevelCount ?? 1); mip += 1) bytes += Math.max(1, w >> mip) * Math.max(1, h >> mip) * (isDeep ? Math.max(1, d >> mip) : d) * pixel;
    return bytes;
  };
  wrap(GPUAdapter.prototype, 'requestDevice', (real) => async function (...given) { device = await real.apply(this, given); return device; });
  wrap(GPUDevice.prototype, 'createBuffer', (real) => function (given) { return keep(real.call(this, given), 'buffer', given.size); });
  wrap(GPUDevice.prototype, 'createTexture', (real) => function (given) { return keep(real.call(this, given), 'texture', textureSize(given)); });
  for (const { prototype } of [GPUBuffer, GPUTexture]) wrap(prototype, 'destroy', (real) => function () { const held = sizes.get(this); if (held) drop(held); return real.call(this); });
  wrap(GPUTexture.prototype, 'createView', (real) => function (...given) { const view = real.apply(this, given); views.set(view, this); return view; });
  wrap(GPUDevice.prototype, 'createShaderModule', (real) => function (given) {
    const from = now(), made = real.call(this, given);
    shaders.set(made, hashOf(given.code));
    rec.programs.push([from, now() - from, 'words']);
    return made;
  });
  for (const name of ['createRenderPipeline', 'createComputePipeline', 'createRenderPipelineAsync', 'createComputePipelineAsync']) wrap(GPUDevice.prototype, name, (real) => function (given) {
    const from = now(), made = real.call(this, given), hash = shaders.get((given.vertex ?? given.compute).module), entry = [from, now() - from, name];
    rec.programs.push(entry);
    if (made instanceof Promise) made.then((pipe) => { pipes.set(pipe, hash); entry.push(now() - from); }, () => null);
    else pipes.set(made, hash);
    return made;
  });
  wrap(GPUQueue.prototype, 'writeBuffer', (real) => function (...given) { rec.uploaded += given[4] ?? given[2].byteLength - (given[3] ?? 0); rec.writes += 1; return real.apply(this, given); });
  wrap(GPUQueue.prototype, 'writeTexture', (real) => function (...given) { const [w, h, d] = wide(given[3]); rec.uploaded += (given[2].bytesPerRow ?? w * 4) * (given[2].rowsPerImage ?? h) * d; rec.writes += 1; return real.apply(this, given); });
  wrap(GPUQueue.prototype, 'copyExternalImageToTexture', (real) => function (...given) { const [w, h] = wide(given[2]); rec.uploaded += w * h * 4; rec.writes += 1; return real.apply(this, given); });
  wrap(GPUCanvasContext.prototype, 'getCurrentTexture', (real) => function () {
    rec.shown += 1;
    if (rec.isOn) rec.presents.push(now());
    if (!rec.firstAt) { rec.firstAt = now(); rec.canvas = this.canvas; }
    return real.call(this);
  });

  const pool = [];
  let made = 0, sample = null, drawnIn = -1, drawings = 0, isDue = false;
  const spans = new WeakMap(), passes = new WeakMap();
  const slotNow = () => {
    if (sample) return sample;
    if (drawnIn !== rec.shown) { drawnIn = rec.shown; drawings += 1; isDue = drawings % EVERY === 0; }
    if (!isDue || !device) return null;
    isDue = false;
    let slot = pool.pop();
    if (!slot && made < POOL) {
      made += 1;
      slot = { set: device.features.has('timestamp-query') ? device.createQuerySet({ type: 'timestamp', count: QUERIES }) : null };
      if (slot.set) {
        slot.stamps = device.createBuffer({ size: QUERIES * 8, usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC });
        slot.read = device.createBuffer({ size: QUERIES * 8, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
      }
    }
    if (!slot) return null;
    sample = { from: rec.shown, slot, used: 0, passes: [], isBroken: false };
    return sample;
  };
  const targetOf = (given) => {
    const attached = (given.colorAttachments ? [...given.colorAttachments] : []).filter(Boolean), textures = attached.map(({ view }) => views.get(view) ?? view).filter((one) => one?.width);
    const depth = given.depthStencilAttachment && (views.get(given.depthStencilAttachment.view) ?? given.depthStencilAttachment.view), size = textures[0] ?? depth;
    const said = size?.width ? size.width + 'x' + size.height : 'unknown size';
    return textures.length === 0 ? 'depth only ' + said : said + ' ' + [...new Set(textures.map(({ format }) => format))].join('+') + (textures.length > 1 ? ' x' + textures.length : '') + (depth ? ' with depth' : '');
  };
  const begins = (kind) => (real) => function (given = {}) {
    if (!rec.isMetered) return real.call(this, given);
    const its = slotNow();
    if (!its) return real.call(this, given);
    const one = { kind, target: kind === 'compute' ? '' : targetOf(given), draws: 0, indirect: 0, triangles: 0, instances: 0, dispatches: 0, programs: {}, pipe: null, at: -1 };
    its.passes.push(one);
    if (given.timestampWrites) its.isBroken = true;
    else if (its.slot.set) {
      let block = spans.get(this);
      if (!block || block.count === BLOCK) { block = its.used + BLOCK <= QUERIES ? { from: its.used, count: 0, its } : null; its.used += BLOCK; if (block) (spans.get(this)?.all ?? []).push(block); if (block) { block.all = spans.get(this)?.all ?? [block]; spans.set(this, block); } }
      if (block) {
        one.at = block.from + block.count;
        block.count += 2;
        given.timestampWrites = { querySet: its.slot.set, beginningOfPassWriteIndex: one.at, endOfPassWriteIndex: one.at + 1 };
      } else its.isBroken = true;
    }
    const pass = real.call(this, given);
    passes.set(pass, one);
    return pass;
  };
  const endFrame = () => {
    const its = sample;
    if (!its || its.from === rec.shown) return;
    sample = null;
    const ended = now(), { slot } = its;
    let lag = null;
    device.queue.onSubmittedWorkDone().then(() => { lag = now() - ended; if (its.told) its.told.lagMs = lag; }, () => null);
    const tell = (stamps) => {
      const ms = (one) => (stamps && one.at >= 0 ? Number(stamps[one.at + 1] - stamps[one.at]) / 1e6 : null);
      const used = stamps ? its.passes.filter(({ at }) => at >= 0) : [], least = (list) => list.reduce((a, b) => (b < a ? b : a)), most = (list) => list.reduce((a, b) => (b > a ? b : a));
      const spanMs = used.length ? Number(most(used.map(({ at }) => stamps[at + 1])) - least(used.map(({ at }) => stamps[at]))) / 1e6 : null;
      rec.frames.push(its.told = { isTimed: Boolean(stamps), lagMs: lag, spanMs, passes: its.passes.map(({ pipe, at, ...one }) => ({ ...one, ms: ms({ at }) })) });
      pool.push(slot);
    };
    if (!slot.set || its.isBroken || its.passes.length === 0) { tell(null); return; }
    slot.read.mapAsync(GPUMapMode.READ).then(() => { const stamps = new BigUint64Array(slot.read.getMappedRange()).slice(); slot.read.unmap(); tell(stamps); }, () => { pool.push(slot); });
  };
  let isLaid = false;
  rec.meter = (is) => {
    rec.isMetered = is;
    if (isLaid || !is) return;
    isLaid = true;
    wrap(GPUCommandEncoder.prototype, 'beginRenderPass', begins('render'));
    wrap(GPUCommandEncoder.prototype, 'beginComputePass', begins('compute'));
    wrap(GPUCommandEncoder.prototype, 'finish', (real) => function (...given) {
      const last = spans.get(this);
      if (last) {
        spans.delete(this);
        const { set, stamps, read } = last.its.slot;
        for (const { from, count } of last.all) { this.resolveQuerySet(set, from, count, stamps, from * 8); this.copyBufferToBuffer(stamps, from * 8, read, from * 8, count * 8); }
      }
      return real.apply(this, given);
    });
    const counts = (proto, name, count) => wrap(proto, name, (real) => function (...given) { const one = passes.get(this); if (one) count(one, given); return real.apply(this, given); });
    const draws = (one, triangles) => { one.draws += 1; const name = one.pipe ?? 'unknown'; const its = one.programs[name] ??= [0, 0]; its[0] += 1; its[1] += triangles; };
    for (const { prototype } of [GPURenderPassEncoder, GPUComputePassEncoder]) counts(prototype, 'setPipeline', (one, [pipe]) => { one.pipe = pipes.get(pipe) ?? null; });
    for (const name of ['draw', 'drawIndexed']) counts(GPURenderPassEncoder.prototype, name, (one, [count, instances = 1]) => { const triangles = Math.floor(count / 3) * instances; one.triangles += triangles; one.instances += instances; draws(one, triangles); });
    for (const name of ['drawIndirect', 'drawIndexedIndirect']) counts(GPURenderPassEncoder.prototype, name, (one) => { one.indirect += 1; draws(one, 0); });
    for (const name of ['dispatchWorkgroups', 'dispatchWorkgroupsIndirect']) counts(GPUComputePassEncoder.prototype, name, (one) => { one.dispatches += 1; (one.programs[one.pipe ?? 'unknown'] ??= [0, 0])[0] += 1; });
  };
  rec.programNames = async (path) => {
    const { allPrograms } = await import(new URL(path, location.href.replace(/[?#].*$/, '')).href);
    if (!allPrograms) return {};
    return Object.fromEntries([...allPrograms().values()].map((one) => [hashOf(one.wgsl ?? one.words), one.where]));
  };
  rec.skipped = async (path) => {
    const { live } = await import(new URL(path, location.href.replace(/[?#].*$/, '')).href);
    return live?.skipped ?? null;
  };
  rec.window = (is, isDeep = false) => {
    if (is) Object.assign(rec, { presents: [], turns: [], from: now(), programsFrom: rec.programs.length, uploadedFrom: rec.uploaded, writesFrom: rec.writes });
    rec.isOn = is;
    rec.isDeep = is && isDeep;
    if (is) return null;
    const to = now();
    return { from: rec.from, to, presents: rec.presents, turns: rec.turns, programs: rec.programs.slice(rec.programsFrom), tasks: rec.tasks?.filter(([at]) => at >= rec.from && at <= to) ?? null, uploaded: rec.uploaded - rec.uploadedFrom, writes: rec.writes - rec.writesFrom };
  };
  rec.held = () => ({ buffers: rec.buffers, bufferBytes: rec.bufferBytes, textures: rec.textures, textureBytes: rec.textureBytes, wasmBytes: rec.memory?.buffer.byteLength ?? null, heapBytes: performance.memory?.usedJSHeapSize ?? null, programs: rec.programs.filter(([, , name]) => name !== 'words').length });
  function speedMarkSpin() { const from = now(); while (now() - from < 30); return from; }
  rec.mark = speedMarkSpin;
};

const watchForWhole = (look, person) => {
  if (globalThis.__speed.isEmpty) return;
  const every = setInterval(async () => {
    const rec = globalThis.__speed;
    if (!rec?.firstAt || rec.wholeAt !== null) return;
    if (await look(person).catch(() => false) && globalThis.__roomView.drawn() && rec.wholeAt === null) { rec.wholeAt = performance.now(); clearInterval(every); }
  }, 20);
};

module.exports = { speedInPage, watchForWhole };
