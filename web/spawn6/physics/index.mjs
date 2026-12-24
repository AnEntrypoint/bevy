import { desk, loadEngine, room as numbers, ballOf } from "./engine.mjs";
import { Room } from "./room.mjs";
import { Asker, moverOf, optionsOf, reachOf, wayOf, v3, xyz, idOf, list } from "./asks.mjs";
import { turned, unturned } from "../world/turn.mjs";

const TERRAIN = "terrain/ground", PLAYER = 1, POSE = new Float64Array(7), NOBODY = [];

class Layers {
  constructor(world) { this.world = world; this.names = new Map([["player", PLAYER]]); this.version = 0; this.told = ""; this.table = {}; }

  read() {
    const table = this.world.root?.data?.passThrough ?? this.world.config?.passThrough ?? {}, told = JSON.stringify(table);
    if (told === this.told) return;
    this.told = told;
    this.table = JSON.parse(told);
    for (const name in this.table) { this.of(name); for (const other of list(this.table[name])) this.of(other); }
    this.version += 1;
  }

  of(name, fail = (error) => { throw error; }) {
    if (name === null || name === undefined) return 0;
    let bit = this.names.get(name);
    if (bit === undefined) {
      if (this.names.size >= 30) { fail(new Error(`more than 30 layers of bodies: ${name}`)); return 0; }
      this.names.set(name, (bit = this.names.size + 1));
      this.version += 1;
    }
    return bit;
  }

  write(n) {
    const masks = new Array(32).fill(0xffffffff), part = (a, b) => { masks[a] = (masks[a] & ~(1 << b)) >>> 0; masks[b] = (masks[b] & ~(1 << a)) >>> 0; };
    if (this.table.player === undefined) part(PLAYER, PLAYER);
    for (const name in this.table) for (const other of list(this.table[name])) part(this.names.get(name), this.names.get(other));
    n.set(masks, 0);
  }
}

function throughTriangle(p, a, b, c, from, way, most) {
  const e1 = [p[b] - p[a], p[b + 1] - p[a + 1], p[b + 2] - p[a + 2]], e2 = [p[c] - p[a], p[c + 1] - p[a + 1], p[c + 2] - p[a + 2]];
  const hx = way[1] * e2[2] - way[2] * e2[1], hy = way[2] * e2[0] - way[0] * e2[2], hz = way[0] * e2[1] - way[1] * e2[0], det = e1[0] * hx + e1[1] * hy + e1[2] * hz;
  if (Math.abs(det) < 1e-12) return -1;
  const sx = from[0] - p[a], sy = from[1] - p[a + 1], sz = from[2] - p[a + 2], u = (sx * hx + sy * hy + sz * hz) / det;
  if (u < 0 || u > 1) return -1;
  const qx = sy * e1[2] - sz * e1[1], qy = sz * e1[0] - sx * e1[2], qz = sx * e1[1] - sy * e1[0], v = (way[0] * qx + way[1] * qy + way[2] * qz) / det;
  if (v < 0 || u + v > 1) return -1;
  const t = (e2[0] * qx + e2[1] * qy + e2[2] * qz) / det;
  return t >= 0 && t <= most ? t : -1;
}

class Physics {
  constructor(kit) {
    this.kit = kit;
    this.world = kit.world;
    this.rooms = new Map();
    this.layers = new Layers(kit.world);
    this.off = null;
    this.offModel = null;
  }

  async ready() {
    await loadEngine(this.kit);
    this.contextOf ??= (await import("../draw/scripted.mjs").catch(() => null))?.contextOf;
    this.kit.contextOf ??= this.contextOf;
    this.open();
  }

  open() {
    this.off ??= this.world.subscribe((batch) => { for (const room of this.rooms.values()) room.onBatch(batch); });
    this.offModel ??= this.kit.draw?.onModel?.((row) => this.rooms.get(row.place)?.dirty.add(row)) ?? null;
  }

  room(place) {
    if (desk.engine === null) return null;
    let room = this.rooms.get(place);
    if (room === undefined) {
      this.open();
      this.layers.read();
      room = new Room(this.kit, place, this.layers);
      room.asker = new Asker(room.yard, (part) => room.partOwner[part], room.land);
      this.rooms.set(place, room);
      room.land.refresh();
    }
    return room;
  }

  step(dt, place) {
    const room = this.room(place);
    if (room === null) throw new Error("the physics engine is not there yet: await physics.ready()");
    if (dt <= 0) return;
    this.layers.read();
    room.step(dt);
  }

