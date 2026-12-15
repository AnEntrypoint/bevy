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
const gpuArgs = ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'];
const relayPort = Number(process.env.RELAY_PORT || 8141);
const room = 'buy-' + Date.now();
const TILE = 65536;
const REACH_TILES = 1.5;
const POLL_MS = 500;
const results = [];
const check = (name, cond) => results.push([name, !!cond]);
const note = (text) => process.stdout.write(text + '\n');

const parseStatus = (text) => Object.fromEntries((text || '').split(';').filter(Boolean).map((part) => { const at = part.indexOf('='); return [part.slice(0, at), part.slice(at + 1)]; }));
const point = (text) => { if (!text || text === 'none') return null; const [x, y] = text.split(',').map(Number); return [x, y]; };
const inventory = (text) => Object.fromEntries((text || '').split(',').filter(Boolean).map((part) => part.split(':').map(Number)));
const NO_BUY = 4;
const shopItems = (text) => (text || '').split(',').filter(Boolean).map((part) => part.split(':').map(Number)).map(([index, cost, flags, stockMax, stockInitial]) => ({ index, cost, flags, stockMax, stockInitial })).filter((item) => (item.flags & NO_BUY) === 0 && (item.stockMax === 0 || item.stockInitial > 0));
const within = (pos, base) => Math.hypot(pos[0] - base[0], pos[1] - base[1]) / TILE <= REACH_TILES;

const waitPort = (port) => new Promise((resolve, reject) => {
  const started = Date.now();
  const tryOnce = () => {
    const socket = net.connect(port, '127.0.0.1', () => { socket.end(); resolve(); });
    socket.on('error', () => { if (Date.now() - started > 15000) reject(new Error('relay did not listen')); else setTimeout(tryOnce, 200); });
  };
  tryOnce();
});

const readStatus = (page) => page.evaluate(() => document.body.dataset.status || '');
const waitFor = async (label, timeoutMs, fn) => {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await fn();
    if (value) return value;
    await new Promise((r) => setTimeout(r, POLL_MS));
  }
  note('TIMEOUT ' + label);
  return null;
};

