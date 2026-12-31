import { site } from './site.mjs';
import { compileWhole, importAgain, LostLine } from './whole-wasm.mjs';
import { serverAddress } from '../shell/server-address.mjs';

const glue = (name, load) => (again) => (again ? import(new URL(name + again, import.meta.url).href) : load());
const BUILDS = {
  webgpu: glue('./bevy-game-wasm.js', () => import('./bevy-game-wasm.js')),
  bare: glue('./bevy-game-bare.js', () => import('./bevy-game-bare.js')),
  webgl2: glue('./bevy-game-gl.js', () => import('./bevy-game-gl.js')),
};
const WASM = { webgpu: 'bevy-game-wasm_bg.wasm', bare: 'bevy-game-bare_bg.wasm', webgl2: 'bevy-game-gl_bg.wasm' };

const sizesFrom = (get) => async () => {
  const answer = await get(new URL('./sizes.json', import.meta.url).href, { cache: 'no-cache' }).catch(() => null);
  return answer?.ok ? answer.json().catch(() => ({})) : {};
};

const compileBuild = (name, { get, retryMs }) => compileWhole(new URL('./' + WASM[name], import.meta.url).href, { get, retryMs, sizes: sizesFrom(get) });
const ANSWER_MS = 10000;
const ASKED_ANSWER_MS = 60000;
export const GAMES = { moba: 'MOBA', bota: 'BOTA' };
const PACK_TRIES = 6;
const PACK_REFUSALS = 2;
const PACK_RETRY_MS = 1000;

const words = (error) => String((error && error.message) || error);

const isSoftware = (adapter) => Boolean(adapter.isFallbackAdapter || (adapter.info && adapter.info.isFallbackAdapter));

async function openDevice(gpu, softwareAllowed) {
  const adapter = await gpu.requestAdapter({ powerPreference: 'high-performance' });
  if (!adapter) return 'the browser offers no WebGPU adapter';
  if (!softwareAllowed && isSoftware(adapter)) return 'the only WebGPU adapter is a software one';
  const device = await adapter.requestDevice();
  device.destroy();
  return null;
}

export async function whyNoWebGpu(gpu, softwareAllowed = false, answerMs = softwareAllowed ? ASKED_ANSWER_MS : ANSWER_MS) {
  if (!gpu) return 'the browser has no WebGPU';
  let timer;
  const late = new Promise((resolve) => {
    timer = setTimeout(() => resolve('WebGPU gave no device within ' + answerMs / 1000 + ' s'), answerMs);
  });
  const answer = openDevice(gpu, softwareAllowed).catch((error) => 'WebGPU gave no device: ' + words(error));
  const reason = await Promise.race([answer, late]);
  clearTimeout(timer);
  return reason;
}

export function wakeSoundOnInput(scope = globalThis) {
  const Made = scope.AudioContext;
  if (!Made || !scope.addEventListener) return;
  const contexts = new Set();
  scope.AudioContext = class extends Made {
    constructor(...args) {
      super(...args);
      contexts.add(this);
    }
  };
  const wake = () => {
    for (const context of contexts) {
      if (context.state === 'closed') contexts.delete(context);
      else if (context.state !== 'running') context.resume().catch(() => {});
    }
  };
  for (const kind of ['pointerdown', 'pointerup', 'touchend', 'keydown']) scope.addEventListener(kind, wake, { capture: true, passive: true });
}

const devices = new Set();

export function releaseDrawing(scope = globalThis) {
  scope.requestAnimationFrame = () => 0;
  if (devices.size === 0) return;
  try {
    scope.document.getElementById('bevy-canvas')?.getContext('webgpu')?.unconfigure();
  } finally {
    for (const device of devices) device.destroy();
    devices.clear();
  }
}

export function releaseOnLeave({ scope = globalThis, reopens = false, stop = () => {} } = {}) {
  scope.addEventListener('pagehide', ({ persisted }) => {
    if (persisted && !reopens) return;
    stop();
    releaseDrawing(scope);
  });
  if (reopens) scope.addEventListener('pageshow', ({ persisted }) => persisted && scope.location.reload());
}

