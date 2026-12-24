import { RAW, ROW, isMap, plain, same, valueAt } from "./value.mjs";
import { quatToEuler } from "./turn.mjs";

const NONE = Object.freeze([]);
const POSE = new Float64Array(7);

class FieldTraps {
  constructor(book, row, path, list) {
    this.book = book;
    this.world = book.world;
    this.row = row;
    this.path = path;
    this.list = list;
    this.names = null;
    this.labels = row.kind === "world" && /^inputs\.(actions|axes)\.[^.]+$/.test(path);
    this.grows = path === "bones" || path === "terrain.marks";
  }

  name(key) {
    if (this.list) return this.path;
    this.names ??= new Map();
    let path = this.names.get(key);
    if (path === undefined) this.names.set(key, (path = `${this.path}.${key}`));
    return path;
  }

  get(target, key) {
    if (key === RAW) return target;
    const value = target[key];
    if (typeof key === "symbol" || typeof value === "function") return value;
    if (this.world.reader !== null) this.world.reader.note(this.row, this.list ? this.path : this.name(key));
    if (value === undefined) {
      if (this.labels && key === "label") { const [, group, name] = this.path.split("."); return this.world.ports.page?.input?.labelOf?.(group, name) ?? null; }
      if (key === "params" && target.kind === "scripted") return this.book.field(this.row, (target.params = {}), this.name(key), false);
      if (this.path === "bones" && this.grows && key !== "then" && key !== "toJSON") return this.book.field(this.row, (target[key] = {}), this.name(key), false);
      return undefined;
    }
    if (value === null || typeof value !== "object" || ArrayBuffer.isView(value)) return value;
    return this.book.field(this.row, value, this.list ? this.path : this.name(key), this.list || Array.isArray(value));
  }

  ownKeys(target) {
    if (this.world.reader !== null) this.world.reader.whole(this.row, this.path);
    return Reflect.ownKeys(target);
  }

  set(target, key, value) {
    if (typeof key === "symbol") { target[key] = value; return true; }
    const next = this.world.plain(value);
    if (next === undefined) return this.deleteProperty(target, key);
    const before = target[key];
    if (this.world.quiet || (same(before, next) && (next !== null || key in target))) return true;
    this.world.mayWrite(this.row, this.name(key));
    target[key] = next;
    if (this.list) this.world.wrote(this.row, this.path, undefined, target);
    else this.world.wrote(this.row, this.name(key), before, next);
    return true;
  }

  deleteProperty(target, key) {
    if (this.world.quiet || !(key in target)) return true;
    this.world.mayWrite(this.row, this.name(key));
    const back = this.list ? undefined : this.world.authoredAt(this.row, this.name(key));
    if (back !== undefined) target[key] = back; else delete target[key];
    this.world.wrote(this.row, this.name(key), undefined, this.list ? target : back);
    return true;
  }
}

const VECS = {
  feetPosition: (world, row, t) => world.putFeet(row, t),
  scale: (world, row, t) => world.putSize(row, t),
  velocity: (world, row, t) => world.askVelocity(row, t),
  angularVelocity: (world, row, t) => world.askSpin(row, t),
};
const TURN = {
  get(t, key) {
    if (key in t || typeof key === "symbol") return t[key];
    const row = t.ofRow, c = row === undefined ? null : row, at = "xyzw".indexOf(key);
    return c !== null && at >= 0 && key.length === 1 ? c[at] : undefined;
  },
};

class VecTraps {
  constructor(world, row, put) { this.world = world; this.row = row; this.put = put; }
  set(t, key, v) { if (this.world.quiet) return true; t[key] = v; this.put(this.world, this.row, t); return true; }
}

class EulerTraps {
  constructor(world, row) { this.world = world; this.row = row; }
  get(t, key) {
    if (key.length === 1) { const at = "xyzw".indexOf(key); if (at >= 0) return this.world.columns.turn[this.row.num * 4 + at]; }
    return t[key];
  }
  set(t, key, v) { if (this.world.quiet) return true; t[key] = v; this.world.putTurn(this.row, t); return true; }
}

const frozenTurn = (q, o) => Object.freeze({ x: q[o], y: q[o + 1], z: q[o + 2], w: q[o + 3], ...quatToEuler(q[o], q[o + 1], q[o + 2], q[o + 3]) });
const account = (name, other) => (world, row) => (row.account === null ? other : row.account[name] ?? other);

