'use strict';
const fs = require('fs');
const { HEADLESS } = require('./lib/browser-window.cjs');
const net = require('net');
const os = require('os');
const path = require('path');
const { spawn } = require('child_process');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core'); } })();
const { serve } = require('./static-serve.cjs');
const { mirrorFrames, openBrowser } = require('./kaggle/browser.cjs');
const { connectTo } = require('./lib/gate-browser.cjs');

const [buildArg, outArg] = process.argv.slice(2);
if (!buildArg || !outArg) {
  console.error('usage: game-full-match-witness.cjs <game build dir> <out dir>');
  process.exit(2);
}
const build = path.resolve(buildArg);
const out = path.resolve(outArg);
const shotsDir = path.join(out, 'shots');

const MINUTE = 60000;
const MATCH_MS = Number(process.env.FULL_MATCH_MINUTES || 12) * MINUTE;
const LOAD_MS = 5 * MINUTE;
const DRAFT_MS = 3 * MINUTE;
const START_MS = 2 * MINUTE;
const PROFILE_MS = 20000;
const SCENE_MS = 4 * MINUTE;
const CLOSING_MS = 3 * MINUTE;
const RUN_MS = LOAD_MS + DRAFT_MS + START_MS + SCENE_MS + MATCH_MS + CLOSING_MS;
const ANSWER_MS = 20000;
const SHOT_MS = 30000;
const SHOT_EVERY_MS = 30000;
const POLL_MS = 120;
const TICKS_PER_SECOND = 16;
const MIN_TICK_SHARE = Number(process.env.FULL_MATCH_MIN_TICK_SHARE || 0.9);
const MAX_P99_MS = Number(process.env.FULL_MATCH_MAX_P99_MS || 0);
const LONGEST_KEPT = 10;
const NEAR_FRAME_MS = 1000;
const BLANK_SHOT_BYTES = 20000;
const RETURN_TICKS = 300 * 16;
const FRIEND_SIZE = { width: 320, height: 180 };
const FRIEND_TICKS = 2 * 16;
const PEER_ARGS = ['--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection', '--disable-features=WebRtcHideLocalIpsWithMdns'];
const RELAY_PORT = Number(process.env.RELAY_PORT || 8137);
const RESULT_TABS = ['Overview', 'Scoreboard', 'Graphs', 'Mvp'];
const VERDICTS = { true: 'Victory', false: 'Defeat', null: 'Match over' };
const SIDES = ['The Sentinel', 'The Scourge'];
const TIP_LAYER = 50;
const OTHER_WINDOWS = /^(Toggle|CloseShown|CloseFight|Buyback|Cast|Item)\(?/;
const SINGLE_DRAFT = 2;
const DRAFT_MODES = 6;
const DRAFT_TRIES = 6;
const UNIT_TARGETS = [1, 3];
const POINT_TARGETS = [2, 3];
const FIXED_ONE = 65536;
const ITEM_KEYS = ['z', 'x', 'c', 'v', 'b', 'n'];
const BROWSER_KEYS = ['n', 't', 'w', 'q'];
const STARTERS = ['enchanted_mango', 'faerie_fire', 'clarity', 'flask', 'tango'];
const SIZE = { width: 1280, height: 720 };
const OTHER_SIZE = { width: 1600, height: 900 };
const CHAT_LINE = 'good luck everyone';
const HARMLESS = /Using exceptions for control flow/;
const PANIC = /panicked at|RuntimeError: unreachable/;
const GPU_ARGS = {
  vulkan: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan', '--disable-vulkan-surface', '--ignore-gpu-blocklist'],
  software: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--enable-features=Vulkan,WebGPU', '--use-vulkan=swiftshader', '--disable-vulkan-surface', '--ignore-gpu-blocklist'],
};
const RENDERER = process.env.GAME_RENDERER || 'webgpu';
const RENDERERS = { webgpu: { build: 'bevy-game-wasm', backend: 'BrowserWebGpu' }, webgl2: { build: 'bevy-game-gl', backend: 'Gl' } };
const GAMES = ['moba', 'bota'];
const GAME = process.env.GAME_PACK || GAMES[0];
const PLANET = process.env.GAME_PLANET || '1';
const ENDINGS = ['', 'leave', 'ancient'];
const ENDING = process.env.GAME_ENDING || '';
const WITH_FRIEND = ENDING === 'leave';
if (!ENDINGS.includes(ENDING)) {
  console.error('GAME_ENDING is leave or ancient, not ' + ENDING);
  process.exit(2);
}
const WITH_PLANET = RENDERER === 'webgpu' && PLANET === '1';
if (!['0', '1'].includes(PLANET)) {
  console.error('GAME_PLANET is 1 or 0, not ' + PLANET);
  process.exit(2);
}
if (!GAMES.includes(GAME)) {
  console.error('GAME_PACK is moba or bota, not ' + GAME);
  process.exit(2);
}
if (!RENDERERS[RENDERER]) {
  console.error('GAME_RENDERER is webgpu or webgl2, not ' + RENDERER);
  process.exit(2);
}

const started = Date.now();
const report = { build: path.basename(build), game: GAME, packFiles: [], minutes: MATCH_MS / MINUTE, finished: false, steps: [], failures: [], errors: [], shots: [], samples: [] };
let page;
let context;
let stepEnds = started + RUN_MS;
let matchEnds = started + RUN_MS;
let shotAt = 0;
let shooting = Promise.resolve();
let revived = null;
let openedAt = null;
let completeAt = null;
let playing = false;
let friend = null;
const toolSpans = [];

const seconds = (ms) => Math.round(ms / 100) / 10;
const broken = (rule, text) => {
  report.failures.push({ rule, text, at: seconds(Date.now() - started) });
  console.log('FULL_MATCH BROKEN ' + rule + ': ' + text);
};
const expect = (ok, rule, text) => {
  if (!ok) broken(rule, text);
  return !!ok;
};
const need = (value, text) => {
  if (!value) throw new Error(text);
  return value;
};
const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const bounded = (work, ms, what) => {
  let timer;
  const late = new Promise((_, refuse) => { timer = setTimeout(() => refuse(new Error(what + ' took over ' + ms / 1000 + ' s')), ms); });
  return Promise.race([work, late]).finally(() => clearTimeout(timer));
};
const aside = async (run) => {
  const from = Date.now();
  try {
    return await run();
  } finally {
    toolSpans.push([from, Date.now()]);
  }
};
const profiled = async (name, run) => {
  const session = await context.newCDPSession(page);
  await aside(async () => {
    await session.send('Profiler.enable');
    await session.send('Profiler.setSamplingInterval', { interval: 500 });
    await session.send('Profiler.start');
  });
  try {
    return await run();
  } finally {
    const { profile } = await aside(() => bounded(session.send('Profiler.stop'), 2 * MINUTE, 'stopping the profiler'));
    fs.writeFileSync(path.join(out, name + '.cpuprofile'), JSON.stringify(profile));
    await session.detach().catch(() => {});
  }
};
const save = () => fs.writeFileSync(path.join(out, 'full-match.json'), JSON.stringify(report, null, 1));

const hooks = () => {
  const watch = { frames: [], tasks: [], gpu: [], blurs: 0, focuses: 0, memory: null, away: [] };
  window.__watch = watch;
  window.__watchHud = true;
  let marked = false;
  const mark = () => {
    if (marked) return;
    marked = true;
    Promise.resolve().then(() => {
      marked = false;
      if (!document.hidden) watch.frames.push(performance.now());
    });
  };
  try {
    new PerformanceObserver((list) => {
      for (const task of list.getEntries()) watch.tasks.push({ at: task.startTime, ms: task.duration });
    }).observe({ type: 'longtask', buffered: true });
  } catch {
    watch.tasks = null;
  }
  const entries = new WeakMap();
  const entryOf = (stage) => (stage && stage.module && (stage.entryPoint || entries.get(stage.module))) || null;
  const namers = {
    createShaderModule: ({ code }) => [...String(code).matchAll(/@(?:vertex|fragment|compute)[^;{}]*?fn\s+(\w+)/g)].map((found) => found[1]).join('+') + ' ' + String(code).length + ' chars',
    createRenderPipeline: ({ vertex, fragment }) => [entryOf(vertex), entryOf(fragment)].filter(Boolean).join('+') + ' ' + ((fragment && fragment.targets) || []).filter(Boolean).map((target) => target.format).join(','),
    createComputePipeline: ({ compute }) => String(entryOf(compute)),
  };
  if (window.GPUDevice) {
    for (const [base, name] of Object.entries(namers)) {
      for (const kind of [base, base + 'Async']) {
        const make = GPUDevice.prototype[kind];
        if (!make) continue;
        GPUDevice.prototype[kind] = function (descriptor) {
          const at = performance.now();
          const made = make.call(this, descriptor);
          const call = { kind, at, ms: performance.now() - at, name: name(descriptor) };
          watch.gpu.push(call);
          if (kind === 'createShaderModule') entries.set(made, call.name);
          if (made instanceof Promise) made.then(() => { call.readyMs = performance.now() - at; }, (error) => { call.failed = String(error); });
          return made;
        };
      }
    }
  }
  if (window.WebGL2RenderingContext) {
    const link = WebGL2RenderingContext.prototype.linkProgram;
    WebGL2RenderingContext.prototype.linkProgram = function (program) {
      const at = performance.now();
      link.call(this, program);
      watch.gpu.push({ kind: 'linkProgram', at, ms: performance.now() - at, name: 'program' });
    };
    const bind = WebGL2RenderingContext.prototype.bindFramebuffer;
    WebGL2RenderingContext.prototype.bindFramebuffer = function (target, buffer) {
      if ((buffer ?? null) === null && target !== this.READ_FRAMEBUFFER) mark();
      return bind.call(this, target, buffer);
    };
  }
  if (window.GPUCanvasContext) {
    const take = GPUCanvasContext.prototype.getCurrentTexture;
    GPUCanvasContext.prototype.getCurrentTexture = function () {
      mark();
      return take.call(this);
    };
  }
  for (const name of ['instantiate', 'instantiateStreaming']) {
    const make = WebAssembly[name];
    WebAssembly[name] = (...args) => make.apply(WebAssembly, args).then((made) => {
      const held = (made.instance || made).exports;
      if (held && held.memory) watch.memory = held.memory;
      return made;
    });
  }
  window.addEventListener('blur', () => { watch.blurs += 1; });
  window.addEventListener('focus', () => { watch.focuses += 1; });
};

const evaluate = (fn, arg) => bounded(page.evaluate(fn, arg), ANSWER_MS, 'the page answering');
const read = () => evaluate(() => {
  const d = document.body.dataset;
  const planet = d.planetState ? JSON.parse(d.planetState) : null;
  return { split: d.frameSplit ? JSON.parse(d.frameSplit) : null, shore: planet && planet.shore, landShown: Boolean(planet && planet.lod.firstViewDone), now: performance.now(), hud: window.__hud || null, scene: window.__scene || null, appState: d.appState, lobbySeats: d.lobbySeats || '', localUnits: d.localUnits || '', netError: d.netError || '', refused: Number(d.ordersRefused || 0), panic: d.panic || '' };
});
const hudNow = async () => need((await read()).hud, 'the page publishes no __hud');

const until = async (what, ms, test) => {
  const end = Math.min(Date.now() + ms, stepEnds);
  for (;;) {
    const state = await read();
    if (playing && state.hud && state.hud.state === 'Over') throw new Error('the match is over');
    const value = state.hud ? await test(state.hud, state) : null;
    if (value) return value;
    if (Date.now() >= end) return null;
    await pause(POLL_MS);
  }
};
const must = async (what, ms, test) => need(await until(what, ms, test), what + ' did not happen within ' + ms / 1000 + ' s');
const fresh = async (count = 2) => {
  const { serial } = await hudNow();
  return must('a new page state', 10000, (hud) => (hud.serial >= serial + count ? hud : null));
};

const shoot = (name) => {
  shooting = shooting.then(async () => {
    const file = String(report.shots.length + 1).padStart(3, '0') + '-' + name.toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 48) + '.jpg';
    const from = await evaluate(() => performance.now()).catch(() => null);
    try {
      await page.screenshot({ path: path.join(shotsDir, file), type: 'jpeg', quality: 80, timeout: SHOT_MS });
      const to = await evaluate(() => performance.now()).catch(() => null);
      report.shots.push({ file, name, at: seconds(Date.now() - started), from, to, bytes: fs.statSync(path.join(shotsDir, file)).size });
      shotAt = Date.now();
    } catch (error) {
      broken('screenshot', name + ': ' + error.message.split('\n')[0]);
    }
  });
  return shooting;
};

