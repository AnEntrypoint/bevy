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
const relayPort = Number(process.env.RELAY_PORT || 8133);
const ticks = Number(process.env.AVIAN_TICKS || 1280);
const bodies = Number(process.env.AVIAN_BODIES || 48);
const mode = process.env.AVIAN_MODE || 'scene';
const MODES = {
  scene: { page: '/web/avian/index.html', roles: ['host', 'joiner'] },
  oscraft: { page: '/web/avian/oscraft.html', roles: ['host', 'joiner'] },
  s2: { page: '/web/avian/s2.html', roles: ['host', 'client1', 'client2'] },
};
const { page, roles } = MODES[mode];
const recordedFinalHash = process.env.MOBA_FINAL_HASH || '5c181427d884ccc3';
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

const pageCode = (urls) => [
  "const roles = " + JSON.stringify(roles) + ";",
  "const urls = " + JSON.stringify(urls) + ";",
  "const pages = {};",
  "const owner = context.browser();",
  "pages[roles[0]] = await context.newPage();",
  "await pages[roles[0]].goto(urls[roles[0]], { waitUntil: 'commit', timeout: 60000 });",
  "await pages[roles[0]].waitForFunction(() => window.__avian && window.__avian.phase === 'waiting', null, { timeout: 120000, polling: 500 });",
  "for (const role of roles.slice(1)) {",
  "  const ownContext = owner ? await owner.newContext() : context;",
  "  pages[role] = await ownContext.newPage();",
  "  await pages[role].goto(urls[role], { waitUntil: 'commit', timeout: 60000 });",
  "}",
  "await Promise.all(roles.map((role) => pages[role].waitForFunction(() => window.__avian && ['done', 'failed'].includes(window.__avian.phase), null, { timeout: " + waitMs + ", polling: 1000 }).catch(() => null)));",
  "const summarize = (s) => ({ role: s.role, phase: s.phase, ticks: s.ticks, mismatches: s.mismatches, errors: s.errors, stats: s.stats, hashCount: s.hashes.length, events: s.events.slice(-12), ordersSent: s.ordersSent, ordersReceived: s.ordersReceived });",
  "const raw = {};",
  "for (const role of roles) raw[role] = await pages[role].evaluate(() => window.__avian);",
  "const rtc = {};",
  "for (const role of roles) rtc[role] = await pages[role].evaluate(() => (window.__rtc || []).slice(-10));",
  "const first = JSON.stringify(raw[roles[0]].hashes);",
  "const hashesEqual = roles.every((role) => JSON.stringify(raw[role].hashes) === first);",
  "const distinct = new Set(roles.map((role) => pages[role])).size === roles.length;",
  "const states = {};",
  "for (const role of roles) states[role] = summarize(raw[role]);",
  "console.log('AVIAN_RESULT ' + JSON.stringify({ states, hashesEqual, distinct, rtc }));",
].join('\n');

(async () => {
  if (!fs.existsSync(path.join(root, 'web', 'wasm-avian', 'bevy-avian-wasm_bg.wasm'))) throw new Error('web/wasm-avian is missing');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  try {
    await waitPort(relayPort);
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const urls = {};
    for (const role of roles) urls[role] = srv.url + page + '?role=' + role + '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room + '&bodies=' + bodies + '&ticks=' + ticks + '&peers=' + (roles.length - 1);
    const session = await newSession();
    const { stdout } = await execFileAsync(pw, ['-s', session, '--timeout', '1000000', '-e', pageCode(urls)], { encoding: 'utf8', timeout: 1100000, maxBuffer: 64 * 1024 * 1024 });
    const line = stdout.split('\n').find((l) => l.includes('AVIAN_RESULT '));
    if (!line) throw new Error('no AVIAN_RESULT: ' + stdout.slice(0, 400));
    const parsed = JSON.parse(line.slice(line.indexOf('AVIAN_RESULT ') + 'AVIAN_RESULT '.length));
    const all = roles.map((role) => parsed.states[role] || {});
    for (const role of roles) {
      const s = parsed.states[role] || {};
      process.stdout.write(role + ' ' + JSON.stringify({ phase: s.phase, ticks: s.ticks, mismatches: (s.mismatches || []).length, errors: s.errors, stats: s.stats, ordersSent: s.ordersSent, ordersReceived: s.ordersReceived }) + '\n');
      process.stdout.write('events ' + role + ' ' + JSON.stringify(s.events) + '\n');
      process.stdout.write('rtc ' + role + ' ' + JSON.stringify(parsed.rtc[role]) + '\n');
    }
    const [host, second] = all;
    check('the ' + roles.length + ' pages are distinct tabs with roles ' + roles.join(', '), parsed.distinct && roles.every((role, i) => all[i].role === role));
    check('every page finished the run', all.every((s) => s.phase === 'done'));
    check('every page ran ' + ticks + ' ticks', all.every((s) => s.ticks === ticks && s.hashCount === ticks));
    check('every page reports identical hashes every tick', parsed.hashesEqual === true);
    check('no tick mismatch was recorded on any page', all.every((s) => (s.mismatches || []).length === 0));
    if (mode === 'oscraft' || mode === 's2') {
      check('the mirror answered Avian queries every tick on every page', all.every((s) => s.stats && s.stats.queries > 0 && s.stats.queries === host.stats.queries));
      check('Avian query answers agreed with the engine on every page (0 disagreements)', all.every((s) => s.stats && s.stats.disagreements === 0));
      check('every page ends on the same engine hash and query hash', all.every((s) => s.stats && s.stats.engineHash === host.stats.engineHash && s.stats.queryHash === host.stats.queryHash));
    }
    if (mode === 's2') {
      check('the host sent the recorded orders and both clients applied exactly those', host.ordersSent > 0 && all.slice(1).every((s) => s.ordersReceived === host.ordersSent && s.stats.applied === host.stats.applied));
      check('the clients, driven only by the host orders over wireweave, end on the recording\'s final engine hash (' + recordedFinalHash + ')', all.every((s) => s.stats && s.stats.engineHash === recordedFinalHash));
    }
    if (mode === 'scene') {
      check('the joint chain (4 revolute joints) was built', host.stats && host.stats.joints === 4 && second.stats && second.stats.joints === 4);
      check('bodies landed on the ground and touched it (contact pairs, resting bodies, none fell through)', host.stats && host.stats.maxPairs > 0 && host.stats.maxResting > 0 && host.stats.fallen === 0 && second.stats.fallen === 0);
      const expectedInputs = 2 * Math.floor(ticks / 32);
      check('both players\' inputs crossed wireweave and were applied on both pages (' + expectedInputs + ' each)', host.stats && second.stats && host.stats.inputsApplied === expectedInputs && second.stats.inputsApplied === expectedInputs);
      check('the joint chain swung under gravity (its links left their start height)', host.stats && host.stats.minTip < 11.5);
      check('the revolute joints held the chain to its anchor on both pages (reach under 6)', host.stats && second.stats && host.stats.maxReach < 6 && second.stats.maxReach < 6);
    }
    check('no page error or wasm error', all.every((s) => (s.errors || []).length === 0));
  } finally {
    await srv.close();
    relay.kill();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'AVIAN_WIRE_PASS ' + results.length + '\n' : 'AVIAN_WIRE_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('AVIAN_WIRE_FAIL ' + (e.stack || e) + '\n'); process.exit(1); });
