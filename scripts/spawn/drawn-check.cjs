'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { CHROMIUM, HEADLESS_ARGS } = require('../lib/browser-window.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { CHROME_ARGS } = require('../kaggle/browser.cjs');
const { serve } = require('../static-serve.cjs');

const VIEWPORT = { width: 960, height: 540 };
const EVERY_MS = 10000;
const HOLDS_MS = 20000;
const AT_LEAST_MS = 120000;
const DARK_SHARE = 0.92;
const FEWEST_COLOURS = 48;
const SOFTWARE = /swiftshader|llvmpipe|lavapipe/i;
const PART_FAULT = /in the pass '|names fn \w+ and no shader|: it holds no triangles|writeTexture|could not be decoded|The source image/;
const UNCHECKED = 3;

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
    page.on('console', (message) => { if (message.type() === 'error' && PART_FAULT.test(message.text())) faults.add(message.text().replace(/\s+/g, ' ').slice(0, 300)); });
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
      const whole = drawing !== null && drawing.standIns === 0 && drawing.building === 0;
      wholeSince = whole ? wholeSince || Date.now() : 0;
      if (wholeSince && Date.now() - wholeSince >= HOLDS_MS && Date.now() - begun >= AT_LEAST_MS) break;
    }
    const shot = await page.screenshot();
    fs.writeFileSync(path.join(out, 'drawn.png'), shot);
    const seen = await look(judge, shot), lines = [];
    if (drawing === null) lines.push('not drawn: the page never said what it draws');
    else {
      if (drawing.standIns || drawing.building) lines.push('not drawn: after ' + Math.round(withinMs / 1000) + ' s ' + drawing.standIns + ' parts are still plain stand-ins and ' + drawing.building + ' programs are not built');
      for (const where of drawing.lost) lines.push('never drawn: ' + where);
    }
    if (missing) lines.push(missing);
    if (seen.dark > DARK_SHARE || seen.colours < FEWEST_COLOURS) lines.push('black or flat picture: ' + Math.round(seen.dark * 100) + '% dark, ' + seen.colours + ' colours (' + path.join(out, 'drawn.png') + ')');
    for (const one of faults) lines.push(one);
    for (const one of failed) lines.push('not fetched: ' + one);
    return { code: lines.length ? 2 : 0, lines };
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
