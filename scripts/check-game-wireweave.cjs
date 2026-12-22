'use strict';
const fs = require('fs');
const net = require('net');
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = require('playwright-core');
const { serve } = require('./static-serve.cjs');

const root = path.join(__dirname, '..');
const relayPort = Number(process.env.RELAY_PORT || 8137);
const hashFrames = Number(process.env.GAME_HASH_FRAMES || 300);
const room = 'game-' + Date.now();
const VIEW = { width: 320, height: 180 };
const RUN_LIMIT_MS = 1200000;
const results = [];
const check = (name, cond) => results.push([name, !!cond]);
const browserArgs = [
  '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces',
  '--allow-loopback-in-peer-connection',
  '--disable-features=WebRtcHideLocalIpsWithMdns',
  '--no-proxy-server',
  '--use-angle=swiftshader',
  '--enable-unsafe-swiftshader',
  '--enable-unsafe-webgpu',
  '--enable-features=Vulkan,WebGPU',
  '--ignore-gpu-blocklist',
];
const log = (label, text) => process.stdout.write('[' + label + '] ' + String(text).trimEnd() + '\n');

const waitPort = (port) => new Promise((resolve, reject) => {
  const started = Date.now();
  const tryOnce = () => {
    const socket = net.connect(port, '127.0.0.1', () => { socket.end(); resolve(); });
    socket.on('error', () => (Date.now() - started > 15000 ? reject(new Error('relay did not listen')) : setTimeout(tryOnce, 200)));
  };
  tryOnce();
});

const readPage = (p) => p.evaluate(() => {
  const d = document.body.dataset;
  const g = window.__game || {};
  return { scene: window.__scene || null, cameras: d.cameras, appState: d.appState, tick: d.tick, hashChecked: d.hashChecked, hashMismatches: d.hashMismatches, ordersRefused: d.ordersRefused, netError: d.netError, lobbySeats: d.lobbySeats, lobbyStarted: d.lobbyStarted, lobbyRefused: d.lobbyRefused, lobbyError: d.lobbyError, attacked: d.attacked, peers: g.peers, sent: g.sent, received: g.received, errors: (g.errors || []).slice(0, 3), events: (g.events || []).slice(-4) };
}).catch((e) => ({ readError: String(e).slice(0, 120) }));

const sceneReady = () => {
  const s = window.__scene;
  return !!s && s.unitsDrawn > 0 && s.modelsPending === 0 && s.propsTotal > 0 && s.props === s.propsTotal && s.groundPainted;
};

const attachLogs = (page, label) => {
  page.on('console', (m) => log(label + ' console ' + m.type(), m.text().slice(0, 400)));
  page.on('pageerror', (e) => log(label + ' pageerror', String(e).slice(0, 400)));
  page.on('requestfailed', (r) => log(label + ' requestfailed', r.url() + ' ' + (r.failure() || {}).errorText));
  page.on('response', (r) => { if (r.status() >= 400) log(label + ' http ' + r.status(), r.url()); });
};

async function probe(page, label) {
  const info = await page.evaluate(() => {
    return { webgpu: !!navigator.gpu, appState: document.body && document.body.dataset.appState, netError: document.body && document.body.dataset.netError, peers: window.__game && window.__game.peers, title: document.title };
  }).catch((e) => ({ probeError: String(e).slice(0, 200) }));
  log(label + ' probe', JSON.stringify(info));
}

