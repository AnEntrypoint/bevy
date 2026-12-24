'use strict';
const http = require('node:http');
const { HEADLESS } = require('./lib/browser-window.cjs');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright-core');

const ROOT = path.join(__dirname, '..'), GAME = path.join(__dirname, 'spawn6-page/game'), DOUBLES = path.join(__dirname, 'spawn6-page/doubles.mjs');
const OUT = process.argv[2], REAL = process.env.REAL_SOUNDS;
if (!OUT) { console.error('usage: node scripts/spawn6-page-check.cjs <out dir>'); process.exit(2); }
fs.mkdirSync(OUT, { recursive: true });
const TYPES = { '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html', '.woff2': 'font/woff2', '.wav': 'audio/wav', '.png': 'image/png' };
const wav = (seconds, hertz) => {
  const rate = 22050, count = Math.floor(seconds * rate), its = Buffer.alloc(44 + count * 2);
  its.write('RIFF', 0); its.writeUInt32LE(36 + count * 2, 4); its.write('WAVEfmt ', 8); its.writeUInt32LE(16, 16); its.writeUInt16LE(1, 20); its.writeUInt16LE(1, 22); its.writeUInt32LE(rate, 24); its.writeUInt32LE(rate * 2, 28); its.writeUInt16LE(2, 32); its.writeUInt16LE(16, 34); its.write('data', 36); its.writeUInt32LE(count * 2, 40);
  for (let at = 0; at < count; at += 1) its.writeInt16LE(Math.round(Math.sin((at / rate) * hertz * Math.PI * 2) * 12000), 44 + at * 2);
  return its;
};
const DOT = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');
const MADE = { '/game/media/tone.wav': wav(0.4, 440), '/game/media/music-long.wav': wav(6, 220), '/game/media/dot.png': DOT, ...Object.fromEntries(['load', 'media', 'previews'].map((name) => ['/game/' + name + '.mjs', 'export default {};'])) };
const page_ = fs.readFileSync(path.join(ROOT, 'web/spawn6/page/index.html'), 'utf8').replace(/{{title}}/g, 'Page check').replace(/{{description}}/g, 'a check').replace(/{{lang}}/g, 'en').replace(/{{cover}}/g, 'game/media/dot.png');
const DOUBLED = new Set(['/spawn6/world/world.mjs', '/spawn6/draw/index.mjs', '/spawn6/physics/index.mjs', '/spawn6/net/index.mjs']);
const fileOf = (name) => {
  if (DOUBLED.has(name)) return DOUBLES;
  if (name.startsWith('/game/real/')) return REAL ? path.join(REAL, path.basename(name)) : null;
  if (name.startsWith('/game/')) return path.join(GAME, name.slice(6));
  return path.join(ROOT, 'web', name);
};
const server = http.createServer((ask, answer) => {
  const name = path.posix.normalize(decodeURIComponent(new URL(ask.url, 'http://x').pathname));
  const file = fileOf(name), isTitle = name === '/game/world.mjs' && isSlow, body = name === '/' ? page_ : MADE[name] ?? (file && fs.existsSync(file) && fs.statSync(file).isFile() ? fs.readFileSync(file) : null);
  if (body === null) { answer.writeHead(404); answer.end(); return; }
  answer.writeHead(200, { 'content-type': name === '/' ? 'text/html' : TYPES[path.extname(name)] ?? 'application/octet-stream' });
  if (name === '/game/scripts/ui.js' && isSlow) { setTimeout(() => answer.end(body), 1500); return; }
  answer.end(isTitle ? String(body).replace('config: { inputs,', 'config: { ui: { startScreen: true }, inputs,') : body);
});

