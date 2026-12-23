import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { layBrowser } from "./browser.mjs";

const TICK_MS = 1000 / 60, DELAY_MS = 40, PAGE = /[?&]page=(\w+)/;
const flying = [], rooms = new Map(), held = new Map();
let clock = 0, code = null, table = null;

registerHooks({
  resolve(name, context, next) {
    const page = PAGE.exec(context.parentURL ?? "")?.[1], found = next(name, context);
    return page === undefined || !found.url.startsWith("file:") ? found : { ...found, url: found.url.split("?")[0] + "?page=" + page };
  },
  load(url, context, next) {
    if (!PAGE.test(url)) return next(url, context);
    const path = new URL(url.split("?")[0]);
    if (!held.has(path.href)) held.set(path.href, readFileSync(path, "utf8"));
    return { format: "module", source: held.get(path.href), shortCircuit: true };
  },
});

class Wire {
  constructor(room) {
    Object.assign(this, { ids: new Map(), others: new Map(), changes: [], inbox: [] });
    const here = rooms.get(room) ?? [];
    for (const other of here) { this.changes.push([this.idOf(other), true]); other.changes.push([other.idOf(this), true]); }
    rooms.set(room, [...here, this]);
  }
  idOf(other) {
    if (!this.ids.has(other)) { this.ids.set(other, this.ids.size + 1); this.others.set(this.ids.size, other); }
    return this.ids.get(other);
  }
  sendTo(peer, bytes) {
    const to = this.others.get(peer), copy = bytes.slice();
    flying.push({ at: clock + DELAY_MS, lands: () => to.inbox.push([to.idOf(this), copy]) });
    return true;
  }
  sendUnreliable(peer, bytes) { return this.sendTo(peer, bytes); }
  takeChanges() { return this.changes.splice(0); }
  drain() { return this.inbox.splice(0); }
  leave() {}
}

const storage = () => { const kept = new Map(); return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, String(value)), removeItem: (key) => kept.delete(key) }; };

export async function open(name, { site, engine, room = null }) {
  layBrowser();
  const from = (path, dir = site) => import(pathToFileURL(join(dir, path)).href + "?page=" + name);
  const glue = await from("spawn.js", engine);
  code ??= new WebAssembly.Module(readFileSync(join(engine, "spawn_bg.wasm")));
  const made = glue.initSync({ module: code });
  const [start, world, memory, runs, index, players, authority] = await Promise.all(["core/start", "core/world", "core/memory", "core/run", "net/index", "net/players", "net/authority"].map((path) => from("spawn/" + path + ".mjs")));
  table ??= await import("../../../core/pages.mjs");
  const page = { name, start, world, memory, run: runs.run, authority, faults: [], net: null };
  const browser = { local: storage(), database: null, href: "https://game.test/" + (room ? "?room=" + room : ""), go() {}, again() {}, clock: () => clock, claim: null, wire: async ({ room: its }) => new Wire(its) };
  const create = async (raw, more) => {
    page.net = await index.createNet(raw, { game: "test", build: "b", browser, viewer: () => null, emit: world.emit, ...more });
    return Object.assign(Object.create(page.net), { runs: authority.runs, get self() { return players.me; } });
  };
  const device = { fault: (error, where) => page.faults.push(where + ": " + (error?.stack ?? error)), beat() {}, settle() {}, parses() {} };
  table.seat(memory);
  await start.lay((await from("game/world.mjs")).default, { device, engine: { ...glue, memory: made.memory }, draw: null, net: { create } });
  table.share();
  await start.fill();
  page.from = (path) => from("game/world/" + path);
  const site0 = runs.site("asks.js", 1, 0);
  page.all = (...names) => [...world.havingAt(site0, ...names)];
  page.named = (key) => page.all("at").find((thing) => memory.keyOf(memory.rowOf(thing)) === key);
  page.owns = (thing) => authority.hasAuthority(thing);
  return page;
}

export async function pass(pages, seconds, each = null) {
  for (const until = clock + seconds * 1000; clock < until;) {
    clock += TICK_MS;
    for (let k = 0; k < flying.length;) if (flying[k].at <= clock) flying.splice(k, 1)[0].lands(); else k += 1;
    for (const page of pages) page.start.frame(clock);
    await new Promise((done) => { setImmediate(done); });
    each?.();
  }
}