const step = async (name, ms, run) => {
  const began = Date.now();
  const entry = { name, at: seconds(began - started), from: began, to: null };
  report.steps.push(entry);
  const before = report.failures.length;
  if (began >= matchEnds) {
    broken(name, 'not reached before the match time ended');
  } else {
    stepEnds = Math.min(began + ms, started + RUN_MS - CLOSING_MS);
    try {
      entry.detail = (await run()) ?? null;
    } catch (error) {
      broken(name, String(error.message || error).split('\n')[0]);
    }
    stepEnds = started + RUN_MS;
    await settleInput().catch((error) => broken(name, 'input did not settle: ' + error.message));
    await shoot(name);
  }
  entry.to = Date.now();
  entry.seconds = seconds(entry.to - began);
  entry.ok = report.failures.length === before;
  console.log('FULL_MATCH STEP ' + (entry.ok ? 'ok ' : 'BROKEN ') + name + ' ' + entry.seconds + 's ' + JSON.stringify(entry.detail ?? null).slice(0, 300));
  save();
};

const key = (name) => bounded(page.keyboard.press(name, { delay: 90 }), ANSWER_MS, 'pressing ' + name);
const settleInput = async () => {
  const { hud } = await read();
  if (!hud || hud.state !== 'Match') return;
  if (hud.focus || hud.armed || hud.next) await key('Escape');
};
const move = (x, y) => bounded(page.mouse.move(x, y), ANSWER_MS, 'moving the mouse');
const press = async (button = 'left', holdMs = 90) => {
  await bounded(page.mouse.down({ button }), ANSWER_MS, 'pressing the mouse');
  await pause(holdMs);
  await bounded(page.mouse.up({ button }), ANSWER_MS, 'releasing the mouse');
};
const middle = ([left, top, width, height]) => [left + width / 2, top + height / 2];
const clickAt = async ([x, y], button) => {
  await move(x, y);
  await fresh();
  await press(button);
};

const findButton = (hud, act) => {
  const held = hud.buttons.filter((button) => button.act === act);
  return held.find((button) => button.shown && button.shown[3] >= button.rect[3] / 2) || held[0] || null;
};
const showButton = async (act) => {
  for (let turn = 0; turn < 60; turn += 1) {
    const hud = await hudNow();
    const button = need(findButton(hud, act), 'there is no ' + act + ' button');
    if (button.shown && button.shown[3] >= button.rect[3] / 2) return button;
    const box = need(button.box, 'the ' + act + ' button is out of reach');
    await move(...middle(box));
    await fresh();
    await bounded(page.mouse.wheel(0, Math.sign(middle(button.rect)[1] - middle(box)[1]) * Math.max(40, box[3] / 3)), ANSWER_MS, 'turning the wheel');
    await fresh();
  }
  throw new Error('the ' + act + ' button never scrolled into view');
};
const clickButton = async (act) => {
  await showButton(act);
  const button = await showButton(act);
  await clickAt(middle(button.shown));
};

const unitOf = (hud, id) => hud.units.find((unit) => unit.id === id) || null;
const heroOf = (hud) => need(hud.hero, 'the page shows no hero');
const heroUnit = (hud) => need(unitOf(hud, heroOf(hud).unit), 'the hero is not on the map');
const apart = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const spot = (unit) => [unit.x, unit.y];
const inWindow = (hud, pixel) => !!pixel && pixel[0] > 12 && pixel[1] > 60 && pixel[0] < hud.window.width - 12 && pixel[1] < hud.window.height - 60;
const itemName = (name) => name.replace(/^item_/, '');

const clickUnit = async (id, button = 'left') => {
  let last = 'it never came into view';
  for (let turn = 0; turn < 14 && Date.now() < stepEnds; turn += 1) {
    const hud = await hudNow();
    const unit = need(unitOf(hud, id), 'the target left the map');
    if (!inWindow(hud, unit.pixel)) {
      last = 'it is outside the view';
      await pause(300);
      continue;
    }
    await move(...unit.pixel);
    const seen = await fresh(1);
    if (seen.hover) {
      last = 'a panel covers it';
      await pause(300);
      continue;
    }
    if (seen.pickUnit !== id) {
      last = 'the cursor is over ' + (seen.pickUnit === null ? 'the ground' : 'unit ' + seen.pickUnit);
      continue;
    }
    await press(button);
    return unit;
  }
  throw new Error('the cursor could not reach unit ' + id + ': ' + last);
};

const GROUND_OFFSETS = [[150, -40], [-150, -40], [0, -130], [120, 80], [-120, 80], [220, -110], [-220, -110], [0, 100], [70, -70], [-70, -70]];
const aimGround = async () => {
  for (const [dx, dy] of GROUND_OFFSETS) {
    const hud = await hudNow();
    const at = heroUnit(hud).pixel;
    if (!inWindow(hud, at)) throw new Error('the hero is outside the view');
    const pixel = [at[0] + dx, at[1] + dy];
    if (!inWindow(hud, pixel)) continue;
    await move(...pixel);
    const seen = await fresh();
    if (!seen.hover && seen.pickUnit === null && seen.pickGround) return seen.pickGround;
  }
  throw new Error('no open ground around the hero');
};

const boardRect = ({ rect, bounds }) => {
  const across = Math.max(1, bounds[2] - bounds[0]);
  const down = Math.max(1, bounds[3] - bounds[1]);
  const scale = Math.min(rect[2] / across, rect[3] / down);
  const [width, height] = [across * scale, down * scale];
  return [rect[0] + (rect[2] - width) / 2, rect[1] + (rect[3] - height) / 2, width, height];
};
const boardPixel = (hud, [x, y]) => {
  const { bounds } = hud.board;
  const [left, top, width, height] = boardRect(hud.board);
  const share = (value, low, high) => Math.min(0.985, Math.max(0.015, (value - low) / Math.max(1, high - low)));
  return [left + share(x, bounds[0], bounds[2]) * width, top + share(y, bounds[1], bounds[3]) * height];
};

const centreHero = async () => {
  await key('F1');
  const picked = await until('the hero is selected', 5000, (hud) => hud.hero && hud.selected.length === 1 && hud.selected[0] === hud.hero.unit);
  need(picked, 'F1 did not select the hero');
  await key('Space');
  return must('the camera on the hero', 5000, (hud) => {
    const hero = hud.hero && unitOf(hud, hud.hero.unit);
    return hero && apart([hud.camera.x, hud.camera.y], spot(hero)) < 6 && inWindow(hud, hero.pixel) ? hud : null;
  });
};
const walkOnMap = async (target) => {
  await centreHero();
  const hud = await hudNow();
  await clickAt(boardPixel(hud, target), 'right');
};

