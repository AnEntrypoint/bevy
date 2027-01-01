import { site, holdsPreviews } from "./site.mjs";
import { makeWorker, FontFace } from "./natives.mjs";
import { glass, canvas, pendings, mount, measure, settles, showAnyway } from "./glass.mjs";
import { countsOf } from "./whole.mjs";
import { makeHand } from "./hand.mjs";
import { bitmapFrom } from "./vector.mjs";
import { makeTyping } from "./typing.mjs";
import { storage, files, setFiled } from "./store.mjs";
import { AudioContext, Audio, wakeSound, soundSeen, makeHaptic } from "./sound.mjs";
import { own, touches } from "./me.mjs";
import { faultOf, reasonOf } from "./faults.mjs";
import { makeReader } from "./reader.mjs";
import { queryOf, arrives, endedBefore, makeTravel } from "./travel.mjs";
import { open, opens, menu, breather, setBoards, fault, faults, inShell, covers, mountShell, loading, toast, fullscreen, share, moment, away } from "./shell.mjs";

export { FontFace, canvas, glass, pendings, storage, files, AudioContext, Audio, open, opens, menu, fault, faults, own, toast, fullscreen, share, loading, setBoards };
export { setSite } from "./site.mjs";
export { KEYS, keyWord } from "./keys.mjs";

const inPage = globalThis.document !== undefined && globalThis.window !== undefined;
const wired = { having: () => [], worldPosition: () => false, camera: () => null, now: () => 0, ray: null };
export function wire(said) {
  Object.assign(wired, said);
  if (said.filed) setFiled(said.filed);
}

let padCount = 0, lastPads = [];
const padsNow = () => {
  if (padCount === 0) return null;
  lastPads = globalThis.navigator.getGamepads();
  padCount = Array.prototype.filter.call(lastPads, Boolean).length;
  return lastPads;
};
const typing = inPage ? makeTyping(() => wired.having("textInput"), fault) : { settle() {}, active: () => false, lands() {}, lifts() {} };
const hand = makeHand({
  size: () => canvas,
  inShell,
  typing: () => typing.active(),
  camera: () => wired.camera(),
  place: (t, out) => wired.worldPosition(t, out),
  ray: (x, y, out) => (wired.ray === null ? false : wired.ray(x, y, out)),
  pads: padsNow,
  coarse: () => globalThis.matchMedia?.("(pointer: coarse)").matches ?? false,
});
const reader = inPage ? makeReader(() => new Set([...wired.having("style"), ...wired.having("text")]), fault) : { settle() {} };
export const { pointers, pointer, keys, pad, picks } = hand;
const travel = makeTravel({ win: globalThis, portals: () => site.portals, away });
export const haptic = inPage ? makeHaptic(() => (hand.padded ? Array.prototype.find.call(lastPads, Boolean) : null), touches) : () => {};

const began = globalThis.performance?.now() ?? 0;
let seconds = 0;
export const page = Object.assign(hand.page, {
  keys: null, said: 0, lowMemory: false, online: false, invited: false, ended: false,
  query: inPage ? queryOf(location.search) : {},
  moment,
  breather(seconds) { breather(seconds); return null; },
  cross: travel.cross,
  back: travel.back,
  used() {},
  counts() {},
  seen: false, sees: false, from: null, ways: [], brought: [],
  went() {}, door: null, beside: null, near: () => null, steps() {}, laid: () => false, wakes() {},
});
Object.defineProperties(page, {
  time: { enumerable: true, get: () => seconds },
  elapsed: { enumerable: true, get: () => ((globalThis.performance?.now() ?? 0) - began) / 1000 },
});

export const game = {
  get id() { return site.id; }, get name() { return site.name; }, get description() { return site.description; },
  get address() { return inPage ? location.origin + location.pathname : ""; },
};
export const navigator = globalThis.navigator;
export const document = globalThis.document ?? { fonts: globalThis.fonts };

export const Worker = makeWorker(fault);

export function createImageBitmap(source, ...more) {
  if (source?.type === "image/svg+xml" && more.length < 2) return source.arrayBuffer().then((held) => bitmapFrom(new Uint8Array(held), more[0]));
  if (source !== canvas) return globalThis.createImageBitmap(source, ...more);
  const how = typeof more[more.length - 1] === "object" ? more[more.length - 1] : {}, { hud, ...rest } = how;
  if (glass.capture) return glass.capture({ hud: hud !== false, ...rest });
  return Promise.reject(new Error("createImageBitmap(canvas): nothing draws the screen yet"));
}

const ofHand = /^(pointer|mouse|touch|key|wheel|click|dblclick|contextmenu|auxclick|beforeinput|input)/;
const wraps = new Map();
export function addEventListener(type, fn, how) {
  if (!inPage) return globalThis.addEventListener(type, fn, how);
  let of = wraps.get(fn);
  if (of === undefined) wraps.set(fn, (of = new Map()));
  let is = of.get(type);
  if (is === undefined) {
    is = (event) => {
      if (ofHand.test(type) && inShell(event)) return undefined;
      try { return typeof fn === "function" ? fn.call(globalThis, event) : fn.handleEvent(event); } catch (error) { fault(error); return undefined; }
    };
    of.set(type, is);
  }
  globalThis.addEventListener(type, is, how);
  return undefined;
}
export function removeEventListener(type, fn, how) {
  if (!inPage) return globalThis.removeEventListener(type, fn, how);
  const is = wraps.get(fn)?.get(type);
  if (is) globalThis.removeEventListener(type, is, how);
  return undefined;
}