export const READ = Object.assign(Object.create(null), {
  id: (world, row) => row.name,
  objectId: (world, row) => row.data.objectId ?? row.name,
  place: (world, row) => row.place,
  state: (world, row) => world.book.root(row, "state", true),
  session: (world, row) => (row.session ??= {}),
  tags: (world, row) => (row.data.tags === undefined ? NONE : world.book.root(row, "tags", false)),
  name: (world, row) => row.data.name ?? null,
  feetPosition: (world, row) => world.book.vec(row, "feetPosition"),
  velocity: (world, row) => world.book.vec(row, "velocity"),
  angularVelocity: (world, row) => world.book.vec(row, "angularVelocity"),
  scale: (world, row) => world.book.vec(row, "scale"),
  rotation: (world, row) => world.book.euler(row),
  yaw: (world, row) => world.eulerOf(row).yaw,
  worldFeetPosition(world, row) { world.noteRow(row); world.poseOf(row, POSE, world.drawnMode); return { x: POSE[0], y: POSE[1], z: POSE[2] }; },
  worldRotation(world, row) { world.noteRow(row); world.poseOf(row, POSE, world.drawnMode); return frozenTurn(POSE, 3); },
  effectiveScale: (world, row) => world.scaleOf(row),
  bounds: (world, row) => world.boundsOf(row),
  visible: (world, row) => row.data.visible ?? true,
  parent: (world, row) => (row.parent === null ? null : world.handle(row.parent)),
  children: (world, row) => (row.children.length === 0 ? NONE : row.children.map((c) => world.handle(c))),
  controller: (world, row) => row.data.controller ?? null,
  controlling: (world, row) => (row.controls === null || !row.controls.alive ? null : world.handle(row.controls)),
  grounded: (world, row) => row.touch?.grounded ?? false,
  groundNormal: (world, row) => { const n = row.touch?.normal; return n ? { x: n[0], y: n[1], z: n[2] } : null; },
  touching: (world, row) => ({ wallLeft: row.touch?.wallLeft ?? false, wallRight: row.touch?.wallRight ?? false, ceiling: row.touch?.ceiling ?? false }),
  liquid(world, row) { const l = world.ports.physics?.liquid?.(row) ?? row.liquid; return { in: l?.in ?? false, level: l?.level ?? null }; },
  overlapping: (world, row) => (world.ports.physics?.overlapping?.(row) ?? NONE).map((r) => world.handle(r)),
  forces: (world, row) => world.book.root(row, "forces", true),
  anim: (world, row) => world.book.root(row, "anim", true),
  mixer: (world, row) => world.book.root(row, "anim", true),
  bones: (world, row) => world.book.root(row, "bones", true),
  behavior: (world, row) => world.scriptsOf(row),
  behaviorHealth: (world, row) => (row.health === null ? undefined : { broken: [...row.health.values()] }),
  lifetime: (world, row) => (row.dieAt === Infinity ? undefined : Math.max(0, row.dieAt - world.timeOf(row.place))),
  template: (world, row) => row.data["~template"],
  audience: (world, row) => row.data.audience ?? "near",
  visibility: (world, row) => row.data.visibility ?? null,
  scope: (world, row) => row.data.scope ?? "world",
  retention: (world, row) => row.data.retention ?? "current",
  simulatedBy: (world, row) => (row.data.simulatedBy === "platform" ? "platform" : world.ports.rooms?.simulatedBy ? world.ports.rooms.simulatedBy(row) : row.runs ? world.clientId : null),
  sleeping: (world, row) => world.ports.physics?.sleeping?.(row) ?? null,
  awake(world, row) { const s = world.ports.physics?.sleeping?.(row); return s === undefined || s === null ? null : !s; },
  measure: (world, row) => world.ports.physics?.measure?.(row) ?? null,
  triangles(world, row) { const t = world.ports.draw?.triangles?.(row); return t ? (t.indices?.length ?? t.positions.length) / 3 : null; },
  skeleton: (world, row) => world.skeletonOf(row),
  destination: (world, row) => (row.data.state?.link === undefined ? null : { onlineCount: null }),
  env(world, row) { world.poseOf(row, POSE); return world.envAt(world.placeRow(row.place), POSE[0], POSE[1], POSE[2]); },
  spectating: (world, row) => row.data.spectating ?? false,
  arrival: (world, row) => row.account?.arrival,
  displayName: account("displayName", null), userId: account("userId", null), portraitUrl: account("portraitUrl", null),
  isLocal: account("isLocal", false), isEditor: account("isEditor", false), isGodMode: account("isGodMode", false), isGuest: account("isGuest", false), isTestAccount: account("isTestAccount", false),
  party: (world, row) => (row.kind === "player" ? world.services.social.partyOf(row) : world.book.any(row, "party")), partyMembership: (world, row) => (row.kind === "player" ? world.services.social.partyOf(row) : null),
  guild: (world, row) => (row.kind === "player" ? world.services.social.guildOf(row) : world.book.any(row, "guild")), mail: (world, row) => (row.kind === "player" ? world.services.social.mailOf(row) : world.book.any(row, "mail")),
  vector: (world, row) => { const its = world.book.any(row, "vector"); return typeof its === "object" && its !== null ? its.svg : its; },
  outfit: (world, row) => row.account?.outfit ?? world.book.any(row, "outfit"),
  preferredFov: account("preferredFov", null), friends: account("friends", NONE), saved: account("saved", NONE), wisps: account("wisps", NONE), den: account("den", null), invitedBy: account("invitedBy", null), region: account("region", null), pocket: account("pocket", NONE),
  latencyMs: (world, row) => (row.account?.isLocal ? world.ports.rooms?.latencyMs ?? null : null),
  inputHeld(world, row) { world.noteRow(); return row.account?.isLocal ? world.ports.page?.busy?.() ?? false : false; },
  talking: (world, row) => row.account?.talking ?? false,
  reduceMotion: (world, row) => (row.account?.isLocal ? world.ports.page?.settings?.reduceMotion ?? false : false),
  reduceFlashing: (world, row) => (row.account?.isLocal ? world.ports.page?.settings?.reduceFlashing ?? false : false),
  audio: (world, row) => world.audioOf(row),
  target: (world, row) => (row.kind === "camera" ? world.cameraTarget() : world.book.any(row, "target")),
  view: (world, row) => (row.kind === "camera" ? world.lookOf() : world.book.any(row, "view")),
});

