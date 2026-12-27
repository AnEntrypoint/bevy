'use strict';
const path = require('path');
const { spawn } = require('child_process');
const fs = require('fs');
const net = require('net');
const os = require('os');
const { chromium } = require('playwright-core');
const { serve } = require('./static-serve.cjs');
const { CHROMIUM, HEADLESS_ARGS } = require('./lib/browser-window.cjs');

const web = path.join(__dirname, '..', 'web');
const out = process.argv[2] || path.join(__dirname, '..', 'target', 'direct-witness');
const cases = (process.argv[3] || 'direct,relayed,no-relay').split(',');
const UDP_BLOCKED = { webrtc: { ip_handling_policy: 'disable_non_proxied_udp' } };
const TURN_PORT = Number(process.env.TURN_PORT || 3479);
const TURN_WORD = 'witness';
const SETTLE_MS = 20000;
const RELAYED_WITHIN_MS = 300000;

const PAGE = `<!doctype html><meta charset="utf-8"><title>direct witness</title><body style="background:#06090f;margin:0;height:100vh">
<script src="vendor/nostr-tools/nostr.bundle.js"></script>
<script type="module">
import { WireweaveTransport } from './shell/net.mjs';
let transport = null;
let received = 0;
window.begin = async ({ room, name }) => {
  transport = new WireweaveTransport({ room, namespace: 'direct-witness', displayName: name });
  await transport.connect();
  setInterval(() => {
    transport.sendAll(new Uint8Array([1]));
    for (let id = 1; id <= transport.numbers.size; id += 1) transport.sendUnreliable(id, new Uint8Array([2]));
    received += transport.drain().length;
    transport.takeChanges();
  }, 250);
};
window.read = async () => {
  const pairs = [];
  for (const { pc } of transport.session.peers.values()) {
    const stats = [...(await pc.getStats()).values()];
    const chosen = stats.find((each) => each.type === 'transport')?.selectedCandidatePairId;
    const pair = stats.find((each) => each.id === chosen);
    const of = (id) => stats.find((each) => each.id === id);
    if (pair) pairs.push({ local: of(pair.localCandidateId)?.candidateType, remote: of(pair.remoteCandidateId)?.candidateType, protocol: of(pair.localCandidateId)?.protocol });
  }
  return {
    paths: transport.session.peerPaths().map(({ path, why }) => ({ path, why })),
    pairs,
    peers: transport.peerKeys.size,
    received,
    warning: document.getElementById('path-warning')?.textContent ?? null,
    quiet: document.getElementById('path-forwarded')?.textContent ?? null,
  };
};
window.ready = true;
</script>`;

const results = [];
const check = (name, passed) => {
  results.push(passed);
  console.log((passed ? 'PASS ' : 'FAIL ') + name);
};
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const ownAddress = () => Object.values(os.networkInterfaces()).flat().find((each) => each.family === 'IPv4' && !each.internal)?.address;

async function startTurn() {
  const address = ownAddress();
  const child = spawn(process.env.TURNSERVER || 'turnserver', ['-n', '--listening-ip', address, '--relay-ip', address, '--listening-port', String(TURN_PORT), '--lt-cred-mech', '--user', TURN_WORD + ':' + TURN_WORD, '--realm', TURN_WORD, '--no-tls', '--no-cli', '--log-file', 'stdout', '--pidfile', path.join(os.tmpdir(), 'direct-witness-turn.pid'), '--userdb', path.join(os.tmpdir(), 'direct-witness-turn.db')], { stdio: 'ignore' });
  const failed = new Promise((_, reject) => child.once('error', reject));
  const listening = async () => {
    for (let tries = 0; tries < 100; tries += 1) {
      const up = await new Promise((done) => {
        const socket = net.connect(TURN_PORT, address, () => { socket.destroy(); done(true); });
        socket.on('error', () => done(false));
      });
      if (up) return;
      await sleep(200);
    }
    throw new Error('turnserver did not listen');
  };
  await Promise.race([listening(), failed]);
  const query = new URLSearchParams({ turnserver: 'turn:' + address + ':' + TURN_PORT + '?transport=tcp', turnuser: TURN_WORD, turnpass: TURN_WORD });
  return { query: '?' + query, stop: () => child.kill() };
}

