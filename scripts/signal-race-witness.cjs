'use strict';
const { spawn } = require('child_process');
const path = require('path');
const { chromium } = require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const { serve } = require('./static-serve.cjs');
const port = Number(process.env.RELAY_PORT || 9990);
const delayMs = Number(process.env.JOINER_SIGNAL_DELAY_MS || 0);
const log = (s) => process.stdout.write(s + '\n');
(async () => {
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(port)], { stdio: ['ignore', 'pipe', 'pipe'] });
  await new Promise((r) => setTimeout(r, 1500));
  const srv = await serve(path.join(__dirname, '..'));
  const browser = await chromium.launch({ executablePath: '/data/cache/bin/chromium', headless: true, args: ['--no-proxy-server', '--no-sandbox', '--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'] });
  const context = await browser.newContext();
  if (process.env.DROP_FIRST_OFFER === '1') await context.addInitScript(() => { window.__dropFirstOffer = true; window.__noOfferRetry = true; window.__noDeadline = process.env.NO_DEADLINE === '1'; });
  const q = '&relay=' + encodeURIComponent('ws://127.0.0.1:' + port) + '&room=race-' + Date.now();
  const host = await context.newPage();
  await host.goto(srv.url + '/web/game/net.html?role=host' + q, { waitUntil: 'load', timeout: 120000 });
  const joiner = await context.newPage();
  if (delayMs > 0) await joiner.addInitScript((ms) => { const n = window.WebSocket; window.__signalDelay = ms; }, delayMs);
  await joiner.goto(srv.url + '/web/game/net.html?role=joiner' + q, { waitUntil: 'load', timeout: 120000 });
  const seen = async (page) => page.evaluate(() => ({ peers: window.__game && window.__game.peers, events: (window.__game && window.__game.events || []).slice(-5) }));
  for (let t = 0; t < 30; t++) {
    await new Promise((r) => setTimeout(r, 2000));
    const h = await seen(host), j = await seen(joiner);
    if (h.peers > 0 && j.peers > 0) { log('CONNECTED after ' + (t + 1) * 2 + 's'); break; }
    if (t === 29) log('NO_PEER_OPEN host ' + JSON.stringify(h) + ' joiner ' + JSON.stringify(j));
  }
  await browser.close(); await srv.close(); relay.kill();
})().catch((e) => { log('RACE_WITNESS_FAIL ' + e.stack); process.exit(1); });
