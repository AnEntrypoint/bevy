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

const ABREAST = 8, FULL_ABREAST = 2, WHOLE_IN_MEMORY = 248 * 1024 * 1024;
const waiting = [], fulls = [], lates = [], orders = new Map(), flying = new Map(), LATE_AFTER_MS = 3000;
let running = 0, fullsRunning = 0, count = 0, lull = null, isLatePulling = false;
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
  while (waiting.length === 0 && fullsRunning < FULL_ABREAST && fulls.length !== 0) {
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
function picksFile(accept) {
  if (typeof document === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    if (accept) input.accept = Array.isArray(accept) ? accept.join(",") : String(accept);
    input.style.display = "none";
    const end = (is, why) => { input.remove(); files.open.why = why; resolve(is); };
    input.addEventListener("cancel", () => end(null, "no file was chosen"));
    input.addEventListener("change", async () => {
      const file = input.files[0];
      if (!file) return end(null, "no file was chosen");
      try { end({ name: file.name, size: file.size, slice: (a, b) => file.slice(a, b), bytes: file.size > WHOLE_IN_MEMORY ? null : new Uint8Array(await file.arrayBuffer()) }, undefined); }
      catch { end(null, "the file could not be read"); }
    });
    document.body.append(input);
    if (navigator.userActivation && !navigator.userActivation.isActive) return end(null, "a file is asked for at a press");
    input.click();
  });
}
let filed = () => false;
export const setFiled = (fn) => { filed = fn; };
function whereOf(path) {
  const whole = placeOf(path), cut = whole.missing ? /^(.+)\.(\d+)_(\d+)$/.exec(whole.name) : null, of = cut === null ? null : placeOf(cut[1]);
  if (of === null || of.missing) return { ...whole, range: null };
  return { ...of, url: of.url + "#" + cut[2] + "_" + cut[3], range: [Number(cut[2]), Number(cut[3])] };
}
async function brings(place, order, list) {
  const { name, query, missing } = place;
  if (missing) return null;
  const form = query === "" ? null : formOf(query), ask = asks(place, order, list), is = await ask;
  if (is === null) return null;
  if (form !== null) return formed(name, is, form);
  if (ask.shared !== true) return is;
  return is.total === undefined ? is.slice() : Object.assign(is.slice(), { total: is.total });
}
const isBeside = (name) => { for (let cut = name.lastIndexOf("."); cut > 0; cut = name.lastIndexOf(".", cut - 1)) if (inSite(name.slice(0, cut))) return true; return false; };
export const files = {
  async bytes(path, saved, failed, far) {
    const place = whereOf(path), asked = failed ? null : asker();
    if (typeof far === "number" && !place.missing && !orders.has(place.url)) orders.set(place.url, far);
    let is = null;
    try { is = await brings(place); } catch (error) { if (failed) { failed(error); return null; } throw error; }
    if (is === null && failed) failed(new Error(path + ": no such file in this game"));
    else if (is === null && place.range === null && !isBeside(place.name)) missing(place.name, asked);
    return is;
  },
  full: async (path, order = 0) => brings(whereOf(path), order),
  late: async (path, order = 0) => brings(whereOf(path), order, lates),
  isLate,
  preview: previewOf,
  nears(path, order = -1) {
    const { url, missing } = whereOf(path), at = inLane(url);
    if (at >= 0) fulls[at].order = order; else if (!missing) orders.set(url, order);
  },
  url: mediaUrl,
  has: (thing) => filed(thing),
  open: picksFile,
  upload: async () => { files.upload.why = "this copy of the game runs without Spawn's servers"; return null; },
  list: async () => Object.keys(site.media),
  source: async () => [],
  save: async () => { throw refuse("files.save"); },
  ask: async () => null,
  drawn: async () => null,
  from: () => null,
  kind: () => null,
  made: () => null,
  inSite,
};
