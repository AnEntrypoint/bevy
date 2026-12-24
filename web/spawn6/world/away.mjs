import { ROW } from "./value.mjs";

const AWAY = "service_unavailable";
const failed = (what) => ({ ok: false, error: { message: `${what} is a service of Spawn and not on this site`, code: AWAY, retriable: false, attempts: 1 }, durationMs: 0 });
const refuse = (what) => { const { error } = failed(what); return Promise.reject(Object.assign(new Error(error.message), { code: AWAY, retriable: false })); };

export class Services {
  constructor(world) {
    this.world = world;
    this.jobs = new Map();
    this.trades = new Map();
    this.texts = new Map();
    this.told = new Set();
  }

  once(key, text) {
    if (this.told.has(key)) return;
    this.told.add(key);
    console.warn(text);
  }

  job(ctx, kind, args, done, more) {
    const id = this.world.newId(), result = failed(kind);
    this.once(`job ${kind}`, `${kind} needs Spawn's servers; the game is told that it is unavailable`);
    this.jobs.set(id, result);
    if (this.jobs.size > 200) this.jobs.delete(this.jobs.keys().next().value);
    if (typeof done === "function") this.world.life.later(ctx, () => done(result));
    else if (typeof done === "string") this.world.life.later(ctx, () => this.world.life.call(ctx.mount, done, result, more));
    return id;
  }

  awaitJob(id) { return Promise.resolve(this.jobs.get(typeof id === "string" ? id : id?.id) ?? failed("this job")); }

  sql() {
    const ask = () => refuse("the game's database");
    return Object.assign((strings, ...values) => ask(strings, values), { size: ask, backup: ask, restore: ask });
  }

  purchase(buyer, item) {
    this.once("purchase", "purchases need Spawn; nothing was bought");
    return this.world.newId();
  }

  presence(ids) {
    const rooms = this.world.ports.rooms;
    return Promise.resolve(ids.map((one) => {
      const userId = typeof one === "string" ? one : one?.userId, here = this.world.playerRows(null).some((row) => row.account?.userId === userId);
      return { userId, world: here ? this.world.site.id ?? null : undefined, room: here ? rooms?.id ?? null : undefined };
    }));
  }

  trade(ctx, mine, other) {
    const world = this.world, row = world.row(typeof mine === "string" ? mine : mine?.id), no = (refused, message) => ({ offered: false, refused, message });
    if (other === null) { this.trades.delete(row?.id); return no("withdrawn", "the offer is withdrawn"); }
    const theirs = world.row(typeof other.for === "string" ? other.for : other.for?.id), partner = world.row(typeof other.with === "string" ? other.with : other.with?.id);
    if (!partner || !theirs) return no("unknown-target", "that player or thing is not here");
    if (partner === ctx.row) return no("same-party", "a trade needs two players");
    const holds = (who, what) => { for (let p = what; p; p = p.parent) if (p === who) return true; return false; };
    if (!row || !holds(ctx.row, row)) return no("not-mine", "you do not hold that thing");
    if (!holds(partner, theirs)) return no("not-held", "they do not hold that thing");
    const back = this.trades.get(theirs.id);
    if (back && back.for === row.id && back.with === ctx.row.id) {
      this.trades.delete(theirs.id);
      world.putParent(row, partner);
      world.putParent(theirs, ctx.row);
    } else this.trades.set(row.id, { with: partner.id, for: theirs.id });
    return { offered: true, id: world.newId(), give: row.id, with: partner.id, for: theirs.id };
  }

  files() {
    const { site } = this.world, texts = this.texts;
    return {
      read: (path) => {
        if (texts.has(path)) return texts.get(path);
        if (!(site.files ?? []).includes(path)) return null;
        const address = site.fileUrl?.(path);
        if (!address || typeof XMLHttpRequest === "undefined") throw new Error(`ctx.files.read(${path}): the converter did not see this file named, so it was not brought ahead`);
        this.once(`file ${path}`, `ctx.files.read(${path}): this file was not brought ahead of the first tick, the page waits for it`);
        const ask = new XMLHttpRequest();
        ask.open("GET", address, false);
        ask.send();
        texts.set(path, ask.status === 200 ? ask.responseText : null);
        return texts.get(path);
      },
      write: (path, text) => { this.once("write", "ctx.files.write keeps its text only until the page closes"); texts.set(path, String(text)); },
      delete: (path) => { texts.set(path, null); },
    };
  }

  async bring() {
    const { site } = this.world;
    if (site.read) await Promise.all((site.reads ?? []).map(async (path) => this.texts.set(path, await site.read(path))));
  }
}

export const idOf = (thing) => (typeof thing === "string" ? thing : thing?.[ROW]?.id ?? thing?.id ?? null);
