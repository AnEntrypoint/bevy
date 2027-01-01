import test from "node:test";
import assert from "node:assert/strict";
import { Amount, bring, Lost, needs } from "./progress.mjs";
import { loading } from "./shell.mjs";
import { setSite, siteUrl } from "./site.mjs";
import { tally } from "./tally.mjs";
import { files } from "./store.mjs";
import { makeWorker } from "./natives.mjs";

const GLUE = "spawn/engine/spawn.js", WASM = "spawn/engine/spawn_bg.wasm";
const LOAD = { engine: { at: WASM, packed: 5e6, whole: 20 }, page: 1e5, code: { [GLUE]: 1e5, "game/a.mjs": 3e5 }, media: { "media/a.webp": 5e5 } };
const pathOf = (url) => /(spawn\/|game\/|media\/).*$/.exec(url)[0];
const bodyOf = (chunks, cutAt = Infinity) => { let at = 0; return new ReadableStream({ async pull(c) { await new Promise((done) => setImmediate(done)); if (at === cutAt) return c.error(new TypeError("network error")); if (at === chunks.length) return c.close(); return c.enqueue(chunks[at++]); } }, { highWaterMark: 0 }); };
const chunks = () => Array.from({ length: 4 }, () => new Uint8Array(5));
const answers = (body = "x", status = 200, tag = "t1") => new Response(body, { status, headers: { etag: tag, "content-type": "application/wasm" } });

function pageOf(t) {
  const seen = [], bars = [], kept = [];
  const make = (tag) => {
    const its = { tag, dataset: {}, children: [], text: "", append(...c) { this.children.push(...c); }, replaceChildren(...c) { this.children = c; }, setAttribute() {}, after(box) { kept.push(box); }, remove() { kept.splice(kept.indexOf(this), 1); } };
    Object.defineProperty(its, "textContent", { get: () => its.text, set: (text) => { its.text = text; seen.push(text); } });
    let value = 0;
    if (tag === "progress") Object.defineProperty(its, "value", { get: () => value, set: (now) => { value = now; bars.push(now); } });
    return its;
  };
  const at = { "spawn-saying": make("p"), "spawn-loading": make("div") };
  globalThis.document = { getElementById: (id) => at[id] ?? null, createElement: make };
  t.after(() => { loading.done(); delete globalThis.document; });
  return { seen, bars, kept, saying: () => at["spawn-saying"].text };
}

function siteOf(more = {}) {
  const asked = [], linked = [], pauses = [], store = new Map(), made = { anew: 0, given: [] };
  const its = {
    fetch: async (url, how = {}) => { const path = pathOf(url); asked.push([path, how.cache ?? "default"]); return (await more.fetch?.(path, how, asked)) ?? answers(path === WASM ? bodyOf(chunks()) : "x"); },
    pause: async (ms) => { pauses.push(ms); }, now: () => 0, every: () => () => {},
    glue: async () => ({ default: async ({ module_or_path: answer }) => { const bytes = await answer.arrayBuffer(); made.given.push(bytes.byteLength); await more.compile?.(made.given.length); } }),
    recall: (name) => store.get(name) ?? null, keep: (name, text) => store.set(name, text),
    link: (url) => { const path = pathOf(url); linked.push(path); return more.link?.(path, linked) ?? Promise.resolve(); },
    media: async (path) => { await its.fetch(siteUrl(path), { priority: "low" }); },
    startsAnew: () => { made.anew += 1; return false; },
    ...more.its,
  };
  return { its, asked, linked, pauses, store, made };
}
const settled = async (until) => { for (let i = 0; i < 500 && !until(); i++) await new Promise((done) => setTimeout(done, 1)); assert.ok(until()); };

test("an amount only grows, never passes the whole and says all only at the end", () => {
  const amount = new Amount(LOAD);
  assert.equal(amount.total, 6e6); assert.equal(amount.line, "0.1 of 6.0 MB");
  amount.streams(WASM, 0.5); assert.equal(amount.got, 2.6e6);
  amount.streams(WASM, 0); assert.equal(amount.got, 2.6e6);
  amount.streams(WASM, 7); assert.equal(amount.got, 5.1e6);
  for (const path of [GLUE, "game/a.mjs", "media/a.webp", "media/a.webp", "game/other.mjs"]) amount.came(path);
  assert.equal(amount.got, 6e6); assert.equal(amount.isWhole, false); assert.equal(amount.line, "5.9 of 6.0 MB"); assert.ok(amount.share < 1);
  amount.came(WASM);
  assert.equal(amount.isWhole, true); assert.equal(amount.line, "6.0 of 6.0 MB"); assert.equal(amount.share, 1);
  assert.equal(new Amount().isWhole, true);
});

