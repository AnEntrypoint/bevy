import init, { worker_configure, worker_build_patch, worker_place_chunk, worker_land_heights } from './bevy-jayzee-wasm.js';

let configured = false;
const jobs = {
  patch: (message) => worker_build_patch(message.face, message.level, message.x, message.y),
  chunk: (message) => worker_place_chunk(message.kind, message.keyHigh, message.keyLow),
  land: (message) => worker_land_heights(message.keys),
};
self.onmessage = async (event) => {
  const message = event.data;
  if (message.type === 'init') {
    try {
      await init({ module_or_path: message.module });
      worker_configure();
      configured = true;
      self.postMessage({ type: 'ready' });
    } catch (error) {
      self.postMessage({ type: 'failed', error: String(error && error.message || error) });
    }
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
