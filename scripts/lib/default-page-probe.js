const page = await context.newPage();
const shot = probeEnv.SHOT;
const errors = [];
page.on('pageerror', (e) => errors.push(String(e).slice(0, 300)));
await page.setViewportSize({ width: 960, height: 600 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const readyBy = Date.now() + 150000;
let ready = false;
while (Date.now() < readyBy) {
  const state = await page.evaluate(() => ({ ready: document.getElementById('app-status')?.dataset.appReady === 'true', panic: window.__bevyPanic || null }));
  if (state.ready || state.panic) { ready = state.ready; break; }
  await new Promise((r) => setTimeout(r, 1000));
}
await new Promise((r) => setTimeout(r, Number(probeEnv.DEFAULT_PAGE_HOLD_MS || 60000)));
const canvas = page.locator('canvas').first();
const png = await canvas.screenshot({ path: shot });
const stats = await page.evaluate(async (b64) => {
  const blob = await (await fetch('data:image/png;base64,' + b64)).blob();
  const bitmap = await createImageBitmap(blob);
  const surface = new OffscreenCanvas(bitmap.width, bitmap.height);
  const g = surface.getContext('2d');
  g.drawImage(bitmap, 0, 0);
  const data = g.getImageData(0, 0, bitmap.width, bitmap.height).data;
  const colours = new Set();
  let sum = 0;
  let sumSq = 0;
  let dark = 0;
  let darkLower = 0;
  const lowerStart = Math.floor(bitmap.height / 2) * bitmap.width;
  const n = data.length / 4;
  for (let i = 0; i < data.length; i += 4) {
    colours.add((data[i] >> 3) << 10 | (data[i + 1] >> 3) << 5 | (data[i + 2] >> 3));
    const l = (0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) / 255;
    sum += l;
    sumSq += l * l;
    if (l < 0.04) {
      dark += 1;
      if (i / 4 >= lowerStart) darkLower += 1;
    }
  }
  const mean = sum / n;
  return { width: bitmap.width, height: bitmap.height, distinct: colours.size, lumaStd: +Math.sqrt(Math.max(0, sumSq / n - mean * mean)).toFixed(4), darkFraction: +(dark / n).toFixed(4), lowerDarkFraction: +(darkLower / (n - lowerStart)).toFixed(4) };
}, png.toString('base64'));
const final = await page.evaluate(() => ({ panic: window.__bevyPanic || null, status: document.getElementById('app-status')?.textContent || null, adapter: document.getElementById('app-status')?.dataset.webgpu || null }));
await page.close();
return 'RESULT ' + JSON.stringify({ ready, ...final, ...stats, pageErrors: errors.slice(0, 3) });
