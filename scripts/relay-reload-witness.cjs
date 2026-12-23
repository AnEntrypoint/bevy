'use strict';
const fs = require('fs');
const { spawn } = require('child_process');
const path = require('path');
const { serve } = require('./static-serve.cjs');
const { packOf, rendererOf, withRenderer } = require('./lib/game-renderer.cjs');
const { framesOf, holdFrames, openPlayer, openingOf } = require('./lib/two-players.cjs');

const root = path.join(__dirname, '..');
const relayPort = Number(process.env.RELAY_PORT || 9890);
const limitMs = Number(process.env.RELOAD_LIMIT_MS || 300000);
const linkLimitMs = Number(process.env.RELINK_LIMIT_MS || 120000);
const renderer = rendererOf('GAME_RENDERER', 'webgpu');
const pack = packOf();
const shots = process.env.RELOAD_SHOTS;
const OPEN_MS = 600000;
const SLOW_FRAME_MS = 1500;
const results = [];
const check = (name, ok) => {
  results.push(ok);
  console.log((ok ? 'PASS ' : 'FAIL ') + name);
};

const waitFor = (page, what, test, arg = null, timeout = OPEN_MS) => page.waitForFunction(test, arg, { timeout, polling: 250 }).then(() => true, () => {
  console.log('LATE ' + what + ' after ' + timeout / 1000 + ' s');
  return false;
});
const need = async (...args) => {
  if (!await waitFor(...args)) throw new Error(args[1] + ' never came');
};
const act = (page, kind, arg = 0) => page.evaluate(([k, a]) => window.__game.lobbyAction(k, a), [kind, arg]);
const inMatch = (hashes) => document.body?.dataset.appState === 'Match' && Number(document.body.dataset.hashChecked || 0) > hashes;
const tickOf = (page) => page.evaluate(() => Number(document.body.dataset.tick || 0));
const read = (page) => page.evaluate(() => {
  const { appState, tick, localSeat, hashChecked, hashMismatches, renderer: drawn, netError } = document.body.dataset;
  return { appState, tick, localSeat, hashChecked, hashMismatches, drawn, netError, events: (window.__game?.events || []).slice(-6), errors: window.__game?.errors };
}).catch((error) => ({ error: String(error) }));