const comeBack = async () => {
  const { hero, buyback, gold } = await hudNow();
  if (!hero || hero.alive) return;
  await shoot('hero fallen');
  if (buyback.ready) {
    await clickButton('Buyback');
    const paid = await until('the buyback', 8000, (hud) => (hud.hero && hud.hero.alive ? hud : null));
    if (expect(paid, 'buyback', 'the buyback button did not bring the hero back')) {
      expect(paid.gold < gold, 'buyback', 'the hero came back but gold went from ' + gold + ' to ' + paid.gold);
      revived = { how: 'buyback', cost: buyback.cost };
      return;
    }
  }
  const wait = hero.respawn;
  const back = await until('the respawn', (wait + 20) * 1000, (hud) => (hud.hero && hud.hero.alive ? hud : null));
  need(back, 'the hero was not back ' + (wait + 20) + ' s after falling with ' + wait + ' s to wait');
  revived = { how: 'respawn', waited: wait };
};

const usable = (hero, targets) => hero.abilities.filter((ability) => !ability.passive && targets.includes(ability.target));
const raise = async (ability, byKey) => {
  const before = await hudNow();
  const rank = ability.rank;
  if (byKey && ability.key && !BROWSER_KEYS.includes(ability.key)) {
    await centreHero();
    await key('Control+' + ability.key);
  } else {
    await clickButton('SkillUp(' + ability.slot + ')');
  }
  const after = await must(ability.name + ' going up a rank', 8000, (hud) => {
    const now = hud.hero && hud.hero.abilities.find((held) => held.slot === ability.slot);
    return now && now.rank === rank + 1 ? hud : null;
  });
  expect(after.hero.points < before.hero.points || after.hero.level > before.hero.level, 'level an ability', 'the rank rose but the skill points stayed at ' + after.hero.points);
  return ability.name + ' rank ' + (rank + 1);
};
const spendPoints = async () => {
  const hero = heroOf(await hudNow());
  if (!hero.alive || hero.points < 1) return null;
  const open = hero.abilities.filter((ability) => ability.learnable);
  const without = (targets) => !usable(hero, targets).some((ability) => ability.rank > 0);
  const wanted = [UNIT_TARGETS, POINT_TARGETS].filter(without).map((targets) => open.find((ability) => !ability.passive && targets.includes(ability.target))).find(Boolean) || open[0];
  return wanted ? raise(wanted, true) : null;
};

const enemies = (hud) => {
  const from = spot(heroUnit(hud));
  return hud.units.filter((unit) => unit.hostile && unit.mobile && unit.hp > 0).sort((a, b) => apart(spot(a), from) - apart(spot(b), from));
};
const frontOf = (hud, home, share) => {
  const { bounds } = hud.board;
  const far = [bounds[0] + bounds[2] - home[0], bounds[1] + bounds[3] - home[1]];
  return [home[0] + (far[0] - home[0]) * share, home[1] + (far[1] - home[1]) * share];
};
const nearEnemy = async (home, within) => {
  for (;;) {
    if (Date.now() >= stepEnds) throw new Error('no enemy came within ' + within + ' cells of the hero');
    await comeBack();
    const hud = await hudNow();
    const [enemy] = enemies(hud);
    if (enemy && apart(spot(enemy), spot(heroUnit(hud))) <= within) {
      await centreHero();
      return enemy;
    }
    await walkOnMap(enemy ? spot(enemy) : frontOf(hud, home, 0.46));
    await until('an enemy near the hero', 6000, (now) => {
      if (!now.hero || !now.hero.alive) return true;
      const hero = unitOf(now, now.hero.unit);
      return hero && enemies(now).some((unit) => apart(spot(unit), spot(hero)) <= within);
    });
  }
};
const orderOf = (state, id) => {
  const row = state.localUnits.split(';').map((text) => text.split(':')).find((cells) => Number(cells[0]) === id);
  return row ? { kind: Number(row[6]), attacking: row[10] === '1' } : null;
};
const strike = async (home) => {
  const enemy = await nearEnemy(home, 14);
  const target = await clickUnit(enemy.id, 'right');
  const hero = heroOf(await hudNow()).unit;
  let ordered = false;
  const hit = await until('the attack landing', 15000, (hud, state) => {
    const order = orderOf(state, hero);
    ordered = ordered || !!(order && order.attacking);
    const now = unitOf(hud, enemy.id);
    return ordered && (!now || now.hp < target.hp) ? { from: target.hp, to: now ? now.hp : 0 } : null;
  });
  return { enemy: enemy.id, ordered, hit };
};

const castResult = (slot, mana) => {
  let most = mana;
  return async (hud) => {
    const ability = hud.hero && hud.hero.abilities.find((held) => held.slot === slot);
    if (!ability) return null;
    const spent = ability.mana > 0 && hud.hero.mana <= most - ability.mana / 2;
    most = Math.max(most, hud.hero.mana);
    return ability.cooldown > 0 || spent ? { cooldown: ability.cooldown, mana: hud.hero.mana } : null;
  };
};
const armAbility = async (targets) => {
  for (;;) {
    await comeBack();
    await spendPoints();
    const hero = heroOf(await hudNow());
    const known = usable(hero, targets).filter((ability) => ability.rank > 0);
    const ready = known.find((ability) => ability.ready);
    if (ready) {
      await centreHero();
      if (ready.key) await key(ready.key);
      else await clickButton('Cast(' + ready.slot + ')');
      await must(ready.name + ' waiting for its target', 4000, (hud) => hud.armed && !hud.armed.item && hud.armed.slot === ready.slot);
      return { ability: ready, mana: hero.mana };
    }
    need(usable(hero, targets).length, 'this hero has no ability with target kind ' + targets.join(' or '));
    if (Date.now() >= stepEnds) throw new Error('no such ability became ready');
    await pause(1000);
  }
};

const roam = async (home) => {
  await comeBack();
  const learned = await spendPoints();
  const done = await strike(home);
  return { learned, ...done };
};

const covers = (offer) => [UNIT_TARGETS, POINT_TARGETS].filter((targets) => (offer.targets || []).some((target) => targets.includes(target))).length;
const coversBoth = (offer) => covers(offer) === 2;
const chooseSingleDraft = async () => {
  for (let turn = 0; turn <= DRAFT_MODES; turn += 1) {
    const { lobby } = await hudNow();
    if (lobby.mode === SINGLE_DRAFT) return;
    await clickAt(middle(lobby.modeRect));
    await must('the next draft mode', 5000, (hud) => hud.lobby.mode !== lobby.mode);
  }
  throw new Error('the mode button never reached the single draft');
};
const chooseHero = (offers) => {
  const separate = (offer) => new Set((offer.targets || []).filter((target) => target > 0)).size;
  return [...offers].sort((a, b) => covers(b) - covers(a) || separate(b) - separate(a))[0];
};

const attachPage = () => {
  const keep = (kind, text) => {
    if (HARMLESS.test(text) || /favicon/.test(text)) return;
    report.errors.push({ kind, text: text.slice(0, 600), at: seconds(Date.now() - started) });
  };
  page.on('pageerror', (error) => keep('pageerror', String(error.stack || error)));
  page.on('console', (message) => {
    const text = message.text();
    if (message.type() === 'error' || PANIC.test(text)) keep('console', text);
  });
  page.on('crash', () => keep('crash', 'the page crashed'));
  page.on('requestfailed', (request) => keep('request', request.url() + ' ' + ((request.failure() || {}).errorText || '')));
  page.on('response', (response) => { if (response.status() >= 400) keep('http', response.status() + ' ' + response.url()); });
};

const sample = async () => {
  const state = await read();
  const memory = await evaluate(() => ({ hidden: document.hidden, heapMb: performance.memory ? Math.round(performance.memory.usedJSHeapSize / 1048576) : null, wasmMb: window.__watch.memory ? Math.round(window.__watch.memory.buffer.byteLength / 1048576) : null }));
  const { hud, scene } = state;
  report.samples.push({
    at: seconds(Date.now() - started),
    now: Math.round(state.now),
    state: state.appState,
    ...memory,
    ...(hud ? { tick: hud.tick, hash: hud.hash, level: hud.hero && hud.hero.level, alive: hud.hero && hud.hero.alive, gold: hud.gold, units: hud.units.length } : {}),
    ...(scene ? { scene: { units: scene.units, drawn: scene.unitsDrawn, loaded: scene.modelsLoaded, pending: scene.modelsPending, missing: scene.missingModels, props: scene.props, propsTotal: scene.propsTotal } } : {}),
    split: state.split,
    shore: state.shore,
    landShown: state.landShown,
    refused: state.refused,
    netError: state.netError,
  });
};

const middleOf = (values) => values.sort((a, b) => a - b)[Math.floor(values.length / 2)] ?? null;
const splitOf = (held) => {
  const median = (read) => middleOf(held.map((one) => read(one.split)));
  return { samples: held.length, fps: median((split) => split.fps), frameMs: median((split) => split.frameMs), updateMs: median((split) => split.updateMs), planetSystemsMs: median((split) => split.planetMs.systems), planetPumpMs: median((split) => split.planetMs.pump) };
};
const judgeSplit = (played) => {
  const held = played.filter((one) => one.split);
  if (!expect(held.length > 0, 'frame split', 'the page publishes no frameSplit')) return;
  expect(held.every((one) => one.split.planet === WITH_PLANET), 'frame split', 'the planet should be ' + (WITH_PLANET ? 'on' : 'off') + ' in every sample');
  const shown = held.filter((one) => one.landShown);
  report.split = { planet: WITH_PLANET, whole: splitOf(held), ...(WITH_PLANET ? { landShown: splitOf(shown), shoreDrawn: shown.filter((one) => one.shore && one.shore.drawn).length, shoreWatched: shown.filter((one) => one.shore && one.shore.watched).length, shoreStages: [...new Set(shown.map((one) => one.shore && one.shore.stage))] } : {}) };
};

