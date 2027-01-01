import { site } from "./site.mjs";
import { own, setOwn, isFixed, volumes, touches, canRoll, newLook, heard, saved, RENDER_SCALES } from "./me.mjs";
import { setLevels, isMuted, setMuted } from "./sound.mjs";
import { boardsOf, marksOf } from "./boards.mjs";
import { fault, faults } from "./faults.mjs";
import { losses } from "./again.mjs";
import { tally } from "./tally.mjs";
import { roomNotes } from "../../shell/room-label.mjs";
import { missingNote } from "./faults.mjs";
import { glass, measure } from "./glass.mjs";
import { line, watch } from "./built.mjs";
import { makeMoments, shelfOf } from "./moments.mjs";

export { fault, faults };

const ID = "spawn-shell";
export const inShell = (event) => typeof event.target?.closest === "function" && event.target.closest("#" + ID) !== null;
const el = (tag, set = {}, ...children) => { const e = Object.assign(document.createElement(tag), set); e.append(...children); return e; };
let root = null, button = null, notes = null, panel = null, resting = null, restEnds = 0, config = null, onOpen = () => {};
export const covers = () => [button, resting].filter((part) => part !== null && !part.hidden).map((part) => part.getBoundingClientRect());

export const setBoards = (said) => { config = said; };
const boardsNow = () => boardsOf(config, marksOf(() => localStorage, site.id));
function openBoards() {
  const is = boardsNow();
  if (is === null) return;
  const list = (title, items) => (items.length === 0 ? [] : [el("h2", { textContent: title }), el("ul", {}, ...items)]);
  show("Achievements and scores",
    ...list("Achievements", is.achievements.map((one) => el("li", { className: one.earned ? "earned" : "" }, el("strong", { textContent: one.name }), el("span", { textContent: one.description }), el("em", { textContent: one.earned ? "Earned" : "Not yet" })))),
    ...list("Your best scores", is.boards.map((one) => el("li", {}, el("strong", { textContent: one.name }), el("em", { textContent: one.best ?? "No score yet" })))));
}
const boardsRow = () => (boardsNow() === null ? [] : [{ label: "Achievements and scores", fn: openBoards }]);

function rested() {
  clearTimeout(restEnds);
  if (resting === null || resting.hidden) return;
  resting.hidden = true;
  measure();
}
export function breather(seconds) {
  if (resting === null) return;
  if (!(Number(seconds) > 0)) return rested();
  clearTimeout(restEnds);
  restEnds = setTimeout(rested, Math.min(Number(seconds), 86400) * 1000);
  if (!resting.hidden || button.hidden) return;
  const rows = [...(extras.length > 0 ? extras : [{ label: "Share this game", fn: () => share() }]), ...boardsRow()];
  resting.replaceChildren(...rows.map((x) => el("button", { type: "button", textContent: x.label, onclick: x.fn })));
  resting.hidden = false;
  measure();
}

export function toast(text, seconds = 5) {
  if (notes === null) return;
  const note = el("p", { textContent: text });
  notes.append(note);
  while (notes.children.length > 3) notes.firstChild.remove();
  setTimeout(() => note.remove(), seconds * 1000);
}

const extras = [];
export const menu = { add(label, fn) { const row = { label, fn }; extras.push(row); return () => { const at = extras.indexOf(row); if (at >= 0) extras.splice(at, 1); }; } };

const action = (label, fn) => el("button", { type: "button", textContent: label, onclick: () => { panel.close(); fn(); } });
const row = (label, input) => el("label", {}, el("span", { textContent: label }), input);
function slider(label, value, least, most, step, set) {
  const input = el("input", { type: "range", min: least, max: most, step });
  input.value = value;
  input.oninput = () => set(+input.value);
  return row(label, input);
}
function tick(label, value, set) { const input = el("input", { type: "checkbox", checked: value }); input.onchange = () => set(input.checked); return row(label, input); }

function show(title, ...content) {
  if (document.pointerLockElement) document.exitPointerLock();
  onOpen();
  panel.replaceChildren(el("header", {}, el("h1", { textContent: title }), el("button", { type: "button", textContent: "Close", onclick: () => panel.close() })), ...content);
  if (!panel.open) panel.showModal();
}
let moments = null;
const clips = () => (moments ??= makeMoments({ source: () => glass.element, shelf: shelfOf(() => "spawn-moments:" + site.id) }));
export const moment = (title, before, after) => clips().record(title, before, after);
const fileOf = ({ title, clip }) => new File([clip], (title.replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-|-$/g, "") || "moment") + (clip.type.includes("mp4") ? ".mp4" : ".webm"), { type: clip.type });
async function shares(data) {
  if (!navigator.canShare?.(data)) return false;
  try { await navigator.share(data); return true; } catch (error) { return error.name === "AbortError"; }
}
const urls = [];
function openMoments() {
  for (const url of urls.splice(0)) URL.revokeObjectURL(url);
  const rows = clips().list().reverse().map((kept) => {
    const file = fileOf(kept), url = URL.createObjectURL(file);
    urls.push(url);
    const save = el("a", { href: url, download: file.name, textContent: "Save" });
    const send = navigator.canShare?.({ files: [file] }) ? [action("Share", () => shares({ files: [file], title: kept.title }))] : [];
    return el("figure", {}, el("video", { src: url, controls: true, playsInline: true, preload: "metadata" }), el("figcaption", {}, el("span", { textContent: kept.title }), save, ...send));
  });
  show("Moments", ...rows);
}

