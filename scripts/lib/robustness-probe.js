const url = new URL(probeEnv.URL);
const scenario = url.searchParams.get('_case');
const page = await context.newPage();
const errors = [];
page.on('pageerror', (error) => { if (errors.length < 10) errors.push(String(error).slice(0, 200)); });
await page.setViewportSize({ width: 960, height: 600 });
if (scenario === 'notimestamps') {
  await page.addInitScript(() => {
    const requestDevice = GPUAdapter.prototype.requestDevice;
    const features = Object.getOwnPropertyDescriptor(GPUAdapter.prototype, 'features').get;
    Object.defineProperty(GPUAdapter.prototype, 'features', { get() { return new Set([...features.call(this)].filter((name) => !name.includes('timestamp'))); } });
    GPUAdapter.prototype.requestDevice = function (descriptor) {
      const requested = [...(descriptor?.requiredFeatures || [])];
      window.__askedForTimestamps = requested.some((name) => name.includes('timestamp'));
      return requestDevice.call(this, descriptor);
    };
  });
}
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const untilReady = async () => {
  const opened = Date.now();
  while (Date.now() - opened < 90000) {
    const ready = await page.evaluate(() => document.getElementById('app-status')?.dataset.appReady === 'true').catch(() => false);
    if (ready) return true;
    await new Promise((r) => setTimeout(r, 250));
  }
  return false;
};
const view = () => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => {
  const canvas = document.getElementById('bevy-canvas');
  const small = new OffscreenCanvas(64, 36).getContext('2d');
  small.drawImage(canvas, 0, 0, 64, 36);
  const pixels = small.getImageData(0, 0, 64, 36).data;
  const colours = new Set();
  for (let i = 0; i < pixels.length; i += 4) colours.add((pixels[i] << 16) | (pixels[i + 1] << 8) | pixels[i + 2]);
  const box = canvas.getBoundingClientRect();
  resolve({ colours: colours.size, size: [canvas.width, canvas.height], box: [Math.round(box.width * devicePixelRatio), Math.round(box.height * devicePixelRatio)], blocker: document.getElementById('app-status')?.dataset.blocker || null, panic: window.__bevyPanic || null });
})));
const failures = [];
const mustDraw = (name, seen) => {
  if (seen.panic) failures.push(name + ': panic ' + seen.panic);
  if (seen.colours < 24) failures.push(name + ': only ' + seen.colours + ' colours');
  if (Math.abs(seen.size[0] - seen.box[0]) > 1 || Math.abs(seen.size[1] - seen.box[1]) > 1) failures.push(name + ': canvas ' + seen.size + ' in a box of ' + seen.box);
};
const seen = {};
if (!(await untilReady())) failures.push('never ready');
await new Promise((r) => setTimeout(r, 4000));
seen.start = await view();
mustDraw('start', seen.start);
if (scenario === 'resize') {
  for (const [width, height] of [[1280, 800], [420, 700], [300, 260], [960, 600]]) {
    await page.setViewportSize({ width, height });
    await new Promise((r) => setTimeout(r, 1500));
    seen[width + 'x' + height] = await view();
    mustDraw(width + 'x' + height, seen[width + 'x' + height]);
  }
}
if (scenario === 'deviceloss') {
  const before = await page.evaluate(() => { window.__beforeLoss = true; return performance.timeOrigin; });
  await page.evaluate(() => { window.__gpuDevice.destroy(); });
  await new Promise((r) => setTimeout(r, 3000));
  const after = await page.evaluate(() => performance.timeOrigin).catch(() => null);
  if (after === before) failures.push('the page did not reload after the device was lost');
  if (!(await untilReady())) failures.push('not ready again after the device was lost');
  await new Promise((r) => setTimeout(r, 4000));
  seen.recovered = await view();
  mustDraw('recovered', seen.recovered);
  await page.evaluate(() => { window.__gpuDevice.destroy(); });
  await new Promise((r) => setTimeout(r, 3000));
  seen.second = await page.evaluate(() => ({ blocker: document.getElementById('app-status')?.dataset.blocker || null }));
  if (seen.second.blocker !== 'gpu device lost') failures.push('a second loss within a minute shows ' + seen.second.blocker);
}
if (scenario === 'notimestamps') {
  const asked = await page.evaluate(() => window.__askedForTimestamps);
  if (asked) failures.push('the device request asks for timestamps the adapter lacks');
  await page.keyboard.press('i');
  await new Promise((r) => setTimeout(r, 4000));
  seen.inspector = await view();
  mustDraw('inspector', seen.inspector);
}
await page.close();
return 'RESULT ' + JSON.stringify({ scenario, pass: failures.length === 0, failures, errors, seen });