export const WRITE = Object.assign(Object.create(null), {
  feetPosition: (world, row, v) => world.putFeet(row, v),
  worldFeetPosition: (world, row, v) => world.putWorldFeet(row, v),
  rotation: (world, row, v) => world.putTurn(row, v),
  yaw(world, row, v) { const e = world.eulerOf(row); world.putTurn(row, { yaw: v, pitch: e.pitch, roll: e.roll }); },
  scale: (world, row, v) => world.putSize(row, v),
  velocity: (world, row, v) => world.askVelocity(row, v),
  angularVelocity: (world, row, v) => world.askSpin(row, v),
  parent: (world, row, v) => world.putParent(row, v),
  place: (world, row, v) => { world.transfer(row, v, null); },
  lifetime: (world, row, v) => world.putLifetime(row, v),
  session: (world, row, v) => { row.session = v ?? {}; },
  mixer: (world, row, v) => world.putRoot(row, "anim", v),
  controlling(world, row, v) { if (row.controls !== null) world.putRoot(row.controls, "controller", null); if (v) world.putRoot(world.rowFrom(v), "controller", row.id); },
  behavior: (world, row, v) => world.putRoot(row, "behavior", v === null ? [] : v),
  simulatedBy(world, row, v) { if (v !== null && v !== "platform") throw new Error('simulatedBy takes "platform" or null'); world.putRoot(row, "simulatedBy", v ?? undefined); },
});

for (const name of ["id", "objectId", "worldRotation", "effectiveScale", "bounds", "children", "grounded", "groundNormal", "touching", "liquid", "overlapping", "behaviorHealth", "sleeping", "awake", "measure", "triangles", "skeleton", "destination", "env", "arrival", "displayName", "userId", "portraitUrl", "isLocal", "isEditor", "isGodMode", "isGuest", "latencyMs", "inputHeld", "talking"])
  WRITE[name] = () => { throw new Error(`${name} is read-only`); };

const HIDDEN = new Set(["lifetime", "measure", "triangles", "skeleton", "env"]);
const LISTED = ["id", "tags", "feetPosition", "rotation", "scale", "state", "place"];

class EntityTraps {
  constructor(book, row) { this.book = book; this.world = book.world; this.row = row; }

