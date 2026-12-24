'use strict';
const fs = require('fs');
const { HEADLESS } = require('./lib/browser-window.cjs');
const net = require('net');
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = require('playwright-core');
const { serve } = require('./static-serve.cjs');

const root = path.join(__dirname, '..');
const relayPort = Number(process.env.RELAY_PORT || 8133);
const ticks = Number(process.env.AVIAN_TICKS || 1280);
const bodies = Number(process.env.AVIAN_BODIES || 48);
const mode = process.env.AVIAN_MODE || 's5';
const MODES = {
  scene: { page: '/web/avian/index.html', roles: ['host', 'joiner'] },
  oscraft: { page: '/web/avian/oscraft.html', roles: ['host', 'joiner'] },
  s2: { page: '/web/avian/s2.html', roles: ['host', 'client1', 'client2'] },
  s5: { page: '/web/avian/s2.html', roles: ['host', ...Array.from({ length: Number(process.env.S5_CLIENTS || 10) }, (_, i) => 'client' + (i + 1))] },
};
const { page, roles } = MODES[mode];
const recordedFinalHash = process.env.MOBA_FINAL_HASH || '5c181427d884ccc3';
const room = 'avian-' + mode + '-' + Date.now();
const waitMs = Number(process.env.AVIAN_WAIT_MS || 900000);
const chromePath = process.env.CHROME_PATH || undefined;
const browserArgs = ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--ignore-gpu-blocklist', '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection', '--disable-features=WebRtcHideLocalIpsWithMdns', '--no-proxy-server'];
const results = [];
const check = (name, cond) => results.push([name, !!cond]);

const waitPort = (port) => new Promise((resolve, reject) => {
  const started = Date.now();
  const tryOnce = () => {
    const socket = net.connect(port, '127.0.0.1', () => { socket.end(); resolve(); });
    socket.on('error', () => (Date.now() - started > 15000 ? reject(new Error('relay did not listen')) : setTimeout(tryOnce, 200)));
  };
  tryOnce();
});

const summarize = (s) => ({
  role: s.role, phase: s.phase, ticks: s.ticks, mismatches: s.mismatches.slice(0, 3), mismatchCount: s.mismatches.length,
  errors: s.errors.slice(0, 2), stats: s.stats, hashCount: s.hashes.length, events: s.events.slice(-4),
  ordersSent: s.ordersSent, ordersReceived: s.ordersReceived, links: s.links || [], announces: s.announces || 0,
});

async function runPages(urls) {
  const hostBrowser = await chromium.launch({ headless: HEADLESS, executablePath: chromePath, args: browserArgs });
  const clientBrowser = await chromium.launch({ headless: HEADLESS, executablePath: chromePath, args: browserArgs });
  const pages = {};
  try {
    const hostContext = await hostBrowser.newContext();
    pages[roles[0]] = await hostContext.newPage();
    await pages[roles[0]].goto(urls[roles[0]], { waitUntil: 'commit', timeout: 60000 });
    await pages[roles[0]].waitForFunction(() => window.__avian && window.__avian.phase === 'waiting', null, { timeout: 120000, polling: 500 });
    for (const role of roles.slice(1)) {
      const clientContext = await clientBrowser.newContext();
      pages[role] = await clientContext.newPage();
      await pages[role].goto(urls[role], { waitUntil: 'commit', timeout: 60000 });
    }
    await Promise.all(roles.map((role) => pages[role].waitForFunction(() => window.__avian && ['done', 'failed'].includes(window.__avian.phase), null, { timeout: waitMs, polling: 1000 }).catch(() => null)));
    const raw = {};
    const rtc = {};
    for (const role of roles) {
      raw[role] = await pages[role].evaluate(() => window.__avian).catch((e) => ({ role, phase: 'unreadable', error: String(e).slice(0, 200), hashes: [], mismatches: [], errors: [], events: [], stats: null, ticks: 0, ordersSent: 0, ordersReceived: 0 }));
      rtc[role] = await pages[role].evaluate(() => (window.__rtc || []).slice(-4)).catch(() => []);
    }
    return { raw, rtc, pages };
  } finally {
    await hostBrowser.close();
    await clientBrowser.close();
  }
}

