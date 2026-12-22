let app = null;
let configured = false;
let pendingClimate = null;
const FLUSH_MS = 16;
const lost = (error) => self.postMessage({ type: 'lost', error: String(error && error.message || error) });
const flush = () => {
  const bytes = app.worker_take_results();
  if (bytes.length) self.postMessage({ type: 'packed', bytes }, [bytes.buffer]);
};
const runJobs = (words) => {
  app.worker_queue(words);
  let flushedAt = performance.now();
  while (app.worker_run_next()) {
    if (performance.now() - flushedAt >= FLUSH_MS) {
      flush();
      flushedAt = performance.now();
    }
  }
  flush();
};
const bulky = {
  climateFace: (message) => app.worker_climate_face(message.seed, message.face, message.res, message.maxLevel),
  layers: (message) => app.worker_terrain_layers(message.assets),
};
const start = async (message) => {
  app = await import(message.glue);
  await app.default({ module_or_path: message.module });
  app.worker_configure(message.seed);
  configured = true;
  if (pendingClimate) app.worker_set_climate(pendingClimate.res, pendingClimate.bytes);
  pendingClimate = null;
  self.postMessage({ type: 'ready' });
};
self.onmessage = async (event) => {
  const message = event.data;
  try {
    if (message.type === 'init') await start(message);
    else if (message.type === 'jobs') runJobs(message.words);
    else if (message.type === 'climate' && !configured) pendingClimate = message;
    else if (message.type === 'climate') app.worker_set_climate(message.res, message.bytes);
    else {
      const bytes = bulky[message.type](message);
      self.postMessage({ type: 'done', id: message.id, bytes }, [bytes.buffer]);
    }
  } catch (error) {
    lost(error);
  }
};
