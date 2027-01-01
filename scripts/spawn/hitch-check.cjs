'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const net = require('node:net');
const { spawn } = require('node:child_process');
const { CHROMIUM, HEADLESS_ARGS } = require('../lib/browser-window.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { CHROME_ARGS } = require('../kaggle/browser.cjs');
const { serve } = require('../static-serve.cjs');
const { hitchInPage } = require('../lib/spawn-hitch-page.cjs');
const { OVER_MS, hitchesOf, markedAt, samplesOf, tableOf } = require('../lib/spawn-hitch-causes.cjs');

const VIEWPORT = { width: 960, height: 540 };
const GUEST_VIEWPORT = { width: 320, height: 180 };
const REVEAL_MS = Number(process.env.HITCH_REVEAL_MS || 420000);
const INTRO_S = Number(process.env.HITCH_INTRO_S || 45);
const INTRO_MOST_S = Number(process.env.HITCH_INTRO_MOST_S || 180);
const ROAM_S = Number(process.env.HITCH_ROAM_S || 90);
const FLOOR_S = 10;
const SHOWN_HITCHES = 400;
const FLOOR_PAGE = '<!doctype html><body style="margin:0"><canvas width="960" height="540"></canvas><script type="module">const d=await(await navigator.gpu.requestAdapter()).requestDevice(),c=document.querySelector("canvas").getContext("webgpu");c.configure({device:d,format:navigator.gpu.getPreferredCanvasFormat()});const f=()=>{const e=d.createCommandEncoder();e.beginRenderPass({colorAttachments:[{view:c.getCurrentTexture().createView(),loadOp:"clear",storeOp:"store"}]}).end();d.queue.submit([e.finish()]);requestAnimationFrame(f)};requestAnimationFrame(f)</script>';

const memoryStall = () => { try { return Number(/some avg10=([\d.]+)/.exec(fs.readFileSync('/proc/pressure/memory', 'utf8'))[1]); } catch { return null; } };

const freePort = () => new Promise((done) => { const server = net.createServer(); server.listen(0, '127.0.0.1', () => { const { port } = server.address(); server.close(() => done(port)); }); });

const launch = async (out, viewport) => {
  const profile = fs.mkdtempSync(path.join(out, 'profile-'));
  const context = await chromium.launchPersistentContext(profile, { executablePath: CHROMIUM, headless: false, viewport, args: [...CHROME_ARGS, ...HEADLESS_ARGS, '--mute-audio'] });
  return { context, close: async () => { await context.close().catch(() => null); fs.rmSync(profile, { recursive: true, force: true }); } };
};

const seeded = (seed) => () => { seed = (seed * 48271) % 2147483647; return seed / 2147483647; };
const followed = (page) => page.evaluate(() => globalThis.__spawnFollow?.() ?? null).catch(() => null);
const apart = (a, b) => (a && b && a[0] === b[0] ? Math.hypot(a[1] - b[1], a[2] - b[2], a[3] - b[3]) : 0);

const revealed = (page) => page.evaluate(() => {
  const screen = document.querySelector('#spawn-loading:not([data-done])');
  return !screen && globalThis.__hitch.presents.length > 5;
}).catch(() => false);

async function waitForReveal(page, withinMs) {
  const begun = Date.now();
  while (Date.now() - begun < withinMs) {
    if (await revealed(page)) return Date.now() - begun;
    await page.waitForTimeout(500);
  }
  return null;
}

const held = async (page, keys, ms) => {
  for (const key of keys) await page.keyboard.down(key);
  await page.waitForTimeout(ms);
  for (const key of [...keys].reverse()) await page.keyboard.up(key);
};

async function swept(page, seconds, pixels) {
  const middle = [VIEWPORT.width / 2, VIEWPORT.height / 2];
  await page.mouse.move(...middle);
  await page.mouse.down();
  for (let i = 0; i < seconds * 20; i++) {
    await page.mouse.move(middle[0] + Math.sin(i / 20) * pixels, middle[1] + Math.sin(i / 37) * 60);
    await page.waitForTimeout(50);
  }
  await page.mouse.up();
}

async function intro(page) {
  const begun = Date.now();
  let before = await followed(page), still = 0;
  while (Date.now() - begun < INTRO_MOST_S * 1000) {
    await page.waitForTimeout(3000);
    const after = await followed(page);
    still = apart(before?.camera, after?.camera) > 0.5 ? 0 : still + 3;
    before = after;
    if (Date.now() - begun >= INTRO_S * 1000 && still >= 9) break;
  }
}

async function roam(page, seconds) {
  const random = seeded(7), until = Date.now() + seconds * 1000;
  let before = await followed(page), turns = 0;
  await page.keyboard.down('KeyW');
  while (Date.now() < until) {
    await page.waitForTimeout(2500);
    const after = await followed(page), walked = apart(before?.bodies[0], after?.bodies[0]);
    before = after;
    const turn = walked < 1 ? 220 + random() * 200 : (random() - 0.5) * 240;
    await page.mouse.move(VIEWPORT.width / 2, VIEWPORT.height / 2);
    await page.mouse.down();
    await page.mouse.move(VIEWPORT.width / 2 + (random() < 0.5 ? -turn : turn), VIEWPORT.height / 2, { steps: 12 });
    await page.mouse.up();
    turns += 1;
    if (walked < 1) { await page.keyboard.up('KeyW'); await held(page, [turns % 2 ? 'KeyA' : 'KeyD'], 700); await page.keyboard.down('KeyW'); }
    await page.keyboard.press(turns % 2 ? 'KeyE' : 'Space');
    if (turns % 4 === 0) await page.keyboard.press('KeyF');
  }
  await page.keyboard.up('KeyW');
}

const PLAY = [
  ['intro', intro],
  ['look', async (page) => { await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 3); await swept(page, 12, 400); }],
  ['walk', async (page) => { for (const key of ['KeyW', 'KeyA', 'KeyS', 'KeyD', 'KeyW']) await held(page, [key], 4000); }],
  ['run and jump', async (page) => { await held(page, ['ShiftLeft', 'KeyW'], 4000); for (let i = 0; i < 4; i++) { await held(page, ['KeyW', 'Space'], 300); await held(page, ['KeyW'], 900); } }],
  ['act', async (page) => { for (const key of ['KeyE', 'KeyF', 'KeyR', 'KeyQ', 'KeyG', 'Digit1', 'Digit2', 'Digit3', 'Digit4']) { await page.keyboard.press(key); await page.waitForTimeout(700); await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 2); await page.waitForTimeout(1300); } }],
  ['screens', async (page) => { for (const key of ['KeyJ', 'KeyM', 'KeyI', 'Tab', 'Escape']) for (let press = 0; press < 2; press++) { await page.keyboard.press(key); await page.waitForTimeout(1500); } await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 3); }],
  ['roam', (page) => roam(page, ROAM_S)],
];

