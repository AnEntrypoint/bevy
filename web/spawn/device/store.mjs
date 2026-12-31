import { PAUSES, clock, losses } from "./again.mjs";
import { site, mediaUrl, placeOf, previewOf, isLate, inSite } from "./site.mjs";
import { formOf, formed } from "./forms.mjs";
import { asker, missing } from "./faults.mjs";
import { brings as bringsWhole } from "./lasting.mjs";

const memory = new Map();
let opening = null;
function database() {
  return (opening ??= new Promise((resolve) => {
    if (typeof indexedDB === "undefined") return resolve(null);
    try {
      const ask = indexedDB.open("spawn-device:" + site.id, 1);
      ask.onupgradeneeded = () => ask.result.createObjectStore("kept");
      ask.onsuccess = () => { ask.result.onversionchange = () => { ask.result.close(); opening = null; }; resolve(ask.result); };
      ask.onerror = ask.onblocked = () => resolve(null);
    } catch { resolve(null); }
  }));
}
const bytesOf = (value) => {
  if (typeof value === "string") return new TextEncoder().encode(value);
  if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength).slice();
  if (value instanceof ArrayBuffer) return new Uint8Array(value).slice();
  throw new Error("storage.write: a value is bytes: a typed array, an ArrayBuffer or a text");
};
async function kept(mode, act) {
  const base = await database();
  if (base === null) return { away: true };
  return new Promise((resolve) => {
    try {
      const deal = base.transaction("kept", mode), ask = act(deal.objectStore("kept"));
      deal.oncomplete = () => resolve({ value: ask.result });
      deal.onerror = deal.onabort = () => resolve({ away: true });
    } catch { opening = null; resolve({ away: true }); }
  });
}
export const storage = {
  async read(name) {
    name = String(name);
    if (memory.has(name)) return memory.get(name).slice();
    const { value } = await kept("readonly", (s) => s.get(name));
    return value === undefined ? undefined : new Uint8Array(value);
  },
  async write(name, value) {
    name = String(name);
    const bytes = bytesOf(value), told = await kept("readwrite", (s) => s.put(bytes, name));
    if (told.away) memory.set(name, bytes); else memory.delete(name);
  },
};

const ABREAST = 8, FULL_ABREAST = 2, WHOLE_IN_MEMORY = 248 * 1024 * 1024, FULLS_HELD_MOST_MS = 45000;
const waiting = [], fulls = [], lates = [], orders = new Map(), flying = new Map(), LATE_AFTER_MS = 3000;
let running = 0, fullsRunning = 0, count = 0, lull = null, isLatePulling = false, areFullsHeld = globalThis.document !== undefined, holds = null;
export function frees() {
  if (!areFullsHeld) return;
  areFullsHeld = false;
  clearTimeout(holds);
  next();
}
const isIdle = () => running === 0 && fullsRunning === 0 && waiting.length === 0 && fulls.length === 0 && !isLatePulling;
function pullsLate() {
  if (!isIdle()) { clearTimeout(lull); lull = null; return; }
  if (lull !== null || lates.length === 0) return;
  lull = setTimeout(() => {
    lull = null;
    if (!isIdle() || lates.length === 0) return;
    const job = takes(lates, fullOrderOf);
    isLatePulling = true;
    fetches(job).then(job.done, job.fails).finally(() => { isLatePulling = false; next(); });
  }, LATE_AFTER_MS);
}
const orderOf = (job) => orders.get(job.url) ?? 0, fullOrderOf = (job) => job.order;
function takes(list, orderIn) {
  let best = 0;
  for (let i = 1; i < list.length; i++) { const d = orderIn(list[i]) - orderIn(list[best]); if (d < 0 || (d === 0 && list[i].n < list[best].n)) best = i; }
  return list.splice(best, 1)[0];
}
function next() {
  while (running < ABREAST && waiting.length !== 0) {
    const job = takes(waiting, orderOf);
    running++;
    fetches(job).then(job.done, job.fails).finally(() => { running--; orders.delete(job.url); next(); });
  }
  if (areFullsHeld && holds === null && fulls.length !== 0) holds = setTimeout(frees, FULLS_HELD_MOST_MS);
  while (!areFullsHeld && waiting.length === 0 && fullsRunning < FULL_ABREAST && fulls.length !== 0) {
    const job = takes(fulls, fullOrderOf);
    fullsRunning++;
    fetches(job).then(job.done, job.fails).finally(() => { fullsRunning--; next(); });
  }
  pullsLate();
}
function ranged(answer, bytes, [low, high]) {
  if (answer.status === 206) return Object.assign(bytes, { total: Number(/\/(\d+)$/.exec(answer.headers.get("content-range") ?? "")?.[1] ?? NaN) });
  return Object.assign(low === 0 ? bytes : bytes.slice(low, high + 1), { total: bytes.length });
}
async function fetches({ url, path, range }) {
  let last = null;
  for (let turn = 0; turn <= PAUSES.length; turn++) {
    if (turn !== 0) await clock.pause(PAUSES[turn - 1]);
    try {
      const { answer, bytes } = await bringsWhole(url, range === null ? undefined : { headers: { range: "bytes=" + range[0] + "-" + range[1] } });
      if (answer.status === 404 || answer.status === 410 || answer.status === 204 || answer.status === 416) return null;
      if (answer.ok && range !== null) return ranged(answer, bytes, range);
      if (answer.ok) return bytes;
      last = new Error(path + ": the site answered " + answer.status);
    } catch (error) { last = error; }
  }
  losses.tell(path);
  throw last;
}
const inLane = (url) => fulls.findIndex((job) => job.url === url);
function asks({ url, name: path, range }, order, list = order === undefined ? waiting : fulls) {
  const had = flying.get(url);
  if (had) {
    had.shared = true;
    const at = inLane(url), behind = lates.findIndex((job) => job.url === url);
    if (behind >= 0 && list !== lates) { list.push({ ...lates.splice(behind, 1)[0], order }); next(); }
    else if (at >= 0 && order === undefined) { waiting.push(...fulls.splice(at, 1)); next(); }
    else if (at >= 0 && list === fulls) fulls[at].order = Math.min(fulls[at].order, order);
    return had;
  }
  const is = new Promise((done, fails) => { list.push({ url, path, range, done, fails, order, n: count++ }); });
  flying.set(url, is);
  const over = () => flying.delete(url);
  is.then(over, over);
  next();
  return is;
}

