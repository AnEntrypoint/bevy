'use strict';
const fs = require('fs');
const net = require('net');
const path = require('path');
const { spawn, execFile } = require('child_process');
const { promisify } = require('util');
const execFileAsync = promisify(execFile);
const { chromium } = require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const { serve } = require('./static-serve.cjs');

const root = path.join(__dirname, '..');
const pw = process.env.PW || '/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project';
const relayPort = Number(process.env.RELAY_PORT || 8133);
const ticks = Number(process.env.AVIAN_TICKS || 1280);
const bodies = Number(process.env.AVIAN_BODIES || 48);
const mode = process.env.AVIAN_MODE || 'scene';
const page = mode === 'oscraft' ? '/web/avian/oscraft.html' : '/web/avian/index.html';
const room = 'avian-' + mode + '-' + Date.now();
const waitMs = Number(process.env.AVIAN_WAIT_MS || 900000);
const results = [];
const check = (name, cond) => results.push([name, !!cond]);
const cdpUrl = process.env.CDP_URL;
if (!cdpUrl) throw new Error('CDP_URL is required: the playwriter project browser');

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

const newSession = async () => {
  const { stdout: out } = await execFileAsync(pw, ['session'], { encoding: 'utf8', timeout: 120000 });
  const match = out.match(/Session (\d+) created/);
  if (!match) throw new Error('no session: ' + out.slice(0, 200));
  return match[1];
};