  get(target, key) {
    if (key === ROW) return this.row;
    if (typeof key === "symbol") return undefined;
    const read = READ[key];
    if (read !== undefined) { if (this.world.reader !== null) this.world.reader.note(this.row, key); return read(this.world, this.row); }
    return this.book.any(this.row, key);
  }

  set(target, key, value) {
    if (typeof key === "symbol") return true;
    if (!this.row.alive) return true;
    this.world.mayWrite(this.row, key);
    const write = WRITE[key];
    if (write !== undefined) write(this.world, this.row, value);
    else this.world.putRoot(this.row, key, value);
    return true;
  }

  deleteProperty(target, key) {
    if (key === "state" || key === "tags" || key === "anim" || key === "forces" || key === "bones") this.world.putRoot(this.row, key, key === "tags" ? [] : {});
    else if (key === "parent") this.world.putParent(this.row, null);
    else if (key === "lifetime") this.world.putLifetime(this.row, null);
    else this.world.putRoot(this.row, key, undefined);
    return true;
  }

  has(target, key) { return key === ROW || (typeof key === "string" && (key in READ || key in this.row.data)); }
  ownKeys() { return [...new Set([...LISTED, ...Object.keys(this.row.data)])].filter((k) => !k.startsWith("~") && !HIDDEN.has(k)); }
  getOwnPropertyDescriptor(target, key) { return this.has(target, key) && typeof key === "string" && !HIDDEN.has(key) ? { value: this.get(target, key), writable: true, enumerable: true, configurable: true } : undefined; }
}

export class Book {
  constructor(world) {
    this.world = world;
    this.fields = new WeakMap();
  }

  field(row, value, path, list) {
    let view = this.fields.get(value);
    if (view === undefined) this.fields.set(value, (view = new Proxy(value, new FieldTraps(this, row, path, list))));
    return view;
  }

  any(row, key) {
    if (this.world.reader !== null) this.world.reader.note(row, key);
    const value = row.data[key];
    if (value === null || typeof value !== "object" || ArrayBuffer.isView(value)) return value;
    return this.field(row, value, key, Array.isArray(value));
  }

  root(row, key, grows) {
    let value = row.data[key];
    if (value === undefined || value === null) { if (!grows) return value; value = row.data[key] = {}; }
    return this.field(row, value, key, Array.isArray(value));
  }

  vec(row, key) {
    const world = this.world, c = world.columns, o = row.num * 3;
    if (key === "feetPosition" && world.drawnMode) return { x: c.drawnFeet[o], y: c.drawnFeet[o + 1], z: c.drawnFeet[o + 2] };
    const from = key === "feetPosition" ? c.feet : key === "velocity" ? c.velocity : key === "angularVelocity" ? c.spin : c.size;
    const views = (row.poseView ??= {}), old = views[key];
    if (old !== undefined && old.x === from[o] && old.y === from[o + 1] && old.z === from[o + 2]) return old.view;
    const values = { x: from[o], y: from[o + 1], z: from[o + 2] }, traps = old?.traps ?? new VecTraps(world, row, VECS[key]);
    views[key] = { x: values.x, y: values.y, z: values.z, traps, view: new Proxy(values, traps) };
    return views[key].view;
  }

  euler(row) {
    const world = this.world;
    if (world.drawnMode) { const q = world.columns.drawnTurn, o = row.num * 4; return { ...quatToEuler(q[o], q[o + 1], q[o + 2], q[o + 3]) }; }
    const e = world.eulerOf(row), old = row.eulerView;
    if (old !== null && old.yaw === e.yaw && old.pitch === e.pitch && old.roll === e.roll) return old.view;
    const values = { yaw: e.yaw, pitch: e.pitch, roll: e.roll }, traps = old?.traps ?? new EulerTraps(world, row);
    row.eulerView = { ...values, traps, view: new Proxy(values, traps) };
    return row.eulerView.view;
  }

  entity(row) { return new Proxy({}, new EntityTraps(this, row)); }
}

const own = (get, extra = {}) => ({ get, ownKeys: () => [], getOwnPropertyDescriptor: () => undefined, ...extra });

