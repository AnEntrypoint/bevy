const fs = process.getBuiltinModule('fs');
const url = new URL(probeEnv.URL);
const dir = probeEnv.SHOT_DIR;
const scene = url.searchParams.get('_scene') || 'solo';
const tag = scene + '-' + probeEnv.GPU;
const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const problems = [];
const OPTIONAL = /status\.json|favicon/;
const open = async (address, name) => {
  const page = await context.newPage();
  page.on('console', (message) => {
    const text = message.text();
    if (/error|panic|invalid|lost/i.test(message.type() + ' ' + text) && !OPTIONAL.test(text + message.location()?.url) && problems.length < 40) problems.push(name + ': ' + text.replace(/\s+/g, ' ').slice(0, 700));
  });
  page.on('pageerror', (error) => problems.length < 40 && problems.push(name + ': ' + String(error).slice(0, 700)));
  await page.setViewportSize({ width: 960, height: 600 });
  await page.goto(address, { waitUntil: 'load', timeout: 60000 });
  const opened = Date.now();
  while (Date.now() - opened < 170000) {
    if (await page.evaluate(() => Boolean(window.__bevyPanic) || (document.getElementById('app-status')?.dataset.appReady === 'true' && Boolean(window.__planetLiving?.ready)))) break;
    await pause(500);
  }
  await page.evaluate(() => {
    const room = window.__planetRoom;
    if (!room) return;
    const own = room.takeInput;
    const hands = { right: 0, ahead: 0, look: [0, 0], run: 0, jump: 0, use: 0, tool: 0, heap: 0 };
    window.__hands = hands;
    room.takeInput = () => {
      own();
      const taken = [hands.right, hands.ahead, hands.look[0], hands.look[1], hands.run, hands.jump, hands.use, hands.tool, hands.heap, 0];
      hands.look = [0, 0];
      return taken;
    };
    const presented = [];
    const acquire = GPUCanvasContext.prototype.getCurrentTexture;
    GPUCanvasContext.prototype.getCurrentTexture = function () { presented.push(performance.now()); return acquire.call(this); };
    window.__presented = presented;
  });
  const uncovered = await page.evaluate(() => { const box = document.getElementById('bevy-canvas').getBoundingClientRect(); return [innerWidth - box.width, innerHeight - box.height].map(Math.round); });
  need(uncovered.every((px) => Math.abs(px) <= 1), name + ': the canvas leaves ' + uncovered.join(' x ') + ' px of the window empty');
  const see = () => page.evaluate(() => window.__planetLiving || null);
  const hands = (wanted) => page.evaluate((wanted) => Object.assign(window.__hands, wanted), wanted);
  const turned = (angle) => Math.atan2(Math.sin(angle), Math.cos(angle));
  const face = async (yaw, pitch) => {
    const { self } = await see();
    await hands({ look: [turned(yaw - self.yaw), pitch - self.pitch] });
    await pause(700);
  };
  const shot = async (label) => {
    await page.screenshot({ path: dir + '/' + tag + '-' + name + '-' + label + '.png' }).catch((error) => problems.push('shot ' + label + ': ' + error.message.slice(0, 200)));
  };
  const frames = async (label, ms) => {
    const times = await page.evaluate(async (ms) => { const from = window.__presented.length; await new Promise((done) => setTimeout(done, ms)); return window.__presented.slice(from); }, ms);
    const gaps = times.slice(1).map((time, i) => time - times[i]).filter((gap) => gap > 0.5).sort((a, b) => a - b);
    const at = (share) => gaps.length ? Math.round(gaps[Math.floor((gaps.length - 1) * share)] * 10) / 10 : null;
    timing[name + ' ' + label] = { frames: gaps.length, p50: at(0.5), p99: at(0.99), worst: at(1) };
  };
  const spotOf = async (names) => {
    const { near, self } = await see();
    const first = (near || []).find(([kind]) => names.test(kind));
    return first ? { kind: first[0], goal: { face: self.face, u: self.u + first[1], v: self.v + first[2], h: self.heightMm + first[3] } } : null;
  };
  const reach = async (names, stopMm, remembered = null) => {
    const found = (await spotOf(names)) || remembered;
    if (!found) return null;
    const { kind, goal } = found;
    let best = Infinity;
    for (let step = 0, stuck = 0; step < 60; step += 1) {
      const { self: now } = await see();
      const [du, dv] = [goal.u - now.u, goal.v - now.v];
      const away = Math.hypot(du, dv);
      if (away <= stopMm) { best = away; break; }
      stuck = away > best - 60 ? stuck + 1 : 0;
      best = Math.min(best, away);
      await hands({ look: [turned(Math.atan2(du, dv) - now.yaw), -0.08 - now.pitch], ahead: 1, right: stuck > 3 ? 1 : 0, jump: stuck > 5 ? 1 : 0 });
      await pause(Math.min(500, Math.max(120, (away - stopMm) / 4)));
    }
    await hands({ ahead: 0, right: 0, jump: 0 });
    await pause(400);
    const { self: there } = await see();
    await face(Math.atan2(goal.u - there.u, goal.v - there.v), -0.12);
    return { kind, awayMm: Math.round(best), goal };
  };
  const watchFire = () => page.evaluate(() => {
    const seen = [];
    const began = performance.now();
    window.__fireWatch = { seen, timer: setInterval(() => {
      const state = window.__planetLiving;
      if (state && seen.at(-1)?.[1] !== state.tick) seen.push([Math.round(performance.now() - began), state.tick, state.burning, state.alight, state.burntOut]);
    }, 100) };
  });
  const fireSeen = () => page.evaluate(() => {
    clearInterval(window.__fireWatch.timer);
    return window.__fireWatch.seen;
  });
  const use = async (tool, ms) => {
    await hands({ tool, use: 1 });
    await pause(ms);
    const lit = await page.evaluate(() => [...document.querySelectorAll('#living .tools [aria-pressed="true"]')].map((button) => button.textContent).join());
    need(lit === TOOL_NAMES[tool], name + ': the tool bar lights ' + lit + ' while ' + TOOL_NAMES[tool] + ' is in the hand');
    await hands({ use: 0 });
    await pause(500);
  };
  const aim = async (tool, downs = [0, -0.3, -0.55]) => {
    const { yaw, pitch } = (await see()).self;
    const looks = downs.flatMap((down) => [0, 0.08, -0.08, 0.18, -0.18, 0.3, -0.3, 0.5, -0.5, 0.8, -0.8, 1.1, -1.1].map((aside) => [aside, down]));
    for (const [aside, down] of looks) {
      await face(yaw + aside, pitch + down);
      const before = (await see()).strikes;
      await use(tool, 1100);
      if ((await see()).strikes !== before) return aside;
    }
    need(false, name + ': no blow of ' + TOOL_NAMES[tool] + ' found the thing in front of the player');
    return null;
  };
  const wade = async (yaw, low, high, ms) => {
    const began = Date.now();
    for (let steady = 0, stuck = 0, before = null; Date.now() - began < ms;) {
      const state = await see();
      const [now, depth] = [state.self, state.wadingMm ?? -1];
      if (depth >= low && depth <= high) {
        steady += 1;
        if (steady === 2) return depth;
        await pause(600);
        continue;
      }
      steady = 0;
      stuck = before && Math.hypot(now.u - before.u, now.v - before.v) < 150 ? stuck + 1 : 0;
      before = now;
      const above = now.heightMm - state.tideMm;
      await hands({ look: [turned(yaw - now.yaw), -0.15 - now.pitch], ahead: depth > high ? -1 : 1, right: stuck > 1 ? 1 : 0, jump: stuck > 3 ? 1 : 0 });
      await pause(above > 1500 ? 1200 : above > 500 ? 600 : 220);
      await hands({ ahead: 0, right: 0, jump: 0 });
      await pause(600);
    }
    return null;
  };
  return { page, name, see, hands, face, shot, frames, spotOf, reach, watchFire, fireSeen, use, wade, aim };
};
const timing = {};
const did = {};
const TREES = /palm|pine|almond|wood|mangrove|tree/i;
const LOOSE = /^(barrel|log|crate|coconut|buoy)$/;
const BURNS_FOR_MS = 20000;
const DIG = 0, CHOP = 1, LIGHT = 2, DOUSE = 3;
const TOOL_NAMES = ['Dig', 'Chop', 'Light', 'Douse'];
const OVER_A_STUMP_LAST = [-0.3, -0.55, 0];
const failures = [];
const need = (ok, why) => { if (!ok) failures.push(why); };
const until = async (test, ms) => { const began = Date.now(); while (Date.now() - began < ms) { if (await test()) return true; await pause(400); } return false; };
const brief = (state) => state && { tick: state.tick, hash: state.hash, broken: state.broken, burning: state.burning, dug: state.dugChunks, repairs: state.repairs, alight: state.alight, burntOut: state.burntOut, refusals: state.refusals, refusedFor: state.refusedFor, players: state.players.length, lagMs: state.lagMs, near: (state.near || []).slice(0, 14).map(([kind, u, v]) => kind + '@' + Math.round(Math.hypot(u, v) / 100) / 10) };

