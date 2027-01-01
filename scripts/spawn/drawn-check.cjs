'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { CHROMIUM, HEADLESS_ARGS } = require('../lib/browser-window.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { CHROME_ARGS } = require('../kaggle/browser.cjs');
const { serve } = require('../static-serve.cjs');
const { fell, SAMPLE_MS } = require('./fell.cjs');
const { stalled, sagged, gapped } = require('./stalled.cjs');

const VIEWPORT = { width: 960, height: 540 };
const EVERY_MS = 10000;
const HOLDS_MS = 20000;
const DARK_SHARE = 0.92;
const FEWEST_COLOURS = 48;
const SOFTWARE = /swiftshader|llvmpipe|lavapipe/i;
const UNCHECKED = 3;
const SCREEN_KEYS = ['KeyJ', 'KeyM', 'KeyI', 'Tab', 'Escape'];
const SCREEN_MS = 2000;
const WALKED_M = 0.5;
const STUCK_AGAIN_MS = 15000;

async function look(judge, shot) {
  return judge.evaluate(async (data) => {
    const picture = await createImageBitmap(await (await fetch('data:image/png;base64,' + data)).blob());
    const canvas = new OffscreenCanvas(picture.width, picture.height), pen = canvas.getContext('2d');
    pen.drawImage(picture, 0, 0);
    const { data: at } = pen.getImageData(0, 0, picture.width, picture.height);
    const colours = new Set();
    let dark = 0;
    for (let i = 0; i < at.length; i += 16) {
      if (at[i] * 0.21 + at[i + 1] * 0.72 + at[i + 2] * 0.07 < 10) dark += 1;
      colours.add(((at[i] >> 4) << 8) | ((at[i + 1] >> 4) << 4) | (at[i + 2] >> 4));
    }
    return { dark: dark / (at.length / 16), colours: colours.size };
  }, shot.toString('base64'));
}

const apart = (a, b) => (a && b && a[0] === b[0] ? Math.hypot(a[1] - b[1], a[2] - b[2], a[3] - b[3]) : null);
const followed = (page) => page.evaluate(() => globalThis.__spawnFollow?.() ?? null);

async function leftBehind(page, note, moved) {
  await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 3);
  await page.keyboard.press('Space');
  await page.keyboard.down('KeyW');
  await page.waitForTimeout(8000);
  await page.keyboard.up('KeyW');
  await page.waitForTimeout(3000);
  const before = await followed(page);
  await page.keyboard.down('KeyW');
  await page.waitForTimeout(4000);
  await page.keyboard.up('KeyW');
  await page.waitForTimeout(1500);
  const after = await followed(page);
  const unchecked = (why) => (note('camera NOT CHECKED: ' + why), []);
  if (!before?.bodies.length || !after?.bodies.length || !after.camera) return unchecked('the page reports no camera or no player body');
  const walked = apart(before.bodies[0], after.bodies[0]), carried = apart(before.camera, after.camera), was = apart(before.camera, before.bodies[0]), is = apart(after.camera, after.bodies[0]);
  note('camera ' + JSON.stringify({ before, after }));
  if (walked >= 2) moved.value = true;
  if (walked === null || walked < 2 || is === null) return unchecked('the forward key did not move the player');
  if ((carried !== null && carried < walked / 4) || is > Math.max(8, 2 * (was ?? 0) + 3)) return ['camera left behind: the player walked ' + walked.toFixed(1) + ' m, the camera ' + (carried ?? 0).toFixed(1) + ' m and is ' + is.toFixed(1) + ' m from the player'];
  return [];
}

async function walks(page) {
  for (const key of ['KeyS', 'KeyW', 'KeyA', 'KeyD']) {
    const before = await followed(page);
    await page.keyboard.down(key);
    await page.waitForTimeout(SCREEN_MS);
    await page.keyboard.up(key);
    const after = await followed(page), walked = apart(before?.bodies[0], after?.bodies[0]);
    if (walked > WALKED_M) return true;
  }
  return false;
}

