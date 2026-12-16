'use strict';
const path = require('path');
const { spawn, execFileSync } = require('child_process');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT); } })();
const { serve } = require('./static-serve.cjs');

const relayPort = Number(process.env.RELAY_PORT || 9988);
const holdMs = Number(process.env.HIDDEN_HOLD_MS || 30000);
const log = (s) => process.stdout.write(s + '\n');
const xdo = (args) => execFileSync('xdotool', args, { encoding: 'utf8', timeout: 10000, env: process.env }).trim();

(async () => {
  const display = process.env.DISPLAY || '';
  if (!display) throw new Error('DISPLAY is not set; the hidden tab needs the window manager display');
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  await new Promise((r) => setTimeout(r, 1500));
  const srv = await serve(path.join(__dirname, '..'));
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium', headless: false, args: ['--no-proxy-server', '--no-sandbox'] });
  const token = String(Date.now());
  const hostContext = await browser.newContext();
  const joinContext = await browser.newContext();
  const room = 'hidden-' + token;
  const q = '&relay=' + encodeURIComponent('ws://127.0.0.1:' + relayPort) + '&room=' + room;
  const host = await hostContext.newPage();
  await host.goto(srv.url + '/web/game/net.html?role=host' + q, { waitUntil: 'load', timeout: 120000 });
  await host.evaluate((t) => { document.title = 'HOSTWIN-' + t; }, token);
  const joiner = await joinContext.newPage();
  await joiner.goto(srv.url + '/web/game/net.html?role=joiner' + q, { waitUntil: 'load', timeout: 120000 });
  await joiner.evaluate((t) => { document.title = 'JOINWIN-' + t; }, token);
  const state = (page) => page.evaluate(() => ({ peers: window.__game ? window.__game.peers : null, visibility: document.visibilityState }));
  let connected = false;
  for (let t = 0; t < 60 && !connected; t++) {
    await new Promise((r) => setTimeout(r, 2000));
    const h = await state(host), j = await state(joiner);
    connected = h.peers > 0 && j.peers > 0;
  }
  const before = await state(host);
  const hostWindows = xdo(['search', '--name', 'HOSTWIN-' + token]).split('\n').filter(Boolean);
  const hostWindow = hostWindows[0] || null;
  let minimized = 'no host window found';
  if (hostWindow) {
    xdo(['windowminimize', hostWindow]);
    minimized = 'windowminimize ' + hostWindow;
  }
  await new Promise((r) => setTimeout(r, 3000));
  const hidden = await state(host);
  await new Promise((r) => setTimeout(r, holdMs));
  const after = await state(host);
  const joinVisible = await state(joiner);
  const verdict = connected && hostWindow !== null && hidden.visibility === 'hidden' && after.visibility === 'hidden' && after.peers > 0 ? 'PASS' : 'FAIL';
  log('REAL_HIDDEN ' + JSON.stringify({ verdict, display, connected, minimized, hostWindows, before, hidden, after, joinerAfter: joinVisible, holdMs }));
  await Promise.race([browser.close(), new Promise((r) => setTimeout(r, 10000))]);
  await srv.close();
  relay.kill();
  process.exit(verdict === 'PASS' ? 0 : 1);
})().catch((e) => { log('REAL_HIDDEN_ERROR ' + e.stack); process.exit(2); });