async function runPages(browser, urls) {
  let step = 'open host';
  let host;
  let joiner;
  try {
    const hostContext = await browser.newContext({ viewport: VIEW });
    host = await hostContext.newPage();
    attachLogs(host, 'host');
    const hostProbe = setInterval(() => host.isClosed() || probe(host, 'host'), 20000);
    process.once('exit', () => clearInterval(hostProbe));
    await host.goto(urls.host, { waitUntil: 'commit', timeout: 60000 });
    step = 'host reaches the lobby';
    await host.waitForFunction(() => document.body && document.body.dataset.appState === 'Lobby', null, { timeout: 180000, polling: 500 });
    step = 'open joiner';
    const joinerContext = await browser.newContext({ viewport: VIEW });
    joiner = await joinerContext.newPage();
    attachLogs(joiner, 'joiner');
    await joiner.goto(urls.joiner, { waitUntil: 'commit', timeout: 60000 });
    step = 'joiner reaches the lobby and the pages connect';
    await joiner.waitForFunction(() => document.body && document.body.dataset.appState === 'Lobby' && window.__game && window.__game.peers > 0, null, { timeout: 180000, polling: 500 });
    await host.waitForFunction(() => window.__game && window.__game.peers > 0, null, { timeout: 120000, polling: 500 });
    step = 'joiner claims seat 1';
    await joiner.evaluate(() => window.__game.lobbyAction(0, 1));
    await host.waitForFunction(() => (document.body.dataset.lobbySeats || '')[1] === 'H', null, { timeout: 60000, polling: 250 });
    await joiner.waitForFunction(() => (document.body.dataset.lobbySeats || '')[1] === 'H', null, { timeout: 60000, polling: 250 });
    step = 'joiner fills the empty seats with bots';
    await joiner.evaluate(() => window.__game.lobbyAction(2, 0));
    await host.waitForFunction(() => (document.body.dataset.lobbySeats || '0').indexOf('0') === -1, null, { timeout: 60000, polling: 250 });
    step = 'host starts the match and both pages enter it';
    await host.evaluate(() => window.__game.lobbyAction(4, 0));
    await Promise.all([host, joiner].map((p) => p.waitForFunction(() => document.body.dataset.appState === 'Match', null, { timeout: 240000, polling: 250 })));
    step = 'host orders an attack and the joiner verifies ' + hashFrames + ' host hash frames';
    await host.evaluate(() => { document.body.dataset.attack = '1'; });
    await joiner.waitForFunction((n) => Number(document.body.dataset.hashChecked || 0) >= n, hashFrames, { timeout: 300000, polling: 1000 });
    step = 'both pages draw the 3D scene';
    await Promise.all([host, joiner].map((p) => p.waitForFunction(sceneReady, null, { timeout: 300000, polling: 1000 })));
    step = 'done';
  } catch (error) {
    process.stdout.write('GAME_STEP_FAILED ' + step + ': ' + String(error).slice(0, 200) + '\n');
    if (host) await probe(host, 'host at failure');
    if (joiner) await probe(joiner, 'joiner at failure');
  }
  return { step, host: host ? await readPage(host) : null, joiner: joiner ? await readPage(joiner) : null };
}

setTimeout(() => {
  process.stdout.write('GAME_RUN_LIMIT ' + RUN_LIMIT_MS / 1000 + ' s passed\n');
  process.exit(1);
}, RUN_LIMIT_MS).unref();

(async () => {
  if (!fs.existsSync(path.join(root, 'web', 'game', 'bevy-game-wasm_bg.wasm'))) throw new Error('web/game is missing; run scripts/game-wasm-build.sh');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  relay.stdout.on('data', (d) => log('relay', d));
  relay.stderr.on('data', (d) => log('relay err', d));
  const srv = await serve(root);
  const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_PATH || undefined, args: browserArgs });
  try {
    await waitPort(relayPort);
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const urls = {};
    for (const role of ['host', 'joiner']) urls[role] = srv.url + '/web/game/net.html?role=' + role + '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room;
    const result = await runPages(browser, urls);
    const host = result.host || {};
    const joiner = result.joiner || {};
    process.stdout.write('host ' + JSON.stringify(host) + '\njoiner ' + JSON.stringify(joiner) + '\n');
    check('the joiner claimed seat 1 over wireweave and the host applied it', (host.lobbySeats || '')[1] === 'H');
    check('the joiner\'s fill-with-bots reached the host and filled every empty seat', !!host.lobbySeats && host.lobbySeats.indexOf('0') === -1);
    check('the joiner adopted the host\'s lobby (same seats)', !!joiner.lobbySeats && joiner.lobbySeats === host.lobbySeats);
    check('both pages entered the match when the host started it', host.appState === 'Match' && joiner.appState === 'Match');
    check('the host ordered an attack and refused no orders', host.attacked === '1' && host.ordersRefused === '0');
    check('the joiner followed the host\'s orders and verified ' + hashFrames + ' host hash frames', Number(joiner.hashChecked || 0) >= hashFrames);
    check('no hash mismatch on the joiner', joiner.hashMismatches === '0');
    for (const [label, page] of [['host', host], ['joiner', joiner]]) {
      const scene = page.scene || {};
      check('the ' + label + ' draws units with their models', scene.unitsDrawn > 0 && scene.modelsLoaded > 0 && scene.modelsPending === 0);
      check('the ' + label + ' misses no model the pack names' + ((scene.missingModels || []).length ? ': ' + scene.missingModels.join(', ') : ''), Array.isArray(scene.missingModels) && scene.missingModels.length === 0);
      check('the ' + label + ' placed every map prop on the painted ground', scene.propsTotal > 0 && scene.props === scene.propsTotal && scene.groundPainted === true);
      check('the ' + label + ' draws the match with one camera', page.cameras === '1');
    }
    check('no lobby, network or page error on either page', !host.netError && !joiner.netError && !host.lobbyError && !joiner.lobbyError && (host.errors || []).length === 0 && (joiner.errors || []).length === 0);
  } finally {
    await browser.close();
    await srv.close();
    relay.kill();
  }
  const failedChecks = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failedChecks.length === 0 ? 'GAME_WIRE_PASS ' + results.length + '\n' : 'GAME_WIRE_FAIL ' + failedChecks.length + '\n');
  process.exit(failedChecks.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('GAME_WIRE_FAIL ' + (e.stack || e) + '\n'); process.exit(1); });