export function objectsOf(world, place) {
  return new Proxy({}, {
    get(t, key) {
      if (key === Symbol.iterator) return function* () { for (const row of world.rows(place.id)) yield world.handle(row); };
      if (typeof key === "symbol") return undefined;
      world.noteList();
      const row = world.named(key, place.id);
      return row !== null && row.place === place.id ? world.handle(row) : undefined;
    },
    set(t, key, spec) { const row = world.named(key, place.id); if (row !== null && row.place === place.id) world.destroy(row.id); if (spec !== null && spec !== undefined) world.spawn({ ...spec, id: key }, null, place); return true; },
    deleteProperty(t, key) { const row = world.named(key, place.id); if (row !== null) world.destroy(row.id); return true; },
    has: (t, key) => typeof key === "string" && world.named(key, place.id)?.place === place.id,
    ownKeys: () => [...world.rows(place.id)].map((row) => row.name),
    getOwnPropertyDescriptor(t, key) { const row = world.named(key, place.id); return row ? { value: world.handle(row), enumerable: true, configurable: true, writable: true } : undefined; },
  });
}

function tilesOf(world, place) {
  const tileAt = (x, y) => { const ground = world.ground(place.id); ground.ready(); return ground.tiles?.at(+x, +y) ?? place.data["~tiles"]?.[`${x},${y}`] ?? null; };
  return new Proxy({}, own((t, x) => new Proxy({}, own((u, y) => tileAt(x, y), {
    set(u, y, id) { world.setPath(place, `~tiles.${x},${y}`, id === 0 || id === null ? 0 : id); return true; },
    deleteProperty(u, y) { world.setPath(place, `~tiles.${x},${y}`, undefined); return true; },
  }))));
}

function voxelsOf(world, place) {
  const cells = () => { world.ground(place.id).ready(); return world.ground(place.id).cells; }, of = (p) => (p === undefined ? cells() : world.ground(p).ready() && world.ground(p).cells);
  const calls = {
    solid: (x, y, z) => cells()?.solid(x, y, z) ?? null,
    raycast: (origin, direction, options = {}) => of(options.place)?.raycast(origin, direction, options) ?? null,
    fill: (min, max, material, opts = {}) => of(opts.place)?.fill(min, max, material, opts.state ?? 0) ?? false,
    query: (options) => cells()?.query({ center: world.running ? world.feetOf(world.running.row) : { x: 0, y: 0, z: 0 }, ...options }) ?? [],
    interact(x, y, z) { const c = cells(), id = c?.get(x, y, z) ?? null; if (id === null) return false; c.behave(id, "onInteract", x, y, z, world.running ? world.handle(world.running.row) : null); return true; },
    read: (min, max) => cells().read(min, max),
    stamp(source, cell, more) {
      const c = cells(), known = typeof source === "string" ? place.data.terrain?.structures?.find((one) => one.id === source) : undefined;
      if (!c) return false;
      return c.stamp(c.dataOf(known?.template ?? (typeof source === "string" ? { kind: "builder", source } : { kind: "serialized", data: source })), cell, more);
    },
  };
  return new Proxy(calls, own((t, x) => calls[x] ?? new Proxy({}, own((u, y) => new Proxy({}, own((v, z) => cells()?.get(+x, +y, +z) ?? null, {
    set(v, z, id) { cells()?.put(+x, +y, +z, id); return true; },
    deleteProperty(v, z) { cells()?.put(+x, +y, +z, null); return true; },
  }))))));
}

function fieldsOf(world, place) {
  const ground = () => world.ground(place.id);
  const layer = (name, side) => new Proxy({}, {
    get(t, key) { const chunk = place.data.fields?.[name]?.[side]?.[key]; return chunk === undefined ? undefined : world.book.field(place, chunk, `fields.${name}.${side}.${key}`, false); },
    set(t, key, chunk) { const old = place.data.fields?.[name]?.[side]?.[key]; world.setPath(place, `fields.${name}.${side}.${key}`, chunk === null ? undefined : { ...world.plain(chunk), version: (old?.version ?? 0) + 1 }); return true; },
    deleteProperty(t, key) { world.setPath(place, `fields.${name}.${side}.${key}`, undefined); return true; },
    has: (t, key) => place.data.fields?.[name]?.[side]?.[key] !== undefined,
    ownKeys: () => Object.keys(place.data.fields?.[name]?.[side] ?? {}),
    getOwnPropertyDescriptor(t, key) { const value = this.get(t, key); return value === undefined ? undefined : { value, enumerable: true, configurable: true, writable: true }; },
  });
  const made = new Map();
  return new Proxy({}, {
    get(t, name) {
      if (typeof name === "symbol") return undefined;
      if (!made.has(name)) made.set(name, { runtime: layer(name, "runtime"), authored: layer(name, "authored"), grid: world.gridOf(), changes: (at = 0) => ground().chunksSince(name, at) });
      return made.get(name);
    },
    ownKeys: () => Object.keys(place.data.fields ?? {}),
    getOwnPropertyDescriptor(t, key) { return place.data.fields?.[key] === undefined ? undefined : { value: this.get(t, key), enumerable: true, configurable: true }; },
  });
}

