import assert from 'node:assert/strict';
import test from 'node:test';
import { copyInvite } from '../web/game/invite.mjs';
import fs from 'node:fs';
import { boot, countFetches, Downloads, gameLinks, showCatchingUp } from '../web/game/boot.mjs';
import { GAMES_RECT, hostAddress, hostChoices, offerOnline, ONLINE_RECT, onlineAddress } from '../web/game/host-room.mjs';
import { claimSlot } from '../web/shell/seat-key.mjs';
import zlib from 'node:zlib';
import { allowsPlanet, gameAddress, hostPlanet, inviteAddress, loadGame, releaseOnLeave, wakeSoundOnInput, watchDevices, webgl2Address, whyNoWebGpu } from '../web/game/renderer.mjs';
import { fetchPaced, hostGamePlanet, pumpPool, unpacked, workersWanted } from '../web/planet-host.mjs';

const adapterOf = (extra = {}) => ({ requestDevice: async () => ({ destroy() {} }), ...extra });
const gpuOf = (adapter) => ({ requestAdapter: async () => adapter });

const PAGE = 'https://game.test/game/net.html';

const page = ({ search = '', ...extra } = {}) => {
  const loaded = [];
  const asked = [];
  const packs = [];
  const told = [];
  const started = [];
  const build = (name) => async () => {
    loaded.push(name);
    return { default: async (options) => { started.push([name, options]); }, name, load_pack: (game, image, rules) => packs.push([name, game, [...image], rules]) };
  };
  const get = async (address) => {
    asked.push(address.slice(address.indexOf('/packs/')));
    return { ok: true, status: 200, arrayBuffer: async () => new TextEncoder().encode(address.endsWith('.txt') ? 'rules' : 'image').slice().buffer };
  };
  const tell = (message, links = []) => told.push([message, links]);
  const report = {};
  return { loaded, asked, packs, told, started, report, options: { compile: async () => 'module', href: PAGE + search, get, tell, retryMs: 0, gpu: gpuOf(adapterOf()), Adapter: undefined, report, builds: { webgpu: build('webgpu'), bare: build('bare'), webgl2: build('webgl2') }, ...extra } };
};

test('a working WebGPU device loads the WebGPU build and nothing else', async () => {
  const { loaded, report, options } = page();
  const { game, renderer, reason } = await loadGame(options);
  assert.deepEqual([loaded, game.name, renderer, reason], [['webgpu'], 'webgpu', 'webgpu', null]);
  assert.deepEqual(report, { renderer: 'webgpu', rendererReason: '', game: 'moba' });
});

const badLine = (options, spoil) => {
  const { get } = options;
  const modes = [];
  options.get = async (address, asked) => {
    const answer = await get(address, asked);
    const whole = new Uint8Array(await answer.arrayBuffer());
    modes.push(asked.cache);
    return { ...answer, arrayBuffer: async () => spoil(whole, modes.length).slice().buffer };
  };
  return modes;
};

test('a pack that comes empty is asked for again until it is there', async () => {
  const { packs, told, options } = page();
  const modes = badLine(options, (whole, asked) => (asked <= 6 ? whole.subarray(0, 0) : whole));
  await loadGame(options);
  assert.deepEqual(packs, [['webgpu', 'moba', [...new TextEncoder().encode('image')], 'rules']]);
  assert.equal(modes.length, 8);
  assert.deepEqual(told, []);
});

test('a pack that comes cut is refused by the game and fetched anew past the cache', async () => {
  const { packs, told, options } = page();
  const modes = badLine(options, (whole, asked) => (asked <= 2 ? whole.subarray(0, 3) : whole));
  const { webgpu } = options.builds;
  options.builds.webgpu = async () => {
    const game = await webgpu();
    return { ...game, load_pack: (name, image, rules) => { if (image.length < 5) throw 'the MOBA files do not belong to this version of the page'; game.load_pack(name, image, rules); } };
  };
  await loadGame(options);
  assert.equal(packs.length, 1);
  assert.deepEqual(modes, ['no-cache', 'no-cache', 'reload', 'reload']);
  assert.deepEqual(told, []);
});

test('no WebGPU, no adapter or a refused device loads only the WebGL2 build', async () => {
  const refused = adapterOf({ requestDevice: async () => { throw new Error('limit too high'); } });
  for (const gpu of [undefined, gpuOf(null), gpuOf(refused)]) {
    const { loaded, report, options } = page({ gpu });
    options.gpu = gpu ?? null;
    assert.equal((await loadGame(options)).renderer, 'webgl2');
    assert.deepEqual(loaded, ['webgl2']);
    assert.equal(report.renderer, 'webgl2');
    assert.notEqual(report.rendererReason, '');
  }
});