(async () => {
  if (!fs.existsSync(path.join(root, 'web', 'wasm-avian', 'bevy-avian-wasm_bg.wasm'))) throw new Error('web/wasm-avian is missing; run scripts/rts-wasm-avian-build.sh');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  let parsed = null;
  try {
    await waitPort(relayPort);
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const urls = {};
    for (const role of roles) urls[role] = srv.url + page + '?role=' + role + '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room + '&bodies=' + bodies + '&ticks=' + ticks + '&peers=' + (roles.length - 1);
    const { raw, rtc } = await runPages(urls);
    const hashesFirst = JSON.stringify(raw[roles[0]].hashes);
    parsed = { hashesEqual: roles.every((role) => JSON.stringify(raw[role].hashes) === hashesFirst), distinct: new Set(roles).size === roles.length, states: {}, rtc };
    for (const role of roles) parsed.states[role] = summarize(raw[role]);
    const all = roles.map((role) => parsed.states[role]);
    for (const role of roles) {
      const s = parsed.states[role];
      process.stdout.write(role + ' ' + JSON.stringify({ phase: s.phase, ticks: s.ticks, mismatches: s.mismatchCount, errors: s.errors, stats: s.stats, ordersSent: s.ordersSent, ordersReceived: s.ordersReceived }) + '\n');
      process.stdout.write('links ' + role + ' ' + JSON.stringify(s.links) + '\n');
      if (s.phase !== 'done') process.stdout.write('events ' + role + ' ' + JSON.stringify(s.events) + '\n');
    }
    const [host, second] = all;
    check('the ' + roles.length + ' pages are distinct tabs with roles ' + roles.join(', '), parsed.distinct && roles.every((role, i) => all[i].role === role));
    check('every page finished the run', all.every((s) => s.phase === 'done'));
    check('every page ran ' + ticks + ' ticks', all.every((s) => s.ticks === ticks && s.hashCount === ticks));
    check('every page reports identical hashes every tick', parsed.hashesEqual === true);
    check('no tick mismatch was recorded on any page', all.every((s) => s.mismatchCount === 0));
    if (mode === 'oscraft' || mode === 's2' || mode === 's5') {
      check('the mirror answered Avian queries every tick on every page', all.every((s) => s.stats && s.stats.queries > 0 && s.stats.queries === host.stats.queries));
      check('Avian query answers agreed with the engine on every page (0 disagreements)', all.every((s) => s.stats && s.stats.disagreements === 0));
      check('every page ends on the same engine hash and query hash', all.every((s) => s.stats && s.stats.engineHash === host.stats.engineHash && s.stats.queryHash === host.stats.queryHash));
    }
    if (mode === 's5') {
      const tick = (host.stats && host.stats.hostTick) || {};
      process.stdout.write('S5 clients ' + (roles.length - 1) + ' host tick mean ' + tick.mean + ' ms p99 ' + tick.p99 + ' ms max ' + tick.max + ' ms (warm-up ticks ' + tick.warmupTicks + ' excluded), ' + (host.stats && host.stats.bytesPerClientPerSecond) + ' bytes per client per second\n');
      check('host tick mean within the 31 ms budget', tick.mean <= 31);
      check('host tick p99 within the 62.5 ms tick', tick.p99 <= 62.5);
      process.stdout.write('recorded, not gated: host tick max ' + tick.max + ' ms at tick ' + tick.maxAt + '\n');
      check('bytes per client per second within the 20,480 budget', host.stats && host.stats.bytesPerClientPerSecond <= 20480);
    }
    if (mode === 's2' || mode === 's5') {
      check('the host sent the recorded orders and both clients applied exactly those', host.ordersSent > 0 && all.slice(1).every((s) => s.ordersReceived === host.ordersSent && s.stats.applied === host.stats.applied));
      check("the clients, driven only by the host orders over wireweave, end on the recording's final engine hash (" + recordedFinalHash + ')', all.every((s) => s.stats && s.stats.engineHash === recordedFinalHash));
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
