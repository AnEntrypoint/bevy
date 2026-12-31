import { site, siteUrl } from "./site.mjs";
import { again } from "./again.mjs";

const SLOT = "spawn-player";
const hexes = () => Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, "0")).join("");
const first = ["Amber", "Brisk", "Calm", "Clever", "Copper", "Dusty", "Gentle", "Jolly", "Lucky", "Mossy", "Nimble", "Quiet", "Rusty", "Silver", "Sunny", "Swift"];
const second = ["Badger", "Crane", "Falcon", "Finch", "Fox", "Hare", "Heron", "Lynx", "Marten", "Otter", "Owl", "Raven", "Robin", "Seal", "Stag", "Wren"];
const nameOf = (id) => first[parseInt(id.slice(0, 2), 16) & 15] + " " + second[parseInt(id.slice(2, 4), 16) & 15];
const NAME_LONGEST = 24;

let kept = {}, id = null;
const hearers = new Set();
const still = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)");
function read() { try { const said = JSON.parse(localStorage.getItem(SLOT) ?? "{}"); return said && typeof said === "object" ? said : {}; } catch { return {}; } }
const saves = (text) => { try { localStorage.setItem(SLOT, text); return true; } catch { return false; } };
export let saved = true;
function keep(change) {
  kept = { ...read(), ...change };
  saved = saves(JSON.stringify(kept));
  for (const fn of hearers) fn(own);
}
kept = read();
still?.addEventListener?.("change", () => { for (const fn of hearers) fn(own); });
globalThis.addEventListener?.("storage", (event) => { if (event.key === SLOT) { kept = read(); for (const fn of hearers) fn(own); } });
export const heard = (fn) => {
  hearers.add(fn);
  if (seeded !== "") queueMicrotask(() => { if (hearers.has(fn)) fn(own); });
  return () => hearers.delete(fn);
};

const starts = { lookSensitivity: 1, invertY: false, fov: 0, renderScale: 1 };
export const RENDER_SCALES = [1, 0.83, 0.67, 0.5];
export const isFixed = (name) => (site.settings.fixed ?? []).includes(name);
function setting(name) {
  if (!isFixed(name) && kept[name] !== undefined) return kept[name];
  if (name === "reduceMotion") return site.settings.reduceMotion ?? still?.matches ?? false;
  if (name === "reduceFlashing") return site.settings.flashing === "less";
  return site.settings[name] ?? starts[name];
}
export const own = {
  get id() { if (id === null) { id = /^[0-9a-f]{16}$/.test(kept.id) ? kept.id : hexes(); if (kept.id !== id) keep({ id }); } return id; },
  begin(said) { if (!/^[0-9a-f]{16}$/.test(said)) throw new Error("device/me.mjs: an id is 16 hex digits"); if (id !== said) { id = said; for (const fn of hearers) fn(own); } },
  get name() { return kept.name || nameOf(own.id); },
  guest: true,
  get person() {
    if (kept.person) return kept.person;
    arrived();
    return seeded || "{}";
  },
  get lookSensitivity() { return setting("lookSensitivity"); },
  get invertY() { return setting("invertY"); },
  get fov() { return setting("fov"); },
  get renderScale() { const said = +setting("renderScale"); return said >= RENDER_SCALES.at(-1) && said < 1 ? said : 1; },
  get reduceMotion() { return setting("reduceMotion"); },
  get reduceFlashing() { return setting("reduceFlashing"); },
  god: false, builds: false, mods: false,
  picture: (w) => pictureOf(kept.person || own.id, w),
  figure: () => figureOf(kept.person || own.id),
};
for (const key of ["id", "begin"]) Object.defineProperty(own, key, { enumerable: false });
export function setOwn(change) {
  if (change.name !== undefined) change = { ...change, name: String(change.name).replace(/[\p{C}]/gu, "").trim().slice(0, NAME_LONGEST) };
  keep(change);
}
export const volumes = () => ({ all: kept.volume ?? 1, music: kept.music ?? 1, voice: kept.voice ?? 1 });
export const touches = () => kept.haptics ?? true;

