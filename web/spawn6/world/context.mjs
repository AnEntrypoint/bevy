import { hashOf, mixed } from "./value.mjs";
import { READ, WRITE } from "./handles.mjs";
import { idOf } from "./away.mjs";

const said = (args) => args.map((a) => (a !== null && typeof a === "object" && a.id !== undefined ? a.id : a));

export class Context {
  constructor(world, row, mount) {
    Object.defineProperties(this, {
      world6: { value: world },
      row: { value: row },
      mount: { value: mount, writable: true },
      dt: { value: world.tickSeconds, writable: true, enumerable: true },
      gapMs: { value: 0, writable: true, enumerable: true },
      held: { value: null, writable: true },
      purchase: { value: undefined, writable: true },
      crossing: { value: undefined, writable: true },
    });
  }

  get dtMs() { return this.dt * 1000; }
  get self() { return this.row.kind === "place" || this.row.kind === "world" ? null : this.world6.handle(this.row); }
  get world() { return this.world6.worldView; }
  get place() { return this.world6.placeView(this.world6.placeNameOf(this)); }
  get player() { return this.world6.playerFor(this); }
  get session() { return (this.row.session ??= {}); }
  get params() { return this.mount?.params ?? {}; }
  get purchases() { return this.row.data.state?.purchases ?? {}; }
  get device() { return this.world6.deviceOf(); }
  get quality() { return this.world6.qualityOf(); }
  get view() { return this.world6.viewApi; }
  get music() { return this.world6.music; }
  get files() { return this.world6.files; }
  get sql() { return this.world6.sql; }

  now() { if (this.world6.reader !== null) this.world6.reader.clock = true; return this.world6.now(); }

  random() {
    const row = this.row, world = this.world6;
    if (row.drawTick !== world.tick) { row.drawTick = world.tick; row.draws = 0; }
    return mixed(row.hash ??= hashOf(row.id), world.tick, row.draws++) / 4294967296;
  }

  log(...args) { console.log(`[${this.mount?.path ?? this.row.id}]`, ...said(args)); }
  warn(...args) { console.warn(`[${this.mount?.path ?? this.row.id}]`, ...said(args)); }
  error(...args) { console.error(`[${this.mount?.path ?? this.row.id}]`, ...said(args)); }

  spawn(a, b) { return this.world6.spawn(typeof a === "string" ? { ...b, id: a } : a, this).name; }

  destroy(what, options) {
    if (what === undefined) this.world6.destroy(this.row.id);
    else for (const one of Array.isArray(what) ? what : [what]) this.world6.destroy(this.world6.keyOf(one), options);
  }

  getObject(id) {
    if (id === null || id === undefined) return null;
    this.world6.noteList();
    const row = this.world6.find(id);
    return row === null || row.kind === "place" || row.kind === "world" ? null : this.world6.handle(row);
  }

  query(options = {}) { return this.world6.query(this, options); }
  attach(entity, parent, offset) { this.world6.attach(this.world6.rowFrom(entity), parent === null || parent === undefined ? null : this.world6.rowFrom(parent), offset); }
  cross(entity, link, options) { return this.world6.travel.cross(this, entity, link, options); }
  enterPlace(a, b) { return this.world6.travel.enterPlace(this, b === undefined ? this.row.id : this.world6.keyOf(a), b ?? a); }

  emit(name, payload, options) { return this.world6.life.emit(this, name, payload, options); }
  on(name, handler, options) { return this.world6.life.on(this, name, handler, options); }
  after(seconds, hook, payload) { return this.world6.life.after(this, seconds, hook, payload); }
  cancel(id) { this.world6.life.cancel(id); }
  getTimers(owner) { return this.world6.life.timersOf(owner === undefined ? this.row.id : this.world6.keyOf(owner)); }
  sleep(seconds) { if (this.mount) this.world6.life.sleep(this.mount, seconds); }
  changed(glob) { return this.world6.changed(this, glob); }

  commit(message, fn) { return (typeof message === "function" ? message : fn)?.(this); }
  job(kind, args, done, more) { return this.world6.services.job(this, kind, args, done, more); }
  awaitJob(id) { return this.world6.services.awaitJob(id); }
  proposePurchase(buyer, item) { return this.world6.services.purchase(buyer, item); }
  notifyDm(text, options) { this.world6.services.social.note(this, text, options); }
  notifyDmOnce(key, text, options) { this.world6.services.social.noteOnce(this, key, text, options); }
  presence(ids) { return this.world6.services.presence(ids); }
  trade(mine, options) { return this.world6.services.trade(this, mine, options); }
  resolveControls(surface) { return this.world6.controlsOf(surface); }

  getTerrainHeight(x, z, place) { return this.world6.ground(place ?? this.world6.placeNameOf(this)).heightAt(x, z); }
  getTerrainNormal(x, z, place) { return this.world6.ground(place ?? this.world6.placeNameOf(this)).normalAt(x, z); }
  getWaterLevelAt(x, z, place) { return this.world6.ground(place ?? this.world6.placeNameOf(this)).waterAt(x, z); }
  readField(name, x, z, place) { return this.world6.ground(place ?? this.world6.placeNameOf(this)).read(name, x, z); }

  getObjectBoneNames(id) { return this.world6.ports.draw?.boneNames?.(this.world6.rowFrom(id)) ?? []; }
  getObjectMorphTargetNames(id) { return this.world6.ports.draw?.morphNames?.(this.world6.rowFrom(id)) ?? []; }
  getObjectSocket(id, name) { return this.world6.socketOf(this.world6.rowFrom(id), name); }
  worldToScreen(p) {
    const at = this.world6.ports.draw?.worldToScreen?.([p.x, p.y, p.z]);
    if (!at) return null;
    const view = this.world6.view.position;
    return { x: at.x, y: at.y, depth: at.depth ?? Math.hypot(p.x - view[0], p.y - view[1], p.z - view[2]), onScreen: at.visible ?? at.onScreen ?? true };
  }
  getPixelProvenance() { return Promise.resolve({ clients: [] }); }

  getFxState(id) { const row = this.world6.find(id); return row === null ? null : this.world6.ports.draw?.fxState?.(row) ?? null; }
  stopFx(id) { this.emit("stopFx", { id: this.world6.keyOf(id) }); }
  pulseFx(id, name, options = {}) { this.emit("pulseFx", { id: this.world6.keyOf(id), name, at: options.at, data: options.data }); }
  getVibeAudio(id) { const row = this.world6.find(id); return row === null ? null : this.world6.ports.page?.vibe?.(row) ?? null; }
  getRoomId() { return this.world6.roomId; }
}

for (const name of new Set(["state", "id", ...Object.keys(READ)])) {
  if (name in Context.prototype) continue;
  Object.defineProperty(Context.prototype, name, {
    get() { const self = this.self; return self === null ? (name === "state" ? this.world6.book.root(this.row, "state", true) : undefined) : self[name]; },
    set(value) { if (this.self === null && name === "state") this.world6.putRoot(this.row, "state", value ?? {}); else if (this.self !== null && (name in WRITE || !(name in READ) || name === "state" || name === "tags")) this.self[name] = value; },
    configurable: true,
  });
}

export const MEMBERS = Object.getOwnPropertyNames(Context.prototype).filter((n) => n !== "constructor");
