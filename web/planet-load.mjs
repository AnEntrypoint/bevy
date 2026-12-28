const DECODED_CHUNK_BYTES = 1 << 20;
const REDRAW_MS = 200;
const COUNTED = ['bevy-jayzee-wasm_bg.wasm', 'planet-trees.bin', 'planet-terrain.bin'];
const TYPES = { wasm: 'application/wasm', bin: 'application/octet-stream' };

export const startPlanetLoad = (base, scope = window) => {
  const document = scope.document;
  const address = (name) => new URL('./' + name, base);
  const began = scope.performance ? scope.performance.now() : 0;
  const got = new Map();
  let sizes = {};
  let ready = false;
  const sized = Promise.resolve()
    .then(() => scope.fetch(address('load-sizes.json')))
    .then((response) => (response.ok ? response.json() : {}))
    .then((found) => { sizes = found || {}; return sizes; })
    .catch(() => sizes);
  let decoding;
  const decoder = () => {
    decoding = decoding || import('./vendor/brotli-dec/brotli_dec_wasm.js')
      .then(async (module) => { await module.default(); return module.DecompressStream; })
      .catch((error) => { console.warn('[planet-load] no brotli decoder: ' + error); return null; });
    return decoding;
  };
  const shippedBytes = (name) => (sizes[name] ? sizes[name].br || sizes[name].gzip : 0);
  const stageText = () => {
    const marks = (scope.__bootMarks || []).map((mark) => mark.label);
    const shaders = scope.__pipelineStats ? scope.__pipelineStats.shader.count : 0;
    if (shaders > 0) return 'Compiling shaders (' + shaders + ' so far)';
    if (scope.__buildSteps) return 'Building the world';
    if (marks.includes('bootStartCall')) return 'Starting the engine';
    const total = shippedBytes('bevy-jayzee-wasm_bg.wasm');
    if (total && (got.get('bevy-jayzee-wasm_bg.wasm') || 0) >= total) return 'Preparing the engine';
    return 'Downloading';
  };
  const megabytes = (bytes) => (bytes / 1e6).toFixed(1);
  const draw = () => {
    const panel = document.getElementById('load-progress');
    if (!panel || !panel.querySelector) return;
    const total = COUNTED.reduce((sum, name) => sum + shippedBytes(name), 0);
    const done = COUNTED.reduce((sum, name) => sum + Math.min(got.get(name) || 0, shippedBytes(name)), 0);
    const seconds = Math.round((scope.performance.now() - began) / 1000);
    panel.querySelector('b').textContent = ready ? 'Still loading trees and ground' : stageText();
    panel.querySelector('span').textContent = (total ? megabytes(done) + ' of ' + megabytes(total) + ' MB' : 'starting') + ' · ' + seconds + ' s';
    const bar = panel.querySelector('progress');
    if (total) bar.value = done / total;
    panel.dataset.ready = String(ready);
    if (ready && total && done >= total) finish();
  };
  const timer = scope.setInterval(draw, REDRAW_MS);
  const finish = () => {
    scope.clearInterval(timer);
    const panel = document.getElementById('load-progress');
    if (panel) panel.hidden = true;
  };
  const status = document.getElementById('app-status');
  if (scope.MutationObserver && status) {
    new scope.MutationObserver(() => {
      if (status.dataset.blocker) finish();
      else if (status.dataset.appReady === 'true') { ready = true; draw(); }
    }).observe(status, { attributes: true, attributeFilter: ['data-app-ready', 'data-blocker'] });
  }

  const counted = (name, response, DecompressStream) => {
    if (!response.body) return response;
    const size = sizes[name] || {};
    const scale = !DecompressStream && size.gzip && size.raw ? size.gzip / size.raw : 1;
    const reader = response.body.getReader();
    const inflate = DecompressStream ? new DecompressStream() : null;
    let seen = 0;
    got.set(name, 0);
    const body = new scope.ReadableStream({
      async pull(controller) {
        for (;;) {
          const { done, value } = await reader.read();
          if (done) {
            if (inflate && !inflate.finished) throw new Error(name + ' ended early');
            controller.close();
            return;
          }
          seen += value.length;
          got.set(name, seen * scale);
          if (!inflate) {
            controller.enqueue(value);
            return;
          }
          let input = value;
          let produced = false;
          for (;;) {
            const step = inflate.decompress(input, DECODED_CHUNK_BYTES);
            const out = step.buf;
            const code = step.code;
            const used = step.input_offset;
            step.free();
            if (out.length) { controller.enqueue(out); produced = true; }
            if (code === 1) inflate.finished = true;
            if (code !== 3) break;
            input = input.subarray(used);
          }
          if (produced) return;
        }
      },
      cancel: (reason) => reader.cancel(reason),
    });
    return new scope.Response(body, { headers: { 'content-type': TYPES[name.split('.').pop()] || TYPES.bin } });
  };

  const open = async (name) => {
    await sized;
    const DecompressStream = sizes[name] && sizes[name].br ? await decoder() : null;
    if (DecompressStream) {
      const response = await scope.fetch(address(name + '.br'));
      if (response.ok) return counted(name, response, DecompressStream);
    }
    const response = await scope.fetch(address(name));
    return response.ok ? counted(name, response, null) : response;
  };

  return { open };
};