  drop(place) { const room = this.rooms.get(place); if (room !== undefined) { room.stop(); this.rooms.delete(place); } }
  end() { for (const place of [...this.rooms.keys()]) this.drop(place); this.off?.(); this.off = null; if (typeof this.offModel === "function") this.offModel(); this.offModel = null; }

  entry(row) { const entry = this.rooms.get(row.place)?.entries.get(row.num); return entry?.row === row ? entry : null; }

  act(name, payload, row) {
    if (name !== "impulse" && name !== "wake" && name !== "settle") return false;
    const asked = payload?.target ?? row, target = asked === row ? row : this.world.row(idOf(asked)), found = target ? this.room(target.place)?.holder(target) ?? null : null;
    if (found === null) return target !== undefined && target !== null;
    const { yard } = this.rooms.get(target.place), { engine } = desk;
    if (name !== "impulse") { if (found.kind === 2) { if (name === "wake") engine.yard_wake(yard, found.body); else engine.yard_sleep(yard, found.body); found.asleep = name === "settle"; } return true; }
    const { impulse, position, angularImpulse } = payload;
    if (found.ragdoll !== null) { found.ragdoll.push(impulse ?? {}, position ?? null); return true; }
    if (!found.runs) { this.kit.ports?.rooms?.claim?.(found.row); return true; }
    if (found.kind === 3) {
      const m = found.mass?.mass || 1, c = this.world.columns.velocity, o = found.row.num * 3;
      this.world.askVelocity(found.row, { x: c[o] + (impulse?.x ?? 0) / m, y: c[o + 1] + (impulse?.y ?? 0) / m, z: c[o + 2] + (impulse?.z ?? 0) / m });
    } else if (found.kind === 2) {
      const n = numbers();
      n.set(v3(impulse), 0); n.set(v3(position), 3); n.set(v3(angularImpulse), 6);
      engine.yard_push(yard, found.body, position !== undefined && position !== null);
      found.asleep = false;
    }
    return true;
  }

  measure(row) { const entry = this.entry(row) ?? (this.room(row.place)?.settle(), this.entry(row)), of = entry?.host ?? entry; return of?.mass ?? null; }
  sleeping(row) { const entry = this.entry(row); return entry === null || entry.kind !== 2 ? null : entry.asleep; }
  overlapping(row) { const inside = this.entry(row)?.inside; return inside ? [...inside.keys()].map((entry) => entry.row) : NOBODY; }
  liquid(row) { const wet = this.entry(row)?.wet ?? null; return wet === null ? null : { in: true, level: wet.level, id: wet.id }; }
  ragdoll(row) { return this.entry(row)?.ragdoll?.out ?? null; }

  skips(room, options, self) {
    const out = [], ignored = [...list(options.ignoreEntities), ...list(options.ignore)], add = (row) => {
      const entry = room.entries.get(row.num);
      if (entry?.row === row) { out.push(...entry.parts); for (const bone of entry.ragdoll?.bones ?? []) out.push(bone.part); }
      for (const child of row.children) add(child);
    };
    if (self && options.ignoreSelf !== false) add(self);
    for (const one of ignored) { const row = this.world.named(idOf(one), room.name); if (row) add(row); }
    if (options.body) { const row = this.world.named(idOf(options.body), room.name); if (row) add(row); }
    return out;
  }

  passes({ tags, anyTags, excludeTags, camera }) {
    const every = list(tags), some = list(anyTags), none = list(excludeTags);
    if (every.length === 0 && some.length === 0 && none.length === 0 && !camera) return null;
    return (entry) => { const has = entry.row.data.tags ?? NOBODY; return !(camera && entry.spec.body === "character") && every.every((t) => has.includes(t)) && (some.length === 0 || some.some((t) => has.includes(t))) && !none.some((t) => has.includes(t)); };
  }

  begun(place, options) { const room = this.room(options.place === undefined ? place : idOf(options.place)); if (room !== null) { room.settle(); room.land.refresh(); } return room; }
  waits(room) { return [...room.pending].map((entry) => entry.row.name); }