test('the address chooses WebGL2 without asking for a WebGPU adapter', async () => {
  const gpu = { requestAdapter: async () => assert.fail('an adapter was requested') };
  const { loaded, options } = page({ gpu, search: '?role=host&renderer=webgl2' });
  await loadGame(options);
  assert.deepEqual(loaded, ['webgl2']);
});

test('a software adapter is used only when the address asks for WebGPU', async () => {
  for (const software of [adapterOf({ isFallbackAdapter: true }), adapterOf({ info: { isFallbackAdapter: true } })]) {
    assert.equal((await loadGame(page({ gpu: gpuOf(software) }).options)).renderer, 'webgl2');
    assert.equal((await loadGame(page({ gpu: gpuOf(software), search: '?renderer=webgpu' }).options)).renderer, 'webgpu');
  }
});

test('a WebGPU build that does not load is replaced by the WebGL2 build', async () => {
  const { loaded, report, options } = page();
  options.builds.webgpu = async () => ({ default: async () => { throw new Error('404'); } });
  assert.equal((await loadGame(options)).renderer, 'webgl2');
  assert.deepEqual(loaded, ['webgl2']);
  assert.match(report.rendererReason, /404/);
});

test('an adapter request that never answers ends in the WebGL2 build', async () => {
  assert.match(await whyNoWebGpu({ requestAdapter: () => new Promise(() => {}) }, false, 20), /no device within/);
});

test('a lost or refused device is reported and a destroyed one is not', async () => {
  const heard = [];
  let answer;
  class Adapter {
    requestDevice() {
      return answer();
    }
  }
  watchDevices(Adapter, (message) => heard.push(message));
  answer = async () => ({ lost: Promise.resolve({ reason: 'destroyed', message: 'closed' }) });
  await new Adapter().requestDevice();
  answer = async () => ({ lost: Promise.resolve({ reason: 'unknown', message: 'driver reset' }) });
  await new Adapter().requestDevice();
  answer = async () => { throw new Error('no such limit'); };
  await assert.rejects(new Adapter().requestDevice(), /no such limit/);
  assert.deepEqual(heard, ['driver reset', 'no such limit']);
});

test('a page that leaves stops drawing and gives its graphics device back, unless the browser keeps it to show it again', async () => {
  const leaving = async (persisted, options) => {
    const done = [];
    class Adapter {
      async requestDevice() {
        return { lost: new Promise(() => {}), destroy: () => done.push('destroyed') };
      }
    }
    watchDevices(Adapter, () => done.push('told as lost'));
    await new Adapter().requestDevice();
    const scope = new EventTarget();
    scope.requestAnimationFrame = () => 7;
    scope.location = { reload: () => done.push('opened again') };
    scope.document = { getElementById: () => ({ getContext: () => ({ unconfigure: () => done.push('unconfigured') }) }) };
    releaseOnLeave({ scope, stop: () => done.push('stopped'), ...options });
    scope.dispatchEvent(Object.assign(new Event('pagehide'), { persisted }));
    scope.dispatchEvent(Object.assign(new Event('pageshow'), { persisted }));
    return [done, scope.requestAnimationFrame()];
  };
  assert.deepEqual(await leaving(true, {}), [[], 7], 'a kept offline match goes on');
  const [first, frame] = await leaving(false, {});
  assert.deepEqual([first.slice(0, 3), frame], [['stopped', 'unconfigured', 'destroyed'], 0]);
  assert.deepEqual(await leaving(true, { reopens: true }), [['stopped', 'unconfigured', 'destroyed', 'opened again'], 0], 'a page that left its room joins it anew');
});

test('the fallback address keeps the role, room and game', () => {
  const address = new URL(webgl2Address('https://game.test/net.html?role=joiner&room=a&game=bota&renderer=webgpu'));
  assert.deepEqual(Object.fromEntries(address.searchParams), { role: 'joiner', room: 'a', game: 'bota', renderer: 'webgl2' });
});

test('an invitation names the room, the relay and the game, and nothing of the host', () => {
  const address = new URL(inviteAddress(PAGE + '?role=host&relay=wss%3A%2F%2Frelay.test&room=a%20b&renderer=webgl2&hidden-sim=1#x', 'bota'));
  assert.deepEqual(Object.fromEntries(address.searchParams), { role: 'joiner', relay: 'wss://relay.test', room: 'a b', game: 'bota' });
  assert.deepEqual([address.origin + address.pathname, address.hash], [PAGE, '']);
});

