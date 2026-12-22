const url = new URL(probeEnv.URL);
const name = url.pathname.split('/').filter(Boolean)[1] + '-' + url.searchParams.get('pose') + (url.searchParams.get('vegkinds') ? '-vegkinds' + url.searchParams.get('vegkinds') : '');
const page = await context.newPage();
await page.setViewportSize({ width: 960, height: 1000 });
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
const opened = Date.now();
const status = () => page.evaluate(() => { const data = document.getElementById('app-status')?.dataset; return { settled: data?.appReady === 'true' && data?.poseSettled === 'true' && !data?.unsettled, unsettled: data?.unsettled || null, panic: window.__bevyPanic || null }; });
let state = await status();
while (!state.settled && !state.panic && Date.now() - opened < 240000) {
  await new Promise((r) => setTimeout(r, 1000));
  state = await status();
}
const box = await page.evaluate(() => { const r = document.getElementById('bevy-canvas').getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height }; });
const shoot = () => page.screenshot({ clip: box });
let shot = await shoot();
let stable = false;
for (let i = 0; i < 20 && !stable; i++) {
  await new Promise((r) => setTimeout(r, 2000));
  const next = await shoot();
  stable = next.equals(shot) && (await status()).settled;
  shot = next;
}
const file = probeEnv.SHOT_DIR + '/' + name + '.png';
await page.screenshot({ path: file, clip: box });
await page.close();
return 'RESULT ' + JSON.stringify({ name, ready: state.settled, stable, unsettled: state.unsettled, panic: state.panic, box, seconds: Math.round((Date.now() - opened) / 1000) });