async function pair(origin, label, { blocked, query = '' }, judge) {
  const room = 'direct-witness-' + label + '-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
  const browsers = [];
  try {
    const pages = [];
    for (const [name, preferences] of [['a', null], ['b', blocked ? UDP_BLOCKED : null]]) {
      const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'direct-witness-'));
      fs.mkdirSync(path.join(profile, 'Default'));
      if (preferences) fs.writeFileSync(path.join(profile, 'Default', 'Preferences'), JSON.stringify(preferences));
      const browser = await chromium.launchPersistentContext(profile, { executablePath: CHROMIUM, headless: false, args: HEADLESS_ARGS, viewport: { width: 900, height: 420 } });
      browsers.push({ browser, profile });
      const page = await browser.newPage();
      page.on('console', (message) => { if (/TURN|direct|relay/i.test(message.text())) console.log('[' + label + ' ' + name + '] ' + message.text()); });
      page.on('pageerror', (error) => console.log('[' + label + ' ' + name + ' error] ' + error.message));
      await page.goto(origin + '/witness.html' + query);
      await page.waitForFunction(() => window.ready, null, { timeout: 30000 });
      pages.push(page);
    }
    const began = Date.now();
    await Promise.all(pages.map((page, at) => page.evaluate((options) => window.begin(options), { room, name: ['a', 'b'][at] })));
    const read = () => Promise.all(pages.map((page) => page.evaluate(() => window.read())));
    await judge({ read, began, pages });
    for (const [at, page] of pages.entries()) await page.screenshot({ path: path.join(out, label + '-' + ['a', 'b'][at] + '.png') });
    console.log('STATE ' + label + ' ' + JSON.stringify(await read()));
  } finally {
    for (const { browser, profile } of browsers) {
      await browser.close();
      fs.rmSync(profile, { recursive: true, force: true });
    }
  }
}

async function until(read, done, limitMs) {
  const deadline = Date.now() + limitMs;
  for (;;) {
    const state = await read();
    if (done(state)) return true;
    if (Date.now() >= deadline) return false;
    await sleep(1000);
  }
}

const RUNS = {
  direct: (origin) => pair(origin, 'direct', { blocked: false }, async ({ read, began }) => {
    const met = await until(read, (both) => both.every((each) => each.peers === 1 && each.paths[0]?.path === 'direct' && each.received > 0), 90000);
    check('two browsers over public relays connect directly (' + (Date.now() - began) / 1000 + ' s)', met);
    await sleep(SETTLE_MS);
    const both = await read();
    check('the selected candidate pairs are not relayed', both.every((each) => each.pairs.length === 1 && ![each.pairs[0].local, each.pairs[0].remote].includes('relay')));
    check('no warning is shown', both.every((each) => each.warning === null && each.quiet === null));
  }),
  relayed: async (origin) => {
    const relay = await startTurn();
    try {
      await pair(origin, 'relayed', { blocked: true, query: relay.query }, async ({ read, began }) => {
        const met = await until(read, (both) => both.every((each) => each.paths[0]?.path === 'turn' && each.received > 0), RELAYED_WITHIN_MS);
        check('with UDP blocked on one side the pair ends on TURN (' + (Date.now() - began) / 1000 + ' s)', met);
        const both = await read();
        check('both pages show the large TURN warning with why direct failed', both.every((each) => /WARNING: no direct connection[^]*TURN relay[^]*Why: /.test(each.warning ?? '')));
      });
    } finally {
      relay.stop();
    }
  },
  'no-relay': (origin) => pair(origin, 'no-relay', { blocked: true }, async ({ read, began }) => {
    const met = await until(read, (both) => both.every((each) => each.warning !== null), RELAYED_WITHIN_MS);
    check('with UDP blocked and no TURN server both pages warn (' + (Date.now() - began) / 1000 + ' s)', met);
    const both = await read();
    check('the warning says why no connection could be made', both.every((each) => /cannot connect[^]*no other player could pass the traffic on[^]*Why: /.test(each.warning ?? '')));
  }),
};

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const site = await serve(web, { swapped: new Map([['/witness.html', Buffer.from(PAGE)]]) });
  try {
    for (const each of cases) await RUNS[each](site.url);
  } finally {
    await site.close();
  }
  const failed = results.filter((passed) => !passed).length;
  console.log('DIRECT-WITNESS ' + (failed ? 'FAIL ' + failed : 'PASS') + ' of ' + results.length);
  process.exit(failed ? 1 : 0);
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