test('the host button opens a new room on the relay of the page, and its invite link leads into that room', () => {
  const hosted = new URL(hostAddress(PAGE + '?relay=wss%3A%2F%2Frelay.test&renderer=webgl2', 'bota'));
  const { room, ...rest } = Object.fromEntries(hosted.searchParams);
  assert.deepEqual(rest, { role: 'host', relay: 'wss://relay.test', game: 'bota', renderer: 'webgl2' });
  assert.match(room, /^[0-9a-f]{16}$/);
  assert.equal(new URL(inviteAddress(hosted.href, 'bota')).searchParams.get('room'), room);
  const plain = new URL(hostAddress(PAGE, 'moba'));
  assert.equal(new URL(plain.searchParams.get('relay')).protocol, 'wss:');
  assert.notEqual(plain.searchParams.get('room'), new URL(hostAddress(PAGE, 'moba')).searchParams.get('room'));
});

test('a page without a game offers to host each game, and a page that names one offers that one', () => {
  assert.deepEqual(hostChoices(PAGE).map(([text]) => text), ['Host MOBA', 'Host BOTA']);
  assert.deepEqual(hostChoices(PAGE + '?game=bota').map(([text]) => text), ['Host BOTA']);
});

test('the offline page leads to hosting its own game online', () => {
  for (const [page, game] of [['index.html', 'bota'], ['index.html?game=bota', 'bota'], ['?renderer=webgl2', 'moba']]) {
    const address = new URL(onlineAddress('https://game.test/game/' + page, game));
    const { room, renderer, ...rest } = Object.fromEntries(address.searchParams);
    assert.deepEqual([address.pathname, address.hash, rest], ['/game/net.html', '#invite', { role: 'host', relay: 'wss://relay.primal.net', game }]);
    assert.equal(renderer, page.includes('webgl2') ? 'webgl2' : undefined);
    assert.match(room, /^[0-9a-f]{16}$/);
  }
});

const element = () => Object.assign(new EventTarget(), { style: {}, held: {}, setAttribute(name, value) { this.held[name] = value; }, removeAttribute(name) { delete this.held[name]; delete this[name]; } });

test('the lobby lets a player choose the game and host it online, and a match shows none of the buttons', () => {
  const body = { dataset: {}, shown: [], append: (...nodes) => body.shown.push(...nodes) };
  let changed;
  const Observer = class { constructor(told) { changed = told; } observe() {} };
  const went = [];
  offerOnline(PAGE.replace('net', 'index'), 'bota', { page: { body, createElement: element }, go: (address) => went.push(address), Observer });
  const isShown = () => body.shown.every(({ style }) => style.cssText.endsWith('display:block'));
  const seen = [isShown()];
  for (const state of ['Lobby', 'Match', 'Over']) {
    body.dataset.appState = state;
    changed();
    seen.push(isShown());
  }
  assert.deepEqual(seen, [false, true, false, false]);
  assert.deepEqual(body.shown.map(({ textContent, held }) => [textContent, held['aria-pressed']]), [['MOBA', 'false'], ['BOTA', 'true'], ['Play with friends', undefined]]);
  for (const node of body.shown) node.dispatchEvent(new Event('click'));
  const [other, room] = went.map((address) => new URL(address));
  assert.deepEqual([went.length, other.pathname, other.searchParams.get('game')], [2, '/game/index.html', 'moba']);
  assert.deepEqual([room.pathname, room.searchParams.get('role'), room.searchParams.get('game')], ['/game/net.html', 'host', 'bota']);
  assert.equal(new URL(inviteAddress(room.href, 'bota')).searchParams.get('game'), 'bota');
});

test('the page buttons cover no control of the lobby and not each other', () => {
  const hud = fs.readFileSync(new URL('../src/shell/hud.rs', import.meta.url), 'utf8');
  const fixed = [...hud.matchAll(/pub const (\w+_RECT): \[f32; 4\] = \[([^\]]+)\]/g)].map(([, name, sides]) => [name, sides.split(',').map(Number)]);
  const rows = [...hud.matchAll(/pub fn (\w+_rect)\(\w+: usize\) -> \[f32; 4\] \{\s*\[([^\]]+)\]/g)].map(([, name, sides]) => [name, sides.split(',').map((side) => (/^\s*[\d.]+/.exec(side) ? parseFloat(side) : null))]);
  const chatTop = Number(/CHAT_TOP: f32 = ([\d.]+)/.exec(hud)[1]);
  const controls = [...fixed, ...rows.map(([name, [left, top, , height]]) => [name, [left, top ?? chatTop, 330, height]])];
  assert.ok(['FILL_RECT', 'START_RECT', 'MODE_RECT', 'chat_rect', 'pick_rect'].every((name) => controls.some(([held]) => held === name)), controls.map(([name]) => name).join(' '));
  const covers = ([left, top, width, height], [x, y, w, h]) => left < x + w && x < left + width && top < y + h && y < top + height;
  for (const rect of [GAMES_RECT, ONLINE_RECT]) {
    assert.deepEqual(controls.filter(([, sides]) => covers(rect, sides)), []);
    assert.ok(rect[0] + rect[2] <= Number(/PANEL_WIDTH: f32 = ([\d.]+)/.exec(hud)[1]));
  }
  assert.ok(!covers(GAMES_RECT, ONLINE_RECT));
});

