const fs = require('fs');
const [pageUrl, dbgPort, outDir] = process.argv.slice(2);
const { watchPage, withRenderer } = require('./lib/game-renderer.cjs');
const wanted = process.env.GAME_RENDERER || '';
const url = wanted ? withRenderer(pageUrl, wanted) : pageUrl;
const { chromium } = require('/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const parseUnits = (s) => (s || '').split(';').filter(Boolean).map((t) => { const [id, x, y, hp, structure, kind, ordKind, tx, ty, routed, attacking, blocked] = t.split(':').map(Number); return { id, x, y, hp, structure: structure === 1, kind, order: { kind: ordKind, tx, ty, routed: routed === 1, attacking: attacking === 1, blocked: blocked === 1 } }; });
const parseBounds = (s) => (s || '').split(',').map(Number);
const parseLabels = (s) => (s || '').split('|');
const { execFileSync } = require('child_process');
const MAP = [340, 16, 924, 688];
const toScreen = (b, x, y) => { const r = board(b); return [r[0] + (x - b[0]) / Math.max(1, b[2] - b[0]) * r[2], r[1] + (y - b[1]) / Math.max(1, b[3] - b[1]) * r[3]]; };
const board = (b) => { const aspect = Math.max(1, b[2] - b[0]) / Math.max(1, b[3] - b[1]); let w, h; if (aspect * MAP[3] > MAP[2]) { w = MAP[2]; h = MAP[2] / aspect; } else { h = MAP[3]; w = MAP[3] * aspect; } return [MAP[0] + (MAP[2] - w) / 2, MAP[1] + (MAP[3] - h) / 2, w, h]; };
const openBoard = async (page) => {
  await page.keyboard.press('KeyM');
  return page.waitForFunction((map) => JSON.stringify(JSON.parse(document.body.dataset.rects || '{}').map) === map, JSON.stringify(MAP), { timeout: 10000, polling: 100 }).then(() => true, () => false);
};
const ARRIVE_RADIUS = 3;
const snapCell = (flags, cx, cy) => {
  const [w, h, cells] = flags.split(';');
  const W = Number(w), H = Number(h);
  const open = (x, y) => x >= 0 && y >= 0 && x < W && y < H && cells[y * W + x] === '0';
  for (let r = 0; r <= 6; r++) for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) {
    if (Math.max(Math.abs(dx), Math.abs(dy)) === r && open(cx + dx, cy + dy)) return [cx + dx, cy + dy];
  }
  return null;
};
(async () => {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${dbgPort}`);
  const context = browser.contexts()[0] ?? await browser.newContext();
  await require('./blank-pages.cjs').closeBlankPages(context);
  const page = await context.newPage();
  await watchPage(page);
  const errors = [];
  page.on('pageerror', (e) => errors.push('pageerror ' + e.message));
  page.on('response', (r) => { if (r.status() >= 400) errors.push(`http ${r.status()} ${r.url()}`); });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(url, { waitUntil: 'load', timeout: 120000 });
  const ready = await page.waitForFunction(() => document.body.dataset.appReady === 'true', null, { timeout: 240000, polling: 500 }).then(() => true, () => false);
  await wait(6000);
  const read = () => page.evaluate(() => ({ ...document.body.dataset })).catch((e) => ({ evalError: e.message }));
  const steps = [];
  const shot = async (name) => { const p = `${outDir}/${name}.png`; await page.screenshot({ path: p }); return p; };
  const failures = [];
  const center = (r) => ({ x: r[0] + r[2] / 2, y: r[1] + r[3] / 2 });
  let s = await read();
  if (wanted && s.renderer !== wanted) failures.push('the page loaded ' + s.renderer + ' instead of ' + wanted + ': ' + (s.rendererReason || ''));
  steps.push({ name: 'lobby', shot: await shot('01-lobby') });
  const rects = JSON.parse(s.rects || '{}');
  if (!rects.fill) failures.push('no rects published');
  if (rects.fill) {
    const c = center(rects.fill);
    await page.mouse.click(c.x, c.y);
    await wait(1500);
    s = await read();
    const labels = parseLabels(s.labels);
    steps.push({ name: 'filled', shot: await shot('02-filled') });
    if (!labels.includes('seat 0: player')) failures.push('seat 0 is not the player after fill');
    if (!labels.includes('seat 9: bot')) failures.push('fill with bots did not fill seat 9');
    const remove9 = center(rects.remove9);
    await page.mouse.click(remove9.x, remove9.y);
    await wait(1500);
    s = await read();
    const after = parseLabels(s.labels);
    steps.push({ name: 'removed', shot: await shot('03-removed') });
    if (!after.includes('seat 9: open')) failures.push('remove bot did not free seat 9');
    const start = center(rects.start);
    await page.mouse.click(start.x, start.y);
    await wait(3000);
    s = await read();
    steps.push({ name: 'started', shot: await shot('04-match'), appState: s.appState, tick: s.tick });
    if (s.appState !== 'Match') failures.push('start did not enter the match: ' + s.appState);
    const b = parseBounds(s.bounds);
    const mine = parseUnits(s.localUnits);
    if (mine.length === 0) failures.push('the player has no units');
    const verdicts = [];
    if (!(await openBoard(page))) failures.push('M did not open the full board');
    if (mine.length) {
      const flagsAtStart = s.flags || '';
      const target = mine.reduce((best, u) => (u.hp > (best ? best.hp : -1) ? u : best), null);
      const sx = MAP[0] + (target.x - b[0]) / Math.max(1, b[2] - b[0]) * MAP[2];
      const sy = MAP[1] + (target.y - b[1]) / Math.max(1, b[3] - b[1]) * MAP[3];
      const tx = Math.min(MAP[0] + MAP[2] - 40, Math.max(MAP[0] + 40, sx + 90));
      const ty = Math.min(MAP[1] + MAP[3] - 40, Math.max(MAP[1] + 40, sy + 60));
      const tEng = [Math.floor(b[0] + (tx - MAP[0]) / MAP[2] * (b[2] - b[0])), Math.floor(b[1] + (ty - MAP[1]) / MAP[3] * (b[3] - b[1]))];
      fs.writeFileSync(`${outDir}/terrain.txt`, s.flags || '');
      await page.evaluate(() => { window.__trace = []; const f = () => { window.__trace.push([document.body.dataset.tick, document.body.dataset.localUnits]); requestAnimationFrame(f); }; f(); });
      const hero = target;
      const [hx, hy] = toScreen(b, hero.x, hero.y);
      await page.mouse.click(hx, hy);
      await wait(800);
      const picked = await read();
      const selectedIds = (picked.selectedIds || '').split(',').filter(Boolean).map(Number);
      if (selectedIds.length !== 1 || selectedIds[0] !== hero.id) failures.push('the click did not select the hero alone: ' + (picked.selectedIds || 'none'));
      const ordered = [hero];
      await page.mouse.click(tx, ty);
      const snapped = snapCell(flagsAtStart, tEng[0], tEng[1]) || tEng;
      const near = (v) => Math.hypot(v.x - snapped[0], v.y - snapped[1]) <= ARRIVE_RADIUS;
      const arrived = new Set();
      const lastSeen = {};
      const deadline = Date.now() + 60000;
      let now = [];
      while (Date.now() < deadline) {
        await wait(2000);
        now = parseUnits((await read()).localUnits);
        for (const u of ordered) {
          const v = now.find((n) => n.id === u.id);
          if (v && near(v)) arrived.add(u.id);
          if (v) lastSeen[u.id] = { x: v.x, y: v.y, t: Date.now() };
        }
        if (ordered.every((u) => arrived.has(u.id) || !now.find((n) => n.id === u.id))) break;
      }
      const trace = await page.evaluate(() => window.__trace || []);
      fs.writeFileSync(`${outDir}/move-trace.json`, JSON.stringify({ target: tEng, ordered: ordered.map((u) => u.id), frames: trace }));
      await page.evaluate(() => { document.body.dataset.pause = '1'; });
      await wait(800);
      s = await read();
      now = parseUnits(s.localUnits);
      for (const u of ordered) {
        const v = now.find((n) => n.id === u.id);
        if (!v) verdicts.push({ id: u.id, verdict: 'dead', hpBefore: u.hp, start: [u.x, u.y] });
        else if (arrived.has(u.id) || near(v)) verdicts.push({ id: u.id, verdict: 'arrived', hp: v.hp, start: [u.x, u.y], end: [v.x, v.y], distance: Math.round(Math.hypot(v.x - tEng[0], v.y - tEng[1])) });
        else if (v.x === u.x && v.y === u.y && v.order.blocked) verdicts.push({ id: u.id, verdict: 'sim-pinned', hp: v.hp, kind: v.kind, radius: 'see engine clearance rule', start: [u.x, u.y], end: [v.x, v.y], distance: Math.round(Math.hypot(v.x - tEng[0], v.y - tEng[1])) });
        else if (v.x === u.x && v.y === u.y) verdicts.push({ id: u.id, verdict: 'stalled', hp: v.hp, kind: v.kind, start: [u.x, u.y] });
        else verdicts.push({ id: u.id, verdict: 'not-arrived', hp: v.hp, start: [u.x, u.y], end: [v.x, v.y], distance: Math.round(Math.hypot(v.x - tEng[0], v.y - tEng[1])) });
      }
      const shotPath = await shot('05-moved');
      const all = (s.allUnits || '').split(';').filter(Boolean).map((t) => { const [id, x, y, hp, owner, , seen] = t.split(':').map(Number); return { id, x, y, hp, owner, seen: seen === 1 }; });
      const outside = all.filter((u) => u.x < b[0] || u.x > b[2] || u.y < b[1] || u.y > b[3]).map((u) => u.id);
      const px = (u) => { const r = board(b); return [Math.min(r[0] + r[2] - 4, Math.max(r[0] + 4, r[0] + (u.x - b[0]) / Math.max(1, b[2] - b[0]) * r[2])), Math.min(r[1] + r[3] - 4, Math.max(r[1] + 4, r[1] + (u.y - b[1]) / Math.max(1, b[3] - b[1]) * r[3]))]; };
      const picks = new Set((s.selectedIds || '').split(',').filter(Boolean).map(Number));
      const colourOf = (u) => (picks.has(u.id) ? [255, 255, 128] : u.owner === 0 ? [77, 242, 115] : [242, 89, 77]);
      const pts = all.filter((u) => u.seen || u.owner === 0).map((u) => { const [x, y] = px(u); return { id: u.id, x, y, rgb: colourOf(u) }; });
      const pointsPath = `${outDir}/unit-points.json`;
      fs.writeFileSync(pointsPath, JSON.stringify(pts));
      const sampled = JSON.parse(execFileSync('python3', ['scripts/game-unit-pixels.py', shotPath, pointsPath]).toString());
      const unmatched = sampled.filter((p) => !p.matched).map((p) => p.id);
      steps.push({ name: 'moved', shot: shotPath, bounds: b, board: board(b), target: tEng, snapped, arriveRadius: ARRIVE_RADIUS, tick: s.tick, verdicts, living: all.length, outsideBounds: outside, unmatchedPixels: unmatched, sample: sampled.slice(0, 12) });
      if (all.length === 0) failures.push('no living units published');
      if (outside.length) failures.push('units outside the map bounds: ' + outside.join(','));
      if (unmatched.length) failures.push('units not drawn at their position: ' + unmatched.join(','));
      const pinned = verdicts.filter((v) => v.verdict === 'sim-pinned');
      const bad = verdicts.filter((v) => v.verdict === 'stalled' || v.verdict === 'not-arrived');
      const arrivedCount = verdicts.filter((v) => v.verdict === 'arrived').length;
      if (arrivedCount === 0) failures.push('no ordered unit arrived at the target');
      if (pinned.length) steps.push({ name: 'pinned-report', units: pinned.map((v) => ({ id: v.id, at: v.end, target: tEng, note: 'stationary and blocked by the sim movement rule (axis-separated integration, no wall sliding); reported, not a witness failure' })) });
      if (bad.length) failures.push('ordered units did not arrive: ' + bad.map((v) => `${v.id} (${v.verdict})`).join(', '));
    }
  }
  if (!ready) failures.push('app never reported ready');
  if (errors.some((e) => e.startsWith('pageerror'))) failures.push('page error');
  const ok = failures.length === 0;
  fs.writeFileSync(`${outDir}/click-witness.json`, JSON.stringify({ url, ready, ok, failures, steps, errors: errors.slice(0, 40) }, null, 2));
  console.log('CLICK_WITNESS ok', ok, 'failures', JSON.stringify(failures));
  await page.close().catch(() => {});
  await browser.close().catch(() => {});
  process.exit(ok ? 0 : 2);
})().catch((e) => { console.error('FAILED ' + e.message); process.exit(1); });