let isSlow = false;
const results = [];
const check = async (name, run) => { try { const said = await run(); results.push([true, name]); console.log('ok   ' + name + (said ? ': ' + said : '')); } catch (error) { results.push([false, name]); console.log('FAIL ' + name + ': ' + String(error.message).split('\n').slice(0, 4).join(' | ')); } };
const same = (got, want, what = '') => { if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what} got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`); };
const truly = (value, what) => { if (!value) throw new Error(what); };

(async () => {
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const address = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium', headless: HEADLESS, args: ['--no-sandbox', '--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'] });
  const open = async (how, query = '') => {
    const context = await browser.newContext(how), page = await context.newPage(), noise = [];
    page.on('console', (said) => { if ((said.type() === 'error' || said.type() === 'warning') && !/allow-scripts and allow-same-origin|AudioContext was not allowed to start/.test(said.text())) noise.push(said.text().slice(0, 400)); });
    page.on('pageerror', (error) => noise.push(String(error.stack).slice(0, 600)));
    await page.addInitScript(() => { if (!navigator.gpu) Object.defineProperty(navigator, 'gpu', { value: {} }); });
    await page.addInitScript(() => { globalThis.seenFirst = []; addEventListener('DOMContentLoaded', () => { const at = document.getElementById('spawn-loading'); if (at === null) return; new MutationObserver(() => { if (at.dataset.done && seenFirst.length === 0) seenFirst.push(document.getElementById('spawn6-hud')?.contentDocument.getElementById('score')?.textContent ?? null); }).observe(at, { attributes: true }); }); });
    await page.goto(address + query);
    await page.evaluate(async () => { const until = Date.now() + 20000; for (;;) { const its = await import('/spawn6/page/start.mjs'); globalThis.kit = its.running; if (its.running?.drawn === true) return; if (Date.now() > until) throw new Error('the game did not start: ' + document.getElementById('spawn-saying')?.textContent); await new Promise((done) => setTimeout(done, 50)); } }).catch((error) => { console.log(noise.join('\n')); throw error; });
    return { page, noise, hud: async () => (await page.$('#spawn6-hud')).contentFrame() };
  };
  try {
    const { page, noise, hud } = await open({ viewport: { width: 960, height: 540 } });
    await page.waitForTimeout(500);
    let frame = await hud();
    await check('the loading page goes and the HUD stands with its font, its classes and its pictures', async () => {
      const said = await frame.evaluate(async () => { await document.fonts.ready; const el = document.getElementById('score'), css = getComputedStyle(el); return { text: el.textContent, back: css.backgroundColor, left: css.left, font: document.fonts.check("16px 'Geist Pixel Square'"), family: css.fontFamily, picture: document.getElementById('pic').naturalWidth, mounted: document.getElementById('tome-game-mount').dataset.mounted }; });
      same([said.text, said.back, said.left, said.font, said.picture, said.mounted], ['Score 1', 'rgb(239, 68, 68)', '16px', true, 1, 'player/me']);
      truly(said.family.includes('Geist Pixel Square'), said.family);
      truly(!(await page.isVisible('#spawn-loading')), 'the loading page still stands');
    });
    await check('no microphone before a press', async () => { const name = await frame.evaluate(() => navigator.mediaDevices.getUserMedia({ audio: true }).then(() => 'given', (error) => error.name)); same(name, 'NotAllowedError'); });
    await check('a change of state alters the text and keeps every element, the focus and what is typed', async () => {
      await frame.click('#chat');
      await page.keyboard.type('a d');
      await frame.evaluate(() => { window.was = [document.getElementById('score'), document.getElementById('chat')]; });
      await page.evaluate(() => kit.world.set('@world', 'state.score', 2));
      await page.waitForTimeout(200);
      const said = await frame.evaluate(() => [document.getElementById('score').textContent, was[0] === document.getElementById('score'), was[1] === document.getElementById('chat'), document.activeElement.id, was[1].value]);
      same(said, ['Score 2', true, true, 'chat', 'a d']);
      same(await page.evaluate(() => kit.world.inputs.filter((its) => its.name === 'jump').length), 0, 'typing is no input;');
      await frame.evaluate(() => document.activeElement.blur());
    });
    await check('a still state renders nothing', async () => {
      const count = await frame.evaluate(async () => { let made = 0; const watch = new MutationObserver((list) => { made += list.length; }); watch.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true }); await new Promise((done) => setTimeout(done, 700)); watch.disconnect(); return made; });
      same(count, 0);
    });
    await check('a button of the HUD sends its action with its data exactly once', async () => {
      await frame.click('#buy');
      await page.waitForTimeout(200);
      same(await page.evaluate(() => kit.world.inputs.filter((its) => its.name === 'buy').map((its) => its.data)), [{ item: 'hat' }]);
    });
    await check('keys reach the game once, held keys drive the axis', async () => {
      await page.mouse.click(700, 300);
      await page.keyboard.press('Space');
      await page.keyboard.down('d');
      await page.waitForTimeout(150);
      const held = await page.evaluate(() => kit.world.axes.moveX);
      await page.keyboard.up('d');
      await page.waitForTimeout(150);
      same([held, await page.evaluate(() => kit.world.axes.moveX), await page.evaluate(() => kit.world.inputs.filter((its) => its.name === 'jump').length)], [1, 0, 1]);
    });
    await check('the pointer knows its place on the page and whether it stands on the HUD', async () => {
      const at = () => page.evaluate(() => { const { x, y, ndcX, ndcY, overUi } = kit.page.input.state.pointer; return [x, y, ndcX, ndcY, overUi]; });
      await page.mouse.move(720, 135); await page.waitForTimeout(80);
      same(await at(), [720, 135, 0.5, 0.5, false]);
      const box = await (await frame.$('#buy')).boundingBox();
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2); await page.waitForTimeout(80);
      const [x, y, , , overUi] = await at();
      same([Math.abs(x - box.x - box.width / 2) < 1, Math.abs(y - box.y - box.height / 2) < 1, overUi], [true, true, true]);
      await page.mouse.move(720, 135); await page.waitForTimeout(80);
      same((await at())[4], false);
    });
    await check('a drag turns the look', async () => {
      await page.mouse.move(600, 300); await page.mouse.down(); await page.mouse.move(700, 300, { steps: 4 }); await page.mouse.up();
      await page.waitForTimeout(100);
      truly((await page.evaluate(() => kit.world.view.yaw)) < -0.1, 'yaw ' + (await page.evaluate(() => kit.world.view.yaw)));
    });
    await check('a thing pinned to the world stands where the world is drawn', async () => {
      const box = await frame.evaluate(() => { const r = document.getElementById('over').getBoundingClientRect(); return [r.x + r.width / 2, r.bottom, getComputedStyle(document.getElementById('over')).visibility]; });
      const want = await page.evaluate(() => { const out = [0, 0, 0]; kit.draw.project(2, 2, -5, out); return out; });
      truly(Math.abs(box[0] - want[0]) < 1.5 && Math.abs(box[1] - want[1]) < 1.5 && box[2] === 'visible', JSON.stringify([box, want]));
    });
    await check('the other player has a name tag, its markup is text', async () => {
      const text = await page.evaluate(() => [...document.querySelectorAll('#spawn6-tags > div')].map((el) => [el.shadowRoot.textContent, el.style.display]));
      same(text, [['<b>Kim</b> 5.5', '']]);
      const at = await page.evaluate(() => { const r = document.querySelector('#spawn6-tags > div').getBoundingClientRect(), out = [0, 0, 0]; kit.draw.project(2, 1.92, -5, out); return [r.x + r.width / 2 - out[0], r.bottom - out[1]]; });
      truly(Math.abs(at[0]) < 1 && Math.abs(at[1]) < 1, 'off by ' + at);
      same(await page.evaluate(() => [kit.page.facts.surface, document.querySelector('#spawn6-touch').checkVisibility()]), ['keyboard', false], 'a desktop without touch controls;');
    });
    await check('a sign is drawn from its html, changes with its state and hears a press', async () => {
      await page.waitForFunction(() => kit.page.panels.of(6) !== null, null, { timeout: 8000 });
      const drawn = await page.evaluate(() => { const its = kit.page.panels.of(6), at = its.canvas.getContext('2d').getImageData(4, 4, 1, 1).data; return [its.width, its.metres, its.facing, [...at], its.serial]; });
      same(drawn, [400, 0.4, 'player', [239, 68, 68, 255], 1]);
      await page.mouse.click(60 + 100, 540 - 260 + 55);
      await page.waitForTimeout(100);
      same(await page.evaluate(() => kit.world.heard.map((its) => [its.name, its.payload.by, its.sourceId])), [['ui:buy', 'player/me', 'sign']]);
      await page.evaluate(() => kit.world.set('sign', 'state.sold', true));
      await page.waitForFunction(() => kit.page.panels.of(6).serial === 2, null, { timeout: 5000 });
      await page.mouse.click(60 + 100, 540 - 260 + 55);
      await page.waitForTimeout(100);
      same(await page.evaluate(() => kit.world.heard.length), 1, 'a disabled button;');
    });
    await check('sound runs after the first press: a one-shot starts and ends, music plays', async () => {
      await page.evaluate(() => { kit.world.emit('playSound', { clip: 'cdn/tone.wav', soundId: 's1' }, 'bell'); kit.world.set('@world', 'music', { layers: { main: { ref: 'cdn/music-long.wav', loop: true, volume: 0.6, at: Date.now() - 2000 } }, duck: null }); });
      await page.waitForFunction(() => kit.world.ended.length > 0, null, { timeout: 5000 });
      const said = await page.evaluate(() => [kit.page.audio.on, kit.world.started.map((its) => its.soundId), kit.world.ended.map((its) => [its.soundId, its.reason]), kit.page.audio.count]);
      same(said, [true, ['s1'], [['s1', 'ended']], 1]);
    });
    await check('the meter hears what plays, and rests when nobody asks', async () => {
      const level = await page.evaluate(async () => { let top = 0; for (let at = 0; at < 30; at += 1) { kit.page.audio.listen(); await new Promise(requestAnimationFrame); top = Math.max(top, kit.page.audio.level); } return top; });
      truly(level > 0.02, 'level ' + level);
      await page.waitForTimeout(1300);
      same(await page.evaluate(() => kit.page.audio.level), 0);
      return level.toFixed(3);
    });
    await check('a sound program is set up, updated without a restart, read and let go', async () => {
      await page.evaluate(() => kit.world.set('rack', 'audio', { kind: 'program', script: 'scripts/tone.program.js', params: { hertz: 300 }, gain: 0.5 }));
      await page.waitForFunction(() => kit.page.audio.readout(8) !== undefined, null, { timeout: 5000 });
      await page.evaluate(() => kit.world.set('rack', 'audio.params.hertz', 500));
      await page.waitForTimeout(400);
      same(await page.evaluate(() => kit.page.audio.readout(8)), { hertz: 500, updates: 1, state: 'running' });
      await page.evaluate(() => kit.world.set('rack', 'audio', undefined));
      await page.waitForFunction(() => globalThis.toneDisposed === true, null, { timeout: 3000 });
    });
    await check('a vibe plays and tells its bar', async () => {
      await page.evaluate(() => kit.world.set('rack', 'audio', { kind: 'vibe', script: 'scripts/beat.vibe.js', spatial: false }));
      await page.waitForFunction(() => (kit.page.audio.vibe(8)?.triggers.length ?? 0) > 6, null, { timeout: 5000 });
      const its = await page.evaluate(() => kit.page.audio.vibe(8));
      same([its.playing, its.bpm, its.voices.length], [true, 140, 3]);
      await page.evaluate(() => kit.world.set('rack', 'audio', undefined));
    });
    if (REAL) for (const script of ['scripts/live/kit.program.js', 'scripts/live/rack-next.program.js']) await check('the real ' + script + ' runs in the page', async () => {
      await page.evaluate((name) => kit.world.set('rack', 'audio', { kind: 'program', script: name, params: { parts: [] }, gain: 1, bus: 'Music', spatial: true, refDistance: 30, maxDistance: 240 }), script);
      await page.waitForFunction(() => kit.page.audio.readout(8) !== undefined, null, { timeout: 40000 }).catch(() => { throw new Error('no readout: ' + noise.slice(-3).join(' | ')); });
      await page.waitForTimeout(3000);
      const said = await page.evaluate(() => JSON.stringify(kit.page.audio.readout(8)).slice(0, 300));
      await page.evaluate(() => kit.world.set('rack', 'audio', undefined));
      return said;
    });
    await check('a window of the HUD takes the game its keys, and gives them back', async () => {
      await page.evaluate(() => kit.world.set('@world', 'state.shop', true));
      await page.waitForTimeout(200);
      const open_ = await page.evaluate(() => kit.page.hands.modal);
      await page.screenshot({ path: path.join(OUT, 'desk-shop.png') });
      await page.evaluate(() => kit.world.set('@world', 'state.shop', false));
      await page.waitForTimeout(200);
      same([open_, await page.evaluate(() => kit.page.hands.modal)], [true, false]);
    });
    await check('screen effects', async () => {
      await page.evaluate(() => { kit.world.set('player/me', 'letterbox', 1); kit.world.set('player/me', 'vignette', { intensity: 0.8, color: '#200' }); kit.world.emit('screenFlash', { color: '#fff', duration: 2, intensity: 0.5 }); });
      await page.waitForTimeout(700);
      const said = await page.evaluate(() => Object.fromEntries([...document.querySelectorAll('#spawn6-effects > div')].map((el) => [el.dataset.effect, [Math.round(el.getBoundingClientRect().height), Number(getComputedStyle(el).opacity).toFixed(1)]])));
      same([said['bar-top'][0], said.vignette[1], Number(said.flash[1]) > 0.1], [65, '0.9', true]);
      await page.screenshot({ path: path.join(OUT, 'desk-effects.png') });
      await page.evaluate(() => { kit.world.set('player/me', 'letterbox', 0); kit.world.set('player/me', 'vignette', 0); });
    });
    await check('what the player has is kept in this browser', async () => {
      await page.evaluate(() => kit.world.set('player/me', 'state.coins', 7));
      await page.waitForTimeout(1300);
      same(JSON.parse(await page.evaluate(() => localStorage.getItem('spawn6:page-check:player'))), { state: { coins: 7 } });
    });
    await check('Enter opens the chat, what is typed is said and moves nobody', async () => {
      await page.evaluate(() => document.getElementById('spawn-canvas').focus());
      await page.keyboard.press('Enter');
      const before = await page.evaluate(() => { globalThis.wasPressed = kit.world.inputs.length; return document.activeElement.closest('#spawn6-chat') !== null; });
      await page.keyboard.type('hello w <b>d</b>');
      await page.keyboard.press('Enter');
      await page.waitForFunction(() => document.querySelectorAll('#spawn6-chat p').length === 1);
      const said = await page.evaluate(() => [document.querySelector('#spawn6-chat p').textContent, kit.world.inputs.length === globalThis.wasPressed, document.querySelector('#spawn6-chat input').hidden]);
      same([before, ...said], [true, 'Me hello w <b>d</b>', true, true]);
    });
    await check('a replay hides the HUD unless it asks for it, and shows its mark', async () => {
      const look = async (now) => { await page.evaluate((its) => { kit.world.replaying = its; }, now); await page.waitForTimeout(120); return page.evaluate(() => [getComputedStyle(document.getElementById('spawn6-hud')).visibility, document.getElementById('spawn6-replay')?.checkVisibility() === true]); };
      same([await look({ cue: true }), await look({ hud: true }), await look(null)], [['hidden', true], ['visible', false], ['visible', false]]);
    });
    await check('a photo of the game without its HUD', async () => { const said = await frame.evaluate(async () => { const its = await spawn.view.captureFrame({ type: 'image/png', maxSize: 200 }); return [its.type, its.size > 100]; }); same(said, ['image/png', true]); });
    await check('a screen that throws goes blank, says so, and comes back', async () => {
      await page.evaluate(() => kit.world.set('@world', 'state.breaks', true));
      await page.waitForTimeout(200);
      const blank = await page.evaluate(() => kit.page.hud.html);
      await page.evaluate(() => kit.world.set('@world', 'state.breaks', false));
      await page.waitForTimeout(200);
      truly(blank === '' && (await page.evaluate(() => kit.page.hud.html.length)) > 100, 'blank ' + blank.length);
      truly(noise.some((text) => text.includes('broke on purpose')), 'no word of it');
      same(await page.evaluate(() => document.getElementById('spawn-notes').textContent.includes('broke on purpose')), false, 'the player reads it;');
    });
    await check('a key can be changed and is kept', async () => {
      await page.evaluate(() => kit.page.settings && document.querySelector('#spawn-shell'));
      await page.evaluate(() => kit.world.emit('openSettings', { page: 'keys' }));
      await page.waitForSelector('#spawn6-panel[open]');
      await page.screenshot({ path: path.join(OUT, 'desk-keys.png') });
      await page.click('#spawn6-panel label:has-text("JUMP") button');
      await page.keyboard.press('j');
      await page.click('#spawn6-panel header button');
      const before = await page.evaluate(() => kit.world.inputs.filter((its) => its.name === 'jump').length);
      await page.keyboard.press('j');
      await page.waitForTimeout(150);
      same([await page.evaluate(() => localStorage.getItem('spawn6:page-check:keys')), await page.evaluate(() => kit.world.inputs.filter((its) => its.name === 'jump').length) - before], ['{"jump":["KeyJ"]}', 1]);
    });
    await check('another place brings its own screen', async () => {
      await page.evaluate(() => kit.world.set('player/me', 'place', 'other'));
      await page.waitForFunction(() => document.getElementById('spawn6-hud')?.contentDocument.getElementById('there') !== null, null, { timeout: 4000 });
      same(await page.evaluate(() => [document.querySelectorAll('#spawn6-hud').length, document.querySelectorAll('#spawn6-tags > div').length]), [1, 0]);
    });
    await check('a page left alone steps thirty times a second and says nothing wrong', async () => {
      const [a, b] = await page.evaluate(async () => { const from = kit.world.ticks; await new Promise((done) => setTimeout(done, 2000)); return [from, kit.world.ticks]; });
      truly(Math.abs(b - a - 60) <= 4, b - a + ' ticks in 2 s');
      const wrong = noise.filter((text) => !/broke on purpose|^\[rack\] /.test(text));
      same(wrong, []);
    });

    const phone = await open({ viewport: { width: 740, height: 360 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 });
    await phone.page.waitForTimeout(500);
    await check('a phone shows a stick and buttons, and they play', async () => {
      const boxes = await phone.page.evaluate(() => [...document.querySelector('#spawn6-touch').shadowRoot.querySelectorAll('button,[data-action]')].map((el) => { const r = el.getBoundingClientRect(); return [el.textContent.trim(), Math.round(r.x + r.width / 2), Math.round(r.y + r.height / 2)]; }));
      await phone.page.screenshot({ path: path.join(OUT, 'phone.png') });
      const jump = boxes.find(([text]) => /JUMP/.test(text));
      truly(jump, 'no jump in ' + JSON.stringify(boxes));
      await phone.page.touchscreen.tap(jump[1], jump[2]);
      await phone.page.waitForTimeout(150);
      same(await phone.page.evaluate(() => kit.world.inputs.filter((its) => its.name === 'jump').length), 1, 'jumps;');
      const wire = await phone.page.context().newCDPSession(phone.page), send = (type, x, y) => wire.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] });
      const from = await phone.page.evaluate(() => kit.world.view.yaw);
      await send('touchStart', 80, 280); await send('touchMove', 80, 250); await send('touchMove', 80, 220);
      await phone.page.waitForTimeout(150);
      const up = await phone.page.evaluate(() => kit.world.axes.moveZ);
      await send('touchEnd');
      await phone.page.waitForTimeout(100);
      await send('touchStart', 420, 150); await send('touchMove', 460, 150); await send('touchMove', 500, 150); await send('touchEnd');
      await phone.page.waitForTimeout(100);
      const said = await phone.page.evaluate(() => [kit.world.axes.moveZ, kit.world.view.yaw, kit.page.quality()]);
      truly(up > 0.8 && said[0] === 0 && said[1] < from - 0.05 && said[2] === 'low', JSON.stringify([up, from, said]));
    });
    await check('the phone says nothing wrong', async () => same(phone.noise, []));
    isSlow = true;
    const title = await open({ viewport: { width: 960, height: 540 } }, '?title');
    await check('a start screen is the first picture, however late its script comes', async () => {
      const said = await title.page.evaluate(() => seenFirst);
      same(said, ['Score 1']);
    });
    await check('a game whose every frame breaks says so plainly', async () => {
      await title.page.evaluate(() => { kit.draw.frame = () => { throw new Error('no such buffer'); }; });
      await title.page.waitForFunction(() => /has stopped/.test(document.getElementById('spawn-loading')?.textContent ?? ''), null, { timeout: 10000 });
      same([await title.page.evaluate(() => document.body.innerText.includes('no such buffer')), title.noise.filter((text) => text.includes('no such buffer')).length], [false, 1]);
    });
  } finally { await browser.close(); server.close(); }
  const failed = results.filter(([ok]) => !ok).length;
  console.log(`${results.length - failed} of ${results.length} passed`);
  process.exit(failed === 0 ? 0 : 1);
})().catch((error) => { console.error(error); process.exit(1); });