const SIZES = { 'bevy-game-wasm_bg.wasm': [60e6, 18e6], 'bevy-game-gl_bg.wasm': [50e6, 15e6], 'bota.osdt': [1e6, 4e5] };
const sentAs = (fields) => new Headers(fields);

test('the progress counts what crosses the wire, whether the site packs its files or not', () => {
  const downloads = new Downloads();
  assert.deepEqual([downloads.line(), downloads.total], ['Connecting', null]);
  const wasm = downloads.begin('bevy-game-wasm_bg.wasm', sentAs({ 'content-encoding': 'gzip', 'content-length': '18000000' }));
  wasm.add(30e6);
  assert.equal(downloads.line(), '30.0 MB downloaded', 'without the sizes file there is no total');
  downloads.sizes = SIZES;
  assert.equal(downloads.line(), '9.0 of 18.0 MB downloaded');
  const pack = downloads.begin('bota.osdt', sentAs({ 'content-length': '1000000' }));
  pack.add(5e5);
  assert.equal(downloads.line(), '9.5 of 19.0 MB downloaded');
  wasm.add(30e6);
  wasm.end();
  assert.ok(!downloads.over);
  pack.end();
  assert.ok(downloads.over && downloads.done === downloads.total);
});

test('the total counts the files to come, and the other build once it is the one that loads', () => {
  const downloads = new Downloads(SIZES);
  for (const name of ['bevy-game-wasm_bg.wasm', 'bota.osdt', 'unknown.osdt']) downloads.expect(name);
  assert.equal(downloads.line(), '0.0 of 18.4 MB downloaded');
  downloads.begin('bevy-game-gl_bg.wasm', sentAs({ 'content-encoding': 'gzip', 'content-length': '15000000' }));
  assert.equal(downloads.total, 15.4e6);
  downloads.expect('bevy-game-wasm_bg.wasm');
  assert.equal(downloads.total, 15.4e6);
});

test('the page still gets the answer it asked for, and a file the browser holds is not read twice', async () => {
  const kept = new Map();
  const storage = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value) };
  const load = async () => {
    const answers = [];
    const downloads = new Downloads();
    const scope = { fetch: async () => {
      const answer = new Response(new Uint8Array(3000), { headers: { etag: '"a"', 'content-length': '3000' } });
      const clone = answer.clone.bind(answer);
      answers.push(answer);
      answer.copies = 0;
      answer.clone = () => { answer.copies += 1; return clone(); };
      return answer;
    } };
    countFetches(scope, downloads, () => {}, storage);
    const got = await scope.fetch(new URL('https://game.test/game/bevy-game-wasm_bg.wasm'));
    assert.equal(got, answers[0]);
    assert.equal((await got.arrayBuffer()).byteLength, 3000);
    await scope.fetch('https://game.test/game/assets/axe.glb');
    await settle();
    assert.deepEqual([downloads.files.size, downloads.over, downloads.done], [1, true, 3000]);
    return answers.map(({ copies }) => copies);
  };
  assert.deepEqual([await load(), await load()], [[1, 0], [0, 0]]);
});

