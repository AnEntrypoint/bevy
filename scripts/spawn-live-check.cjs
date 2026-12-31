'use strict';

const fs = require('node:fs');
const { CHROMIUM, HEADLESS } = require('./lib/browser-window.cjs');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { CHROME_ARGS, bounded, mirrorFrames } = require('./kaggle/browser.cjs');
const { judgeRelays, watchRelays } = require('./lib/spawn-relays.cjs');

const SOFTWARE_ARGS = ['--enable-unsafe-swiftshader', '--disable-gpu-watchdog', '--disable-hang-monitor', '--use-webgpu-adapter=swiftshader', '--autoplay-policy=no-user-gesture-required', '--mute-audio'];
const VIEWPORT = { width: 640, height: 360 };
const ANSWERS_WITHIN_MS = 300000;
const TELLS_EVERY_MS = 15000;
const LARGEST_SHOT = 300000;
const QUALITIES = [85, 70, 55, 40, 25];
const LINES = 20;
const MOST_GRAPHICS_MB = 2560;
const HEADS_ABREAST = 12;
const PREVIEWS_ALONE_MS = 180000;
const QUIET_MS = 30000;
const SOFTWARE = /swiftshader|llvmpipe|lavapipe/i;
const LOST = /this device answered nothing|A valid external Instance reference no longer exists/;
const HARMLESS = /^(Compilation log for .*warning\(s\) generated|A valid external Instance reference no longer exists)/s;
const [address, out] = process.argv.slice(2);
const holdMs = Number(process.env.HOLD_MS || 900000);

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const tally = (list) => {
  const kinds = new Map();
  for (const one of list) kinds.set(one, (kinds.get(one) ?? 0) + 1);
  return [...kinds].slice(0, LINES).map(([said, count]) => 'x' + count + ' ' + said.replace(/\s+/g, ' ').slice(0, 600));
};

async function missingFiles(site) {
  const text = async (rel) => {
    const answer = await fetch(new URL(rel, site));
    if (!answer.ok) throw new Error(rel + ': HTTP ' + answer.status);
    return answer.text();
  };
  const table = async (rel) => JSON.parse(/^\s*export default\s*([\s\S]*?);?\s*$/.exec(await text(rel))[1]);
  const [media, previews, plan] = [await table('game/media.mjs'), await table('game/previews.mjs'), JSON.parse(await text('media.json'))];
  const files = [...new Set([...plan.first.code, ...Object.values(media), ...Object.keys(previews), ...Object.values(previews).flatMap((one) => one.at ?? [])])];
  const missing = [], waiting = [...files];
  await Promise.all(Array.from({ length: HEADS_ABREAST }, async () => {
    for (let rel = waiting.shift(); rel !== undefined; rel = waiting.shift()) {
      let status = 'no answer';
      for (let k = 0; k < 3 && !(status < 500 && status !== 429); k += 1) {
        if (k) await pause(2000 * k);
        status = await fetch(new URL(rel, site), { method: 'HEAD' }).then((answer) => answer.status, () => 'no answer');
      }
      if (status !== 200) missing.push(status + ' ' + rel);
    }
  }));
  const pictures = new Map(Object.entries(previews).filter(([full, small]) => small.at !== undefined && full !== small.at).map(([full, small]) => [new URL(full, site).href, new URL(small.at, site).href]));
  const { FIRST_PICTURES, isPicture } = await import('./spawn/publish-media.mjs'), load = await table('game/load.mjs');
  const firstPictures = Object.entries(load.media).reduce((sum, [rel, size]) => sum + (isPicture(rel) ? size : 0), 0);
  const standIns = (plan.standIns ?? []).map((at) => plan.files.find((one) => one.at === at)?.names[0] ?? at);
  return { files: files.length, missing, standIns, pictures, firstPictures, isOverBudget: firstPictures > FIRST_PICTURES };
}

