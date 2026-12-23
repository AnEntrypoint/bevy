'use strict';
const fs = require('fs');
const path = require('path');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core'); } })();
const { serve } = require('./static-serve.cjs');
const { mirrorFrames, openBrowser } = require('./kaggle/browser.cjs');
const { packOf, watchPage, withRenderer } = require('./lib/game-renderer.cjs');
const { browserOf, connectTo } = require('./lib/gate-browser.cjs');

const [buildArg, outArg] = process.argv.slice(2);
if (!buildArg || !outArg) {
  console.error('usage: GAME_GATE=<gate dir> check-bad-line.cjs <game build dir> <out dir>');
  process.exit(2);
}
const build = path.resolve(buildArg);
const out = path.resolve(outArg);
const pack = packOf();
const EMPTY = ['assets/rts/models/melee-creep-skinned.glb.zst', 'assets/rts/models/tower-skinned.glb.zst'];
const CUT = ['assets/rts/models/ranged-creep-skinned.glb.zst', 'assets/rts/models/tall-tree-skinned.glb.zst'];
const EMPTY_PACK = 'packs/' + pack + '/' + pack + '.osdt';
const LOAD_MS = 300000;
const BAD_FOR_MS = 25000;
const HEALED_WITHIN_MS = 90000;
const LEAST_ASKED = 3;
const SAME_TRY_S = 0.7;
const SIZE = { width: 1280, height: 720 };
const failures = [];
const check = (ok, text) => {
  console.log((ok ? 'PASS ' : 'FAIL ') + text);
  if (!ok) failures.push(text);
};
const scene = (page) => page.evaluate(() => window.__scene || null);
const modelOf = (file) => path.basename(file, '.glb.zst');

const press = async (page, button) => {
  const [left, top, width, height] = await page.waitForFunction((name) => window.__hud?.lobby?.[name], button, { timeout: 60000, polling: 250 }).then((held) => held.jsonValue());
  await page.mouse.click(left + width / 2, top + height / 2, { delay: 150 });
};

const swapped = new Map();
const asked = new Map();
const spoil = () => {
  for (const file of EMPTY) swapped.set('/' + file, Buffer.alloc(0));
  for (const file of CUT) {
    const whole = fs.readFileSync(path.join(build, file));
    swapped.set('/' + file, whole.subarray(0, whole.length >> 1));
  }
  swapped.set('/' + EMPTY_PACK, Buffer.alloc(0));
};
const count = (rel) => {
  asked.set(rel, [...(asked.get(rel) || []), Date.now()]);
  if (rel === '/' + EMPTY_PACK && asked.get(rel).length > 1) swapped.delete(rel);
};

(async () => {
  fs.mkdirSync(out, { recursive: true });
  spoil();
  const server = await serve(build, { asked: count, swapped });
  const gate = browserOf(process.env.GAME_GATE);
  const { browser, adapter } = await openBrowser(() => connectTo(chromium, process.env.GAME_GATE));
  console.log('BROWSER ' + browser.version() + ' ' + gate.program + ', adapter ' + adapter.name);
  try {
    const context = await browser.newContext({ viewport: SIZE });
    await watchPage(context);
    await context.addInitScript(() => { window.__watchHud = true; });
    await mirrorFrames(context);
    const page = await context.newPage();
    await page.goto(withRenderer(server.url + '/index.html?planet=0&game=' + pack, 'webgpu'), { waitUntil: 'load', timeout: LOAD_MS });
    await page.waitForFunction(() => document.body.dataset.appState === 'Lobby', null, { timeout: LOAD_MS, polling: 250 });
    check(asked.get('/' + EMPTY_PACK).length === 2, 'the empty pack was asked for again and the lobby opened');
    await press(page, 'fill');
    await page.waitForFunction(() => /^HB{9}$/.test(document.body.dataset.lobbySeats || ''), null, { timeout: 60000, polling: 250 });
    await press(page, 'start');
    await page.waitForFunction(() => document.body.dataset.appState === 'Match', null, { timeout: LOAD_MS, polling: 250 });
    await page.waitForFunction(() => window.__scene && window.__scene.modelsPending === 0 && window.__scene.groundPainted && window.__scene.props === window.__scene.propsTotal, null, { timeout: LOAD_MS, polling: 500 });
    await page.waitForTimeout(BAD_FOR_MS);
    const bad = await scene(page);
    await page.screenshot({ path: path.join(out, 'broken.png') });
    const broken = [...EMPTY, ...CUT].map(modelOf);
    check(broken.every((name) => bad.missingModels.includes(name)), 'the page counts the broken models: ' + bad.missingModels.join(', '));
    check(bad.unitsStandingIn > 0, bad.unitsStandingIn + ' units stand in as figures');
    swapped.clear();
    const healed = Date.now();
    const whole = await page.waitForFunction(() => window.__scene.missingModels.length === 0 && window.__scene.unitsStandingIn === 0, null, { timeout: HEALED_WITHIN_MS, polling: 250 }).then(() => true, () => false);
    const seconds = Math.round((Date.now() - healed) / 100) / 10;
    await page.waitForTimeout(1000);
    const good = await scene(page);
    await page.screenshot({ path: path.join(out, 'healed.png') });
    await page.keyboard.down('Tab');
    await page.waitForTimeout(1500);
    await page.screenshot({ path: path.join(out, 'scoreboard.png') });
    await page.keyboard.up('Tab');
    check(whole, 'every model is there ' + seconds + ' s after the line healed, missing ' + good.missingModels.join(', ') + ', figures ' + good.unitsStandingIn);
    check(good.props === good.propsTotal && good.props === bad.props, 'the props stay ' + good.props + ' of ' + good.propsTotal);
    for (const file of [...EMPTY, ...CUT]) {
      const at = asked.get('/' + file);
      const pauses = at.slice(1).map((time, turn) => (time - at[turn]) / 1000).filter((pause) => pause > SAME_TRY_S);
      check(at.length >= LEAST_ASKED && pauses[1] > pauses[0], modelOf(file) + ' asked ' + at.length + ' times, pauses ' + pauses.map((pause) => pause.toFixed(1)).join(' ') + ' s');
    }
    fs.writeFileSync(path.join(out, 'bad-line.json'), JSON.stringify({ gate, adapter, bad, good, seconds, failures }, null, 1));
    await context.close();
  } finally {
    await browser.close().catch(() => null);
    await server.close();
  }
  console.log('BAD_LINE ' + (failures.length ? 'FAIL ' + failures.length : 'PASS'));
  process.exit(failures.length ? 1 : 0);
})().catch((error) => {
  console.log('BAD_LINE FAIL ' + (error.stack || error));
  process.exit(1);
});
