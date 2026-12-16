'use strict';
const path = require('path');
const { spawn, execFileSync } = require('child_process');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT); } })();
const { serve } = require('./static-serve.cjs');

const relayPort = Number(process.env.RELAY_PORT || 9988);
const holdMs = Number(process.env.HIDDEN_HOLD_MS || 30000);
const log = (s) => process.stdout.write(s + '\n');
const xdo = (args) => execFileSync('xdotool', args, { encoding: 'utf8', timeout: 10000, env: process.env }).trim();
const xmap = (id) => { try { return execFileSync('xwininfo', ['-id', id], { encoding: 'utf8', timeout: 10000, env: process.env }).split('\n').find((l) => l.includes('Map State')) || ''; } catch (e) { return String(e.message).slice(0, 120); } };
const wmctrlLines = () => { try { return execFileSync('wmctrl', ['-lx'], { encoding: 'utf8', timeout: 10000, env: process.env }).trim().split('\n'); } catch { return []; } };
const focusedName = () => { try { return xdo(['getwindowfocus', 'getwindowname']); } catch (e) { return 'none'; } };
const switchTab = async (wid, key, title) => {
  for (let attempt = 0; attempt < 5; attempt++) {
    xdo(['windowactivate', '--sync', wid]);
    await new Promise((r) => setTimeout(r, 500));
    xdo(['windowfocus', '--sync', wid]);
    await new Promise((r) => setTimeout(r, 500));
    const focus = focusedName();
    xdo(['key', key]);
    await new Promise((r) => setTimeout(r, 2000));
    const seen = wmctrlLines().some((l) => l.includes(title));
    log('SWITCH ' + JSON.stringify({ key, title, attempt, focus, seen, chromiumWindows: wmctrlLines().filter((l) => l.includes('Chromium')).map((l) => l.split(/\s+/).slice(0, 2).join(' ')) }));
    if (seen) return true;
  }
  return false;
};
const activateTab = async (page, title) => {
  for (let attempt = 0; attempt < 3; attempt++) {
    await page.bringToFront();
    await new Promise((r) => setTimeout(r, 2000));
    if (wmctrlLines().some((l) => l.includes(title))) return true;
  }
  return false;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function launch(raw = false) {
  const executablePath = process.env.CHROMIUM || '/data/cache/bin/chromium';
  if (raw) return chromium.launch({ executablePath, headless: false, ignoreDefaultArgs: true, args: ['--no-sandbox'] });
  return chromium.launch({
    executablePath,
    headless: false,
    ignoreDefaultArgs: ['--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding', '--disable-background-timer-throttling'],
    args: ['--no-proxy-server', '--no-sandbox', '--enable-features=CalculateNativeWinOcclusion'],
  });
}

async function connect(host, joiner) {
  for (let t = 0; t < 60; t++) {
    await sleep(2000);
    const h = await host.evaluate(() => window.__game ? window.__game.peers : null);
    const j = await joiner.evaluate(() => window.__game ? window.__game.peers : null);
    if (h > 0 && j > 0) return true;
  }
  return false;
}

const visibility = (page) => page.evaluate(() => ({ visibility: document.visibilityState, peers: window.__game ? window.__game.peers : null }));
const pumps = (page) => page.evaluate(() => (window.__game ? window.__game.pumps : null));
const pumpRate = async (page, ms = 3000) => { const a = await pumps(page); await sleep(ms); const b = await pumps(page); return ((b - a) * 1000) / ms; };
const rafFrames = (page, ms = 3000) => page.evaluate((duration) => new Promise((resolve) => { let frames = 0; const start = performance.now(); const tick = () => { frames += 1; if (performance.now() - start < duration) requestAnimationFrame(tick); else resolve(frames); }; requestAnimationFrame(tick); }), ms);

async function minimizeTrial(srv, relayUrl, token) {
  const browser = await launch();
  try {
    const context = await browser.newContext();
    const host = await context.newPage();
    const joiner = await (await browser.newContext()).newPage();
    const q = '&relay=' + encodeURIComponent(relayUrl) + '&room=min-' + token;
    await host.goto(srv.url + '/web/game/net.html?role=host' + q, { waitUntil: 'load', timeout: 120000 });
    await host.evaluate((t) => { document.title = 'HOSTWIN-' + t; }, token);
    await joiner.goto(srv.url + '/web/game/net.html?role=joiner' + q, { waitUntil: 'load', timeout: 120000 });
    const connected = await connect(host, joiner);
    const wins = xdo(['search', '--name', 'HOSTWIN-' + token]).split('\n').filter(Boolean);
    const before = await visibility(host);
    const map = wins[0] ? [xmap(wins[0])] : [];
    if (wins[0]) xdo(['windowminimize', wins[0]]);
    await sleep(3000);
    map.push(wins[0] ? xmap(wins[0]) : 'no window');
    const hidden = await visibility(host);
    await sleep(holdMs);
    const after = await visibility(host);
    return { kind: 'minimize', connected, windows: wins, before, hidden, after, xwininfo: map, pass: connected && after.visibility === 'hidden' && after.peers > 0 };
  } finally {
    await Promise.race([browser.close(), sleep(10000)]);
  }
}

async function tabTrial(srv, relayUrl, token, raw = false) {
  const browser = await launch(raw);
  try {
    const context = await browser.newContext();
    const host = await context.newPage();
    const room = 'tab-' + token;
    const relayParam = '&relay=' + encodeURIComponent(relayUrl) + '&room=' + room;
    await host.goto(srv.url + '/web/game/net.html?role=host' + relayParam, { waitUntil: 'load', timeout: 120000 });
    await host.evaluate((t) => { document.title = 'HOSTWIN-' + t; }, token);
    await host.mouse.click(4, 4);
    const joinUrl = srv.url + '/web/game/net.html?role=joiner' + relayParam;
    const [joiner] = await Promise.all([
      context.waitForEvent('page', { timeout: 60000 }),
      host.evaluate((url) => window.open(url, '_blank'), joinUrl),
    ]);
    await joiner.waitForLoadState('load', { timeout: 120000 });
    await joiner.evaluate((t) => { document.title = 'JOINWIN-' + t; }, token);
    const connected = await connect(host, joiner);
    const widOf = (title) => { const line = wmctrlLines().find((l) => l.includes(title)); return line ? line.split(/\s+/)[0] : null; };
    await sleep(2000);
    const hostWid = widOf('HOSTWIN-' + token);
    const joinWid = widOf('JOINWIN-' + token);
    const windows = wmctrlLines().filter((l) => l.includes('Chromium')).map((l) => l.split(/\s+/).slice(0, 2).join(' '));
    if (!hostWid || !joinWid) throw new Error('host or joiner window not found by title: ' + JSON.stringify(windows));
    for (const wid of [hostWid, joinWid]) xdo(['windowmove', wid, '0', '0']);
    for (const wid of [hostWid, joinWid]) xdo(['windowsize', wid, '1000', '600']);
    xdo(['windowactivate', '--sync', hostWid]);
    await sleep(3000);
    const rafActive = await rafFrames(host);
    const pumpsActive = await pumpRate(host);
    const before = await visibility(host);
    xdo(['windowactivate', '--sync', joinWid]);
    await sleep(5000);
    const hostCovered = wmctrlLines().filter((l) => l.includes('Chromium')).map((l) => l.split(/\s+/).slice(0, 2).join(' '));
    const rafBackground = await rafFrames(host);
    const pumpsBackground = await pumpRate(host);
    const after = await visibility(host);
    const joinerAfter = await visibility(joiner);
    await sleep(holdMs);
    const afterHold = await visibility(host);
    const throttled = rafBackground < rafActive / 4;
    const ticksContinue = pumpsActive > 0 && pumpsBackground >= pumpsActive / 2;
    const pass = connected && throttled && ticksContinue && afterHold.peers > 0 && joinerAfter.visibility === 'visible';
    return { kind: 'occlusion', connected, windows, hostWid, joinWid, hostCovered, before, rafActive, rafBackground, pumpsActive, pumpsBackground, visibilityReadings: { before, after }, afterHold, joinerAfter, pass };
  } finally {
    await Promise.race([browser.close(), sleep(10000)]);
  }
}

(async () => {
  if (!process.env.DISPLAY) throw new Error('DISPLAY is not set');
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: ['ignore', 'pipe', 'pipe'] });
  await sleep(1500);
  const srv = await serve(path.join(__dirname, '..'));
  const relayUrl = 'ws://127.0.0.1:' + relayPort;
  const token = String(Date.now());
  const minimize = await minimizeTrial(srv, relayUrl, token).catch((e) => ({ kind: 'minimize', error: String(e.message || e).slice(0, 300), pass: false }));
  const tab = await tabTrial(srv, relayUrl, token).catch((e) => ({ kind: 'tab', error: String(e.message || e).slice(0, 300), pass: false }));
  const tabRaw = process.env.RAW_TRIAL === '1' ? await tabTrial(srv, relayUrl, token + 'r', true).catch((e) => ({ kind: 'tab-raw', error: String(e.message || e).slice(0, 300), pass: false })) : null;
  const verdict = tab.pass ? 'PASS' : 'FAIL';
  log('REAL_HIDDEN ' + JSON.stringify({ verdict, display: process.env.DISPLAY, minimize, tab, tabRaw, holdMs }));
  await srv.close();
  relay.kill();
  process.exit(verdict === 'PASS' ? 0 : 1);
})().catch((e) => { log('REAL_HIDDEN_ERROR ' + e.stack); process.exit(2); });