export function openMenu() {
  const rows = [action("Settings", openSettings), ...boardsRow().map((x) => action(x.label, x.fn)), ...(clips().list().length > 0 ? [action("Moments", openMoments)] : []), ...extras.map((x) => action(x.label, x.fn)), action("Share this game", () => share())];
  if (document.documentElement.requestFullscreen) rows.push(action(document.fullscreenElement ? "Leave full screen" : "Full screen", fullscreen));
  const said = el("p", { className: "spawn-built" });
  line(said);
  show(site.name || "Menu", el("nav", {}, ...rows), ...[missingNote(), ...roomNotes()].filter(Boolean).map((textContent) => el("p", { className: "spawn-built", textContent })), said);
}

const GREETS_MS = 6000, SHOWS_MS = 3000, NEAR_PX = 120;
let fades = null;
const isHeld = () => button.matches?.(":hover, :focus-visible") === true;
function fade() {
  if (button === null) return;
  clearTimeout(fades);
  if (isHeld()) return wakes();
  button.dataset.faded = "1";
}
function wakes(ms = SHOWS_MS) {
  if (button === null) return;
  clearTimeout(fades);
  delete button.dataset.faded;
  fades = setTimeout(fade, ms);
  fades.unref?.();
}
const isNear = (event) => event.clientX > globalThis.innerWidth - NEAR_PX && event.clientY < NEAR_PX;
function hides() {
  const page = globalThis.document, looks = (event) => { if (!page.pointerLockElement && isNear(event)) wakes(); };
  for (const type of ["pointermove", "pointerdown"]) globalThis.addEventListener(type, looks, { capture: true, passive: true });
  globalThis.addEventListener("keydown", (event) => { if (event.key === "Tab" || event.key === "Escape") wakes(); }, true);
  page.addEventListener("pointerlockchange", () => { if (page.pointerLockElement) { button.blur?.(); button.dataset.faded = "1"; } else wakes(GREETS_MS); });
  button.addEventListener("focus", () => wakes());
}
export function fullscreen() { (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen({ navigationUI: "hide" })).catch(() => toast("The browser did not allow full screen.")); }

export async function openSettings() {
  const v = volumes(), name = el("input", { type: "text", maxLength: 24, value: own.name, autocomplete: "off", spellcheck: false });
  name.onchange = () => { setOwn({ name: name.value }); name.value = own.name; };
  const face = el("img", { alt: "", width: 72, height: 72 });
  const draws = () => own.picture(144).then((b) => { URL.revokeObjectURL(face.src); face.src = URL.createObjectURL(new Blob([b], { type: "image/webp" })); }, () => {});
  draws();
  const player = el("section", {}, face, row("Name", name)), rows = [];
  const level = (key, slot, label) => slider(label, v[slot], 0, 1, 0.05, (to) => { setOwn({ [key]: to }); setLevels(volumes()); });
  rows.push(tick("Mute", isMuted(), setMuted), level("volume", "all", "Volume"), level("music", "music", "Music"), level("voice", "voice", "Voices"));
  if (!isFixed("lookSensitivity")) rows.push(slider("Look speed", own.lookSensitivity, 0.2, 3, 0.05, (to) => setOwn({ lookSensitivity: to })));
  if (!isFixed("fov")) {
    const choice = el("select"), degrees = [0, 50, 60, 70, 80, 90, 100];
    for (const d of degrees) choice.append(new Option(d === 0 ? "As the game has it" : d + "°", d));
    choice.value = degrees.find((d) => Math.abs((d * Math.PI) / 180 - own.fov) < 0.01) ?? 0;
    choice.onchange = () => setOwn({ fov: (+choice.value * Math.PI) / 180 });
    rows.push(row("Field of view", choice));
  }
  if (!isFixed("renderScale")) { const choice = el("select"); for (const s of RENDER_SCALES) choice.append(new Option(s === 1 ? "Full" : Math.round(s * 100) + "%", s)); choice.value = own.renderScale; choice.onchange = () => setOwn({ renderScale: +choice.value }); rows.push(row("Render resolution", choice)); }
  if (!isFixed("invertY")) rows.push(tick("Invert up and down", own.invertY, (is) => setOwn({ invertY: is })));
  if (!isFixed("reduceMotion")) rows.push(tick("Reduce motion", own.reduceMotion, (is) => setOwn({ reduceMotion: is })));
  if (!isFixed("reduceFlashing") && !isFixed("flashing")) rows.push(tick("Reduce flashes", own.reduceFlashing, (is) => setOwn({ reduceFlashing: is })));
  if (typeof navigator.vibrate === "function") rows.push(tick("Vibration", touches(), (is) => setOwn({ haptics: is })));
  show("Settings", player, ...rows, ...(saved ? [] : [el("p", { textContent: "This browser keeps nothing for this page, so these last until you leave." })]));
  if ((await canRoll()) !== null && player.isConnected) player.append(el("button", { type: "button", textContent: "New look", onclick: async () => { await newLook(); draws(); } }));
}

