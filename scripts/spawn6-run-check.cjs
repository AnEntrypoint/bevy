'use strict';
const http = require('node:http');
const { HEADLESS } = require('./lib/browser-window.cjs');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright-core');
const { CHROME_ARGS, mirrorFrames } = require('./kaggle/browser.cjs');

const ROOT = path.join(__dirname, '..'), WEB = path.join(ROOT, 'web'), STANDINS = path.join(__dirname, 'spawn6-page/standins.mjs');
const [site, out] = process.argv.slice(2), KEEP = process.env.KEEP_MODULES === '1', HOLD = Number(process.env.HOLD_MS || 8000), GPU = process.env.GPU ?? '', YARDS = process.env.YARDS, ENGINE = process.env.ENGINE || path.join(WEB, 'spawn/engine');
if (!site || !out) { console.error('usage: node scripts/spawn6-run-check.cjs <site dir> <out dir>'); process.exit(2); }
fs.mkdirSync(out, { recursive: true });
const WITH_YARDS = "import * as yards from '/yards/jayzee_spawn.js';\nimport { setEngine } from '../physics/engine.mjs';\nconst lacks = {};\nif (!yards.yard_face) { lacks.yard_face = () => {}; console.warn('check: this engine has no yard_face; bodies are not turned by hand'); }\nsetEngine({ ...yards, ...lacks }, (await yards.default()).memory);\n";
const TYPES = { '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html', '.json': 'application/json', '.wasm': 'application/wasm', '.woff2': 'font/woff2', '.wav': 'audio/wav', '.mp3': 'audio/mpeg', '.png': 'image/png', '.jpg': 'image/jpeg', '.webp': 'image/webp' };
const isFile = (file) => fs.existsSync(file) && fs.statSync(file).isFile();
const lacksOf = (first, seen = new Set(), lacks = []) => {
  const waiting = [first];
  while (waiting.length > 0) {
    const file = waiting.pop();
    if (seen.has(file)) continue;
    seen.add(file);
    if (!isFile(file)) { lacks.push(path.relative(WEB, file)); continue; }
    if (file.includes('/vendor/') || file.includes('/engine/')) continue;
    for (const [, name] of fs.readFileSync(file, 'utf8').matchAll(/(?:from|import)\s*\(?\s*["'](\.[^"']+\.m?js)["']/g)) waiting.push(path.join(path.dirname(file), name));
  }
  return lacks;
};
const PARTS = { draw: 'draw/index.mjs', physics: 'physics/index.mjs', rooms: 'net/index.mjs' }, wanted = new Set((process.env.STANDINS ?? 'rooms').split(',')), stands = new Set();
for (const [part, file] of Object.entries(PARTS)) {
  const lacks = lacksOf(path.join(WEB, 'spawn6', file));
  if (wanted.has(part) || lacks.length > 0) stands.add('/spawn6/' + file);
  if (part === 'physics' && !YARDS && lacks.length === 0 && !stands.has('/spawn6/' + file) && !fs.readFileSync(path.join(ENGINE, 'spawn.js'), 'utf8').includes('yard_new')) { stands.add('/spawn6/' + file); console.log('physics waits for an engine with yard_new'); }
  if (lacks.length > 0) console.log(part + ' waits for ' + lacks.join(', '));
}
console.log('stand-ins: ' + ([...stands].join(' ') || 'none'));
const server = http.createServer((ask, answer) => {
  const name = path.posix.normalize(decodeURIComponent(new URL(ask.url, 'http://x').pathname));
  const own = path.join(site, name === '/' ? 'index.html' : name), fresh = path.join(WEB, name);
  const file = stands.has(name) ? STANDINS : name.startsWith('/spawn/engine/') ? path.join(ENGINE, path.basename(name)) : !KEEP && /^\/(spawn6|spawn|shell)\//.test(name) && isFile(fresh) ? fresh : own;
  if (YARDS && name.startsWith('/yards/')) { const its = path.join(YARDS, path.basename(name)); answer.writeHead(200, { 'content-type': TYPES[path.extname(its)] }); fs.createReadStream(its).pipe(answer); return; }
  if (YARDS && name === '/spawn6/page/start.mjs') { answer.writeHead(200, { 'content-type': 'text/javascript' }); answer.end(WITH_YARDS + fs.readFileSync(file, 'utf8')); return; }
  if (!isFile(file)) { answer.writeHead(404); answer.end(); return; }
  answer.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' });
  fs.createReadStream(file).pipe(answer);
});

(async () => {
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const address = 'http://127.0.0.1:' + server.address().port + '/', said = new Map(), missing = new Set();
  const note = (text) => {
    const [first, ...rest] = text.split('\n'), frames = rest.filter((line) => /^\s+at /.test(line) && !/faults\.mjs|page\/index\.mjs|world\.mjs:\d+:\d+\)$|desk\.mjs/.test(line)).slice(0, 3).map((line) => line.trim().replace(/http:\/\/[^/]+/, ''));
    const kind = first.replace(/\d+/g, '#').slice(0, 400), its = said.get(kind) ?? { first: first.slice(0, 500), count: 0, frames };
    its.count += 1;
    said.set(kind, its);
  };
  const icd = { nvidia: '/usr/share/vulkan/icd.d/nvidia_icd.json', amd: '/usr/share/vulkan/icd.d/radeon_icd.json' }[GPU];
  if (GPU !== '' && icd === undefined) throw new Error(GPU + ' is not nvidia or amd');
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || '/usr/bin/chromium', headless: HEADLESS,
    args: icd ? [...CHROME_ARGS, '--no-proxy-server', '--mute-audio'] : ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-webgpu-adapter=swiftshader', '--enable-unsafe-webgpu'],
    env: icd ? { ...process.env, VK_ICD_FILENAMES: icd, VK_DRIVER_FILES: icd } : process.env,
  });
  let failed = 0, visits = 0;
  const check = (name, isRight, facts = '') => { if (!isRight) failed += 1; console.log((isRight ? 'ok   ' : 'FAIL ') + name + (facts === '' ? '' : ': ' + facts)); };
  try {
    const context = await browser.newContext({ viewport: { width: 960, height: 540 } });
    if (GPU) await mirrorFrames(context);
    const page = await context.newPage();
    page.on('console', (line) => { if (['error', 'warning'].includes(line.type()) && !/allow-scripts and allow-same-origin|AudioContext was not allowed to start|Failed to load resource|ws:\/\/127\.0\.0\.1:9/.test(line.text())) note(line.type() + ' ' + line.text()); });
    page.on('framenavigated', (frame) => { if (frame === page.mainFrame()) { visits += 1; if (visits > 1) note('error the page loaded again'); } });
    page.on('pageerror', (error) => note('thrown ' + String(error.stack ?? error)));
    page.on('response', (its) => { if (its.status() >= 400) missing.add(its.status() + ' ' + new URL(its.url()).pathname); });
    if (stands.has('/spawn6/draw/index.mjs')) await page.addInitScript(() => { if (!navigator.gpu) Object.defineProperty(navigator, 'gpu', { value: {} }); });
    const began = Date.now();
    await page.goto(address + '?relay=' + encodeURIComponent(process.env.RELAY || 'ws://127.0.0.1:9') + (icd ? '' : '&software=1'));
    const started = await page.evaluate(async (longest) => {
      const until = Date.now() + longest;
      for (;;) {
        const its = await import('/spawn6/page/start.mjs');
        globalThis.kit = its.running;
        if (its.running?.drawn === true) return true;
        if (Date.now() > until || /did not start|cannot draw/.test(document.getElementById('spawn-loading')?.textContent ?? '')) return document.getElementById('spawn-loading')?.textContent.replace(/\s+/g, ' ');
        await new Promise((done) => setTimeout(done, 50));
      }
    }, Number(process.env.START_MS || 60000));
    check('the game starts', started === true, started === true ? (Date.now() - began) / 1000 + ' s' : started);
    await page.screenshot({ path: path.join(out, 'start.png') });
    if (started === true) { await page.waitForTimeout(3000); await page.screenshot({ path: path.join(out, 'soon.png') }); }
    if (started === true) {
      const facts = () => page.evaluate(() => {
        const { world } = kit, me = world.localPlayer(), at = new Float64Array(7), kinds = {};
        if (me) world.poseOf(me, at);
        for (const row of me ? world.rows(me.place) : []) kinds[row.kind] = (kinds[row.kind] ?? 0) + 1;
        return { place: me?.place, feet: [...at.slice(0, 3)].map((v) => Number(v.toFixed(2))), grounded: me?.touch?.grounded ?? null, rows: kinds, eye: [...world.view.position].map((v) => Number(v.toFixed(2))), yaw: Number(world.view.yaw.toFixed(2)), ticks: kit.ticks, frames: kit.frames, longest: kit.longest, scriptMs: Number((world.stats?.scriptMs ?? 0).toFixed(2)), page: kit.page.facts };
      });
      await page.waitForTimeout(1500);
      const first = await facts();
      console.log('     ' + JSON.stringify(first));
      check('a player stands in a place', first.place !== undefined && first.feet.every(Number.isFinite));
      const wire = process.env.PROFILE === '1' ? await page.context().newCDPSession(page) : null;
      if (wire) { await wire.send('Profiler.enable'); await wire.send('Profiler.setSamplingInterval', { interval: 1000 }); await wire.send('Profiler.start'); }
      await page.mouse.click(480, 270);
      let walked = first, far = 0;
      const tried = [];
      for (const key of ['w', 's', 'd', 'a']) {
        const from = await facts();
        await page.keyboard.down(key); await page.waitForTimeout(1000); await page.keyboard.up(key); await page.waitForTimeout(400);
        walked = await facts();
        far = Math.hypot(walked.feet[0] - from.feet[0], walked.feet[2] - from.feet[2]);
        tried.push(key + ' ' + far.toFixed(2) + ' m');
        if (far > 0.5) break;
      }
      if (wire) fs.writeFileSync(path.join(out, 'start.cpuprofile'), JSON.stringify((await wire.send('Profiler.stop')).profile));
      check('the keys walk', far > 0.5, tried.join(', '));
      await page.keyboard.press('Space');
      const top = await page.evaluate(async () => { const { world } = kit, at = new Float64Array(7); let most = -1e9; for (let k = 0; k < 40; k += 1) { world.poseOf(world.localPlayer(), at); most = Math.max(most, at[1]); await new Promise((done) => setTimeout(done, 20)); } return most; });
      check('Space jumps', top - walked.feet[1] > 0.3, (top - walked.feet[1]).toFixed(2) + ' m');
      await page.mouse.move(480, 270); await page.mouse.down(); await page.mouse.move(640, 270, { steps: 5 }); await page.mouse.up();
      await page.waitForTimeout(200);
      const turned = await facts();
      check('a drag turns the view', Math.abs(turned.yaw - walked.yaw) > 0.05, walked.yaw + ' to ' + turned.yaw);
      const keys = await page.evaluate(() => [...new Set(Object.values(kit.game.config?.inputs?.actions ?? {}).flatMap((its) => its.keys ?? []))].filter((key) => typeof key === 'string'));
      const pressed = [], unpressed = [];
      for (const key of keys) { const name = { space: 'Space', shift: 'Shift', enter: 'Enter', escape: 'Escape', tab: 'Tab' }[key.toLowerCase()] ?? (/^f\d+$/i.test(key) ? key.toUpperCase() : key); try { await page.keyboard.press(name, { delay: 60 }); await page.waitForTimeout(120); await page.keyboard.press(name, { delay: 60 }); pressed.push(key); } catch { unpressed.push(key); } }
      check('every key of the game can be pressed', unpressed.length === 0, pressed.join(' ') + (unpressed.length ? '; not ' + unpressed.join(' ') : ''));
      const tour = await page.evaluate(async () => {
        const { world } = kit, home = world.localPlayer().place, wait = (ms) => new Promise((done) => setTimeout(done, ms)), seen = {};
        for (const name of world.placeNames()) {
          if (name !== world.localPlayer().place) world.transfer(world.localPlayer(), name);
          await wait(1200);
          const me = world.localPlayer(), all = [...world.rows(me.place)].filter((row) => row.kind === 'object' && row.data.parent === undefined), every = Math.max(1, Math.ceil(all.length / 30)), at = new Float64Array(7);
          for (let k = 0; k < all.length; k += every) { if (!all[k].alive) continue; world.poseOf(all[k], at); world.putFeet(me, { x: at[0], y: at[1] + 1, z: at[2] + 1 }, true); await wait(150); }
          seen[name] = { in: me.place, rows: [...world.rows(me.place)].length, visited: Math.ceil(all.length / every), page: kit.page.facts.place };
        }
        if (world.localPlayer().place !== home) { world.transfer(world.localPlayer(), home); await wait(600); }
        return seen;
      });
      check('every place can be entered', Object.entries(tour).every(([name, its]) => its.in === name && its.page === name), JSON.stringify(tour));
      await page.waitForTimeout(HOLD);
      const last = await facts(), seconds = await page.evaluate(async () => { const from = kit.ticks, at = performance.now(); await new Promise((done) => setTimeout(done, 2000)); return (kit.ticks - from) / ((performance.now() - at) / 1000); });
      check('thirty ticks a second', seconds > 27, seconds.toFixed(1));
      console.log('     ' + JSON.stringify(last));
      await page.screenshot({ path: path.join(out, 'play.png') });
    }
  } finally { await browser.close(); server.close(); }
  for (const text of missing) console.log('missing ' + text);
  for (const { first, count, frames } of said.values()) console.log('x' + count + ' ' + first + (frames.length ? '\n     ' + frames.join('\n     ') : ''));
  const wrong = [...said.keys()].filter((text) => !text.startsWith('warning')).length;
  check('nothing went wrong', wrong === 0 && missing.size === 0, wrong + ' errors, ' + (said.size - wrong) + ' warnings, ' + missing.size + ' missing');
  process.exit(failed === 0 ? 0 : 1);
})().catch((error) => { console.error(error); process.exit(1); });
