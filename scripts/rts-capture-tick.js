const fs = await import('node:fs');
const dir = OUT + '/lane-' + LANE;
const name = 'tick-' + String(TICK).padStart(4, '0');
fs.mkdirSync(dir, { recursive: true });
if (!state.page) {
  state.page = await context.newPage();
}
if (!state.cdp) {
  state.cdp = await state.page.context().newCDPSession(state.page);
  await state.cdp.send('Emulation.setDeviceMetricsOverride', { width: 2560, height: 1440, deviceScaleFactor: 1, mobile: false });
}
const page = state.page;
if (STEP === 'open') {
  await page.goto(BASE + '?backend=webgl2&tick=' + TICK + '&lane=' + LANE + '&still=1' + (typeof EXTRA_QUERY === 'string' ? EXTRA_QUERY : ''), { waitUntil: 'commit', timeout: 8000 });
  console.log('OPENED ' + name);
} else if (STEP === 'ready') {
  const ready = await page.evaluate(() => window.__rtsReady === true).catch(() => false);
  console.log('READY ' + ready);
} else if (STEP === 'shot') {
  const rtsState = await page.evaluate(() => window.__rtsState);
  const shot = await state.cdp.send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: 2560, height: 1440, scale: 1 } });
  fs.writeFileSync(dir + '/' + name + '.png', Buffer.from(shot.data, 'base64'));
  fs.writeFileSync(dir + '/' + name + '.json', rtsState);
  console.log('RTS_CAPTURED lane=' + LANE + ' ' + name + ' ' + rtsState);
}
