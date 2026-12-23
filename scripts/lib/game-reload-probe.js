const errors = [];
let over = false;
const relay = encodeURIComponent('ws://127.0.0.1:' + (probeEnv.CATEGORIES || '9895'));
const address = (role) => probeEnv.URL.replace(/index\.html.*/, 'net.html') + '?role=' + role + '&planet=0&game=bota&room=gpu-reload&relay=' + relay;
const pages = [];
const watch = (page) => page.evaluate(() => {
  window.__watchPage = true;
  const ask = window.requestAnimationFrame.bind(window);
  const copy = Object.assign(document.createElement('canvas'), { width: 960, height: 540 });
  const pen = copy.getContext('2d', { willReadFrequently: true });
  const looks = (window.__looks = { rows: [], shots: [], next: 0 });
  window.requestAnimationFrame = (work) => ask((at) => {
    work(at);
    const canvas = document.getElementById('bevy-canvas');
    if (!canvas || document.body.dataset.appState !== 'Match' || at < looks.next || looks.rows.length > 60) return;
    looks.next = at + 1000;
    pen.drawImage(canvas, 0, 0, 960, 540);
    const { data } = pen.getImageData(0, 0, 960, 540);
    let lit = 0;
    for (let i = 0; i < data.length; i += 404) lit += data[i] + data[i + 1] + data[i + 2] > 60 ? 1 : 0;
    const share = Math.round(lit / (data.length / 404) * 100);
    looks.rows.push([Math.round(at), Number(document.body.dataset.tick || 0), share]);
    if (looks.shots.length < 6 && share > 5) looks.shots.push(copy.toDataURL('image/jpeg', 0.8));
  });
});
const secondTab = async () => {
  const [tab] = await Promise.all([context.waitForEvent('page', { timeout: 30000 }), context.browser().newBrowserCDPSession().then((browser) => browser.send('Target.createTarget', { url: 'about:blank' }))]);
  return tab;
};
const open = async (role) => {
  const page = pages.length === 0 ? await context.newPage() : await secondTab();
  for (const event of ['close', 'crash']) page.on(event, () => { if (!over) errors.push(role + ' page: ' + event); });
  page.on('pageerror', (error) => { if (!/Using exceptions for control flow/.test(String(error))) errors.push(role + ': ' + String(error).slice(0, 300)); });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(address(role), { waitUntil: 'commit', timeout: 60000 });
  await watch(page);
  return page;
};
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const until = async (page, test, timeout = 60000) => {
  const ends = Date.now() + timeout;
  while (!(await page.evaluate(test).catch(() => false))) {
    if (page.isClosed() || Date.now() > ends) throw new Error((page.isClosed() ? 'closed before ' : 'no ') + String(test).slice(0, 140));
    await pause(200);
  }
};
const act = (page, kind, arg = 0) => page.evaluate(([k, a]) => window.__game.lobbyAction(k, a), [kind, arg]);
const read = (page) => page.evaluate(() => {
  const { appState, tick, localSeat, hashMismatches, renderer } = document.body?.dataset ?? {};
  return { appState, tick: Number(tick || 0), localSeat, hashMismatches, renderer };
});
const seen = { rows: [] };
try {
  const host = await open('host');
  pages.push(host);
  await until(host, () => document.body?.dataset.appState === 'Lobby');
  const joiner = await open('joiner');
  pages.push(joiner);
  await until(joiner, () => document.body?.dataset.appState === 'Lobby' && window.__game?.peers > 0);
  await act(joiner, 0, 1);
  await until(host, () => (document.body.dataset.lobbySeats || '')[1] === 'H');
  await act(joiner, 2);
  await until(host, () => !(document.body.dataset.lobbySeats || '0').includes('0'));
  await act(host, 4);
  await until(joiner, () => document.body.dataset.appState === 'Match' && Number(document.body.dataset.hashChecked || 0) > 20);
  await new Promise((resolve) => setTimeout(resolve, Number(probeEnv.SETTLE_MS || 90000)));
  const client = await context.newCDPSession(joiner);
  const slowly = (rate) => client.send('Emulation.setCPUThrottlingRate', { rate });
  seen.left = (await read(host)).tick;
  for (const rate of [1, 6]) {
    const began = Date.now();
    await joiner.reload({ waitUntil: 'commit', timeout: 60000 });
    await watch(joiner);
    await until(joiner, () => document.body?.dataset.appState === 'Lobby');
    await slowly(rate);
    for (;;) {
      const [there, here] = await Promise.all([read(host), read(joiner)]);
      seen.rows.push([rate, Date.now() - began, there.tick, here.tick, here.appState]);
      if (here.appState === 'Match' && here.tick > seen.left && there.tick - here.tick < 64) break;
      if (Date.now() - began > 90000) throw new Error('not back after 90 s at a CPU slowed ' + rate + ' times');
      await pause(250);
    }
    seen['backAfterMs' + rate] = Date.now() - began;
    const looks = await joiner.evaluate(() => window.__looks);
    seen['looks' + rate] = looks.rows;
    looks.shots.forEach((picture, at) => require('fs').writeFileSync(probeEnv.SHOT.replace(/\.png$/, '-at' + rate + '-' + at + '.jpg'), picture.split(',')[1], 'base64'));
    await slowly(1);
    await pause(3000);
  }
  seen.end = await Promise.all(pages.map(read));
  if (seen.end[1].hashMismatches !== '0' || seen.end[1].localSeat !== '1') errors.push('the joiner is not back in its seat with the same match');
  await joiner.screenshot({ path: probeEnv.SHOT.replace(/\.png$/, '-back.png'), timeout: 30000 });
} catch (error) {
  errors.push(String(error.stack || error).slice(0, 300));
  seen.stuck = await Promise.all(pages.map((page) => page.evaluate(() => {
    const { appState, renderer, lobbySeats, catchingUp, tick } = document.body?.dataset ?? {};
    const { role, peers, errors: said, events } = window.__game ?? {};
    return { role, peers, appState, renderer, lobbySeats, catchingUp, tick, hidden: document.hidden, notice: document.body.innerText.slice(0, 300), said, events };
  }).catch((failure) => String(failure).slice(0, 200))));
}
over = true;
for (const page of pages) await page.close().catch(() => {});
console.log('RESULT ' + JSON.stringify({ ok: errors.length === 0, ...seen, rows: seen.rows.filter((_, at) => at % 3 === 0).slice(0, 60), errors: errors.slice(0, 8) }));
