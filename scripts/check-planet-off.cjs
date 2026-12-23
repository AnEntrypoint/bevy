'use strict';
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = require('playwright-core');
const { serve } = require('./static-serve.cjs');
const { mirrorFrames, openBrowser } = require('./kaggle/browser.cjs');
const { SOFTWARE_ARGS, packOf, withRenderer, watchPage, readRenderer, rendererFault } = require('./lib/game-renderer.cjs');
const { SWITCH, ALLOWED, REFUSED, PLANET_FILES, isPlanetFile, buildFaults } = require('./lib/planet-files.cjs');

const root = path.join(__dirname, '..');
const game = path.join(root, 'web', 'game');
const shots = process.env.PLANET_OFF_SHOTS || '';
const relayPort = Number(process.env.RELAY_PORT || 8139);
const pack = packOf();
const WANTS_PLANET = '&planet=1&workers=4&game=' + pack;
const SMALL = { width: 320, height: 180 };
const LARGE = { width: 1280, height: 720 };
const PLAYED_TICKS = 320;
const RUN_LIMIT_MS = 1500000;
const NORTH_ON_THE_MINIMAP = [1160, 490];
const AT_THE_RIM_CELLS = 12;
const EDGE = { x: 380, y: 60, width: 640, height: 300 };
const EDGE_CONTRAST = 3;
const results = [];
const check = (name, ok) => {
  results.push([name, Boolean(ok)]);
  console.log((ok ? 'PASS ' : 'FAIL ') + name);
};

const requestFaults = (asked) => [...new Set(asked.filter(isPlanetFile))].map((name) => 'asked for ' + name);
const pageFaults = (seen) => [
  seen.planetState && 'the page built the planet',
  seen.planetError && 'the page tried the planet: ' + seen.planetError,
  seen.split?.planet && 'the frame split counts a planet',
  seen.workers.length && 'planet workers run: ' + seen.workers.join(', '),
].filter(Boolean);

const readPage = async (page) => ({
  workers: page.workers().map((worker) => worker.url()).filter(isPlanetFile),
  ...await page.evaluate(() => {
    const { planetState = '', planetError = '', frameSplit, tick, hashMismatches } = document.body.dataset;
    return { planetState, planetError, split: frameSplit ? JSON.parse(frameSplit) : null, tick: Number(tick), hashMismatches, errors: window.__game?.errors ?? [] };
  }),
});

const sceneReady = () => {
  const s = window.__scene;
  return !!s && s.unitsDrawn > 0 && s.unitsStandingIn === 0 && s.missingModels.length === 0 && s.propsTotal > 0 && s.props === s.propsTotal && s.groundPainted;
};

async function open(browser, address, errors) {
  const context = await browser.newContext({ viewport: SMALL });
  await watchPage(context);
  await mirrorFrames(context);
  const page = await context.newPage();
  page.on('pageerror', (error) => { if (!/Using exceptions for control flow/.test(String(error))) errors.push(String(error).slice(0, 300)); });
  page.on('response', (answer) => { if (answer.status() >= 400) errors.push(answer.status() + ' ' + answer.url()); });
  await page.goto(withRenderer(address, 'webgpu'), { waitUntil: 'commit', timeout: 60000 });
  await page.waitForFunction(() => document.body?.dataset.appState === 'Lobby', null, { timeout: 240000, polling: 500 });
  return { context, page };
}

async function openMatch(browser, address, errors) {
  const { context, page } = await open(browser, address, errors);
  await page.evaluate(() => window.__game.lobbyAction(2, 0));
  await page.waitForFunction(() => /^HB{9}$/.test(document.body.dataset.lobbySeats || ''), null, { timeout: 60000, polling: 250 });
  await page.evaluate(() => window.__game.lobbyAction(4, 0));
  await page.waitForFunction(() => document.body.dataset.appState === 'Match', null, { timeout: 240000, polling: 250 });
  return { context, page };
}

async function contrastOf(page, png) {
  return page.evaluate(async ([text, area]) => {
    const bytes = Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
    const picture = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
    const canvas = new OffscreenCanvas(area.width, area.height);
    const pen = canvas.getContext('2d');
    pen.drawImage(picture, -area.x, -area.y);
    const { data } = pen.getImageData(0, 0, area.width, area.height);
    const lumas = Array.from({ length: data.length / 4 }, (_, at) => 0.2126 * data[at * 4] + 0.7152 * data[at * 4 + 1] + 0.0722 * data[at * 4 + 2]);
    const mean = lumas.reduce((sum, luma) => sum + luma, 0) / lumas.length;
    return { mean, spread: Math.sqrt(lumas.reduce((sum, luma) => sum + (luma - mean) ** 2, 0) / lumas.length) };
  }, [png.toString('base64'), EDGE]);
}

async function lookPastTheEdge(page) {
  await page.setViewportSize(LARGE);
  await page.waitForTimeout(5000);
  await page.mouse.click(...NORTH_ON_THE_MINIMAP, { delay: 500 });
  await page.waitForFunction((cells) => window.__scene.camera[1] < cells, AT_THE_RIM_CELLS, { timeout: 60000, polling: 500 });
  await page.waitForTimeout(3000);
  const png = await page.screenshot();
  if (shots) {
    fs.mkdirSync(shots, { recursive: true });
    fs.writeFileSync(path.join(shots, 'past-the-edge.png'), png);
  }
  return contrastOf(page, png);
}