(async () => {
  if (!fs.existsSync(path.join(root, 'web', 'wasm-avian', 'bevy-avian-wasm_bg.wasm'))) throw new Error('web/wasm-avian is missing');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  const browser = await chromium.connectOverCDP(cdpUrl);
  try {
    await waitPort(relayPort);
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const url = (role) => srv.url + page + '?role=' + role + '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room + '&bodies=' + bodies + '&ticks=' + ticks;
    const session = await newSession();
    const code = [
      "const hostPage = await context.newPage();",
      "await hostPage.goto(" + JSON.stringify(url('host')) + ", { waitUntil: 'commit', timeout: 60000 });",
      "await hostPage.waitForFunction(() => window.__avian && window.__avian.phase === 'waiting', null, { timeout: 120000, polling: 500 });",
      "const owner = context.browser();",
      "const joinerContext = owner ? await owner.newContext() : context;",
      "const joinerPage = await joinerContext.newPage();",
      "await joinerPage.goto(" + JSON.stringify(url('joiner')) + ", { waitUntil: 'commit', timeout: 60000 });",
      "await Promise.all([hostPage, joinerPage].map((p) => p.waitForFunction(() => window.__avian && ['done', 'failed'].includes(window.__avian.phase), null, { timeout: " + waitMs + ", polling: 1000 }).catch(() => null)));",
      "const summarize = (s) => ({ role: s.role, phase: s.phase, ticks: s.ticks, mismatches: s.mismatches, errors: s.errors, stats: s.stats, hashCount: s.hashes.length, events: s.events.slice(-12) });",
      "const hs = await hostPage.evaluate(() => window.__avian);",
      "const js = await joinerPage.evaluate(() => window.__avian);",
      "const rtcH = await hostPage.evaluate(() => window.__rtc.slice(-14));",
      "const rtcJ = await joinerPage.evaluate(() => window.__rtc.slice(-14));",
      "console.log('AVIAN_PAGES distinct=' + (hostPage !== joinerPage) + ' ownerContext=' + !!owner + ' pages=' + context.pages().length);",
      "console.log('AVIAN_RESULT ' + JSON.stringify({ host: summarize(hs), joiner: summarize(js), hashesEqual: JSON.stringify(hs.hashes) === JSON.stringify(js.hashes), rtcH, rtcJ }));",
    ].join('\n');
    const { stdout } = await execFileAsync(pw, ['-s', session, '--timeout', '1000000', '-e', code], { encoding: 'utf8', timeout: 1100000, maxBuffer: 64 * 1024 * 1024 });
    process.stdout.write((stdout.split('\n').find((l) => l.includes('AVIAN_PAGES')) || 'no AVIAN_PAGES line') + '\n');
    const line = stdout.split('\n').find((l) => l.includes('AVIAN_RESULT '));
    if (!line) throw new Error('no AVIAN_RESULT: ' + stdout.slice(0, 400));
    const parsed = JSON.parse(line.slice(line.indexOf('AVIAN_RESULT ') + 'AVIAN_RESULT '.length));
    const states = { host: parsed.host, joiner: parsed.joiner };
    const host = states.host || {};
    const joiner = states.joiner || {};
    const hashesEqual = parsed.hashesEqual === true;
    process.stdout.write('rtc host ' + JSON.stringify(parsed.rtcH) + '\n' + 'rtc joiner ' + JSON.stringify(parsed.rtcJ) + '\n');
    process.stdout.write('events host ' + JSON.stringify(parsed.host.events) + '\n' + 'events joiner ' + JSON.stringify(parsed.joiner.events) + '\n');
    process.stdout.write('host ' + JSON.stringify({ phase: host.phase, ticks: host.ticks, mismatches: (host.mismatches || []).length, errors: host.errors, stats: host.stats }) + '\n');
    process.stdout.write('joiner ' + JSON.stringify({ phase: joiner.phase, ticks: joiner.ticks, mismatches: (joiner.mismatches || []).length, errors: joiner.errors, stats: joiner.stats }) + '\n');
    check('the two pages are the host and the joiner (not one tab twice)', host.role === 'host' && joiner.role === 'joiner');
    check('both pages finished the run', host.phase === 'done' && joiner.phase === 'done');
    check('the host page ran ' + ticks + ' ticks', host.ticks === ticks && host.hashCount === ticks);
    check('the joiner page ran ' + ticks + ' ticks', joiner.ticks === ticks && joiner.hashCount === ticks);
    check('the two pages report identical Avian hashes every tick', hashesEqual);
    check('no tick mismatch was recorded on either page', (host.mismatches || []).length === 0 && (joiner.mismatches || []).length === 0);
    if (mode === 'oscraft') {
      check('the mirror answered Avian queries every tick on both pages', host.stats && joiner.stats && host.stats.queries > 0 && host.stats.queries === joiner.stats.queries);
      check('Avian query answers agreed with the engine on both pages (0 disagreements)', host.stats && joiner.stats && host.stats.disagreements === 0 && joiner.stats.disagreements === 0);
      check('both pages end on the same engine hash and query hash', host.stats && joiner.stats && host.stats.engineHash === joiner.stats.engineHash && host.stats.queryHash === joiner.stats.queryHash);
    } else {
      check('the joint chain (4 revolute joints) was built', host.stats && host.stats.joints === 4 && joiner.stats && joiner.stats.joints === 4);
      check('bodies landed on the ground and touched it (contact pairs, resting bodies, none fell through)', host.stats && host.stats.maxPairs > 0 && host.stats.maxResting > 0 && host.stats.fallen === 0 && joiner.stats.fallen === 0);
      const expectedInputs = 2 * Math.floor(ticks / 32);
      check('both players\' inputs crossed wireweave and were applied on both pages (' + expectedInputs + ' each)', host.stats && joiner.stats && host.stats.inputsApplied === expectedInputs && joiner.stats.inputsApplied === expectedInputs);
      check('the joint chain swung under gravity (its links left their start height)', host.stats && host.stats.minTip < 11.5);
      check('the revolute joints held the chain to its anchor on both pages (reach under 6)', host.stats && joiner.stats && host.stats.maxReach < 6 && joiner.stats.maxReach < 6);
    }
    check('no page error or wasm error', (host.errors || []).length === 0 && (joiner.errors || []).length === 0);
  } finally {
    await srv.close();
    relay.kill();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'AVIAN_WIRE_PASS ' + results.length + '\n' : 'AVIAN_WIRE_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('AVIAN_WIRE_FAIL ' + (e.stack || e) + '\n'); process.exit(1); });