test("the page loads until every file is here, then builds; the bar only moves forward", async (t) => {
  const page = pageOf(t), site = siteOf();
  loading.say("Loading the game");
  await bring(LOAD, site.its);
  assert.deepEqual(site.made.given, [20]);
  loading.say("Building the world");
  assert.equal(page.kept.length, 1);
  await settled(() => page.saying() === "Building the world");
  assert.equal(page.kept.length, 1);
  assert.match(page.seen.findLast((text) => / MB$/.test(text)), /^6\.0 of 6\.0 MB$/);
  assert.ok(page.bars.length > 3 && page.bars.every((now, i) => i === 0 || now > page.bars[i - 1]) && page.bars.at(-1) === 1);
  const lines = page.seen.filter((text) => / MB$/.test(text)).map(parseFloat);
  assert.deepEqual(lines, [...lines].sort((a, b) => a - b)); assert.ok(lines.every((now) => now <= 6));
  assert.deepEqual(site.asked.map(([path]) => path), [WASM, "media/a.webp"]);
  assert.equal(site.made.anew, 0);
});

test("what the game says while files come waits for them", async (t) => {
  const page = pageOf(t);
  let opens = null;
  const site = siteOf({ fetch: (path) => (path === "media/a.webp" ? new Promise((done) => { opens = () => done(answers()); }) : null) });
  await bring(LOAD, site.its);
  await settled(() => opens !== null);
  loading.say("Building the world"); loading.say("Opening the room");
  assert.equal(page.saying(), "Loading the game");
  opens();
  await settled(() => page.saying() === "Opening the room");
});

test("an engine that breaks off is asked for again after a pause, and the bar does not go back", async (t) => {
  const page = pageOf(t);
  let turns = 0;
  const site = siteOf({ fetch: (path) => { if (path !== WASM) return null; turns += 1; if (turns === 1) throw new TypeError("Failed to fetch"); if (turns === 2) return answers("", 503); return answers(bodyOf(chunks(), turns === 3 ? 3 : Infinity)); } });
  await bring(LOAD, site.its);
  assert.equal(turns, 4); assert.deepEqual(site.pauses, [1000, 2000, 4000]); assert.deepEqual(site.made.given, [20]);
  await settled(() => page.bars.at(-1) === 1);
  assert.ok(page.bars.every((now, i) => i === 0 || now > page.bars[i - 1]));
});

test("an engine that never comes is given up as lost", async (t) => {
  pageOf(t);
  const site = siteOf({ fetch: (path) => { if (path === WASM) throw new TypeError("Failed to fetch"); return null; } });
  await assert.rejects(bring(LOAD, site.its), Lost);
  assert.equal(site.pauses.length, 6);
});

test("an engine that came whole and does not compile is asked for once more past the cache, one that stops itself is not", async (t) => {
  pageOf(t);
  const bad = siteOf({ compile: () => { throw new WebAssembly.CompileError("bad"); } });
  await assert.rejects(bring(LOAD, bad.its), WebAssembly.CompileError);
  assert.deepEqual(bad.asked.filter(([path]) => path === WASM), [[WASM, "default"], [WASM, "reload"]]); assert.deepEqual(bad.pauses, []);
  const stops = siteOf({ compile: () => { throw new WebAssembly.RuntimeError("unreachable"); } });
  await assert.rejects(bring(LOAD, stops.its), WebAssembly.RuntimeError);
  assert.equal(stops.made.given.length, 1);
});

test("an engine from the cache is handed on untouched, so the browser keeps its compiled code", async (t) => {
  const page = pageOf(t);
  const site = siteOf(), whole = [];
  await bring(LOAD, site.its);
  await settled(() => page.bars.at(-1) === 1);
  const again = siteOf({ fetch: (path, how) => { if (path !== WASM) return null; const answer = answers(bodyOf(chunks())); if (how.cache !== "only-if-cached") { answer.clone = () => { throw new Error("cloned"); }; whole.push(answer); } return answer; } });
  for (const [name, text] of site.store) again.store.set(name, text);
  await bring(LOAD, again.its);
  assert.equal(whole.length, 1); assert.deepEqual(again.made.given, [20]);
  await settled(() => page.bars.at(-1) === 1);
});