async function withSite(browser, text, missing, play) {
  const asked = [];
  const swapped = new Map([['/web/game/' + SWITCH, Buffer.from(text)], ...missing.map((name) => ['/web/game/' + name, null])]);
  const server = await serve(root, { asked: (name) => asked.push(name), swapped });
  try {
    return await play(server.url + '/web/game/', asked);
  } finally {
    await server.close();
  }
}

const roomAt = (base, room) => base + 'net.html?role=host&relay=' + encodeURIComponent('ws://127.0.0.1:' + relayPort) + '&room=' + room + WANTS_PLANET;

async function switchedOff(browser) {
  await withSite(browser, REFUSED, PLANET_FILES, async (base, asked) => {
    const errors = [];
    const alone = await open(browser, base + 'index.html?' + WANTS_PLANET.slice(1), errors);
    await alone.page.waitForTimeout(10000);
    const lobby = pageFaults(await readPage(alone.page));
    check('switched off, the single player page asks for no planet file: ' + requestFaults(asked).concat(lobby).join('; '), requestFaults(asked).length + lobby.length === 0);
    await alone.context.close();

    const { context, page } = await openMatch(browser, roomAt(base, 'off-' + Date.now()), errors);
    await page.waitForFunction(sceneReady, null, { timeout: 420000, polling: 1000 });
    await page.waitForFunction((ticks) => Number(document.body.dataset.tick) >= ticks, PLAYED_TICKS, { timeout: 300000, polling: 1000 });
    const drawn = rendererFault(await readRenderer(page), 'webgpu');
    check('switched off, the match draws with WebGPU' + (drawn ? ': ' + drawn : ''), !drawn);
    const edge = await lookPastTheEdge(page);
    check('switched off, the land past the map edge is painted (luma ' + edge.mean.toFixed(1) + ', spread ' + edge.spread.toFixed(1) + ')', edge.spread >= EDGE_CONTRAST);
    const seen = await readPage(page);
    const faults = requestFaults(asked).concat(pageFaults(seen));
    check('switched off, a whole match of ' + seen.tick + ' ticks asks for no planet file and runs no planet: ' + faults.join('; '), faults.length === 0 && seen.split?.planet === false);
    check('switched off, the build without the planet was loaded', asked.includes('/web/game/bevy-game-bare_bg.wasm'));
    check('switched off, no page has an error: ' + errors.concat(seen.errors).join('; '), errors.length + seen.errors.length === 0);
    await context.close();
  });
}

async function switchedOn(browser) {
  await withSite(browser, ALLOWED, [], async (base, asked) => {
    const { context, page } = await openMatch(browser, roomAt(base, 'on-' + Date.now()), []);
    const until = Date.now() + 420000;
    while (Date.now() < until && !PLANET_FILES.every((name) => asked.includes('/web/game/' + name))) await page.waitForTimeout(1000);
    const faults = requestFaults(asked);
    check('switched on, the same rule reports each planet file: ' + faults.join('; '), PLANET_FILES.every((name) => faults.includes('asked for /web/game/' + name)));
    await page.waitForFunction(() => document.body.dataset.frameSplit && document.body.dataset.planetState, null, { timeout: 120000, polling: 1000 });
    const seen = pageFaults(await readPage(page));
    check('switched on, the same rule reports the running planet: ' + seen.join('; '), seen.some((fault) => fault.includes('built the planet')) && seen.some((fault) => fault.includes('frame split')));
    await context.close();
  });
}

setTimeout(() => {
  console.log('PLANET_OFF_FAIL ' + RUN_LIMIT_MS / 1000 + ' s passed');
  process.exit(1);
}, RUN_LIMIT_MS).unref();

(async () => {
  const missing = PLANET_FILES.concat(SWITCH, 'bevy-game-bare.js', 'bevy-game-bare_bg.wasm').filter((name) => !fs.existsSync(path.join(game, name)));
  if (missing.length) throw new Error('web/game lacks ' + missing.join(', ') + '; run scripts/game-wasm-build.sh');
  const carried = buildFaults(game);
  check('the build without the planet carries none of its tables and shaders: ' + carried.join('; '), carried.length === 0);
  const relay = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(relayPort)], { stdio: 'ignore' });
  const launch = () => chromium.launch({ headless: true, executablePath: process.env.CHROME_PATH || undefined, args: ['--no-sandbox', '--no-proxy-server', ...SOFTWARE_ARGS] });
  const { browser } = await openBrowser(launch, { software: true });
  try {
    for (const [name, play] of [['switched off', switchedOff], ['switched on', switchedOn]]) {
      await play(browser).catch((error) => check(name + ', the pages ran to the end: ' + String(error).slice(0, 300), false));
    }
  } finally {
    await browser.close();
    relay.kill();
  }
  const failed = results.filter(([, ok]) => !ok).length;
  console.log(failed ? 'PLANET_OFF_FAIL ' + failed : 'PLANET_OFF_PASS ' + results.length);
  process.exit(failed ? 1 : 0);
})().catch((error) => {
  console.log('PLANET_OFF_FAIL ' + (error.stack || error));
  process.exit(1);
});
