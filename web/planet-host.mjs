const WHOLE_TRIES = 3;
const WHOLE_RETRY_MS = 500;
const RANGE_TRIES = 12;
const RANGE_RETRY_MS = 500;
const RANGE_RETRY_MOST_MS = 8000;
const RANGE_FIRST_BYTES = 65536;
const RANGE_LEAST_BYTES = 32768;
const RANGE_MOST_BYTES = 1048576;
const RANGE_QUICK_MS = 250;
const RANGE_SLOW_MS = 1000;
const REST_SHARE = 0.5;
const REST_MOST_MS = 2000;
const BUSY_POLL_MS = 100;
const BUSY_MOST_MS = 10000;
const PLAYABLE_POLL_MS = 500;
const WORKERS_LATE_MS = 20000;
const WORKERS_MOST = 4;

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function fetchWhole(name, base, open = (wanted) => fetch(new URL('./' + wanted, base))) {
  for (let attempt = 0; ; attempt += 1) {
    try {
      const response = await open(name);
      if (!response.ok) throw new Error(name + ': HTTP ' + response.status);
      return new Uint8Array(await response.arrayBuffer());
    } catch (error) {
      if (attempt === WHOLE_TRIES - 1) { console.error('[planet-assets] ' + error); throw error; }
      await wait(WHOLE_RETRY_MS * (attempt + 1));
    }
  }
}

const joined = (parts, length) => {
  const whole = new Uint8Array(length);
  let at = 0;
  for (const part of parts) {
    whole.set(part, at);
    at += part.length;
  }
  return whole;
};

async function askRange(address, from, size, get) {
  const answer = await get(address, { headers: { Range: 'bytes=' + from + '-' + (from + size - 1) }, priority: 'low' });
  if (answer.status === 200) return { whole: new Uint8Array(await answer.arrayBuffer()) };
  if (answer.status !== 206) throw new Error(address + ' answered ' + answer.status);
  const [, first, length] = /^bytes (\d+)-\d+\/(\d+)$/.exec(answer.headers.get('content-range') ?? '') ?? [];
  const bytes = new Uint8Array(await answer.arrayBuffer());
  if (Number(first) !== from || !(Number(length) > 0) || !bytes.length) throw new Error(address + ' answered another range than ' + from);
  return { bytes, length: Number(length) };
}

export async function fetchPaced(address, { busy = null, get = (target, options) => fetch(target, options), pause = wait, clock = () => performance.now() } = {}) {
  let parts = [];
  let at = 0;
  let length = null;
  let size = RANGE_FIRST_BYTES;
  let failures = 0;
  while (length === null || at < length) {
    for (let waited = 0; busy && busy() && waited < BUSY_MOST_MS; waited += BUSY_POLL_MS) await pause(BUSY_POLL_MS);
    const asked = clock();
    try {
      const got = await askRange(address, at, size, get);
      if (got.whole) return got.whole;
      if (length !== null && got.length !== length) {
        parts = [];
        at = 0;
        length = null;
        throw new Error(address + ' changed while it was fetched');
      }
      parts.push(got.bytes);
      at += got.bytes.length;
      length = got.length;
      failures = 0;
    } catch (error) {
      failures += 1;
      if (failures === RANGE_TRIES) throw error;
      size = RANGE_LEAST_BYTES;
      await pause(Math.min(RANGE_RETRY_MOST_MS, RANGE_RETRY_MS * 2 ** (failures - 1)));
      continue;
    }
    const took = clock() - asked;
    if (took < RANGE_QUICK_MS) size = Math.min(RANGE_MOST_BYTES, size * 2);
    else if (took > RANGE_SLOW_MS) size = Math.max(RANGE_LEAST_BYTES, size / 2);
    if (busy && at < length) await pause(Math.min(REST_MOST_MS, took * REST_SHARE));
  }
  return joined(parts, length);
}

