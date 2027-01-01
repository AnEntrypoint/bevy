import { facesHere } from "./natives.mjs";
import { unfinished } from "./whole.mjs";

export const glass = { element: null, drawn: false, making: false, laid: 0, holding: false, opened: false, share: 0, capture: null };

const counters = new Set();
let painted = false;
const sameRow = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);
let safeArea = [0, 0, 0, 0], cutouts = [], covers = null, probe = null, width = 0, height = 0;
const cursor = { get cursor() { return glass.element?.style.cursor ?? "default"; }, set cursor(to) { if (glass.element && glass.element.style.cursor !== to) glass.element.style.cursor = to; } };

export const canvas = {
  get width() { return width; },
  get height() { return height; },
  get clientWidth() { return width; },
  get clientHeight() { return height; },
  get safeArea() { return safeArea; },
  get cutouts() { return cutouts; },
  get drawn() { return glass.drawn; },
  get making() { return glass.making; },
  get laid() { return glass.laid; },
  get holding() { return glass.holding; },
  get opened() { return glass.opened || painted; },
  get share() { return glass.share; },
  get painted() { return painted; },
  faces: facesHere,
  heir: undefined,
  antialias: false,
  style: cursor,
  getContext(kind) { throw new Error('canvas.getContext("' + kind + '"): the screen is drawn by things, boxes and gpu passes. Paint an OffscreenCanvas and show it as a texture'); },
  requestPointerLock(options) {
    if (!glass.element?.requestPointerLock) return Promise.reject(Object.assign(new Error("this device has no pointer lock"), { name: "NotSupportedError" }));
    return glass.element.requestPointerLock(options);
  },
  pending(count) { counters.add(count); return () => counters.delete(count); },
};

export function pendings(whole, at, waits, faulted) {
  let sum = 0;
  for (const count of counters) {
    try { sum += Number(count(whole, at, waits)) || 0; } catch (error) { counters.delete(count); faulted?.(error); }
  }
  return sum;
}

export function measure() {
  const element = glass.element;
  if (!element) return;
  width = element.clientWidth; height = element.clientHeight;
  const view = globalThis.visualViewport, inset = probe ? getComputedStyle(probe) : null;
  const px = (name) => (inset ? parseFloat(inset[name]) || 0 : 0);
  const left = px("paddingLeft"), top = px("paddingTop"), right = px("paddingRight");
  let bottom = height - px("paddingBottom");
  if (view && view.scale < 1.01) bottom = Math.min(bottom, view.offsetTop + view.height);
  const now = [left, top, Math.max(0, width - left - right), Math.max(0, bottom - top)];
  if (!sameRow(now, safeArea)) safeArea = now;
  const rail = (covers?.() ?? []).filter((r) => r.width > 0).map((r) => [r.x, r.y, r.width, r.height]);
  const camera = [[0, 0, width, top], [0, 0, left, height], [width - right, 0, right, height]].filter((r) => r[2] > 0 && r[3] > 0);
  const over = [...rail, ...camera];
  if (over.length !== cutouts.length || over.some((r, i) => !sameRow(r, cutouts[i]))) cutouts = over;
}

export function mount(element, coveredBy) {
  glass.element = element; covers = coveredBy;
  probe = document.createElement("div");
  probe.setAttribute("aria-hidden", "true");
  probe.style.cssText = "position:fixed;visibility:hidden;pointer-events:none;width:0;height:0;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)";
  document.body.append(probe);
  new ResizeObserver(measure).observe(element);
  for (const type of ["resize", "orientationchange"]) globalThis.addEventListener(type, measure);
  globalThis.visualViewport?.addEventListener("resize", measure);
  globalThis.visualViewport?.addEventListener("scroll", measure);
  measure();
}

export const showAnyway = () => { painted = true; };

const GAME_STILL_PREPARING_MS = 20000;
let onlyTheGameSince = 0, gameCounted = 0;

export function settles(drawing, worldNow, faulted, now = performance.now()) {
  if (painted) return [];
  const mine = glass.drawn ? unfinished(drawing, glass.making, glass.left, 0) : ["the first picture", ...unfinished(drawing, false, 0, 0)];
  const theirs = glass.drawn ? pendings(false, worldNow, undefined, faulted) : 0;
  if (mine.length > 0 || theirs !== gameCounted || onlyTheGameSince === 0) { onlyTheGameSince = now; gameCounted = theirs; }
  const left = theirs > 0 ? unfinished(null, false, 0, theirs) : [];
  if (mine.length === 0 && (theirs === 0 || now - onlyTheGameSince >= GAME_STILL_PREPARING_MS)) { painted = true; return []; }
  return [...mine, ...left];
}