export async function share(title = "") {
  const kept = title ? moments?.find(title) : undefined;
  if (kept && await shares({ files: [fileOf(kept)], title: kept.title, text: location.href })) return;
  const url = location.href, data = { title: site.name, text: title || undefined, url };
  if (navigator.share && matchMedia("(pointer: coarse)").matches) { try { await navigator.share(data); return; } catch (error) { if (error.name === "AbortError") return; } }
  try { await navigator.clipboard.writeText(url); toast("The link is copied."); } catch { toast("Copy the address of this page to share the game."); }
}

export const away = () => toast("This copy of the game runs without Spawn, so that is not here.");
export const opens = new Map([
  ["spawn:settings", openSettings],
  ["spawn:avatar", async () => { if (await newLook()) toast("You have a new look."); else openSettings(); }],
  ["spawn:share", (rest) => share(rest)],
  ["spawn:game", openMenu],
]);
export function open(name, ...more) {
  name = String(name);
  if (/^https:\/\//i.test(name)) { globalThis.open?.(name, "_blank", "noopener,noreferrer"); return null; }
  if (!name.startsWith("spawn:")) throw new Error('open("' + name + '"): it opens an https address or a page of Spawn');
  const [head, ...rest] = name.split("/"), fn = opens.get(head);
  if (typeof document === "undefined") return null;
  if (fn === undefined) away(); else fn(decodeURIComponent(rest.join("/")), ...more);
  return null;
}

function goSlowly() {
  const url = new URL(location.href);
  url.searchParams.set("software", "1");
  location.assign(url.href);
}

const LOADING = "Loading the game", BUILDING = "Building the world";
const STALL_MS = 90000, NAMED = 8;
const SLOW_AFTER_MS = 45000, SLOW_LEFT_MS = 60000, PACE_OVER_MS = 30000;
const about = (bytes) => (bytes < 1e6 ? 1 : Math.round(bytes / 1e6)) + " MB";
const minutes = (ms) => { const n = Math.max(1, Math.round(ms / 60000)); return n + (n === 1 ? " minute" : " minutes"); };
let amount = null, marks = [], heldFrom = 0, slow = null, arriving = null;
function paces(now) {
  if (amount === null || !(amount.total > 0)) return null;
  const got = amount.got;
  if (heldFrom === 0) heldFrom = now;
  marks.push([now, got]);
  while (marks.length > 2 && now - marks[1][0] >= PACE_OVER_MS) marks.shift();
  const [then, had] = marks[0];
  if (now - heldFrom < SLOW_AFTER_MS || got <= had) return null;
  const left = amount.total - got, wait = left / ((got - had) / (now - then));
  return wait < SLOW_LEFT_MS ? null : "Loading is slow on this connection: about " + about(left) + " are left, roughly " + minutes(wait) + ". You can wait, or show the unfinished game now and let the rest arrive while you play.";
}
let coming = null, saying = LOADING, counting = null, stuck = null, moved = "", movedAt = 0, came = "";
const says = (text) => { const at = document.getElementById("spawn-saying"); if (at && at.textContent !== text) at.textContent = text; };
export const loading = {
  say(text) { saying = text; if (coming === null || coming.isWhole) says(text); },
  comes(is) {
    const { isWhole, share, line } = amount = is;
    came = line;
    if (coming === null) {
      const at = document.getElementById("spawn-saying");
      if (!at || isWhole) return;
      const bar = el("progress", { max: 1, value: 0 }), words = el("span");
      bar.setAttribute("aria-label", LOADING);
      coming = { bar, words, box: el("div", { id: "spawn-coming" }, bar, words) };
      at.after(coming.box);
    }
    coming.isWhole = isWhole;
    says(!isWhole ? LOADING : saying === LOADING ? BUILDING : saying);
    if (share > coming.bar.value) coming.bar.value = share;
    if (coming.words.textContent !== line) coming.words.textContent = line;
  },
  holds(left, counts, now, anyway) {
    const at = globalThis.document?.getElementById("spawn-saying");
    if (!at) return;
    if (coming === null) says("Preparing the game");
    if (counting === null) { counting = el("p", { id: "spawn-counts" }); counting.setAttribute("role", "status"); (coming?.box ?? at).after(counting); }
    if (counting.textContent !== counts) counting.textContent = counts;
    const behind = stuck === null ? paces(now) : null;
    if (behind === null) { slow?.remove(); slow = null; }
    else if (slow === null) {
      slow = el("div", { id: "spawn-slow" }, el("p", { textContent: behind }), el("button", { type: "button", textContent: "Show the unfinished game", onclick: anyway }));
      slow.setAttribute("role", "status");
      counting.after(slow);
    } else if (slow.children[0].textContent !== behind) slow.children[0].textContent = behind;
    const mark = came + " " + left.join();
    if (mark !== moved) { moved = mark; movedAt = now; stuck?.remove(); stuck = null; return; }
    if (stuck !== null || now - movedAt < STALL_MS) return;
    slow?.remove(); slow = null;
    const more = left.length > NAMED ? " and " + (left.length - NAMED) + " more" : "";
    stuck = el("div", { id: "spawn-stuck" }, el("p", { textContent: "Loading has not moved for " + STALL_MS / 1000 + " seconds. Still waiting for: " + left.slice(0, NAMED).join(", ") + more + "." }), el("button", { type: "button", textContent: "Try again", onclick: () => location.reload() }), el("button", { type: "button", textContent: "Show the unfinished game", onclick: anyway }));
    stuck.setAttribute("role", "alert");
    counting.after(stuck);
  },
  arriving(count) {
    if (count === 0) { arriving?.remove(); arriving = null; return; }
    if (root === null) return;
    if (arriving === null) { arriving = el("p", { id: "spawn-arriving" }); arriving.setAttribute("role", "status"); root.append(arriving); }
    const text = "Still loading: " + count + (count === 1 ? " picture or model" : " pictures and models");
    if (arriving.textContent !== text) arriving.textContent = text;
  },
  done() { tally.to = null; coming = counting = stuck = slow = amount = null; marks = []; heldFrom = 0; const at = document.getElementById("spawn-loading"); if (!at || at.dataset.done || at.dataset.failed) return; at.dataset.done = "1"; setTimeout(() => at.remove(), 400); if (button) { button.hidden = false; wakes(GREETS_MS); } },
  fail(title, text = "", way = "") {
    const at = document.getElementById("spawn-loading") ?? document.body.appendChild(el("div", { id: "spawn-loading" }));
    if (at.dataset.failed) return;
    delete at.dataset.done;
    at.dataset.failed = "1";
    at.replaceChildren(el("div", { role: "alert" }, el("h1", { textContent: title }), ...(text ? [el("p", { textContent: text })] : []), el("button", { type: "button", textContent: "Try again", onclick: () => location.reload() }), ...(way === "software" ? [el("button", { type: "button", textContent: "Go on slowly", onclick: goSlowly })] : [])));
  },
};

let toldLost = false;
export function lostPart() {
  const at = document.getElementById("spawn-loading");
  if (at && !at.dataset.done) return loading.fail("The game did not load: check the connection.");
  if (root === null || toldLost) return;
  toldLost = true;
  const note = el("div", { id: "spawn-lost" }, el("p", { textContent: "A part of the game did not load: check the connection." }), el("button", { type: "button", textContent: "Try again", onclick: () => location.reload() }));
  note.setAttribute("role", "alert");
  root.append(note);
}

export function mountShell(opened) {
  losses.tell = lostPart;
  onOpen = opened;
  watch(() => !glass.making && !document.querySelector("#spawn-loading:not([data-done])"));
  root = document.getElementById(ID) ?? document.body.appendChild(el("div", { id: ID }));
  button = el("button", { type: "button", id: "spawn-menu", hidden: true, onclick: openMenu });
  button.setAttribute("aria-label", "Menu");
  button.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><path d="M5 7h14M5 12h14M5 17h14" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>';
  notes = el("div", { id: "spawn-notes" });
  notes.setAttribute("role", "status");
  panel = el("dialog", { id: "spawn-panel" });
  resting = el("div", { id: "spawn-rest", hidden: true });
  panel.addEventListener("click", (event) => { if (event.target === panel) panel.close(); });
  root.append(button, resting, notes, panel);
  if (typeof globalThis.addEventListener === "function" && typeof globalThis.document.addEventListener === "function") hides();
  setLevels(volumes());
  clips();
  heard(() => setLevels(volumes()));
}
