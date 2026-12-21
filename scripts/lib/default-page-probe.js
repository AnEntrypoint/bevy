const page = await context.newPage();
const shot = probeEnv.SHOT;
const holdMs = Number(probeEnv.DEFAULT_PAGE_HOLD_MS || 60000);
const sampleMs = Number(probeEnv.DEFAULT_PAGE_SAMPLE_MS || 500);
const errors = [];
page.on('pageerror', (e) => errors.push(String(e).slice(0, 300)));
await page.setViewportSize({ width: 960, height: 600 });
const navigated = Date.now();
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
let ready = false;
while (Date.now() < readyBy) {
  const state = await page.evaluate(() => ({ ready: document.getElementById('app-status')?.dataset.appReady === 'true', panic: window.__bevyPanic || null }));
  if (state.ready || state.panic) { ready = state.ready; break; }
  await new Promise((r) => setTimeout(r, 100));
}
const readyAt = Date.now();
const canvas = page.locator('canvas').first();
const measure = async (png) => page.evaluate(async (b64) => {
  const blob = await (await fetch('data:image/png;base64,' + b64)).blob();
  const bitmap = await createImageBitmap(blob);
  const surface = new OffscreenCanvas(bitmap.width, bitmap.height);
  const g = surface.getContext('2d');
  g.drawImage(bitmap, 0, 0);
  const data = g.getImageData(0, 0, bitmap.width, bitmap.height).data;
  const colours = new Set();
  const gw = 48;
  const gh = 24;
  const grid = new Array(gw * gh).fill(0);
  const counts = new Array(gw * gh).fill(0);
  let sum = 0;
  let sumSq = 0;
  let dark = 0;
  let darkLower = 0;
  const lowerStart = Math.floor(bitmap.height / 2) * bitmap.width;
  const n = data.length / 4;
  for (let i = 0; i < data.length; i += 4) {
    const p = i / 4;
    colours.add((data[i] >> 3) << 10 | (data[i + 1] >> 3) << 5 | (data[i + 2] >> 3));
    const l = (0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) / 255;
    sum += l;
    sumSq += l * l;
    if (l < 0.04) {
      dark += 1;
      if (p >= lowerStart) darkLower += 1;
    }
    const cell = Math.min(gh - 1, Math.floor((p / bitmap.width) * gh / bitmap.height)) * gw + Math.min(gw - 1, Math.floor((p % bitmap.width) * gw / bitmap.width));
    grid[cell] += l;
    counts[cell] += 1;
  }
  const mean = sum / n;
  return { width: bitmap.width, height: bitmap.height, distinct: colours.size, lumaStd: +Math.sqrt(Math.max(0, sumSq / n - mean * mean)).toFixed(4), darkFraction: +(dark / n).toFixed(4), lowerDarkFraction: +(darkLower / (n - lowerStart)).toFixed(4), grid: grid.map((v, k) => v / Math.max(1, counts[k])) };
}, png.toString('base64'));
const samples = [];
while (Date.now() - readyAt < holdMs) {
  const t = Date.now() - readyAt;
  const stats = await measure(await canvas.screenshot());
  const status = await page.evaluate(() => { const el = document.getElementById('app-status'); let live = null; try { live = JSON.parse(el?.getAttribute('data-planet-state') || 'null')?.lod?.livePatches ?? null; } catch (_) {} return { unsettled: el?.getAttribute('data-unsettled') || '', live }; });
  samples.push({ t, dark: stats.darkFraction, lowerDark: stats.lowerDarkFraction, grid: stats.grid, live: status.live, unsettled: status.unsettled });
  const wait = sampleMs - ((Date.now() - readyAt) - t);
  if (wait > 0) await new Promise((r) => setTimeout(r, wait));
}
const png = await canvas.screenshot({ path: shot });
const stats = await measure(png);
const finalGrid = stats.grid;
const diff = (grid) => grid.reduce((acc, v, k) => acc + Math.abs(v - finalGrid[k]), 0) / grid.length;
const timeline = samples.map((s) => [s.t, s.dark, s.lowerDark, +diff(s.grid).toFixed(4), s.live, s.unsettled]);
const settledFrom = (pred) => { let at = null; for (const row of timeline) { if (pred(row)) { if (at === null) at = row[0]; } else at = null; } return at; };
const drawnMs = settledFrom((row) => row[1] < 0.005);
const finalMs = settledFrom((row) => row[3] < 0.02);
const final = await page.evaluate(() => ({ unlistedShaderKeys: (window.__unlistedShaderKeys || '').split('\n').filter(Boolean), panic: window.__bevyPanic || null, status: document.getElementById('app-status')?.textContent || null, adapter: document.getElementById('app-status')?.dataset.webgpu || null }));
await page.close();
const { grid, ...shown } = stats;
return 'RESULT ' + JSON.stringify({ ready, readyMs: readyAt - navigated, drawnMs, finalMs, ...final, ...shown, pageErrors: errors.slice(0, 3), timeline: timeline.filter((row, k) => k % 2 === 0 || k < 12).map((row) => row.slice(0, 5)) });
