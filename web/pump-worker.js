import init, { worker_configure, worker_build_patch, worker_place_chunk, worker_land_heights, worker_set_climate, worker_climate_face, worker_terrain_layers, worker_collider_field } from './bevy-jayzee-wasm.js';

let configured = false;
let pendingClimate = null;
const jobs = {
  patch: (message) => worker_build_patch(message.face, message.level, message.x, message.y),
  chunk: (message) => worker_place_chunk(message.kind, message.keyHigh, message.keyLow),
  land: (message) => worker_land_heights(message.keys),
  climateFace: (message) => worker_climate_face(message.seed, message.face, message.res, message.maxLevel),
  layers: () => worker_terrain_layers(),
  collider: (message) => worker_collider_field(message.x, message.y, message.z, message.n, message.spacing, message.extent),
};
const FLUSH_MS = 16;
let outbox = [];
let transfers = [];
let firstAt = 0;
const flush = () => {
  if (!outbox.length) return;
  const results = outbox;
  const moved = transfers;
  outbox = [];
  transfers = [];
  self.postMessage({ type: 'results', results }, moved);
};
const runJob = (message) => {
  const job = jobs[message.type];
  if (!job) return;
  if (!outbox.length) firstAt = performance.now();
  if (!configured) {
    outbox.push({ type: 'error', id: message.id, error: 'worker not configured' });
  } else {
    try {
      const bytes = job(message);
      outbox.push({ type: 'done', id: message.id, bytes });
      transfers.push(bytes.buffer);
    } catch (error) {
      outbox.push({ type: 'error', id: message.id, error: String(error && error.message || error) });
    }
  }
  if (performance.now() - firstAt >= FLUSH_MS) flush();
};
self.onmessage = async (event) => {
  const message = event.data;
  if (message.type === 'init') {
    try {
      await init({ module_or_path: message.module });
      worker_configure(message.seed);
      configured = true;
      if (pendingClimate) {
        worker_set_climate(pendingClimate.res, pendingClimate.bytes);
        pendingClimate = null;
      }
      self.postMessage({ type: 'ready' });
    } catch (error) {
      self.postMessage({ type: 'failed', error: String(error && error.message || error) });
    }
    return;
  }
  if (message.type === 'climate') {
    if (configured) worker_set_climate(message.res, message.bytes);
    else pendingClimate = message;
    return;
  }
  if (message.type === 'batch') {
    for (const job of message.jobs) runJob(job);
  } else {
    runJob(message);
  }
  flush();
};