const watchPage = () => {
  let stopped = false;
  const loop = (async () => {
    while (!stopped) {
      await sample().catch((error) => { report.samples.push({ at: seconds(Date.now() - started), error: error.message }); });
      if (Date.now() - shotAt >= SHOT_EVERY_MS) await shoot('every 30 s');
      await pause(1000);
    }
  })();
  return () => { stopped = true; return loop; };
};

const quantile = (sorted, share) => (sorted.length ? Math.round(sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * share))] * 10) / 10 : null);
const intervals = (frames, from, skip) => {
  const gaps = [];
  for (let i = 1; i < frames.length; i += 1) {
    const [a, b] = [frames[i - 1], frames[i]];
    if (a >= from && !skip.some(([low, high]) => b >= low && a <= high)) gaps.push(b - a);
  }
  const sorted = gaps.sort((a, b) => a - b);
  return { frames: sorted.length, p50: quantile(sorted, 0.5), p99: quantile(sorted, 0.99), worst: quantile(sorted, 1), over50: sorted.filter((gap) => gap > 50).length };
};

const tenth = (value) => Math.round(value * 10) / 10;
const stepAt = (epoch) => {
  const held = report.steps.find((entry) => entry.from <= epoch && (entry.to === null || epoch <= entry.to));
  return held ? held.name : 'between steps';
};
const longestFrames = ({ frames, tasks, gpu, origin }, from, to, skip, within = null) => {
  const touches = (spans, a, b) => spans.some(([low, high]) => b >= low && a <= high);
  const gaps = [];
  for (let i = 1; i < frames.length; i += 1) {
    const [a, b] = [frames[i - 1], frames[i]];
    if (a >= from && b <= to && !touches(skip, a, b) && (within === null || touches(within, a, b))) gaps.push([a, b]);
  }
  return gaps.sort((one, other) => (other[1] - other[0]) - (one[1] - one[0])).slice(0, LONGEST_KEPT).map(([a, b]) => ({
    at: tenth(a),
    ms: tenth(b - a),
    step: stepAt(origin + (a + b) / 2),
    longTasks: tasks ? tasks.filter((task) => task.at < b && task.at + task.ms > a).map((task) => ({ after: tenth(task.at - a), ms: tenth(task.ms) })) : null,
    gpuCalls: gpu.filter((call) => call.at < b && call.at + call.ms >= a - NEAR_FRAME_MS).map((call) => ({ after: tenth(call.at - a), ms: tenth(call.ms), kind: call.kind, name: call.name, ...(call.readyMs === undefined ? {} : { readyMs: tenth(call.readyMs) }) })),
  }));
};
const judgeCompiles = (gpu) => {
  const kinds = gpu.reduce((held, call) => ({ ...held, [call.kind]: (held[call.kind] || 0) + 1 }), {});
  const late = gpu.filter((call) => call.at >= completeAt).map((call) => ({ at: tenth(call.at), ms: tenth(call.ms), kind: call.kind, name: call.name }));
  report.compiles = { sceneCompleteAt: tenth(completeAt), kinds, late };
  if (RENDERER !== 'webgpu') return;
  const shaders = late.filter((call) => call.kind === 'createShaderModule');
  expect(shaders.length === 0, 'late shaders', shaders.length + ' shaders were compiled after the scene was complete: ' + shaders.slice(0, 8).map((call) => call.name).join('; '));
  const pipelines = late.filter((call) => /Pipeline$/.test(call.kind));
  expect(pipelines.length === 0, 'late pipelines', pipelines.length + ' pipelines were made after the scene was complete without waiting for the driver: ' + pipelines.slice(0, 8).map((call) => call.name).join('; '));
};
const keepShaderKeys = async () => {
  const held = await evaluate(() => ({ keys: window.__shaderKeys || '', unlisted: window.__unlistedShaderKeys || '', events: window.__shaderCacheEvents || '' }));
  for (const [name, text] of Object.entries(held)) fs.writeFileSync(path.join(out, 'shader-' + name + '.txt'), text);
  if (RENDERER !== 'webgpu') return;
  const lines = (text) => text.split('\n').filter(Boolean);
  expect(lines(held.keys).length > 0, 'shader keys', 'the page publishes no shader keys');
  expect(lines(held.unlisted).length === 0, 'unlisted shaders', lines(held.unlisted).length + ' shader variants are missing from the lists the game warms, see shader-unlisted.txt: ' + [...new Set(lines(held.unlisted).map((line) => line.split('\t')[0]))].join(', '));
};

const judge = async (matchFrom, away) => {
  const watch = await evaluate(() => ({ frames: window.__watch.frames, tasks: window.__watch.tasks, gpu: window.__watch.gpu, origin: performance.timeOrigin, blurs: window.__watch.blurs, focuses: window.__watch.focuses }));
  const shots = report.shots.filter((shot) => shot.from !== null && shot.to !== null).map((shot) => [shot.from, shot.to]);
  const tools = toolSpans.map(([from, to]) => [from - watch.origin, to - watch.origin]);
  const skipped = [...away, ...shots, ...tools];
  report.frames = { all: intervals(watch.frames, matchFrom, away), outsideScreenshots: intervals(watch.frames, matchFrom, skipped) };
  report.longestFrames = { opening: longestFrames(watch, openedAt - watch.origin, matchFrom, skipped), match: longestFrames(watch, matchFrom, Infinity, skipped), notCounted: longestFrames(watch, matchFrom, Infinity, away, [...shots, ...tools]) };
  judgeCompiles(watch.gpu);
  const blank = report.shots.slice(1).filter((shot) => shot.bytes < BLANK_SHOT_BYTES);
  expect(blank.length === 0, 'blank picture', blank.length + ' of ' + report.shots.length + ' pictures are one plain colour: ' + blank.slice(0, 5).map((shot) => shot.name).join(', '));
  await keepShaderKeys();
  expect(report.frames.all.frames > 0, 'frames', 'no presented frame was seen during the match');
  if (MAX_P99_MS > 0) expect(report.frames.outsideScreenshots.p99 <= MAX_P99_MS, 'frames', 'p99 is ' + report.frames.outsideScreenshots.p99 + ' ms, over ' + MAX_P99_MS);

  const played = report.samples.filter((held) => held.state === 'Match' && held.now >= matchFrom && !held.hidden);
  judgeSplit(played);
  let [ticks, ms] = [0, 0];
  for (let i = 1; i < played.length; i += 1) {
    const [a, b] = [played[i - 1], played[i]];
    if (away.some(([low, high]) => b.now >= low && a.now <= high)) continue;
    ticks += b.tick - a.tick;
    ms += b.now - a.now;
  }
  report.tickRate = ms ? Math.round((ticks / ms) * 100000) / 100 : null;
  expect(report.tickRate >= TICKS_PER_SECOND * MIN_TICK_SHARE, 'tick rate', 'the match ran at ' + report.tickRate + ' ticks per second of ' + TICKS_PER_SECOND);

  const memory = (name) => {
    const values = report.samples.map((held) => held[name]).filter((value) => typeof value === 'number');
    return values.length ? { first: values[0], last: values[values.length - 1], most: Math.max(...values) } : null;
  };
  report.memory = { heapMb: memory('heapMb'), wasmMb: memory('wasmMb') };

  const { hud, scene, netError, refused } = await read();
  report.scene = scene;
  if (expect(scene, 'scene', 'the page publishes no __scene')) {
    expect(scene.missingModels.length === 0, 'models', 'missing: ' + scene.missingModels.join(', '));
    expect(scene.propsTotal > 0 && scene.props === scene.propsTotal, 'props', scene.props + ' of ' + scene.propsTotal + ' props placed');
    expect(scene.unitsDrawn > 0, 'units', 'no unit is drawn');
    expect(scene.modelsPending === 0, 'models', scene.modelsPending + ' models are still loading');
  }
  if (expect(hud, 'page state', 'the page publishes no __hud')) {
    report.hash = hud.hash;
    report.score = hud.scoreboard;
    report.heard = hud.heard;
    expect(hud.hash.mismatches === 0, 'hash', hud.hash.mismatches + ' hash mismatches');
    expect(!hud.hash.error, 'hash', 'the tick loop reports: ' + hud.hash.error);
    expect(new Set(played.map((held) => held.hash.last)).size > 1, 'hash', 'the world hash never changed during the match');
  }
  expect(refused === 0, 'orders', refused + ' orders were refused by the host rules');
  expect(!netError, 'network', netError);
  const lost = report.samples.filter((held) => held.error);
  expect(lost.length === 0, 'page answers', lost.length + ' state reads failed, first: ' + (lost[0] || {}).error);
};

const contactSheet = async () => {
  const cards = report.shots.map((shot) => '<figure><img src="data:image/jpeg;base64,' + fs.readFileSync(path.join(shotsDir, shot.file)).toString('base64') + '"><figcaption>' + shot.at + ' s ' + shot.name.replace(/[<&]/g, ' ') + '</figcaption></figure>');
  const sheet = await context.newPage();
  await sheet.setViewportSize({ width: 1640, height: 900 });
  await sheet.setContent('<style>body{margin:8px;background:#111;color:#ddd;font:13px sans-serif;display:grid;grid-template-columns:repeat(5,1fr);gap:8px}figure{margin:0}img{width:100%;display:block}</style>' + cards.join(''), { timeout: MINUTE });
  await bounded(sheet.evaluate(() => Promise.all([...document.images].map((image) => image.decode()))), MINUTE, 'decoding the shots');
  await sheet.screenshot({ path: path.join(out, 'contact-sheet.jpg'), type: 'jpeg', quality: 80, fullPage: true, timeout: MINUTE });
  await sheet.close();
};