function terrainOf(world, place) {
  const ground = () => world.ground(place.id);
  const calls = {
    heightAt: (x, z) => ground().heightAt(x, z),
    materialAt: (x, z) => ground().dominantAt(x, z),
    colorAt: (x, y, z, normal) => ground().colourAt(x, y, z, normal),
    scatterIn: (min, max) => world.scatterIn(place, min, max),
    stroke: (field, brush) => ground().stroke(field, brush),
  };
  return new Proxy({}, {
    get(t, key) {
      if (calls[key] !== undefined) return calls[key];
      if (typeof key === "symbol") return undefined;
      if (key === "spacing") return ground().kind === "off" ? null : ground().spacing;
      if (key === "runtimeEdits") return world.runtimeEdits(place);
      const terrain = world.book.root(place, "terrain", true);
      if ((key === "marks" || key === "materials") && place.data.terrain[key] === undefined) place.data.terrain[key] = {};
      return terrain[key];
    },
    set(t, key, value) { world.book.root(place, "terrain", true)[key] = value; return true; },
    deleteProperty(t, key) { if (key === "runtimeEdits") world.clearEdits(place); else delete world.book.root(place, "terrain", true)[key]; return true; },
    has: (t, key) => key in calls || key in (place.data.terrain ?? {}),
    ownKeys: () => Object.keys(place.data.terrain ?? {}),
    getOwnPropertyDescriptor(t, key) { return place.data.terrain?.[key] === undefined ? undefined : { value: this.get(t, key), enumerable: true, configurable: true, writable: true }; },
  });
}

function atmosphereOf(world, place) {
  const root = () => world.book.root(place, "atmosphere", true);
  return new Proxy({}, {
    get(t, key) { if (key === "sunState") return world.sunState(place); if (key === "timeOfDay") return world.hourIn(place); if (key === RAW) return place.data.atmosphere; return root()[key]; },
    set(t, key, value) { if (key === "timeOfDay" && place.data.atmosphere?.cycle) root().cycle = { frozen: value }; else root()[key] = value; return true; },
    deleteProperty(t, key) { delete root()[key]; return true; },
    has: (t, key) => key === "sunState" || key in (place.data.atmosphere ?? {}),
    ownKeys: () => Object.keys(place.data.atmosphere ?? {}),
    getOwnPropertyDescriptor(t, key) { return place.data.atmosphere?.[key] === undefined ? undefined : { value: root()[key], enumerable: true, configurable: true, writable: true }; },
  });
}

const DEFAULTS = { gravity: { x: 0, y: -9.81, z: 0 }, tickBase: 30, damping: 0, acoustics: {}, fieldConfig: {}, policy: {}, worldBounds: {}, defaultSpawnPoint: { x: 0, y: 0, z: 0 }, defaultSpawnRotation: {} };

function scopeTraps(world, row, parts, defaults) {
  return {
    get(t, key) {
      if (key === ROW) return row;
      if (typeof key === "symbol") return undefined;
      if (world.reader !== null) world.reader.note(row, key);
      const part = parts[key];
      if (part !== undefined) return part();
      if (row.data[key] === undefined && defaults[key] !== undefined) { row.data[key] = plain(defaults[key]); return typeof defaults[key] === "object" ? world.book.any(row, key) : row.data[key]; }
      return world.book.any(row, key);
    },
    set(t, key, value) {
      if (parts[key] !== undefined && !["state", "atmosphere", "terrain", "timeScale", "camera", "defaultPlace"].includes(key)) throw new Error(`${row.kind}.${key} cannot be assigned`);
      world.putRoot(row, key, value === null || value === undefined ? world.authoredAt(row, key) : value);
      return true;
    },
    deleteProperty(t, key) { world.putRoot(row, key, key === "state" ? {} : world.authoredAt(row, key)); return true; },
    has: (t, key) => typeof key === "string" && (key in parts || key in row.data || key in defaults),
    ownKeys: () => [...new Set([...Object.keys(parts), ...Object.keys(row.data)])].filter((k) => !k.startsWith("~")),
    getOwnPropertyDescriptor(t, key) { return typeof key === "string" && this.has(t, key) ? { value: this.get(t, key), enumerable: true, configurable: true, writable: true } : undefined; },
  };
}

