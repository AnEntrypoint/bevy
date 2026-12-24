'use strict';
const fs = require('fs');
const { spawn } = require('child_process');
const path = require('path');
const { serve } = require('./static-serve.cjs');
const { packOf, rendererOf, withRenderer } = require('./lib/game-renderer.cjs');
const { openPlayer, openingOf } = require('./lib/two-players.cjs');

const root = path.join(__dirname, '..');
const relayPort = Number(process.env.RELAY_PORT || 9891);
const out = process.argv[2] || path.join(root, 'target', 'slow-rejoin');
const playedMs = Number(process.env.REJOIN_AFTER_S || 120) * 1000;
const limitMs = Number(process.env.REJOIN_LIMIT_S || 300) * 1000;
const holdMs = Number(process.env.REJOIN_HOLD_S || 0) * 1000;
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
const PROFILE_ROWS = 25;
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
const tellProfile = ({ nodes, samples, timeDeltas }) => {
  const nameOf = new Map(nodes.map(({ id, callFrame }) => [id, callFrame.functionName || '(anonymous)']));
  const own = new Map();
  samples.forEach((id, at) => own.set(nameOf.get(id), (own.get(nameOf.get(id)) ?? 0) + timeDeltas[at]));
  const whole = [...own.values()].reduce((sum, us) => sum + us, 0);
  for (const [name, us] of [...own].sort((a, b) => b[1] - a[1]).slice(0, PROFILE_ROWS)) console.log('OWN ' + (us * 100 / whole).toFixed(1).padStart(5) + '% ' + name.slice(0, 140));
};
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

const watchLink = () => {
  const told = (window.__link = []);
  const tell = (...what) => told.push([Date.now(), ...what]);
  const markOf = (sdp) => /a=fingerprint:\S+ (\S{8})/i.exec(sdp ?? '')?.[1] ?? '';
  const hear = (way, raw) => {
    if (typeof raw !== 'string' || !raw.includes('wireweave-data')) return;
    const event = JSON.parse(raw).find((part) => part?.content);
    if (!event) return;
    const { type, action, data } = JSON.parse(event.content);
    if (action !== 'heartbeat') tell(way, type ?? action, event.pubkey.slice(0, 6), markOf(data?.sdp));
  };
  const Socket = window.WebSocket;
  window.WebSocket = class extends Socket {
    constructor(...args) {
      super(...args);
      for (const name of ['open', 'close']) this.addEventListener(name, () => tell('relay', name));
      this.addEventListener('message', ({ data }) => hear('heard', data));
    }

    send(data) {
      hear('said', data);
      super.send(data);
    }
  };
  let count = 0;
  const Peer = window.RTCPeerConnection;
  window.RTCPeerConnection = class extends Peer {
    constructor(...args) {
      super(...args);
      this.number = count += 1;
      tell('link', this.number, 'new');
      for (const [name, state] of [['signalingstatechange', 'signalingState'], ['iceconnectionstatechange', 'iceConnectionState'], ['icegatheringstatechange', 'iceGatheringState'], ['connectionstatechange', 'connectionState']]) {
        this.addEventListener(name, () => tell('link', this.number, state, this[state]));
      }
      this.addEventListener('datachannel', ({ channel }) => this.follow(channel));
    }

    follow(channel) {
      for (const name of ['open', 'close']) channel.addEventListener(name, () => tell('link', this.number, channel.label, name));
      return channel;
    }

    createDataChannel(...args) {
      return this.follow(super.createDataChannel(...args));
    }

    close() {
      tell('link', this.number, 'closed by the page');
      super.close();
    }
  };
  for (const name of ['createOffer', 'createAnswer', 'setLocalDescription', 'setRemoteDescription', 'addIceCandidate']) {
    const native = Peer.prototype[name];
    window.RTCPeerConnection.prototype[name] = async function (...args) {
      const began = Date.now();
      const what = [name, args[0]?.type ?? '', markOf(args[0]?.sdp)];
      try {
        const answer = await native.apply(this, args);
        tell('link', this.number, ...what, 'took', Date.now() - began);
        return answer;
      } catch (error) {
        tell('link', this.number, ...what, 'failed', String(error).slice(0, 160));
        throw error;
      }
    };
  }
};

