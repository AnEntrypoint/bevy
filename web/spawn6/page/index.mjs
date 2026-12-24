import { toast, loading, mountShell, inShell, openSettings, share, covers, menu } from '../../spawn/device/shell.mjs';
import { makeHaptic } from '../../spawn/device/sound.mjs';
import { touches, newLook, volumes } from '../../spawn/device/me.mjs';
import { makeInput } from './input.mjs';
import { makeLook } from './look.mjs';
import { makeHands } from './hands.mjs';
import { makeTouch } from './touch.mjs';
import { planOf } from './touch-plan.mjs';
import { makeHud } from './hud.mjs';
import { makeChat } from './chat.mjs';
import { makeTags } from './tags.mjs';
import { makePanels } from './panels.mjs';
import { makeAudio } from './audio.mjs';
import { makeEffects, makeRumble } from './effects.mjs';
import { makeKept } from './kept.mjs';
import { makeSettings, deviceOf } from './settings.mjs';
import { faces, isHeld } from './fonts.mjs';
import { morph } from './morph.mjs';

const GATES = 250, HALF_PI = Math.PI / 2;
const bare = (path) => String(path).replace(/^(\.?\/)+/, '');

export function createPage(kit) {
  const { game, canvas } = kit, config = game.config ?? {}, engine = config.engine ?? {}, query = new URLSearchParams(location.search), over = document.getElementById('spawn6-over');
  const its = { get world() { return kit.world; }, get draw() { return kit.draw; }, get rooms() { return kit.rooms; } };
  let device = deviceOf(), size = [0, 0], player = null, placeName = null, inputsAt = null, lastFrame = 0, gatesAt = -1e9, surfaceSeen = null, keepsState = false, rolled = true, musicMoved = true, stopHearing = null, replayed = null, mark = null;
  const told = new Set(), rayAt = new Float64Array(6), ear = new Float64Array(7), gates = new Map(), engineAxes = {};

  const media = (ref) => {
    const text = String(ref), url = /^(data:|blob:|https?:)/.test(text) ? text : game.media(text);
    if (url === null || url === undefined) { fault({ message: 'the site has no ' + text, script: 'media' }); return 'data:,'; }
    return url;
  };
  function fault(said) {
    const { script, line, message } = said, key = `${script}:${line}:${message}`;
    if (told.has(key)) return;
    told.add(key);
    const where = script ? script + (line ? ':' + line : '') + ': ' : '';
    console.error(where + message, said.error ?? '');
  }
  const failed = (script, error) => fault({ script, line: /:(\d+):\d+\)?$/m.exec(String(error?.stack ?? '').split('\n').find((text) => text.includes(script)) ?? '')?.[1], message: String(error?.message ?? error), error: error instanceof Error ? error : undefined });
  const tell = (text) => { if (!told.has(text)) { told.add(text); console.warn(text); } };

  const sheet = document.createElement('style');
  sheet.textContent = faces();
  document.head.append(sheet);

  const input = makeInput({ now: () => its.rooms?.now?.() ?? performance.now(), tell });
  const settings = makeSettings({ id: game.id, device: () => device, policy: engine.playerSettings, input, inputs: () => inputsNow() });
  const look = makeLook(settings.settings);
  const room = () => ({ width: innerWidth, height: innerHeight, safe: insets(), rail: covers()[0] ?? null });
  const touch = makeTouch({ input, media, room, tell });
  const is2d = () => { const mode = placeName === null ? '3d' : its.world.modeOf(placeName); return mode === '2d-side' || mode === '2d-top' || mode === 'ui'; };
  const cameraData = () => its.world?.camera()?.data ?? null;
  const hands = makeHands({
    canvas, input, look, touch, inShell, camera: cameraData, is2d,
    shellOpen: () => settings.open || document.getElementById('spawn-panel')?.open === true,
    pick(x, y, tags) { const hit = its.draw?.pick?.(x, y); for (let row = hit?.row ?? null; row; row = row.parent) if (tags.every((tag) => row.data?.tags?.includes(tag))) return true; return false; },
    onPress() { audio.wake(); },
    pinches: () => touch.plan?.surface.pinch ?? input.bound.axes.some((axis) => axis.mouse === 'wheelY'),
    looks: () => touch.plan?.surface.look !== false,
    onTap: clicks,
    gestureOf: (gesture) => { const action = touch.plan?.surface.gestures?.[gesture]; return action === undefined || input.isShut(action) ? undefined : action; },
  });
  const roomNow = () => its.rooms?.now?.() ?? performance.now();
  const isEar = (row) => placeOf(row) === placeName;
  const audio = makeAudio({ world: proxied(() => its.world), game, media: (ref) => game.media(ref), fault: failed, volumes, config: config.audio, isEar, now: roomNow });
  const pads = { list: null, count: 0 };
  const effects = makeEffects({ own: settings.settings, haptic: makeRumble(() => (input.surface === 'gamepad' ? pads.list : null), touches, makeHaptic(() => (input.surface === 'gamepad' ? pads.list : null), touches)) });
  const kept = makeKept({ id: game.id, seat: () => its.rooms?.slot ?? (its.rooms?.slot === null ? null : 0), tell: (error) => tell('the player\'s state was not kept: ' + error.message) });
  const font = engine.ui?.theme?.font;
  if (!isHeld(font)) tell(`engine.ui.theme.font: the site has no font "${font}"; the reader's own is used`);
  const project = (x, y, z, out) => (its.draw?.project ? its.draw.project(x, y, z, out) : false);
  const hud = makeHud({
    world: proxied(() => its.world), game, media, font, hands, input, tell, fault: failed, project, shell: { toast },
    audio: { get context() { return audio.context; }, bus: (name) => audio.bus(name), buffer: (ref) => audio.buffer(ref) },
    capture: shoot,
    picture: (ref) => (its.draw?.image ? its.draw.image(ref) : Promise.reject(new Error('a texture script in an <img> needs draw.image'))),
    every: () => { const most = Number(its.world.rowAt?.(0)?.data?.engine?.ui?.targetFps ?? engine.ui?.targetFps); return 1000 / (most > 0 ? Math.min(60, most) : 30); },
    scale: () => { const high = Number(its.world.rowAt?.(0)?.data?.engine?.ui?.referenceHeight ?? engine.ui?.referenceHeight); return high > 0 ? innerHeight / high : 1; },
    vars() {
      const [top, right, bottom, left] = insets(), rail = covers()[0];
      return `--spawn-safe-area-top:${top}px;--spawn-safe-area-right:${right}px;--spawn-safe-area-bottom:${bottom}px;--spawn-safe-area-left:${left}px;--spawn-chrome-reservation-right-top:${rail?.y ?? 0}px;--spawn-chrome-reservation-right-height:${rail?.height ?? 0}px;--spawn-chrome-reservation-right-inset:${rail ? Math.round(innerWidth - rail.x + 6) : 0}px;--spawn-touch-corner-band-height:${touch.shown ? 210 : 0}px;`;
    },
  });
  const saidTag = game.nametag ?? config.nametag ?? null, tagScript = saidTag === null ? null : { path: bare(saidTag), load: () => scriptOf(saidTag) };
  const tags = makeTags({ world: proxied(() => its.world), media, fault: failed, project, earshot: Number(config.earshot) || 40, script: tagScript });
  const panels = makePanels({ world: proxied(() => its.world), media, font, fault: failed, changed: (row) => its.draw?.panelChanged?.(row) });
  over.append(tags.layer, effects.layer, touch.host);
  const chat = makeChat({ over, send: (text) => { if (player !== null) its.world.contextOf(player, null).emit('say', { text, scope: 'say' }); }, opened: () => hands.setModal(true), closed: () => { hands.setModal(false); canvas.focus({ preventScroll: true }); } });
  const isBusy = () => chat.isOpen || settings.open || document.getElementById('spawn-panel')?.open === true;
  document.body.append(panels.host);

  async function shoot({ type = 'image/jpeg', quality = 0.9, maxSize = 1920, camera } = {}) {
    if (camera !== undefined) throw new Error('captureFrame: a picture from another camera is not there yet');
    if (!kit.drawn || !its.draw.picture) throw Object.assign(new Error('nothing is drawn yet'), { code: 'capture_unavailable' });
    const picture = await its.draw.picture(), size = Math.min(1, maxSize / Math.max(picture.width, picture.height)), sheet = new OffscreenCanvas(Math.max(1, Math.round(picture.width * size)), Math.max(1, Math.round(picture.height * size)));
    sheet.getContext('2d').drawImage(picture, 0, 0, sheet.width, sheet.height);
    picture.close();
    return sheet.convertToBlob({ type, quality });
  }
  function scriptOf(path) { const load = game.load[bare(path)]; return load === undefined ? Promise.reject(new Error('the site has no script ' + path)) : load(); }
  function insets() {
    let el = insets.el;
    if (el === undefined) { el = insets.el = document.createElement('div'); el.style.cssText = 'position:fixed;visibility:hidden;pointer-events:none;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)'; document.body.append(el); }
    if (insets.at !== size.join()) { const css = getComputedStyle(el); insets.said = [css.paddingTop, css.paddingRight, css.paddingBottom, css.paddingLeft].map((text) => parseFloat(text) || 0); insets.at = size.join(); }
    return insets.said;
  }
  const placeOf = (row) => (row === null || row === undefined ? null : typeof row.place === 'object' && row.place !== null ? row.place.id : row.place ?? null);
  const placeData = () => its.world?.row(placeName)?.data ?? game.places?.[placeName]?.config ?? {};
  const inputsNow = () => { const said = its.world?.rowAt?.(0)?.data?.inputs ?? config.inputs ?? {}, here = game.places?.[placeName]?.config?.inputs?.touch; return here ? { ...said, touch: here } : said; };

  function bind() {
    inputsAt = inputsNow();
    input.bind(inputsAt, settings.rebound);
    gates.clear();
    for (const action of input.bound.actions) if (action.active !== null) gate('action ' + action.name, action.active, (value) => input.shut(action.name, !value));
    if (inputsAt.touch?.active) gate('touch', inputsAt.touch.active, wearTouch); else wearTouch(undefined);
    gatesAt = -1e9;
  }
  function gate(key, script, use) {
    const its_ = { script: bare(script), use, seen: null, module: null };
    gates.set(key, its_);
    scriptOf(script).then((module) => { if (typeof module.default !== 'function') throw new Error('it exports a default function (ctx)'); its_.module = module; }).catch((error) => failed(its_.script, error));
  }
  function judgeGates(ms) {
    if (gates.size === 0 || ms - gatesAt < GATES || player === null) return;
    gatesAt = ms;
    for (const [key, its_] of gates) {
      if (its_.module === null || (its_.seen !== null && !its_.seen.moved() && !its_.seen.clock)) continue;
      try {
        const said = its.world.reading(player, (ctx, me) => its_.module.default(key === 'touch' ? { player: me ?? ctx.player, device: { orientation: innerWidth >= innerHeight ? 'landscape' : 'portrait', coarse: device.coarse }, world: ctx.world, place: ctx.place, now: () => ctx.now() } : ctx), its_.seen ?? undefined);
        its_.seen = said.seen;
        its_.use(said.value);
      } catch (error) { failed(its_.script, error); }
    }
  }
  function wearTouch(said) {
    const isOn = inputsAt?.touch?.enabled !== false, name = typeof said === 'string' ? said : said?.surface;
    const plan = isOn ? planOf(inputsAt?.touch, input.bound, name) : { name: 'off', surface: { sticks: [], buttons: [], pads: [], gestures: {}, look: false, pinch: false }, diagnostics: [] };
    touch.wear(plan, typeof said === 'object' && said !== null ? { labels: said.labels, icons: said.icons } : {}, String(inputsAt?.touch?.style ?? '').replace(/url\((["']?)(\/?cdn\/[^"')]+)\1\)/g, (_, mark, ref) => `url(${media(ref)})`));
  }

  function enter(row) {
    player = row;
    rolled = true;
    const next = placeOf(row), isMoved = next !== placeName;
    placeName = next;
    if (isMoved) {
      const screen = game.ui?.places?.[next] ?? game.ui?.world ?? null;
      hud.wear(screen === null ? null : bare(screen));
      bind();
      audio.again();
      audio.reverb(placeData().acoustics?.reverb ?? 0);
    }
    own_();
    musicMoved = true;
  }
  function own_() {
    const data = player?.data ?? {};
    effects.letterbox(data.letterbox);
    effects.vignette(data.vignette);
    audio.gains(data.gains);
  }

  const SERVED = { openSettings: (of) => (of?.page === 'keys' || of?.page === 'screen' ? settings.show() : openSettings()), openShare: () => share(), openInvite: () => invite(), openAvatarEditor: async () => { if (await newLook()) toast('You have a new look.'); else openSettings(); }, purchase: () => toast('Buying needs Spawn: this copy has no shop.'), proposePurchase: () => toast('Buying needs Spawn: this copy has no shop.') };
  async function invite() { const said = its.rooms?.invite?.(); if (!said?.url) { share(); return; } try { await navigator.clipboard.writeText(said.url); toast('The invite link is copied.'); } catch { toast(said.url, 15); } }

  function hear(batch) {
    for (const row of batch.destroyed) { audio.gone(row); panels.drop(row); if (row.kind === 'player') rolled = true; }
    for (const row of batch.spawned) { if (row.data?.audio) audio.row(row, true); if (row.data?.ui) panels.set(row); if (row.kind === 'player') rolled = true; }
    for (const { row, path, value } of batch.changed) {
      const cut = path.indexOf('.'), top = cut < 0 ? path : path.slice(0, cut);
      if (row.num === 0) {
        if (top === 'music') musicMoved = true; else if (top === 'inputs') inputsAt = null; else if (top === 'engine') hud.measure(); else if (top === 'nameplates') rolled = true;
        continue;
      }
      if (top === 'audio') audio.row(row); else if (top === 'ui') panels.set(row); else if (panels.size > 0) panels.changed(row, path);
      if (row.kind === 'camera') { if (path === 'state.yaw') look.write('yaw', value); else if (path === 'state.pitch') look.write('pitch', value); }
      else if (row.kind === 'player') {
        if (top === 'place') rolled = true;
        if (row === player) { if (top === 'state') keepsState = true; else if (top === 'music' || top === 'ambience') musicMoved = true; else if (top === 'letterbox' || top === 'vignette' || top === 'gains') own_(); }
      } else if (row.kind === 'place' && row.id === placeName) { if (top === 'acoustics') audio.reverb(row.data.acoustics?.reverb ?? 0); }
    }
    for (const event of batch.events) {
      if (event.placeId !== undefined && event.placeId !== null && event.placeId !== placeName && event.name !== 'preload') continue;
      if (event.name === 'uiEvent') { hud.tell('event', event.payload?.name, event.payload?.payload); continue; }
      if (event.name === 'say') { const by = its.world.row(event.sourceId); chat.line(event.spoken !== true || by === null || by === undefined ? '' : by.data.displayName ?? by.data.name ?? by.name ?? by.id, event.payload?.text, event.payload?.scope); continue; }
      if (effects.event(event)) continue;
      if (SERVED[event.name]) { SERVED[event.name](event.payload); continue; }
      audio.event(event);
    }
  }

  function resized() {
    const next = [canvas.clientWidth, canvas.clientHeight, devicePixelRatio];
    if (next.every((value, at) => value === size[at])) return;
    size = next;
    device = deviceOf();
    kit.draw?.resize?.();
    hud.measure();
    touch.lay();
  }
  function readPads(seconds) {
    if (pads.count === 0) return;
    let first = null;
    for (const pad of navigator.getGamepads()) if (pad !== null && pad.connected && (first === null || pad.timestamp > first.timestamp)) first = pad;
    if (first === null) { if (pads.list !== null) { input.padGone(); pads.list = null; } return; }
    pads.list = first;
    input.pad(first);
    if (input.bound.looksWithPad) look.stick(input.sticks[2], input.sticks[3], seconds);
  }
  function rays() {
    const { pointer } = input.state, { view } = its.world;
    const x = hands.locked ? innerWidth / 2 : pointer.x, y = hands.locked ? innerHeight / 2 : pointer.y;
    if (its.draw?.ray?.(x, y, rayAt) !== false && its.draw?.ray) { [engineAxes.pointerOriginX, engineAxes.pointerOriginY, engineAxes.pointerOriginZ, engineAxes.pointerDirX, engineAxes.pointerDirY, engineAxes.pointerDirZ] = rayAt; }
    const at = view?.position;
    if (at) { engineAxes.camPosX = at.x ?? at[0]; engineAxes.camPosY = at.y ?? at[1]; engineAxes.camPosZ = at.z ?? at[2]; }
  }
  function earNow() {
    const id = placeData().listenerEntity, row = id ? its.world.named(id, placeName) : is2d() ? player : null;
    if (row) { its.world.poseOf(row, ear, true); return ear; }
    const { position: p, quaternion: q } = its.world.view ?? {};
    if (!p || !q) return ear;
    ear[0] = p.x ?? p[0]; ear[1] = p.y ?? p[1]; ear[2] = p.z ?? p[2]; ear[3] = q.x ?? q[0]; ear[4] = q.y ?? q[1]; ear[5] = q.z ?? q[2]; ear[6] = q.w ?? q[3];
    return ear;
  }
  function clicks(x, y) { const hit = its.draw?.pick?.(x, y); if (hit?.press) hit.press(); else if (hit && hit.u !== undefined) panels.press(hit.row, hit.u, hit.v); }

  const page = {
    input: { take: () => input.state, get moved() { return input.moved; }, act: (name, data) => input.act(name, data), labelOf: (kind, name) => input.labelOf(kind, name), get serial() { return input.serial; }, get state() { return input.state; } },
    look, audio, panels, chat, kept, settings: settings.settings, hud, tags, touch, hands, toast, fault,
    onSettings: settings.on,
    say: loading.say,
    get device() { return device; },
    quality: () => settings.settings.quality,
    controls: () => ({ touch: input.surface === 'touch', locked: hands.locked, inputs: input.surface }),
    get waits() { return !hud.painted && (its.world.rowAt?.(0)?.data?.ui?.startScreen ?? config.ui?.startScreen) === true; },
    ports: { busy: isBusy, toast: (text) => toast(String(text)), quality: () => settings.settings.quality, device: () => device, vibe: (row) => audio.vibe(row.num), controls: () => page.controls(), pixel: () => devicePixelRatio, size: () => ({ width: size[0] || innerWidth, height: size[1] || innerHeight }), get input() { return page.input; }, get settings() { return page.settings; }, get audio() { return page.audio; } },
    begin() {
      stopHearing = its.world.subscribe(hear);
      audio.prepare();
      mountShell(() => { input.release(); hands.unlock(); });
      menu.add('Invite a friend', invite);
      menu.add('Chat', () => chat.open());
      addEventListener('keydown', (event) => { if (event.code === 'Enter' && !event.repeat && !event.defaultPrevented && !isBusy() && !input.bound.byCode.has('Enter') && (event.target === document.body || event.target === canvas || event.target === document.documentElement)) { event.preventDefault(); chat.open(); } });
      if (query.get('touch') === '1' || device.coarse) input.uses('touch');
      hands.begin();
      addEventListener('gamepadconnected', () => { pads.count += 1; });
      addEventListener('gamepaddisconnected', () => { pads.count = Math.max(0, pads.count - 1); if (pads.count === 0) { input.padGone(); pads.list = null; } });
      pads.count = Array.from(navigator.getGamepads?.() ?? []).filter(Boolean).length;
      new ResizeObserver(resized).observe(canvas);
      addEventListener('pagehide', () => kept.flush());
      document.addEventListener('visibilitychange', () => { audio.seen(document.visibilityState === 'visible'); if (document.visibilityState === 'hidden') kept.flush(); });
      navigator.keyboard?.getLayoutMap?.().then((map) => { input.layout(map); hud.dirty(); }, () => {});
      settings.on(() => { audio.levels(); hud.dirty(); });
      setLevelsOnce();
      resized();
    },
    laid() {
      for (const name of Object.keys(game.places ?? {})) for (const row of its.world.rows(name)) { if (row.data?.audio) audio.row(row, false); if (row.data?.ui) panels.set(row); }
      musicMoved = true;
    },
    frame(ms) {
      const seconds = Math.min(0.1, Math.max(0, (ms - lastFrame) / 1000));
      lastFrame = ms;
      const row = its.world.localPlayer();
      if (row !== null && (row !== player || placeOf(row) !== placeName)) enter(row);
      look.camera = cameraData();
      readPads(seconds);
      hands.settle();
      if (inputsAt === null) bind();
      judgeGates(ms);
      if (input.serial !== surfaceSeen) { surfaceSeen = input.serial; const isTouch = input.surface === 'touch', was = touch.shown; touch.show(isTouch); touch.dress(); hud.dirty(); tags.dirty(); if (isTouch !== was) hud.measure(); }
      if (look.isHeld) its.world.look(look.view.yaw, look.view.pitch);
    },
    beforeStep(clientId) {
      look.take(engineAxes);
      const { view } = its.world, yaw = look.isHeld ? look.view.yaw : view?.yaw ?? 0, pitch = look.isHeld ? look.view.pitch : view?.pitch ?? 0;
      engineAxes.aimYawSin = Math.sin(yaw);
      engineAxes.aimYawCos = Math.cos(yaw);
      engineAxes.aimPitchN = Math.max(-1, Math.min(1, pitch / HALF_PI));
      engineAxes.pointerLocked = hands.locked ? 1 : 0;
      if (input.surface === 'touch' || 'touchActive' in engineAxes) engineAxes.touchActive = input.surface === 'touch' ? 1 : 0;
      rays();
      const state = input.take(engineAxes);
      its.world.input(clientId, state);
      return state;
    },
    paint(ms) {
      if (musicMoved) { musicMoved = false; audio.music(its.world.rowAt(0)?.data?.music, { music: player?.data?.music, ambience: player?.data?.ambience }); }
      if (keepsState) { keepsState = false; kept.write(player.data.state); }
      if (rolled && player !== null) { rolled = false; const others = []; if ((its.world.rowAt?.(0)?.data?.nameplates ?? config.nameplates) !== false) for (const row of its.world.rows(placeName)) if (row.kind === 'player' && row !== player) others.push(row); tags.roll(others); }
      if (its.draw?.soundsThrough) audio.through(its.draw.soundsThrough);
      audio.frame(ms, earNow());
      if ((its.world.replaying ?? null) !== replayed) replay(its.world.replaying ?? null);
      chat.frame(ms);
      tags.paint(ms, morph);
      hud.paint(ms);
    },
    shown() { loading.done(); canvas.focus({ preventScroll: true }); hud.measure(); },
    broken() { loading.fail('The game has stopped', 'Something in it broke. Try again to start it anew.'); },
    stop() { stopHearing?.(); audio.close(); kept.flush(); },
    get facts() { return { surface: input.surface, locked: hands.locked, sounds: audio.count, hears: audio.on, panels: panels.size, tags: tags.size, hud: hud.html.length, place: placeName }; },
  };
  function replay(now) {
    replayed = now;
    over.classList.toggle('is-replay', now !== null && now.hud !== true);
    if (mark === null && now?.cue) { mark = document.createElement('div'); mark.id = 'spawn6-replay'; mark.textContent = 'REPLAY'; over.append(mark); }
    if (mark !== null) mark.hidden = !now?.cue;
  }
  function setLevelsOnce() { audio.levels(); own_(); }
  return page;
}

function proxied(of) {
  return new Proxy({}, { get: (_, key) => { const target = of(), value = target?.[key]; return typeof value === 'function' ? value.bind(target) : value; } });
}
