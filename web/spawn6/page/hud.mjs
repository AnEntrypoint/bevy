import { morph } from './morph.mjs';
import { makeUtilities, layered } from './utilities.mjs';
import { faces, familyOf } from './fonts.mjs';

const CLOCK = 100, LINKS = 3, HOSTS = /(^|\.)(discord\.gg|spawn\.co)$/;
const SANDBOX = 'allow-scripts allow-same-origin allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox allow-pointer-lock allow-downloads';
const MAY = 'microphone; camera; fullscreen; gamepad; geolocation; autoplay; clipboard-write; accelerometer; gyroscope';
const CHROME = `
body{pointer-events:none}
html,body{margin:0;height:100%;background:transparent;overflow:hidden;user-select:none;-webkit-user-select:none;-webkit-text-size-adjust:100%;line-height:1.5;touch-action:none}
#tome-ui-container,#tome-game-mount{pointer-events:none}
button,a,input,select,textarea,label,summary,[onclick],[role=button],[data-interactive],[data-modal]{pointer-events:auto}
input,textarea,[contenteditable]{user-select:text;-webkit-user-select:text;touch-action:auto}
[data-world-anchor]{position:fixed;left:0;top:0;visibility:hidden}
`;

export function mediaIn(html, media) {
  return html.replace(/(\b(?:src|href|poster)=)(["'])(\/?cdn\/[^"']+)\2/g, (_, name, mark, ref) => name + mark + media(ref) + mark).replace(/url\((["']?)(\/?cdn\/[^"')]+)\1\)/g, (_, mark, ref) => `url(${mark}${media(ref)}${mark})`);
}

export function makeHud({ world, game, media, font, hands, input, audio, tell, fault, shell, project, capture, scale, every = () => 1000 / 30, vars, picture }) {
  let pace = 1000 / 30, painted = false;
  let frame = null, view = null, doc = null, root = null, mount = null, sheet = null, module = null, path = null, making = null;
  let seen = null, last = null, lastAt = -1e9, isDirty = false, isBlank = true, anchors = [], modals = [], zoom = 1, saidVars = '', mounted = false, opened = [], broken = '';
  const hearers = new Map(), utilities = makeUtilities(), out = new Float64Array(3), at = new Float64Array(7);

  function openLink(url) {
    let its;
    try { its = new URL(String(url)); } catch { tell(`openLink("${url}"): no address`); return false; }
    const now = performance.now();
    opened = opened.filter((then) => now - then < 60000);
    if (its.protocol !== 'https:' || !HOSTS.test(its.hostname)) { navigator.clipboard?.writeText(its.href).then(() => shell.toast('Copied: ' + its.href), () => shell.toast(its.href, 12)); return false; }
    if (opened.length >= LINKS) return false;
    opened.push(now);
    if (!view.confirm('Open ' + its.hostname + its.pathname + ' ?')) return false;
    window.open(its.href, '_blank', 'noopener,noreferrer');
    return true;
  }
  const away = (what) => () => Promise.reject(new Error(what + ': this copy of the game runs without Spawn\'s servers'));
  function dress() {
    const devices = view.navigator.mediaDevices, asks = devices?.getUserMedia?.bind(devices);
    if (asks) devices.getUserMedia = (wants) => (hands.pressed ? asks(wants) : Promise.reject(new view.DOMException('The player has to press something first', 'NotAllowedError')));
    Object.assign(view, {
      sendAction: (name, data, how) => { input.act(name, data, how); if (how?.relockPointer) hands.relock(); },
      sendAxis: (name, value) => input.axis(name, value),
      openLink, audio,
      spawn: {
        on(kind, hear) { if (!hearers.has(kind)) hearers.set(kind, new Set()); hearers.get(kind).add(hear); return () => hearers.get(kind).delete(hear); },
        off(kind, hear) { hearers.get(kind)?.delete(hear); },
        assets: { upload: away('spawn.assets.upload') }, user: { upgradeGuest: away('spawn.user.upgradeGuest') }, chat: { sharePicture: away('spawn.chat.sharePicture') },
        view: { captureFrame: (how) => capture(how) },
      },
    });
    const full = document.documentElement;
    view.document.documentElement.requestFullscreen = (how) => full.requestFullscreen(how);
    view.document.exitFullscreen = () => document.exitFullscreen();
    Object.defineProperty(view.document, 'fullscreenElement', { get: () => (document.fullscreenElement ? view.document.documentElement : null) });
    Object.defineProperty(view.document, 'fullscreenEnabled', { get: () => document.fullscreenEnabled });
    view.addEventListener('error', (event) => fault(path, event.error ?? event.message));
    view.addEventListener('unhandledrejection', (event) => fault(path, event.reason));
  }

  function leave() {
    if (frame === null) return;
    try { module?.onDestroy?.(mount); } catch (error) { fault(path, error); }
    hands.detach(view);
    frame.remove();
    frame = view = doc = root = mount = sheet = module = null;
    seen = null;
    last = null;
    anchors = [];
    modals = [];
    isBlank = true;
    mounted = false;
    hearers.clear();
    hands.setModal(false);
  }
  async function enter(next) {
    leave();
    path = next;
    if (next === null) return;
    frame = document.createElement('iframe');
    frame.id = 'spawn6-hud';
    frame.title = 'Game screen';
    frame.dataset.tomeRealm = 'game';
    frame.setAttribute('sandbox', SANDBOX);
    frame.allow = MAY;
    frame.style.visibility = 'hidden';
    document.getElementById('spawn6-over').append(frame);
    const mine = frame;
    view = frame.contentWindow;
    doc = view.document;
    doc.open();
    doc.write('<!doctype html><html><head><base><meta charset="utf-8"></head><body><div id="tome-ui-container"></div><div id="tome-game-mount"></div></body></html>');
    doc.close();
    doc.querySelector('base').href = document.baseURI;
    const chrome = doc.createElement('style'), type = doc.createElement('style');
    sheet = doc.createElement('style');
    sheet.textContent = layered('');
    chrome.textContent = faces() + '@layer base,utilities;@layer base{' + CHROME + `body{font-family:${familyOf(font)};color:#fff;font-size:16px}}`;
    type.dataset.vars = '';
    doc.head.append(sheet, chrome, type);
    saidVars = '';
    root = doc.getElementById('tome-ui-container');
    mount = doc.getElementById('tome-game-mount');
    dress();
    hands.attach(view);
    const loaded = new Promise((done, fails) => {
      view.__take = done;
      view.__fail = fails;
      const script = doc.createElement('script');
      script.type = 'module';
      script.textContent = `try { __take(await import(${JSON.stringify(game.url(next))})); } catch (error) { __fail(error); }`;
      doc.body.append(script);
    });
    try {
      const its = await loaded;
      if (frame !== mine) return;
      if (typeof its.default !== 'function') throw new Error('a render script exports a default function (ctx, player) => html');
      for (const [name, value] of Object.entries(its)) if (name !== 'default' && name !== 'onMount' && name !== 'onDestroy') view[name] = value;
      module = its;
      isDirty = true;
    } catch (error) { if (frame === mine) { painted = true; fault(next, error); } }
  }

  function measure() {
    zoom = scale();
    pace = every();
    root.style.zoom = zoom === 1 ? '' : zoom;
    const now = vars();
    if (now !== saidVars) { saidVars = now; doc.querySelector('style[data-vars]').textContent = `:root{${now}}`; }
  }
  function settle(changed) {
    if (utilities.learn(last)) sheet.textContent = layered(utilities.text());
    anchors = [...root.querySelectorAll('[data-world-anchor]')];
    modals = [...root.querySelectorAll('[data-modal]')];
    for (const image of root.querySelectorAll('img[src*="scripts/"]')) {
      const ref = image.getAttribute('src');
      if (!/^\/?scripts\/[^?]+\.js/.test(ref)) continue;
      picture(ref).then((url) => { if (image.getAttribute('src') === ref) image.src = url; }, (error) => fault(ref.split('?')[0], error));
    }
    const isShown = last.trim() !== '' || mount.childNodes.length > 0;
    if (isShown === isBlank) { isBlank = !isShown; frame.style.visibility = isShown ? 'visible' : 'hidden'; }
    if (changed.made || changed.gone || modals.length > 0 || hands.modal) hands.setModal(modals.some((el) => el.getClientRects().length > 0 && doc.defaultView.getComputedStyle(el).visibility !== 'hidden'));
  }
  function paint(ms) {
    const player = world.localPlayer();
    if (module === null || player === null) return;
    if (mounted === false) {
      mounted = true;
      if (typeof module.onMount === 'function') try { world.reading(player, (ctx, its) => module.onMount(mount, its ?? ctx.player)); } catch (error) { fault(path, error); }
      measure();
    }
    if (ms - lastAt < pace - 2) return;
    if (!isDirty && seen !== null && !seen.moved() && !(seen.clock && ms - lastAt >= CLOCK)) return;
    lastAt = ms;
    isDirty = false;
    let html;
    try {
      const told = world.reading(player, (ctx, its) => module.default(ctx, its ?? ctx.player), seen ?? undefined);
      seen = told.seen;
      html = told.value === null || told.value === undefined || told.value === false ? '' : String(told.value);
      broken = '';
    } catch (error) {
      html = '';
      if (broken !== error?.message) { broken = error?.message; fault(path, error); }
    }
    painted = true;
    if (html === last) return;
    last = html;
    settle(morph(root, mediaIn(html, media)));
  }
  function follow() {
    if (anchors.length === 0) return;
    for (const el of anchors) {
      const row = world.named(el.dataset.worldAnchor, world.localPlayer()?.place), saidAt = el.dataset.anchorOffset;
      let isSeen = false;
      if (row !== null && row !== undefined) {
        if (saidAt === undefined) { isSeen = world.headOf(row, out) !== false; if (row.kind === 'player') out[1] += 0.15; } else {
          world.poseOf(row, at, true);
          if (el.offsetOf !== saidAt) { el.offsetOf = saidAt; el.offsetAt = saidAt.trim().split(/[\s,]+/).map((part) => Number(part) || 0); }
          const [x = 0, y = 0, z = 0] = el.offsetAt;
          out[0] = at[0] + x; out[1] = at[1] + y; out[2] = at[2] + z;
          isSeen = true;
        }
        isSeen = isSeen && project(out[0], out[1], out[2], out);
      }
      if (!isSeen) { if (el.placedAt !== null) { keep(el); el.style.visibility = 'hidden'; el.placedAt = null; } continue; }
      const x = Math.round((out[0] / zoom) * 2) / 2, y = Math.round((out[1] / zoom) * 2) / 2, key = x + ' ' + y;
      if (el.placedAt === key) continue;
      keep(el);
      el.placedAt = key;
      el.style.visibility = 'visible';
      el.style.translate = `calc(${x}px - 50%) calc(${y}px - 100%)`;
      el.style.setProperty('--anchor-depth', out[2].toFixed(2));
    }
  }
  const keep = (el) => { if (el.saidStyle === undefined) el.saidStyle = el.getAttribute('style') ?? false; };

  return {
    get element() { return frame; },
    get html() { return last ?? ''; },
    get path() { return path; },
    wear(next) { if (next !== path) making = enter(next); return making; },
    paint(ms) { paint(ms); if (frame !== null) follow(); },
    measure() { if (frame !== null && root !== null) { measure(); isDirty = true; } },
    dirty() { isDirty = true; },
    tell(kind, ...of) { for (const hear of hearers.get(kind) ?? []) try { hear(...of); } catch (error) { fault(path, error); } },
    show(is) { if (frame !== null) frame.style.display = is ? '' : 'none'; },
    get painted() { return path === null || painted; },
    get blank() { return isBlank; },
  };
}
