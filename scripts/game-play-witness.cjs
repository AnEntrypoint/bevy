const fs = require('fs');
const [pageUrl, dbgPort, outDir] = process.argv.slice(2);
const { watchPage, withRenderer } = require('./lib/game-renderer.cjs');
const wanted = process.env.GAME_RENDERER || '';
const url = wanted ? withRenderer(pageUrl, wanted) : pageUrl;
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const MAP = [340, 16, 924, 688];
const LONGEST_START_MS = 30000;
const parseUnits = (s) => (s || '').split(';').filter(Boolean).map((t) => { const [id, x, y, hp, structure, kind] = t.split(':').map(Number); return { id, x, y, hp, structure: structure === 1, kind }; });
const parseBounds = (s) => (s || '').split(',').map(Number);
const parseLabels = (s) => (s || '').split('|');
const board = (b) => { const aspect = Math.max(1, b[2] - b[0]) / Math.max(1, b[3] - b[1]); let w, h; if (aspect * MAP[3] > MAP[2]) { w = MAP[2]; h = MAP[2] / aspect; } else { h = MAP[3]; w = MAP[3] * aspect; } return [MAP[0] + (MAP[2] - w) / 2, MAP[1] + (MAP[3] - h) / 2, w, h]; };
const toScreen = (b, x, y) => { const r = board(b); return [r[0] + (x - b[0]) / Math.max(1, b[2] - b[0]) * r[2], r[1] + (y - b[1]) / Math.max(1, b[3] - b[1]) * r[3]]; };
const openBoard = async (page) => {
  await page.keyboard.press('KeyO');
  return page.waitForFunction((map) => JSON.stringify(JSON.parse(document.body.dataset.rects || '{}').map) === map, JSON.stringify(MAP), { timeout: 10000, polling: 100 }).then(() => true, () => false);
};
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  await require('./blank-pages.cjs').closeBlankPages(context);
  const page = await context.newPage();
  await watchPage(page);
  const errors = [];
  page.on('pageerror', (e) => errors.push('pageerror ' + e.message));
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  const ready = await page.waitForFunction(() => document.body.dataset.appReady === 'true', null, { timeout: 240000, polling: 500 }).then(() => true, () => false);
  await wait(5000);
  const read = () => page.evaluate(() => ({ ...document.body.dataset })).catch((e) => ({ evalError: e.message }));
  const shot = async (name) => { const p = `${outDir}/${name}.png`; await page.screenshot({ path: p }); return p; };
  const steps = [];
  const failures = [];
  if (!ready) failures.push('app never reported ready');
  let s = await read();
  if (wanted && s.renderer !== wanted) failures.push('the page loaded ' + s.renderer + ' instead of ' + wanted + ': ' + (s.rendererReason || ''));
  const rects = JSON.parse(s.rects || '{}');
  const c = (r) => ({ x: r[0] + r[2] / 2, y: r[1] + r[3] / 2 });
  await page.mouse.click(c(rects.fill).x, c(rects.fill).y); await wait(1200);
  s = await read();
  if (!parseLabels(s.labels).includes('seat 9: bot')) failures.push('bots not filled');
  await page.mouse.click(c(rects.start).x, c(rects.start).y);
  await page.waitForFunction(() => document.body.dataset.appState === 'Match', null, { timeout: LONGEST_START_MS, polling: 200 }).catch(() => {});
  await wait(3000);
  s = await read();
  if (s.appState !== 'Match') failures.push('no match: ' + s.appState);
  if (!(await openBoard(page))) failures.push('M did not open the full board');
  await wait(1500);
  s = await read();
  const b = parseBounds(s.bounds);
  const mine = parseUnits(s.localUnits).filter((u) => !u.structure);
  steps.push({ name: 'match', shot: await shot('10-match') });
  if (mine.length === 0) failures.push('no local units');
  if (mine.length) {
    const target = mine[0];
    const [sx, sy] = toScreen(b, target.x, target.y);
    await page.mouse.click(sx, sy); await wait(800);
    s = await read();
    steps.push({ name: 'click-select', shot: await shot('11-click-select'), selected: s.selected });
    if (s.selected !== '1') failures.push('click did not select exactly one unit: ' + s.selected);
  }
  if (mine.length) {
    await page.evaluate(() => { document.body.dataset.pause = '1'; });
    await wait(400);
    s = await read();
    const fresh = parseUnits(s.localUnits).filter((u) => !u.structure);
    const xs = fresh.map((u) => toScreen(b, u.x, u.y));
    const x0 = Math.min(...xs.map((p) => p[0])) - 14, x1 = Math.max(...xs.map((p) => p[0])) + 14;
    const y0 = Math.min(...xs.map((p) => p[1])) - 14, y1 = Math.max(...xs.map((p) => p[1])) + 14;
    const r = board(b);
    await page.mouse.move(Math.max(r[0] + 1, x0), Math.max(r[1] + 1, y0));
    await page.mouse.down();
    await page.mouse.move(Math.min(r[0] + r[2] - 1, x1), Math.min(r[1] + r[3] - 1, y1), { steps: 12 });
    await wait(300);
    await page.mouse.up(); await wait(800);
    s = await read();
    await page.evaluate(() => { document.body.dataset.pause = '0'; });
    const inside = fresh.filter((u, k) => xs[k][0] >= x0 && xs[k][0] <= x1 && xs[k][1] >= y0 && xs[k][1] <= y1);
    steps.push({ name: 'drag-select', shot: await shot('12-drag-select'), selected: s.selected, selectedIds: s.selectedIds, expected: inside.length, box: { x0, y0, x1, y1, board: board(b) }, units: fresh.map((u, k) => ({ id: u.id, x: u.x, y: u.y, sx: xs[k][0], sy: xs[k][1], inBox: xs[k][0] >= x0 && xs[k][0] <= x1 && xs[k][1] >= y0 && xs[k][1] <= y1 })) });
    if (Number(s.selected) !== inside.length) failures.push(`drag selected ${s.selected}, expected ${inside.length}`);
  }
  const hpAt = (list, id) => (list.find((u) => u.id === id) || {}).hp;
  const baseline = parseUnits(s.localUnits);
  let lastOutcome = '';
  let dropped = null;
  await page.evaluate(() => { document.body.dataset.attack = '1'; });
  await wait(500);
  const deadline = Date.now() + 60000;
  while (Date.now() < deadline) {
    await wait(3000);
    s = await read();
    lastOutcome = s.outcome || '';
    const now = parseUnits(s.localUnits);
    if (!dropped) { const hit = baseline.find((u) => { const h = hpAt(now, u.id); return h !== undefined && h < u.hp; }); if (hit) dropped = { id: hit.id, from: hit.hp, to: hpAt(now, hit.id) }; }
    if (lastOutcome) break;
  }
  let scripted = false;
  if (!lastOutcome) {
    scripted = true;
    await page.evaluate(() => { document.body.dataset.retire = '1'; });
    await wait(3000);
    s = await read();
    lastOutcome = s.outcome || '';
  }
  steps.push({ name: 'fight', shot: await shot('13-fight'), hpDrop: dropped, scripted, outcomeFired: lastOutcome });
  if (!dropped) failures.push('no local unit lost hit points during the match');
  if (!lastOutcome) failures.push('no outcome, even after the scripted end');
  await wait(1500);
  s = await read();
  steps.push({ name: 'outcome', shot: await shot('14-outcome'), outcome: s.outcome, appState: s.appState });
  if (s.appState !== 'Over') failures.push('state is not Over: ' + s.appState);
  const ok = ready && failures.length === 0 && !errors.some((e) => e.startsWith('pageerror'));
  fs.writeFileSync(`${outDir}/play-witness.json`, JSON.stringify({ url, ready, ok, failures, steps, errors: errors.slice(0, 20) }, null, 2));
  console.log('PLAY_WITNESS ok', ok, 'outcome', lastOutcome, 'failures', JSON.stringify(failures));
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
  process.exit(ok ? 0 : 2);
})().catch((e) => { console.error('FAILED ' + e.message); process.exit(1); });
