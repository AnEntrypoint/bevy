import { GAMES, gameAddress, gameOf } from './renderer.mjs';
import { site } from './site.mjs';
import { markAsHeld } from './whole-wasm.mjs';

const COUNTED = /\/([\w-]+_bg\.wasm|\w+\/(?:\w+\.osdt|attr_rules\.txt))(?:\?.*)?$/;
const SEEN = 'bevy-game-files:';
const PARTIAL = 206;
const MEGABYTE = 1000 * 1000;

export const countedName = (asked) => COUNTED.exec(String(asked?.url ?? asked))?.[1] ?? null;
const markOf = (headers) => headers.get('etag') ?? headers.get('last-modified');

const isWasm = (name) => name.endsWith('.wasm');

export class Downloads {
  constructor(sizes = {}) {
    Object.assign(this, { sizes, files: new Map() });
  }

  expect(name) {
    const known = this.files.has(name) || !this.sizes[name] || (isWasm(name) && [...this.files.keys()].some(isWasm));
    if (!known) this.files.set(name, { read: 0, begun: false, ended: false });
  }

  begin(name, headers, status = 200) {
    for (const [other, { begun }] of this.files) if (isWasm(name) && isWasm(other) && !begun) this.files.delete(other);
    const packed = !['identity', null].includes(headers.get('content-encoding'));
    const before = status === PARTIAL && this.files.has(name) ? this.doneOf([name, this.files.get(name)]) : 0;
    const file = { before, read: 0, begun: true, ended: false, packed, sent: Number(headers.get('content-length')) || null };
    this.files.set(name, file);
    return {
      add: (bytes) => { file.read += bytes; },
      end: () => { file.ended = true; },
    };
  }

  totalOf([name, { begun, before, packed, sent }]) {
    const [whole = null, zipped = null] = this.sizes[name] ?? [];
    if (!begun) return zipped;
    const coming = packed ? whole && (sent ?? zipped) : sent ?? whole;
    return coming === null ? null : before + coming;
  }

  doneOf([name, file]) {
    const total = this.totalOf([name, file]);
    if (!file.begun) return 0;
    if (file.ended) return total ?? file.before + file.read;
    const [whole] = this.sizes[name] ?? [];
    const read = file.packed && total !== null ? file.read * (total - file.before) / whole : file.read;
    return Math.min(file.before + read, total ?? file.before + read);
  }

  get done() {
    return [...this.files].reduce((sum, file) => sum + this.doneOf(file), 0);
  }

  get total() {
    const totals = [...this.files].map((file) => this.totalOf(file));
    return totals.length === 0 || totals.includes(null) ? null : totals.reduce((sum, total) => sum + total, 0);
  }

  get over() {
    return [...this.files.keys()].some(isWasm) && [...this.files.values()].every(({ ended }) => ended);
  }

  line() {
    if (this.over) return 'Downloaded. Starting the game';
    const got = (this.done / MEGABYTE).toFixed(1);
    if (this.total === null) return this.done > 0 ? got + ' MB downloaded' : 'Connecting';
    return got + ' of ' + (this.total / MEGABYTE).toFixed(1) + ' MB downloaded';
  }
}

async function follow(name, copy, downloads, show) {
  const file = downloads.begin(name, copy.headers, copy.status);
  const reader = copy.body.getReader();
  for (let read = await reader.read(); !read.done; read = await reader.read()) {
    file.add(read.value.byteLength);
    show();
  }
  file.end();
  show();
}

async function heldMark(address, native) {
  try {
    const answer = await native(address, { cache: 'only-if-cached', mode: 'same-origin' });
    await answer.body?.cancel();
    return answer.ok ? markOf(answer.headers) : null;
  } catch {
    return null;
  }
}

export function countFetches(scope, downloads, show, kept = scope.localStorage) {
  const native = scope.fetch.bind(scope);
  scope.fetch = async (...args) => {
    const [address, { cache } = {}] = args;
    const name = countedName(address);
    if (!name) return native(...args);
    const seen = ['reload', 'no-store'].includes(cache) ? null : kept?.getItem(SEEN + name);
    const held = seen ? await heldMark(address, native) : null;
    const answer = await native(...args);
    if (!answer.ok || !answer.body) return answer;
    const mark = markOf(answer.headers);
    if (held && mark === held) {
      downloads.begin(name, answer.headers).end();
      markAsHeld(answer);
      show();
      return answer;
    }
    const isWhole = answer.status !== PARTIAL;
    follow(name, answer.clone(), downloads, show).then(() => mark && isWhole && kept?.setItem(SEEN + name, mark)).catch(() => {});
    return answer;
  };
}

export function gameLinks(href) {
  const { search } = new URL(href);
  const chosen = gameOf(search);
  return Object.entries(GAMES).map(([game, title]) => ({ game, title, address: gameAddress(href, game), chosen: game === chosen }));
}

const keep = (scope) => {
  try {
    return scope.localStorage;
  } catch {
    return null;
  }
};

export async function boot({ page = document, scope = globalThis, Observer = MutationObserver } = {}) {
  const box = page.getElementById('boot');
  const [bar, line, games] = ['boot-bar', 'boot-line', 'boot-games'].map((id) => page.getElementById(id));
  const { href } = scope.location;
  const downloads = new Downloads();
  const show = () => {
    const text = downloads.line();
    if (line.textContent !== text) line.textContent = text;
    if (downloads.total === null || downloads.over) bar.removeAttribute('value');
    else bar.value = downloads.done / downloads.total;
  };
  const leave = () => {
    if (!page.body.dataset.appState && !page.body.dataset.gameError) return;
    watch.disconnect();
    box.remove();
  };
  const watch = new Observer(leave);
  watch.observe(page.body, { attributes: true, attributeFilter: ['data-app-state', 'data-game-error'] });
  const native = scope.fetch.bind(scope);
  countFetches(scope, downloads, show, keep(scope));
  if (games) {
    for (const { title, address, chosen } of gameLinks(href)) {
      const link = page.createElement('a');
      Object.assign(link, { href: address, textContent: title });
      if (chosen) link.setAttribute('aria-current', 'page');
      games.append(link);
    }
  }
  downloads.sizes = await native(new URL('./sizes.json', import.meta.url).href, { cache: 'no-cache' }).then((answer) => (answer.ok ? answer.json() : {})).catch(() => ({}));
  const pack = gameOf(new URL(href).search);
  const drawn = scope.navigator.gpu && new URL(href).searchParams.get('renderer') !== 'webgl2' ? (site.planet ? 'wasm' : 'bare') : 'gl';
  for (const name of ['bevy-game-' + drawn + '_bg.wasm', pack + '/' + pack + '.osdt', pack + '/attr_rules.txt']) downloads.expect(name);
  show();
}

export function showCatchingUp(words, page = document) {
  let line = page.getElementById('catching-up');
  if (!line && !words) return;
  if (!line) {
    line = page.createElement('p');
    line.id = 'catching-up';
    line.setAttribute('role', 'status');
    line.style.cssText = 'position:fixed;left:50%;top:150px;transform:translateX(-50%);z-index:4;margin:0;padding:10px 18px;max-width:80vw;background:rgba(8,13,23,.92);color:#ffdc80;font:600 20px ui-monospace,monospace;text-align:center;pointer-events:none';
    page.body.append(line);
  }
  if (line.textContent !== words) line.textContent = words;
  const display = words ? 'block' : 'none';
  if (line.style.display !== display) line.style.display = display;
}

if (globalThis.document?.getElementById('boot')) boot();
