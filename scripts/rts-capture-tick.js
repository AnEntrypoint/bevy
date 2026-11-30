const fs = await import('node:fs');
const dir = OUT + '/lane-' + LANE;
const name = 'tick-' + String(TICK).padStart(4, '0');
fs.mkdirSync(dir, { recursive: true });
if (!state.page) {
  state.page = await context.newPage();
  const session = await state.page.context().newCDPSession(state.page);
  await session.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 720, deviceScaleFactor: 2, mobile: false });
}
const page = state.page;
if (STEP === 'open') {
  await page.goto(BASE + '?backend=webgl2&tick=' + TICK + '&lane=' + LANE + '&still=1', { waitUntil: 'commit', timeout: 8000 });
  console.log('OPENED ' + name);
} else if (STEP === 'ready') {
  const ready = await page.evaluate(() => window.__rtsReady === true).catch(() => false);
  console.log('READY ' + ready);
} else if (STEP === 'shot') {
  const rtsState = await page.evaluate(() => window.__rtsState);
  await page.locator('canvas').first().screenshot({ path: dir + '/' + name + '.png', timeout: 8000 });
  fs.writeFileSync(dir + '/' + name + '.json', rtsState);
  console.log('RTS_CAPTURED lane=' + LANE + ' ' + name + ' ' + rtsState);
}
