import init, { start, step } from '/web/wasm-avian/bevy-avian-wasm.js';

window.__solo = { phase: 'boot', ticks: 0, errors: [], last: null, ms: 0 };
(async () => {
  try {
    await init();
    start(Number(new URLSearchParams(location.search).get('bodies') || 48));
    const began = performance.now();
    let words = null;
    for (let t = 0; t < Number(new URLSearchParams(location.search).get('ticks') || 1280); t++) {
      words = Array.from(step());
      window.__solo.ticks = words[2];
    }
    window.__solo.ms = performance.now() - began;
    window.__solo.last = words;
    window.__solo.phase = 'done';
  } catch (error) {
    window.__solo.phase = 'failed';
    window.__solo.errors.push(String(error && error.stack ? error.stack : error));
  }
})();
