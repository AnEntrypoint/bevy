'use strict';
const fs = require('fs');
const { spawn } = require('child_process');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve } = require('./static-serve.cjs');
const { SOFTWARE_ARGS, packOf, rendererOf, withRenderer, watchPage } = require('./lib/game-renderer.cjs');

const root = path.join(__dirname, '..');
const relayPort = Number(process.env.RELAY_PORT || 9891);
const out = process.argv[2] || path.join(root, 'target', 'slow-rejoin');
const playedMs = Number(process.env.REJOIN_AFTER_S || 120) * 1000;
const limitMs = Number(process.env.REJOIN_LIMIT_S || 300) * 1000;
const linkLimitMs = Number(process.env.RELINK_LIMIT_S || 1200) * 1000;
const profileMs = Number(process.env.REJOIN_PROFILE_S || 0) * 1000;
const hostRenderer = rendererOf('GAME_RENDERER', 'webgpu');
const backRenderer = rendererOf('REJOIN_RENDERER', 'webgl2');
const pack = packOf();
const OPEN_MS = 600000;
const LOOK_MS = 5000;
const NEAR_TICKS = 64;
const TICKS_PER_MS = 16 / 1000;
const NEAR_LOOKS = 2;
const FRAME_ROWS = 5;
const results = [];
const check = (name, ok) => {
  results.push(ok);
  console.log((ok ? 'PASS ' : 'FAIL ') + name);
};
const frameMs = (rows) => {
  const [first, last] = [rows.slice(-FRAME_ROWS)[0], rows.at(-1)];
  return first && last[8] > first[8] ? (last[0] - first[0]) / (last[8] - first[8]) : 0;
};
const nearTicks = (...pages) => Math.round(NEAR_TICKS + TICKS_PER_MS * pages.reduce((sum, rows) => sum + frameMs(rows), 0));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const observe = () => {
  const seen = (window.__slow = { frames: 0, longest: 0, busy: 0, gl: {}, rows: [] });
  const ask = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (work) => ask((at) => {
    const began = performance.now();
    try {
      work(at);
    } finally {
      const took = performance.now() - began;
      seen.frames += 1;
      seen.busy += took;
      seen.longest = Math.max(seen.longest, took);
    }
  });
  for (const name of ['linkProgram', 'compileShader', 'getProgramParameter', 'getShaderParameter', 'texSubImage2D', 'texSubImage3D', 'bufferSubData', 'drawElementsInstanced', 'drawArraysInstanced', 'readPixels', 'finish', 'clientWaitSync', 'getError']) {
    const native = WebGL2RenderingContext.prototype[name];
    if (!native) continue;
    WebGL2RenderingContext.prototype[name] = function (...args) {
      const began = performance.now();
      const answer = native.apply(this, args);
      const row = (seen.gl[name] ||= [0, 0]);
      row[0] += 1;
      row[1] += performance.now() - began;
      return answer;
    };
  }
  setInterval(() => {
    const told = document.body?.dataset ?? {};
    const game = window.__game ?? {};
    const gl = Object.fromEntries(Object.entries(seen.gl).filter(([, [, ms]]) => ms > 200).map(([name, [count, ms]]) => [name, count + 'x ' + Math.round(ms)]));
    seen.rows.push([Math.round(performance.now()), told.appState ?? '', Number(told.tick || 0), Number(told.hashChecked || 0), told.catchingUp ?? '', game.peers ?? 0, game.sent ?? 0, game.received ?? 0, seen.frames, Math.round(seen.busy), Math.round(seen.longest), gl]);
    Object.assign(seen, { longest: 0 });
  }, 1000);
};

