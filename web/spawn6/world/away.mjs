import { Desk } from "./desk.mjs";
import { Jobs } from "./jobs.mjs";
import { MARKS, Marks } from "./marks.mjs";
import { Social } from "./social.mjs";
import { ROW } from "./value.mjs";

const holds = (who, what) => { for (let p = what; p; p = p.parent) if (p === who) return true; return false; };

export class Services {
  constructor(world) {
    this.world = world;
    this.desk = new Desk(world);
    this.jobs = new Jobs(world, (key, text) => this.once(key, text));
    this.social = new Social(world, (key, text) => this.once(key, text));
    this.marks = new Marks(world, this.social, (key, text) => this.once(key, text));
    this.texts = new Map();
    this.told = new Set();
  }

  once(key, text) {
    if (this.told.has(key)) return;
    this.told.add(key);
    console.warn(text);
  }

  acted(event) {
    const { world } = this, { replay } = world;
    if (MARKS.has(event.name)) { this.marks.take(event); return; }
    if (!this.marks.isMine({ ...event, sourceId: undefined })) return;
    if (event.name === "replay") replay.replay(event.payload);
    else if (event.name === "slowMo") replay.slow(event.payload);
    else if (event.name === "zoomTo") world.rig.zoomTo(event.payload);
    else world.rig.hold(event.payload.duration);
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
    const { world } = this, row = world.find(mine), no = (refused, message) => ({ offered: false, refused, message });
    if (other === null) { if (row?.data.state?.__trade) world.setPath(row, "state.__trade", undefined); return no("withdrawn", "the offer is withdrawn"); }
    const theirs = world.find(other.for), partner = world.find(other.with);
    if (!partner || !theirs) return no("unknown-target", "that player or thing is not here");
    if (partner === ctx.row) return no("same-party", "a trade needs two players");
    if (!row || !holds(ctx.row, row)) return no("not-mine", "you do not hold that thing");
    if (!holds(partner, theirs)) return no("not-held", "they do not hold that thing");
    const by = ctx.row.kind === "player" ? ctx.row : world.playerRows(null).find((one) => holds(one, ctx.row)) ?? ctx.row;
    world.setPath(row, "state.__trade", { by: by.id, to: partner.id, for: theirs.id, verdict: "offered" });
    return { offered: true, id: world.newId(), give: row.id, with: partner.id, for: theirs.id };
  }

  traded(row) {
    const { world } = this, mark = row.data.state?.__trade;
    if (!mark || !(world.ports.rooms?.isHost ?? true)) return;
    const theirs = world.row(mark.for), back = theirs?.data.state?.__trade, giver = world.row(mark.by), taker = world.row(mark.to);
    if (!back || back.for !== row.id || back.by !== mark.to || back.to !== mark.by || !holds(giver, row) || !holds(taker, theirs)) return;
    world.setPath(row, "state.__trade", undefined);
    world.setPath(theirs, "state.__trade", undefined);
    world.putParent(row, taker);
    world.putParent(theirs, giver);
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