async function profiled(page, cdp, phase, play, sink) {
  await cdp.send('Profiler.start');
  const markFrom = await page.evaluate(() => globalThis.__hitch.mark());
  await page.evaluate(() => { globalThis.__hitch.take(); });
  let failed = null;
  try { await play(); } catch (error) { failed = error.message.slice(0, 200); }
  const taken = await page.evaluate(() => globalThis.__hitch.take()).catch(() => null);
  const { profile } = await cdp.send('Profiler.stop');
  if (failed) sink.notes.push(phase + ' stopped early: ' + failed);
  if (!taken) return sink.notes.push(phase + ': the page gave no record');
  const marked = markedAt(profile);
  if (marked !== null) sink.offsetMs ??= marked - markFrom;
  if (sink.offsetMs === undefined) sink.notes.push(phase + ': no profile mark yet, causes are not named from samples');
  const samples = sink.offsetMs === undefined ? [] : samplesOf(profile, sink.offsetMs);
  const { found, frames, meanMs } = hitchesOf({ ...taken, samples, phase });
  for (const hitch of found) {
    const longs = taken.long.filter((one) => one.at < hitch.at + hitch.ms && one.at + one.ms > hitch.at).flatMap((one) => one.scripts).sort((a, b) => b.ms - a.ms);
    if (longs.length) hitch.longFrame = longs.slice(0, 3).map((s) => Math.round(s.ms) + ' ms ' + (s.invoker || s.name || '') + ' ' + String(s.url).replace(/^https?:\/\/[^/]+\//, ''));
    const state = taken.states.findLast((one) => one.at <= hitch.at + hitch.ms);
    if (state) hitch.drawing = { building: state.building, standIns: state.standIns, textures: state.textures, models: state.models };
  }
  sink.hitches.push(...found);
  sink.phases.push({ phase, frames, meanMs, load: os.loadavg()[0], memoryStall: memoryStall(), hitches: found.length, worstMs: Math.max(0, ...found.map((one) => one.ms)) });
  return null;
}

async function floorOf(page, url) {
  await page.goto(url);
  await page.waitForTimeout(3000);
  return page.evaluate((ms) => new Promise((done) => {
    const spans = [], until = performance.now() + ms;
    let last = null;
    const beat = (now) => { if (last !== null) spans.push(now - last); last = now; if (now < until) requestAnimationFrame(beat); else done({ frames: spans.length, over: spans.filter((s) => s > 34).length, worstMs: Math.round(Math.max(...spans)) }); };
    requestAnimationFrame(beat);
  }), FLOOR_S * 1000);
}

async function hitchCheck(site, out, { say = () => {}, join = process.env.HITCH_JOIN !== '0' } = {}) {
  fs.mkdirSync(out, { recursive: true });
  const floorDir = path.join(out, 'floor');
  fs.mkdirSync(floorDir, { recursive: true });
  fs.writeFileSync(path.join(floorDir, 'index.html'), FLOOR_PAGE);
  const floorFiles = await serve(floorDir);
  const files = await serve(path.resolve(site));
  const port = await freePort();
  const relay = spawn(process.execPath, [path.join(__dirname, '../nostr-relay.cjs'), String(port)], { stdio: 'ignore' });
  const address = files.url + '/index.html?room=hitch' + port + '&relay=ws://127.0.0.1:' + port;
  const result = { site: path.resolve(site), over: OVER_MS, load: { before: os.loadavg()[0], freeMB: Math.round(os.freemem() / 1048576) }, floor: null, revealMs: null, phases: [], hitches: [], notes: [], faults: [] };
  const host = await launch(out, VIEWPORT);
  let guest = null;
  try {
    const page = await host.context.newPage();
    await page.bringToFront();
    result.floor = await floorOf(page, floorFiles.url + '/index.html');
    say('floor ' + JSON.stringify(result.floor));
    page.on('pageerror', (error) => result.faults.push(String(error.message).slice(0, 300)));
    await page.addInitScript(hitchInPage);
    const cdp = await host.context.newCDPSession(page);
    await cdp.send('Profiler.enable');
    await cdp.send('Profiler.setSamplingInterval', { interval: 1000 });
    await page.goto(address, { timeout: REVEAL_MS });
    result.revealMs = await waitForReveal(page, REVEAL_MS);
    if (result.revealMs === null) {
      await page.screenshot({ path: path.join(out, 'never.png') });
      result.notes.push('never revealed in ' + REVEAL_MS / 1000 + ' s');
      return result;
    }
    say('revealed after ' + Math.round(result.revealMs / 1000) + ' s');
    await page.screenshot({ path: path.join(out, 'reveal.png') });
    for (const [phase, play] of PLAY) {
      await profiled(page, cdp, phase, () => play(page), result);
      await page.screenshot({ path: path.join(out, phase.replace(/ /g, '-') + '.png') }).catch(() => null);
      say(phase + ' ' + JSON.stringify(result.phases.at(-1) ?? null));
      fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 1));
    }
    if (join) {
      await profiled(page, cdp, 'second player joins', async () => {
        guest = await launch(out, GUEST_VIEWPORT);
        const other = await guest.context.newPage();
        await other.addInitScript(hitchInPage);
        await other.goto(address, { timeout: REVEAL_MS });
        await page.bringToFront();
        const after = await waitForReveal(other, REVEAL_MS);
        result.notes.push(after === null ? 'the second player never got in' : 'the second player was in after ' + Math.round(after / 1000) + ' s');
        await held(other, ['KeyW'], 3000).catch(() => null);
        await roam(page, 30);
      }, result);
      say('join ' + JSON.stringify(result.phases.at(-1) ?? null));
    }
    return result;
  } finally {
    result.load.after = os.loadavg()[0];
    result.table = tableOf(result.hitches);
    result.frames = result.phases.reduce((sum, one) => sum + one.frames, 0);
    result.worstMs = Math.max(0, ...result.hitches.map((one) => one.ms));
    result.hitchCount = result.hitches.length;
    result.hitches = result.hitches.sort((a, b) => b.ms - a.ms).slice(0, SHOWN_HITCHES);
    fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 1));
    await guest?.close();
    await host.close();
    relay.kill();
    files.close();
    floorFiles.close();
  }
}