async function screens(page, note, moved) {
  await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 3);
  if (!(await walks(page))) {
    await page.waitForTimeout(STUCK_AGAIN_MS);
    if (await walks(page)) note('screens: the walking keys answered only on the second try');
    else if (moved) return ['the player cannot move: no walking key moves them, although the forward key did earlier'];
    else return (note('screens: input NOT CHECKED, no walking key moves the player before they are opened'), []);
  }
  for (const key of SCREEN_KEYS) for (let press = 0; press < 2; press++) {
    await page.keyboard.press(key);
    await page.waitForTimeout(SCREEN_MS);
  }
  await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 3);
  return (await walks(page)) ? [] : ['input is dead: no walking key moves the player after ' + SCREEN_KEYS.join(', ') + ' were each pressed twice'];
}

function unfinishedAt({ at, screen }) {
  if (at === null) return ['never revealed: the loading screen still says ' + screen.replace(/\s+/g, ' ')];
  const is = at.drawing;
  if (is === null) return [];
  const left = [...(is.textures?.left ?? []).map((name) => 'texture ' + name), ...(is.models?.left ?? []).map((path) => 'model ' + path), ...is.lost.map((where) => 'shader ' + where)];
  if (is.standIns || is.building) left.push(is.standIns + ' stand-ins, ' + is.building + ' shaders to build');
  return left.length ? ['revealed before it was complete: ' + left.slice(0, 20).join(', ')] : [];
}