export function watchDevices(Adapter, onLost, onOutOfMemory = () => {}) {
  const requestDevice = Adapter.prototype.requestDevice;
  Adapter.prototype.requestDevice = async function (...args) {
    let device;
    try {
      device = await requestDevice.apply(this, args);
    } catch (error) {
      onLost(words(error));
      throw error;
    }
    devices.add(device);
    let told = false;
    device.addEventListener?.('uncapturederror', ({ error }) => {
      if (told || error?.constructor?.name !== 'GPUOutOfMemoryError') return;
      told = true;
      onOutOfMemory(error.message);
    });
    device.lost.then(({ reason, message }) => {
      devices.delete(device);
      if (reason !== 'destroyed') onLost(message || 'the GPU device was lost');
    });
    return device;
  };
}

export function webgl2Address(href) {
  const address = new URL(href);
  address.searchParams.set('renderer', 'webgl2');
  return address.href;
}

export const OUT_OF_GRAPHICS_MEMORY = 'The graphics card ran out of memory, so the picture may be black or frozen. Close other games and tabs that use it, then reload. Reloading ends a match you host.';

export function planetlessAddress(href) {
  const address = new URL(href);
  address.searchParams.set('planet', '0');
  return address.href;
}

export function gameOf(search) {
  const asked = new URLSearchParams(search).get('game') || 'moba';
  return Object.hasOwn(GAMES, asked) ? asked : null;
}

export function gameAddress(href, game) {
  const address = new URL(href);
  address.searchParams.set('game', game);
  return address.href;
}

export function inviteAddress(href, game) {
  const address = new URL(href);
  const [relay, room] = ['relay', 'room'].map((name) => address.searchParams.get(name));
  const server = serverAddress(address.search);
  if ((!relay && !server) || !room) return null;
  const asked = address.searchParams.get('server');
  const way = server ? asked && { server: asked } : { relay };
  address.search = new URLSearchParams({ role: 'joiner', ...way, room, game }).toString();
  address.hash = '';
  return address.href;
}

const NOTICE_SHELF = 'position:fixed;inset:auto 0 0 0;max-height:100vh;overflow-y:auto;z-index:10';

function noticeShelf() {
  const found = document.getElementById('notices');
  if (found) return found;
  const shelf = document.createElement('div');
  shelf.id = 'notices';
  shelf.style.cssText = NOTICE_SHELF;
  document.body.append(shelf);
  return shelf;
}

export function showNotice(id, message, links = []) {
  const note = document.createElement('div');
  note.id = id;
  note.setAttribute('role', 'alert');
  note.style.cssText = 'padding:16px;background:#1b0f12;color:#ffd9d0;font:16px system-ui,sans-serif;text-align:center;border-top:1px solid #5a2e35';
  note.textContent = message;
  for (const [text, href] of links) {
    const link = document.createElement('a');
    link.href = href;
    link.textContent = text;
    link.style.cssText = 'margin-left:16px;color:#fff;font-weight:600';
    note.append(link);
  }
  document.getElementById(id)?.remove();
  noticeShelf().append(note);
  return note;
}

const showGameNotice = (message, links) => showNotice('game-notice', message, links);

const growingPause = (retryMs, tries) => new Promise((resolve) => setTimeout(resolve, retryMs * 2 ** tries));

async function fetchFile(name, get, retryMs, cache) {
  for (let tries = 0; ; tries += 1) {
    try {
      const answer = await get(new URL(name, import.meta.url).href, { cache });
      if (!answer.ok) throw new Error(name + ' answered ' + answer.status);
      const bytes = new Uint8Array(await answer.arrayBuffer());
      if (bytes.length === 0) throw new Error(name + ' came empty');
      return bytes;
    } catch (error) {
      if (tries === PACK_TRIES - 1) throw error;
      await growingPause(retryMs, tries);
    }
  }
}

const fetchPack = (game, get, retryMs, cache = 'no-cache') => Promise.all([game + '.osdt', 'attr_rules.txt'].map((name) => fetchFile('./packs/' + game + '/' + name, get, retryMs, cache)));

