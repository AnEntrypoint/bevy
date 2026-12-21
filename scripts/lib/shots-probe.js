const page = await context.newPage();
const url = new URL(probeEnv.URL);
const dir = probeEnv.SHOT_DIR;
const tag = (url.pathname.split('/').filter(Boolean)[1] || 'page') + '-' + (url.search.replace(/^\?/, '').replace(/[^a-z0-9=]+/gi, '_') || 'plain') + '-' + probeEnv.GPU;
const every = Number(probeEnv.EVERY_MS || 2000);
const count = Number(probeEnv.COUNT || 15);
await page.setViewportSize({ width: 960, height: 600 });
const opened = Date.now();
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
let ready = false;
while (Date.now() - opened < 150000) {
  ready = await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true' || Boolean(window.__bevyPanic));
  if (ready) break;
  await new Promise((r) => setTimeout(r, 250));
}
const readyMs = Date.now() - opened;
const box = await page.evaluate(() => { const c = document.getElementById('bevy-canvas'); const r = c.getBoundingClientRect(); return { x: Math.max(0, r.x), y: Math.max(0, r.y), width: Math.min(r.width, 960), height: Math.min(r.height, 600 - Math.max(0, r.y)) }; });
const shots = [];
for (let i = 0; i < count; i++) {
  const at = Date.now() - opened;
  const path = dir + '/' + tag + '-' + String(i).padStart(2, '0') + '.png';
  const ok = await page.screenshot({ path, clip: box }).then(() => true, () => false);
  const lod = await page.evaluate(() => { try { const s = JSON.parse(document.getElementById('app-status').dataset.planetState || '{}'); return s.lod ? { live: s.lod.livePatches, peak: s.lod.atlasPeak, refused: s.lod.atlasRefused, stage: s.lod.stage, sel: s.lod.selected, unready: s.lod.unready, extras: s.lod.extras, cov: s.lod.covering, retired: s.lod.retired, fvd: s.lod.firstViewDone, tasks: s.lod.tasksInFlight, farReused: s.lod.farFacesReused, farRecorded: s.lod.farFacesRecorded, farWalked: s.lod.farFacesWalked, tooFast: s.lod.facesTooFast, cameraFace: s.lod.cameraFaceReused, selections: s.lod.selections } : null; } catch (e) { return null; } });
  shots.push({ i, at, ok, lod });
  await new Promise((r) => setTimeout(r, every));
}
const panic = await page.evaluate(() => window.__bevyPanic || null);
await page.close();
return 'RESULT ' + JSON.stringify({ tag, ready, readyMs, panic, shots: shots.map((s) => [s.i, s.at, s.ok ? 1 : 0, s.lod ? s.lod.live + '/' + s.lod.peak + '/' + s.lod.refused : '-', s.lod]) });