const finish = async (browser, server) => {
  const seen = new Map();
  for (const { kind, text } of report.errors) {
    const rule = PANIC.test(text) ? 'panic' : kind;
    const name = rule + ' ' + text.split('\n')[0];
    seen.set(name, { rule, text: text.split('\n')[0], count: ((seen.get(name) || {}).count || 0) + 1 });
  }
  for (const { rule, text, count } of seen.values()) broken(rule, text + (count > 1 ? ' (' + count + ' times)' : ''));
  report.finished = true;
  report.seconds = seconds(Date.now() - started);
  save();
  if (browser) await bounded(browser.close(), ANSWER_MS, 'closing the browser').catch(() => {});
  if (server) await bounded(server.close(), 5000, 'closing the server').catch(() => {});
  console.log('FULL_MATCH FIGURES ' + JSON.stringify({ drawn: report.drawn, tickRate: report.tickRate, frames: report.frames, memory: report.memory, hash: report.hash, shots: report.shots.length, seconds: report.seconds }));
  for (const [when, frames] of Object.entries(report.longestFrames || {})) for (const frame of frames) console.log('FULL_MATCH LONG ' + when + ' ' + JSON.stringify({ ...frame, gpuCalls: frame.gpuCalls.length }));
  console.log('FULL_MATCH SPLIT ' + JSON.stringify(report.split || null));
  for (const failure of report.failures) console.log('FULL_MATCH RULE ' + failure.rule + ': ' + failure.text);
  console.log('FULL_MATCH ' + (report.failures.length ? 'FAIL ' + report.failures.length + ' rules broken' : 'PASS ' + report.steps.length + ' steps'));
  process.exit(report.failures.length ? 1 : 0);
};

const waitPort = async (port) => {
  for (const end = Date.now() + ANSWER_MS; Date.now() < end; await pause(200)) {
    const open = await new Promise((done) => {
      const socket = net.connect(port, '127.0.0.1', () => { socket.end(); done(true); });
      socket.on('error', () => done(false));
    });
    if (open) return;
  }
  throw new Error('the relay did not listen on ' + port);
};

const openSite = () => {
  const web = path.join(__dirname, '..', 'web');
  const site = fs.mkdtempSync(path.join(os.tmpdir(), 'game-site-'));
  for (const [name, from] of [['game', build], ['vendor', path.join(web, 'vendor')], ['shell', path.join(web, 'shell')]]) fs.symlinkSync(from, path.join(site, name), 'dir');
  return site;
};

const gameAddress = (url) => {
  const relay = 'ws://127.0.0.1:' + RELAY_PORT;
  const query = new URLSearchParams({
    ...(WITH_FRIEND ? { role: 'host', relay, room: 'ending-' + started } : {}),
    renderer: RENDERER,
    ...(WITH_FRIEND || GAME !== GAMES[0] ? { game: GAME } : {}),
    ...(PLANET === '0' ? { planet: '0' } : {}),
    ...(RENDERER === 'webgpu' ? { recordshaders: '1' } : {}),
  });
  return url + (WITH_FRIEND ? '/game/net.html?' : '/index.html?') + query;
};

const onPageOf = async (other, run) => {
  const own = page;
  page = other;
  try {
    return await run();
  } finally {
    page = own;
  }
};