test('the first paint shows the progress and the choice of the game, and the lobby takes its place', async () => {
  for (const name of ['index.html', 'net.html']) {
    const html = fs.readFileSync(new URL('../web/game/' + name, import.meta.url), 'utf8');
    const scripts = [...html.matchAll(/<script[^>]*>/g)].map(([tag]) => tag);
    assert.ok(html.indexOf('id="boot-line"') < html.indexOf('<script'), name + ' paints before any script');
    assert.match(scripts[0], /src="\.\/boot\.mjs"/);
    assert.ok(scripts.every((tag) => /type="module"|\bdefer\b/.test(tag)), name + ' waits for no script');
  }
  const [box, bar, line, games] = [element(), element(), element(), element()];
  const links = [];
  games.append = (link) => links.push(link);
  box.remove = () => { box.gone = true; };
  const body = { dataset: {} };
  let changed;
  const Observer = class { constructor(told) { changed = told; } observe() {} disconnect() {} };
  const scope = { location: { href: 'https://game.test/game/index.html?game=bota&planet=0' }, navigator: { gpu: {} }, fetch: async () => new Response(JSON.stringify(SIZES)) };
  await boot({ page: { body, createElement: element, getElementById: (id) => ({ boot: box, 'boot-bar': bar, 'boot-line': line, 'boot-games': games })[id] }, scope, Observer });
  assert.equal(line.textContent, '0.0 of 18.4 MB downloaded');
  assert.deepEqual(links.map(({ textContent, held }) => [textContent, held['aria-current']]), [['MOBA', undefined], ['BOTA', 'page']]);
  assert.equal(gameLinks(scope.location.href)[0].address, 'https://game.test/game/index.html?game=moba&planet=0');
  changed();
  assert.ok(!box.gone);
  body.dataset.appState = 'Lobby';
  changed();
  assert.ok(box.gone);
});

const settle = async () => {
  for (let turn = 0; turn < 20; turn += 1) await new Promise((resolve) => setImmediate(resolve));
};

const oneBrowser = () => {
  const held = new Set();
  const waiting = [];
  const channels = new Set();
  const openPage = () => {
    const page = new EventTarget();
    const own = { locks: [], channels: [] };
    const grant = (name, use) => {
      held.add(name);
      own.locks.push(name);
      return use({ name });
    };
    const locks = {
      request: (name, { ifAvailable, signal }, use) => {
        if (!held.has(name)) return Promise.resolve(grant(name, use));
        if (ifAvailable) return Promise.resolve(use(null));
        return new Promise((resolve, reject) => {
          const entry = { name, run: () => resolve(grant(name, use)) };
          waiting.push(entry);
          signal.addEventListener('abort', () => {
            const at = waiting.indexOf(entry);
            if (at >= 0) waiting.splice(at, 1);
            reject(signal.reason);
          });
        });
      },
    };
    const openChannel = (name) => {
      const channel = Object.assign(new EventTarget(), {
        name,
        postMessage: (data) => {
          for (const other of channels) {
            if (other !== channel && other.name === name) setImmediate(() => channels.has(other) && other.dispatchEvent(new MessageEvent('message', { data })));
          }
        },
        close: () => channels.delete(channel),
      });
      channels.add(channel);
      own.channels.push(channel);
      return channel;
    };
    const die = () => {
      for (const channel of own.channels) channels.delete(channel);
      for (const name of own.locks) {
        held.delete(name);
        const next = waiting.findIndex((entry) => entry.name === name);
        if (next >= 0) waiting.splice(next, 1)[0].run();
      }
    };
    return { browser: { locks, openChannel, page }, hide: () => page.dispatchEvent(new Event('pagehide')), die };
  };
  return { openPage };
};

const tabOf = (kept) => ({ getItem: () => kept });

test('a reloaded page waits for its own seat however long the old page takes to go', async () => {
  const { openPage } = oneBrowser();
  const old = openPage();
  assert.equal(await claimSlot('room', tabOf(null), old.browser), 0);
  old.hide();
  let slot = null;
  const claim = claimSlot('room', tabOf('0'), openPage().browser).then((got) => { slot = got; });
  await settle();
  assert.equal(slot, null, 'it takes no other seat while the old page still goes');
  old.die();
  await claim;
  assert.equal(slot, 0);
});

test('two open tabs of one browser keep two seats, also when the second is a copy of the first', async () => {
  const { openPage } = oneBrowser();
  assert.equal(await claimSlot('room', tabOf(null), openPage().browser), 0);
  assert.equal(await claimSlot('room', tabOf(null), openPage().browser), 1);
  assert.equal(await claimSlot('room', tabOf('0'), openPage().browser), 2);
});

test('a copy made while a page reloads gets its own seat once the reloaded page is back', async () => {
  const { openPage } = oneBrowser();
  const old = openPage();
  await claimSlot('room', tabOf(null), old.browser);
  old.hide();
  const both = [claimSlot('room', tabOf('0'), openPage().browser), claimSlot('room', tabOf('0'), openPage().browser)];
  await settle();
  old.die();
  assert.deepEqual(await Promise.all(both), [0, 1]);
});

test('a page without a relay or a room has no invitation', () => {
  assert.equal(inviteAddress(PAGE + '?role=host&room=a', 'moba'), null);
  assert.equal(inviteAddress(PAGE + '?role=host&relay=wss%3A%2F%2Frelay.test', 'moba'), null);
});

