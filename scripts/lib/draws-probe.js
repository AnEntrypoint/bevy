const page = await context.newPage();
await page.addInitScript(() => {
  const s = { frames: 0, totals: {}, byPass: {} };
  window.__drawStats = s;
  const bump = (key) => { s.totals[key] = (s.totals[key] || 0) + 1; };
  const row = (label) => s.byPass[label] || (s.byPass[label] = { passes: 0, draws: 0, indirectDraws: 0, dispatches: 0, indirectDispatches: 0, pipelines: 0, bindGroups: 0 });
  const wrap = (proto, name, before) => { if (!proto || !proto[name]) return; const original = proto[name]; proto[name] = function (...args) { before(this, args); return original.apply(this, args); }; };
  wrap(window.GPUCanvasContext && GPUCanvasContext.prototype, 'getCurrentTexture', () => { s.frames += 1; });
  wrap(window.GPUDevice && GPUDevice.prototype, 'createCommandEncoder', () => bump('encoders'));
  wrap(window.GPUQueue && GPUQueue.prototype, 'submit', () => bump('submits'));
  wrap(window.GPUCommandEncoder && GPUCommandEncoder.prototype, 'beginRenderPass', (_, args) => { bump('renderPasses'); row('render:' + ((args[0] && args[0].label) || 'unlabeled')).passes += 1; });
  wrap(window.GPUCommandEncoder && GPUCommandEncoder.prototype, 'beginComputePass', (_, args) => { bump('computePasses'); row('compute:' + ((args[0] && args[0].label) || 'unlabeled')).passes += 1; });
  for (const [name, key, field] of [['draw', 'draws', 'draws'], ['drawIndexed', 'draws', 'draws'], ['drawIndirect', 'indirectDraws', 'indirectDraws'], ['drawIndexedIndirect', 'indirectDraws', 'indirectDraws'], ['setPipeline', 'renderPipelines', 'pipelines'], ['setBindGroup', 'renderBindGroups', 'bindGroups']]) {
    wrap(window.GPURenderPassEncoder && GPURenderPassEncoder.prototype, name, (pass) => { bump(key); row('render:' + (pass.label || 'unlabeled'))[field] += 1; });
  }
  for (const [name, key, field] of [['dispatchWorkgroups', 'dispatches', 'dispatches'], ['dispatchWorkgroupsIndirect', 'indirectDispatches', 'indirectDispatches'], ['setPipeline', 'computePipelines', 'pipelines'], ['setBindGroup', 'computeBindGroups', 'bindGroups']]) {
    wrap(window.GPUComputePassEncoder && GPUComputePassEncoder.prototype, name, (pass) => { bump(key); row('compute:' + (pass.label || 'unlabeled'))[field] += 1; });
  }
});
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
let ready = false;
while (Date.now() < readyBy) {
  ready = await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true' || Boolean(window.__bevyPanic));
  if (ready) break;
  await new Promise((r) => setTimeout(r, 250));
}
const query = new URL(probeEnv.URL).searchParams;
const settleMs = Number(query.get('_settle') ?? probeEnv.SETTLE_MS ?? 5000);
const holdMs = Number(query.get('_hold') ?? probeEnv.HOLD_MS ?? 10000);
if (query.get('_settled') === '1') {
  const until = Date.now() + 120000;
  while (Date.now() < until && !(await page.evaluate(() => document.getElementById('app-status')?.dataset.poseSettled === 'true'))) await new Promise((r) => setTimeout(r, 500));
}
await new Promise((r) => setTimeout(r, settleMs));
await page.evaluate(() => { const s = window.__drawStats; s.frames = 0; s.totals = {}; s.byPass = {}; });
await new Promise((r) => setTimeout(r, holdMs));
const stats = await page.evaluate(() => JSON.parse(JSON.stringify(window.__drawStats)));
const panic = await page.evaluate(() => window.__bevyPanic || null);
await page.close();
const per = (n) => +(n / Math.max(1, stats.frames)).toFixed(2);
const totals = Object.fromEntries(Object.entries(stats.totals).map(([k, v]) => [k, per(v)]));
const byPass = Object.fromEntries(Object.entries(stats.byPass).map(([label, r]) => [label, Object.fromEntries(Object.entries(r).filter(([, v]) => v > 0).map(([k, v]) => [k, per(v)]))]));
return 'RESULT ' + JSON.stringify({ ready, panic, frames: stats.frames, perFrame: totals, byPass });