let dice = null;
export const canRoll = () => (dice ??= again(() => avatars.load()).then((m) => (typeof m.roll === "function" ? m.roll : null), () => null));
export async function newLook() {
  const roll = await canRoll();
  if (roll === null) return false;
  setOwn({ person: JSON.stringify(roll(crypto.getRandomValues(new Uint32Array(1))[0])) });
  return true;
}

const hash = (text) => { let h = 2166136261; for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619); return h >>> 0; };
function looks(text) {
  let h = hash(text) || 1;
  const next = () => { h ^= h << 13; h >>>= 0; h ^= h >>> 17; h ^= h << 5; h >>>= 0; return h / 4294967296; };
  const skin = ["#f3d0b4", "#e3b08c", "#c98d66", "#a06a47", "#754a30", "#4f3222"][Math.floor(next() * 6)], hair = ["#1d1a19", "#3b2a20", "#6b4528", "#a8743a", "#d8b469", "#8c8f96", "#7a2f22"][Math.floor(next() * 7)];
  const hue = Math.floor(next() * 360);
  return { skin, hair, shirt: "hsl(" + hue + " 52% 48%)", legs: "hsl(" + ((hue + 150) % 360) + " 22% 30%)", back: "hsl(" + ((hue + 200) % 360) + " 38% 82%)", long: next() > 0.5, wide: 0.92 + next() * 0.16 };
}
const ID = /^[0-9a-f]{16}$/;
export const avatars = { load: () => (site.person === false ? Promise.resolve({}) : import(siteUrl("game/world/avatar/dice.js"))) };
let seeded = "", seededFor = null, seeding = Promise.resolve();
const rolls = () => Promise.resolve().then(avatars.load).then((m) => (typeof m.roll === "function" ? m.roll : null)).catch(() => null);
const personOf = (roll, of) => JSON.stringify(roll(hash(of)));
export function arrived() {
  const of = own.id;
  if (seededFor !== of) {
    seededFor = of;
    seeded = "";
    seeding = rolls().then((roll) => {
      if (roll === null || seededFor !== of) return;
      seeded = personOf(roll, of);
      for (const fn of hearers) fn(own);
    }).catch(() => {});
  }
  return seeding;
}
async function drawnFrom(text) {
  if (!ID.test(text)) return text;
  const roll = await rolls();
  return roll === null ? text : personOf(roll, text);
}