  raycast(place, origin, direction, asked, self = null) {
    const options = optionsOf(asked), room = this.begun(place, options), way = wayOf(direction);
    if (room === null) return options.verdict ? { hit: null, hits: [], verdict: { queryable: false, reason: "colliders-not-loaded", message: "the physics engine is not there yet", terrain: null } } : options.multiple ? [] : null;
    const from = v3(origin), most = reachOf(options), wanted = this.passes(options), tagged = list(options.tags).length + list(options.anyTags).length > 0, how = options.hits ?? "colliders", skips = this.skips(room, options, self);
    let hits = way === null || how === "geometry" ? [] : room.asker.cast(from, way, most, { ...options, terrain: !tagged && options.terrain !== false }, skips, wanted).map((hit) => this.told(hit));
    if (way !== null && options.physicsOnly !== true && (how !== "colliders" || options.radius === undefined && options.shape === undefined)) {
      const drawn = this.drawn(room, from, way, most, options, how, wanted, self);
      if (drawn.length > 0) hits = [...hits, ...drawn].sort((a, b) => a.distance - b.distance);
    }
    if (options.verdict) { const pending = this.waits(room); return { hit: hits[0] ?? null, hits: options.multiple ? hits : hits.slice(0, 1), verdict: { queryable: true, pendingColliders: pending, pendingColliderCount: pending.length, terrain: room.land.kind !== "off" } }; }
    return options.multiple ? hits : hits[0] ?? null;
  }

  told({ owner, distance, normal, position }) {
    const out = { position: xyz(position), normal: xyz(normal), distance, id: owner === null ? TERRAIN : owner.row.name };
    if (owner?.pending) out.approximate = true;
    return out;
  }

  drawn(room, from, way, most, options, how, wanted, self) {
    const out = [], { draw } = this.kit, { world } = this, ignored = new Set([...list(options.ignoreEntities), ...list(options.ignore)].map(idOf)), geometry = how !== "colliders";
    const rows = geometry ? world.rows(room.name) : room.sprites;
    for (const row of rows) {
      if (!row.alive || row.data.visible === false || ignored.has(row.id) || ignored.has(row.name) || (row === self && options.ignoreSelf !== false)) continue;
      const { sprite } = row.data;
      if (!sprite && !geometry) continue;
      if (wanted !== null && !wanted({ row, spec: { body: row.data.physics?.body ?? row.data.physics } })) continue;
      world.poseOf(row, POSE);
      const s = world.scaleOf(row);
      if (sprite) {
        const size = Array.isArray(sprite.size) ? sprite.size : typeof sprite.size === "number" ? [sprite.size, sprite.size] : [sprite.size?.x ?? 1, sprite.size?.y ?? 1], [ax, ay] = sprite.anchor ?? [0.5, 0], w = size[0] * s.x, h = size[1] * s.y;
        const flat = Math.hypot(from[0] - POSE[0], from[2] - POSE[2]) || 1, nx = (from[0] - POSE[0]) / flat, nz = (from[2] - POSE[2]) / flat, face = way[0] * nx + way[2] * nz;
        if (Math.abs(face) < 1e-9) continue;
        const t = ((POSE[0] - from[0]) * nx + (POSE[2] - from[2]) * nz) / face, u = (from[0] + way[0] * t - POSE[0]) * nz - (from[2] + way[2] * t - POSE[2]) * nx, v = from[1] + way[1] * t - POSE[1];
        if (t >= 0 && t <= most && u >= -w * ax && u <= w * (1 - ax) && v >= -h * ay && v <= h * (1 - ay)) out.push({ position: xyz(from.map((k, i) => k + way[i] * t)), normal: { x: nx, y: 0, z: nz }, distance: t, id: row.name });
        continue;
      }
      const b = draw?.bounds?.(row);
      if (!b) continue;
      const reach = Math.hypot(...[0, 1, 2].map((k) => Math.max(Math.abs(b.min[k]), Math.abs(b.max[k])))) * Math.max(Math.abs(s.x), Math.abs(s.y), Math.abs(s.z)) * 1.5, dx = POSE[0] - from[0], dy = POSE[1] - from[1], dz = POSE[2] - from[2], along = dx * way[0] + dy * way[1] + dz * way[2];
      if (along < -reach || along - reach > most || dx * dx + dy * dy + dz * dz - along * along > reach * reach) continue;
      const mesh = draw.posed?.(row) ?? draw.triangles?.(row);
      if (!mesh) continue;
      const scale = [s.x, s.y, s.z], start = unturned(POSE, 3, -dx, -dy, -dz, [0, 0, 0]).map((v, k) => v / scale[k]), line = unturned(POSE, 3, ...way, [0, 0, 0]).map((v, k) => v / scale[k]), { positions: p, indices } = mesh, count = (indices ?? p).length / 3;
      let best = most, face = -1;
      const at = (i) => (indices ? indices[i] : i) * 3, total = indices ? count : p.length / 9;
      for (let i = 0; i < total; i++) { const t = throughTriangle(p, at(i * 3), at(i * 3 + 1), at(i * 3 + 2), start, line, best); if (t >= 0) { best = t; face = i; } }
      if (face < 0) continue;
      const [a, c, d] = [at(face * 3), at(face * 3 + 1), at(face * 3 + 2)], e = [0, 1, 2].map((k) => p[c + k] - p[a + k]), f = [0, 1, 2].map((k) => p[d + k] - p[a + k]);
      let normal = turned(POSE, 3, (e[1] * f[2] - e[2] * f[1]) / scale[0], (e[2] * f[0] - e[0] * f[2]) / scale[1], (e[0] * f[1] - e[1] * f[0]) / scale[2], [0, 0, 0]);
      const long = Math.hypot(...normal) || 1, side = normal[0] * way[0] + normal[1] * way[1] + normal[2] * way[2] > 0 ? -1 : 1;
      normal = normal.map((v) => (v * side) / long);
      const hit = { position: xyz(from.map((k, i) => k + way[i] * best)), normal: xyz(normal), distance: best, id: row.name, faceIndex: face }, bone = mesh.boneAt?.(face, hit.position);
      if (bone) hit.bone = bone;
      out.push(hit);
    }
    return out;
  }

