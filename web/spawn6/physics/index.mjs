import { isDrawnShape } from "./shapes.mjs";
import { desk, loadEngine, room as numbers, ballOf } from "./engine.mjs";
import { Room } from "./room.mjs";
import { firstDoor, beyond, carried, linkOf } from "./doors.mjs";
import { moverOf as jumpMover } from "./paths.mjs";
import { Asker, toShape, moverOf, optionsOf, reachOf, wayOf, v3, xyz, idOf, list } from "./asks.mjs";
import { turned, unturned } from "../world/turn.mjs";
import { sizeOf } from "../world/size.mjs";

const MOVES = new Set(["dynamic", "kinematic", "character"]), TERRAIN = "terrain/ground", PLAYER = 1, POSE = new Float64Array(7), BONE = new Float64Array(7), NOBODY = [];
const depthOf = ({ through, camera }) => (camera ? -1 : through === undefined || through === true ? 1 : through === false ? 0 : +through || 0);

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

export function throughTriangle(p, a, b, c, from, way, most) {
  const ax = p[a], ay = p[a + 1], az = p[a + 2], ex = p[b] - ax, ey = p[b + 1] - ay, ez = p[b + 2] - az, fx = p[c] - ax, fy = p[c + 1] - ay, fz = p[c + 2] - az, wx = way[0], wy = way[1], wz = way[2];
  const hx = wy * fz - wz * fy, hy = wz * fx - wx * fz, hz = wx * fy - wy * fx, det = ex * hx + ey * hy + ez * hz;
  if (Math.abs(det) < 1e-12) return -1;
  const sx = from[0] - ax, sy = from[1] - ay, sz = from[2] - az, u = (sx * hx + sy * hy + sz * hz) / det;
  if (u < 0 || u > 1) return -1;
  const qx = sy * ez - sz * ey, qy = sz * ex - sx * ez, qz = sx * ey - sy * ex, v = (wx * qx + wy * qy + wz * qz) / det;
  if (v < 0 || u + v > 1) return -1;
  const t = (fx * qx + fy * qy + fz * qz) / det;
  return t >= 0 && t <= most ? t : -1;
}

const GROUP = 64, WORTH = 2 * GROUP, SLACK = 1e-5, boxed = new WeakMap();

function boxesOf(mesh) {
  let held = boxed.get(mesh);
  if (held !== undefined) return held;
  const { positions: p, indices } = mesh, total = indices ? indices.length / 3 : p.length / 9;
  held = new Float64Array(6 * Math.ceil(total / GROUP));
  for (let o = 0, first = 0; o < held.length; o += 6, first += GROUP) {
    const low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity];
    for (let i = first * 3, end = Math.min(total, first + GROUP) * 3; i < end; i++) {
      const v = (indices ? indices[i] : i) * 3;
      for (let k = 0; k < 3; k++) { low[k] = Math.min(low[k], p[v + k]); high[k] = Math.max(high[k], p[v + k]); }
    }
    for (let k = 0; k < 3; k++) { const slack = SLACK * (1 + Math.max(Math.abs(low[k]), Math.abs(high[k])) + high[k] - low[k]); held[o + k] = low[k] - slack; held[o + 3 + k] = high[k] + slack; }
  }
  boxed.set(mesh, held);
  return held;
}

function crosses(box, o, from, way, most) {
  let near = 0, far = most;
  for (let k = 0; k < 3; k++) {
    const slack = SLACK * Math.abs(from[k]), low = box[o + k] - slack, high = box[o + 3 + k] + slack;
    if (way[k] === 0) { if (from[k] < low || from[k] > high) return false; continue; }
    const p = (low - from[k]) / way[k], q = (high - from[k]) / way[k];
    near = Math.max(near, Math.min(p, q));
    far = Math.min(far, Math.max(p, q));
  }
  return !(near > far * (1 + SLACK) + SLACK);
}