const waitFor = (page, what, test, arg = null, timeout = OPEN_MS) => page.waitForFunction(test, arg, { timeout, polling: 250 }).catch(() => {
  throw new Error(what + ' never came');
});
const act = (page, kind, arg = 0) => page.evaluate(([k, a]) => window.__game.lobbyAction(k, a), [kind, arg]);
const tickOf = (page) => page.evaluate(() => Number(document.body.dataset.tick || 0));
const rowsOf = (page) => page.evaluate(() => window.__slow.rows);
const linkOf = (page) => page.evaluate(() => window.__link);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: 'ignore' });
  await sleep(1500);
  const server = await serve(root);
  const contexts = (await Promise.all([openPlayer(), openPlayer()])).map(({ context }) => context);
  await Promise.all(contexts.flatMap((context) => [context.addInitScript(observe), context.addInitScript(watchLink)]));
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
        tellProfile(profile);
        fs.writeFileSync(path.join(out, 'joiner.cpuprofile'), JSON.stringify(profile));
      }
    }
    const gaps = [];
    for (const until = Date.now() + holdMs; Date.now() < until; ) {
      await sleep(LOOK_MS);
      const [hostTick, joinerTick] = await Promise.all([tickOf(host), tickOf(joiner)]);
      gaps.push(hostTick - joinerTick);
    }
    if (gaps.length) console.log('HELD ' + JSON.stringify({ seconds: holdMs / 1000, median: [...gaps].sort((a, b) => a - b)[gaps.length >> 1], most: Math.max(...gaps), last: gaps.at(-1), gaps }));
    const state = await joiner.evaluate(() => ({ ...document.body.dataset, status: '', allUnits: '' }));
    const { opened, ...leaving } = await openingOf(joiner, began);
    console.log('RETURN ' + JSON.stringify({ seconds: (Date.now() - began) / 1000, leaving, linkedAfterOpening: linked && (linked - opened) / 1000, linkedAfter: linked && (linked - began) / 1000, playedSinceLink: linked && (Date.now() - linked) / 1000, firstTickSinceLink: linked && seen && (seen - linked) / 1000, left, tick: state.tick, checked: state.hashChecked, mismatches: state.hashMismatches, seat: state.localSeat, renderer: state.renderer }));
    fs.writeFileSync(path.join(out, 'rows.json'), JSON.stringify({ joiner: await rowsOf(joiner), host: await rowsOf(host) }));
    const links = { joiner: await linkOf(joiner), host: (await linkOf(host)).filter(([at]) => at > began - LOOK_MS) };
    fs.writeFileSync(path.join(out, 'links.json'), JSON.stringify(links));
    const spoken = Object.entries(links).flatMap(([who, told]) => told.map(([at, ...what]) => [at, who, ...what])).sort(([one], [two]) => one - two);
    for (const [at, ...what] of spoken) console.log('LINK ' + ((at - began) / 1000).toFixed(1) + ' ' + what.join(' '));
    check('the reloaded page is linked to the host again', linked !== null);
    check('a linked slow page reaches the match again (' + pack + ', ' + backRenderer + ', ' + (linked === null ? 'never' : Math.round((Date.now() - linked) / 1000) + ' s') + ')', follows);
    check('no hash differs and the page plays its own seat', state.hashMismatches === '0' && state.localSeat === '1');
    await joiner.screenshot({ path: path.join(out, 'joiner.png'), timeout: 120000 }).catch((error) => console.log('NO SHOT ' + error.message));
  } catch (error) {
    console.log(error.stack);
    results.push(false);
  }
  await Promise.race([Promise.all(contexts.map((context) => context.browser().close().catch(() => {}))), sleep(10000)]);
  await server.close();
  relay.kill();
  const failed = results.filter((ok) => !ok).length;
  console.log('SLOW_REJOIN ' + pack + (failed ? ' FAIL ' + failed : ' PASS') + ' of ' + results.length);
  process.exit(failed ? 1 : 0);
})();