test('the invitation is written to the clipboard within the click', async () => {
  const heard = [];
  const clipboard = { writeText: async (text) => { heard.push(text); } };
  const answer = copyInvite('https://game.test/a', { clipboard, copied: () => heard.push('copied'), refused: () => heard.push('refused') });
  assert.deepEqual(heard, ['https://game.test/a'], 'the write starts before the click handler returns');
  assert.equal(await answer, true);
  assert.deepEqual(heard, ['https://game.test/a', 'copied']);
});

test('a refused or missing clipboard shows the address instead of claiming a copy', async () => {
  for (const clipboard of [null, { writeText: async () => { throw new Error('denied'); } }]) {
    const heard = [];
    assert.equal(await copyInvite('https://game.test/a', { clipboard, copied: () => heard.push('copied'), refused: (address) => heard.push(address) }), false);
    assert.deepEqual(heard, ['https://game.test/a']);
  }
});

const IMAGE = [...new TextEncoder().encode('image')];

test('a page loads the files of its own game and of no other', async () => {
  for (const [search, game] of [['', 'moba'], ['?game=moba', 'moba'], ['?game=bota', 'bota']]) {
    const { asked, packs, report, options } = page({ search });
    assert.equal((await loadGame(options)).pack, game);
    assert.deepEqual(asked.sort(), ['/packs/' + game + '/attr_rules.txt', '/packs/' + game + '/' + game + '.osdt']);
    assert.deepEqual(packs, [['webgpu', game, IMAGE, 'rules']]);
    assert.equal(report.game, game);
  }
});

test('the WebGL2 build that replaces a broken WebGPU build gets the same game', async () => {
  const { packs, options } = page({ search: '?game=bota' });
  options.builds.webgpu = async () => { throw new Error('404'); };
  await loadGame(options);
  assert.deepEqual(packs, [['webgl2', 'bota', IMAGE, 'rules']]);
});

test('an unknown game is refused in words with a link to each game, before anything is downloaded', async () => {
  for (const name of ['dota', 'constructor', 'BOTA']) {
    const { loaded, asked, told, report, options } = page({ search: '?room=a&game=' + name });
    await assert.rejects(loadGame(options), new RegExp(name));
    assert.deepEqual([loaded, asked], [[], []]);
    assert.equal(told.length, 1);
    assert.deepEqual(told[0][1], [['MOBA', gameAddress(options.href, 'moba')], ['BOTA', gameAddress(options.href, 'bota')]]);
    assert.equal(new URL(told[0][1][1][1]).searchParams.get('room'), 'a');
    assert.equal(report.gameError, told[0][0]);
  }
});

test('a game file is asked for again after a lost answer, and a lasting failure is shown', async () => {
  const { packs, options } = page();
  const { get } = options;
  let lost = 2;
  options.get = async (address) => {
    if (address.endsWith('.osdt') && lost > 0) {
      lost -= 1;
      throw new Error('network');
    }
    return get(address);
  };
  await loadGame(options);
  assert.equal(packs.length, 1);
  const gone = page();
  gone.options.get = async () => ({ ok: false, status: 404 });
  await assert.rejects(loadGame(gone.options), /MOBA did not load.*404/);
  assert.equal(gone.told.length, 1);
});

test('files the build refuses are reported in the words of the build', async () => {
  const { told, options } = page();
  options.builds.webgpu = async () => ({ default: async () => {}, load_pack: () => { throw 'the MOBA files do not belong to this version of the page'; } });
  await assert.rejects(loadGame(options), /do not belong/);
  assert.match(told[0][0], /do not belong/);
});

test('the WebGPU build is compiled once and its module is handed on; WebGL2 loads as it always did', async () => {
  const drawn = page();
  assert.equal((await loadGame(drawn.options)).module, 'module');
  assert.deepEqual(drawn.started, [['webgpu', { module_or_path: 'module' }]]);
  const failing = page();
  failing.options.compile = async () => { throw new Error('no streaming'); };
  assert.equal((await loadGame(failing.options)).module, null);
  assert.deepEqual(failing.started, [['webgpu', undefined]]);
  const plain = page({ search: '?renderer=webgl2' });
  assert.equal((await loadGame(plain.options)).module, null);
  assert.deepEqual(plain.started, [['webgl2', undefined]]);
});

