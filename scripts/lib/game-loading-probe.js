const errors = [];
const page = await context.newPage();
page.on('pageerror', (error) => { if (!/Using exceptions for control flow/.test(String(error))) errors.push(String(error).slice(0, 300)); });
page.on('response', (answer) => { if (answer.status() >= 400) errors.push(answer.status() + ' ' + answer.url()); });
await page.setViewportSize({ width: 1280, height: 720 });
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const said = () => page.evaluate(() => ({ line: document.getElementById('boot-line')?.textContent ?? null, bar: document.getElementById('boot-bar')?.value ?? null, games: [...document.querySelectorAll('#boot-games a')].map((link) => link.textContent + (link.ariaCurrent ? '*' : '')) }));
const shoot = (name) => page.screenshot({ path: probeEnv.SHOT.replace(/\.png$/, '-' + name + '.png'), timeout: 60000 }).catch((error) => errors.push('no shot of ' + name + ': ' + String(error).slice(0, 100)));
const inLobby = async (limit) => {
  const began = Date.now();
  await page.waitForFunction(() => document.body?.dataset.appState === 'Lobby', null, { timeout: limit, polling: 100 });
  return Date.now() - began;
};
const seen = { slow: [] };
try {
  const client = await context.newCDPSession(page);
  await client.send('Network.enable');
  await client.send('Network.clearBrowserCache');
  const throttle = (bytes, latency) => client.send('Network.emulateNetworkConditions', { offline: false, latency, downloadThroughput: bytes, uploadThroughput: bytes });
  await throttle(200000, 560);
  const opened = Date.now();
  await page.goto(probeEnv.URL, { waitUntil: 'commit', timeout: 60000 });
  await page.bringToFront();
  seen.browser = await page.evaluate(() => (navigator.userAgentData?.brands ?? []).map(({ brand, version }) => brand + ' ' + version).join(', '));
  for (const at of [1500, 5000, 10000, 20000]) {
    await wait(Math.max(0, at - (Date.now() - opened)));
    seen.slow.push({ at: Date.now() - opened, ...await said() });
    if (at === 10000) await shoot('loading');
  }
  seen.firstPaintMs = await page.evaluate(() => Math.round(performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? -1));
  await throttle(-1, 0);
  seen.restMs = await inLobby(120000);
  seen.bootLeft = await page.evaluate(() => document.getElementById('boot') === null);
  await wait(3000);
  await shoot('lobby');
  seen.loads = [];
  for (let load = 0; load < 3; load += 1) {
    await page.reload({ waitUntil: 'commit', timeout: 60000 });
    seen.loads.push(await inLobby(120000));
    await wait(6000);
  }
  await page.click('#play-bota', { noWaitAfter: true });
  await page.waitForURL(/game=bota/, { waitUntil: 'commit', timeout: 60000 });
  await inLobby(120000);
  seen.other = await page.evaluate(() => [document.body.dataset.game, document.body.dataset.renderer, document.getElementById('play-bota').getAttribute('aria-pressed')]);
  await wait(3000);
  await shoot('bota');
  await page.goto(probeEnv.URL.replace(/index\.html.*/, 'net.html'), { waitUntil: 'load', timeout: 60000 });
  await page.waitForSelector('#host-room button', { timeout: 60000 });
  seen.hosts = await page.evaluate(() => [...document.querySelectorAll('#host-room button')].map((button) => button.textContent));
  await shoot('host');
} catch (error) {
  errors.push(String(error.stack || error).slice(0, 600));
}
await page.close();
console.log('RESULT ' + JSON.stringify({ ok: errors.length === 0, ...seen, errors: errors.slice(0, 8) }));