const waitFor = (page, what, test, arg = null, timeout = OPEN_MS) => page.waitForFunction(test, arg, { timeout, polling: 250 }).catch(() => {
  throw new Error(what + ' never came');
});
const act = (page, kind, arg = 0) => page.evaluate(([k, a]) => window.__game.lobbyAction(k, a), [kind, arg]);
const tickOf = (page) => page.evaluate(() => Number(document.body.dataset.tick || 0));
const rowsOf = (page) => page.evaluate(() => window.__slow.rows);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: 'ignore' });
  await sleep(1500);
  const server = await serve(root);
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH || process.env.CHROMIUM || undefined, headless: true, args: ['--no-proxy-server', '--no-sandbox', '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection', '--disable-features=WebRtcHideLocalIpsWithMdns', ...SOFTWARE_ARGS] });
  const contexts = await Promise.all([0, 1].map(() => browser.newContext({ viewport: { width: 640, height: 360 } })));
  await Promise.all(contexts.flatMap((context) => [watchPage(context), context.addInitScript(observe)]));
  const open = async (context, address) => {
    const page = await context.newPage();
    page.on('pageerror', (error) => console.log('PAGE ERROR ' + String(error).slice(0, 300)));
    await page.goto(address, { waitUntil: 'commit', timeout: OPEN_MS });
    return page;
  };
  try {
    const room = 'slow-' + Date.now();
    const query = '&planet=0&game=' + pack + '&room=' + room + '&relay=' + encodeURIComponent('ws://127.0.0.1:' + relayPort);
    const host = await open(contexts[0], withRenderer(server.url + '/web/game/net.html?role=host' + query, hostRenderer));
    await waitFor(host, 'the lobby of the host', () => document.body?.dataset.appState === 'Lobby');
    const invite = server.url + '/web/game/net.html?role=joiner' + query;
    const joiner = await open(contexts[1], withRenderer(invite, hostRenderer));
    await waitFor(joiner, 'the lobby of the joiner', () => document.body?.dataset.appState === 'Lobby' && window.__game?.peers > 0);
    await act(joiner, 0, 1);
    await waitFor(host, 'the joiner in seat 1', () => (document.body.dataset.lobbySeats || '')[1] === 'H');
    await act(joiner, 2);
    await waitFor(host, 'bots in the other seats', () => !(document.body.dataset.lobbySeats || '0').includes('0'));
    await act(host, 4);
    await waitFor(joiner, 'the match', () => document.body.dataset.appState === 'Match' && Number(document.body.dataset.hashChecked || 0) > 20);
    await sleep(playedMs);
    const left = await tickOf(host);
    const began = Date.now();
    await joiner.goto(withRenderer(invite, backRenderer), { waitUntil: 'commit', timeout: OPEN_MS });
    let told = 0;
    let follows = false;
    let near = 0;
    let profiled = profileMs === 0;
    let pictured = false;
    let linked = null;
    let seen = null;
    const isInTime = () => (linked === null ? Date.now() - began < linkLimitMs : Date.now() - linked < limitMs);
    while (isInTime() && !follows) {
      await sleep(LOOK_MS);
      const [hostTick, rows, hostRows] = await Promise.all([tickOf(host), rowsOf(joiner).catch(() => []), rowsOf(host).catch(() => [])]);
      const limit = nearTicks(hostRows, rows);
      const last = rows.at(-1);
      for (const row of rows.slice(told)) console.log('ROW ' + JSON.stringify(row));
      told = rows.length;
      const link = rows.find((row) => row[5] > 0 && row[1]);
      if (linked === null && link) linked = Date.now() - (last[0] - link[0]);
      if (seen === null && last?.[2] > 0) seen = Date.now();
      console.log('LOOK ' + JSON.stringify({ s: Math.round((Date.now() - began) / 1000), host: hostTick, joiner: last?.[2] ?? null, limit }));
      const isNear = Boolean(last) && last[1] === 'Match' && last[2] > left && hostTick - last[2] < limit;
      near = isNear ? near + 1 : 0;
      follows = near === NEAR_LOOKS;
      if (!pictured && !follows && last?.[2] > 0) {
        pictured = true;
        await joiner.screenshot({ path: path.join(out, 'behind.png'), timeout: 60000 }).catch((error) => console.log('NO SHOT ' + error.message));
      }
      if (!profiled && last?.[1] === 'Match') {
        profiled = true;
        const client = await contexts[1].newCDPSession(joiner);
        await client.send('Profiler.enable');
        await client.send('Profiler.setSamplingInterval', { interval: 5000 });
        await client.send('Profiler.start');
        await sleep(profileMs);
        const { profile } = await client.send('Profiler.stop');
        fs.writeFileSync(path.join(out, 'joiner.cpuprofile'), JSON.stringify(profile));
      }
    }
    const state = await joiner.evaluate(() => ({ ...document.body.dataset, status: '', allUnits: '' }));
    console.log('RETURN ' + JSON.stringify({ seconds: (Date.now() - began) / 1000, linkedAfter: linked && (linked - began) / 1000, playedSinceLink: linked && (Date.now() - linked) / 1000, firstTickSinceLink: linked && seen && (seen - linked) / 1000, left, tick: state.tick, checked: state.hashChecked, mismatches: state.hashMismatches, seat: state.localSeat, renderer: state.renderer }));
    fs.writeFileSync(path.join(out, 'rows.json'), JSON.stringify({ joiner: await rowsOf(joiner), host: await rowsOf(host) }));
    check('the reloaded page is linked to the host again', linked !== null);
    check('a linked slow page reaches the match again (' + pack + ', ' + backRenderer + ', ' + (linked === null ? 'never' : Math.round((Date.now() - linked) / 1000) + ' s') + ')', follows);
    check('no hash differs and the page plays its own seat', state.hashMismatches === '0' && state.localSeat === '1');
    await joiner.screenshot({ path: path.join(out, 'joiner.png'), timeout: 120000 }).catch((error) => console.log('NO SHOT ' + error.message));
  } catch (error) {
    console.log(error.stack);
    results.push(false);
  }
  await Promise.race([browser.close(), sleep(10000)]);
  await server.close();
  relay.kill();
  const failed = results.filter((ok) => !ok).length;
  console.log('SLOW_REJOIN ' + pack + (failed ? ' FAIL ' + failed : ' PASS') + ' of ' + results.length);
  process.exit(failed ? 1 : 0);
})();