const TONE = /^#[0-9a-f]{6}$/i, LONG = /long|braid|shoulder|tail|waist|locs/i;
function toned(plain, text) {
  let person;
  try { person = JSON.parse(text); } catch { return plain; }
  if (!TONE.test(person?.skin?.tone)) return plain;
  const worn = Array.isArray(person.wear) ? person.wear : [], tone = (value, else_) => (TONE.test(value) ? value : else_);
  return {
    ...plain, skin: person.skin.tone, hair: tone(person.hair?.tone, plain.hair), long: LONG.test(person.hair?.like ?? ""),
    shirt: tone(worn.findLast((one) => one?.kind === "top")?.tone, plain.shirt), legs: tone(worn.find((one) => one?.kind === "legs")?.tone, plain.legs),
    wide: Math.min(1.15, Math.max(0.85, Number(person.body?.wide) || 1)),
  };
}
const made = new Map();
const stored = (key, make) => {
  if (!made.has(key)) { if (made.size > 64) made.delete(made.keys().next().value); made.set(key, make()); }
  return made.get(key).then((b) => b.slice());
};
const bytes = async (sheet) => new Uint8Array(await (await sheet.convertToBlob({ type: "image/webp", quality: 0.9 })).arrayBuffer());
export function pictureOf(text, wide = 128) {
  wide = Math.max(16, Math.min(1024, Math.round(wide)));
  return stored("p" + wide + text, async () => {
    const from = await drawnFrom(text), l = toned(looks(from), from), sheet = new OffscreenCanvas(wide, wide), c = sheet.getContext("2d");
    c.scale(wide / 100, wide / 100);
    const disc = (x, y, rx, ry, color) => { c.fillStyle = color; c.beginPath(); c.ellipse(x, y, rx, ry, 0, 0, 7); c.fill(); };
    c.fillStyle = l.back; c.fillRect(0, 0, 100, 100);
    if (l.long) disc(50, 54, 27, 31, l.hair);
    disc(50, 104, 37 * l.wide, 33, l.shirt);
    c.fillStyle = l.skin; c.fillRect(43, 62, 14, 15);
    disc(50, 47, 20 * l.wide, 23, l.skin);
    c.fillStyle = l.hair; c.beginPath(); c.ellipse(50, 41, 22 * l.wide, 21, 0, Math.PI, 0); c.quadraticCurveTo(62, 32, 50, 33); c.quadraticCurveTo(34, 33, 28, 41); c.fill();
    disc(42, 49, 2.3, 2.9, "#22201f"); disc(58, 49, 2.3, 2.9, "#22201f");
    c.strokeStyle = "#22201f"; c.lineWidth = 1.8; c.lineCap = "round"; c.beginPath(); c.arc(50, 54, 6, 0.4, Math.PI - 0.4); c.stroke();
    return bytes(sheet);
  });
}
export const FIGURE_FRAMES = 23;
export function figureOf(text) {
  return stored("f" + text, async () => {
    const from = await drawnFrom(text), l = toned(looks(from), from), W = 48, H = 72, sheet = new OffscreenCanvas(W * FIGURE_FRAMES, H), c = sheet.getContext("2d");
    c.lineCap = "round"; c.lineJoin = "round";
    for (let f = 0; f < FIGURE_FRAMES; f++) {
      const walks = f >= 7, side = f === 0 || (f >= 3 && f <= 6) ? 0 : f === 1 || (f >= 7 && f <= 14) ? -1 : 1, phase = walks ? ((f - 7) % 8) / 8 * 2 * Math.PI : 0, swing = walks ? Math.sin(phase) : 0, bob = walks ? Math.abs(Math.cos(phase)) * 1.5 : 0;
      c.save(); c.beginPath(); c.rect(f * W, 0, W, H); c.clip(); c.translate(f * W + W / 2, 1 - bob);
      const limb = (x0, y0, x1, y1, w, color) => { c.strokeStyle = color; c.lineWidth = w; c.beginPath(); c.moveTo(x0, y0); c.lineTo(x1, y1); c.stroke(); };
      const spread = side === 0 ? 4 : 1.2, step = side * swing * 9;
      limb(-spread, 44, -spread - step, 67, 6, l.legs); limb(spread, 44, spread + step, 67, 6, l.legs);
      const arm = side === 0 ? 9 : 2, lift = f >= 3 && f <= 6 ? [-14, -18, -14, -10][f - 3] : 0;
      limb(-arm, 28, -arm - 2 + step * 0.8, 43, 4.5, l.skin);
      limb(0, 28, 0, 42, side === 0 ? 15 : 11, l.shirt);
      if (lift) limb(arm, 28, arm + 7, 28 + lift, 4.5, l.skin); else limb(arm, 28, arm + 2 - step * 0.8, 43, 4.5, l.skin);
      const disc = (x, y, rx, ry, color) => { c.fillStyle = color; c.beginPath(); c.ellipse(x, y, rx, ry, 0, 0, 7); c.fill(); };
      disc(-side, 11, 9.4, 10, l.hair); if (l.long) disc(-side * 3, 17, 8.6, 9, l.hair);
      disc(side * 1.6, 13.5, 7.6, 8.2, l.skin);
      if (side === 0) { disc(-3, 13.5, 1.1, 1.5, "#22201f"); disc(3, 13.5, 1.1, 1.5, "#22201f"); } else disc(side * 5.4, 13.5, 1.1, 1.5, "#22201f");
      c.restore();
    }
    return bytes(sheet);
  });
}
