import { Desk } from "./desk.mjs";
import { Jobs } from "./jobs.mjs";
import { ROW } from "./value.mjs";

export class Services {
  constructor(world) {
    this.world = world;
    this.desk = new Desk(world);
    this.jobs = new Jobs(world, (key, text) => this.once(key, text));
    this.trades = new Map();
    this.texts = new Map();
    this.told = new Set();
  }

  once(key, text) {
    if (this.told.has(key)) return;
    this.told.add(key);
    console.warn(text);
  }

  job(ctx, kind, args, done, more) { return this.jobs.start(ctx, kind, args, done, more); }
  awaitJob(id) { return this.jobs.result(typeof id === "string" ? id : id?.id); }
  sql() { return this.desk.tag(); }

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
    const world = this.world, row = world.find(mine), no = (refused, message) => ({ offered: false, refused, message });
    if (other === null) { this.trades.delete(row?.id); return no("withdrawn", "the offer is withdrawn"); }
    const theirs = world.find(other.for), partner = world.find(other.with);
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