const reads = new Map();
export const parses = (name, fn) => { reads.set(name, fn); };
export const parser = (name) => reads.get(name) ?? null;
export const parsed = () => undefined;
export const values = () => false;

const unseen = new Set();
let clock = null;
const wakesUnseen = () => { for (const fn of unseen) { try { fn(); } catch (error) { fault(error); } } };
export function hidden(fn) { unseen.add(fn); if (inPage) seen(); return () => unseen.delete(fn); }
function seen() {
  const away = globalThis.document.visibilityState === "hidden" && unseen.size !== 0;
  if (away && clock === null) {
    const url = URL.createObjectURL(new Blob(["setInterval(() => postMessage(0), 40)"], { type: "text/javascript" }));
    clock = new globalThis.Worker(url);
    URL.revokeObjectURL(url);
    clock.onmessage = wakesUnseen;
  } else if (!away && clock !== null) { clock.terminate(); clock = null; }
}

export function begin(element) {
  if (!inPage) throw new Error("device.begin runs in the page");
  const capture = { capture: true, passive: false }, w = globalThis;
  arrives(w);
  page.ended = endedBefore(w);
  for (const type of ["pointerdown", "pointermove", "pointerup", "pointercancel", "mousedown", "mouseup", "contextmenu", "wheel", "keydown", "keyup"]) w.addEventListener(type, hand.hears[type], capture);
  const presses = () => { wakeSound(); };
  for (const type of ["pointerup", "touchend", "mousedown", "keydown"]) w.addEventListener(type, presses, { capture: true, passive: true });
  w.addEventListener("pointerdown", (event) => { if (!inShell(event)) typing.lands(event); }, true);
  w.addEventListener("pointerup", (event) => { if (!inShell(event)) typing.lifts(event, performance.now()); }, true);
  w.addEventListener("blur", hand.hears.blur);
  for (const type of ["gesturestart", "gesturechange", "dragstart", "selectstart"]) w.addEventListener(type, (event) => { if (!inShell(event) && event.target?.id !== "spawn-typing") event.preventDefault(); }, capture);
  globalThis.document.addEventListener("pointerlockchange", () => hand.hears.pointerlockchange(globalThis.document.pointerLockElement !== null));
  globalThis.document.addEventListener("visibilitychange", () => { const visible = globalThis.document.visibilityState === "visible"; if (!visible) hand.release(true); soundSeen(visible); seen(); });
  w.addEventListener("pageshow", (event) => { if (event.persisted) soundSeen(true); });
  w.addEventListener("gamepadconnected", () => { padCount++; });
  try { padCount = Array.prototype.filter.call(w.navigator.getGamepads?.() ?? [], Boolean).length; } catch { padCount = 0; }
  w.addEventListener("error", (event) => { if (event.error || event.message) { why = event.error ?? event.message; faultOf(event); event.preventDefault(); } });
  w.addEventListener("unhandledrejection", (event) => { fault(event.reason); event.preventDefault(); });
  mountShell(() => hand.release(true));
  mount(element, covers);
}

const MOST_BROKEN = 90;
let shown = false, isOpen = false, broken = 0, isForced = false, looksAt = 0;
const ARRIVING_EVERY_MS = 1000;
const forces = () => { isForced = true; showAnyway(); };
function stillArrives(now) {
  if (now < looksAt) return;
  looksAt = now + ARRIVING_EVERY_MS;
  const drawing = globalThis.__spawnDrawing?.(), count = (drawing?.textures?.left.length ?? 0) + (drawing?.models?.left.length ?? 0);
  loading.arriving?.(count);
  if (count === 0) isForced = false;
}
function reveals(drawing) {
  const left = settles(drawing, wired.now(), fault);
  if (left.length > 0) return loading.holds?.(left, countsOf(drawing, glass.left), globalThis.performance.now(), forces);
  shown = true; holdsPreviews(false); loading.done(); requestAnimationFrame(measure);
}
let why = null;
function broke() {
  if ((broken += 1) !== MOST_BROKEN) return;
  const said = why instanceof Error ? (why.stack?.includes(why.message) ? why.stack : why.name + ": " + why.message + "\n" + (why.stack ?? "")) : String(why ?? "no error was caught");
  globalThis.console.error("the game stops: " + MOST_BROKEN + " frames in a row did not end, the last one by " + said);
  loading.fail("The game has stopped.", reasonOf(why ?? "no error was caught"));
}
function measured(now) {
  if (isOpen && now !== seconds) broke();
  isOpen = true;
  seconds = now;
  if (inPage && (canvas.width === 0 || canvas.height === 0)) measure();
}
export function beat(now) { measured(now); hand.beat(now); }
export function still(now) { measured(now); hand.still(now); }
export const revealed = () => shown;

export function settle(isWhole = true, error = null) {
  isOpen = false;
  if (error !== null) why = error;
  if (broken >= MOST_BROKEN) return false;
  if (isWhole) broken = 0; else broke();
  try { typing.settle(globalThis.performance.now()); } catch (error) { fault(error); }
  try { reader.settle(globalThis.performance.now()); } catch (error) { fault(error); }
  if (!shown) reveals(globalThis.__spawnDrawing?.());
  else if (isForced) stillArrives(globalThis.performance.now());
  return broken < MOST_BROKEN;
}