test('only a WebGPU page that wants the planet loads its host', async () => {
  let loads = 0;
  const load = async () => { loads += 1; return { hostGamePlanet: () => async () => { throw new Error('no worker'); } }; };
  const game = { planet_playable: () => true };
  const told = {};
  for (const [renderer, search, app] of [['webgl2', '', game], ['webgpu', '?planet=0', game], ['webgpu', '', {}]]) {
    (await hostPlanet({ game: app, renderer, href: PAGE + search, load, told }))();
  }
  assert.equal(loads, 0);
  await (await hostPlanet({ game, renderer: 'webgpu', href: PAGE, load, told }))();
  assert.deepEqual([loads, told], [1, { planetError: 'no worker' }]);
  await (await hostPlanet({ game, renderer: 'webgpu', href: PAGE, load: async () => { throw new Error('404'); }, told }))();
  assert.equal(told.planetError, '404');
});

test('a site without the planet loads the build that has none, whatever the address asks', async () => {
  for (const search of ['', '?planet=1', '?planet=1&renderer=webgpu&workers=4']) {
    const { loaded, started, options } = page({ search, planet: false, compile: async () => assert.fail('the full build was compiled') });
    const held = await loadGame(options);
    assert.deepEqual([loaded, started, held.renderer, held.planet], [['bare'], [['bare', undefined]], 'webgpu', false]);
    await (await hostPlanet({ ...held, game: { planet_playable: () => true }, href: PAGE + search, load: async () => assert.fail('the planet was loaded'), told: {} }))();
  }
  const old = page({ planet: false, search: '?planet=1&renderer=webgl2' });
  await loadGame(old.options);
  assert.deepEqual(old.loaded, ['webgl2']);
});

test('only a plain true in the site file lets the planet in', () => {
  assert.equal(allowsPlanet({ planet: true }), true);
  for (const settings of [{ planet: false }, { planet: 'off' }, { planet: 'false' }, { planet: 0 }, {}, null]) assert.equal(allowsPlanet(settings), false);
});

const FILE = Uint8Array.from({ length: 300001 }, (_, at) => (at * 31) % 251);
const rangeServer = (bytes, { drop = () => false } = {}) => {
  const asked = [];
  const get = async (address, { headers, priority }) => {
    const [from, to] = /^bytes=(\d+)-(\d+)$/.exec(headers.Range).slice(1).map(Number);
    asked.push([from, to, priority]);
    if (drop(asked.length)) throw new Error('lost');
    const part = bytes.slice(from, to + 1);
    return { status: 206, headers: new Headers({ 'content-range': 'bytes ' + from + '-' + (from + part.length - 1) + '/' + bytes.length }), arrayBuffer: async () => part.buffer };
  };
  return { asked, get };
};

test('a pack comes whole over a line that loses every third answer', async () => {
  const { asked, get } = rangeServer(FILE, { drop: (count) => count % 3 === 0 });
  assert.deepEqual(await fetchPaced('https://game.test/a.bin', { get, pause: async () => {} }), FILE);
  assert.ok(asked.length > 3 && asked.every(([, , priority]) => priority === 'low'));
  assert.ok(asked.every(([from, to]) => to - from < 1048576));
});

test('a pack waits while the peers need the line, but not for ever, and rests between ranges', async () => {
  const { asked, get } = rangeServer(FILE);
  let now = 0;
  const pauses = [];
  const bytes = await fetchPaced('https://game.test/a.bin', { get: async (...args) => { now += 800; return get(...args); }, busy: () => true, clock: () => now, pause: async (ms) => { pauses.push(ms); } });
  assert.deepEqual(bytes, FILE);
  const waited = pauses.filter((ms) => ms === 100).length;
  assert.equal(waited, asked.length * 100, 'each range waits ten seconds at most');
  assert.equal(pauses.filter((ms) => ms === 400).length, asked.length - 1);
});

test('a server without ranges and one whose file changed still give a whole file', async () => {
  const whole = async () => ({ status: 200, arrayBuffer: async () => FILE.slice().buffer });
  assert.deepEqual(await fetchPaced('https://game.test/a.bin', { get: whole }), FILE);
  const [before, after] = [rangeServer(FILE), rangeServer(FILE.slice(0, 200000).reverse())];
  let count = 0;
  const get = (...args) => (count++ === 0 ? before : after).get(...args);
  assert.deepEqual(await fetchPaced('https://game.test/a.bin', { get, pause: async () => {} }), FILE.slice(0, 200000).reverse());
});

test('a packed file is unpacked and a plain one is left alone', async () => {
  assert.deepEqual(await unpacked(new Uint8Array(zlib.gzipSync(FILE))), FILE);
  assert.equal(await unpacked(FILE), FILE);
});

