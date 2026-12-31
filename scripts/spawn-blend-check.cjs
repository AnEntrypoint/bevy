'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { HEADLESS } = require('./lib/browser-window.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { serve } = require('./static-serve.cjs');
const { CHROME_ARGS } = require('./kaggle/browser.cjs');

const USAGE = 'usage: spawn-blend-check.cjs <out folder> [converted veils site]';
const VIEWPORT = { width: 960, height: 540 };
const DRAWN_WITHIN_MS = 120000;
const CLEAR_SOLID_MAX = 0.01, TINTED_SOLID_MAX = 0.5, TINT_MIN = 20, SPREAD_MIN = 8;

async function measure(page, shot) {
  return page.evaluate(async (data) => {
    const picture = await createImageBitmap(await (await fetch('data:image/png;base64,' + data)).blob());
    const canvas = new OffscreenCanvas(picture.width, picture.height), context = canvas.getContext('2d', { willReadFrequently: true });
    context.drawImage(picture, 0, 0);
    const half = (from) => {
      const { data: pixels } = context.getImageData(from, picture.height * 0.45, picture.width * 0.3, picture.height * 0.35);
      let solid = 0, tint = 0, sum = 0, squares = 0;
      const count = pixels.length / 4;
      for (let i = 0; i < pixels.length; i += 4) {
        const r = pixels[i], g = pixels[i + 1], b = pixels[i + 2], light = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if (r > 100 && g < 40 && b < 40) solid++;
        tint += r - g; sum += light; squares += light * light;
      }
      return { solid: solid / count, tint: tint / count, spread: Math.sqrt(Math.max(0, squares / count - (sum / count) ** 2)) };
    };
    return { clear: half(picture.width * 0.05), tinted: half(picture.width * 0.54) };
  }, shot.toString('base64'));
}

async function main(args) {
  const [out, given] = args;
  if (!out) throw new Error(USAGE);
  fs.mkdirSync(out, { recursive: true });
  let site = given;
  if (!site) {
    site = path.join(out, 'site');
    const root = path.resolve(__dirname, '..');
    execFileSync(process.execPath, [path.join(__dirname, 'spawn', 'convert.mjs'), path.join(__dirname, 'spawn', 'fixtures', 'veils'), site, '--offline', '--engine', path.join(root, 'web', 'spawn', 'engine'), '--library', path.join(__dirname, 'spawn', 'fixtures', 'veils')], { stdio: 'inherit' });
  }
  const files = await serve(path.resolve(site), { keepsSeconds: 0 });
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'blend-check-'));
  const context = await chromium.launchPersistentContext(profile, { executablePath: process.env.GPU_CHROME_BIN || '/usr/bin/chromium', headless: HEADLESS, viewport: VIEWPORT, args: [...CHROME_ARGS, '--mute-audio'] });
  try {
    const page = context.pages()[0] ?? await context.newPage();
    const faults = [];
    page.on('pageerror', (error) => faults.push(String(error).slice(0, 300)));
    await page.goto(files.url + '/index.html');
    await page.waitForFunction(async () => {
      const units = await import('/spawn/draw/units.mjs'), glass = await import('/spawn/device/glass.mjs');
      const drawn = units.drawing();
      return glass.glass.drawn && !glass.glass.making && drawn.building === 0 && drawn.standIns === 0;
    }, null, { timeout: DRAWN_WITHIN_MS, polling: 1000 });
    await new Promise((done) => setTimeout(done, 5000));
    const shot = await page.screenshot({ path: path.join(out, 'veils.png') });
    const seen = await measure(page, shot);
    console.log('BLEND ' + JSON.stringify(seen));
    const failed = [];
    if (faults.length) failed.push('the page threw: ' + faults[0]);
    if (seen.clear.solid > CLEAR_SOLID_MAX) failed.push('a part of alpha 0 is drawn');
    if (seen.tinted.solid > TINTED_SOLID_MAX || seen.tinted.spread < SPREAD_MIN) failed.push('a part of alpha 0.4 hides what is behind it');
    if (seen.tinted.tint - seen.clear.tint < TINT_MIN) failed.push('the see-through part is not there at all');
    for (const why of failed) console.log('FAIL ' + why);
    if (!failed.length) console.log('PASS');
    return failed.length;
  } finally {
    await context.close();
    await files.close?.();
    fs.rmSync(profile, { recursive: true, force: true });
  }
}

main(process.argv.slice(2)).then((failed) => process.exit(failed ? 1 : 0), (error) => { console.error(String(error.stack ?? error)); process.exit(1); });
