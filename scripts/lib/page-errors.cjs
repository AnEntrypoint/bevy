'use strict';

const GPU_HOOK_SOURCE = `(() => {
  if (window.__gpuErrorsInstalled) return;
  window.__gpuErrorsInstalled = true;
  window.__gpuErrors = [];
  const push = (kind, message) => window.__gpuErrors.push({ kind, message: String(message).slice(0, 400) });
  const gpu = navigator.gpu;
  if (!gpu) return;
  const requestAdapter = gpu.requestAdapter.bind(gpu);
  gpu.requestAdapter = async (...args) => {
    const adapter = await requestAdapter(...args);
    if (!adapter) return adapter;
    const requestDevice = adapter.requestDevice.bind(adapter);
    adapter.requestDevice = async (...dargs) => {
      const device = await requestDevice(...dargs);
      device.addEventListener('uncapturederror', (event) => push('uncaptured', event.error ? event.error.message : event.message));
      device.lost.then((info) => push('device-lost', info.reason + ': ' + info.message));
      return device;
    };
    return adapter;
  };
})();`;

const ATTACH_LINES = `state.pageErrors = [];
state.page.on('console', (m) => { if (m.type() === 'error') { const at = m.location() || {}; state.pageErrors.push({ kind: 'console', text: (String(m.text()) + ' @ ' + (at.url || '?') + ':' + (at.lineNumber == null ? '?' : at.lineNumber)).slice(0, 400) }); } });
state.page.on('pageerror', (e) => state.pageErrors.push({ kind: 'pageerror', text: String(e && e.message ? e.message : e).slice(0, 400) }));
state.page.on('crash', () => state.pageErrors.push({ kind: 'crash', text: 'page crashed' }));`;
const ATTACH_CODE = ATTACH_LINES + "\nreturn 'RESULT attached';";

const COLLECT_CODE = `const gpu = await state.page.evaluate(() => window.__gpuErrors || []).catch((e) => [{ kind: 'probe', message: String(e) }]);
return 'RESULT ' + JSON.stringify({ page: state.pageErrors, gpu });`;

const ALLOWED = [
  (e) => e.kind === 'console' && /Failed to load resource: the server responded with a status of 404/.test(e.text) && /\/web\/wasm\/status\.json\?/.test(e.text),
];

function errorVerdict(collected) {
  const page = collected && Array.isArray(collected.page) ? collected.page : [];
  const gpu = collected && Array.isArray(collected.gpu) ? collected.gpu : [];
  const all = [...page, ...gpu];
  const allowed = all.filter((e) => ALLOWED.some((ok) => ok(e)));
  const failing = all.filter((e) => !ALLOWED.some((ok) => ok(e)));
  return {
    count: failing.length,
    allowed: allowed.length,
    lines: failing.map((e) => e.kind + ': ' + (e.text !== undefined ? e.text : e.message)),
    pass: failing.length === 0,
  };
}

module.exports = { GPU_HOOK_SOURCE, ATTACH_LINES, ATTACH_CODE, COLLECT_CODE, errorVerdict };
