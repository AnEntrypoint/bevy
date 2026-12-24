import { ROW, RAW, hashOf, isMap, plain, putAt, rootOf, same, twoOf, valueAt } from "./value.mjs";
import { eulerToQuat, multiplied, quatToEuler, turned, unturned, blended } from "./turn.mjs";
import { Columns, Due, Grid, Row } from "./rows.mjs";
import { Book, READ, WRITE, placeHandle, worldHandle } from "./handles.mjs";
import { Scripts } from "./scripts.mjs";
import { Faults } from "./faults.mjs";
import { Life } from "./life.mjs";
import { Programs } from "./programs.mjs";
import { Travel } from "./travel.mjs";
import { Rig } from "./camera.mjs";
import { Fall } from "./fall.mjs";
import { Seen } from "./seen.mjs";
import { Services, idOf } from "./away.mjs";
import { Context } from "./context.mjs";
import { Cursor } from "./changed.mjs";
import { Ground, GRID } from "./ground.mjs";
import { Line } from "./curve.mjs";
import { Search } from "./search.mjs";
import { Tween } from "./tweens.mjs";
import { musicOf } from "./music.mjs";
import { scatterOf } from "./scatter.mjs";
import { boundsOf, sizeOf } from "./size.mjs";
import * as share from "./share.mjs";
import { cdnName, dressed, expand, templateIn, templateRef } from "../read/shape.mjs";
import { hourOf, isTurning, sunWay } from "./sun.mjs";
import { Replay } from "./replay.mjs";
import { roomsOf } from "./rooms.mjs";
const ADDRESS = /^world:([^\s+#]*)(?:\s*\+([^\s#]+))?(?:\s*#(.+))?$/;

const DEG = 180 / Math.PI, RAD = Math.PI / 180, SKIPPED = new Set(["id", "place", "parent", "children", "template", "overrides", "feetPosition", "worldFeetPosition", "rotation", "yaw", "scale", "velocity", "angularVelocity", "lifetime", "dieAt"]);
const POSES = new Set(["feetPosition", "rotation", "velocity", "angularVelocity", "scale", "yaw", "worldFeetPosition"]);
const A = new Float64Array(7), Q = new Float64Array(4), V = new Float64Array(3), W = new Float64Array(7);
const finite = (v, what) => { if (!Number.isFinite(v)) throw new Error(`${what} is ${v}`); return v; };
const batchOf = () => ({ tick: 0, now: 0, remote: false, spawned: [], destroyed: [], moved: [], changed: [], events: [] });

function parentsFirst(rows) {
  const byId = new Map(rows.map((spec) => [spec.id, spec])), done = new Set(), out = [];
  const put = (spec) => {
    if (done.has(spec)) return;
    done.add(spec);
    const parent = byId.get(spec.parent);
    if (parent !== undefined) put(parent);
    out.push(spec);
  };
  for (const spec of rows) put(spec);
  return out;
}

class Lot {
  constructor(world, row) {
    this.row = row;
    this.rows = new Set();
    this.players = new Set();
    this.far = new Set();
    this.grid = new Grid();
    this.stale = new Set();
    this.tags = new Map();
    this.due = new Due();
    this.clock = world.now() / 1000;
    this.pace = 1;
    this.gone = new Set();
    this.names = new Map();
    this.ground = new Ground(world, row);
    this.view = null;
    this.bottom = undefined;
  }
}

export class World {
  constructor(site, ports = {}) {
    this.site = site;
    this.ports = ports;
    this.config = site.config ?? {};
    this.faults = new Faults(site);
    this.scripts = new Scripts(site, (error, where) => this.fault(error, where));
    this.tickSeconds = 1 / (this.config.engine?.simulation?.tickRateHz ?? 30);
    this.tick = 0;
    this.clockMs = Date.now();
    this.stamp = 0;
    this.listStamp = 0;
    this.serial = 0;
    this.idCount = 0;
    this.randomCount = 0;
    this.facts = new Map();
    this.table = [];
    this.free = [];
    this.byId = new Map();
    this.lots = new Map();
    this.columns = new Columns();
    this.book = new Book(this);
    this.reader = null;
    this.running = null;
    this.drawnMode = false;
    this.applying = false;
    this.quiet = false;
    this.out = batchOf();
    this.far = batchOf();
    this.dirty = [];
    this.changes = [];
    this.sinks = new Set();
    this.cursors = new Set();
    this.gliding = new Set();
    this.riders = new Set();
    this.tweens = [];
    this.searches = new Map();
    this.contacts = [];
    this.crossings = [];
    this.asked = { velocity: [], pose: [], forces: [] };
    this.savedPlayers = {};
    this.local = null;
    this.fileCache = new Map();
    this.homeOf = null;
    this.fileHome = null;
    this.began = false;
    this.stats = { scriptMs: 0, physicsMs: 0 };
    this.view = { position: new Float64Array(3), quaternion: new Float64Array([0, 0, 0, 1]), fov: 60, near: 0.1, far: 2000, projection: "perspective", orthoSize: 12, orthoSqueeze: 1, hidden: null, hidePlayer: false, faded: null, layers: null, pixelSnap: false, place: null, yaw: 0, pitch: 0, began: false };
    this.life = new Life(this);
    this.programs = new Programs(this);
    this.travel = new Travel(this);
    this.rig = new Rig(this);
    this.replay = new Replay(this);
    this.fall = new Fall(this);
    this.services = new Services(this);
    const { player, camera, defaultPlace, ...rest } = this.config;
    this.root = this.enter("@world", "world", null, plain({ ...rest, ...(typeof camera === "string" ? { camera: { template: camera } } : camera ? { camera } : {}), defaultPlace: defaultPlace ?? Object.keys(site.places ?? {})[0] ?? "main", state: rest.state ?? {} }));
    this.foldMods();
    this.root.authored = plain(this.root.data);
    this.worldView = worldHandle(this);
    this.music = musicOf(this);
    this.files = this.services.files();
    this.sql = this.services.sql();
    this.viewApi = this.makeView();
  }

  foldMods() {
    const inputs = (this.root.data.inputs ??= {});
    for (const [mod, its] of Object.entries(this.site.mods ?? {})) for (const group of ["actions", "axes"]) for (const [name, def] of Object.entries(its.inputs?.[group] ?? {})) (inputs[group] ??= {})[`${mod}:${name}`] ??= plain(def);
  }

  makeView() {
    const world = this, api = { camera: null };
    for (const name of ["fps", "drawCalls", "triangles", "gpuMs", "cpuMs", "fxMs", "renderScale", "gpuMemoryMB"]) Object.defineProperty(api, name, { enumerable: true, get: () => world.ports.draw?.stats?.()?.[name] ?? 0 });
    for (const name of ["netInBytes", "netOutBytes", "netInMessages", "netOutMessages"]) Object.defineProperty(api, name, { enumerable: true, get: () => world.ports.rooms?.stats?.()?.[name] ?? 0 });
    Object.defineProperty(api, "memoryMB", { enumerable: true, get: () => { const used = globalThis.performance?.memory?.usedJSHeapSize; return used === undefined ? null : Math.round(used / 1048576); } });
    Object.defineProperty(api, "scriptMs", { enumerable: true, get: () => world.stats.scriptMs });
    Object.defineProperty(api, "physicsMs", { enumerable: true, get: () => world.stats.physicsMs });
    Object.defineProperty(api, "pixel", { enumerable: true, get: () => world.ports.page?.pixel?.() ?? (world.view.fov * RAD) / 1080 });
    Object.defineProperty(api, "site", { enumerable: true, get: () => null });
    return api;
  }

  async load() {
    const files = this.services.bring();
    for (const path of this.site.order ?? []) await this.scripts.load(path);
    await files;
    const more = new Set();
    for (const mod of Object.values(this.site.mods ?? {})) for (const one of mod.attach ?? []) more.add(this.scripts.split(one.behavior).path);
    const { config, places } = this.site, seen = new Set(), name = (ref) => { if (typeof ref === "string") more.add(this.scripts.split(ref).path); };
    const gather = (spec) => {
      if (spec === null || typeof spec !== "object") return;
      [spec.behavior].flat().forEach(name);
      if (typeof spec.template === "string" && !seen.has(spec.template)) { seen.add(spec.template); this.guarded(null, "load", () => gather(this.dress(spec.template))); }
      for (const child of Array.isArray(spec.children) ? spec.children : Object.values(spec.children ?? {})) gather(child);
    };
    const rig = (spec) => gather(typeof spec === "string" ? { template: spec } : spec);
    rig(config?.player);
    rig(config?.camera);
    config?.engine?.behaviors?.forEach(name);
    for (const place of Object.values(places ?? {})) { rig(place.config?.camera); place.rows?.forEach(gather); }
    for (const path of more) await this.scripts.load(path);
  }

  begin() {
    if (this.began) return;
    this.began = true;
    this.clockMs = this.ports.rooms?.now?.() ?? this.clockMs;
    this.programs.begin();
    this.layPlace(this.defaultPlace);
    for (const [name, { config }] of Object.entries(this.site.places ?? {})) if (config?.pregenerate === true) this.layPlace(name).ground.ready();
    this.life.settle();
    this.life.birth();
    this.flush();
  }

  get defaultPlace() { return this.root.data.defaultPlace ?? "main"; }
  get clientId() { return this.ports.rooms?.clientId ?? this.local?.account?.clientId ?? null; }
  get roomId() { return this.ports.rooms?.id ?? "room"; }
  get settling() { return this.tick < 2; }

  now() { return Math.round(this.clockMs); }
  wallNow() { return this.clockMs; }
  newId() { return this.ports.rooms?.newId?.() ?? `r${(this.idCount++).toString(36)}`; }
  fault(error, where) { this.faults.tick = this.tick; return this.faults.tell(error, where); }
  onFault(fn) { this.faults.sinks.add(fn); return () => this.faults.sinks.delete(fn); }
  guarded(script, hook, fn) { try { return fn(); } catch (error) { this.fault(error, { script: this.scripts.split(script).path, hook }); return undefined; } }
  moduleOf(ref) { return this.scripts.need(this.scripts.split(ref).path); }
  clipOf(ref) { return this.scripts.clipOf(ref); }
  plain(v) { return plain(v, (fn) => this.scripts.refOf(fn, this.running?.mount?.path ?? null)); }
  subscribe(sink) { this.sinks.add(sink); return () => this.sinks.delete(sink); }

  row(id) {
    if (typeof id !== "string") return null;
    if (id === "@world") return this.root;
    if (id.startsWith("@place/")) { const name = id.slice(7); return this.lots.get(name)?.row ?? (this.hasPlace(name) && this.began ? this.layPlace(name).row : null); }
    return this.byId.get(id) ?? null;
  }
  named(id, place) { return typeof id !== "string" ? null : this.lots.get(place)?.names.get(id) ?? this.byId.get(id) ?? this.addressed(id, place); }
  within(name, place) { const row = this.named(name, place); return row !== null && (row.kind === "player" || row.place === place) ? row : null; }
  addressed(text, place) {
    const cut = text.indexOf("::");
    if (cut > 0 && this.lots.has(text.slice(0, cut))) return this.within(text.slice(cut + 2), text.slice(0, cut));
    const m = ADDRESS.exec(text);
    if (m === null || m[1] !== (this.site.id ?? "")) return null;
    if (m[2] === undefined && m[3] === undefined) return this.root;
    const name = m[2] ?? place;
    if (!this.hasPlace(name)) return null;
    const lot = this.layPlace(name);
    return m[3] === undefined ? lot.row : this.within(m[3], name);
  }
  farId(row) { return row.kind === "player" ? row.id : `${row.place}::${row.name}`; }
  addressOf(row) { const world = `world:${this.site.id ?? ""}`; return row.kind === "world" ? world : row.kind === "place" ? `${world} +${row.id}` : `${world} +${row.place}#${row.name}`; }
  find(thing) { return thing?.[ROW] ?? this.named(idOf(thing), this.running === null ? this.local?.place : this.placeNameOf(this.running)); }
  keyOf(thing) { return this.find(thing)?.id ?? idOf(thing); }
  rowAt(num) { return this.table[num] ?? null; }
  rows(place) { return this.lots.get(place)?.rows ?? []; }
  rowFrom(thing) {
    const row = this.find(thing);
    if (row === null) throw new Error(`there is nothing with the id ${idOf(thing)}`);
    return row;
  }
  lot(name) { return this.lots.get(name) ?? null; }
  lotOf(row) { return row.kind === "world" ? this.lots.get(this.local?.place ?? this.defaultPlace) ?? this.lots.values().next().value : this.lots.get(row.kind === "place" ? row.id : row.place); }
  placeRow(name) { return this.lots.get(name)?.row ?? null; }
  timeOf(place) { return this.lots.get(place)?.clock ?? this.clockMs / 1000; }
  ground(place) { return this.layPlace(typeof place === "string" ? place : place.id).ground; }
  gridOf() { return GRID; }
  placeNameOf(ctx) { const { row } = ctx; return ctx.held ?? (row.kind === "place" ? row.id : row.kind === "world" ? this.local?.place ?? this.defaultPlace : row.place); }
  placeOf(ctx) { return this.layPlace(this.placeNameOf(ctx)).row; }

  hasPlace(name) { return this.site.places?.[name] !== undefined || this.root.data["~places"]?.[name] !== undefined; }
  placeNames() { return [...new Set([...Object.keys(this.site.places ?? {}), ...Object.keys(this.root.data["~places"] ?? {})])]; }
  placeView(name) { const lot = this.layPlace(name); return (lot.view ??= placeHandle(this, lot.row)); }
  modeOf(place) { return this.lots.get(place)?.row.data.mode ?? this.site.places?.[place]?.config?.mode ?? "3d"; }

  makePlace(name, def) { if (this.quiet) return;
    if (this.lots.has(name)) this.dropPlace(name);
    this.setPath(this.root, `~places.${name}`, def);
    this.layPlace(name);
  }

  dropPlace(name) { if (this.quiet) return;
    const lot = this.lots.get(name);
    if (lot) {
      for (const player of [...lot.players]) this.travel.move(player, this.layPlace(this.defaultPlace), null);
      for (const row of [...lot.rows]) this.destroy(row.id, { force: true });
      this.programs.close(lot);
      this.ports.physics?.drop?.(name);
      this.retire(lot.row);
      this.lots.delete(name);
    }
    if (this.root.data["~places"]?.[name] !== undefined) this.setPath(this.root, `~places.${name}`, undefined);
  }

  fileRows(name) {
    let rows = this.fileCache.get(name);
    if (rows !== undefined) return rows;
    rows = [];
    const listed = this.listed(name), here = new Set(listed.map((spec) => spec.id)), homes = this.homes(), foreign = (id) => here.has(id) && homes.get(id) !== name;
    const key = (id) => (typeof id === "string" && (foreign(id) || foreign(id.split("/")[0])) ? `${name}::${id}` : id);
    listed.forEach((spec, i) => {
      try { rows.push(...expand({ ...spec, id: key(spec.id) ?? `${name}/${i}`, ...(spec.parent === undefined ? {} : { parent: key(spec.parent) }) }, (path) => this.scripts.need(path))); } catch (error) { const at = this.site.lines?.[`${name}/${spec.id}`]; this.fault(error, { script: at?.[0] ?? `places/${name}`, line: at?.[1], hook: "lay", rowId: spec.id }); }
    });
    rows = parentsFirst(rows);
    this.fileCache.set(name, rows);
    return rows;
  }

  listed(name) { const made = this.root.data["~places"]?.[name]; return made ? made.objects ?? [] : this.site.places?.[name]?.rows ?? []; }

  homes() {
    if (this.homeOf !== null) return this.homeOf;
    this.homeOf = new Map();
    for (const name of this.placeNames()) for (const { id } of this.listed(name)) if (id !== undefined && !this.homeOf.has(id)) this.homeOf.set(id, name);
    return this.homeOf;
  }

  placeOfFileRow(id) {
    if (this.fileHome === null) { this.fileHome = new Map(); for (const name of this.placeNames()) for (const spec of this.fileRows(name)) this.fileHome.set(spec.id, name); }
    return this.fileHome.get(id) ?? null;
  }

  layPlace(name) {
    let lot = this.lots.get(name);
    if (lot !== undefined) return lot;
    if (!this.hasPlace(name)) throw new Error(`there is no place called ${name}`);
    const def = this.root.data["~places"]?.[name] ?? this.site.places[name].config ?? {}, { objects, ...data } = def;
    if (typeof data.camera === "string") data.camera = { template: data.camera };
    const row = this.enter(name, "place", null, plain({ ...data, state: data.state ?? {} }));
    row.authored = plain(row.data);
    lot = new Lot(this, row);
    this.lots.set(name, lot);
    row.runs = this.ports.rooms?.runs?.(row) ?? true;
    this.programs.open(lot);
    const before = this.running;
    this.running = null;
    for (const spec of this.fileRows(name)) this.guarded(`places/${name}`, "lay", () => this.make(spec, lot, { laid: true }));
    this.running = before;
    this.layRooms(lot);
    return lot;
  }

  enter(id, kind, place, data) {
    const num = kind === "world" ? 0 : this.free.pop() ?? this.table.length;
    this.columns.hold(num);
    this.columns.clear(num);
    const row = new Row(num, ++this.serial, id, kind, place, data);
    this.table[num] = row;
    this.listStamp = ++this.stamp;
    this.out.spawned.push(row);
    return row;
  }

  retire(row) {
    row.alive = false;
    this.listStamp = ++this.stamp;
    if (row.told) this.out.destroyed.push(row); else this.free.push(row.num);
    this.table[row.num] = null;
  }

  make(spec, lot, { kind = "object", laid = false, local = false, extra = null, account = null } = {}) {
    const id = spec.id ?? this.newId();
    if (this.byId.has(id)) throw new Error(`there is already a thing called ${id}`);
    const data = {};
    for (const key in spec) if (!SKIPPED.has(key) && spec[key] !== undefined) data[key] = this.plain(spec[key]);
    if (typeof spec.template === "string") data["~template"] = spec.template;
    const above = spec.parent === undefined || spec.parent === null ? null : this.named(idOf(spec.parent), lot.row.id);
    if (data.visibleTo === undefined && above?.data.visibleTo === "editors") data.visibleTo = "editors";
    if (data.visibleTo === "editors") data.physics = "none";
    const parent = spec.parent === undefined || spec.parent === null ? null : this.named(idOf(spec.parent), lot.row.id), mark = `${lot.row.id}::`;
    if (parent === null && spec.parent !== undefined && spec.parent !== null) throw new Error(`there is nothing with the id ${idOf(spec.parent)}`);
    const row = this.enter(id, kind, lot.row.id, data);
    this.byId.set(id, row);
    if (id.startsWith(mark)) { row.name = id.slice(mark.length); lot.names.set(row.name, row); }
    lot.rows.add(row);
    if (kind === "player") lot.players.add(row);
    row.laid = laid;
    row.account = account;
    if (extra?.length) row.extra = extra;
    row.local = local || row.audience === "local" || (parent?.local ?? false);
    row.placed = kind !== "object" || spec.feetPosition !== undefined || spec.worldFeetPosition !== undefined || parent !== null || spec.rotation !== undefined;
    if (parent !== null) { row.parent = parent; parent.children.push(row); }
    const c = this.columns, o = row.num * 3, q = row.num * 4;
    const feet = this.pointIn(lot, spec.feetPosition ?? spec.worldFeetPosition ?? { x: 0, y: 0, z: 0 }, parent, row);
    c.feet[o] = feet.x; c.feet[o + 1] = feet.y; c.feet[o + 2] = feet.z;
    const size = this.sizeFrom(spec.scale ?? 1);
    c.size[o] = size.x; c.size[o + 1] = size.y; c.size[o + 2] = size.z;
    if (spec.rotation !== undefined || spec.yaw !== undefined) this.turnFrom(row, spec.rotation ?? spec.yaw);
    for (let i = 0; i < 3; i++) c.drawnFeet[o + i] = c.fromFeet[o + i] = c.feet[o + i];
    for (let i = 0; i < 4; i++) c.drawnTurn[q + i] = c.fromTurn[q + i] = c.turn[q + i];
    row.runs = local ? true : this.ports.rooms?.runs?.(row) ?? true;
    this.retag(row);
    if (parent === null) lot.grid.put(row, feet.x, feet.z); else this.placeInGrid(row);
    if (spec.velocity) this.askVelocity(row, spec.velocity);
    if (spec.angularVelocity) this.askSpin(row, spec.angularVelocity);
    if (spec.dieAt !== undefined) this.dieAt(row, spec.dieAt); else if (spec.lifetime !== undefined && spec.lifetime !== null) this.dieAt(row, lot.clock + spec.lifetime);
    if (data.spline?.id !== undefined) this.riders.add(row);
    if (data.forces !== undefined) this.asked.forces.push(row);
    if (data["~timers"] !== undefined) for (const key of Object.keys(data["~timers"])) this.life.arm(row, key);
    for (const cursor of this.cursors) cursor.note(row, null);
    if (data.controller) this.landed(row, "controller");
    this.life.mountAll(row);
    return row;
  }

  spawn(spec, ctx = null, placeRow = null) {
    const own = this.plain(spec), name = own.place ?? placeRow?.id ?? (ctx === null ? this.defaultPlace : this.placeNameOf(ctx)), lot = this.layPlace(name);
    if (own.parent !== undefined && own.parent !== null) {
      const parent = this.named(own.parent, name);
      if (parent === null) throw new Error(`there is nothing with the id ${own.parent}`);
      own.parent = parent.id;
      if (own.id !== undefined) own.id = `${parent.id}/${own.id.startsWith(`${parent.name}/`) ? own.id.slice(parent.name.length + 1) : own.id}`;
    }
    const there = own.id === undefined ? null : this.named(own.id, name);
    if (there !== null && there.place !== name) own.id = `${name}::${own.id}`;
    else if (there !== null) {
      if (!this.quiet) this.services.once(`twice ${own.id}`, `spawn: there is already a thing called ${own.id}; it stays`);
      return there;
    }
    if (this.quiet) return { name: own.id ?? this.newId(), kind: "none" };
    const rows = expand({ ...own, id: own.id ?? this.newId() }, (path) => this.scripts.need(path));
    let first = null;
    for (const one of rows) { const row = this.make(one, lot); first ??= row; }
    if (own.scope === "session" && ctx !== null && first.kind === "object") (ctx.row.brood ??= new Set()).add(first);
    return first;
  }

  destroy(id, { force = false, silent = false } = {}) { if (this.quiet) return;
    const row = this.byId.get(id);
    if (row === undefined || !row.alive) return;
    if (row.kind === "player" && !force) { this.services.once("destroy player", "ctx.destroy: a player cannot be destroyed"); return; }
    for (const child of [...row.children]) this.destroy(child.id, { force, silent });
    for (const mount of row.mounts) this.life.unmount(mount, !silent);
    if (!row.alive) return;
    for (const one of row.brood ?? []) if (one.alive) this.destroy(one.id, { force, silent });
    const lot = this.lotOf(row);
    if (row.laid && !row.local) lot.gone.add(row.id);
    if (row.parent !== null) { row.parent.children.splice(row.parent.children.indexOf(row), 1); }
    if (row.controls !== null && row.controls.alive) this.putRoot(row.controls, "controller", null);
    if (row.controller !== null) { row.controller.controls = null; if (row.controller.account?.isLocal) this.rig.stale = true; }
    for (const entry of row.timers?.values() ?? []) entry.off = true;
    if (row.dieEntry !== null) row.dieEntry.off = true;
    for (const tag of row.tagged ?? []) lot.tags.get(tag)?.delete(row);
    lot.rows.delete(row);
    lot.players.delete(row);
    lot.stale.delete(row);
    if (lot.names.get(row.name) === row) lot.names.delete(row.name);
    lot.grid.drop(row);
    this.riders.delete(row);
    this.gliding.delete(row);
    this.byId.delete(row.id);
    for (const cursor of this.cursors) cursor.gone(row);
    this.retire(row);
    if (row.log !== null) row.log = null;
  }

  handle(row) { return (row.handle ??= row.kind === "place" ? this.placeView(row.id) : row.kind === "world" ? this.worldView : this.book.entity(row)); }
  contextOf(row, script) { return row.mounts.find((m) => m.path === script)?.ctx ?? this.pageContext(row); }
  pageContext(row) { const its = row ?? this.root; return (its.page ??= new Context(this, its, null)); }
  playerRows(place) {
    if (place !== null) return [...(this.lots.get(place)?.players ?? [])];
    const out = [];
    for (const lot of this.lots.values()) for (const row of lot.players) out.push(row);
    return out;
  }
  players(place) { return this.lots.get(place)?.players ?? []; }
  playerHandles(place) { this.noteList(); return this.playerRows(place).map((row) => this.handle(row)); }
  countPlayers(place) { this.noteList(); if (place !== null) return this.lots.get(place)?.players.size ?? 0; let n = 0; for (const lot of this.lots.values()) n += lot.players.size; return n; }
  localPlayer() { return this.local; }
  playerFor(ctx) { return ctx.row.kind === "player" ? this.handle(ctx.row) : this.local === null ? null : this.handle(this.local); }
  camera() { return this.rig.row; }
  cameraTarget() { const t = this.rig.target(); return t === null ? null : this.handle(t); }
  lookOf() { return this.rig.look(); }
  look(yaw, pitch) { const { view } = this; view.yaw = yaw; view.pitch = pitch; view.began = true; const state = this.rig.row?.data.state; if (state !== undefined && state !== null) { state.yaw = yaw; state.pitch = pitch; } }
  viewForward() { turned(this.view.quaternion, 0, 0, 0, -1, V); return { x: V[0], y: V[1], z: V[2] }; }
  settingOf(name) { return this.ports.page?.settings?.[name]; }
  deviceOf() { const page = this.ports.page, d = typeof page?.device === "function" ? page.device() : page?.device; return { class: d?.class ?? "desktop", coarse: d?.coarse ?? false, maxTextures: d?.maxTextures ?? 16, quality: this.qualityOf() }; }
  qualityOf() { return this.ports.page?.quality?.() ?? "high"; }
  controlsOf(surface) { const touch = this.root.data.inputs?.touch ?? {}, name = surface ?? "default"; return { surface: touch.surfaces?.[name] ?? this.ports.page?.controls?.(name) ?? {}, diagnostics: touch.surfaces && !touch.surfaces[name] ? [{ code: "no-surface", message: `inputs.touch.surfaces has no ${name}` }] : [] }; }
  asset(name) { return this.site.assets?.[name] ?? this.site.assets?.[cdnName(name)] ?? undefined; }
  fileNames() { return this.site.files ?? []; }
  audioOf(row) {
    const audio = row.data.audio;
    if (audio === undefined || audio === null) return audio ?? null;
    const view = this.book.any(row, "audio");
    if (typeof audio !== "object") return audio;
    return new Proxy(view, { get: (t, key) => { if (key !== "readout") return t[key]; this.noteRow(); return this.ports.page?.audio?.readout?.(row.num); } });
  }
  clipEnded(row, channel) { if (row.alive && row.runs && row.data.anim?.[channel]) this.setPath(row, `anim.${channel}.finished`, true); }
  skeletonOf(row) { return this.ports.draw?.skeleton?.(row) ?? null; }
  socketOf(row, name) {
    const out = new Float64Array(7);
    if (this.ports.draw?.socket?.(row, name, out)) { turned(out, 3, 0, 0, -1, V); return { position: { x: out[0], y: out[1], z: out[2] }, direction: { x: V[0], y: V[1], z: V[2] }, confidence: 1 }; }
    const { model, primitive } = row.data, own = primitive?.sockets?.[name], at = own !== undefined && own !== null ? { position: own.position ?? own, direction: own.direction, confidence: 1 } : this.asset(typeof model === "string" ? model : model?.url)?.sockets?.[name];
    if (!at?.position) return null;
    this.poseOf(row, out);
    const s = this.scaleOf(row), p = Array.isArray(at.position) ? at.position : [at.position.x, at.position.y, at.position.z], d = at.direction ?? [0, 0, -1], w = Array.isArray(d) ? d : [d.x, d.y, d.z];
    turned(out, 3, p[0] * s.x, p[1] * s.y, p[2] * s.z, V);
    const position = { x: out[0] + V[0], y: out[1] + V[1], z: out[2] + V[2] };
    turned(out, 3, w[0], w[1], w[2], V);
    return { position, direction: { x: V[0], y: V[1], z: V[2] }, confidence: at.confidence ?? 0.5 };
  }

  noteRow() { if (this.reader !== null) this.reader.clock = true; }
  noteList() { if (this.reader !== null) this.reader.lists = true; }
  mayWrite(row, path) { if (this.reader !== null) throw new Error(`a page script only reads: it wrote ${row.id}.${path}`); }

  scriptsOf(row) { const b = row.data.behavior; return b === undefined || b === null ? [] : Array.isArray(b) ? this.book.root(row, "behavior", false) : [b]; }
  authoredAt(row, path) { const value = row.authored === null ? undefined : valueAt(row.authored, path); return value === undefined ? undefined : plain(value); }

  setPath(row, path, value) { if (this.quiet) return; const before = valueAt(row.data, path); if (value === undefined && before === undefined) return; if (same(before, value)) return; putAt(row.data, path, value); this.wrote(row, path, before, value); }
  putRoot(row, key, value) { if (this.quiet) return;
    const next = value === undefined ? undefined : this.plain(value), before = row.data[key];
    if (next === undefined ? before === undefined : same(before, next)) return;
    if (next === undefined) delete row.data[key]; else row.data[key] = next;
    this.wrote(row, key, before, next);
  }

  wrote(row, path, before, next) {
    let step = NaN;
    if (row.kind === "world" && (path === "godMode" || path.startsWith("godMode.brushes") || path === "creatorTabs")) this.checkTools(path, before);
    if (typeof before === "number" && typeof next === "number") step = next - before;
    this.logged(row, path, step);
    this.landed(row, path);
    if (row.asleep > 0 && !path.startsWith("~")) this.life.wake(row);
  }

  checkTools(path, before) {
    const { root } = this, undo = (text) => { putAt(root.data, path, before); throw new Error(text); }, words = (its, keys, name) => { for (const key of keys) if (typeof its?.[key] !== "string" || its[key] === "") undo(`${name}.${key} must be words`); };
    if (path === "creatorTabs") { for (const [i, tab] of (root.data.creatorTabs ?? []).entries()) { words(tab, ["id", "title", "icon", "script"], `creatorTabs[${i}]`); if (tab.shortcut !== undefined) words(tab, ["shortcut"], `creatorTabs[${i}]`); } return; }
    const only = path.split(".")[2], { brushes } = root.data.godMode ?? {};
    for (const [id, brush] of Object.entries(brushes ?? {})) {
      if (only !== undefined && id !== only) continue;
      const name = `godMode.brushes.${id}`;
      words(brush, ["paintScript", "label", "icon"], name);
      for (const key of ["defaultRadius", "defaultStrength", ...(brush.feather === undefined ? [] : ["feather"])]) if (!Number.isFinite(brush[key])) undo(`${name}.${key} must be a number`);
      for (const key of ["color", "field"]) if (brush[key] !== undefined) words(brush, [key], name);
    }
  }

  logged(row, path, step = NaN) {
    if (row.log === null) { row.log = new Map(); this.dirty.push(row); }
    const old = row.log.get(path);
    row.log.set(path, old === undefined ? step : old + step);
    const stamp = ++this.stamp, stamps = (row.stamps ??= new Map()), two = twoOf(path), root = rootOf(path);
    stamps.set(two, stamp);
    if (root !== two) stamps.set(root, stamp);
    else if (stamps.size > 1) for (const key of stamps.keys()) if (key.startsWith(`${root}.`)) stamps.set(key, stamp);
    if (row.laid || row.authored !== null) (row.edits ??= new Set()).add(path);
    for (const cursor of this.cursors) cursor.note(row, path);
  }

  landed(row, path) {
    const root = rootOf(path);
    switch (root) {
      case "tags": this.retag(row); break;
      case "behavior": if (row.kind === "object" || row.kind === "player" || row.kind === "camera") this.life.mountAll(row); break;
      case "audience": row.audience = row.data.audience ?? "near"; break;
      case "~timers": { const id = path.split(".")[1]; if (id !== undefined) this.life.arm(row, id); else for (const key of new Set([...Object.keys(row.data["~timers"] ?? {}), ...(row.timers?.keys() ?? [])])) this.life.arm(row, key); break; }
      case "~places": this.fileCache.clear(); this.homeOf = this.fileHome = null; break;
      case "controller": this.steered(row); break;
      case "forces": if (!this.asked.forces.includes(row)) this.asked.forces.push(row); break;
      case "spline": row.line = null; if (row.data.spline?.id !== undefined) this.riders.add(row); else this.riders.delete(row); break;
      case "camera": this.rig.touched(row, path); break;
      case "spectating": this.rig.stale = true; break;
      case "terrain": case "fields": if (row.kind === "place") { this.lots.get(row.id)?.ground.wrote(path); const lot = this.lots.get(row.id); if (lot) { lot.bottom = undefined; if (root === "terrain") this.layRooms(lot); } } break;
      case "state": if (row.kind === "world") { for (const lot of this.lots.values()) lot.ground.tiles?.stated(path.split(".")[1]); } else if (path.startsWith("state.__trade") || path === "state") this.services.traded(row); break;
      case "~tiles": this.lots.get(row.id)?.ground.tiles?.wrote(path); break;
      case "~cells": this.lots.get(row.id)?.ground.cells?.wrote(path); break;
      case "worldBounds": { const lot = this.lots.get(row.id); if (lot) lot.bottom = undefined; break; }
      case "scatter": row.scatter = null; break;
      default:
    }
  }

  steered(row) {
    const id = row.data.controller, next = id ? this.named(idOf(id), row.place) : null, old = row.controller;
    if (next === old) return;
    row.controller = null;
    if (old !== null) {
      if (old.controls === row) old.controls = null;
      if (!this.applying && old.alive && row.runs) this.life.tell(row, "onControlEnd", this.handle(old));
    }
    if (next !== null) {
      if (next.controls !== null && next.controls !== row) this.putRoot(next.controls, "controller", null);
      row.controller = next;
      next.controls = row;
      if (!this.applying && row.runs && this.life.tell(row, "onControlBegin", this.handle(next)) === false) this.putRoot(row, "controller", null);
    }
    if (this.ports.rooms) this.reassigned(row);
    this.rig.stale = true;
  }

  retag(row) {
    const lot = this.lotOf(row), tags = Array.isArray(row.data.tags) ? row.data.tags : [];
    if (row.kind === "place" || row.kind === "world" || !lot) return;
    for (const tag of row.tagged ?? []) if (!tags.includes(tag)) lot.tags.get(tag)?.delete(row);
    for (const tag of tags) { let set = lot.tags.get(tag); if (set === undefined) lot.tags.set(tag, (set = new Set())); set.add(row); }
    row.tagged = tags.length === 0 ? null : [...tags];
  }

  pointIn(lot, p, parent = null) {
    if (p.attach === "camera") return { x: p.x ?? 0, y: p.y ?? 0, z: -(p.depth ?? 1) };
    if (Array.isArray(p)) p = { x: p[0], y: p[1], z: p[2] };
    if (p.tile && lot.ground.kind === "tilemap") { const o = p.offset ?? [0, 0, 0], at = lot.ground.ready() && lot.ground.tiles.corner(p.tile[0] + 0.5, p.tile[1] + 0.5); return { x: at.x + o[0], y: at.y + o[1], z: at.z + o[2] }; }
    if (p.tile) { const o = p.offset ?? [0, 0, 0], size = lot.row.data.tileSize ?? 1; return { x: (p.tile[0] + 0.5) * size + o[0], y: o[1], z: (p.tile[1] + 0.5) * size + o[2] }; }
    const x = finite(p.x ?? 0, "feetPosition.x"), z = finite(p.z ?? 0, "feetPosition.z");
    if (typeof p.y === "number") return { x, y: finite(p.y, "feetPosition.y"), z };
    if (parent !== null) return { x, y: 0, z };
    const ground = lot.ground.heightAt(x, z) ?? 0;
    return { x, y: ground + (p.y?.terrain ?? 0), z };
  }

  sizeFrom(v) { if (typeof v === "number") { finite(v, "scale"); return { x: v, y: v, z: v }; } if (Array.isArray(v)) return { x: finite(v[0], "scale.x"), y: finite(v[1], "scale.y"), z: finite(v[2], "scale.z") }; return { x: finite(v.x ?? 1, "scale.x"), y: finite(v.y ?? 1, "scale.y"), z: finite(v.z ?? 1, "scale.z") }; }

  willMove(row) {
    if (row.movedAt !== this.tick) {
      row.movedAt = this.tick;
      this.out.moved.push(row);
      const c = this.columns, o = row.num * 3, q = row.num * 4;
      for (let i = 0; i < 3; i++) c.fromFeet[o + i] = c.feet[o + i];
      for (let i = 0; i < 4; i++) c.fromTurn[q + i] = c.turn[q + i];
      row.glideAt = this.tick;
      const by = this.running?.mount;
      row.glideSpan = by && by.every > 1 && !(row.kind === "player" && by.row === row) ? by.every : 1;
      this.gliding.add(row);
    }
    row.line = null;
    if (row.laid) row.poseEdited = true;
    if (this.cursors.size > 0) for (const cursor of this.cursors) cursor.note(row, "feetPosition");
  }

  placeInGrid(row) {
    const lot = this.lotOf(row);
    if (row.kind === "camera") return;
    if (row.parent === null) { const o = row.num * 3; lot.grid.put(row, this.columns.feet[o], this.columns.feet[o + 2]); } else { this.poseOf(row, A); lot.grid.put(row, A[0], A[2]); }
    if (row.children.length > 0) lot.stale.add(row);
  }

  freshen(lot) {
    if (lot.stale.size === 0) return;
    const down = (row) => { for (const child of row.children) { this.poseOf(child, A); lot.grid.put(child, A[0], A[2]); down(child); } };
    for (const row of lot.stale) down(row);
    lot.stale.clear();
  }

  placeFeet(row, x, y, z) {
    const c = this.columns, o = row.num * 3;
    if (c.feet[o] === x && c.feet[o + 1] === y && c.feet[o + 2] === z) return false;
    this.willMove(row);
    c.feet[o] = x; c.feet[o + 1] = y; c.feet[o + 2] = z;
    row.placed = true;
    this.placeInGrid(row);
    if (row.asleep > 0) this.life.wake(row);
    return true;
  }

  placeTurn(row, x, y, z, w) {
    const c = this.columns, q = row.num * 4;
    if (c.turn[q] === x && c.turn[q + 1] === y && c.turn[q + 2] === z && c.turn[q + 3] === w) return false;
    this.willMove(row);
    c.turn[q] = x; c.turn[q + 1] = y; c.turn[q + 2] = z; c.turn[q + 3] = w;
    row.euler = null;
    if (row.children.length > 0) this.lotOf(row).stale.add(row);
    return true;
  }

  ask(row, bit) {
    if ((row.asked & bit) !== 0 || row.data.physics === undefined || row.data.physics === null) return;
    row.asked |= bit;
    (bit === 1 ? this.asked.velocity : this.asked.pose).push(row);
  }

  putFeet(row, p, jumps = false) { if (this.quiet) return;
    const at = this.pointIn(this.lotOf(row), p, row.parent);
    if (row.kind === "camera") { if (this.drawnMode) this.rig.wrote = true; }
    if (!this.placeFeet(row, at.x, at.y, at.z)) return;
    if (jumps) this.jump(row);
    this.ask(row, 2);
  }

  jump(row) {
    const c = this.columns, o = row.num * 3, q = row.num * 4;
    for (let i = 0; i < 3; i++) c.fromFeet[o + i] = c.drawnFeet[o + i] = c.feet[o + i];
    for (let i = 0; i < 4; i++) c.fromTurn[q + i] = c.drawnTurn[q + i] = c.turn[q + i];
  }

  putWorldFeet(row, p) { if (this.quiet) return;
    if (row.parent === null) { this.putFeet(row, p); return; }
    const at = this.pointIn(this.lotOf(row), p);
    this.inParent(row.parent, at.x, at.y, at.z, 0, 0, 0, 1, W);
    this.putFeet(row, { x: W[0], y: W[1], z: W[2] });
  }

  inParent(parent, x, y, z, qx, qy, qz, qw, out) {
    this.poseOf(parent, A);
    const s = this.scaleOf(parent);
    unturned(A, 3, x - A[0], y - A[1], z - A[2], V);
    const inv = [-A[3], -A[4], -A[5], A[6]];
    multiplied(inv, 0, [qx, qy, qz, qw], 0, out, 3);
    out[0] = V[0] / (s.x || 1); out[1] = V[1] / (s.y || 1); out[2] = V[2] / (s.z || 1);
  }

  turnFrom(row, r) {
    const c = this.columns, q = row.num * 4;
    this.quatFrom(row, r, Q);
    c.turn.set(Q, q);
    row.euler = typeof r === "object" && r.w === undefined && r.lookAt === undefined ? { yaw: r.yaw ?? 0, pitch: r.pitch ?? 0, roll: r.roll ?? 0 } : null;
  }

  quatFrom(row, r, out) {
    if (r === null || r === undefined) r = 0;
    if (typeof r === "number") return eulerToQuat(finite(r, "rotation"), 0, 0, out);
    if (Array.isArray(r)) r = r.length === 4 ? { x: r[0], y: r[1], z: r[2], w: r[3] } : { pitch: r[0], yaw: r[1], roll: r[2] };
    if (r.lookAt !== undefined) {
      const t = typeof r.lookAt === "string" ? this.handle(this.rowFrom(r.lookAt)).worldFeetPosition : r.lookAt, at = this.pointIn(this.lotOf(row), t);
      this.poseOf(row, W);
      this.lookTurn({ x: W[0], y: W[1], z: W[2] }, at, r.include ?? ["yaw", "pitch", "roll"], this.eulerOf(row), out);
      if (row.parent !== null) { this.poseOf(row.parent, A); multiplied([-A[3], -A[4], -A[5], A[6]], 0, out.slice(), 0, out, 0); }
      return out;
    }
    if (r.w !== undefined && r.yaw === undefined) { const n = Math.hypot(r.x, r.y, r.z, r.w) || 1; out[0] = finite(r.x, "rotation.x") / n; out[1] = finite(r.y, "rotation.y") / n; out[2] = finite(r.z, "rotation.z") / n; out[3] = finite(r.w, "rotation.w") / n; return out; }
    return eulerToQuat(finite(r.yaw ?? 0, "rotation.yaw"), finite(r.pitch ?? 0, "rotation.pitch"), finite(r.roll ?? 0, "rotation.roll"), out);
  }

  lookTurn(from, to, include, old, out) {
    const dx = to.x - from.x, dy = to.y - from.y, dz = to.z - from.z, flat = Math.hypot(dx, dz);
    const yaw = include.includes("yaw") && flat > 1e-9 ? Math.atan2(-dx, -dz) * DEG : old?.yaw ?? 0, pitch = include.includes("pitch") ? Math.atan2(dy, flat) * DEG : old?.pitch ?? 0, roll = include.includes("roll") ? 0 : old?.roll ?? 0;
    return eulerToQuat(yaw, pitch, roll, out);
  }

  putTurn(row, r) { if (this.quiet) return;
    this.quatFrom(row, r, Q);
    if (row.kind === "camera" && this.drawnMode) this.rig.turned = true;
    if (!this.placeTurn(row, Q[0], Q[1], Q[2], Q[3])) return;
    if (typeof r === "object" && r !== null && r.w === undefined && r.lookAt === undefined && !Array.isArray(r)) row.euler = { yaw: r.yaw ?? 0, pitch: r.pitch ?? 0, roll: r.roll ?? 0 };
    else if (typeof r === "number") row.euler = { yaw: r, pitch: 0, roll: 0 };
    this.ask(row, 2);
  }

  eulerOf(row) { if (row.euler === null) { const q = this.columns.turn, o = row.num * 4; row.euler = quatToEuler(q[o], q[o + 1], q[o + 2], q[o + 3]); } return row.euler; }

  putSize(row, v) { if (this.quiet) return;
    const s = this.sizeFrom(v), c = this.columns.size, o = row.num * 3;
    if (c[o] === s.x && c[o + 1] === s.y && c[o + 2] === s.z) return;
    c[o] = s.x; c[o + 1] = s.y; c[o + 2] = s.z;
    if (row.children.length > 0) this.lotOf(row).stale.add(row);
    this.logged(row, "scale");
    if (row.asleep > 0) this.life.wake(row);
  }

  askVelocity(row, v) { if (this.quiet) return;
    const c = this.columns.velocity, o = row.num * 3, x = finite(v.x ?? 0, "velocity.x"), y = finite(v.y ?? 0, "velocity.y"), z = finite(v.z ?? 0, "velocity.z");
    if (c[o] === x && c[o + 1] === y && c[o + 2] === z && row.strode !== true) return;
    row.strode = false;
    c[o] = x; c[o + 1] = y; c[o + 2] = z;
    if (!row.runs && !this.applying) this.willMove(row);
    this.ask(row, 1);
  }

  askSpin(row, v) { if (this.quiet) return;
    const c = this.columns.spin, o = row.num * 3;
    c[o] = finite(v.x ?? 0, "angularVelocity.x"); c[o + 1] = finite(v.y ?? 0, "angularVelocity.y"); c[o + 2] = finite(v.z ?? 0, "angularVelocity.z");
    if (!row.runs && !this.applying) this.willMove(row);
    this.ask(row, 1);
  }

  hang(row, parent) {
    if (row.parent === parent) return;
    for (let p = parent; p !== null; p = p.parent) if (p === row) throw new Error(`${row.id} cannot hang on what hangs on it`);
    if (row.parent !== null) row.parent.children.splice(row.parent.children.indexOf(row), 1);
    row.parent = parent;
    if (parent !== null) { parent.children.push(row); if (parent.place !== row.place) this.setPlace(row, this.lotOf(parent)); }
    this.logged(row, "parent");
    if (row.asleep > 0) this.life.wake(row);
  }

  putParent(row, to) { if (this.quiet) return;
    const parent = to === null || to === undefined ? null : to instanceof Row ? to : this.rowFrom(to);
    if (row.parent === parent) return;
    this.poseOf(row, W);
    const pose = W.slice(), mine = this.scaleOf(row);
    this.hang(row, parent);
    if (parent === null) pose.copyWithin(0, 0); else { this.inParent(parent, ...pose, W); pose.set(W); }
    const under = parent === null ? { x: 1, y: 1, z: 1 } : this.scaleOf(parent);
    this.putSize(row, { x: mine.x / (under.x || 1), y: mine.y / (under.y || 1), z: mine.z / (under.z || 1) });
    this.placeFeet(row, pose[0], pose[1], pose[2]);
    this.placeTurn(row, pose[3], pose[4], pose[5], pose[6]);
    this.jump(row);
    this.placeInGrid(row);
    this.ask(row, 2);
  }

  attach(row, parent, offset = {}) { if (this.quiet) return;
    if (offset?.replaces !== undefined) for (const other of [...(parent?.children ?? [])]) if (other !== row && (other.name === offset.replaces || other.tagged?.includes(offset.replaces))) this.destroy(other.id);
    if (parent === null) { this.putParent(row, null); this.putRoot(row, "attachment", undefined); return; }
    this.hang(row, parent);
    this.putRoot(row, "attachment", offset?.attachment ?? undefined);
    if (offset?.pivot !== undefined) this.putRoot(row, "pivot", offset.pivot);
    this.putFeet(row, offset?.position ?? { x: 0, y: 0, z: 0 }, true);
    this.putTurn(row, offset?.rotation ?? 0);
    if (offset?.scale !== undefined) this.putSize(row, offset.scale);
    this.jump(row);
    this.placeInGrid(row);
  }

  setPlace(row, lot) {
    const old = this.lotOf(row);
    if (old === lot) return;
    if (row.kind === "player") (row.lastAt ??= {})[old.row.id] = { feet: this.feetOf(row), turn: { ...this.eulerOf(row) } };
    for (const tag of row.tagged ?? []) old.tags.get(tag)?.delete(row);
    old.rows.delete(row);
    old.players.delete(row);
    old.stale.delete(row);
    if (old.names.get(row.name) === row) old.names.delete(row.name);
    if (row.name !== row.id) lot.names.set(row.name, row);
    old.grid.drop(row);
    const life = row.dieAt === Infinity ? null : row.dieAt - old.clock;
    for (const entry of row.timers?.values() ?? []) { entry.off = true; }
    const timers = [...(row.timers ?? [])];
    row.timers = null;
    row.place = lot.row.id;
    lot.rows.add(row);
    if (row.kind === "player") lot.players.add(row);
    row.tagged = null;
    this.retag(row);
    this.placeInGrid(row);
    if (life !== null) this.dieAt(row, lot.clock + life);
    for (const [id, entry] of timers) (row.timers ??= new Map()).set(id, lot.due.add(entry.at - old.clock + lot.clock, entry.what));
    this.listStamp = ++this.stamp;
    this.logged(row, "place");
    for (const cursor of this.cursors) cursor.gone(row);
    for (const mount of row.mounts) if (mount.far) { old.far.delete(mount); mount.far = false; this.life.activate(mount); }
    for (const child of row.children) this.setPlace(child, lot);
    if (old.players.size === 0) this.ports.physics?.drop?.(old.row.id);
    if (row === this.local) this.rig.stale = true;
  }

  transfer(row, name, spot) { if (this.quiet) return; const lot = this.layPlace(typeof name === "string" ? name : name.id); this.travel.move(row, lot, spot ?? (row.kind === "player" ? this.travel.spawnPoint(lot) : null)); }

  dieAt(row, at) {
    if (row.dieEntry !== null) { row.dieEntry.off = true; row.dieEntry = null; }
    row.dieAt = at;
    if (at !== Infinity && row.runs) row.dieEntry = this.lotOf(row).due.add(at, { kind: "die", row });
  }
  putLifetime(row, seconds) { if (this.quiet) return; this.dieAt(row, seconds === null || seconds === undefined ? Infinity : this.timeOf(row.place) + finite(seconds, "lifetime")); this.logged(row, "lifetime"); }

  feetOf(row) {
    if (row.parent === null) { const f = this.columns.feet, o = row.num * 3; return { x: f[o], y: f[o + 1], z: f[o + 2] }; }
    this.poseOf(row, A);
    return { x: A[0], y: A[1], z: A[2] };
  }

  poseOf(row, out, drawn = false) {
    const c = this.columns, feet = drawn ? c.drawnFeet : c.feet, turn = drawn ? c.drawnTurn : c.turn, o = row.num * 3, q = row.num * 4;
    let x = feet[o], y = feet[o + 1], z = feet[o + 2], qx = turn[q], qy = turn[q + 1], qz = turn[q + 2], qw = turn[q + 3];
    for (let child = row, p = row.parent; p !== null; child = p, p = p.parent) {
      const a = p.num * 3, b = p.num * 4, { attachment } = child.data;
      let px = feet[a], py = feet[a + 1], pz = feet[a + 2], tx = turn[b], ty = turn[b + 1], tz = turn[b + 2], tw = turn[b + 3], stops = false;
      const bone = attachment?.bone ?? attachment?.socket ?? attachment?.part;
      if (bone !== undefined && this.ports.draw?.socket?.(p, bone, BONE)) { px = BONE[0]; py = BONE[1]; pz = BONE[2]; tx = BONE[3]; ty = BONE[4]; tz = BONE[5]; tw = BONE[6]; stops = true; }
      const s = stops ? null : c.size;
      if (s !== null) { x *= s[a]; y *= s[a + 1]; z *= s[a + 2]; }
      const ux = 2 * (ty * z - tz * y), uy = 2 * (tz * x - tx * z), uz = 2 * (tx * y - ty * x);
      const nx = px + x + tw * ux + ty * uz - tz * uy, ny = py + y + tw * uy + tz * ux - tx * uz, nz = pz + z + tw * uz + tx * uy - ty * ux;
      const rx = tw * qx + tx * qw + ty * qz - tz * qy, ry = tw * qy - tx * qz + ty * qw + tz * qx, rz = tw * qz + tx * qy - ty * qx + tz * qw, rw = tw * qw - tx * qx - ty * qy - tz * qz;
      x = nx; y = ny; z = nz; qx = rx; qy = ry; qz = rz; qw = rw;
      if (stops) break;
    }
    out[0] = x; out[1] = y; out[2] = z; out[3] = qx; out[4] = qy; out[5] = qz; out[6] = qw;
    return out;
  }

  scaleOf(row) {
    const s = this.columns.size;
    let x = 1, y = 1, z = 1;
    for (let p = row; p !== null; p = p.parent) { const o = p.num * 3; x *= s[o]; y *= s[o + 1]; z *= s[o + 2]; }
    return { x, y, z };
  }

  boundsOf(row) { return boundsOf(this, row); }
  headOf(row, out) {
    const own = sizeOf(this, row);
    this.poseOf(row, W, true);
    turned(W, 3, 0, (own?.max[1] ?? 0) * this.scaleOf(row).y, 0, V);
    out[0] = W[0] + V[0]; out[1] = W[1] + V[1]; out[2] = W[2] + V[2];
    return own !== null;
  }

  query(ctx, options) {
    if (options.scope === "crossings") { const states = options.state === undefined ? null : [options.state].flat(); return this.crossings.filter((c) => (options.since === undefined || c.at >= options.since) && (states === null || states.includes(c.state)) && (options.entityId === undefined || c.entityId === options.entityId) && (options.actorId === undefined || c.actorId === options.actorId)); }
    this.noteList();
    const lot = this.layPlace(options.place ?? this.placeNameOf(ctx)), { tags, anyTags, excludeTags, radius, objectId } = options, own = ctx.row, skips = options.ignoreSelf !== false, found = [];
    let pool, center = null;
    if (radius !== undefined) { center = options.center ?? (own.placed ? this.feetOf(own) : { x: 0, y: 0, z: 0 }); this.freshen(lot); }
    const lists = [...(tags ?? [])].map((tag) => lot.tags.get(tag));
    if (lists.some((l) => l === undefined || l.size === 0)) return [];
    const least = lists.length === 0 ? null : lists.reduce((a, b) => (b.size < a.size ? b : a));
    if (least !== null && (radius === undefined || least.size <= 32)) pool = least;
    else if (radius !== undefined) pool = lot.grid.around(center.x, center.z, radius, []);
    else if (anyTags !== undefined) pool = new Set(anyTags.flatMap((tag) => [...(lot.tags.get(tag) ?? [])]));
    else pool = lot.rows;
    for (const row of pool) {
      if (!row.alive || row.kind === "camera" || (skips && row === own)) continue;
      const has = row.tagged;
      if (tags !== undefined && !tags.every((t) => has?.includes(t))) continue;
      if (anyTags !== undefined && !anyTags.some((t) => has?.includes(t))) continue;
      if (excludeTags !== undefined && excludeTags.some((t) => has?.includes(t))) continue;
      if (objectId !== undefined && (row.data.objectId ?? row.name) !== objectId) continue;
      if (radius !== undefined) { const at = this.feetOf(row); if ((at.x - center.x) ** 2 + (at.y - (center.y ?? at.y)) ** 2 + (at.z - center.z) ** 2 > radius * radius) continue; }
      found.push(row);
    }
    found.sort((a, b) => a.serial - b.serial);
    return found.map(options.select === "ids" ? (row) => row.name : (row) => this.handle(row));
  }

  changed(ctx, glob) {
    const { mount } = ctx, held = ctx.placeName ?? this.placeNameOf(ctx);
    if (mount === null) throw new Error("ctx.changed belongs to a program or a behaviour");
    const all = (mount.cursors ??= new Map());
    let cursor = all.get(glob);
    if (cursor === undefined) { cursor = new Cursor(this, glob, held); all.set(glob, cursor); this.cursors.add(cursor); }
    return cursor.take();
  }
  dropCursors(mount) { for (const cursor of mount.cursors?.values() ?? []) this.cursors.delete(cursor); mount.cursors = null; }
  readable(row, root) { if (root === undefined || !POSES.has(root)) return row.data; const h = this.handle(row), v = h[root]; return { [root]: isMap(v) ? { ...v } : v }; }

  rowWithTimer(id) { for (const row of this.byId.values()) if (row.timers?.has(id)) return row; for (const lot of this.lots.values()) if (lot.row.timers?.has(id)) return lot.row; return this.root.timers?.has(id) ? this.root : null; }

  animate(ctx, target, keyframes, options) { if (this.quiet) return;
    const row = this.rowFrom(target), lot = this.lotOf(row), tween = new Tween(row, plain(keyframes), options, lot.clock, (r, path) => this.readPath(r, path));
    row.tweens = (row.tweens ?? []).filter((t) => { for (const path of tween.paths) t.paths.delete(path); if (t.paths.size === 0) t.off = true; return !t.off; });
    row.tweens.push(tween);
    this.tweens.push(tween);
  }

  readPath(row, path) {
    const root = rootOf(path);
    if (path === "atmosphere.timeOfDay" && row.kind === "place") return this.hourIn(row);
    if (!POSES.has(root)) return valueAt(row.data, path);
    if (path === "scale") return this.columns.size[row.num * 3];
    return path.split(".").reduce((v, key) => v?.[key], this.handle(row));
  }

  writePath(row, path, value) {
    const root = rootOf(path);
    if (path === "atmosphere.timeOfDay" && row.kind === "place" && row.data.atmosphere?.cycle) { this.setPath(row, "atmosphere.cycle", { frozen: value }); return; }
    if (!POSES.has(root)) { if (path === "lifetime") this.putLifetime(row, value); else this.setPath(row, path, value); return; }
    if (path === root) { this.handle(row)[root] = value; return; }
    const view = this.handle(row)[root];
    this.handle(row)[root] = { ...(root === "rotation" ? { yaw: view.yaw, pitch: view.pitch, roll: view.roll } : { x: view.x, y: view.y, z: view.z }), [path.slice(root.length + 1)]: value };
  }

  tweened() {
    if (this.tweens.length === 0) return;
    const write = (row, path, value) => this.writePath(row, path, value);
    let n = 0;
    for (const tween of this.tweens) {
      const { row } = tween;
      if (tween.off || !row.alive || !row.runs) { tween.off = true; continue; }
      let over = false;
      try { over = tween.step(this.lotOf(row).clock, write); } catch (error) { this.fault(error, { script: null, hook: "animate", rowId: row.id }); over = true; }
      if (over) { tween.off = true; row.tweens = row.tweens.filter((t) => t !== tween); } else this.tweens[n++] = tween;
    }
    this.tweens.length = n;
  }

  lineOf(id, place) {
    const row = place === undefined ? this.find(id) : this.named(id, place), spec = row?.data.spline;
    if (!spec || !(spec.points || spec.beziers || spec.shape)) return null;
    const { ground } = this.lotOf(row);
    if (row.line !== null && row.line.version === ground.version) return row.line.line;
    const pose = this.poseOf(row, new Float64Array(7)), size = this.scaleOf(row), away = { x: 0, y: 0, z: 0 };
    const put = (p) => { const [x, y, z] = Array.isArray(p) ? p : [p.x, typeof p.y === "number" ? p.y : 0, p.z]; turned(pose, 3, x * size.x, y * size.y, z * size.z, V); return [pose[0] + V[0], pose[1] + V[1], pose[2] + V[2]]; };
    let { closed = false } = spec, points = (spec.points ?? []).map(put);
    if (spec.shape?.kind === "rectangle") {
      const { center, width, depth, yaw = 0 } = spec.shape, [cx, cy, cz] = Array.isArray(center) ? center : [center.x, center.y ?? 0, center.z], c = Math.cos(yaw * RAD), s = Math.sin(yaw * RAD);
      points = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([a, b]) => put([cx + (a * width * c) / 2 + (b * depth * s) / 2, cy, cz - (a * width * s) / 2 + (b * depth * c) / 2]));
      closed = true;
    }
    const beziers = spec.beziers?.map((b) => ({ from: put(b.from ?? b.start ?? b.p0), c1: put(b.c1 ?? b.control1 ?? b.p1), c2: put(b.c2 ?? b.control2 ?? b.p2), to: put(b.to ?? b.end ?? b.p3) }));
    let line = new Line({ points, beziers, closed, corners: spec.cornerMode ?? (spec.shape ? "hard" : "smooth"), samples: spec.samples, up: spec.up, tangentAxis: spec.tangentAxis });
    const lift = spec.yOffset ?? 0;
    if (line.length > 0 && (spec.snapToTerrain || lift !== 0)) {
      const n = Math.max(2, Math.ceil(line.length)), out = [];
      for (let i = 0; i <= n; i++) { const { position: p } = line.sample(closed && i === n ? 0 : (line.length * i) / n); out.push([p.x, (spec.snapToTerrain ? ground.heightAt(p.x, p.z) ?? p.y : p.y) + lift, p.z]); }
      if (closed) out.pop();
      line = new Line({ points: out, closed, corners: "hard", bends: line.bends, up: spec.up, tangentAxis: spec.tangentAxis });
    }
    row.line = { line, version: ground.version, away };
    return line;
  }

  ride() {
    for (const row of this.riders) {
      const said = row.data.spline, line = row.alive && row.runs ? this.lineOf(said.id, row.place) : null;
      if (line === null || (row.rode?.line === line && row.rode.at === said.at && same(row.rode.offset, said.offset))) continue;
      const at = line.sample((said.at ?? 0) * line.length);
      row.rode = { line, at: said.at, offset: plain(said.offset ?? null) };
      if (at === null) continue;
      const o = Array.isArray(said.offset) ? { x: said.offset[0], y: said.offset[1], z: said.offset[2] } : said.offset ?? {}, { position: p, lateral: l, normal: n, tangent: t } = at, a = o.x ?? o.lateral ?? 0, b = o.y ?? o.up ?? 0, c = o.z ?? 0;
      this.putWorldFeet(row, { x: p.x + l.x * a + n.x * b - t.x * c, y: p.y + l.y * a + n.y * b - t.y * c, z: p.z + l.z * a + n.z * b - t.z * c });
      if (said.orient !== false) this.putTurn(row, said.orient === "yaw" ? { yaw: Math.atan2(-t.x, -t.z) * DEG } : at.rotation);
    }
  }

  findPath(ctx, from, to, { radius = 0.4, height = 1.8, step = 0.4, slope = 45, maxDrop = 3, bodies = "static", ignore = [], budget = 400 } = {}) {
    const place = this.placeNameOf(ctx), row = ctx.row, skip = new Set([ignore].flat().map((one) => this.keyOf(one))), ground = this.ground(place), physics = this.ports.physics;
    const a = this.pointIn(this.lots.get(place), from), b = this.pointIn(this.lots.get(place), to), key = `${row.id}:${ctx.mount?.path ?? ""}:${Math.round(b.x * 2)},${Math.round(b.y * 2)},${Math.round(b.z * 2)}:${radius}:${bodies}`;
    let kept = this.searches.get(key);
    if (kept !== undefined && (this.tick - kept.tick > 60 || Math.hypot(kept.from.x - a.x, kept.from.z - a.z) > Math.max(1, radius * 2) || kept.version !== ground.version)) kept = undefined;
    if (kept === undefined) {
      const options = { radius, bodies, ignore: [...skip], ignoreSelf: true };
      const probe = {
        stand: (x, z, top, reach) => {
          const g = ground.heightAt(x, z), hit = physics?.raycast?.(place, { x, y: top, z }, { x: 0, y: -1, z: 0 }, { ...options, radius: undefined, distance: reach, maxDistance: reach }, row) ?? null;
          const low = g !== null && g <= top + 0.01 && g >= top - reach ? g : null, y = hit?.position?.y ?? null;
          return y === null ? low : low === null ? y : Math.max(low, y);
        },
        clear: (x0, y0, z0, x1, y1, z1) => {
          if (!physics?.raycast) return true;
          const dx = x1 - x0, dy = y1 - y0, dz = z1 - z0, n = Math.hypot(dx, dy, dz) || 1, nx = (-dz / (Math.hypot(dx, dz) || 1)) * radius, nz = (dx / (Math.hypot(dx, dz) || 1)) * radius;
          for (const h of [step + 0.1, height * 0.6]) for (const s of [0, -1, 1]) if (physics.raycast(place, { x: x0 + nx * s, y: y0 + h, z: z0 + nz * s }, { x: dx / n, y: dy / n, z: dz / n }, { ...options, radius: undefined, distance: n + radius, maxDistance: n + radius }, row)) return false;
          return true;
        },
      };
      kept = { from: a, search: new Search(probe, a, b, { radius, height, step, slope, maxDrop }), tick: 0, version: ground.version };
      this.searches.set(key, kept);
      if (this.searches.size > 256) for (const [k, s] of this.searches) if (this.tick - s.tick > 60) this.searches.delete(k);
    }
    kept.tick = this.tick;
    if (!kept.search.done) { kept.search.run(budget); kept.answer = null; }
    kept.answer ??= kept.search.answer();
    return { ...kept.answer, points: kept.answer.points.map((p) => ({ ...p })) };
  }

  scatterOf(row) {
    const spec = row.data.scatter, { ground } = this.lotOf(row);
    if (!spec) return null;
    if (row.scatter !== null && row.scatter.version === ground.version && row.scatter.pose === row.movedAt) return row.scatter.made;
    this.poseOf(row, A);
    const made = scatterOf(spec, ground, { x: A[0], y: A[1], z: A[2], yaw: quatToEuler(A[3], A[4], A[5], A[6]).yaw * RAD });
    row.scatter = { made, version: ground.version, pose: row.movedAt };
    return made;
  }

  scatterIn(place, min, max) {
    const out = [];
    for (const row of this.lots.get(place.id).rows) {
      const made = this.scatterOf(row);
      if (made === null) continue;
      this.poseOf(row, W);
      const yaw = quatToEuler(W[3], W[4], W[5], W[6]).yaw, c = Math.cos(yaw * RAD), s = Math.sin(yaw * RAD);
      for (let i = 0; i < made.count; i++) {
        const [x, y, z, turn, scale] = made.pose.subarray(i * 5, i * 5 + 5), at = { x: W[0] + x * c + z * s, y: W[1] + y, z: W[2] - x * s + z * c };
        if (at.x < min.x || at.x > max.x || at.z < min.z || at.z > max.z || (min.y !== undefined && at.y < min.y) || (max.y !== undefined && at.y > max.y)) continue;
        out.push({ id: `${row.name}/${i}`, bed: row.name, feetPosition: at, yaw: yaw + turn, scale: { x: scale, y: scale, z: scale }, bounds: { min: { x: at.x - scale / 2, y: at.y, z: at.z - scale / 2 }, max: { x: at.x + scale / 2, y: at.y + scale, z: at.z + scale / 2 }, size: { x: scale, y: scale, z: scale }, center: { x: at.x, y: at.y + scale / 2, z: at.z } } });
      }
    }
    return out;
  }

  columnsOf(place) {
    const world = this, all = () => place.data["~cells"] ?? {}, inColumn = (key) => Object.keys(all()).filter((one) => { const [x, , z] = one.split(","); return `${x},${z}` === key; });
    return new Proxy({}, {
      get: (t, key) => (typeof key === "string" && inColumn(key).length > 0 ? inColumn(key) : undefined),
      ownKeys: () => [...new Set(Object.keys(all()).map((one) => { const [x, , z] = one.split(","); return `${x},${z}`; }))],
      getOwnPropertyDescriptor(t, key) { const value = this.get(t, key); return value === undefined ? undefined : { value, enumerable: true, configurable: true }; },
      deleteProperty(t, key) { for (const one of inColumn(key)) world.setPath(place, `~cells.${one}`, undefined); return true; },
    });
  }

  assetFacts(name) {
    const meta = this.asset(name), draw = this.ports.draw;
    if (draw?.gaitOf === undefined || !/\.(glb|gltf)$/i.test(name)) return meta;
    let facts = this.facts.get(name);
    if (facts === undefined) this.facts.set(name, (facts = Object.create(null, { ...Object.getOwnPropertyDescriptors(meta ?? {}), gait: { enumerable: true, get: () => meta?.gait ?? draw.gaitOf(name, this.clipsNamed()) ?? undefined } })));
    return facts;
  }

  clipsNamed() {
    const anim = this.running?.row.data.anim, refs = [];
    if (anim !== null && typeof anim === "object") for (const key in anim) { const clip = anim[key]?.clip; if (typeof clip === "string" && clip.endsWith(".glb")) refs.push(clip); }
    return refs;
  }

  layRooms(lot) {
    const { row } = lot, { terrain } = row.data, sign = terrain?.kind === "3d-rooms" ? `rooms-${hashOf(JSON.stringify(terrain)).toString(36)}` : null;
    if (lot.roomsOf === sign) return;
    if (lot.roomsOf) for (const old of [...lot.rows]) if (old.name.startsWith(lot.roomsOf)) this.destroy(old.id, { force: true, silent: true });
    lot.roomsOf = sign;
    if (sign === null) return;
    const before = this.running;
    this.running = null;
    this.guarded(`places/${row.id}/config.yaml`, "terrain", () => { for (const spec of roomsOf(terrain)) this.make({ ...spec, id: `${row.id === this.defaultPlace ? "" : `${row.id}::`}${sign}${spec.id.slice(5)}` }, lot, { laid: true }); });
    this.running = before;
  }

  runtimeEdits(place) { if (place.data.terrain?.kind === "voxel") return this.columnsOf(place); const out = {}; for (const [name, its] of Object.entries(place.data.fields ?? {})) if (its.runtime && Object.keys(its.runtime).length > 0) out[name] = Object.keys(its.runtime); return out; }
  clearEdits(place) { if (place.data.terrain?.kind !== "voxel") for (const name in this.runtimeEdits(place)) this.setPath(place, `fields.${name}.runtime`, undefined); if (place.data["~cells"] !== undefined) this.setPath(place, "~cells", undefined); }

  hourIn(place) {
    const at = place.data.atmosphere ?? {};
    if (isTurning(at)) this.noteRow();
    return hourOf(at, this.now(), this.timeOf(place.id), this.tick, this.tickSeconds) ?? undefined;
  }

  sunState(place) {
    const at = place.data.atmosphere ?? {}, way = sunWay(at, this.hourIn(place)), isMoon = way[1] < 0, direction = isMoon ? way.map((v) => -v) : way;
    const rotation = { pitch: Math.asin(Math.max(-1, Math.min(1, direction[1]))) / RAD, yaw: Math.atan2(-direction[0], -direction[2]) / RAD };
    return { direction, rotation, color: isMoon ? 0xaabbdd : 0xfff4e0, intensity: isMoon ? 0.2 : at.sun?.light?.intensity ?? 3, body: at.sun === null ? null : isMoon ? "moon" : "sun" };
  }

  envAt(place, x, y, z) {
    const at = place.data.atmosphere ?? {}, wind = at.wind ?? {}, speed = wind.speed ?? 0, d = wind.direction ?? 0, dir = typeof d === "number" ? { x: -Math.sin(d * RAD), y: 0, z: -Math.cos(d * RAD) } : Array.isArray(d) ? { x: d[0], y: d.length > 2 ? d[1] : 0, z: d.length > 2 ? d[2] : d[1] } : { x: d.x ?? 0, y: d.y ?? 0, z: d.z ?? 0 }, n = Math.hypot(dir.x, dir.y, dir.z) || 1;
    const flow = (v, s) => ({ x: v.x * s, y: v.y * s, z: v.z * s, direction: v, speed: s }), unit = { x: dir.x / n, y: dir.y / n, z: dir.z / n }, sun = this.sunState(place), level = this.lots.get(place.id).ground.waterAt(x, z);
    return { wind: flow(unit, speed), rain: at.rain ?? 0, light: Math.max(0, Math.min(1, sun.body === "sun" ? sun.rotation.pitch / 30 : 0.05)), charge: 0, water: { depth: level === null ? 0 : Math.max(0, level - y), flow: flow({ x: 0, y: 0, z: 0 }, 0) }, cloud: at.clouds?.enabled === false ? 0 : at.clouds?.density ?? 0 };
  }

  dress(def) {
    if (typeof def === "string") { const ref = templateRef(def), module = this.scripts.need(ref.path); if (!module) throw new Error(`${ref.path}: no such template`); return dressed(templateIn(module, ref), (path) => this.scripts.need(path)); }
    return dressed(def, (path) => this.scripts.need(path));
  }

  join({ clientId, userId = null, displayName = null, isGuest = false, isLocal = false, arrival = null, state = null, at = null, data = null, ...more }) {
    const id = `player/${clientId}`, old = this.byId.get(id), account = { clientId, userId, displayName, isGuest, isLocal, arrival: arrival ?? { request: { room: null, query: {} } }, ...more };
    if (old) { old.account = account; if (data !== null) share.apply(this, [{ op: "spawn", id, spec: data.spec ?? data }]); return old; }
    let base;
    try { base = this.dress(this.config.player ?? {}); } catch (error) { this.fault(error, { script: "world.config.yaml", hook: "player" }); base = {}; }
    const saved = state ?? this.savedPlayers[userId] ?? null, given = data === null ? null : data.spec ?? data;
    let name = given?.place ?? at?.place ?? this.defaultPlace;
    if (!this.hasPlace(name)) name = this.defaultPlace;
    const lot = this.layPlace(name), spot = at !== null && at.feet && at.place === name ? { feet: Array.isArray(at.feet) ? { x: at.feet[0], y: at.feet[1], z: at.feet[2] } : at.feet, turn: Array.isArray(at.turn) ? { x: at.turn[0], y: at.turn[1], z: at.turn[2], w: at.turn[3] } : at.turn } : this.travel.spawnPoint(lot);
    const spec = given ?? { ...base, state: { ...(base.state ?? {}), ...(saved ?? {}) }, feetPosition: spot.feet, rotation: spot.turn ?? undefined };
    const extra = [];
    for (const mod of Object.values(this.site.mods ?? {})) for (const one of mod.attach ?? []) if (one.target?.kind === "player") extra.push(one.behavior);
    const rows = expand({ ...plain(spec), id, parent: undefined, place: undefined }, (path) => this.scripts.need(path));
    if (isLocal) this.local = { place: name, account };
    let row = null;
    for (const one of rows) row = row === null ? this.make(one, lot, { kind: "player", account, extra }) : (this.make(one, lot, {}), row);
    if (isLocal) { this.local = row; this.services.social.begin(row); this.rig.stale = true; this.life.settle(); this.life.birth(); this.rig.refresh(); if (spot.turn) this.rig.face(this.eulerOf(row).yaw); } else this.life.birth();
    this.programs.greet("onArrive", row, lot);
    this.life.birth();
    this.life.approach(true);
    return row;
  }

  leave(clientId) {
    const row = this.byId.get(`player/${clientId}`);
    if (!row) return;
    if (row.account?.userId) this.savedPlayers[row.account.userId] = plain(row.data.state ?? {});
    this.programs.greet("onLeave", row, this.lotOf(row));
    this.destroy(row.id, { force: true });
    if (this.local === row) this.local = null;
  }

  input(clientId, state) { const row = this.byId.get(`player/${clientId}`); if (row) row.input = state; }

  aim(player, input) {
    const { axes } = input;
    if (!axes || !player.account?.isLocal) return;
    const { yaw, pitch, position: p } = this.view;
    axes.aimYawSin ??= Math.sin(yaw); axes.aimYawCos ??= Math.cos(yaw); axes.aimPitchN ??= pitch / (Math.PI / 2);
    axes.camPosX ??= p[0]; axes.camPosY ??= p[1]; axes.camPosZ ??= p[2];
  }

  reassigned(row) {
    const { rooms } = this.ports;
    if (row === null || row === undefined) { for (const one of this.byId.values()) if (!one.local) this.life.judge(one, rooms?.runs?.(one) ?? true); for (const lot of this.lots.values()) this.life.judge(lot.row, rooms?.runs?.(lot.row) ?? true); this.life.judge(this.root, rooms?.runs?.(this.root) ?? true); return; }
    if (row.local) return;
    this.life.judge(row, rooms?.runs?.(row) ?? true);
    for (const child of row.children) this.reassigned(child);
  }

  hear(event) { this.life.hear(event); }
  acted(event, row) {
    const { payload } = event;
    if (this.ports.physics?.act?.(event.name, payload, row)) return;
    if (this.ports.physics || event.name !== "impulse") return;
    const target = this.named(idOf(payload.target), event.place), o = target?.num * 3, v = this.columns.velocity;
    if (target && payload.impulse) { const m = target.data.physics?.mass ?? 1; this.askVelocity(target, { x: v[o] + payload.impulse.x / m, y: v[o + 1] + payload.impulse.y / m, z: v[o + 2] + payload.impulse.z / m }); }
  }

  moved(row, x, y, z, qx, qy, qz, qw) {
    if (row.parent !== null) { this.inParent(row.parent, x, y, z, qx, qy, qz, qw, W); this.placeFeet(row, W[0], W[1], W[2]); this.placeTurn(row, W[3], W[4], W[5], W[6]); return; }
    this.placeFeet(row, x, y, z);
    this.placeTurn(row, qx, qy, qz, qw);
  }
  spun(row, vx, vy, vz, wx, wy, wz) { const c = this.columns, o = row.num * 3; c.velocity[o] = vx; c.velocity[o + 1] = vy; c.velocity[o + 2] = vz; c.spin[o] = wx; c.spin[o + 1] = wy; c.spin[o + 2] = wz; }
  strode(row, x, y, z, isAsked) { const c = this.columns.velocity, o = row.num * 3; c[o] = x; c[o + 1] = y; c[o + 2] = z; row.strode = !isAsked; }
  touching(row, t) { row.touch = { grounded: t.grounded, ceiling: t.ceiling, wallLeft: t.wallLeft, wallRight: t.wallRight, normal: t.normal ? [...t.normal] : null, on: t.on ?? null }; const stamps = (row.stamps ??= new Map()), at = ++this.stamp; stamps.set("grounded", at); stamps.set("touching", at); stamps.set("groundNormal", at); }

  wants(row, hook) { for (const mount of row.mounts) if (mount.module?.[hook] !== undefined) return true; return false; }
  collided(a, b, contact) {
    const put = (row, other, way) => { if (row === null || !row.runs || !this.wants(row, "onCollide")) return; const p = contact.position, n = contact.normal; this.contacts.push({ row, hook: "onCollide", other, more: { position: p ? { x: p[0], y: p[1], z: p[2] } : undefined, normal: n ? { x: n[0] * way, y: n[1] * way, z: n[2] * way } : undefined, impulse: contact.impulse ?? 0 } }); };
    put(a, b, 1);
    put(b, a, -1);
  }
  entered(trigger, other) { if (other.runs && this.wants(trigger, "onTriggerEnter")) this.contacts.push({ row: trigger, hook: "onTriggerEnter", other, more: undefined }); }
  left(trigger, other) { if (other.latch === trigger.id) other.latch = null; if (other.runs && this.wants(trigger, "onTriggerExit")) this.contacts.push({ row: trigger, hook: "onTriggerExit", other, more: undefined }); }
  liquidEntered(row, liquid) { row.liquid = { in: true, level: liquid?.level ?? null }; if (this.wants(row, "onLiquidEnter")) this.contacts.push({ row, hook: "onLiquidEnter", other: liquid, liquid: true }); }
  liquidLeft(row, liquid) { row.liquid = null; if (this.wants(row, "onLiquidExit")) this.contacts.push({ row, hook: "onLiquidExit", other: liquid, liquid: true }); }
  jointBroke(row, event) { if (this.wants(row, "onJointBreak")) this.contacts.push({ row, hook: "onJointBreak", more: { ...event } }); }

  meet() {
    if (this.contacts.length === 0) return;
    const now = this.contacts;
    this.contacts = [];
    const land = { id: "terrain", tags: ["terrain"], feetPosition: { x: 0, y: 0, z: 0 }, state: {} };
    for (const { row, hook, other, more, liquid } of now) {
      if (!row.alive || (other instanceof Row && !other.alive && hook !== "onTriggerExit")) continue;
      if (hook === "onJointBreak") { this.life.tell(row, hook, more); continue; }
      const its = liquid ? { id: other?.id ?? "water", tags: [], feetPosition: { x: 0, y: other?.level ?? 0, z: 0 }, state: {}, ...other } : other === null ? land : this.handle(other);
      if (row.runs) this.life.tell(row, hook, its, more);
      else for (const mount of row.mounts) if (mount.module?.[hook] !== undefined) this.life.call(mount, hook, its, more);
    }
  }

  soundPlaying(row, { soundId, clip, durationSeconds, onPlaying }) {
    if (!onPlaying || !row.alive) return;
    const fn = onPlaying.includes("#") ? this.clipOf(onPlaying) : null, mount = fn !== null ? row.mounts[0] ?? this.programs.list.find((p) => p.row === row) : row.mounts.find((m) => m.module?.[onPlaying]);
    if (mount) this.life.call(mount, fn ?? onPlaying, { soundId, clip, durationSeconds });
  }
  soundEnded(row, event) { if (row.alive) this.life.tell(row, "onSoundEnd", event); }
  vibePattern() { return null; }
  clipEvent(row, { name, animation, frame }) { if (row.alive && row.runs) this.life.tell(row, "onAnimationEvent", { name, animation, frame }); }

  bottomOf(lot) {
    if (lot.bottom !== undefined) return lot.bottom;
    const said = lot.row.data.worldBounds?.bottom, terrain = lot.row.data.terrain;
    if (said === false) return (lot.bottom = -Infinity);
    if (typeof said === "number") return (lot.bottom = said);
    const spot = this.travel.spawnPoint(lot).feet;
    let low = Math.min(spot.y, 0);
    if (terrain?.verticalRange) low = Math.min(low, terrain.verticalRange.min);
    else if (lot.ground.kind === "heightmap") for (let i = -4; i <= 4; i++) for (let k = -4; k <= 4; k++) low = Math.min(low, lot.ground.heightAt(spot.x + i * 32, spot.z + k * 32) ?? low);
    return (lot.bottom = low - 64);
  }

  fell() {
    for (const row of this.out.moved) {
      if (!row.alive || row.parent !== null || !row.runs || row.kind === "camera") continue;
      const lot = this.lotOf(row), y = this.columns.feet[row.num * 3 + 1];
      if (y > -64 && lot.bottom === undefined) continue;
      const bottom = this.bottomOf(lot);
      if (y >= bottom) continue;
      const spot = this.travel.spawnPoint(lot);
      if (this.wants(row, "onOutOfBounds")) { this.life.tell(row, "onOutOfBounds", { bottom, position: this.feetOf(row), placeId: row.place, respawnPoint: spot.feet }); if (!row.alive || this.columns.feet[row.num * 3 + 1] >= bottom) continue; }
      if (row.kind === "player") { this.putFeet(row, spot.feet, true); this.askVelocity(row, { x: 0, y: 0, z: 0 }); } else this.destroy(row.id);
    }
  }

  step() {
    const began = performance.now();
    this.tick++;
    const dt = this.tickSeconds, wall = this.ports.rooms?.now?.();
    this.clockMs += dt * 1000;
    if (wall !== undefined && Math.abs(wall - this.clockMs) > 250) this.clockMs = Math.max(this.clockMs, wall);
    for (const lot of this.lots.values()) {
      lot.pace = lot.row.data.timeScale ?? 1;
      lot.clock += dt * lot.pace;
    }
    const { life } = this;
    this.ports.rooms?.before?.();
    life.settle();
    life.birth();
    life.turn();
    life.deliver();
    life.feed();
    life.birth();
    life.deliver();
    for (const lot of this.lots.values()) life.ring(lot);
    life.flushSoon();
    life.birth();
    life.deliver();
    this.rig.refresh();
    life.approach();
    life.run("update");
    life.birth();
    life.deliver();
    this.tweened();
    this.ride();
    const pushed = performance.now();
    for (const lot of this.lots.values()) if (lot.players.size > 0 || !this.ports.physics) { if (this.ports.physics?.step) this.ports.physics.step(dt * lot.pace, lot.row.id); else this.fall.step(dt * lot.pace, lot); }
    const done = performance.now();
    this.meet();
    life.birth();
    life.deliver();
    life.run("post");
    life.run("lateUpdate");
    this.programs.step();
    for (const lot of this.lots.values()) lot.ground.cells?.step();
    this.fell();
    life.birth();
    life.deliver();
    this.flush();
    this.asked.forces.length = 0;
    const end = performance.now(), blend = 0.05;
    this.stats.physicsMs += (done - pushed - this.stats.physicsMs) * blend;
    this.stats.scriptMs += (end - began - (done - pushed) - this.stats.scriptMs) * blend;
  }

  get replaying() { return this.replay.on?.shown ?? null; }
  get slowed() { return this.replay.on?.slowed ?? null; }

  flush(remote = false) {
    if (this.local instanceof Row) this.replay.keep(this.out.moved);
    const { out, far } = this;
    for (const row of this.dirty) {
      const { log } = row;
      row.log = null;
      if (log === null || !row.alive) continue;
      const foreign = !row.runs && !remote;
      for (const [path, step] of log) {
        let change = this.changes[out.changed.length];
        if (change === undefined) this.changes.push((change = { row: null, path: "", value: undefined, delta: undefined, foreign: false }));
        change.row = row;
        change.path = path;
        change.value = share.valueOf(this, row, path);
        change.delta = step === step && typeof change.value === "number" && (foreign || this.scripts.counts(row, path)) ? step : undefined;
        change.foreign = foreign;
        out.changed.push(change);
      }
    }
    this.dirty.length = 0;
    if (out.spawned.length + out.destroyed.length + out.moved.length + out.changed.length + out.events.length > 0) {
      let n = 0;
      for (const row of out.spawned) if (row.alive) { row.told = true; out.spawned[n++] = row; }
      out.spawned.length = n;
      this.send(out, remote);
      for (const row of out.destroyed) this.free.push(row.num);
      out.spawned.length = out.destroyed.length = out.moved.length = out.changed.length = out.events.length = 0;
    }
    if (far.events.length > 0) { this.send(far, true); far.events.length = 0; }
  }

  send(batch, remote) {
    batch.tick = this.tick;
    batch.now = this.now();
    batch.remote = remote;
    for (const sink of this.sinks) try { sink(batch); } catch (error) { this.fault(error, { script: null, hook: "subscribe" }); }
  }

  frame(dt, alpha = 1) {
    const c = this.columns;
    for (const row of this.gliding) {
      const o = row.num * 3, q = row.num * 4, smooth = row.data.interpolation, most = smooth === undefined ? 2 + 120 * this.tickSeconds * row.glideSpan : smooth === null ? 0 : smooth.teleportThreshold * row.glideSpan, t = Math.min(1, (this.tick - row.glideAt + alpha) / row.glideSpan), far = Math.hypot(c.feet[o] - c.fromFeet[o], c.feet[o + 1] - c.fromFeet[o + 1], c.feet[o + 2] - c.fromFeet[o + 2]);
      if (t >= 1 || far > most) {
        for (let i = 0; i < 3; i++) c.drawnFeet[o + i] = c.feet[o + i];
        for (let i = 0; i < 4; i++) c.drawnTurn[q + i] = c.turn[q + i];
        if (t >= 1) this.gliding.delete(row);
        continue;
      }
      for (let i = 0; i < 3; i++) c.drawnFeet[o + i] = c.fromFeet[o + i] + (c.feet[o + i] - c.fromFeet[o + i]) * t;
      blended(c.fromTurn, q, c.turn, q, t, c.drawnTurn, q);
    }
    this.replay.frame(dt);
    this.rig.frame(dt);
    this.replay.look();
    this.rig.lead(dt);
    const { row } = this.rig;
    if (row !== null) { this.jump(row); this.gliding.delete(row); }
  }

  reading(player, fn, seen = new Seen(this)) {
    const before = this.reader, running = this.running, its = player?.[ROW] ?? player ?? this.local;
    this.reader = seen;
    seen.begin();
    try { return { value: fn(this.pageContext(its), its === null ? null : this.handle(its)), seen }; } finally { this.reader = before; this.running = running; }
  }

  apply(records) { share.apply(this, records); }
  recordOf(row) { return share.recordOf(this, row); }
  snapshot() { return share.snapshot(this); }
  save() { return share.save(this); }
  get tablesVersion() { return this.services.desk.version; }
  tables() { return this.services.desk.copy(); }
  takeTables(bytes) { return this.services.desk.take(bytes); }
  restore(kept) { share.restore(this, kept); }
}

const BONE = new Float64Array(7);
export const createWorld = (site, ports) => new World(site, ports);
export { RAW, ROW, READ, WRITE };