const solo = async () => {
  const me = await open(url.href, 'one');
  const start = await me.see();
  need(start?.ready, 'the player never stood in the world');
  if (!start?.ready) { await me.shot('stuck'); return me; }
  did.start = brief(start);
  const strewn = await me.spotOf(LOOSE);
  await pause(6000);
  const { self } = await me.see();
  for (let turn = 0; turn < 6; turn += 1) {
    await me.face(self.yaw + turn * Math.PI / 3, -0.1);
    await pause(1500);
    await me.shot('look' + turn);
  }
  const help = await me.page.evaluate(() => Number(getComputedStyle(document.querySelector('#living .hint')).opacity));
  need(help < 0.05, 'the help text still covers the picture');
  await me.frames('standing', 6000);
  await me.face(self.yaw, -1.0);
  await me.use(DIG, 5000);
  await me.frames('after digging', 3000);
  await me.shot('dug');
  did.dug = brief(await me.see());
  need(did.dug.dug > 0, 'digging moved no sand');
  did.tree = await me.reach(TREES, 1500);
  await me.shot('tree');
  await me.aim(CHOP);
  await me.use(CHOP, 6000);
  await me.shot('notch');
  await me.use(CHOP, 24000);
  await me.shot('felling');
  await pause(6000);
  await me.face((await me.see()).self.yaw, -0.45);
  await me.shot('felled');
  did.chopped = brief(await me.see());
  need(did.chopped.broken > 0, 'chopping broke nothing');
  did.fuel = await me.reach(TREES, 1500);
  await me.watchFire();
  await me.aim(LIGHT, OVER_A_STUMP_LAST);
  await me.use(LIGHT, 2500);
  const released = await me.page.evaluate(() => window.__fireWatch.seen.length);
  for (const [i, ms] of [3000, 9000, 14000].entries()) { await pause(ms); await me.shot('fire' + i); }
  await me.frames('beside a fire', 6000);
  did.burnt = brief(await me.see());
  const flames = await me.fireSeen();
  const caught = flames.find((sample) => sample[3] > 0);
  const after = flames.slice(released);
  const lastAlight = after.findLast((sample) => sample[3] > 0);
  const burnedMs = lastAlight && after.length ? lastAlight[0] - after[0][0] : 0;
  did.fire = { caughtMs: caught?.[0] ?? null, burnedMs, mostAlight: Math.max(0, ...flames.map((sample) => sample[3])), samples: flames.filter((_, i) => i % 10 === 0) };
  need(caught, 'the torch never set anything alight');
  need(!caught || burnedMs >= BURNS_FOR_MS, 'the fire caught and went out ' + burnedMs + ' ms after the torch left');
  await me.use(DOUSE, 4000);
  await me.shot('doused');
  if (strewn) await me.reach(/^$/, 1200, strewn);
  did.loose = await me.reach(LOOSE, 1200);
  need(!strewn || did.loose, 'the ' + strewn?.kind + ' seen at the start is not where it lay');
  await me.shot('loose');
  await me.hands({ ahead: 1 }); await pause(1500); await me.hands({ ahead: 0 });
  if (did.loose) {
    const pushed = await me.spotOf(LOOSE);
    did.loose.pushedMm = pushed && Math.round(Math.hypot(pushed.goal.u - did.loose.goal.u, pushed.goal.v - did.loose.goal.v));
  }
  await me.shot('pushed');
  did.soft = await me.reach(/soft/, 2200);
  await me.shot('soft');
  await me.use(CHOP, 3000);
  await me.shot('softcut');
  const sea = self.yaw + Math.PI;
  did.wadingMm = await me.wade(sea, 100, 400, 90000);
  need(did.wadingMm !== null, 'no place found in water 100 to 400 mm deep');
  await me.face(sea, -0.15);
  const shore = () => me.page.evaluate(() => JSON.parse(document.getElementById('app-status')?.dataset.shore || 'null'));
  const shown = await until(async () => { const state = await shore(); return state?.drawn && state.strength > 0.9; }, 20000);
  did.shore = await shore();
  need(shown, 'no near waves at the shore: ' + JSON.stringify(did.shore));
  await me.shot('shore0'); await pause(1700); await me.shot('shore1'); await pause(1700); await me.shot('shore2');
  await me.frames('at the shore', 6000);
  await me.face(sea, -0.7);
  await me.shot('swash');
  for (const [i, side] of [1, -1].entries()) {
    await me.face(sea + side * Math.PI / 2, -0.1);
    await me.shot('along' + 2 * i); await pause(1700); await me.shot('along' + (2 * i + 1));
  }
  await me.face(sea, -0.1);
  await me.hands({ ahead: 1 });
  const under = async () => { const state = await me.see(); did.underMm = state.wadingMm; return state.wadingMm > 1750; };
  did.under = await until(under, 25000);
  await me.shot('under');
  await me.hands({ ahead: 0 });
  did.end = brief(await me.see());
  return me;
};

