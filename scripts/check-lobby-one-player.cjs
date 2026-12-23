'use strict';
const fs = require('fs');
const net = require('net');
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core'); } })();
const { serve } = require('./static-serve.cjs');

const root = path.join(__dirname, '..');
const expect = (process.env.EXPECT_GPU || '').toLowerCase();
const vendor = { amd: /amd|radeon/i, nvidia: /nvidia/i }[expect];
const relayPort = Number(process.env.RELAY_PORT || 8151);
const room = 'one-' + Date.now();
const results = [];
const check = (name, cond) => results.push([name, !!cond]);

const waitPort = (port) => new Promise((resolve, reject) => {
  const started = Date.now();
  const tryOnce = () => {
    const socket = net.connect(port, '127.0.0.1', () => { socket.end(); resolve(); });
    socket.on('error', () => {
      if (Date.now() - started > 15000) reject(new Error('relay did not listen'));
      else setTimeout(tryOnce, 200);
    });
  };
  tryOnce();
});

(async () => {
  if (!fs.existsSync(path.join(root, 'web', 'lobby', 'lobby.wasm'))) throw new Error('web/lobby/lobby.wasm is missing');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  let browser;
  try {
    await waitPort(relayPort);
    if (!process.env.CDP_URL) throw new Error('CDP_URL must point at the playwriter gate browser');
    browser = await chromium.connectOverCDP(process.env.CDP_URL);
    const context = await browser.newContext();
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(srv.url + '/web/lobby/witness.html?role=host&relay=' + encodeURIComponent('ws://127.0.0.1:' + relayPort) + '&room=' + room);
    await page.waitForFunction(() => window.__lobby && window.__lobby.phase === 'serving' && window.__act, null, { timeout: 60000 });
    const seated = await page.evaluate(() => window.__act(0, 0, 0));
    check('the one player claims seat 0', seated === 0);
    const moded = await page.evaluate(() => window.__act(0, 1, 2));
    check('the one player sets the mode', moded === 0);
    const filled = await page.evaluate(() => window.__act(0, 2, 0));
    check('the one player fills the empty seats with bots', filled === 0);
    const started = await page.evaluate(() => window.__act(0, 4, 0));
    check('the one player starts the draft', started === 0);
    await page.waitForFunction(() => window.__lobby.drafting === true, null, { timeout: 10000 }).catch(() => {});
    const drafted = await page.waitForFunction(() => window.__lobby.drafting === false, null, { timeout: 180000 }).then(() => true, () => false);
    check('the draft ends and leaves the lobby open', drafted && (await page.evaluate(() => window.__lobby.started)) === false);
    const opened = await page.evaluate(() => window.__act(0, 4, 0));
    check('the second start opens the match', opened === 0);
    await page.waitForFunction(() => window.__lobby && window.__lobby.started === true, null, { timeout: 60000 }).catch(() => {});
    const state = await page.evaluate(() => window.__lobby);
    process.stdout.write('host ' + JSON.stringify({ server: state.isServer, adapter: state.adapter, seats: state.seats.slice(0, 4), mode: state.mode, started: state.started, errors: state.errors }) + '\n');
    check('the host page is the server', state.isServer === true);
    check('the claimed seat belongs to the player', state.seats[0] && state.seats[0].kind === 1);
    check('the empty seats hold bots', state.seats[1] && state.seats[1].kind === 2 && state.seats[2] && state.seats[2].kind === 2);
    check('the mode reached the lobby state', state.mode === 2);
    check('the match started', state.started === true);
    check('no lobby error on the page', state.errors.length === 0 && errors.length === 0);
    const adapterOk = vendor && state.adapter && vendor.test(JSON.stringify(state.adapter));
    check('the page ran on the expected GPU (' + (expect || 'unset') + ')', adapterOk);
  } finally {
    await srv.close();
    relay.kill();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'LOBBY_ONE_PASS ' + results.length + '\n' : 'LOBBY_ONE_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('LOBBY_ONE_FAIL ' + e.stack + '\n'); process.exit(1); });