export function nearestFace(mesh, from, way, most) {
  const { positions: p, indices } = mesh, total = indices ? indices.length / 3 : p.length / 9;
  const at = (i) => (indices ? indices[i] : i) * 3;
  const boxes = mesh.version !== undefined && total >= WORTH ? boxesOf(mesh) : null, step = boxes === null ? total : GROUP;
  let best = most, face = -1;
  for (let first = 0, o = 0; first < total; first += step, o += 6) {
    if (boxes !== null && !crosses(boxes, o, from, way, best)) continue;
    for (let i = first, end = Math.min(total, first + step); i < end; i++) { const t = throughTriangle(p, at(i * 3), at(i * 3 + 1), at(i * 3 + 2), from, way, best); if (t >= 0) { best = t; face = i; } }
  }
  return { face, distance: best };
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
    this.offModel ??= this.kit.draw?.onModel?.((row) => { if (isDrawnShape(row.data)) this.rooms.get(row.place)?.dirty.add(row); }) ?? null;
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
  end() { for (const place of [...this.rooms.keys()]) this.drop(place); if (this.bench !== undefined) desk.engine.yard_drop(this.bench); this.bench = undefined; this.off?.(); this.off = null; if (typeof this.offModel === "function") this.offModel(); this.offModel = null; }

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

  passed(room, options, self) {
    const rows = new Set(), add = (row) => { if (rows.has(row)) return; rows.add(row); for (const child of row.children) add(child); }, bodyOf = (row) => (row.kind === "player" ? "character" : row.data.physics?.body ?? row.data.physics);
    if (self && options.ignoreSelf !== false) {
      let top = self;
      for (let row = self; bodyOf(row) !== "character" && row.parent; row = row.parent) if (MOVES.has(bodyOf(row.parent))) top = row.parent;
      add(self); add(top);
    }
    for (const one of [...list(options.ignoreEntities), ...list(options.ignore), ...list(options.body)]) { const row = this.world.named(idOf(one), room.name); if (row) add(row); }
    return rows;
  }

  skips(room, options, self, rows = this.passed(room, options, self)) {
    const out = [];
    for (const row of rows) {
      const entry = room.entries.get(row.num);
      if (entry?.row !== row) continue;
      out.push(...entry.parts);
      for (const belt of entry.belts ?? NOBODY) out.push(belt.part);
      for (const bone of entry.ragdoll?.bones ?? NOBODY) out.push(bone.part);
    }
    return out;
  }

  passes({ tags, anyTags, excludeTags, camera }) {
    const every = list(tags), some = list(anyTags), none = list(excludeTags);
    if (every.length === 0 && some.length === 0 && none.length === 0 && !camera) return null;
    return (entry) => { const has = entry.row.data.tags ?? NOBODY; return !(camera && entry.spec.body === "character") && every.every((t) => has.includes(t)) && (some.length === 0 || some.some((t) => has.includes(t))) && !none.some((t) => has.includes(t)); };
  }

  begun(place, options) { const room = this.room(options.place === undefined ? place : idOf(options.place)); if (room !== null) { room.settle(); room.land.refresh(); } return room; }
  undrawn(room) {
    const { draw } = this.kit;
    return [...this.world.rows(room.name)].filter((row) => row.alive && row.data.visible !== false && (row.data.model !== undefined || row.data.primitive !== undefined || row.data.geometry !== undefined) && !draw?.bounds?.(row)).map((row) => row.name);
  }

  paths(room) {
    const { tickSeconds } = this.world, pathOf = (owner) => (owner?.path !== undefined && owner.path.count > 1 ? owner : null);
    return (a, b, facts) => { const from = pathOf(a), to = pathOf(b); return from === null && to === null ? undefined : jumpMover({ from, to, tick: room.ticks, seconds: tickSeconds, ...facts }); };
  }

  waits(room) { return [...room.pending].map((entry) => entry.row.name); }

  raycast(place, origin, direction, asked, self = null) {
    const options = optionsOf(asked), room = this.begun(place, options), way = wayOf(direction);
    if (room === null) return options.verdict ? { hit: null, hits: [], verdict: { queryable: false, reason: "colliders-not-loaded", message: "the physics engine is not there yet", terrain: null } } : options.multiple ? [] : null;
    const hits = way === null ? [] : this.leg(room, v3(origin), way, reachOf(options), options, this.passes(options), self, depthOf(options), null, false);
    for (const hit of hits) hit.objectId = hit.id;
    if (options.verdict) { const pending = this.waits(room); return { hit: hits[0] ?? null, hits: options.multiple ? hits : hits.slice(0, 1), verdict: { queryable: true, pendingColliders: pending, pendingColliderCount: pending.length, terrain: room.land.kind !== "off", ...((options.hits ?? "colliders") === "colliders" ? {} : { pendingGeometry: this.undrawn(room) }) } }; }
    return options.multiple ? hits : hits[0] ?? null;
  }

  leg(room, from, way, most, options, wanted, self, depth, skip, isFar) {
    const tagged = list(options.tags).length + list(options.anyTags).length > 0, how = options.hits ?? "colliders", isLed = depth >= 0 && room.doors.size > 0;
    const passed = this.passed(room, options, self), door = isLed ? firstDoor(this.world, room.doors, from, way, most, skip) : null, reach = door?.distance ?? most;
    let hits = how === "geometry" ? [] : room.asker.cast(from, way, reach, { ...options, terrain: !tagged && options.terrain !== false }, this.skips(room, options, self, passed), wanted).map((hit) => this.told(hit, isFar));
    if (options.physicsOnly !== true && (how !== "colliders" || options.visuals === true || toShape(options) === null)) {
      const drawn = this.drawn(room, from, way, reach, options, how, wanted, passed, isLed, isFar);
      if (drawn.length > 0) hits = [...hits, ...drawn].sort((a, b) => a.distance - b.distance);
    }
    if (door === null || (hits.length > 0 && !options.multiple)) return hits;
    const { row } = door, link = linkOf(row), to = beyond(this.world, row, link, depth), at = from.map((v, k) => v + way[k] * reach);
    if (to.verdict !== undefined) {
      if (options.bodies !== "dynamic" && (wanted === null || wanted({ row, spec: { body: "static" } }))) hits.push({ position: xyz(at), normal: xyz(door.normal), distance: reach, id: isFar ? this.world.farId(row) : row.name, door: { link, verdict: to.verdict, message: to.message } });
      return hits;
    }
    const other = this.begun(to.place, {}), { near, far } = to, keyOf = (one) => this.world.named(idOf(one), room.name)?.id ?? null, ignored = [...list(options.ignoreEntities), ...list(options.ignore)].map(keyOf).filter((one) => one !== null);
    const more = { ...options, ignoreEntities: ignored, ignore: undefined, body: options.body ? keyOf(options.body) ?? undefined : undefined }, id = this.world.site.id ?? null, gone = { id: isFar ? this.world.farId(row) : row.name, link, world: id, exit: to.exit.name };
    for (const hit of this.leg(other, carried(at, near, far), carried(way, near, far, true), most - reach, more, wanted, self, depth - 1, to.exit, isFar || to.place !== room.name)) {
      const { position, normal } = hit;
      hit.far ??= { position, normal };
      hit.position = xyz(carried(v3(position), far, near));
      hit.normal = xyz(carried(v3(normal), far, near, true));
      hit.distance += reach;
      hit.world ??= id;
      if (hit.address === undefined) { const one = this.world.named(hit.id, to.place); hit.durableId = one === null ? null : this.world.farId(one); hit.address = one === null ? `world:${id ?? ""} +${to.place}` : this.world.addressOf(one); }
      hit.doors = [gone, ...(hit.doors ?? NOBODY)];
      hits.push(hit);
    }
    return hits;
  }

  told({ owner, distance, normal, position }, isFar) {
    const out = { position: xyz(position), normal: xyz(normal), distance, id: owner === null ? TERRAIN : isFar ? this.world.farId(owner.row) : owner.row.name };
    if (owner?.pending) out.approximate = true;
    return out;
  }

  brushed(row, mesh, scale, from, way, most, options) {
    const { engine } = desk, { positions: p, indices } = mesh, corners = indices ?? Uint32Array.from({ length: p.length / 3 }, (_, i) => i), n = numbers(p.length + corners.length);
    for (let i = 0; i < p.length; i++) n[i] = p[i] * scale[i % 3];
    n.set(corners, p.length);
    const shape = engine.yard_mesh(p.length / 3, corners.length / 3);
    if (shape <= 0) return null;
    this.bench ??= engine.yard_new(0, 0, 0);
    numbers().set(POSE, 0);
    const body = engine.yard_body(this.bench, 0), m = numbers();
    m.fill(0, 0, 11); m[6] = 1;
    engine.yard_part(this.bench, body, shape, 0, false);
    engine.yard_shape_drop(shape);
    const hit = new Asker(this.bench, () => row).cast(from, way, most, { radius: options.radius, shape: options.shape }, NOBODY)[0] ?? null;
    engine.yard_body_drop(this.bench, body);
    return hit;
  }

  boxed(row, from, way, most, isFar, grow = 0) {
    const b = this.kit.draw?.bounds?.(row) ?? sizeOf(this.world, row);
    if (!b) return null;
    const s = this.world.scaleOf(row), size = [s.x, s.y, s.z], start = unturned(POSE, 3, from[0] - POSE[0], from[1] - POSE[1], from[2] - POSE[2], [0, 0, 0]), line = unturned(POSE, 3, ...way, [0, 0, 0]), low = v3(b.min), high = v3(b.max);
    let near = 0, far = most, side = -1;
    for (let k = 0; k < 3; k++) {
      const a = Math.min(low[k] * size[k], high[k] * size[k]) - grow, c = Math.max(low[k] * size[k], high[k] * size[k]) + grow;
      if (Math.abs(line[k]) < 1e-12) { if (start[k] < a || start[k] > c) return null; continue; }
      const p = (a - start[k]) / line[k], q = (c - start[k]) / line[k];
      if (Math.min(p, q) > near) { near = Math.min(p, q); side = k; }
      far = Math.min(far, Math.max(p, q));
    }
    if (near > far) return null;
    const normal = side < 0 ? way.map((v) => -v) : turned(POSE, 3, ...[0, 1, 2].map((k) => (k === side ? -Math.sign(line[k]) : 0)), [0, 0, 0]);
    return { position: xyz(from.map((v, k) => v + way[k] * near)), normal: xyz(normal), distance: near, id: isFar ? this.world.farId(row) : row.name, approximate: true };
  }

  drawn(room, from, way, most, options, how, wanted, passed, isLed, isFar) {
    const out = [], { draw } = this.kit, { world } = this, geometry = how !== "colliders", seen = options.visuals === true, swept = toShape(options), grow = swept?.low ?? 0;
    const rows = geometry || seen ? world.rows(room.name) : room.sprites;
    for (const row of rows) {
      if (!row.alive || row.data.visible === false || passed.has(row)) continue;
      const { sprite } = row.data;
      if ((!sprite && !geometry && (!seen || room.entries.has(row.num))) || (isLed && room.doors.has(row)) || (!sprite && row.data.model === undefined && row.data.primitive === undefined && row.data.geometry === undefined && row.data.spline === undefined)) continue;
      if (wanted !== null && !wanted({ row, spec: { body: row.data.physics?.body ?? row.data.physics } })) continue;
      world.poseOf(row, POSE);
      const s = world.scaleOf(row);
      if (sprite && swept !== null) continue;
      if (sprite) {
        const size = Array.isArray(sprite.size) ? sprite.size : typeof sprite.size === "number" ? [sprite.size, sprite.size] : [sprite.size?.x ?? 1, sprite.size?.y ?? 1], [ax, ay] = sprite.anchor ?? [0.5, 0], w = size[0] * s.x, h = size[1] * s.y;
        const flat = Math.hypot(from[0] - POSE[0], from[2] - POSE[2]) || 1, nx = (from[0] - POSE[0]) / flat, nz = (from[2] - POSE[2]) / flat, face = way[0] * nx + way[2] * nz;
        if (Math.abs(face) < 1e-9) continue;
        const t = ((POSE[0] - from[0]) * nx + (POSE[2] - from[2]) * nz) / face, u = (from[0] + way[0] * t - POSE[0]) * nz - (from[2] + way[2] * t - POSE[2]) * nx, v = from[1] + way[1] * t - POSE[1];
        if (t >= 0 && t <= most && u >= -w * ax && u <= w * (1 - ax) && v >= -h * ay && v <= h * (1 - ay)) out.push({ position: xyz(from.map((k, i) => k + way[i] * t)), normal: { x: nx, y: 0, z: nz }, distance: t, id: isFar ? this.world.farId(row) : row.name });
        continue;
      }
      const b = geometry ? draw?.bounds?.(row) : null;
      if (!b) { const hit = this.boxed(row, from, way, most, isFar, grow); if (hit !== null) out.push(hit); continue; }
      const reach = Math.hypot(...[0, 1, 2].map((k) => Math.max(Math.abs(b.min[k]), Math.abs(b.max[k])))) * Math.max(Math.abs(s.x), Math.abs(s.y), Math.abs(s.z)) * 1.5 + grow * 2, dx = POSE[0] - from[0], dy = POSE[1] - from[1], dz = POSE[2] - from[2], along = dx * way[0] + dy * way[1] + dz * way[2];
      if (along < -reach || along - reach > most || dx * dx + dy * dy + dz * dz - along * along > reach * reach) continue;
      const mesh = draw.posed?.(row) ?? draw.triangles?.(row);
      if (!mesh) { const hit = this.boxed(row, from, way, most, isFar, grow); if (hit !== null) out.push(hit); continue; }
      const scale = [s.x, s.y, s.z], brush = swept === null ? null : this.brushed(row, mesh, scale, from, way, most, options);
      if (swept !== null) { if (brush !== null) out.push({ position: xyz(brush.position), normal: xyz(brush.normal), distance: brush.distance, id: isFar ? this.world.farId(row) : row.name }); continue; }
      const start = unturned(POSE, 3, -dx, -dy, -dz, [0, 0, 0]).map((v, k) => v / scale[k]), line = unturned(POSE, 3, ...way, [0, 0, 0]).map((v, k) => v / scale[k]), { positions: p, indices } = mesh;
      const { face, distance: best } = nearestFace(mesh, start, line, most), at = (i) => (indices ? indices[i] : i) * 3;
      if (face < 0) continue;
      const [a, c, d] = [at(face * 3), at(face * 3 + 1), at(face * 3 + 2)], e = [0, 1, 2].map((k) => p[c + k] - p[a + k]), f = [0, 1, 2].map((k) => p[d + k] - p[a + k]);
      let normal = turned(POSE, 3, (e[1] * f[2] - e[2] * f[1]) / scale[0], (e[2] * f[0] - e[0] * f[2]) / scale[1], (e[0] * f[1] - e[1] * f[0]) / scale[2], [0, 0, 0]);
      const long = Math.hypot(...normal) || 1, side = normal[0] * way[0] + normal[1] * way[1] + normal[2] * way[2] > 0 ? -1 : 1;
      normal = normal.map((v) => (v * side) / long);
      const hit = { position: xyz(from.map((k, i) => k + way[i] * best)), normal: xyz(normal), distance: best, id: isFar ? this.world.farId(row) : row.name, faceIndex: face }, bone = mesh.boneAt?.(face);
      if (bone && draw.socket(row, bone, BONE)) {
        const own = unturned(BONE, 3, hit.position.x - BONE[0], hit.position.y - BONE[1], hit.position.z - BONE[2], [0, 0, 0]), size = Math.abs(s.x) || 1;
        hit.bone = { name: bone, position: xyz(own.map((v) => v / size)), normal: xyz(unturned(BONE, 3, ...normal, [0, 0, 0])) };
      }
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
    return { ...room.asker.traverse(v3(from), v3(to), this.mover(options, self, place), this.skips(room, options, self), this.named, options.includeDynamicBodies ? "all" : "standing"), approximate: this.waits(room), exact: room.pending.size === 0 };
  }

  jumpCheck(place, from, to, options, self = null) {
    const room = this.begun(place, options);
    if (room === null) return { reachable: false, reason: "terrain_unloaded", approximate: [] };
    return { ...room.asker.jump(v3(from), v3(to), { speed: options.speed, jumpSpeed: options.jumpSpeed, gravity: Math.hypot(...room.gravity) }, this.mover(options, self, place), this.skips(room, options, self), this.named, options.includeDynamicBodies ? "all" : "standing", this.paths(room)), approximate: this.waits(room), exact: room.pending.size === 0 };
  }
}

export function createPhysics(kit) { return new Physics(kit); }
