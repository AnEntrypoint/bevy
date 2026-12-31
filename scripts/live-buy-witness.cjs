'use strict';
const fs = require('fs');
const { HEADLESS } = require('./lib/browser-window.cjs');
const net = require('net');
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core'); } })();
const { serve } = require('./static-serve.cjs');
const { SOFTWARE_ARGS, rendererOf, missingBuildFiles, withRenderer, watchPage, readRenderer, rendererFault } = require('./lib/game-renderer.cjs');

const root = path.join(__dirname, '..');
const expect = (process.env.EXPECT_GPU || '').toLowerCase();
const vendor = { amd: /amd|radeon/i, nvidia: /nvidia/i }[expect];
const gpuArgs = process.env.WITNESS_GPU === 'software' ? SOFTWARE_ARGS : ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'];
const renderers = { host: rendererOf('GAME_RENDERER', 'webgpu') };
renderers.joiner = rendererOf('GAME_JOINER_RENDERER', renderers.host);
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
const BUY_TICKS = 480;
const REBUY_TICKS = 160;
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
const watchGold = (page) => page.evaluate(() => {
  const gold = () => Number(/(?:^|;)gold=(-?\d+)/.exec(document.body.dataset.status || '')?.[1] ?? NaN);
  const seen = { last: gold(), fall: 0 };
  window.__goldSeen = seen;
  new MutationObserver(() => {
    const now = gold();
    seen.fall = Math.max(seen.fall, seen.last - now || 0);
    seen.last = now;
  }).observe(document.body, { attributes: true, attributeFilter: ['data-status'] });
});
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
  const missing = missingBuildFiles(path.join(root, 'web', 'game'), Object.values(renderers));
  if (missing.length) throw new Error('web/game lacks ' + missing.join(', ') + '; run scripts/game-wasm-build.sh first');
  const relay = spawn(process.execPath, [path.join(root, 'scripts', 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const srv = await serve(root);
  let browser;
  const before = {};
  const after = {};
  try {
    await waitPort(relayPort);
    browser = await chromium.launch({
      executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium',
      headless: HEADLESS,
      env: { ...process.env },
      args: ['--no-proxy-server', '--no-sandbox', ...gpuArgs, '--disable-features=WebRtcHideLocalIpsWithMdns', ],
    });
    const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
    await watchPage(context);
    const warmPage = await context.newPage();
    await warmPage.goto(srv.url + '/web/gpu-probe.html', { waitUntil: 'load', timeout: 60000 });
    await warmPage.evaluate(async () => { const a = navigator.gpu && (await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' })); return !!a; }).catch(() => false);
    await warmPage.close();
    const relayUrl = 'ws://127.0.0.1:' + relayPort;
    const hiddenSim = process.env.WITNESS_HIDE === '1' ? '&hidden-sim=1' : '';
    const pageUrl = (role) => withRenderer(srv.url + '/web/game/net.html?role=' + role + '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room + hiddenSim, renderers[role]);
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
    if (expect) check('both pages ran on the expected GPU (' + expect + ')', vendor && hostAdapter && joinerAdapter && vendor.test(JSON.stringify(hostAdapter)) && vendor.test(JSON.stringify(joinerAdapter)));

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
    const invTotal = (text) => Object.values(inventory(text)).reduce((sum, count) => sum + count, 0);
    for (const name of Object.keys(pages)) {
      const page = pages[name];
      const base = point(before[name].base);
      check(name + ' knows its base', !!base);
      if (!base) continue;
      await page.evaluate((target) => { document.body.dataset.walkTo = target; }, base.join(','));
      const priced = await waitFor(name + ' has an affordable item in shop reach', 120000, async () => {
        const s = parseStatus(await readStatus(page));
        const affordable = shopItems(s.shop).filter((item) => Number(s.gold) >= item.cost).sort((a, b) => b.cost - a.cost);
        return affordable.length ? { status: s, item: affordable[0] } : null;
      });
      check(name + ' had an affordable item in shop reach', !!priced);
      if (!priced) continue;
      const goldBefore = Number(priced.status.gold);
      const totalBefore = invTotal(priced.status.inv);
      const holdAt = point(priced.status.pos);
      if (holdAt) await page.evaluate((target) => { document.body.dataset.walkTo = target; }, holdAt.join(','));
      await watchGold(page);
      let done = null;
      let attempts = 0;
      let chosen = priced.item;
      for (let tick = 0; tick < BUY_TICKS && !done; tick++) {
        const s = parseStatus(await readStatus(page));
        if (invTotal(s.inv) > totalBefore) { done = s; break; }
        if (tick % REBUY_TICKS === 0) {
          const affordable = shopItems(s.shop).filter((item) => Number(s.gold) >= item.cost).sort((a, b) => b.cost - a.cost);
          if (affordable.length) {
            attempts += 1;
            chosen = affordable[0];
            await page.evaluate(([index, tag]) => { document.body.dataset.buyItem = index + ':' + tag; }, [chosen.index, attempts]);
          }
        }
        await new Promise((r) => setTimeout(r, 250));
      }
      if (!done) note(name + ' BUY_GAVE_UP status ' + JSON.stringify(parseStatus(await readStatus(page))).slice(0, 700));
      check(name + ' had an item in shop reach on each buy attempt', attempts > 0);
      const finalStatus = parseStatus(await readStatus(page));
      const goldFall = await page.evaluate(() => window.__goldSeen.fall);
      bought[name] = { item: chosen, buyAttempts: attempts, goldBefore, goldFall, goldAfter: Number(finalStatus.gold), totalBefore, totalAfter: invTotal(finalStatus.inv), store: finalStatus.store };
      check(name + ' bought item ' + chosen.index + ' and it is in the hero inventory', !!done);
      check(name + ' paid for it (its gold fell by ' + goldFall + ' at once, the item costs ' + chosen.cost + ')', !!done && goldFall > chosen.cost / 2 && goldFall <= chosen.cost * attempts);
    }
    note('BOUGHT ' + JSON.stringify(bought));
    for (const [name, wanted] of Object.entries(renderers)) {
      let fault = rendererFault(await readRenderer(pages[name]), wanted);
      for (const until = Date.now() + 60000; fault && Date.now() < until;) {
        await new Promise((r) => setTimeout(r, 500));
        fault = rendererFault(await readRenderer(pages[name]), wanted);
      }
      check(name + ' draws with ' + wanted + (fault ? ': ' + fault : ''), !fault);
    }
    check('no page error on either page', hostErrors.length === 0 && joinerErrors.length === 0);
    if (hostErrors.length || joinerErrors.length) note('pageerrors ' + JSON.stringify({ host: hostErrors.slice(0, 4), joiner: joinerErrors.slice(0, 4) }));
  } catch (e) {
    check('the witness ran to the end (' + String(e).slice(0, 200) + ')', false);
  } finally {
    if (browser) await Promise.race([browser.close().catch(() => {}), new Promise((r) => setTimeout(r, 15000))]);
    await Promise.race([srv.close().catch(() => {}), new Promise((r) => setTimeout(r, 5000))]);
    relay.kill();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) note((ok ? 'PASS ' : 'FAIL ') + name);
  note(failed.length === 0 ? 'LIVE_BUY_PASS ' + results.length : 'LIVE_BUY_FAIL ' + failed.length);
  process.exit(failed.length === 0 ? 0 : 1);
})();