test("a script that breaks off is asked for again and taken; one the browser will not ask for twice loads the page anew", async (t) => {
  pageOf(t);
  let fails = 2;
  const mends = siteOf({ link: (path, linked) => (path === "game/a.mjs" && linked.filter((p) => p === path).length === 1 ? Promise.reject(new Error("cut")) : null), fetch: (path) => { if (path === "game/a.mjs" && fails-- > 0) throw new TypeError("Failed to fetch"); return null; } });
  await needs(["game/a.mjs", "game/b.mjs"], mends.its);
  assert.deepEqual(mends.pauses, [1000, 2000]); assert.equal(mends.made.anew, 0);
  const stuck = siteOf({ link: (path) => (path === "game/a.mjs" ? Promise.reject(new Error("cut")) : null) });
  await needs(["game/a.mjs"], stuck.its);
  assert.equal(stuck.made.anew, 1);
  const none = siteOf({ link: () => Promise.reject(new Error("404")), fetch: () => answers("", 404) });
  await needs(["game/a.mjs"], none.its);
  assert.deepEqual([none.made.anew, none.pauses.length], [0, 0]);
  const lost = siteOf({ link: () => Promise.reject(new Error("cut")), fetch: () => { throw new TypeError("Failed to fetch"); } });
  await assert.rejects(needs(["game/a.mjs"], lost.its), Lost);
});

test("a picture that never comes does not hold the page", async (t) => {
  const page = pageOf(t), site = siteOf({ fetch: (path) => { if (path.startsWith("media/")) throw new TypeError("Failed to fetch"); return null; } });
  loading.say("Loading the game");
  await bring(LOAD, site.its);
  await settled(() => page.saying() === "Building the world");
});

test("a site without a table of sizes starts as before", async (t) => {
  const page = pageOf(t);
  await bring(undefined);
  await bring({});
  assert.deepEqual(page.kept, []);
});

test("every byte the reveal waits for is counted: files the store reads grow the whole and fill it", async (t) => {
  const page = pageOf(t), site = siteOf();
  await bring({ page: 100000, code: {}, media: { "media/a.webp": 500000 } }, { ...site.its, media: async () => {} });
  await new Promise((done) => setImmediate(done));
  const full = siteUrl("media/full.webp");
  tally.to(full, 1000000, 4000000, false);
  assert.match(page.seen.findLast((text) => / MB$/.test(text)), /1\.6 of 4\.6 MB/);
  tally.to(full, 4000000, 4000000, true);
  tally.to(full, 10, 4000000, false);
  assert.match(page.seen.findLast((text) => / MB$/.test(text)), /4\.6 of 4\.6 MB/);
  loading.done();
  assert.equal(tally.to, null);
});

test("a picture is asked for at low priority, whole, and its bytes are told as they come", async (t) => {
  setSite({ media: { "cdn/told.bin": "media/told.bin" } });
  t.after(() => setSite({}));
  const asked = [], heard = [];
  t.mock.method(globalThis, "fetch", async (url, how) => { asked.push(how.priority); return new Response(bodyOf(chunks()), { headers: { "content-length": "20" } }); });
  tally.to = (url, got, size, isEnd) => heard.push([pathOf(url), got, size, isEnd]);
  t.after(() => { tally.to = null; });
  assert.equal((await files.bytes("media/told.bin")).length, 20);
  assert.deepEqual(asked, ["low"]);
  assert.deepEqual(heard, [...[5, 10, 15, 20].map((got) => ["media/told.bin", got, 20, false]), ["media/told.bin", 20, 20, true]]);
});

test("what a thread reads is counted on the page", (t) => {
  const native = globalThis.Worker, made = [], heard = [], got = [];
  globalThis.Worker = class extends EventTarget { constructor() { super(); made.push(this); } postMessage() {} terminate() {} };
  t.after(() => { globalThis.Worker = native; tally.to = null; });
  tally.to = (...of) => heard.push(of);
  const Worker = makeWorker(() => {});
  new Worker("a/thread.js").onmessage = (event) => got.push(event.data);
  made[0].dispatchEvent(new MessageEvent("message", { data: { spawnThread: "bytes", of: ["u", 1, 2, false] } }));
  assert.deepEqual([heard, got], [[["u", 1, 2, false]], []]);
});

test("a file only brought ahead that never comes does not stop the page", async (t) => {
  const { losses, clock } = await import("./again.mjs"), told = [], pause = clock.pause;
  clock.pause = async () => {};
  const tell = losses.tell;
  losses.tell = (what) => told.push(what);
  t.after(() => { clock.pause = pause; losses.tell = tell; });
  t.mock.method(globalThis, "fetch", async () => { throw new TypeError("Failed to fetch"); });
  await assert.rejects(files.ahead("media/gone.bin"));
  assert.deepEqual(told, []);
  await assert.rejects(files.bytes("media/gone2.bin"));
  assert.equal(told.length, 1);
});