export function placeHandle(world, row) {
  const objects = objectsOf(world, row), terrain = terrainOf(world, row), atmosphere = atmosphereOf(world, row), voxels = voxelsOf(world, row), tiles = tilesOf(world, row), fields = fieldsOf(world, row);
  return new Proxy({}, scopeTraps(world, row, {
    id: () => row.id, name: () => row.data.name ?? row.id,
    players: () => world.playerHandles(row.id), playerCount: () => world.countPlayers(row.id),
    objects: () => objects, terrain: () => terrain, atmosphere: () => atmosphere, voxels: () => voxels, tiles: () => tiles, fields: () => fields,
    state: () => world.book.root(row, "state", true),
    timeScale: () => row.data.timeScale ?? 1,
    owner: () => row.data.owner ?? null,
    mintedFrom: () => row.data.mintedFrom,
  }, DEFAULTS));
}

export function worldHandle(world) {
  const row = world.root;
  const places = new Proxy({}, {
    get(t, key) {
      if (key === Symbol.iterator) return function* () { for (const name of world.placeNames()) yield world.placeView(name); };
      return typeof key === "string" && world.hasPlace(key) ? world.placeView(key) : undefined;
    },
    set(t, key, def) { if (def === null || def === undefined) world.dropPlace(key); else world.makePlace(key, world.plain(def)); return true; },
    deleteProperty(t, key) { world.dropPlace(key); return true; },
    has: (t, key) => typeof key === "string" && world.hasPlace(key),
    ownKeys: () => world.placeNames(),
    getOwnPropertyDescriptor: (t, key) => (world.hasPlace(key) ? { value: world.placeView(key), enumerable: true, configurable: true, writable: true } : undefined),
  });
  const camera = new Proxy({}, {
    get(t, key) {
      if (key === "forward") return world.viewForward();
      if (key === "fov") return world.view.fov;
      if (key === "aspect") { const s = world.ports.draw?.stats?.()?.size ?? world.ports.page?.size?.(); return s ? s.width / s.height : 16 / 9; }
      if (key === "insetRight") return 0;
      return typeof key === "symbol" ? undefined : world.book.root(row, "camera", true)[key];
    },
    set(t, key, value) { world.book.root(row, "camera", true)[key] = value; return true; },
    deleteProperty(t, key) { delete world.book.root(row, "camera", true)[key]; return true; },
    has: (t, key) => key in (row.data.camera ?? {}),
    ownKeys: () => Object.keys(row.data.camera ?? {}),
    getOwnPropertyDescriptor(t, key) { return row.data.camera?.[key] === undefined ? undefined : { value: this.get(t, key), enumerable: true, configurable: true, writable: true }; },
  });
  const assets = new Proxy({}, {
    get: (t, key) => (typeof key === "string" ? world.assetFacts(key) : undefined),
    has: (t, key) => typeof key === "string" && world.asset(key) !== undefined,
    ownKeys: () => Object.keys(world.site.assets ?? {}),
    getOwnPropertyDescriptor: (t, key) => (world.asset(key) === undefined ? undefined : { value: world.asset(key), enumerable: true, configurable: true }),
    set() { throw new Error("ctx.world.assets is read-only on a converted site"); },
  });
  return new Proxy({}, scopeTraps(world, row, {
    state: () => world.book.root(row, "state", true),
    camera: () => camera, places: () => places, assets: () => assets,
    players: () => world.playerHandles(null), playerCount: () => world.countPlayers(null), onlineCount: () => world.countPlayers(null),
    mode: () => "live", version: () => null, id: () => world.site.id ?? null, address: () => null,
    date: () => new Date(world.wallNow()).toISOString().slice(0, 10),
    settling: () => world.settling, files: () => world.fileNames(),
    defaultPlace: () => row.data.defaultPlace ?? "main",
  }, { inputs: { actions: {}, axes: {} }, engine: {}, passThrough: {}, routing: {}, ui: {}, player: {}, godMode: {}, creatorTabs: [], buyables: {} }));
}

export const stateOf = (row, path) => valueAt(row.data, path);
export const isPlainMap = isMap;
