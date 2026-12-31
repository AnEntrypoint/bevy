import { siteUrl } from "./site.mjs";
import { loading } from "./shell.mjs";
import { asks } from "./lasting.mjs";
import { PAUSES } from "./again.mjs";
import { unpacks, forgets } from "./parcel.mjs";

const STALLED_MS = 45000, LOOK_MS = 5000, TENTH = 1e5, ABREAST = 4, AGAIN_AFTER_MS = 60000;
const GLUE = "spawn/engine/spawn.js", AGAIN = "spawn-again", HELD = "spawn-held:";

export class Lost extends Error {}

export class Amount {
  constructor({ engine = null, page = 0, code = {}, media = {} } = {}) {
    this.owed = new Map([...Object.entries(code), ...Object.entries(media)]);
    if (engine !== null) this.owed.set(engine.at, engine.packed);
    this.here = page;
    this.total = page;
    for (const size of this.owed.values()) this.total += size;
    this.part = 0;
    this.most = 0;
  }
  came(path) {
    const size = this.owed.get(path);
    if (size === undefined) return false;
    this.owed.delete(path);
    this.here += size;
    return true;
  }
  streams(path, share) { this.part = Math.max(0, Math.min(1, share)) * (this.owed.get(path) ?? 0); }
  ends(path) { this.part = 0; return this.came(path); }
  get isWhole() { return this.owed.size === 0; }
  get got() { return (this.most = Math.max(this.most, Math.min(this.total, this.here + this.part))); }
  get share() { return this.isWhole ? 1 : Math.min(0.99, this.got / Math.max(1, this.total)); }
  get line() {
    const all = Math.max(1, Math.round(this.total / TENTH)), now = this.isWhole ? all : Math.min(all - 1, Math.floor(this.got / TENTH));
    return (now / 10).toFixed(1) + " of " + (all / 10).toFixed(1) + " MB";
  }
}

const quietly = (work) => { try { return work(); } catch { return null; } };
export const browser = {
  fetch: (url, how) => globalThis.fetch(url, how),
  pause: (ms) => new Promise((done) => setTimeout(done, ms)),
  now: () => performance.now(),
  every: (ms, run) => { const timer = setInterval(run, ms); return () => clearInterval(timer); },
  glue: () => import("../engine/spawn.js"),
  unpacks,
  forgets,
  recall: (name) => quietly(() => localStorage.getItem(name)),
  keep: (name, text) => quietly(() => localStorage.setItem(name, text)),
  link(url) {
    const link = document.createElement("link");
    if (!link.relList.supports("modulepreload")) return null;
    return new Promise((done, fails) => {
      Object.assign(link, { rel: "modulepreload", href: url, onload: () => { link.remove(); done(); }, onerror: () => { link.remove(); fails(new Error(url + " did not come")); } });
      document.head.append(link);
    });
  },
  startsAnew() {
    const last = quietly(() => Number(sessionStorage.getItem(AGAIN))), now = Date.now();
    if (last === null || now - last < AGAIN_AFTER_MS) return false;
    if (quietly(() => { sessionStorage.setItem(AGAIN, String(now)); return true; }) === null) return false;
    location.reload();
    return true;
  },
};

const isRefusal = (status) => status >= 400 && status < 500 && status !== 408 && status !== 429;
async function brings(url, its, how) {
  for (let turn = 0; ; turn++) {
    try {
      const answer = await its.fetch(url, how);
      if (isRefusal(answer.status)) return false;
      if (!answer.ok) throw new Error("the site answered " + answer.status);
      await answer.body?.pipeTo(new WritableStream());
      return true;
    } catch (error) {
      if (turn === PAUSES.length) throw new Lost(url + ": " + (error?.message ?? error));
      await its.pause(PAUSES[turn]);
    }
  }
}

async function comes(path, its) {
  const url = siteUrl(path), link = its.link(url);
  if (link === null) { await brings(url, its); return true; }
  try { await link; return true; } catch { if (!(await brings(url, its))) return true; }
  try { await its.link(url); return true; } catch { return false; }
}

const never = () => new Promise(() => {});
export async function needs(paths, its = browser, came = () => {}) {
  const whole = await Promise.all(paths.map(async (path) => { const isHere = await comes(path, its); came(path); return isHere; }));
  if (whole.includes(false) && its.startsAnew()) await never();
}