async function loadPack(game, pack, files, get, retryMs) {
  for (let tries = 0; ; tries += 1) {
    const [image, rules] = await files;
    try {
      game.load_pack(pack, image, new TextDecoder().decode(rules));
      return;
    } catch (error) {
      if (tries === PACK_REFUSALS) throw error;
      await growingPause(retryMs, tries);
      files = fetchPack(pack, get, retryMs, 'reload');
    }
  }
}

async function open(name, { builds, compile, get, retryMs }) {
  const [game, module] = await Promise.all([importAgain(builds[name], { retryMs }), compile(name, { get, retryMs })]);
  await game.default({ module_or_path: module });
  return { game, module };
}

export const allowsPlanet = (settings = site) => settings?.planet === true;

export async function hostPlanet({ game, module, renderer, planet = allowsPlanet(), href = globalThis.location.href, busy = null, load = () => import('./planet-host.mjs'), told = globalThis.document.body.dataset }) {
  const { searchParams: query } = new URL(href);
  if (!planet || renderer !== 'webgpu' || query.get('planet') === '0' || !game.planet_playable) return () => {};
  try {
    const { hostGamePlanet } = await load();
    const open = hostGamePlanet({ app: game, module, glue: new URL('./bevy-game-wasm.js', import.meta.url), worker: new URL('./pump-worker.js', import.meta.url), base: import.meta.url, query, busy });
    return () => open().catch((error) => { told.planetError = words(error); });
  } catch (error) {
    told.planetError = words(error);
    return () => {};
  }
}

export async function loadGame({
  href = globalThis.location.href,
  gpu = globalThis.navigator.gpu,
  Adapter = globalThis.GPUAdapter,
  report = globalThis.document.body.dataset,
  builds = BUILDS,
  compile = compileBuild,
  get = (address, options) => globalThis.fetch(address, options),
  retryMs = PACK_RETRY_MS,
  planet = allowsPlanet(),
  tell = showGameNotice,
  onLost = () => {},
} = {}) {
  const { search, searchParams: query } = new URL(href);
  const asked = query.get('renderer');
  const pack = gameOf(search);
  const fail = (message, links) => {
    report.gameError = message;
    tell(message, links);
    return new Error(message);
  };
  if (!pack) {
    throw fail('There is no game called "' + query.get('game') + '". Choose a game:', Object.entries(GAMES).map(([name, title]) => [title, gameAddress(href, name)]));
  }
  wakeSoundOnInput();
  const files = fetchPack(pack, get, retryMs);
  files.catch(() => {});
  if (query.get('labels') === '1') globalThis.__keepGpuLabels = true;
  let reason = asked === 'webgl2' ? 'the address asks for WebGL2' : await whyNoWebGpu(gpu, asked === 'webgpu');
  const again = [['Try again', gameAddress(href, pack)]];
  const openWhole = async (name) => {
    try {
      return await open(name, { builds, compile, get, retryMs });
    } catch (error) {
      if (error instanceof LostLine || name === 'webgl2') throw fail('The game did not load: ' + words(error) + '.', again);
      reason = 'the browser refuses the WebGPU build: ' + words(error);
      return {};
    }
  };
  let { game = null, module = null } = reason === null ? await openWhole(planet ? 'webgpu' : 'bare') : {};
  const renderer = game ? 'webgpu' : 'webgl2';
  if (game && Adapter) {
    watchDevices(Adapter, (message) => {
      report.rendererLost = message;
      onLost(message);
    }, (message) => {
      report.gameError = 'out of graphics memory: ' + message;
      tell(OUT_OF_GRAPHICS_MEMORY, [['Reload', href], ['Reload without the planet', planetlessAddress(href)]]);
    });
  }
  if (!game) ({ game } = await openWhole('webgl2'));
  try {
    await loadPack(game, pack, files, get, retryMs);
  } catch (error) {
    throw fail(GAMES[pack] + ' did not load: ' + words(error) + '.', again);
  }
  report.game = pack;
  report.renderer = renderer;
  report.rendererReason = reason ?? '';
  return { game, module, renderer, reason, pack, planet };
}