test('the planet is asked for only once the match is playable, and is released when its workers fail', async () => {
  const before = globalThis.window;
  globalThis.window = {};
  try {
    const order = [];
    let polls = 0;
    const app = { planet_playable: () => { polls += 1; return polls > 3; }, release_planet: () => order.push('released'), worker_job_counts: () => [0, 0] };
    const { get } = rangeServer(new Uint8Array(zlib.gzipSync(FILE)));
    const open = hostGamePlanet({ app, module: null, base: PAGE, query: new URLSearchParams(), get: (address, options) => { order.push(address.split('/').pop() + (polls > 3 ? '' : ' too early')); return get(address, options); }, pause: async () => {} });
    const terrain = globalThis.window.__planetAsset('planet-terrain.bin');
    await new Promise((resolve) => setTimeout(resolve, 5));
    assert.deepEqual(order, []);
    await open();
    assert.deepEqual(await terrain, FILE);
    assert.ok(order.includes('released'));
    assert.equal(order.filter((name) => name !== 'released')[0], 'planet-terrain.gz.bin');
    assert.ok(!order.some((name) => name.includes('planet-trees') || name.endsWith('too early')), 'the page asked for ' + order.join(', '));
    await assert.rejects(globalThis.window.__pumpWorkers.whenReady, /workers are off/);
  } finally {
    globalThis.window = before;
  }
});

test('the pool gives each worker its glue and its module and answers when the last one is lost', async () => {
  const made = [];
  const before = globalThis.Worker;
  globalThis.Worker = class { constructor(address, options) { Object.assign(this, { address, options, posted: [] }); made.push(this); } postMessage(message) { this.posted.push(message); } terminate() { this.ended = true; } };
  const quiet = console.error;
  console.error = () => {};
  try {
    const lost = [];
    const { pool, open } = pumpPool({ worker_job_counts: () => [0, 0], worker_lost: (index) => lost.push(index), worker_ready: () => {}, take_worker_jobs: () => new Uint32Array() });
    open({ module: 'module', glue: new URL('https://game.test/glue.js'), worker: 'w', wanted: 2, seed: 7 });
    assert.deepEqual(made.map((worker) => worker.posted), [0, 1].map(() => [{ type: 'init', module: 'module', glue: 'https://game.test/glue.js', seed: 7 }]));
    made[0].onmessage({ data: { type: 'lost', error: 'trap' } });
    assert.equal(pool.ready, false);
    made[1].onerror({ message: 'gone' });
    await assert.rejects(pool.whenReady, /gone/);
    assert.deepEqual([lost, made.map((worker) => worker.ended)], [[0, 1], [true, true]]);
  } finally {
    globalThis.Worker = before;
    console.error = quiet;
  }
});

test('the page itself says how far a late page is, and hides the line once it follows', () => {
  const made = [];
  const page = {
    body: { append: (node) => made.push(node) },
    createElement: () => ({ style: {}, textContent: '', setAttribute(name, value) { this[name] = value; } }),
    getElementById: (id) => made.find((node) => node.id === id) ?? null,
  };
  showCatchingUp('', page);
  assert.equal(made.length, 0);
  showCatchingUp('Catching up with the match: 0:10 of 1:24', page);
  assert.deepEqual([made.length, made[0].textContent, made[0].style.display, made[0].role], [1, 'Catching up with the match: 0:10 of 1:24', 'block', 'status']);
  showCatchingUp('', page);
  assert.deepEqual([made.length, made[0].style.display], [1, 'none']);
});

test('a press or a key wakes every sound context the page made before it', () => {
  const heard = new Map();
  const woken = [];
  class AudioContext {
    constructor(name) { Object.assign(this, { name, state: 'suspended' }); }
    async resume() { woken.push(this.name); this.state = 'running'; }
  }
  const scope = { AudioContext, addEventListener: (kind, wake) => heard.set(kind, wake) };
  wakeSoundOnInput(scope);
  const [first, second] = [new scope.AudioContext('first'), new scope.AudioContext('second')];
  assert.ok(first instanceof AudioContext);
  second.state = 'closed';
  assert.deepEqual(woken, []);
  heard.get('pointerdown')();
  assert.deepEqual(woken, ['first']);
  heard.get('keydown')();
  assert.deepEqual(woken, ['first']);
  assert.doesNotThrow(() => wakeSoundOnInput({}));
});

test('the worker count leaves two cores free and follows the address', () => {
  assert.deepEqual([1, 2, 4, 16].map((cores) => workersWanted(new URLSearchParams(), cores)), [1, 1, 2, 4]);
  assert.equal(workersWanted(new URLSearchParams('workers=0'), 8), 0);
});
