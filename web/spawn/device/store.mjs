import { site, mediaUrl, placeOf, inSite } from "./site.mjs";
import { formOf, formed } from "./forms.mjs";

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

const ABREAST = 8, TRIES = 3, WHOLE_IN_MEMORY = 248 * 1024 * 1024;
const waiting = [], orders = new Map(), flying = new Map();
let running = 0, count = 0;
const orderOf = (path) => orders.get(path) ?? 0;
function next() {
  while (running < ABREAST && waiting.length !== 0) {
    let best = 0;
    for (let i = 1; i < waiting.length; i++) { const d = orderOf(waiting[i].path) - orderOf(waiting[best].path); if (d < 0 || (d === 0 && waiting[i].n < waiting[best].n)) best = i; }
    const [job] = waiting.splice(best, 1);
    running++;
    fetches(job.path).then(job.done, job.fails).finally(() => { running--; orders.delete(job.path); next(); });
  }
}
async function fetches(path) {
  let last = null;
  for (let turn = 0; turn < TRIES; turn++) {
    if (turn !== 0) await new Promise((r) => setTimeout(r, 400 * turn * turn));
    try {
      const answer = await fetch(mediaUrl(path));
      if (answer.status === 404 || answer.status === 410 || answer.status === 204) return null;
      if (answer.ok) return new Uint8Array(await answer.arrayBuffer());
      last = new Error(path + ": the site answered " + answer.status);
    } catch (error) { last = error; }
  }
  throw last;
}
function asks(path) {
  const had = flying.get(path);
  if (had) { had.shared = true; return had; }
  const is = new Promise((done, fails) => { waiting.push({ path, done, fails, n: count++ }); });
  flying.set(path, is);
  const over = () => flying.delete(path);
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
export const files = {
  async bytes(path, saved, failed, far) {
    const { name, query, missing } = placeOf(path), form = query === "" ? null : formOf(query);
    if (typeof far === "number" && !missing && !orders.has(name)) orders.set(name, far);
    let is = null, shared = false;
    try {
      if (!missing) { const ask = asks(name); is = await ask; shared = ask.shared === true; }
      if (is !== null && form !== null) return await formed(name, is, form);
    } catch (error) { if (failed) { failed(error); return null; } throw error; }
    if (is === null) { failed?.(new Error(path + ": no such file in this game")); return null; }
    return shared ? is.slice() : is;
  },
  nears(path, order = -1) { const { name, missing } = placeOf(path); if (!missing) orders.set(name, order); },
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