(async () => {
  if (!fs.existsSync(path.join(root, 'web', 'game', 'bevy-game-wasm_bg.wasm'))) throw new Error('web/game wasm is missing; run scripts/game-wasm-build.sh first');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  let browser;
  const before = {};
  const after = {};
  try {
    await waitPort(relayPort);
    browser = await chromium.launch({
      executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium',
      headless: process.env.WITNESS_HEADFUL !== '1',
      env: { ...process.env },
      args: ['--no-proxy-server', '--no-sandbox', ...gpuArgs, '--disable-features=WebRtcHideLocalIpsWithMdns', ],
    });
    const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const hiddenSim = process.env.WITNESS_HIDE === '1' ? '&hidden-sim=1' : '';
    const pageUrl = (role) => srv.url + '/web/game/net.html?role=' + role + '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room + hiddenSim;
    const hostErrors = [];
    const joinerErrors = [];
    const host = await context.newPage();
    host.on('pageerror', (e) => hostErrors.push(e.message));
    await host.goto(pageUrl('host'), { waitUntil: 'load', timeout: 120000 });
    const joiner = await context.newPage();
    joiner.on('pageerror', (e) => joinerErrors.push(e.message));
    await joiner.goto(pageUrl('joiner'), { waitUntil: 'load', timeout: 120000 });

    await new Promise((r) => setTimeout(r, 1500));
    note('visibility host ' + (await host.evaluate(() => document.visibilityState)) + ' joiner ' + (await joiner.evaluate(() => document.visibilityState)));
    const hostReady = await host.waitForFunction(() => document.body.dataset.lobbySeats !== undefined, null, { timeout: 240000, polling: 500 }).then(() => true, () => false);
    check('the host page started the networked game', hostReady);
    const joinerReady = await joiner.waitForFunction(() => document.body.dataset.lobbySeats !== undefined, null, { timeout: 240000, polling: 500 }).then(() => true, () => false);
    check('the joiner page started the networked game', joinerReady);

    const adapter = async (page) => page.evaluate(async () => { const a = navigator.gpu && (await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' })); return a && a.info ? { vendor: a.info.vendor || '', architecture: a.info.architecture || '', device: a.info.device || '' } : null; }).catch(() => null);
    const hostAdapter = await adapter(host);
    const joinerAdapter = await adapter(joiner);
    note('adapters ' + JSON.stringify({ host: hostAdapter, joiner: joinerAdapter }));
    check('both pages ran on the expected GPU (' + (expect || 'unset') + ')', vendor && hostAdapter && joinerAdapter && vendor.test(JSON.stringify(hostAdapter)) && vendor.test(JSON.stringify(joinerAdapter)));

    const traceEvents = [];
    let traceSession = null;
    if (process.env.WITNESS_TRACE === '1') {
      traceSession = await context.newCDPSession(host);
      traceSession.on('Tracing.dataCollected', (event) => { for (const item of event.value) traceEvents.push(item); });
      await traceSession.send('Tracing.start', { transferMode: 'ReportEvents', categories: 'devtools.timeline,disabled-by-default-devtools.timeline,v8.execute,gpu,blink.user_timing,toplevel' });
    }
    let seated = null;
    for (let attempt = 0; attempt < 8 && !seated; attempt++) {
      note('claim: sending from joiner');
    await joiner.evaluate(() => window.__game.lobbyAction(0, 1));
    note('claim: sent from joiner');
      seated = await waitFor('the joiner takes seat 1 (attempt ' + (attempt + 1) + ')', 12000, async () => (await host.evaluate(() => document.body.dataset.lobbySeats || '')).charAt(1) === 'H');
    }
    if (!seated) note('game stats host ' + JSON.stringify(await host.evaluate(() => { const g = window.__game || {}; return { sent: g.sent, received: g.received, peers: g.peers, errors: (g.errors || []).slice(-3), events: (g.events || []).slice(-6) }; })) + ' joiner ' + JSON.stringify(await joiner.evaluate(() => { const g = window.__game || {}; return { sent: g.sent, received: g.received, peers: g.peers, errors: (g.errors || []).slice(-3), events: (g.events || []).slice(-6) }; })));
    if (!seated) {
      for (const [label, page] of [['host', host], ['joiner', joiner]]) {
        note(label + ' animation frames in 1s ' + (await page.evaluate(() => new Promise((resolve) => { let n = 0; const start = performance.now(); const tick = () => { n += 1; if (performance.now() - start < 1000) requestAnimationFrame(tick); else resolve(n); }; requestAnimationFrame(tick); }))) + ' visible ' + (await page.evaluate(() => document.visibilityState)));
      }
    }
    if (!seated && traceSession) {
      const tracePath = process.env.WITNESS_TRACE_OUT || '/workspace/tmp/bevy/next/traces/stall-' + Date.now() + '.json';
      await traceSession.send('Tracing.end');
      await new Promise((r) => setTimeout(r, 3000));
      require('fs').mkdirSync(require('path').dirname(tracePath), { recursive: true });
      require('fs').writeFileSync(tracePath, JSON.stringify({ traceEvents }));
      note('TRACE_WRITTEN ' + tracePath + ' events ' + traceEvents.length);
    }
    if (!seated) note('host seats ' + (await host.evaluate(() => document.body.dataset.lobbySeats || 'unset')) + ' joiner seats ' + (await joiner.evaluate(() => document.body.dataset.lobbySeats || 'unset')) + ' joiner events ' + (await joiner.evaluate(() => JSON.stringify((window.__game && window.__game.events || []).slice(-6)))));
    check('the joiner claimed seat 1 and the host shows it', !!seated);

    await host.evaluate(() => window.__game.lobbyAction(4, 0));
    const started = await waitFor('the match starts', 120000, async () => (await host.evaluate(() => document.body.dataset.lobbyStarted)) === '1' && (await joiner.evaluate(() => document.body.dataset.lobbyStarted)) === '1');
    check('the host started the match and both pages report it', !!started);

    const pages = { host, joiner };
    const seats = { host: 0, joiner: 1 };
    for (const name of Object.keys(pages)) {
      const page = pages[name];
      const heroed = await waitFor(name + ' drafts a hero', 180000, async () => { const s = parseStatus(await readStatus(page)); return s.hero && s.hero !== 'none' ? s : null; });
      check(name + ' has a drafted hero', !!heroed);
      before[name] = heroed ? { ...parseStatus(await readStatus(page)) } : {};
    }

    const bought = {};
    for (const name of Object.keys(pages)) {
      const page = pages[name];
      const base = point(before[name].base);
      check(name + ' knows its base', !!base);
      if (!base) continue;
      const priced = await waitFor(name + ' has gold for the cheapest shop item', 240000, async () => {
        const s = parseStatus(await readStatus(page));
        const items = shopItems(s.shop).sort((a, b) => a.cost - b.cost);
        return items.length && Number(s.gold) >= items[0].cost ? { status: s, item: items[0] } : null;
      });
      check(name + ' had gold for the cheapest shop item', !!priced);
      if (!priced) continue;
      const kind = priced.item.index + 1;
      const goldBefore = Number(priced.status.gold);
      const invBefore = inventory(priced.status.inv);
      await page.evaluate((target) => { document.body.dataset.walkTo = target; }, base.join(','));
      const arrived = await waitFor(name + ' reaches base before the hold', 120000, async () => { const s = parseStatus(await readStatus(page)); const pos = point(s.pos); return pos && within(pos, base) ? pos : null; });
      if (arrived) await page.evaluate((target) => { document.body.dataset.walkTo = target; }, arrived.join(','));
      let done = null;
      let attempts = 0;
      let reached = false;
      for (let tick = 0; tick < 240 && !done; tick++) {
        const s = parseStatus(await readStatus(page));
        if (inventory(s.inv)[kind] > (invBefore[kind] || 0)) { done = s; break; }
        const pos = point(s.pos);
        if (point(s.base) && s.shop && s.shop.length > 0) reached = true;
        if (tick % 8 === 0) {
          attempts += 1;
          await page.evaluate(([index, tag]) => { document.body.dataset.buyItem = index + ':' + tag; }, [priced.item.index, attempts]);
        }
        await new Promise((r) => setTimeout(r, 250));
      }
      check(name + ' walked the hero into shop reach of base', reached);
      const finalStatus = parseStatus(await readStatus(page));
      bought[name] = { item: priced.item, buyAttempts: attempts, goldBefore, goldAfter: Number(finalStatus.gold), invBefore, invAfter: inventory(finalStatus.inv), store: finalStatus.store };
      check(name + ' bought item ' + priced.item.index + ' and it is in the hero inventory (kind ' + kind + ')', !!done);
      check(name + ' paid for it (gold fell over the purchase window)', !!done && bought[name].goldAfter < goldBefore);
    }
    note('BOUGHT ' + JSON.stringify(bought));
    check('no page error on either page', hostErrors.length === 0 && joinerErrors.length === 0);
    if (hostErrors.length || joinerErrors.length) note('pageerrors ' + JSON.stringify({ host: hostErrors.slice(0, 4), joiner: joinerErrors.slice(0, 4) }));
  } catch (e) {
    check('the witness ran to the end (' + String(e).slice(0, 200) + ')', false);
  } finally {
    if (browser) await browser.close();
    await srv.close();
    relay.kill();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) note((ok ? 'PASS ' : 'FAIL ') + name);
  note(failed.length === 0 ? 'LIVE_BUY_PASS ' + results.length : 'LIVE_BUY_FAIL ' + failed.length);
  process.exit(failed.length === 0 ? 0 : 1);
})();