const inviteFriend = async () => {
  const link = new URL(need(await evaluate(() => window.__game && window.__game.invite), 'the host page has no invite link'));
  link.searchParams.set('renderer', RENDERER);
  link.searchParams.set('planet', '0');
  const theirs = await context.browser().newContext({ viewport: SIZE });
  await theirs.addInitScript(() => { window.__watchHud = true; });
  friend = await theirs.newPage();
  friend.setDefaultTimeout(ANSWER_MS);
  friend.on('pageerror', (error) => report.errors.push({ kind: 'friend', text: String(error.stack || error).slice(0, 600), at: seconds(Date.now() - started) }));
  return onPageOf(friend, async () => {
    await page.goto(link.href, { waitUntil: 'load', timeout: 2 * MINUTE });
    await must('the lobby of the host', LOAD_MS, (hud, state) => hud.state === 'Lobby' && state.lobbySeats[0] === 'H');
    await clickButton('TakeSeat(1)');
    await must('the seat taken', ANSWER_MS, (hud, state) => /^HH/.test(state.lobbySeats));
    const offer = await until('a hero to pick', 5000, (hud) => hud.buttons.find((button) => button.shown && /^PickHero\(/.test(button.act)));
    if (offer) await clickButton(offer.act);
    const hero = offer && await must('the hero picked', 8000, (hud) => hud.lobby.assignedTitle);
    await page.setViewportSize(FRIEND_SIZE);
    return { seat: 1, hero };
  });
};

const overlap = (a, b) => Math.min(a[0] + a[2], b[0] + b[2]) - Math.max(a[0], b[0]) > 1 && Math.min(a[1] + a[3], b[1] + b[3]) - Math.max(a[1], b[1]) > 1;
const cut = (ink, box) => {
  if (!box) return ink;
  const [left, top] = [Math.max(ink[0], box[0]), Math.max(ink[1], box[1])];
  return [left, top, Math.max(0, Math.min(ink[0] + ink[2], box[0] + box[2]) - left), Math.max(0, Math.min(ink[1] + ink[3], box[1] + box[3]) - top)];
};
const inside = (inner, outer) => inner[0] >= outer[0] - 1 && inner[1] >= outer[1] - 1 && inner[0] + inner[2] <= outer[0] + outer[2] + 1 && inner[1] + inner[3] <= outer[1] + outer[3] + 1;
const resultOf = (hud) => (hud.layers || []).find((layer) => layer.texts.some((line) => Object.values(VERDICTS).includes(line.text))) || null;

const judgeTexts = (hud, where) => {
  const rule = 'result ' + where;
  const said = (list) => [...new Set(list)].slice(0, 6).join(' | ');
  const screen = [0, 0, hud.window.width, hud.window.height];
  const result = need(resultOf(hud), 'the page shows no result window');
  const lines = result.texts.filter((line) => line.shown);
  expect(result.fill > 0.5 && inside(result.rect, screen), rule, 'the window ' + result.rect.map(Math.round) + ' leaves the screen ' + screen);
  const wide = lines.filter((line) => line.ink[0] < result.rect[0] - 1 || line.ink[0] + line.ink[2] > result.rect[0] + result.rect[2] + 1);
  expect(wide.length === 0, rule, 'text runs out of the window: ' + said(wide.map((line) => line.text)));
  const sideways = lines.filter((line) => line.box && (line.ink[0] + line.ink[2] > line.box[0] + line.box[2] + 1 || line.ink[0] < line.box[0] - 1));
  expect(sideways.length === 0, rule, 'text is cut at the side: ' + said(sideways.map((line) => line.text)));
  const drawn = lines.map((line) => ({ text: line.text, at: cut(line.ink, line.box) }));
  const crossing = drawn.flatMap((one, at) => drawn.slice(at + 1).filter((two) => overlap(one.at, two.at)).map((two) => one.text + ' x ' + two.text));
  expect(crossing.length === 0, rule, 'texts cross: ' + said(crossing));
  const ids = hud.scoreboard.map((row) => row.hero);
  const raw = result.texts.map((line) => line.text).filter((text) => /[a-z0-9]_[a-z0-9]/i.test(text) || ids.some((id) => text === id || new RegExp('\\b' + id + '\\b').test(text)));
  expect(raw.length === 0, rule, 'an id stands where a name should: ' + said(raw));
  const others = hud.buttons.map((button) => button.act).filter((act) => OTHER_WINDOWS.test(act));
  expect(others.length === 0, rule, 'another window or bar is open: ' + said(others));
  const above = hud.layers.filter((layer) => layer !== result && layer.layer >= result.layer && layer.layer < TIP_LAYER).flatMap((layer) => layer.texts).filter((line) => line.shown && overlap(line.shown, result.rect));
  expect(above.length === 0, rule, 'other text stands in the window: ' + said(above.map((line) => line.text)));
  return result;
};

const lookThrough = async (name, size) => {
  const where = name + ' at ' + size.width + 'x' + size.height;
  await fresh(3);
  const seen = new Set();
  let moved = null;
  for (let turn = 0; turn < 12; turn += 1) {
    const hud = await hudNow();
    const result = judgeTexts(hud, where);
    for (const line of result.texts) if (line.shown) seen.add(line.text);
    await shoot(where + (turn ? ' further down ' + turn : ''));
    const scrolled = result.texts.filter((line) => line.box);
    const last = scrolled[scrolled.length - 1];
    const place = last && Math.round(last.rect[1]);
    const lowest = Math.max(...scrolled.map((line) => line.rect[1] + line.rect[3]));
    if (!last || lowest <= last.box[1] + last.box[3] + 1 || place === moved) break;
    moved = place;
    await move(...middle(last.box));
    await fresh();
    await bounded(page.mouse.wheel(0, last.box[3] * 0.8), ANSWER_MS, 'turning the wheel');
    await fresh(3);
  }
  const { layers } = await hudNow();
  const unseen = resultOf({ layers }).texts.filter((line) => !line.shown && !seen.has(line.text)).map((line) => line.text);
  expect(unseen.length === 0, 'result ' + where, 'these lines can never be seen: ' + unseen.slice(0, 6).join(' | '));
  return [...seen];
};

const examineResult = async () => {
  await evaluate(() => { window.__watchTexts = true; });
  await step('the result window', MINUTE, async () => {
    const hud = await must('the texts of the page', ANSWER_MS, (now) => now.layers && resultOf(now) && now);
    const texts = resultOf(hud).texts.map((line) => line.text);
    const [word, side] = [VERDICTS[hud.outcome], SIDES[hud.winner] + ' wins'];
    expect(texts.includes(word) && texts.includes(side), 'the result window', 'it should say ' + word + ' and ' + side + ', it says ' + texts.slice(0, 4).join(' | '));
    const own = hud.scoreboard.find((row) => row.seat === hud.seat);
    expect(hud.outcome === (own.team === hud.winner), 'the result window', 'the verdict does not fit the winner ' + hud.winner + ' for a player of side ' + own.team);
    if (WITH_FRIEND) expect(hud.outcome === true, 'the result window', 'the player who stayed did not win');
    return { word, side, clock: hud.clock, kills: hud.kills };
  });
  for (const size of [SIZE, OTHER_SIZE]) {
    const at = ' at ' + size.width + 'x' + size.height;
    await step('read the result' + at, 5 * MINUTE, async () => {
      await page.setViewportSize(size);
      await must('the window in its size', 10000, (hud) => Math.abs(hud.window.width - size.width) < 2 && Math.abs(hud.window.height - size.height) < 2);
      const told = {};
      const closeAt = [];
      for (const tab of RESULT_TABS) {
        await clickButton('Post(' + tab + ')');
        told[tab] = await lookThrough(tab, size);
        closeAt.push((await showButton('ShowPost(false)')).rect.map(Math.round).join());
        if (tab !== 'Overview') continue;
        await clickButton('TeamView');
        await must('the totals of the sides', 5000, (hud) => !findButton(hud, 'TeamView'));
        told.Team = await lookThrough('Team view', size);
        await clickButton((await must('a hero to compare', 5000, (hud) => hud.buttons.find((button) => /^Compare/.test(button.act)))).act);
        await must('the comparison again', 5000, (hud) => findButton(hud, 'TeamView'));
      }
      expect(new Set(closeAt).size === 1, 'result' + at, 'the Close button moves from tab to tab: ' + closeAt.join(' | '));
      const rows = (await hudNow()).scoreboard;
      expect(rows.length === 10 && SIDES.every((side) => told.Scoreboard.includes(side)), 'result' + at, 'the scoreboard does not list both sides');
      report.told = { ...report.told, [size.width + 'x' + size.height]: told };
      return { lines: Object.fromEntries(Object.entries(told).map(([tab, texts]) => [tab, texts.length])) };
    });
    await step('close and reopen the result' + at, MINUTE, async () => {
      await clickButton('ShowPost(false)');
      const hud = await must('the result closed', 5000, (now) => !resultOf(now) && findButton(now, 'ShowPost(true)') && now);
      const open = hud.layers.filter((layer) => layer.texts.length).map((layer) => ({ layer: layer.layer, rect: layer.rect.map(Math.round), texts: layer.texts.map((line) => line.text).slice(0, 12) }));
      const others = hud.buttons.map((button) => button.act).filter((act) => OTHER_WINDOWS.test(act));
      expect(others.length === 0, 'close and reopen the result' + at, 'these stay open: ' + others.join(', '));
      await shoot('result closed' + at);
      await clickButton('ShowPost(true)');
      await must('the result back', 5000, (now) => resultOf(now));
      return { open };
    });
  }
  await page.setViewportSize(SIZE);
};

const playToTheEnd = async () => {
  const home = spot(heroUnit(await hudNow()));
  let left = null;
  if (WITH_FRIEND) {
    await step('the friend leaves for good', 5 * MINUTE, async () => {
      await friend.waitForFunction((ticks) => window.__hud && window.__hud.state === 'Match' && window.__hud.tick >= ticks, FRIEND_TICKS, { timeout: 4 * MINUTE, polling: 500 });
      await friend.context().close();
      left = await must('the word that the friend left', MINUTE, (hud) => hud.notices.some((text) => /has left the game/.test(text)) && hud.tick);
      return { tick: left };
    });
  }
  playing = true;
  while (Date.now() < matchEnds - 20000 && (await hudNow()).state === 'Match') {
    await step('play on', 90000, () => roam(home).catch((error) => ({ quiet: error.message })));
  }
  playing = false;
  const { state, outcome, winner, tick, clock } = await hudNow();
  report.ended = { how: ENDING, state, outcome, winner, tick, clock, left };
  console.log('FULL_MATCH ENDED ' + JSON.stringify(report.ended));
  need(state === 'Over', 'no side had won after ' + Math.round(tick / TICKS_PER_SECOND / 60) + ' minutes');
  if (left !== null) expect(tick - left >= RETURN_TICKS - TICKS_PER_SECOND, 'the end', 'the match ended ' + (tick - left) + ' ticks after the friend left, a player has ' + RETURN_TICKS);
  matchEnds = Math.max(matchEnds, Date.now() + 15 * MINUTE);
  await examineResult();
};

const enterMatch = async (url) => {
  await step('open the page', LOAD_MS, async () => {
    context.on('request', (request) => {
      const held = /\/packs\/(.+)$/.exec(new URL(request.url()).pathname);
      if (held) report.packFiles.push(held[1]);
    });
    await page.goto(gameAddress(url), { waitUntil: 'load', timeout: 2 * MINUTE });
    const hud = await must('the lobby', LOAD_MS, (now) => (now.state === 'Lobby' && now.serial > 5 ? now : null));
    expect(hud.lobby.pack === GAME.toUpperCase(), 'game', 'asked for ' + GAME + ', the lobby plays ' + hud.lobby.pack);
    const wanted = [GAME + '/attr_rules.txt', GAME + '/' + GAME + '.osdt'];
    expect([...new Set(report.packFiles)].sort().join() === wanted.join(), 'game files', 'the page fetched ' + report.packFiles.join(', ') + ' instead of ' + wanted.join(', '));
    return hud.window;
  });
  await step('pick a hero in a draft', DRAFT_MS, async () => {
    const seen = [];
    for (let draft = 1; ; draft += 1) {
      await chooseSingleDraft();
      await clickAt(middle((await hudNow()).lobby.start));
      const offers = await must('the three offers', 8000, (hud) => (hud.lobby.drafting && hud.lobby.offers.length ? hud.lobby.offers : null));
      seen.push(offers.map((offer) => offer.hero));
      const pick = chooseHero(offers);
      await clickAt(middle(pick.rect));
      const after = await must(pick.hero + ' picked and the draft over', 8000, (hud) => (hud.lobby.assigned === pick.hero && !hud.lobby.drafting ? hud : null));
      expect(!after.lobby.started && after.state === 'Lobby', 'pick a hero in a draft', 'the match started without a second press of Start');
      if (coversBoth(pick) || draft === DRAFT_TRIES) return { picked: pick.hero, offers: seen };
      await clickAt(middle(after.lobby.modeRect));
      await must('the next draft mode', 5000, (hud) => hud.lobby.mode !== SINGLE_DRAFT);
    }
  });
  if (WITH_FRIEND) await step('a friend joins by the invite link', LOAD_MS, inviteFriend);
  await step('fill the lobby with bots', MINUTE, async () => {
    const { lobby } = await hudNow();
    await clickAt(middle(lobby.fill));
    const seats = await must('bots in every free seat', 8000, (hud, state) => ((WITH_FRIEND ? /^HHB{8}$/ : /^HB{9}$/).test(state.lobbySeats) ? state.lobbySeats : null));
    return { seats, mode: lobby.modeName };
  });
  await step('the second press of Start opens the match', START_MS, () => profiled('start', async () => {
    const { lobby } = await hudNow();
    need(!lobby.drafting, 'the draft is still running');
    openedAt = Date.now();
    await clickAt(middle(lobby.start));
    const hud = await must('the match with a living hero', START_MS, (now) => (now.state === 'Match' && now.hero && now.hero.alive && unitOf(now, now.hero.unit) ? now : null));
    expect(hud.hero.name === lobby.assignedTitle, 'the second press of Start opens the match', 'the draft gave ' + lobby.assignedTitle + ' but the hero is ' + hud.hero.name);
    return { hero: hud.hero.name, level: hud.hero.level, gold: hud.gold };
  }));
  await step('the scene is complete', SCENE_MS, async () => {
    const scene = await must('every model and prop', SCENE_MS, (hud, state) => {
      const s = state.scene;
      return s && s.modelsPending === 0 && s.unitsDrawn > 0 && s.propsTotal > 0 && s.props === s.propsTotal && s.groundPainted ? s : null;
    });
    completeAt = await evaluate(() => performance.now());
    return { units: scene.units, models: scene.modelsLoaded, props: scene.props };
  });
};

const play = async (away) => {
  const home = spot(heroUnit(await hudNow()));
  let bought = null;

  await step('select the hero in the 3D view', MINUTE, async () => {
    await centreHero();
    const { courier, hero } = await hudNow();
    need(courier && courier.alive, 'there is no courier to select first');
    await key('F8');
    await must('the courier selected', 5000, (hud) => hud.selected.length === 1 && hud.selected[0] === courier.unit);
    await clickUnit(hero.unit);
    await must('the clicked hero selected alone', 5000, (hud) => hud.selected.length === 1 && hud.selected[0] === hero.unit);
    return hero.unit;
  });
  await step('move the hero in the 3D view', MINUTE, async () => {
    await centreHero();
    const from = spot(heroUnit(await hudNow()));
    const target = await aimGround();
    await press('right');
    const gap = apart(from, target);
    const at = await must('the hero walking to the click', 20000, (hud) => {
      const now = spot(heroUnit(hud));
      return apart(now, target) <= Math.max(1.5, gap * 0.4) && apart(now, from) > 0.5 ? now : null;
    });
    return { from, target, at };
  });
  await step('open and close the shop', MINUTE, async () => {
    await key('F4');
    await must('the shop open after F4', 5000, (hud) => hud.open.includes('shop'));
    await shoot('shop open');
    await key('F4');
    await must('the shop closed after F4', 5000, (hud) => !hud.open.includes('shop'));
    await clickButton('Toggle(Shop)');
    const hud = await must('the shop open after its button', 5000, (now) => (now.open.includes('shop') ? now : null));
    await clickButton('Toggle(Shop)');
    await must('the shop closed after its button', 5000, (now) => !now.open.includes('shop'));
    return { goods: hud.shop.length };
  });
  await step('buy an item', 2 * MINUTE, async () => {
    await key('F4');
    const hud = await must('goods the hero can buy', 30000, (now) => (now.open.includes('shop') && now.shop.some((row) => row.inReach && row.affordable && row.stock !== 0) ? now : null));
    const open = hud.shop.filter((row) => row.inReach && row.affordable && row.stock !== 0);
    const row = STARTERS.map((name) => open.find((held) => itemName(held.name) === name)).find(Boolean) || open.sort((a, b) => a.cost - b.cost)[0];
    const word = itemName(row.name).split('_').join(' ');
    await clickButton('Search');
    await must('the search box taking text', 5000, (now) => now.focus === 'search');
    await bounded(page.keyboard.type(word, { delay: 60 }), ANSWER_MS, 'typing the search');
    await must('the search text', 5000, (now) => now.search === word);
    await key('Enter');
    await must('the search box let go', 5000, (now) => now.focus === null);
    await clickButton('Pick(' + row.index + ')');
    await must('the item in detail', 5000, (now) => findButton(now, 'Buy(' + row.index + ')'));
    const before = await hudNow();
    const count = (items) => items.filter((item) => itemName(item.name) === itemName(row.name)).reduce((sum, item) => sum + Math.max(1, item.count), 0);
    await clickButton('Buy(' + row.index + ')');
    const after = await must(row.name + ' in the inventory', 10000, (now) => (count(now.hero.items) > count(before.hero.items) ? now : null));
    expect(after.gold < before.gold, 'buy an item', 'gold went from ' + before.gold + ' to ' + after.gold + ' for a price of ' + row.cost);
    bought = row.name;
    return { item: row.name, cost: row.cost, gold: [before.gold, after.gold] };
  });
  const heldItem = (hud) => hud.hero.items.find((item) => item.name === bought || itemName(item.name) === itemName(bought || ''));
  await step('move the item in the inventory', MINUTE, async () => {
    if ((await hudNow()).open.includes('shop')) await key('F4');
    await must('the shop closed', 5000, (hud) => !hud.open.includes('shop'));
    const hud = await hudNow();
    const item = need(heldItem(hud), 'there is no bought item to move');
    const free = need([5, 4, 3, 2, 1, 0].find((slot) => !hud.hero.items.some((held) => held.slot === slot)) ?? null, 'there is no free slot');
    await clickButton('Item(' + item.slot + ')');
    await must('the item armed', 5000, (now) => now.next && now.next.kind === 'drop' && now.next.slot === item.slot);
    await clickButton('Item(' + free + ')');
    await must('the item in slot ' + free, 8000, (now) => now.hero.items.some((held) => held.slot === free && held.name === item.name) && !now.hero.items.some((held) => held.slot === item.slot));
    return { item: item.name, from: item.slot, to: free };
  });
  await step('use the item', MINUTE, async () => {
    const hud = await hudNow();
    const item = need(heldItem(hud), 'there is no bought item to use');
    await centreHero();
    const letter = ITEM_KEYS[item.slot];
    if (letter && !hud.hero.abilities.some((ability) => ability.key === letter)) {
      await key(letter);
    } else {
      await bounded(page.keyboard.down('Shift'), ANSWER_MS, 'holding shift');
      try {
        await clickButton('Item(' + item.slot + ')');
      } finally {
        await page.keyboard.up('Shift');
      }
    }
    if (item.target !== 0) {
      await must('the item waiting for its target', 5000, (now) => now.armed && now.armed.item && now.armed.slot === item.slot);
      if (UNIT_TARGETS.includes(item.target)) {
        await clickUnit(hud.hero.unit);
      } else {
        await aimGround();
        await press();
      }
    }
    const left = await must('the item being used', 12000, (now) => {
      const held = now.hero.items.find((other) => other.slot === item.slot && other.name === item.name);
      return !held || held.count < item.count || held.cooldown > item.cooldown ? { held: held || null } : null;
    });
    return { item: item.name, before: item.count, after: left.held && left.held.count };
  });
  await step('level an ability', MINUTE, async () => {
    const hero = heroOf(await hudNow());
    const open = need(hero.points > 0 && hero.abilities.filter((ability) => ability.learnable), 'the hero has no skill point to spend');
    const first = open.find((ability) => !ability.passive && UNIT_TARGETS.includes(ability.target)) || need(open[0], 'no ability can be learned');
    return raise(first, false);
  });
  await step('send the hero to the lane on the minimap', MINUTE, async () => {
    const from = spot(heroUnit(await hudNow()));
    await walkOnMap(frontOf(await hudNow(), home, 0.46));
    const at = await must('the hero leaving for the lane', 15000, (hud) => (apart(spot(heroUnit(hud)), from) > 3 ? spot(heroUnit(hud)) : null));
    return { from, at };
  });
  await step('send a chat line', MINUTE, async () => {
    await key('Enter');
    await must('the chat box', 5000, (hud) => hud.focus === 'chat');
    await bounded(page.keyboard.type(CHAT_LINE, { delay: 50 }), ANSWER_MS, 'typing the line');
    await must('the typed line', 5000, (hud) => hud.draft === CHAT_LINE);
    await key('Enter');
    const line = await must('the line in the chat', 8000, (hud) => (hud.focus === null ? hud.notices.find((text) => text.includes(CHAT_LINE)) : null));
    return line;
  });
  await step('run a chat command', MINUTE, async () => {
    await key('Enter');
    await must('the chat box', 5000, (hud) => hud.focus === 'chat');
    await bounded(page.keyboard.type('-ms', { delay: 60 }), ANSWER_MS, 'typing the command');
    await must('the typed command', 5000, (hud) => hud.draft === '-ms');
    await key('Enter');
    return must('the move speed answer', 8000, (hud) => hud.notices.find((text) => /movespeed is \d+/.test(text)));
  });
  await step('ping the ground', MINUTE, async () => {
    await centreHero();
    const heard = (hud) => ((hud.heard.events.ping || {}).mine || 0);
    const before = heard(await hudNow());
    const target = await aimGround();
    await bounded(page.keyboard.down('Alt'), ANSWER_MS, 'holding alt');
    try {
      await pause(120);
      await press();
    } finally {
      await page.keyboard.up('Alt');
    }
    const last = await must('the ping', 8000, (hud) => (heard(hud) > before ? hud.heard.events.ping : null));
    const at = [last.x / FIXED_ONE, last.y / FIXED_ONE];
    expect(apart(at, target) < 4, 'ping the ground', 'the ping landed at ' + at.map(Math.round) + ', the click was at ' + target.map(Math.round));
    return { target, at };
  });
  await step('use the glyph', MINUTE, async () => {
    const hud = await hudNow();
    need(hud.glyphLeft === 0, 'the glyph is already on cooldown (' + hud.glyphLeft + ' s)');
    if (hud.hero.abilities.some((ability) => ability.key === 'f')) await clickButton('Glyph');
    else await key('f');
    return { left: await must('the glyph cooldown', 8000, (now) => now.glyphLeft) };
  });
  await step('call the courier', 2 * MINUTE, async () => {
    const { courier } = await hudNow();
    need(courier && courier.alive && courier.at, 'there is no living courier');
    await key('F8');
    await must('the courier selected', 5000, (hud) => hud.selected.length === 1 && hud.selected[0] === courier.unit);
    const hud = await hudNow();
    await clickAt(boardPixel(hud, heroOf(hud).at), 'right');
    const out = await must('the courier flying to the hero', 20000, (now) => (now.courier.at && apart(now.courier.at, courier.at) > 4 ? now.courier.at : null));
    await clickButton('Courier(Home)');
    const back = await must('the courier turning home', 30000, (now) => (now.courier.at && apart(now.courier.at, courier.at) < apart(out, courier.at) - 1 ? now.courier.at : null));
    await key('F1');
    return { from: courier.at, out, back };
  });
  await step('hold the scoreboard', MINUTE, async () => {
    await bounded(page.keyboard.down('Tab'), ANSWER_MS, 'holding tab');
    let rows;
    try {
      rows = await must('the scoreboard', 5000, (hud) => (hud.open.includes('scoreboard') ? hud.scoreboard.length : null));
      await shoot('scoreboard held');
    } finally {
      await page.keyboard.up('Tab');
    }
    await must('the scoreboard gone', 5000, (hud) => !hud.open.includes('scoreboard'));
    expect(rows === 10, 'hold the scoreboard', 'it lists ' + rows + ' players, not 10');
    return { rows };
  });
  await step('toggle the full board', MINUTE, async () => {
    const small = await hudNow();
    const flip = () => (small.hero.abilities.some((ability) => ability.key === 'o') ? clickButton('Board') : key('o'));
    await flip();
    const full = await must('the full board', 5000, (hud) => (hud.board.full && hud.board.rect[2] > small.board.rect[2] ? hud.board.rect : null));
    await shoot('full board');
    await flip();
    await must('the minimap back', 5000, (hud) => !hud.board.full && hud.board.rect[2] === small.board.rect[2]);
    return { full };
  });
  await step('look around on the minimap', MINUTE, async () => {
    const hud = await hudNow();
    const { bounds } = hud.board;
    const target = [bounds[0] + (bounds[2] - bounds[0]) * 0.5, bounds[1] + (bounds[3] - bounds[1]) * 0.35];
    await clickAt(boardPixel(hud, target));
    const camera = await must('the camera at the minimap click', 5000, (now) => (apart([now.camera.x, now.camera.y], target) < (bounds[2] - bounds[0]) * 0.03 ? now.camera : null));
    await shoot('camera moved by the minimap');
    await centreHero();
    return camera;
  });
  await step('lose and regain focus', MINUTE, async () => {
    const before = await read();
    const session = await context.newCDPSession(page);
    await session.send('Emulation.setFocusEmulationEnabled', { enabled: false });
    const other = await context.newPage();
    await other.bringToFront();
    await pause(3000);
    const canvas = await evaluate(() => {
      const lost = !document.hasFocus() || document.hidden;
      document.querySelector('#bevy-canvas').blur();
      return { lost, hidden: document.hidden, blurs: window.__watch.blurs };
    });
    const unfocused = canvas.hidden || (await until('the window losing focus', 5000, (hud) => !hud.window.focused));
    await other.close();
    await page.bringToFront();
    await session.send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await session.detach();
    away.push([before.now, (await read()).now]);
    expect(unfocused, 'lose and regain focus', 'the game never noticed that it lost focus');
    const back = await hudNow();
    await must('ticks after the focus came back', 10000, (hud) => hud.tick >= back.tick + TICKS_PER_SECOND);
    const hero = heroUnit(await hudNow());
    await clickAt(inWindow(back, hero.pixel) ? hero.pixel : [back.window.width / 2, back.window.height / 3]);
    await must('the window focused again', 5000, (hud) => hud.window.focused);
    await centreHero();
    return canvas;
  });
  await step('resize the window', MINUTE, async () => {
    const fits = (size) => (hud) => {
      const { width, height } = hud.window;
      const [left, top, w, h] = hud.board.rect;
      return Math.abs(width - size.width) < 2 && Math.abs(height - size.height) < 2 && left + w > width - 40 && left + w <= width && top + h > height - 40 && top + h <= height;
    };
    await page.setViewportSize(OTHER_SIZE);
    const grown = await until('the larger window', 10000, fits(OTHER_SIZE));
    await centreHero();
    await clickUnit(heroOf(await hudNow()).unit);
    await shoot('larger window');
    await page.setViewportSize(SIZE);
    const back = await until('the first size', 10000, fits(SIZE));
    expect(grown, 'resize the window', 'the view and minimap did not follow ' + OTHER_SIZE.width + 'x' + OTHER_SIZE.height);
    expect(back, 'resize the window', 'the view and minimap did not follow back to ' + SIZE.width + 'x' + SIZE.height);
    return null;
  });
  await step('attack an enemy', 5 * MINUTE, async () => {
    let done;
    for (let turn = 0; turn < 5; turn += 1) {
      done = await strike(home).catch((error) => {
        if (turn === 4 || Date.now() >= stepEnds) throw error;
        return { error: error.message };
      });
      if (done.hit) return done;
    }
    throw new Error(done.ordered ? 'the hero attacked but no enemy lost hit points' : 'the hero never took the attack order');
  });
  await step('attack-move', MINUTE, async () => {
    await comeBack();
    await centreHero();
    const from = spot(heroUnit(await hudNow()));
    if (heroOf(await hudNow()).abilities.some((ability) => ability.key === 'a')) return 'the A key belongs to an ability of this hero';
    await key('a');
    await must('the attack-move cursor', 5000, (hud) => hud.next && hud.next.kind === 'attack');
    const target = await aimGround();
    await press();
    await must('the order leaving the cursor', 5000, (hud) => hud.next === null);
    return must('the hero moving or fighting', 12000, (hud, state) => {
      const order = orderOf(state, hud.hero.unit);
      return apart(spot(heroUnit(hud)), from) > 0.5 || (order && order.attacking) ? { target, at: spot(heroUnit(hud)) } : null;
    });
  });
  await step('cast an ability on a unit', 4 * MINUTE, async () => {
    for (;;) {
      await nearEnemy(home, 9);
      const { ability, mana } = await armAbility(UNIT_TARGETS);
      const [enemy] = enemies(await hudNow());
      const thrown = enemy && await clickUnit(enemy.id).then(() => true, () => false);
      const done = thrown && await until('the cast', 12000, castResult(ability.slot, mana));
      if (done) return { ability: ability.name, target: enemy.id, ...done };
      await settleInput();
      if (Date.now() >= stepEnds) throw new Error(ability.name + ' was aimed at units but never went on cooldown');
    }
  });
  await step('cast an ability on a point', 5 * MINUTE, async () => {
    for (;;) {
      await comeBack();
      await spendPoints();
      const hero = heroOf(await hudNow());
      need(usable(hero, POINT_TARGETS).length, hero.name + ' has no ability aimed at the ground');
      if (usable(hero, POINT_TARGETS).some((ability) => ability.rank > 0)) break;
      if (Date.now() >= stepEnds) throw new Error('the hero reached level ' + hero.level + ' without a rank in a ground ability');
      await strike(home).catch(() => pause(500));
    }
    const { ability, mana } = await armAbility(POINT_TARGETS);
    const target = await aimGround();
    await press();
    const done = await must(ability.name + ' going on cooldown', 12000, castResult(ability.slot, mana));
    return { ability: ability.name, target, ...done };
  });
  await step('fall and come back', 6 * MINUTE, async () => {
    if (revived) return revived;
    while (Date.now() < stepEnds) {
      const hud = await hudNow();
      if (hud.hero && !hud.hero.alive) {
        await comeBack();
        return revived;
      }
      await walkOnMap(frontOf(hud, home, 1)).catch(() => {});
      await until('the hero falling', 15000, (now) => now.hero && !now.hero.alive);
    }
    throw new Error('the hero walked into the enemy base and never fell');
  });
  while (Date.now() < matchEnds - 20000 && (await hudNow()).state === 'Match') {
    await step('play on', 90000, () => roam(home).catch((error) => ({ quiet: error.message })));
  }
  const { state, outcome } = await hudNow();
  report.ended = { state, outcome };
};

(async () => {
  for (const name of ['index.html', 'renderer.mjs', RENDERERS[RENDERER].build + '.js', RENDERERS[RENDERER].build + '_bg.wasm', 'packs/' + GAME + '/' + GAME + '.osdt', 'packs/' + GAME + '/attr_rules.txt', 'assets/rts/models']) {
    if (!fs.existsSync(path.join(build, name))) throw new Error(build + ' is not a packed game build: ' + name + ' is missing');
  }
  fs.rmSync(shotsDir, { recursive: true, force: true });
  fs.mkdirSync(shotsDir, { recursive: true });
  const watchdog = setTimeout(() => {
    broken('run time', 'the run passed ' + RUN_MS / MINUTE + ' minutes');
    finish(null, null);
  }, RUN_MS + MINUTE);
  const relay = WITH_FRIEND ? spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(RELAY_PORT)], { stdio: 'ignore' }) : null;
  if (relay) {
    process.once('exit', () => relay.kill());
    await waitPort(RELAY_PORT);
  }
  const server = await serve(WITH_FRIEND ? openSite() : build);
  const gpu = process.env.FULL_MATCH_GPU || 'vulkan';
  const launch = () => process.env.GAME_GATE ? connectTo(chromium, process.env.GAME_GATE) : chromium.launch({ headless: HEADLESS, executablePath: process.env.CHROME_PATH || undefined, args: ['--no-sandbox', '--no-proxy-server', '--autoplay-policy=no-user-gesture-required', '--enable-precise-memory-info', ...(WITH_FRIEND ? PEER_ARGS : []), ...GPU_ARGS[gpu]] });
  const { browser, adapter } = gpu === 'vulkan' ? await openBrowser(launch) : { browser: await launch(), adapter: null };
  report.adapter = adapter;
  try {
    context = await browser.newContext({ viewport: SIZE });
    if (adapter && RENDERER === 'webgpu') await mirrorFrames(context);
    await context.addInitScript(hooks);
    page = await context.newPage();
    page.setDefaultTimeout(ANSWER_MS);
    attachPage();
    await enterMatch(server.url);
    report.drawn = await evaluate(() => {
      const d = document.body.dataset;
      return { renderer: d.renderer || null, reason: d.rendererReason || '', lost: d.rendererLost || '', backend: (window.__scene && window.__scene.backend) || null };
    }).catch((error) => ({ renderer: null, reason: error.message, lost: '', backend: null }));
    expect(report.drawn.renderer === RENDERER && report.drawn.backend === RENDERERS[RENDERER].backend && !report.drawn.lost, 'renderer', 'asked for ' + RENDERER + ', the page reports ' + JSON.stringify(report.drawn));
    report.gpu = await evaluate(() => {
      const gl = document.createElement('canvas').getContext('webgl2');
      const names = gl && gl.getExtension('WEBGL_debug_renderer_info');
      return names ? gl.getParameter(names.UNMASKED_RENDERER_WEBGL) : null;
    }).catch(() => null);
    const { hud, now, appState } = await read();
    if (need(hud, 'the page publishes no __hud') && appState === 'Match') {
      matchEnds = Date.now() + MATCH_MS;
      const away = [];
      const stop = watchPage();
      try {
        await (ENDING ? playToTheEnd() : play(away));
      } catch (error) {
        broken('match', String(error.message || error).split('\n')[0]);
      }
      await stop();
      await shoot('the end');
      await judge(now, away);
      await profiled('play', () => pause(PROFILE_MS)).catch((error) => console.log('FULL_MATCH NOTE no profile: ' + error.message));
    } else {
      broken('match', 'the page is in ' + appState + ', no action of the match was checked');
    }
  } catch (error) {
    broken('run', String(error.stack || error).split('\n').slice(0, 2).join(' '));
  }
  await shooting;
  if (report.shots.length) await contactSheet().catch((error) => broken('contact sheet', error.message.split('\n')[0]));
  clearTimeout(watchdog);
  await finish(browser, server);
})().catch((error) => {
  console.log('FULL_MATCH FAIL ' + (error.stack || error));
  process.exit(2);
});