(async () => {
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: 'ignore' });
  await new Promise((resolve) => setTimeout(resolve, 1500));
  const server = await serve(root);
  const open = async (context, address, options = {}) => {
    const page = await context.newPage();
    page.on('pageerror', (error) => console.log('PAGE ERROR ' + String(error).slice(0, 300)));
    await page.goto(address, { waitUntil: 'commit', timeout: OPEN_MS, ...options });
    return page;
  };
  const players = [];
  const player = async (...args) => {
    const opened = await openPlayer(...args);
    players.push(opened.browser);
    return opened.context;
  };
  try {
    const alone = await player({ width: 640, height: 360 });
    const offline = await open(alone, withRenderer(server.url + '/web/game/index.html?planet=0&game=' + pack, renderer));
    const offered = await offline.waitForSelector('#play-online', { state: 'visible', timeout: OPEN_MS }).then(() => true, () => false);
    if (shots) {
      fs.mkdirSync(shots, { recursive: true });
      await offline.screenshot({ path: path.join(shots, 'offline-lobby-' + renderer + '.png'), timeout: 120000 }).catch((error) => console.log('NO SHOT ' + error.message));
    }
    if (offered) await offline.click('#play-online', { noWaitAfter: true, timeout: 120000 });
    const moved = offered && await offline.waitForURL(/net\.html/, { waitUntil: 'commit', timeout: 120000 }).then(() => new URL(offline.url()), () => null);
    check('the offline lobby offers to host ' + pack + ' online', moved && moved.searchParams.get('role') === 'host' && moved.searchParams.get('game') === pack);
    await alone.browser().close();
    const [hosts, joiners] = [await player(), await player()];

    const room = 'reload-' + Date.now();
    const query = '&planet=0&game=' + pack + '&room=' + room + '&relay=' + encodeURIComponent('ws://127.0.0.1:' + relayPort);
    const host = await open(hosts, withRenderer(server.url + '/web/game/net.html?role=host' + query, renderer));
    await need(host, 'the lobby of the host', () => document.body?.dataset.appState === 'Lobby');
    const invite = withRenderer(server.url + '/web/game/net.html?role=joiner' + query, renderer);
    let joiner = await open(joiners, invite);
    await need(joiner, 'the lobby of the joiner', () => document.body?.dataset.appState === 'Lobby' && window.__game?.peers > 0);
    await act(joiner, 0, 1);
    await need(host, 'the joiner in seat 1', () => (document.body.dataset.lobbySeats || '')[1] === 'H');
    await act(joiner, 2);
    await need(host, 'bots in the other seats', () => !(document.body.dataset.lobbySeats || '0').includes('0'));
    await act(host, 4);
    await need(joiner, 'the match', inMatch, 20);

    for (const way of ['reloads', 'vanishes', 'reloads with frames of ' + SLOW_FRAME_MS / 1000 + ' s']) {
      let release;
      const held = new Promise((resolve) => { release = resolve; });
      await joiners.route(/_bg\.wasm$/, async (route) => { await held; await route.continue().catch(() => {}); });
      const left = await tickOf(host);
      const began = Date.now();
      if (way !== 'vanishes') {
        await holdFrames(joiner, way === 'reloads' ? 0 : SLOW_FRAME_MS);
        await joiner.reload({ waitUntil: 'commit', timeout: OPEN_MS });
      } else {
        await joiner.evaluate(() => { WebSocket.prototype.send = () => {}; });
        await joiner.close();
        joiner = await open(joiners, invite);
      }
      await need(joiner, 'the new page', (at) => window.__openedAt >= at, began);
      const { opened, ...leaving } = await openingOf(joiner, began);
      const linked = await waitFor(joiner, 'the link of a page that ' + way, () => (window.__game?.events || []).some((event) => event.startsWith('peer-open')), null, linkLimitMs);
      check('a page that ' + way + ' is linked to the host before its game has loaded (' + (Date.now() - opened) / 1000 + ' s after the new page began; leaving the old one took ' + leaving.untilNewPageS + ' s)', linked);
      release();
      await joiners.unroute(/_bg\.wasm$/);
      const back = await waitFor(joiner, 'the match of a page that ' + way, inMatch, Math.max(20, left), limitMs);
      const seated = back && await waitFor(joiner, 'the seat of a page that ' + way, () => document.body.dataset.localSeat === '1', null, 60000);
      const state = await read(joiner);
      const frames = { joiner: await framesOf(joiner), host: await framesOf(host) };
      console.log('RETURN ' + way + ' ' + JSON.stringify({ seconds: (Date.now() - began) / 1000, leaving, left, ...state, frames }));
      check('a page that ' + way + ' plays its own seat again past tick ' + left + ' with no hash mismatch (each player in a browser of its own, frames of ' + frames.joiner?.median + ' ms on the page, ' + frames.host?.median + ' ms on the host)', seated && state.hashMismatches === '0');
    }
    const last = await read(host);
    console.log('HOST ' + JSON.stringify(last));
    check('the match goes on and no answer to the returning pages failed', last.appState === 'Match' && !last.events?.some((event) => /"stage":"(answer|rollback)"/.test(event)));
  } catch (error) {
    console.log(error.stack);
    results.push(false);
  }
  await Promise.race([Promise.all(players.map((browser) => browser.close().catch(() => {}))), new Promise((resolve) => setTimeout(resolve, 10000))]);
  await server.close();
  relay.kill();
  const failed = results.filter((ok) => !ok).length;
  console.log('RELOAD_WITNESS ' + renderer + ' ' + pack + (failed ? ' FAIL ' + failed : ' PASS') + ' of ' + results.length);
  process.exit(failed ? 1 : 0);
})();
