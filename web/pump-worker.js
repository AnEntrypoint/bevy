import init, { worker_configure, worker_queue, worker_run_next, worker_take_results, worker_set_climate, worker_climate_face, worker_terrain_layers } from './bevy-jayzee-wasm.js';

let configured = false;
let pendingClimate = null;
const FLUSH_MS = 16;
const lost = (error) => self.postMessage({ type: 'lost', error: String(error && error.message || error) });
const flush = () => {
  const bytes = worker_take_results();
  if (bytes.length) self.postMessage({ type: 'packed', bytes }, [bytes.buffer]);
};
const runJobs = (words) => {
  worker_queue(words);
  let flushedAt = performance.now();
  while (worker_run_next()) {
    if (performance.now() - flushedAt >= FLUSH_MS) {
      flush();
      flushedAt = performance.now();
    }
  }
  flush();
};
const bulky = {
  climateFace: (message) => worker_climate_face(message.seed, message.face, message.res, message.maxLevel),
  layers: (message) => worker_terrain_layers(message.assets),
};
const start = async (message) => {
  await init({ module_or_path: message.module });
  worker_configure(message.seed);
  configured = true;
  if (pendingClimate) worker_set_climate(pendingClimate.res, pendingClimate.bytes);
  pendingClimate = null;
  self.postMessage({ type: 'ready' });
};
self.onmessage = async (event) => {
  const message = event.data;
  try {
    if (message.type === 'init') await start(message);
    else if (message.type === 'jobs') runJobs(message.words);
    else if (message.type === 'climate' && !configured) pendingClimate = message;
    else if (message.type === 'climate') worker_set_climate(message.res, message.bytes);
    else {
      const bytes = bulky[message.type](message);
      self.postMessage({ type: 'done', id: message.id, bytes }, [bytes.buffer]);
    }
  } catch (error) {
    lost(error);
  }
};