  answered(room, owners, onLand) {
    const objects = [];
    let approximate = [];
    for (const entry of owners) { objects.push(this.world.handle?.(entry.row) ?? entry.row); if (entry.pending) approximate.push(entry.row.name); }
    if (approximate.length === 0) approximate = NOBODY;
    return { objects, approximate: [...approximate], terrain: room.land.kind === "off" ? null : onLand };
  }

  overlapPoint(place, point, options = {}, self = null) {
    const room = this.begun(place, options);
    if (room === null) return { objects: [], approximate: [], terrain: null };
    const p = v3(point);
    return this.answered(room, room.asker.overlap(ballOf(options.radius ?? 0.001), p, [0, 0, 0, 1], options, this.skips(room, options, self), this.passes(options)), room.land.inside(...p));
  }

  overlapSegment(place, a, b, options = {}, self = null) {
    const room = this.begun(place, options);
    if (room === null) return { objects: [], approximate: [], terrain: null };
    const p = v3(a), q = v3(b), way = q.map((v, k) => v - p[k]), long = Math.hypot(...way), onLand = room.land.inside(...p) || room.land.inside(...q) || (long > 1e-9 && room.land.ray(p, way.map((v) => v / long), long, options.radius ?? 0) !== null);
    return this.answered(room, room.asker.segment(p, q, options.radius ?? 0, options, this.skips(room, options, self), this.passes(options)), onLand);
  }

  mover(options, self, place = self?.place) {
    const row = options.body ? this.world.named(idOf(options.body), place) : self, spec = row?.data.physics, isBody = row && (spec === "character" || spec?.body === "character"), s = isBody ? this.world.scaleOf(row) : null;
    return moverOf(isBody && typeof spec === "object" ? spec : null, s ? [s.x, s.y, s.z] : null, isBody ? row.id : null);
  }

  named(owner) { return owner === null || owner === undefined ? TERRAIN : owner.row.name; }

  traverseCheck(place, from, to, options = {}, self = null) {
    const room = this.begun(place, options);
    if (room === null) return { traversable: false, reason: "terrain_unloaded", approximate: [], params: this.mover(options, self, place) };
    return { ...room.asker.traverse(v3(from), v3(to), this.mover(options, self, place), this.skips(room, options, self), this.named, options.includeDynamicBodies ? "all" : "static"), approximate: this.waits(room), exact: room.pending.size === 0 };
  }

  jumpCheck(place, from, to, options, self = null) {
    const room = this.begun(place, options);
    if (room === null) return { reachable: false, reason: "terrain_unloaded", approximate: [] };
    return { ...room.asker.jump(v3(from), v3(to), { speed: options.speed, jumpSpeed: options.jumpSpeed, gravity: Math.hypot(...room.gravity) }, this.mover(options, self, place), this.skips(room, options, self), this.named, options.includeDynamicBodies ? "all" : "static"), approximate: this.waits(room), exact: room.pending.size === 0 };
  }
}

export function createPhysics(kit) { return new Physics(kit); }