async function main() {
  if (!/^https:/.test(address ?? '') || !out) throw new Error('usage: spawn-live-check.cjs <https address> <out folder>');
  fs.mkdirSync(out, { recursive: true });
  const site = new URL(/\/$|\.html$/.test(new URL(address).pathname) ? address : address + '/');
  const { files, missing, standIns, pictures, firstPictures, isOverBudget } = await missingFiles(site);
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || CHROMIUM || '/usr/bin/google-chrome', headless: HEADLESS, args: [...CHROME_ARGS, ...SOFTWARE_ARGS] });
  const faults = [], bad = [], came = new Set();
  let bytes = 0, loads = 0, graphics = 0, seen = null, shot = null, adapter = null, relays = null, blank = [];
  try {
    const context = await browser.newContext({ viewport: VIEWPORT });
    await mirrorFrames(context);
    const page = await context.newPage();
    relays = watchRelays(page);
    page.on('pageerror', (error) => faults.push('thrown ' + String(error.stack ?? error)));
    page.on('crash', () => faults.push('the page crashed'));
    page.on('console', (line) => { if (line.type() === 'error' && !HARMLESS.test(line.text())) faults.push('error ' + line.text()); });
    page.on('response', (answer) => { if (answer.status() >= 400) bad.push(answer.status() + ' ' + answer.url()); });
    page.on('requestfailed', (request) => bad.push((request.failure()?.errorText ?? 'failed') + ' ' + request.url()));
    page.on('requestfinished', async (request) => {
      came.add(request.url());
      bytes += (await request.sizes().catch(() => null))?.responseBodySize ?? 0;
    });
    page.on('load', () => { loads += 1; });
    const held = [];
    let heldUntil = null, previewCameAt = Date.now();
    const release = async () => { heldUntil ??= Date.now(); for (const route of held.splice(0)) await route.continue().catch(() => null); };
    await page.route((url) => pictures.has(url.href), (route) => (heldUntil === null ? held.push(route) : route.continue().catch(() => null)));
    const smalls = new Set(pictures.values());
    page.on('requestfinished', (request) => { if (smalls.has(request.url())) previewCameAt = Date.now(); });
    const asSoftware = new URL(site);
    asSoftware.searchParams.set('software', '1');
    asSoftware.searchParams.set('room', 'check-' + crypto.randomUUID().slice(0, 13));
    await page.goto(asSoftware.href, { waitUntil: 'domcontentloaded', timeout: 120000 });
    const began = Date.now();
    let drawnAt = null, toldAt = 0;
    while (Date.now() - began < holdMs) {
      seen = await bounded(page.evaluate(async () => {
        const load = (file) => import(new URL(file, location.href.replace(/[?#].*$/, '')).href);
        const [{ glass }, { comings, blankPictures }] = await Promise.all([load('spawn/device/device.mjs'), load('spawn/draw/textures.mjs')]);
        const { info } = (await navigator.gpu?.requestAdapter()) ?? {};
        return { drawn: glass.drawn, making: glass.making, coming: comings.size, blank: blankPictures?.() ?? [], saying: document.getElementById('spawn-loading')?.innerText.slice(0, 300) ?? null, graphics: Math.round((globalThis.spawnGraphicsPeak ?? 0) / 2 ** 20), adapter: info ? [info.vendor, info.architecture, info.description].join(' ') : null };
      }), ANSWERS_WITHIN_MS, 'an answer of the page').catch((error) => ({ drawn: false, saying: String(error.message).slice(0, 300) }));
      if (seen.drawn) drawnAt ??= Date.now() - began;
      adapter = seen.adapter ?? adapter;
      graphics = Math.max(graphics, seen.graphics ?? 0);
      if (Date.now() - toldAt > TELLS_EVERY_MS) {
        toldAt = Date.now();
        console.log(Math.round((toldAt - began) / 1000) + ' s ' + JSON.stringify(seen) + ' ' + came.size + ' files, ' + Math.round(bytes / 1e5) / 10 + ' MB, ' + faults.length + ' faults ' + (faults.at(-1) ?? '').slice(0, 300));
      }
      if (heldUntil === null) {
        const isQuiet = seen.drawn && Date.now() - previewCameAt > QUIET_MS;
        if (isQuiet && !seen.blank?.length) await release();
        else if (isQuiet || Date.now() - began > PREVIEWS_ALONE_MS) { blank = seen.blank ?? []; await release(); }
      } else if (seen.drawn && !seen.making && seen.coming === 0) break;
      if (faults.some((said) => LOST.test(said)) && !seen.coming) break;
      await pause(2000);
    }
    seen.drawnAfterMs = drawnAt;
    seen.wholeAfterMs = Date.now() - began;
    await pause(3000);
    for (const quality of QUALITIES) {
      shot = await bounded(page.screenshot({ type: 'jpeg', quality, timeout: 120000 }), 240000, 'the picture');
      if (shot.length <= LARGEST_SHOT) break;
    }
    fs.writeFileSync(path.join(out, 'live.jpg'), shot);
  } catch (error) {
    faults.push('check ' + String(error.stack ?? error));
  } finally {
    await bounded(browser.close(), 30000, 'closing').catch(() => null);
  }
  const { faults: real, warnings } = judgeRelays(faults, relays ?? { asked: new Set(), answered: new Set() });
  const asked = [...pictures].filter(([, small]) => came.has(small)), swapped = asked.filter(([full]) => came.has(full));
  const isLost = SOFTWARE.test(adapter ?? '') && !seen?.drawn && real.some((said) => LOST.test(said)) && real.every((said) => LOST.test(said) || /frame-mirror|^check .*screenshot/s.test(said));
  if (!isLost && (!seen?.drawn || seen.making)) real.push('no whole picture within ' + holdMs / 1000 + ' s');
  if (blank.length) real.push(blank.length + ' pictures showed nothing while only their previews were let through: ' + blank.slice(0, LINES).join(', '));
  if (standIns.length) real.push(standIns.length + ' files of the site are stand-ins, which draw as flat shapes: ' + standIns.slice(0, LINES).join(', '));
  if (seen?.coming) real.push(seen.coming + ' full pictures had not come');
  if (isOverBudget) real.push('the pictures loaded before the first frame are ' + Math.round(firstPictures / 1e5) / 10 + ' MB, over the budget');
  if (loads > 1) real.push('the page loaded itself again ' + (loads - 1) + ' times');
  if (graphics > MOST_GRAPHICS_MB) real.push('the page held ' + graphics + ' MB of graphics memory, over ' + MOST_GRAPHICS_MB);
  const isWhole = missing.length === 0 && bad.length === 0 && (isLost || asked.length === swapped.length);
  const ok = isWhole && real.length === 0;
  const result = { ok, address: site.href, seen, files, missing: missing.slice(0, LINES), refusedOrFailed: tally(bad), previewsShown: asked.length, fullPicturesCame: swapped.length - (seen?.coming ?? 0), softwareRendererLost: isLost, megabytes: Math.round(bytes / 1e5) / 10, graphicsMegabytes: graphics, shotBytes: shot?.length ?? 0, firstPictureMegabytes: Math.round(firstPictures / 1e5) / 10, relaysAnswering: relays?.answered.size ?? 0, relaysAsked: relays?.asked.size ?? 0, warnings: tally(warnings), errors: tally(real) };
  fs.writeFileSync(path.join(out, 'live.json'), JSON.stringify(result, null, 1));
  console.log(JSON.stringify(result, null, 1));
  for (const said of result.warnings) console.log('::warning::a relay refused, others answered: ' + said);
  if (isLost && isWhole) {
    console.log('RESULT ENVIRONMENT every file is on the site and none was refused, but the software renderer of this machine was lost before the first picture, so nothing about the picture was proved');
    return 4;
  }
  console.log('RESULT ' + (ok ? 'PASS' : 'FAIL'));
  return ok ? 0 : 1;
}

main().then((code) => process.exit(code), (error) => {
  console.error(error);
  process.exit(2);
});
