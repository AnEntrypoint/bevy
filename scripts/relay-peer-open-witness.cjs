'use strict';
const { spawn } = require('child_process');
const { HEADLESS } = require('./lib/browser-window.cjs');
const path = require('path');
const WebSocket = require('ws');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT); } })();
const { serve } = require('./static-serve.cjs');
const { SOFTWARE_ARGS, rendererOf, withRenderer } = require('./lib/game-renderer.cjs');

const repo = path.join(__dirname, '..');
const relayPort = Number(process.env.RELAY_PORT || 9990);
const proxyPort = relayPort + 100;
const dropMs = Number(process.env.DROP_ANSWERS_MS || 40000);
const waitMs = Number(process.env.PEER_WAIT_MS || 300000);
const renderer = rendererOf('GAME_RENDERER', 'webgpu');
const log = (s) => process.stdout.write(s + '\n');

const signal = (msg, type) => Array.isArray(msg) && msg[0] === 'EVENT' && msg[1] && msg[1].kind === 30078
  && typeof msg[1].content === 'string' && msg[1].content.includes('"type":"' + type + '"');

let firstOffer = 0;
let dropped = 0;

const proxy = new WebSocket.Server({ host: '127.0.0.1', port: proxyPort });
proxy.on('connection', (client) => {
  const upstream = new WebSocket('ws://127.0.0.1:' + relayPort);
  const queued = [];
  upstream.on('open', () => { while (queued.length) upstream.send(queued.shift()); });
  client.on('message', (data) => {
    const raw = data.toString();
    let msg = null;
    try { msg = JSON.parse(raw); } catch {}
    if (signal(msg, 'offer') && !firstOffer) firstOffer = Date.now();
    if (signal(msg, 'answer') && firstOffer && Date.now() - firstOffer < dropMs) { dropped += 1; return; }
    if (upstream.readyState === WebSocket.OPEN) upstream.send(raw); else queued.push(raw);
  });
  upstream.on('message', (data) => { if (client.readyState === WebSocket.OPEN) client.send(data.toString()); });
  client.on('close', () => upstream.close());
  upstream.on('close', () => client.close());
});

(async () => {
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  await new Promise((r) => setTimeout(r, 1500));
  const srv = await serve(repo);
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || undefined, headless: HEADLESS, args: ['--no-proxy-server', '--no-sandbox', ...SOFTWARE_ARGS] });
  const context = await browser.newContext();
  const room = 'race-' + Date.now();
  const q = '&relay=' + encodeURIComponent('ws://127.0.0.1:' + proxyPort) + '&room=' + room;
  const host = await context.newPage();
  await host.goto(withRenderer(srv.url + '/web/game/net.html?role=host' + q, renderer), { waitUntil: 'load', timeout: 120000 });
  const joiner = await context.newPage();
  await joiner.goto(withRenderer(srv.url + '/web/game/net.html?role=joiner' + q, renderer), { waitUntil: 'load', timeout: 120000 });
  const state = async (page) => page.evaluate(() => ({ renderer: document.body.dataset.renderer || null, peers: window.__game ? window.__game.peers : null, events: window.__game ? window.__game.events.slice(-40) : null }));
  const t0 = Date.now();
  let ok = false;
  let connected = false;
  while (Date.now() - t0 < waitMs) {
    await new Promise((r) => setTimeout(r, 2000));
    const h = await state(host), j = await state(joiner);
    if (h.peers > 0 && j.peers > 0) { connected = true; ok = h.renderer === renderer && j.renderer === renderer; if (!ok) log('WRONG_RENDERER wanted ' + renderer + ', host ' + h.renderer + ', joiner ' + j.renderer); log('CONNECTED after ' + Math.round((Date.now() - t0) / 1000) + 's dropped_answers=' + dropped); break; }
  }
  if (!connected) log('NO_PEER_OPEN after ' + Math.round(waitMs / 1000) + 's dropped_answers=' + dropped + ' host=' + JSON.stringify(await state(host)) + ' joiner=' + JSON.stringify(await state(joiner)));
  await Promise.race([browser.close(), new Promise((r) => setTimeout(r, 10000))]);
  await srv.close();
  relay.kill();
  proxy.close();
  process.exit(ok ? 0 : 1);
})().catch((e) => { log('WITNESS_ERROR ' + e.stack); process.exit(2); });
