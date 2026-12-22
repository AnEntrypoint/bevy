const page = await context.newPage();
const url = new URL(probeEnv.URL);
const dir = probeEnv.SHOT_DIR || null;
const tag = (url.pathname.split('/').filter(Boolean)[1] || 'page') + '-' + (url.search.replace(/^\?/, '').replace(/[^a-z0-9=]+/gi, '_') || 'plain') + '-' + probeEnv.GPU;
const hold = Number(probeEnv.HOLD_MS || 36000);
const warmup = Number(probeEnv.SETTLE_MS || 5000);
const playing = url.pathname.includes('/game/');
const view = playing ? { width: 1280, height: 720 } : { width: 960, height: 600 };
const readState = () => page.evaluate(() => { try { return JSON.parse((document.getElementById('app-status') || document.body).dataset.planetState || '{}'); } catch (e) { return {}; } });
const openMatch = async () => {
  const press = async (name) => {
    const [x, y, width, height] = JSON.parse(await page.evaluate(() => document.body.dataset.rects || '{}'))[name];
    await page.mouse.click(x + width / 2, y + height / 2);
    await new Promise((r) => setTimeout(r, 2000));
  };
  await page.waitForFunction(() => JSON.parse(document.body.dataset.rects || '{}').start, null, { timeout: 120000, polling: 250 });
  await press('fill');
  await press('start');
  await page.waitForFunction(() => { const state = JSON.parse(document.body.dataset.planetState || '{}'); return state.held === false && state.lod.firstViewDone; }, null, { timeout: 200000, polling: 500 });
};
await page.setViewportSize(view);
const opened = Date.now();
await page.goto(probeEnv.URL, { waitUntil: 'load', timeout: 60000 });
await page.bringToFront();
let ready = false;
while (Date.now() - opened < 150000) {
  ready = await page.evaluate(() => (document.getElementById('app-status') || document.body).dataset.appReady === 'true' || Boolean(window.__bevyPanic));
  if (ready) break;
  await new Promise((r) => setTimeout(r, 250));
}
const land = playing && ready ? await openMatch().then(() => null, (error) => String(error && error.message || error).split('\n')[0]) : null;
if (land) ready = false;
const readyAt = Date.now();
const box = await page.evaluate((view) => { const c = document.getElementById('bevy-canvas'); const r = c.getBoundingClientRect(); return { x: Math.max(0, r.x), y: Math.max(0, r.y), width: Math.min(r.width, view.width), height: Math.min(r.height, view.height - Math.max(0, r.y)) }; }, view);
const samples = [];
let shot = 0;
while (Date.now() - readyAt < hold) {
  const lod = (await readState()).lod || null;
  const at = Date.now() - readyAt;
  if (lod && typeof lod.holes === 'number') samples.push([at, lod.holes, lod.visibleLeaves, lod.livePatches, typeof lod.overlaps === 'number' ? lod.overlaps : null, lod.drawnPatches ?? null, typeof lod.nearDeficit === 'number' ? lod.nearDeficit : null, lod.nearExpected ?? null, lod.nearDrawn ?? null, typeof lod.nearStalled === 'number' ? lod.nearStalled : null, lod.nearAhead ?? null, lod.built ?? null]);
  if (dir && at >= shot * 3000) {
    await page.screenshot({ path: dir + '/' + tag + '-' + String(shot).padStart(2, '0') + '.png', clip: box }).catch(() => null);
    shot += 1;
  }
  await new Promise((r) => setTimeout(r, 1000));
}
const panic = await page.evaluate(() => window.__bevyPanic || null);
await page.close();
const counted = samples.filter(([at, , visible]) => at >= warmup && visible > 0);
const fractions = counted.map(([, holes, visible]) => holes / visible);
const worst = fractions.length ? Math.max(...fractions) : null;
const mean = fractions.length ? fractions.reduce((a, b) => a + b, 0) / fractions.length : null;
const held = Number(probeEnv.HOLD_SAMPLES || 3);
const runs = fractions.slice(held - 1).map((_, index) => Math.min(...fractions.slice(index, index + held)));
const sustained = runs.length ? Math.max(...runs) : worst;
const nearWarmup = Number(new URL(probeEnv.URL).searchParams.get('_nearwarmup') ?? probeEnv.NEAR_WARMUP_MS ?? 15000);
const nearAfter = samples.filter((sample) => sample[0] >= nearWarmup && sample[9] !== null);
const heldFor = (rows, column) => rows.slice(held - 1).map((_, index) => Math.min(...rows.slice(index, index + held).map((sample) => sample[column])));
const nearRuns = heldFor(nearAfter, 6);
const stalledRuns = heldFor(nearAfter, 9);
const aheadRuns = heldFor(nearAfter, 10);
const near = { published: samples.some((sample) => sample[9] !== null), stalled: nearAfter.filter((sample) => sample[9] > 0).length, stalledHeld: stalledRuns.length ? Math.max(...stalledRuns) : null, aheadHeld: aheadRuns.length ? Math.max(...aheadRuns) : null, aheadMost: nearAfter.length ? Math.max(...nearAfter.map((sample) => sample[10])) : null, built: nearAfter.length ? nearAfter.at(-1)[11] - nearAfter[0][11] : null, samples: nearAfter.length, short: nearAfter.filter((sample) => sample[6] > 0).length, sustained: nearRuns.length ? Math.max(...nearRuns) : null, worst: nearAfter.length ? Math.max(...nearAfter.map((sample) => sample[6])) : null, levels: nearAfter.slice(-6).map((sample) => sample[8] + '/' + sample[7]) };
const overlapCounts = samples.map((sample) => sample[4]).filter((count) => count !== null);
const overlaps = { published: overlapCounts.length > 0 && overlapCounts.length === samples.length, samples: overlapCounts.length, overlapping: overlapCounts.filter((count) => count > 0).length, most: overlapCounts.length ? Math.max(...overlapCounts) : null };
return 'RESULT ' + JSON.stringify({ tag, ready, ...(land && { why: 'the match drew no land: ' + land }), panic, overlaps, near, published: samples.length > 0, counted: counted.length, worst: worst === null ? null : +worst.toFixed(4), sustained: sustained === null ? null : +sustained.toFixed(4), mean: mean === null ? null : +mean.toFixed(4), mostLive: Math.max(0, ...samples.map((s) => s[3])), samples: samples.map(([at, holes, visible, , overlapping, , deficit]) => [Math.round(at / 100) / 10, holes, visible, overlapping, deficit]) });
