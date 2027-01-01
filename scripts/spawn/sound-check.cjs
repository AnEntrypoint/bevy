'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { CHROMIUM, HEADLESS_ARGS } = require('../lib/browser-window.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { CHROME_ARGS } = require('../kaggle/browser.cjs');
const { serve } = require('../static-serve.cjs');
const { usesSound, verdict, heard } = require('./audible.cjs');

const VIEWPORT = { width: 960, height: 540 };
const AUTOPLAY = '--autoplay-policy=document-user-activation-required';
const BEFORE_MS = 5000;
const STEP_MS = 5000;
const HEARD_ENOUGH = 16;
const TAP_ROUNDS = 4;
const SOUND_FILE = /\.(mp3|ogg|wav|m4a|flac|opus)(\?|$)/i;
const ROUNDS = [['click'], ['Space'], ['KeyW'], ['KeyE'], ['click'], ['KeyS'], ['KeyA'], ['KeyD']];

function tap() {
  const taps = new Map(), contexts = new Set(), elements = new Set();
  const join = AudioNode.prototype.connect;
  const Native = window.AudioContext;
  window.AudioContext = class AudioContext extends Native { constructor(options) { super(options); contexts.add(this); } };
  AudioNode.prototype.connect = function (to, ...ports) {
    const answer = join.call(this, to, ...ports);
    if (to instanceof AudioDestinationNode && !(to.context instanceof OfflineAudioContext)) {
      let meter = taps.get(to.context);
      if (!meter) { meter = to.context.createAnalyser(); meter.fftSize = 32768; taps.set(to.context, meter); contexts.add(to.context); }
      join.call(this, meter);
    }
    return answer;
  };
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () { elements.add(this); return play.call(this); };
  const wave = new Float32Array(32768), times = new WeakMap();
  window.__heard = () => {
    let level = 0;
    for (const meter of taps.values()) {
      meter.getFloatTimeDomainData(wave);
      let sum = 0;
      for (const s of wave) sum += s * s;
      level = Math.max(level, Math.sqrt(sum / wave.length));
    }
    let media = 0;
    for (const one of elements) {
      const before = times.get(one) ?? 0;
      if (!one.paused && !one.muted && one.volume > 0 && one.currentTime !== before) media += 1;
      times.set(one, one.currentTime);
    }
    const running = [...contexts].find((one) => one.state === 'running');
    return { level, media, states: [...contexts].map((one) => one.state), clock: running?.currentTime ?? null, wall: performance.now() / 1000 };
  };
}

async function asked(hand, expression) {
  const { result, exceptionDetails } = await hand.send('Runtime.evaluate', { expression, returnByValue: true, userGesture: false });
  if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
  return result.value;
}

const REVEALED = "(() => { const at = document.getElementById('spawn-loading'); return !at || Boolean(at.dataset.done) || at.hidden; })()";

async function listen(page, hand, ms, into) {
  const until = Date.now() + ms;
  while (Date.now() < until) {
    await page.waitForTimeout(500);
    into.push(await asked(hand, 'window.__heard()'));
  }
}

async function revealed(page, hand, withinMs) {
  const begun = Date.now();
  while (Date.now() - begun < withinMs) {
    await page.waitForTimeout(STEP_MS);
    if (await asked(hand, REVEALED)) return Math.round((Date.now() - begun) / 1000);
  }
  return null;
}

async function tapped(context, address, withinMs) {
  const page = await context.newPage(), samples = [];
  await page.addInitScript(tap);
  await page.bringToFront();
  await page.goto(address, { timeout: withinMs });
  const hand = await context.newCDPSession(page);
  if ((await revealed(page, hand, withinMs)) === null) return null;
  await listen(page, hand, BEFORE_MS, samples);
  const early = samples.splice(0);
  await hand.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await hand.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: VIEWPORT.width * 0.7, y: VIEWPORT.height / 2 }] });
  await page.waitForTimeout(80);
  await hand.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  for (let round = 0; round < TAP_ROUNDS && heard(samples) < HEARD_ENOUGH; round++) await listen(page, hand, STEP_MS, samples);
  await page.close();
  return { early, samples };
}

async function soundCheck(site, out, { withinMs = Number(process.env.SOUND_WITHIN_MS || 600000), say = () => {} } = {}) {
  fs.mkdirSync(out, { recursive: true });
  const isAddress = /^https?:/.test(site);
  const declared = isAddress ? null : usesSound(path.resolve(site));
  const files = isAddress ? null : await serve(path.resolve(site));
  const address = files ? files.url + '/index.html' : site;
  const profile = fs.mkdtempSync(path.join(out, 'profile-'));
  const context = await chromium.launchPersistentContext(profile, { executablePath: CHROMIUM, headless: false, viewport: VIEWPORT, args: [...CHROME_ARGS, ...HEADLESS_ARGS, '--mute-audio', AUTOPLAY], ignoreDefaultArgs: ['--autoplay-policy=no-user-gesture-required'] });
  const said = [], missing = new Set();
  try {
    const page = await context.newPage();
    page.on('console', (line) => { if (line.type() === 'error' || line.type() === 'warning') said.push(line.text().slice(0, 300)); });
    page.on('response', (answer) => { if (answer.status() >= 400 && SOUND_FILE.test(answer.url())) missing.add(answer.status() + ' ' + answer.url()); });
    page.on('pageerror', (error) => said.push('thrown: ' + String(error.message).slice(0, 300)));
    await page.addInitScript(tap);
    await page.bringToFront();
    await page.goto(address, { timeout: withinMs });
    const hand = await context.newCDPSession(page);
    const took = await revealed(page, hand, withinMs);
    say('revealed ' + (took === null ? 'never' : 'after ' + took + ' s'));
    const before = [], after = [];
    await listen(page, hand, BEFORE_MS, before);
    for (const [act] of ROUNDS) {
      if (act === 'click') await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 2);
      else { await page.keyboard.down(act); await page.waitForTimeout(300); await page.keyboard.up(act); }
      await listen(page, hand, STEP_MS * 2, after);
      say(act + ' level ' + Math.max(0, ...after.slice(-20).map((one) => one.level)).toFixed(5) + ' states ' + after.at(-1).states.join(','));
      if (heard(after) >= HEARD_ENOUGH) break;
    }
    await page.screenshot({ path: path.join(out, 'sound.png') });
    await page.close();
    const touched = took === null ? null : await tapped(context, address, withinMs);
    const result = { ...verdict({ declared, revealed: took !== null, before, after, touched: touched?.samples ?? null, missing: [...missing], said: [...new Set(said)] }), said: [...new Set(said)].slice(0, 60) };
    fs.writeFileSync(path.join(out, 'sound.json'), JSON.stringify({ ...result, declared, before, after, touched }));
    return result;
  } finally {
    await context.close();
    fs.rmSync(profile, { recursive: true, force: true });
    files?.close?.();
  }
}

module.exports = { soundCheck };

if (require.main === module) {
  const [site, out] = process.argv.slice(2);
  if (!site) { console.error('node scripts/spawn/sound-check.cjs <site folder or address> [out folder]'); process.exit(1); }
  soundCheck(site, path.resolve(out || 'target/spawn-sound'), { say: (line) => console.error(line) }).then(({ code, lines, said }) => {
    for (const line of [...lines, ...said.map((line) => 'page: ' + line)]) console.log(line);
    console.log(code === 0 ? 'sound checked' : code === 3 ? 'UNCHECKED' : 'SOUND CHECK FAILED');
    process.exit(code);
  }, (error) => { console.log('sound check could not run: ' + error.message); process.exit(1); });
}
