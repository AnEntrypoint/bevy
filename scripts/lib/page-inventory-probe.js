const page = await context.newPage();
await page.addInitScript(() => {
  window.__consoleCalls = {};
  for (const method of ['log', 'info', 'warn', 'error', 'debug', 'trace']) {
    const original = console[method].bind(console);
    console[method] = (...args) => { window.__consoleCalls[method] = (window.__consoleCalls[method] || 0) + 1; return original(...args); };
  }
  window.__observers = 0;
  const Observer = window.PerformanceObserver;
  window.PerformanceObserver = class extends Observer { constructor(callback) { super(callback); window.__observers++; } };
});
await page.goto(probeEnv.URL);
for (let i = 0; i < 300; i++) {
  const ready = await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true');
  if (ready) break;
  await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 20000)));
const inventory = await page.evaluate(() => {
  const table = window.__wasmTable;
  const kinds = {};
  if (table) {
    for (let i = 0; i < table.length; i++) {
      let value;
      try { value = table.get(i); } catch (e) { value = 'unreadable'; }
      const kind = value === undefined ? 'undefined' : value === null ? 'null' : typeof value === 'function' ? 'function' : typeof value === 'object' ? (value.constructor && value.constructor.name) || 'object' : typeof value;
      kinds[kind] = (kinds[kind] || 0) + 1;
    }
  }
  const buffers = {};
  if (table) {
    for (let i = 0; i < table.length; i++) {
      let value;
      try { value = table.get(i); } catch (e) { continue; }
      if (!value || !value.constructor || value.constructor.name !== 'GPUBuffer') continue;
      const size = value.size;
      const bucket = size <= 256 ? '<=256' : size <= 4096 ? '<=4K' : size <= 65536 ? '<=64K' : size <= 1048576 ? '<=1M' : '>1M';
      const key = 'usage=' + value.usage + ' ' + bucket + ' ' + value.mapState + ' ' + (value.label || '-');
      buffers[key] = (buffers[key] || 0) + 1;
    }
  }
  const entries = performance.getEntries();
  const byType = {};
  for (const entry of entries) byType[entry.entryType] = (byType[entry.entryType] || 0) + 1;
  return { buffers: Object.entries(buffers).sort((a, b) => b[1] - a[1]).slice(0, 20), tableLength: table ? table.length : null, kinds: Object.entries(kinds).sort((a, b) => b[1] - a[1]).slice(0, 25), console: window.__consoleCalls, observers: window.__observers, performanceEntries: byType, domNodes: document.getElementsByTagName('*').length, workers: (window.__pumpWorkers && window.__pumpWorkers.count) || null };
});
await page.close();
return 'RESULT ' + JSON.stringify(inventory);
