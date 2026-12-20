import init, { start_offscreen } from './bevy-jayzee-wasm.js';

const presents = [];
const wrapPresents = () => {
  const proto = self.GPUCanvasContext && self.GPUCanvasContext.prototype;
  if (!proto) return;
  const current = proto.getCurrentTexture;
  proto.getCurrentTexture = function () {
    presents.push(performance.timeOrigin + performance.now());
    return current.apply(this, arguments);
  };
  setInterval(() => { if (presents.length) self.postMessage({ type: 'presents', at: presents.splice(0) }); }, 100);
};

function startPumpWorkers(compiled, search) {
  const query = new URLSearchParams(search);
  const wanted = query.has('workers') ? Number(query.get('workers')) : Math.max(1, Math.min(3, (navigator.hardwareConcurrency || 4) - 2));
  const pool = { ready: false, workers: [], pending: new Map(), nextId: 1, turn: 0, failures: [], built: 0 };
  let markReady = null;
  let markFailed = null;
  pool.whenReady = new Promise((resolve, reject) => { markReady = resolve; markFailed = reject; });
  pool.whenReady.catch(() => {});
  globalThis.__pumpWorkers = pool;
  if (!(wanted > 0) || typeof Worker === 'undefined') { markFailed(new Error('pump workers are off')); return; }
  const seedText = query.get('seed');
  const seed = seedText !== null && /^[0-9]+$/.test(seedText) ? Number(seedText) : undefined;
  const dispatch = (message) => new Promise((resolve, reject) => {
    const ready = pool.workers.filter((worker) => worker.ready);
    if (!ready.length) { reject(new Error('no pump worker is ready')); return; }
    const worker = ready.reduce((least, candidate) => (candidate.load < least.load ? candidate : least));
    const id = pool.nextId++;
    worker.load += 1;
    pool.pending.set(id, { resolve, reject, worker });
    worker.handle.postMessage({ ...message, id });
  });
  pool.buildPatch = (face, level, x, y) => dispatch({ type: 'patch', face, level, x, y });
  pool.placeChunk = (kind, keyHigh, keyLow) => dispatch({ type: 'chunk', kind, keyHigh, keyLow });
  pool.landHeights = (keys) => dispatch({ type: 'land', keys });
  pool.climateFace = (seed, face, res, maxLevel) => dispatch({ type: 'climateFace', seed, face, res, maxLevel });
  pool.setClimate = (res, bytes) => { for (const worker of pool.workers) worker.handle.postMessage({ type: 'climate', res, bytes }); };
  for (let index = 0; index < wanted; index++) {
    const entry = { ready: false, load: 0, handle: new Worker(new URL('./pump-worker.js', import.meta.url), { type: 'module' }) };
    entry.handle.onmessage = (event) => {
      const message = event.data;
      if (message.type === 'ready') { entry.ready = true; pool.ready = true; markReady(pool); return; }
      if (message.type === 'failed') {
        pool.failures.push(message.error);
        if (pool.failures.length >= pool.workers.length && !pool.ready) markFailed(new Error(message.error));
        return;
      }
      const job = pool.pending.get(message.id);
      if (!job) return;
      pool.pending.delete(message.id);
      job.worker.load -= 1;
      if (message.type === 'done') { pool.built += 1; job.resolve(message.bytes); } else job.reject(new Error(message.error));
    };
    entry.handle.onerror = (event) => { pool.failures.push(String(event.message || event)); };
    entry.handle.postMessage({ type: 'init', module: compiled, seed });
    pool.workers.push(entry);
  }
}

self.onmessage = async (event) => {
  const message = event.data;
  if (!message || message.type !== 'start') return;
  self.__pageSearch = message.search;
  self.__keepGpuLabels = Boolean(message.labels);
  wrapPresents();
  try {
    const adapter = await navigator.gpu.requestAdapter();
    self.__timestampQuery = Boolean(adapter && adapter.features && adapter.features.has('timestamp-query'));
    await init({ module_or_path: message.module });
    startPumpWorkers(message.module, message.search);
    await start_offscreen(message.canvas, message.width, message.height);
  } catch (error) {
    self.postMessage({ type: 'failed', error: String((error && (error.stack || error.message)) || error) });
  }
};