export async function unpacked(bytes) {
  if (bytes[0] !== 0x1f || bytes[1] !== 0x8b) return bytes;
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

export function workersWanted(query, cores = navigator.hardwareConcurrency) {
  return query.has('workers') ? Number(query.get('workers')) : Math.max(1, Math.min(WORKERS_MOST, (cores || 4) - 2));
}

export function pumpPool(app) {
  const bulky = new Map();
  let nextBulkyId = 1;
  let markReady = null;
  let markFailed = null;
  const pool = {
    ready: false,
    workers: [],
    failures: [],
    get built() { return app.worker_job_counts()[0]; },
    get pending() { return { size: app.worker_job_counts()[1] + bulky.size }; },
  };
  pool.whenReady = new Promise((resolve, reject) => { markReady = resolve; markFailed = reject; });
  pool.whenReady.catch(() => {});
  const flush = () => {
    pool.workers.forEach((handle, index) => {
      const words = app.take_worker_jobs(index);
      if (words.length) handle.postMessage({ type: 'jobs', words }, [words.buffer]);
    });
  };
  pool.flushSoon = () => queueMicrotask(flush);
  const dispatchBulky = (message, weight) => new Promise((resolve, reject) => {
    const worker = app.lease_worker(weight);
    if (worker === undefined) { reject(new Error('no pump worker is ready')); return; }
    const id = nextBulkyId++;
    bulky.set(id, { resolve, reject, worker, weight });
    pool.workers[worker].postMessage({ ...message, id });
  });
  const settleBulky = (message) => {
    const job = bulky.get(message.id);
    if (!job) return;
    bulky.delete(message.id);
    app.release_worker(job.worker, job.weight);
    if (message.type === 'done') job.resolve(message.bytes); else job.reject(new Error(message.error));
  };
  const lose = (index, error) => {
    pool.failures.push(error);
    console.error('[pump-worker] ' + index + ' stopped: ' + error);
    pool.workers[index].terminate();
    for (const [id, job] of bulky) {
      if (job.worker === index) settleBulky({ type: 'error', id, error });
    }
    app.worker_lost(index);
    if (pool.failures.length >= pool.workers.length && !pool.ready) markFailed(new Error(error));
  };
  pool.climateFace = (seed, face, res, maxLevel) => dispatchBulky({ type: 'climateFace', seed, face, res, maxLevel }, 1);
  pool.terrainLayers = async () => dispatchBulky({ type: 'layers', assets: await window.__planetAsset('planet-terrain.bin') }, 1000);
  pool.setClimate = (res, bytes) => { for (const handle of pool.workers) handle.postMessage({ type: 'climate', res, bytes }); };
  const open = ({ module, glue, worker, wanted, seed }) => {
    if (!module || !(wanted > 0) || typeof Worker === 'undefined') { markFailed(new Error('pump workers are off')); return; }
    for (let index = 0; index < wanted; index++) {
      const handle = new Worker(worker, { type: 'module' });
      handle.onmessage = (event) => {
        const message = event.data;
        if (message.type === 'packed') {
          app.accept_worker_results(message.bytes);
          if (message.bytes.buffer.transfer) message.bytes.buffer.transfer(0);
        } else if (message.type === 'ready') {
          pool.ready = true;
          app.worker_ready(index);
          markReady(pool);
        } else if (message.type === 'lost') {
          lose(index, message.error);
        } else {
          settleBulky(message);
        }
      };
      handle.onerror = (event) => lose(index, String(event.message || event));
      handle.postMessage({ type: 'init', module, glue: String(glue), seed });
      pool.workers.push(handle);
    }
  };
  return { pool, open };
}

const packedName = (name) => name.replace(/\.bin$/, '.gz.bin');

export function hostGamePlanet({ app, module, glue, worker, base, query, busy = null, get, pause = wait }) {
  const { pool, open } = pumpPool(app);
  const fetched = new Map();
  let begin = null;
  const begun = new Promise((resolve) => { begin = resolve; });
  let line = begun;
  const queueUp = (name) => {
    const bytes = line.then(() => fetchPaced(new URL('./' + packedName(name), base).href, { busy, ...(get && { get }), pause })).then(unpacked);
    line = bytes.catch(() => {});
    bytes.catch((error) => console.error('[planet-assets] ' + error));
    return bytes;
  };
  fetched.set('planet-terrain.bin', queueUp('planet-terrain.bin'));
  window.__planetAsset = (name) => {
    const early = fetched.get(name);
    fetched.delete(name);
    return early ?? queueUp(name);
  };
  window.__pumpWorkers = pool;
  return async () => {
    while (!app.planet_playable()) await pause(PLAYABLE_POLL_MS);
    open({ module, glue, worker, wanted: workersWanted(query) });
    begin();
    await Promise.race([pool.whenReady.catch(() => {}), pause(WORKERS_LATE_MS)]);
    app.release_planet();
  };
}
