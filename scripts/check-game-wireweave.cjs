'use strict';
const fs = require('fs');
const net = require('net');
const path = require('path');
const { spawn, execFile } = require('child_process');
const { promisify } = require('util');
const execFileAsync = promisify(execFile);
const { serve } = require('./static-serve.cjs');

const root = path.join(__dirname, '..');
const pw = process.env.PW || '/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project';
const relayPort = Number(process.env.RELAY_PORT || 8137);
const hashFrames = Number(process.env.GAME_HASH_FRAMES || 300);
const room = 'game-' + Date.now();
const results = [];
const check = (name, cond) => results.push([name, !!cond]);
if (!process.env.CDP_URL) throw new Error('CDP_URL is required: the playwriter project browser');

const waitPort = (port) => new Promise((resolve, reject) => {
  const started = Date.now();
  const tryOnce = () => {
    const socket = net.connect(port, '127.0.0.1', () => { socket.end(); resolve(); });
    socket.on('error', () => (Date.now() - started > 15000 ? reject(new Error('relay did not listen')) : setTimeout(tryOnce, 200)));
  };
  tryOnce();
});

const pageCode = (urls) => [
  "let step = 'open host';",
  "let host; let joiner;",
  "const read = (p) => p.evaluate(() => { const d = document.body.dataset; const g = window.__game || {}; return { appState: d.appState, tick: d.tick, hashChecked: d.hashChecked, hashMismatches: d.hashMismatches, ordersRefused: d.ordersRefused, netError: d.netError, lobbySeats: d.lobbySeats, lobbyStarted: d.lobbyStarted, lobbyRefused: d.lobbyRefused, lobbyError: d.lobbyError, attacked: d.attacked, peers: g.peers, sent: g.sent, received: g.received, errors: (g.errors || []).slice(0, 3), events: (g.events || []).slice(-4) }; }).catch((e) => ({ readError: String(e).slice(0, 120) }));",
  "try {",
  "  host = await context.newPage();",
  "  await host.goto(" + JSON.stringify(urls.host) + ", { waitUntil: 'commit', timeout: 60000 });",
  "  step = 'host reaches the lobby';",
  "  await host.waitForFunction(() => document.body && document.body.dataset.appState === 'Lobby', null, { timeout: 180000, polling: 500 });",
  "  step = 'open joiner';",
  "  const owner = context.browser();",
  "  const joinerContext = owner ? await owner.newContext() : context;",
  "  joiner = await joinerContext.newPage();",
  "  await joiner.goto(" + JSON.stringify(urls.joiner) + ", { waitUntil: 'commit', timeout: 60000 });",
  "  step = 'joiner reaches the lobby and the pages connect';",
  "  await joiner.waitForFunction(() => document.body && document.body.dataset.appState === 'Lobby' && window.__game && window.__game.peers > 0, null, { timeout: 180000, polling: 500 });",
  "  await host.waitForFunction(() => window.__game && window.__game.peers > 0, null, { timeout: 120000, polling: 500 });",
  "  step = 'joiner claims seat 1';",
  "  await joiner.evaluate(() => window.__game.lobbyAction(0, 1));",
  "  await host.waitForFunction(() => (document.body.dataset.lobbySeats || '')[1] === 'H', null, { timeout: 60000, polling: 250 });",
  "  await joiner.waitForFunction(() => (document.body.dataset.lobbySeats || '')[1] === 'H', null, { timeout: 60000, polling: 250 });",
  "  step = 'joiner fills the empty seats with bots';",
  "  await joiner.evaluate(() => window.__game.lobbyAction(2, 0));",
  "  await host.waitForFunction(() => (document.body.dataset.lobbySeats || '0').indexOf('0') === -1, null, { timeout: 60000, polling: 250 });",
  "  step = 'host starts the match and both pages enter it';",
  "  await host.evaluate(() => window.__game.lobbyAction(4, 0));",
  "  await Promise.all([host, joiner].map((p) => p.waitForFunction(() => document.body.dataset.appState === 'Match', null, { timeout: 60000, polling: 250 })));",
  "  step = 'host orders an attack and the joiner verifies " + hashFrames + " host hash frames';",
  "  await host.evaluate(() => { document.body.dataset.attack = '1'; });",
  "  await joiner.waitForFunction((n) => Number(document.body.dataset.hashChecked || 0) >= n, " + hashFrames + ", { timeout: 300000, polling: 1000 });",
  "  step = 'done';",
  "} catch (error) {",
  "  console.log('GAME_STEP_FAILED ' + step + ': ' + String(error).slice(0, 200));",
  "}",
  "console.log('GAME_RESULT ' + JSON.stringify({ step, host: host ? await read(host) : null, joiner: joiner ? await read(joiner) : null }));",
].join('\n');

(async () => {
  if (!fs.existsSync(path.join(root, 'web', 'game', 'bevy-game-wasm_bg.wasm'))) throw new Error('web/game is missing; run scripts/game-wasm-build.sh');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  try {
    await waitPort(relayPort);
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const urls = {};
    for (const role of ['host', 'joiner']) urls[role] = srv.url + '/web/game/net.html?role=' + role + '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room;
    const { stdout: sessionOut } = await execFileAsync(pw, ['session'], { encoding: 'utf8', timeout: 120000 });
    const session = (sessionOut.match(/Session (\d+) created/) || [])[1];
    if (!session) throw new Error('no playwriter session: ' + sessionOut.slice(0, 200));
    const { stdout } = await execFileAsync(pw, ['-s', session, '--timeout', '900000', '-e', pageCode(urls)], { encoding: 'utf8', timeout: 960000, maxBuffer: 16 * 1024 * 1024 });
    const failed = stdout.split('\n').find((l) => l.includes('GAME_STEP_FAILED'));
    if (failed) process.stdout.write(failed.slice(failed.indexOf('GAME_STEP_FAILED')) + '\n');
    const line = stdout.split('\n').find((l) => l.includes('GAME_RESULT '));
    if (!line) throw new Error('no GAME_RESULT: ' + stdout.slice(0, 400));
    const result = JSON.parse(line.slice(line.indexOf('GAME_RESULT ') + 'GAME_RESULT '.length));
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
    check('no lobby, network or page error on either page', !host.netError && !joiner.netError && !host.lobbyError && !joiner.lobbyError && (host.errors || []).length === 0 && (joiner.errors || []).length === 0);
  } finally {
    await srv.close();
    relay.kill();
  }
  const failedChecks = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failedChecks.length === 0 ? 'GAME_WIRE_PASS ' + results.length + '\n' : 'GAME_WIRE_FAIL ' + failedChecks.length + '\n');
  process.exit(failedChecks.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('GAME_WIRE_FAIL ' + (e.stack || e) + '\n'); process.exit(1); });
