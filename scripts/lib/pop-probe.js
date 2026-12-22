const page = await context.newPage();
const url = new URL(probeEnv.URL);
const settle = Number(url.searchParams.get('_settle') || 15000);
const hold = Number(url.searchParams.get('_hold') || 20000);
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const opened = Date.now();
let ready = false;
while (!ready && Date.now() - opened < 150000) {
  ready = await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true' || Boolean(window.__bevyPanic));
  if (!ready) await new Promise((r) => setTimeout(r, 250));
}
await new Promise((r) => setTimeout(r, settle));
const eventCells = Number(url.searchParams.get('_event') || 1000);
const result = await page.evaluate(({ hold, eventCells }) => new Promise((resolve) => {
  const [columns, rows] = [160, 72];
  const cells = columns * rows;
  const source = document.getElementById('bevy-canvas');
  const small = new OffscreenCanvas(columns, rows).getContext('2d', { willReadFrequently: true });
  small.imageSmoothingQuality = 'high';
  const steps = [];
  const bitmaps = [];
  const events = [];
  let repeated = 0;
  let repeatedBefore = false;
  let afterRepeat = 0;
  const popped = [];
  let previous = null;
  let frames = 0;
  let last = 0;
  const intervals = [];
  const started = performance.now();
  const [SHEET_WIDTH, SHEET_HEIGHT] = [310, 140];
  const planet = () => { try { const s = JSON.parse(document.getElementById('app-status').dataset.planetState); return { origin: s.origin, live: s.lod.livePatches, drawn: s.lod.drawnPatches }; } catch { return null; } };
  const patches = () => { try { return JSON.parse(document.getElementById('app-status').dataset.planetState).lod.built; } catch { return null; } };
  const builtBefore = patches();
  const frame = (now) => {
    small.drawImage(source, 0, 0, columns, rows);
    const copy = new OffscreenCanvas(SHEET_WIDTH, SHEET_HEIGHT);
    copy.getContext('2d').drawImage(source, 0, 0, SHEET_WIDTH, SHEET_HEIGHT);
    bitmaps.push(copy);
    if (bitmaps.length > 4) bitmaps.shift();
    const pixels = small.getImageData(0, 0, columns, rows).data;
    const luma = new Float32Array(cells);
    for (let i = 0; i < cells; i++) luma[i] = 0.2126 * pixels[i * 4] + 0.7152 * pixels[i * 4 + 1] + 0.0722 * pixels[i * 4 + 2];
    if (previous) {
      const step = new Float32Array(cells);
      let changed = false;
      for (let i = 0; i < cells; i++) { step[i] = Math.abs(luma[i] - previous[i]); changed ||= step[i] > 0; }
      if (!changed) {
        repeated++;
        repeatedBefore = true;
        bitmaps.pop();
        frames++;
        if (last) intervals.push(now - last);
        last = now;
        if (performance.now() - started < hold) { requestAnimationFrame(frame); return; }
        finish(luma);
        return;
      }
      steps.push(step);
      if (steps.length > 3) steps.shift();
      if (steps.length === 3) {
        let count = 0;
        for (let i = 0; i < cells; i++) if (steps[1][i] > 6 && steps[1][i] > 4 * Math.max(steps[0][i], steps[2][i])) count++;
        popped.push(count);
        if (count > 100 && repeatedBefore) afterRepeat++;
        if (count > eventCells && events.length < 6) events.push({ atMs: Math.round(performance.now() - started), count, frames: bitmaps.slice(-3), state: planet() });
      }
    }
    repeatedBefore = false;
    if (last) intervals.push(now - last);
    last = now;
    previous = luma;
    frames++;
    if (performance.now() - started < hold) { requestAnimationFrame(frame); return; }
    finish(luma);
  };
  const finish = (luma) => {
    const sorted = [...popped].sort((a, b) => b - a);
    const blank = luma.every((value) => value === 0);
    const sheet = document.createElement('canvas');
    sheet.width = 3 * SHEET_WIDTH;
    sheet.height = Math.max(1, events.length) * SHEET_HEIGHT;
    sheet.style.cssText = 'position:fixed;left:0;top:0;z-index:99999;background:#000';
    events.forEach((event, row) => event.frames.forEach((frame, column) => sheet.getContext('2d').drawImage(frame, column * SHEET_WIDTH, row * SHEET_HEIGHT)));
    document.body.append(sheet);
    resolve({ events: events.map(({ atMs, count, state }) => ({ atMs, count, state })), frames, repeated, afterRepeat, blank, built: patches() - builtBefore, poppedCells: popped.reduce((a, b) => a + b, 0), framesOver20: popped.filter((n) => n > 20).length, framesOver100: popped.filter((n) => n > 100).length, worst: sorted.slice(0, 12), p50Ms: [...intervals].sort((a, b) => a - b)[intervals.length >> 1] });
  };
  requestAnimationFrame(frame);
}), { hold, eventCells });
const panic = await page.evaluate(() => window.__bevyPanic || null);
if (probeEnv.SHOT_DIR && result.events.length) {
  await page.setViewportSize({ width: 960, height: 860 });
  await page.screenshot({ path: probeEnv.SHOT_DIR + '/pop-' + probeEnv.GPU + '-' + Date.now() + '.png', clip: { x: 0, y: 0, width: 930, height: 140 * result.events.length } }).catch(() => null);
}
await page.close();
return 'RESULT ' + JSON.stringify({ ready, panic, ...result });