const tagOf = (answer) => answer.headers.get("etag") ?? answer.headers.get("last-modified");
async function heldTag(url, its) {
  if (its.recall(HELD + new URL(url).pathname) === null) return null;
  try {
    const answer = await its.fetch(url, { cache: "only-if-cached", mode: "same-origin" });
    await answer.body?.cancel();
    return answer.ok ? tagOf(answer) : null;
  } catch { return null; }
}

async function bringEngine({ at, whole }, glueComes, amount, show, its) {
  const url = siteUrl(at);
  let movedAt = its.now(), moved = -1;
  const ask = async (cache) => {
    const stop = new AbortController(), held = cache === "reload" ? null : await heldTag(url, its), answer = await its.fetch(url, { cache, signal: stop.signal });
    if (!answer.ok) { await answer.body?.cancel(); throw new Error("the site answered " + answer.status); }
    const tag = tagOf(answer);
    if (answer.body === null || (tag !== null && tag === held)) { amount.ends(at); show(); return { answer, isWhole: Promise.resolve(true) }; }
    const reader = answer.clone().body.getReader();
    movedAt = its.now();
    const rest = its.every(LOOK_MS, () => {
      if (amount.got !== moved) { moved = amount.got; movedAt = its.now(); } else if (its.now() - movedAt > STALLED_MS) stop.abort();
    });
    const reads = async () => {
      let read = 0;
      try {
        for (let next = await reader.read(); !next.done; next = await reader.read()) { read += next.value.byteLength; movedAt = its.now(); amount.streams(at, read / whole); show(); }
      } catch { return false; } finally { rest(); }
      amount.ends(at);
      show();
      if (tag !== null) its.keep(HELD + new URL(url).pathname, tag);
      return true;
    };
    return { answer, isWhole: reads() };
  };
  let coming = ask("default"), isRefused = false;
  coming.catch(() => {});
  await glueComes;
  const glue = await its.glue();
  for (let turn = 0; ; turn++) {
    let isWhole = false, fault = null;
    try {
      const come = await coming;
      try { await glue.default({ module_or_path: come.answer }); return; } catch (error) { fault = error; isWhole = await come.isWhole; }
    } catch (error) { fault = error; }
    if (fault instanceof WebAssembly.RuntimeError || (isWhole && isRefused)) throw fault;
    if (!isWhole && turn >= PAUSES.length) throw new Lost(at + ": " + (fault?.message ?? fault));
    if (isWhole) isRefused = true; else await its.pause(PAUSES[turn]);
    coming = ask(isWhole ? "reload" : "default");
    coming.catch(() => {});
  }
}

async function bringMedia(paths, amount, show, its) {
  const waiting = [...paths], kept = { ...its, fetch: (url, how) => asks(url, how, its.fetch) };
  await Promise.all(Array.from({ length: ABREAST }, async () => {
    for (let path = waiting.shift(); path !== undefined; path = waiting.shift()) {
      try { await brings(siteUrl(path), kept, { priority: "low" }); } catch (error) { if (!(error instanceof Lost)) throw error; }
      amount.came(path);
      show();
    }
  }));
}

export async function bring(load, its = browser) {
  if (!load) return;
  const parts = load.pack?.parts ?? [], show = () => loading.comes(amount), code = Object.keys(load.code ?? {}), late = [];
  let amount = new Amount(parts.length ? { page: load.page, code: Object.fromEntries(parts.map((part) => [part.at, part.packed])), media: load.media } : load);
  const came = (path) => { amount.came(path); show(); };
  show();
  if (parts.length === 0) await its.forgets?.();
  else if (await its.unpacks?.(load.pack, (at, share) => { if (share === true) amount.ends(at); else amount.streams(at, share); show(); })) for (const part of parts) came(part.at);
  else amount = new Amount(load);
  const glue = code.includes(GLUE) ? needs([GLUE], its, came) : Promise.resolve();
  const modules = needs(code.filter((path) => path !== GLUE), its, came);
  if (load.engine) late.push(bringEngine(load.engine, glue, amount, show, its));
  await Promise.all([glue, modules, ...late]);
  bringMedia(Object.keys(load.media ?? {}), amount, show, its);
}
