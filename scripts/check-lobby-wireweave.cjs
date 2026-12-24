'use strict';
const fs = require('fs');
const { HEADLESS } = require('./lib/browser-window.cjs');
const net = require('net');
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core'); } })();
const { serve } = require('./static-serve.cjs');

const root = path.join(__dirname, '..');
if (process.env.LOBBY_WASM_DIR) fs.copyFileSync(path.join(process.env.LOBBY_WASM_DIR, 'lobby.wasm'), path.join(root, 'web', 'lobby', 'lobby.wasm'));
const expect = (process.env.EXPECT_GPU || '').toLowerCase();
const vendor = { amd: /amd|radeon/i, nvidia: /nvidia/i, swiftshader: /swiftshader|llvmpipe/i }[expect];
const gpuArgs = process.env.LOBBY_GPU === 'swiftshader'
  ? ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--ignore-gpu-blocklist']
  : ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'];
const relayPort = Number(process.env.RELAY_PORT || 8131);
const room = 'lobby-' + Date.now();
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
  if (!fs.existsSync(path.join(root, 'web', 'lobby', 'lobby.wasm'))) throw new Error('web/lobby/lobby.wasm is missing; build wasm-lobby first');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  let browser;
  try {
    await waitPort(relayPort);
    browser = process.env.CDP_URL ? await chromium.connectOverCDP(process.env.CDP_URL) : await chromium.launch({
      executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium',
      headless: HEADLESS,
      env: { ...process.env },
      args: ['--no-proxy-server', '--no-sandbox', ...gpuArgs, ...(process.env.LOBBY_HEADFUL === '1' ? ['--ozone-platform=x11'] : []), '--disable-features=WebRtcHideLocalIpsWithMdns', '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection'],
    });
    const context = await browser.newContext();
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const host = await context.newPage();
    const hostErrors = [];
    host.on('pageerror', (e) => hostErrors.push(e.message));
    await host.goto(srv.url + '/web/lobby/witness.html?role=host&relay=' + encodeURIComponent(relayUrl) + '&room=' + room);
    await host.waitForFunction(() => window.__lobby && window.__lobby.phase === 'serving', null, { timeout: 60000 }).catch(async (e) => { process.stdout.write('host state ' + JSON.stringify(await host.evaluate(() => window.__lobby)) + ' errors ' + JSON.stringify(hostErrors) + '\n'); throw e; });
    const joiner = await context.newPage();
    const joinerErrors = [];
    joiner.on('pageerror', (e) => joinerErrors.push(e.message));
    await joiner.goto(srv.url + '/web/lobby/witness.html?role=joiner&relay=' + encodeURIComponent(relayUrl) + '&room=' + room);
    await joiner.waitForFunction(() => window.__lobby && window.__lobby.phase === 'joining', null, { timeout: 60000 }).catch(async (e) => { process.stdout.write('joiner state ' + JSON.stringify(await joiner.evaluate(() => window.__lobby)) + ' errors ' + JSON.stringify(joinerErrors) + '\n'); throw e; });
    const settled = await host.waitForFunction(() => window.__lobby && window.__lobby.started === true, null, { timeout: 240000 }).then(() => true, () => false);
    check('the joiner page connected to the host over wireweave and the match started', settled);
    await joiner.waitForFunction(() => window.__lobby && window.__lobby.started === true, null, { timeout: 30000 }).catch(() => {});
    const hostState = await host.evaluate(() => window.__lobby);
    const joinerState = await joiner.evaluate(() => window.__lobby);
    process.stdout.write('host ' + JSON.stringify({ server: hostState.isServer, adapter: hostState.adapter, seats: hostState.seats.slice(0, 4), mode: hostState.mode, started: hostState.started, errors: hostState.errors }) + '\n');
    process.stdout.write('joiner ' + JSON.stringify({ adapter: joinerState.adapter, seats: joinerState.seats.slice(0, 4), mode: joinerState.mode, started: joinerState.started, outbox: joinerState.outbox.length, errors: joinerState.errors, events: joinerState.events }) + '\n');
    process.stdout.write('host events ' + JSON.stringify(hostState.events) + '\n');
    process.stdout.write('rtc host ' + JSON.stringify(await host.evaluate(() => window.__rtc)) + '\n');
    process.stdout.write('rtc joiner ' + JSON.stringify(await joiner.evaluate(() => window.__rtc)) + '\n');
    check('the host page is the server', hostState.isServer === true);
    check('the joiner page is not the server', joinerState.isServer === false);
    check('the joiner claimed seat 1 and the host applied it', hostState.seats[1] && hostState.seats[1].kind === 1 && hostState.seats[1].peer !== 0);
    check('the host filled the empty seats with bots', hostState.seats[0].kind === 2 && hostState.seats[2].kind === 2);
    check('the host removed seat 9 as the joiner asked', hostState.seats[9].kind === 0);
    check('the mode the joiner set reached the host', hostState.mode === 2);
    check('the joiner has the host seats and mode over wireweave', JSON.stringify(joinerState.seats) === JSON.stringify(hostState.seats) && joinerState.mode === 2);
    check('the joiner did not apply its own start, the host did', joinerState.started === true && hostState.started === true);
    check('no lobby error on either page', hostState.errors.length === 0 && joinerState.errors.length === 0 && hostErrors.length === 0 && joinerErrors.length === 0);
    const adapterOk = vendor && hostState.adapter && vendor.test(JSON.stringify(hostState.adapter)) && joinerState.adapter && vendor.test(JSON.stringify(joinerState.adapter));
    check('both pages ran on the expected GPU (' + (expect || 'unset') + ')', adapterOk);
  } finally {
    if (browser && !process.env.CDP_URL) await browser.close();
    await srv.close();
    relay.kill();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'LOBBY_WIRE_PASS ' + results.length + '\n' : 'LOBBY_WIRE_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('LOBBY_WIRE_FAIL ' + e.stack + '\n'); process.exit(1); });