const told = (result) => [
  path.basename(result.site) + ': ' + result.hitchCount + ' of ' + result.frames + ' frames over ' + result.over + ' ms, worst ' + result.worstMs + ' ms, reveal ' + (result.revealMs === null ? 'never' : Math.round(result.revealMs / 1000) + ' s') + ', empty page ' + JSON.stringify(result.floor) + ', load ' + result.load.before.toFixed(1) + ' to ' + result.load.after.toFixed(1),
  ...result.table.map((row) => '  ' + row.cause + ': ' + row.count + ' frames (' + row.sustained + ' in sustained slowness), ' + row.over100 + ' over 100 ms, worst ' + row.worstMs + ' ms, ' + row.overMs + ' ms over budget'),
  ...result.notes.map((note) => '  note: ' + note),
  ...[...new Set(result.faults)].slice(0, 5).map((fault) => '  fault: ' + fault),
];

module.exports = { hitchCheck, told, launch, waitForReveal, roam, VIEWPORT };

if (require.main === module) {
  const [site, out] = process.argv.slice(2);
  if (!site) { console.error('node scripts/spawn/hitch-check.cjs <converted site folder> [out folder]'); process.exit(1); }
  hitchCheck(site, path.resolve(out || 'target/spawn-hitch'), { say: (line) => console.error(line) }).then((result) => {
    for (const line of told(result)) console.log(line);
    process.exit(result.revealMs === null || result.hitchCount ? 2 : 0);
  }, (error) => { console.log('hitch check could not run: ' + error.message); process.exit(1); });
}
