'use strict';
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT); } })();
const { serve } = require('./static-serve.cjs');

const relayPort = Number(process.env.RELAY_PORT || 9988);
const holdMs = Number(process.env.HIDDEN_HOLD_MS || 30000);
const log = (s) => process.stdout.write(s + '\n');

(async () => {
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  await new Promise((r) => setTimeout(r, 1500));
  const srv = await serve(path.join(__dirname, '..'));
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium', headless: false, args: ['--no-proxy-server', '--no-sandbox'] });
  const context = await browser.newContext();
  const room = 'hidden-' + Date.now();
  const q = '&relay=' + encodeURIComponent('ws://127.0.0.1:' + relayPort) + '&room=' + room;
  const host = await context.newPage();
  await host.goto(srv.url + '/web/game/net.html?role=host' + q, { waitUntil: 'load', timeout: 120000 });
  const joiner = await context.newPage();
  await joiner.goto(srv.url + '/web/game/net.html?role=joiner' + q, { waitUntil: 'load', timeout: 120000 });
  const state = (page) => page.evaluate(() => ({ peers: window.__game ? window.__game.peers : null, received: window.__game ? window.__game.received : null, visibility: document.visibilityState }));
  let connected = false;
  for (let t = 0; t < 60 && !connected; t++) {
    await new Promise((r) => setTimeout(r, 2000));
    const h = await state(host), j = await state(joiner);
    connected = h.peers > 0 && j.peers > 0;
  }
  const before = await state(host);
  await joiner.bringToFront();
  let minimized = null;
  try {
    const cdp = await context.newCDPSession(host);
    const { windowId } = await cdp.send('Browser.getWindowForTarget');
    await cdp.send('Browser.setWindowBounds', { windowId, bounds: { windowState: 'minimized' } });
    minimized = 'ok';
  } catch (e) {
    minimized = String(e.message || e).slice(0, 200);
  }
  await new Promise((r) => setTimeout(r, 2000));
  const hidden = await state(host);
  await new Promise((r) => setTimeout(r, holdMs));
  const after = await state(host);
  const verdict = connected && hidden.visibility === 'hidden' && after.visibility === 'hidden' && after.peers > 0 ? 'PASS' : 'FAIL';
  log('REAL_HIDDEN ' + JSON.stringify({ verdict, connected, minimized, before, hidden, after, holdMs }));
  await Promise.race([browser.close(), new Promise((r) => setTimeout(r, 10000))]);
  await srv.close();
  relay.kill();
  process.exit(verdict === 'PASS' ? 0 : 1);
})().catch((e) => { log('REAL_HIDDEN_ERROR ' + e.stack); process.exit(2); });