async function drawnCheck(site, out, { withinMs = Number(process.env.DRAWN_WITHIN_MS || 1200000), say = () => {} } = {}) {
  fs.mkdirSync(out, { recursive: true });
  const files = /^https?:/.test(site) ? null : await serve(path.resolve(site));
  const address = files ? files.url + '/index.html' : site;
  const profile = fs.mkdtempSync(path.join(out, 'profile-'));
  const context = await chromium.launchPersistentContext(profile, { executablePath: CHROMIUM, headless: false, viewport: VIEWPORT, args: [...CHROME_ARGS, ...HEADLESS_ARGS, '--mute-audio'] });
  const failed = new Set(), faults = new Set();
  try {
    const page = await context.newPage(), judge = await context.newPage();
    page.on('response', (answer) => { if (answer.status() >= 400) failed.add(answer.status() + ' ' + answer.url()); });
    page.on('requestfailed', (asked) => { const why = asked.failure()?.errorText; if (why !== 'net::ERR_ABORTED') failed.add(why + ' ' + asked.url()); });
    page.on('pageerror', (error) => faults.add('thrown: ' + String(error.message).slice(0, 300)));
    await page.addInitScript((every) => {
      new MutationObserver((_, seen) => {
        const at = document.getElementById('spawn-loading');
        if (!at?.dataset.done) return;
        seen.disconnect();
        globalThis.__atReveal = { drawing: globalThis.__spawnDrawing?.() ?? null };
        globalThis.__heights = [];
        setInterval(() => globalThis.__heights.push(globalThis.__spawnFollow?.()?.bodies[0] ?? null), every);
        globalThis.__frames = [];
        globalThis.__building = [];
        let drawn = 0;
        const begun = performance.now();
        let last = begun;
        globalThis.__longest = { ms: 0, at: 0 };
        const beat = () => {
          const now = performance.now();
          if (document.visibilityState === 'visible' && now - last > globalThis.__longest.ms) globalThis.__longest = { ms: now - last, at: last - begun };
          last = now;
          drawn += 1;
          requestAnimationFrame(beat);
        };
        requestAnimationFrame(beat);
        setInterval(() => { if (document.visibilityState === 'visible') { globalThis.__frames.push(drawn); globalThis.__building.push(globalThis.__spawnDrawing?.().building ?? 0); } drawn = 0; }, 1000);
      }).observe(document, { subtree: true, attributes: true, attributeFilter: ['data-done'] });
    }, SAMPLE_MS);
    await page.bringToFront();
    await page.goto(address, { timeout: withinMs });
    const adapter = await page.evaluate(async () => { const one = await navigator.gpu?.requestAdapter(); return one ? [one.info?.vendor, one.info?.architecture, one.info?.description].join(' ') : ''; });
    if (!adapter || SOFTWARE.test(adapter)) return { code: UNCHECKED, lines: ['unchecked: this machine draws with ' + (adapter || 'no WebGPU adapter')] };
    const begun = Date.now();
    let wholeSince = 0, drawing = null, missing = '';
    while (Date.now() - begun < withinMs) {
      await page.waitForTimeout(EVERY_MS);
      drawing = await page.evaluate(() => globalThis.__spawnDrawing?.() ?? null);
      missing = await page.evaluate(() => document.getElementById('spawn-missing')?.textContent ?? '');
      say(Math.round((Date.now() - begun) / 1000) + ' s ' + (drawing ? drawing.standIns + ' plain, ' + drawing.building + ' building, ' + drawing.lost.length + ' lost' : 'the page does not say what it draws') + (missing ? ', ' + missing : ''));
      const covered = await page.evaluate(() => Boolean(document.querySelector('#spawn-loading:not([data-done])')));
      const whole = drawing !== null && drawing.standIns === 0 && drawing.building === 0 && !drawing.waiting && !covered;
      wholeSince = whole ? wholeSince || Date.now() : 0;
      if (wholeSince && Date.now() - wholeSince >= HOLDS_MS) break;
    }
    const reveal = await page.evaluate(() => ({ at: globalThis.__atReveal ?? null, screen: document.getElementById('spawn-loading')?.innerText.slice(0, 500) ?? '' }));
    const shot = await page.screenshot();
    fs.writeFileSync(path.join(out, 'drawn.png'), shot);
    const seen = await look(judge, shot), lines = [];
    if (drawing === null) lines.push('not drawn: the page never said what it draws');
    else {
      if (drawing.standIns || drawing.building) lines.push('not drawn: after ' + Math.round(withinMs / 1000) + ' s ' + drawing.standIns + ' parts are still plain stand-ins and ' + drawing.building + ' programs are not built');
      for (const where of drawing.lost) lines.push('never drawn: ' + where);
      for (const fault of drawing.faults ?? []) faults.add(fault);
    }
    lines.push(...unfinishedAt(reveal));
    if (missing) lines.push(missing);
    const notes = [], moved = { value: false };
    lines.push(...(await leftBehind(page, (line) => { notes.push(line); say(line); }, moved)));
    lines.push(...fell(await page.evaluate(() => globalThis.__heights ?? [])));
    lines.push(...(await screens(page, (line) => { notes.push(line); say(line); }, moved.value)));
    const beats = await page.evaluate(() => ({ frames: globalThis.__frames ?? [], building: globalThis.__building ?? [], longest: globalThis.__longest ?? null }));
    lines.push(...stalled(beats.frames), ...sagged(beats.frames, beats.building), ...gapped(beats.longest));
    notes.push('frames ' + beats.frames.join(' '), 'building ' + beats.building.join(' '));
    if (seen.dark > DARK_SHARE || seen.colours < FEWEST_COLOURS) lines.push('black or flat picture: ' + Math.round(seen.dark * 100) + '% dark, ' + seen.colours + ' colours (' + path.join(out, 'drawn.png') + ')');
    for (const one of faults) lines.push(one);
    for (const one of failed) lines.push('not fetched: ' + one);
    return { code: lines.length ? 2 : 0, lines, notes };
  } finally {
    await context.close();
    fs.rmSync(profile, { recursive: true, force: true });
    files?.close?.();
  }
}

module.exports = { drawnCheck };

if (require.main === module) {
  const [site, out] = process.argv.slice(2);
  if (!site) { console.error('node scripts/spawn/drawn-check.cjs <site folder or address> [out folder]'); process.exit(1); }
  drawnCheck(site, path.resolve(out || 'target/spawn-drawn'), { say: (line) => console.error(line) }).then(({ code, lines }) => {
    for (const line of lines) console.log(line);
    console.log(code === 0 ? 'drawn whole' : code === UNCHECKED ? 'UNCHECKED' : 'DRAWN CHECK FAILED');
    process.exit(code);
  }, (error) => { console.log('drawn check could not run: ' + error.message); process.exit(1); });
}
