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
  const job = jobs[message.type];
  if (!job) return;
  if (!configured) {
    self.postMessage({ type: 'error', id: message.id, error: 'worker not configured' });
    return;
  }
  try {
    const bytes = job(message);
    self.postMessage({ type: 'done', id: message.id, bytes }, [bytes.buffer]);
  } catch (error) {
    self.postMessage({ type: 'error', id: message.id, error: String(error && error.message || error) });
  }
};
