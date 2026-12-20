const page = await context.newPage();
await page.addInitScript(() => {
  const rec = { raf: [], busy: [], present: [], submit: [], configure: [], resize: 0, request: [], calls: {} };
  window.__anatomy = rec;
  const nativeRaf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => { rec.request.push(performance.now()); return nativeRaf((time) => { const start = performance.now(); rec.raf.push(start); callback(time); rec.busy.push(performance.now() - start); }); };
  const count = (proto, name) => { if (!proto || !proto[name]) return; const original = proto[name]; proto[name] = function () { rec.calls[name] = (rec.calls[name] || 0) + 1; return original.apply(this, arguments); }; };
  for (const name of ['createTexture', 'createBuffer', 'createBindGroup', 'createRenderPipeline', 'createCommandEncoder']) count(window.GPUDevice && window.GPUDevice.prototype, name);
  for (const name of ['writeBuffer', 'writeTexture', 'onSubmittedWorkDone']) count(window.GPUQueue && window.GPUQueue.prototype, name);
  count(window.GPUBuffer && window.GPUBuffer.prototype, 'mapAsync');
  const context = window.GPUCanvasContext && window.GPUCanvasContext.prototype;
  if (context) {
    const current = context.getCurrentTexture;
    context.getCurrentTexture = function () { rec.present.push(performance.now()); return current.apply(this, arguments); };
    const configure = context.configure;
    context.configure = function (descriptor) { rec.configure.push([performance.now(), descriptor && descriptor.format, descriptor && descriptor.alphaMode, this.canvas && this.canvas.width, this.canvas && this.canvas.height]); return configure.apply(this, arguments); };
  }
  if (window.GPUQueue) {
    const submit = window.GPUQueue.prototype.submit;
    window.GPUQueue.prototype.submit = function () { rec.submit.push(performance.now()); return submit.apply(this, arguments); };
  }
});
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
while (Date.now() < readyBy) {
  const ready = await page.evaluate(() => window.__floorReady === true || document.getElementById('app-status')?.dataset.appReady === 'true');
  if (ready) break;
  await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, 10000));
const from = await page.evaluate(() => performance.now());
await new Promise((r) => setTimeout(r, Number(probeEnv.HOLD_MS || 30000)));
const result = await page.evaluate((start) => {
  const rec = window.__anatomy;
  const pct = (xs, p) => { const s = xs.slice().sort((a, b) => a - b); return s.length ? +s[Math.min(s.length - 1, Math.floor(p * s.length))].toFixed(2) : null; };
  const within = (ts, a, b) => ts.filter((t) => t >= a && t <= b);
  const callbacks = [];
  for (let k = 0; k < rec.raf.length; k++) {
    if (rec.raf[k] < start) continue;
    const a = rec.raf[k], b = a + rec.busy[k];
    const presents = within(rec.present, a, b);
    const submits = within(rec.submit, a, b);
    callbacks.push({ a, busy: rec.busy[k], presents: presents.length, submits: submits.length, presentAt: presents.length ? presents[0] - a : null, lastSubmitAt: submits.length ? submits[submits.length - 1] - a : null });
  }
  const presentsIn = rec.present.filter((t) => t >= start);
  const outside = presentsIn.filter((t) => !callbacks.some((c) => t >= c.a && t <= c.a + c.busy)).length;
  const intervals = [];
  for (let k = 1; k < presentsIn.length; k++) intervals.push([presentsIn[k - 1], presentsIn[k] - presentsIn[k - 1]]);
  const missed = intervals.filter(([, dt]) => dt > 25);
  const byTick = {};
  for (const c of callbacks) byTick[c.presents] = (byTick[c.presents] || 0) + 1;
  const callbackOf = (t) => callbacks.find((c) => t >= c.a && t <= c.a + c.busy);
  const missedBefore = missed.map(([t]) => callbackOf(t)).filter(Boolean);
  const rafGaps = []; for (let k = 1; k < callbacks.length; k++) rafGaps.push(callbacks[k].a - callbacks[k - 1].a);
  return {
    callbacks: callbacks.length, presentsPerCallback: byTick, presentsOutsideRaf: outside,
    rafGap: { p50: pct(rafGaps, 0.5), p99: pct(rafGaps, 0.99) },
    presented: { n: intervals.length, p50: pct(intervals.map((x) => x[1]), 0.5), p99: pct(intervals.map((x) => x[1]), 0.99), missed: missed.length },
    busy: { p50: pct(callbacks.map((c) => c.busy), 0.5), p99: pct(callbacks.map((c) => c.busy), 0.99) },
    presentAt: { p50: pct(callbacks.filter((c) => c.presentAt !== null).map((c) => c.presentAt), 0.5), p99: pct(callbacks.filter((c) => c.presentAt !== null).map((c) => c.presentAt), 0.99) },
    lastSubmitAt: { p50: pct(callbacks.filter((c) => c.lastSubmitAt !== null).map((c) => c.lastSubmitAt), 0.5), p99: pct(callbacks.filter((c) => c.lastSubmitAt !== null).map((c) => c.lastSubmitAt), 0.99) },
    submitsPerCallback: (() => { const m = {}; for (const c of callbacks) m[c.submits] = (m[c.submits] || 0) + 1; return m; })(),
    beforeMissed: { n: missedBefore.length, busyP50: pct(missedBefore.map((c) => c.busy), 0.5), lastSubmitP50: pct(missedBefore.filter((c) => c.lastSubmitAt !== null).map((c) => c.lastSubmitAt), 0.5), submits: pct(missedBefore.map((c) => c.submits), 0.5) },
    configures: rec.configure.length, lastConfigures: rec.configure.slice(-3),
    requestAfterCallback: (() => { const delays = []; for (const c of callbacks) { const next = rec.request.find((t) => t >= c.a); if (next !== undefined) delays.push(next - (c.a + c.busy)); } return { p50: pct(delays, 0.5), p90: pct(delays, 0.9), p99: pct(delays, 0.99), outside: delays.filter((d) => d > 0.05).length, n: delays.length }; })(),
    callsPerFrame: Object.fromEntries(Object.entries(rec.calls).map(([name, n]) => [name, +(n / Math.max(1, rec.present.length)).toFixed(2)])),
  };
}, from);
await page.close();
return 'RESULT ' + JSON.stringify(result);