const refuse = (what) => { const error = new Error(what + ": this copy of the game runs without Spawn's servers"); error.refused = error.message; return error; };
function chooses(accept) {
  if (typeof document === "undefined") return Promise.resolve({ why: "a file is chosen on the page" });
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    if (accept) input.accept = Array.isArray(accept) ? accept.join(",") : String(accept);
    input.style.display = "none";
    const end = (is) => { input.remove(); resolve(is); };
    input.addEventListener("cancel", () => end({ why: "no file was chosen" }));
    input.addEventListener("change", () => end(input.files[0] ? { file: input.files[0] } : { why: "no file was chosen" }));
    document.body.append(input);
    if (navigator.userActivation && !navigator.userActivation.isActive) return end({ why: "a file is asked for at a press" });
    input.click();
  });
}
async function picksFile(accept) {
  const { file, why } = await chooses(accept);
  files.open.why = why;
  if (!file) return null;
  try { return { name: file.name, size: file.size, slice: (a, b) => file.slice(a, b), bytes: file.size > WHOLE_IN_MEMORY ? null : new Uint8Array(await file.arrayBuffer()) }; }
  catch { files.open.why = "the file could not be read"; return null; }
}
let filed = () => false;
export const setFiled = (fn) => { filed = fn; };
function whereOf(path) {
  if (UPLOAD.test(path)) { lays(path); if (!inSite(path)) return { name: String(path), url: "", query: "", range: null, missing: true }; }
  const whole = placeOf(path), cut = whole.missing ? /^(.+)\.(\d+)_(\d+)$/.exec(whole.name) : null, of = cut === null ? null : placeOf(cut[1]);
  if (of === null || of.missing) return { ...whole, range: null };
  return { ...of, url: of.url + "#" + cut[2] + "_" + cut[3], range: [Number(cut[2]), Number(cut[3])] };
}
async function brings(place, order, list) {
  const { name, query, missing } = place;
  if (missing) return null;
  if (restoring === null) restores();
  const form = query === "" ? null : formOf(query), ask = asks(place, order, list), is = await ask;
  if (is === null) return null;
  if (form !== null) return formed(name, is, form);
  if (ask.shared !== true) return is;
  return is.total === undefined ? is.slice() : Object.assign(is.slice(), { total: is.total });
}
const isBeside = (name) => { for (let cut = name.lastIndexOf("."); cut > 0; cut = name.lastIndexOf(".", cut - 1)) if (inSite(name.slice(0, cut))) return true; return false; };
const UPLOAD = /^uploads\/[0-9a-f]{16}\.[a-z0-9]{1,8}$/, UPLOAD_MOST = 64 * 1024 * 1024;
const PICKS = { picture: "image/*", video: "video/*", sound: "audio/*" };
const uploaded = new Map();
let restoring = null, dropWaits = null;
function lays(path) {
  const blob = uploaded.get(path);
  if (blob !== undefined && !inSite(path)) site.media[path] = URL.createObjectURL(blob);
}
function restores() {
  return (restoring ??= (async () => {
    const { value: keys = [] } = await kept("readonly", (s) => s.getAllKeys());
    for (const key of keys) {
      if (!Array.isArray(key) || key[0] !== "upload") continue;
      const { value } = await kept("readonly", (s) => s.get(key));
      if (value !== undefined) { uploaded.set(key[1], value); lays(key[1]); }
    }
  })());
}
const extensionOf = (file) => (/\.([a-z0-9]{1,8})$/i.exec(file.name ?? "")?.[1] ?? /\/(?:x-)?([a-z0-9]{1,8})/i.exec(file.type ?? "")?.[1] ?? "bin").toLowerCase();
async function keepsUpload(file) {
  const bytes = await file.arrayBuffer(), digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  const path = "uploads/" + Array.from(digest.subarray(0, 8), (b) => b.toString(16).padStart(2, "0")).join("") + "." + extensionOf(file);
  const blob = new Blob([bytes], { type: file.type });
  await restores();
  uploaded.set(path, blob);
  lays(path);
  await kept("readwrite", (s) => s.put(blob, ["upload", path]));
  return path;
}
async function pastes() {
  if (typeof navigator === "undefined" || typeof navigator.clipboard?.read !== "function") return { why: "this browser does not let a page read what was copied" };
  try {
    for (const item of await navigator.clipboard.read()) {
      const type = item.types.find((t) => /^(image|video|audio)\//.test(t));
      if (type !== undefined) return { file: await item.getType(type) };
    }
    return { why: "nothing copied is a picture, a video or a sound" };
  } catch { return { why: "the browser did not allow reading what was copied; paste at a press" }; }
}
function drops() {
  if (typeof globalThis.addEventListener !== "function") return Promise.resolve({ why: "nothing can be dropped here" });
  dropWaits?.({ why: "another drop was asked for" });
  return new Promise((resolve) => {
    const over = (event) => event.preventDefault();
    const dropped = (event) => {
      event.preventDefault();
      const file = event.dataTransfer?.files?.[0];
      ends(file && /^(image|video|audio)\//.test(file.type) ? { file } : { why: "what was dropped is not a picture, a video or a sound" });
    };
    const ends = (is) => { dropWaits = null; globalThis.removeEventListener("dragover", over); globalThis.removeEventListener("drop", dropped); resolve(is); };
    dropWaits = ends;
    globalThis.addEventListener("dragover", over);
    globalThis.addEventListener("drop", dropped);
  });
}
async function uploads(kind = "picture") {
  const failed = (why) => { files.upload.why = why; return null; };
  if (kind === "model") return failed("only a builder of this game uploads a model");
  if (kind !== "paste" && kind !== "drop" && !Object.hasOwn(PICKS, kind)) return failed("files.upload takes \"video\", \"sound\", \"paste\", \"drop\" or nothing, for a picture");
  const { file, why } = await (kind === "paste" ? pastes() : kind === "drop" ? drops() : chooses(PICKS[kind]));
  if (!file) return failed(why);
  if (Object.hasOwn(PICKS, kind) && file.type && !file.type.startsWith(PICKS[kind].slice(0, -1))) return failed("that file is not a " + kind);
  if (file.size > UPLOAD_MOST) return failed("that file is over " + UPLOAD_MOST / 1024 / 1024 + " MB");
  try {
    const path = await keepsUpload(file);
    files.upload.why = undefined;
    return path;
  } catch { return failed("the file could not be read"); }
}
async function lists(folder) {
  await restores();
  for (const path of uploaded.keys()) lays(path);
  const inside = String(folder ?? "").replace(/^(\.?\/)+/, "").replace(/^\.$|\/+$/g, "");
  return Object.keys(site.media).filter((path) => inside === "" || path.startsWith(inside + "/"));
}

export const files = {
  async bytes(path, saved, failed, far) {
    if (UPLOAD.test(path)) await restores();
    const place = whereOf(path), asked = failed ? null : asker();
    if (typeof far === "number" && !place.missing && !orders.has(place.url)) orders.set(place.url, far);
    let is = null;
    try { is = await brings(place); } catch (error) { if (failed) { failed(error); return null; } throw error; }
    if (is === null && failed) failed(new Error(path + ": no such file in this game"));
    else if (is === null && place.range === null && !isBeside(place.name) && !UPLOAD.test(place.name)) missing(place.name, asked);
    return is;
  },
  full: async (path, order = 0) => { if (UPLOAD.test(path)) await restores(); return brings(whereOf(path), order); },
  late: async (path, order = 0) => { if (UPLOAD.test(path)) await restores(); return brings(whereOf(path), order, lates); },
  isLate,
  preview: previewOf,
  nears(path, order = -1) {
    const { url, missing } = whereOf(path), at = inLane(url);
    if (at >= 0) fulls[at].order = order; else if (!missing) orders.set(url, order);
  },
  url: (path) => { if (UPLOAD.test(path)) lays(path); return mediaUrl(path); },
  has: (thing) => filed(thing),
  open: picksFile,
  upload: uploads,
  list: lists,
  source: async () => [],
  save: async () => { throw refuse("files.save"); },
  ask: async () => null,
  drawn: async () => null,
  from: () => null,
  kind: () => null,
  made: () => null,
  inSite,
};