const pair = async () => {
  const host = await open(url.href + '&role=host&name=ann', 'host');
  const guest = await open(url.href + '&name=ben', 'guest');
  const met = await until(async () => { const state = await guest.see(); return state?.joined && state.players.length > 0; }, 60000);
  need(met, 'the guest never joined the host');
  if (!met) { await host.shot('alone'); await guest.shot('alone'); return guest; }
  const other = async (viewer) => { const state = await viewer.see(); return state.self; };
  const [a, b] = [await other(host), await other(guest)];
  const toHost = Math.atan2(a.u - b.u, a.v - b.v);
  await guest.face(toHost, -0.05);
  await host.face(toHost + Math.PI, -0.05);
  await pause(1500);
  await guest.shot('sees-host');
  await host.shot('sees-guest');
  await host.hands({ ahead: 0, right: 1 }); await pause(1200);
  await guest.shot('host-walks');
  await host.hands({ right: 0 });
  const tree = await guest.reach(TREES, 1500);
  await guest.aim(CHOP);
  await guest.use(CHOP, 14000);
  await host.face((await host.see()).self.yaw, -1.0);
  await host.use(DIG, 3000);
  await pause(3000);
  await guest.shot('after');
  await host.shot('after');
  let same = null;
  await until(async () => { const [x, y] = [await host.see(), await guest.see()]; same = JSON.stringify(x.parts.filter(([part]) => part !== 'clock')) === JSON.stringify(y.parts.filter(([part]) => part !== 'clock')); return same; }, 20000);
  did.tree = tree;
  did.host = brief(await host.see());
  did.guest = brief(await guest.see());
  need(same, 'the two worlds differ');
  need(did.guest.broken > 0 && did.host.broken > 0, 'a tree chopped by the guest is not broken on both pages');
  need(did.guest.dug > 0, 'sand dug by the host is not dug for the guest');
  return guest;
};

let last = null;
try {
  last = await (scene === 'pair' ? pair() : solo());
} catch (error) {
  failures.push('the script stopped: ' + String(error && error.message || error).split('\n')[0].slice(0, 400));
}
const finalPage = last?.page || context.pages()[0];
const ending = await finalPage?.evaluate(() => ({ panic: window.__bevyPanic || null, unlisted: window.__unlistedShaderKeys || '', keys: window.__shaderKeys || '', ready: document.getElementById('app-status')?.dataset.appReady === 'true' })).catch(() => null);
if (ending?.keys) fs.writeFileSync(dir + '/' + tag + '.keys.txt', ending.keys);
need(!ending?.panic, 'panic ' + ending?.panic);
need(!problems.length, problems.length + ' errors in the console, first: ' + problems[0]);
fs.writeFileSync(dir + '/' + tag + '.json', JSON.stringify({ failures, problems, did, timing, unlisted: ending?.unlisted?.split('\n') }, null, 1));
return 'RESULT ' + JSON.stringify({ scenario: scene, ready: ending?.ready ?? false, pass: failures.length === 0, failures: failures.map((text) => text.slice(0, 500)), did, timing });
