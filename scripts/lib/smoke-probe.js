const page = await context.newPage();
const logs = [];
page.on('console', (message) => { if (logs.length < 200) logs.push(message.type() + ': ' + message.text().slice(0, 300)); });
page.on('pageerror', (error) => { if (logs.length < 40) logs.push('pageerror: ' + String(error).slice(0, 300)); });
await page.setViewportSize({ width: 960, height: 600 });
const opened = Date.now();
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
let ready = false;
while (Date.now() - opened < Number(probeEnv.HOLD_MS || 90000)) {
  ready = await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true' || Boolean(window.__bevyPanic));
  if (ready) break;
  await new Promise((r) => setTimeout(r, 500));
}
const readyMs = Date.now() - opened;
await new Promise((r) => setTimeout(r, 12000));
const state = await page.evaluate(() => ({
  status: document.getElementById('app-status')?.textContent,
  ready: document.getElementById('app-status')?.dataset.appReady,
  unsettled: document.getElementById('app-status')?.dataset.unsettled,
  bootError: document.getElementById('boot-error')?.textContent?.slice(0, 400),
  panic: window.__bevyPanic || null,
  pageWorkers: window.__pumpWorkers ? window.__pumpWorkers.ready : null,
  workerJobs: window.__pumpWorkers ? window.__pumpWorkers.built : null,
  bakes: (window.__startupBakes || []).map((bake) => JSON.stringify(bake).slice(0, 160)),
  canvas: (() => { const c = document.getElementById('bevy-canvas'); return c ? { w: c.width, h: c.height, cw: c.clientWidth, ch: c.clientHeight } : null; })(),
  attrs: (() => { const s = document.getElementById('app-status'); return s ? Object.keys(s.dataset).filter((k) => /atlas|draw|gpu|adapter|format|counts/i.test(k)).map((k) => k + '=' + String(s.dataset[k]).slice(0, 160)) : []; })(),
}));
const shot = probeEnv.SHOT || null;
if (shot) await page.screenshot({ path: shot, clip: { x: 0, y: 70, width: 960, height: 450 } }).catch(() => null);
await page.close();
return 'RESULT ' + JSON.stringify({ readyMs, ...state, logs: logs.filter((l) => !/BuildMark|contains no vertices|entry type 'gc'/.test(l)).filter((l) => /error|panic|warn|fail|lost|invalid/i.test(l)).slice(0, 20) });
