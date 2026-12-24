import { desk, room as numbers } from "./engine.mjs";
import { bodySpec, piecesOf } from "./shapes.mjs";
import { Land } from "./land.mjs";
import { Ties, arc } from "./ties.mjs";
import { Ragdoll } from "./ragdoll.mjs";
import { linkOf, isDoorPath } from "./doors.mjs";
import { layBelts, dropBelts } from "./belts.mjs";
import { Path } from "./paths.mjs";
import { turned, multiplied, eulerToQuat, quatToEuler } from "../world/turn.mjs";

const KIND = { static: 0, kinematic: 1, dynamic: 2, character: 3 }, BLEND = { average: 0, min: 1, multiply: 2, max: 3 };
const LOCK = { x: 8, y: 16, z: 32, rotX: 64, rotY: 128, rotZ: 256 }, SIDE = LOCK.z | LOCK.rotX | LOCK.rotY;
const RECORD = 20, EVENT = 10, FAR = 500, JUMP = 100, RETRY = 15, AROUND = 40, WATER = 1000, FLOATS = 0.8, SUNK = 0.1, CLEAR = 0.014, LOST = 60, REACH = 500, SAME = 1e-4;
const POSE = new Float64Array(7), HOST = new Float64Array(7), SPOT = [0, 0, 0], RAD = Math.PI / 180;
const back = (q) => [-q[0], -q[1], -q[2], q[3]];
const moreThan = (a, b, k) => Math.abs(a - b) > k;
const vec = (v, other) => (v === undefined || v === null ? other : Array.isArray(v) ? v : [v.x ?? 0, v.y ?? 0, v.z ?? 0]);
const samePose = (a, b) => { for (let k = 0; k < 7; k++) if (a[k] !== b[k]) return false; return true; };

class Entry {
  constructor(row, spec) {
    this.row = row; this.spec = spec; this.body = -1; this.host = null; this.guests = null; this.parts = []; this.pose = new Float64Array(7); this.rel = null; this.scale = [1, 1, 1];
    this.pending = false; this.asleep = false; this.flags = 0; this.on = 0; this.normal = [0, 0, 0]; this.inside = null; this.ties = null; this.ragdoll = null; this.forced = false; this.wet = null; this.kind = 0; this.layer = 0; this.up = null; this.mass = null; this.ask = null; this.did = [0, 0, 0]; this.stood = false; this.isHung = false; this.under = 0; this.runs = true; this.far = false; this.high = 1; this.stand = { epoch: -1, x0: 0, x1: 0, y0: 0, y1: 0, z0: 0, z1: 0 };
  }
  get walks() { return this.kind === 3; }
}

export class Room {
  constructor(kit, name, layers) {
    this.kit = kit;
    this.world = kit.world;
    this.name = name;
    this.layers = layers;
    this.gravity = [0, -9.81, 0];
    this.damping = this.world.placeRow?.(name)?.data.damping ?? 0;
    this.readGravity();
    this.yard = desk.engine.yard_new(...this.gravity);
    this.layered = -1;
    this.land = new Land(this.yard, this.world.ground?.(name) ?? null);
    this.entries = new Map();
    this.partOwner = [];
    this.bodyOwner = [];
    this.dirty = new Set();
    this.movers = new Set();
    this.led = new Set();
    this.pending = new Set();
    this.ragdolls = new Set();
    this.ties = new Ties(this);
    this.told = new Map();
    this.ticks = 0;
    this.landAt = 0;
    this.mode = this.world.modeOf?.(name) ?? "3d";
    for (const row of this.world.rows(name)) if (row.alive && row.parent === null) this.layTree(row);
    this.sprites = new Set();
    this.doors = new Set();
    for (const row of this.world.rows(name)) if (row.alive) this.shown(row);
    this.settle();
    this.ties.retry();
  }

  fault(error, row, hook) { if (this.world.fault) this.world.fault(error, { script: this.kit.game?.lines?.[`${row.place}/${row.id}`]?.[0] ?? row.id, hook, line: this.kit.game?.lines?.[`${row.place}/${row.id}`]?.[1], rowId: row.id }); else throw error; }

  readGravity() {
    const g = this.world.placeRow?.(this.name)?.data.gravity;
    if (g === this.asked && g !== undefined && this.at === JSON.stringify(g)) return false;
    this.asked = g;
    this.at = JSON.stringify(g);
    const next = vec(g, [0, -9.81, 0]);
    if (next.every((v, k) => v === this.gravity[k])) return false;
    this.gravity = [...next];
    return true;
  }

  layTree(row) { this.lay(row); for (const child of row.children) if (child.place === this.name) this.layTree(child); }

  hostOf(row, spec) {
    if (spec.body !== "static" && spec.body !== "kinematic") return null;
    let host = null;
    for (let p = row.parent; p !== null; p = p.parent) { const entry = this.entries.get(p.num); if (entry !== undefined && entry.row === p && entry.host === null && entry.ragdoll === null) host = entry; }
    return host;
  }

  lay(row) {
    const spec = row.alive && row.kind !== "camera" && row.kind !== "place" && row.kind !== "world" ? bodySpec(row) : null, was = this.entries.get(row.num);
    if (was !== undefined && (spec === null || was.row !== row)) this.remove(was);
    if (spec === null) return;
    let entry = this.entries.get(row.num);
    const host = this.hostOf(row, spec), kind = host !== null ? 0 : KIND[spec.body];
    if (kind === undefined) { this.fault(new Error(`no physics body ${JSON.stringify(spec.body)}`), row, "physics"); return; }
    if (entry !== undefined && entry.host !== host) { this.remove(entry); entry = undefined; }
    if (entry === undefined) this.entries.set(row.num, (entry = new Entry(row, spec)));
    entry.spec = spec;
    entry.asleep = false;
    entry.runs = row.runs !== false;
    entry.layer = this.layers.of(spec.layer ?? (spec.body === "character" ? "player" : null), (error) => this.fault(error, row, "physics.layer"));
    const s = this.world.scaleOf(row);
    entry.scale = [s.x, s.y, s.z];
    this.world.poseOf(row, POSE);
    const { engine } = desk, acts = kind === 2 && !entry.runs || kind === 3 && !entry.runs || entry.far && kind >= 2 ? 1 : kind;
    if (host === null) {
      if (acts !== 3 || entry.kind !== 3) entry.ask = null;
      entry.kind = acts;
      if (entry.body < 0) {
        numbers().set(POSE, 0);
        entry.body = engine.yard_body(this.yard, acts);
        this.bodyOwner[entry.body] = entry;
      } else {
        engine.yard_body_kind(this.yard, entry.body, acts);
        if (!samePose(POSE, entry.pose)) { numbers().set(POSE, 0); engine.yard_place(this.yard, entry.body); }
        entry.wished = null;
      }
      entry.pose.set(POSE);
      if (kind >= 2) this.movers.add(entry); else this.movers.delete(entry);
      if (acts === 1) this.led.add(entry); else this.led.delete(entry);
    } else { entry.host = host; (host.guests ??= new Set()).add(entry); }
    this.layParts(entry);
    if (host !== null) { if (host.kind === 2) this.weigh(host); return; }
    this.facts(entry);
    if (acts >= 2) {
      const c = this.world.columns, o = row.num * 3;
      if (acts === 2) { const n = numbers(); for (let k = 0; k < 3; k++) { n[k] = c.velocity[o + k]; n[3 + k] = c.spin[o + k]; } engine.yard_speed(this.yard, entry.body); } else this.wish(entry);
    }
    if (row.data.forces !== undefined) this.force(entry);
    if (row.data.joints !== undefined || entry.ties !== null) this.ties.update(entry);
    if (row.data.ragdoll) this.limp(entry);
  }

  layParts(entry) {
    const { engine } = desk, { row, spec, host } = entry, body = host === null ? entry.body : host.body;
    for (const part of entry.parts) { engine.yard_part_drop(this.yard, part); this.partOwner[part - 1] = undefined; }
    entry.parts.length = 0;
    let laid;
    try { laid = piecesOf(this.kit, row, spec, entry.scale); } catch (error) { this.fault(error, row, "physics"); this.pending.delete(entry); return; }
    entry.pending = laid.pending;
    if (laid.pending) this.pending.add(entry); else this.pending.delete(entry);
    if (host !== null) {
      this.world.poseOf(host.row, HOST); this.world.poseOf(row, POSE);
      const q = back(HOST.subarray(3)), at = turned(q, 0, POSE[0] - HOST[0], POSE[1] - HOST[1], POSE[2] - HOST[2], [0, 0, 0]);
      entry.rel = [...at, ...multiplied(q, 0, POSE, 3, [0, 0, 0, 1], 0)];
      entry.pose.set(POSE);
    }
    entry.high = 0;
    for (const piece of laid.pieces) {
      let { at, turn } = piece;
      entry.high = Math.max(entry.high, at[1] * 2);
      if (host !== null) { const r = entry.rel; at = turned(r, 3, at[0], at[1], at[2], [0, 0, 0]).map((v, k) => v + r[k]); turn = multiplied(r, 3, turn, 0, [0, 0, 0, 1], 0); }
      const n = numbers();
      n.set(at, 0); n.set(turn, 3);
      n[7] = spec.friction ?? 0.5; n[8] = spec.restitution ?? 0; n[9] = BLEND[spec.frictionCombine] ?? 0; n[10] = BLEND[spec.restitutionCombine] ?? 0;
      const part = engine.yard_part(this.yard, body, piece.shape, entry.layer, spec.trigger === true);
      if (piece.own) engine.yard_shape_drop(piece.shape);
      if (part === 0) continue;
      entry.parts.push(part);
      this.partOwner[part - 1] = entry;
    }
    if (entry.belts || row.data.spline?.beltSpeed) try { layBelts(this, entry); } catch (error) { this.fault(error, row, "spline.beltSpeed"); }
  }

  weigh(entry) {
    const { spec } = entry, middle = spec.centerOfMass, n = numbers();
    if (middle) n.set(vec(middle).map((v, k) => v * entry.scale[k]), 0);
    desk.engine.yard_weigh(this.yard, entry.body, spec.mass ?? (entry.kind === 3 ? spec.characterMass ?? 70 : 0), spec.density ?? 1, Boolean(middle));
    const m = numbers();
    entry.mass = { volume: m[0], mass: m[1], centerOfMass: { x: m[2], y: m[3], z: m[4] }, inertia: { x: m[5], y: m[8], z: m[10] } };
  }

  facts(entry) {
    const { spec, row } = entry, { engine } = desk;
    this.weigh(entry);
    const n = numbers();
    n[0] = spec.linearDamping ?? this.damping; n[1] = spec.angularDamping ?? this.damping; n[2] = spec.gravityScale ?? 1; n[3] = spec.rollingResistance ?? 0;
    n.set(vec(spec.surfaceVelocity, [0, 0, 0]), 4);
    let lock = this.mode === "2d-side" ? SIDE : 0;
    for (const axis of spec.lockedAxes ?? []) { if (LOCK[axis] === undefined) this.fault(new Error(`no axis ${JSON.stringify(axis)} to lock`), row, "physics.lockedAxes"); lock |= LOCK[axis] ?? 0; }
    engine.yard_body_facts(this.yard, entry.body, lock);
    if (entry.kind === 3) this.stride(entry);
  }

  upOf(entry) {
    const own = entry.spec.up;
    if (own !== undefined && own !== null) { const v = vec(own), n = Math.hypot(...v); if (n > 1e-9) return v.map((k) => k / n); }
    const g = this.gravity, n = Math.hypot(...g);
    return n > 1e-9 ? g.map((k) => -k / n) : [0, 1, 0];
  }

  stride(entry) {
    const { spec } = entry, up = this.upOf(entry), step = spec.autostep, tall = entry.scale[1];
    const was = entry.up;
    entry.up = up;
    entry.leans = up[1] < 0.999999;
    if (was !== null ? was.some((v, k) => moreThan(v, up[k], 1e-9)) : entry.leans) this.tip(entry, was ?? [0, 1, 0], up);
    const m = numbers();
    m.set(up, 0); m[3] = m[4] = m[5] = 0;
    m[6] = spec.offset ?? 0.02;
    m[7] = Math.cos(((spec.maxSlopeClimbAngle ?? 45) + 0.05) * RAD); m[8] = Math.cos(((spec.minSlopeSlideAngle ?? spec.maxSlopeClimbAngle ?? 45) + 0.05) * RAD);
    m[9] = step === false ? 0 : step?.maxHeight ?? 0.3 * tall; m[10] = step === false ? 0 : step?.minWidth ?? 0.1;
    m[11] = spec.snapToGroundDistance === false ? 0 : spec.snapToGroundDistance ?? 0.2;
    m[12] = spec.slideEnabled === false ? 0 : 1; m[13] = spec.applyImpulsesToDynamicBodies === false ? 0 : 1; m[14] = spec.characterMass ?? spec.mass ?? 70;
    desk.engine.yard_walk(this.yard, entry.body);
  }

  tip(entry, from, to) {
    const { row } = entry, { world } = this, turn = arc(from, to), pose = entry.pose, q = multiplied(turn, 0, pose, 3, [0, 0, 0, 1], 0), v = entry.wished ?? [0, 0, 0];
    const held = turned(turn, 0, v[0], v[1], v[2], [0, 0, 0]);
    pose.set(q, 3);
    world.moved(row, pose[0], pose[1], pose[2], ...q);
    numbers().set(q, 0);
    desk.engine.yard_face(this.yard, entry.body);
    if (entry.wished) { const f = this.frame(entry), own = turned(back(f), 0, held[0], held[1], held[2], [0, 0, 0]); entry.ask = [own[0], own[1], own[2]]; world.spun(row, own[0], own[1], own[2], 0, 0, 0); }
  }

  frame(entry) {
    const q = entry.pose, yaw = quatToEuler(q[3], q[4], q[5], q[6]).yaw, level = eulerToQuat(-yaw, 0, 0, [0, 0, 0, 1]);
    return multiplied(q, 3, level, 0, [0, 0, 0, 1], 0);
  }

  takeAsk(entry) { const c = this.world.columns.velocity, o = entry.row.num * 3, a = (entry.ask ??= [0, 0, 0]); a[0] = c[o]; a[1] = c[o + 1]; a[2] = c[o + 2]; }

  wish(entry) {
    if (entry.ask === null) this.takeAsk(entry);
    let [x, y, z] = entry.ask;
    if (entry.isHung && y < 0) y = 0;
    if (entry.leans) { turned(this.frame(entry), 0, x, y, z, SPOT); x = SPOT[0]; y = SPOT[1]; z = SPOT[2]; }
    if (entry.wet !== null && !(entry.spec.density >= WATER)) {
      const short = entry.wet.level - entry.pose[1] - entry.high * FLOATS;
      if (short > 0) y = Math.max(y, Math.min(4, short * 5));
    }
    const w = (entry.wished ??= [NaN, 0, 0]);
    if (w[0] === x && w[1] === y && w[2] === z) return;
    w[0] = x; w[1] = y; w[2] = z;
    entry.asleep = false;
    const n = numbers();
    n[0] = x; n[1] = y; n[2] = z; n[3] = n[4] = n[5] = 0;
    desk.engine.yard_speed(this.yard, entry.body);
  }

  remove(entry) {
    const { engine } = desk;
    this.entries.delete(entry.row.num);
    this.pending.delete(entry); this.movers.delete(entry); this.led.delete(entry);
    this.ties.loosen(entry);
    dropBelts(this, entry);
    entry.ragdoll?.drop();
    if (entry.ragdoll) { this.ragdolls.delete(entry.ragdoll); entry.ragdoll = null; }
    for (const part of entry.parts) { if (entry.host !== null) engine.yard_part_drop(this.yard, part); }
    if (entry.host !== null) { entry.host.guests?.delete(entry); if (entry.host.kind === 2) this.weigh(entry.host); }
    else if (entry.body >= 0) {
      for (const guest of entry.guests ?? []) { for (const part of guest.parts) this.partOwner[part - 1] = undefined; guest.parts.length = 0; this.entries.delete(guest.row.num); if (guest.row.alive) this.dirty.add(guest.row); }
      engine.yard_body_drop(this.yard, entry.body);
      this.bodyOwner[entry.body] = undefined;
    }
    for (const other of entry.inside?.keys() ?? []) { other.inside?.delete(entry); if (entry.spec.trigger) this.world.left(entry.row, other.row); else if (other.spec.trigger) this.world.left(other.row, entry.row); }
    for (const part of entry.parts) this.partOwner[part - 1] = undefined;
    entry.parts.length = 0;
  }

  holder(row) { for (let p = row; p !== null; p = p.parent) { const entry = this.entries.get(p.num); if (entry !== undefined && entry.row === p) return entry.host ?? entry; } return null; }

  end(entry, bone) {
    const of = entry.host ?? entry;
    if (of.ragdoll !== null && !of.ragdoll.empty) { const at = of.ragdoll.bones.find((b) => b.name === bone) ?? of.ragdoll.bones[0]; return { body: at.body, turn: [...at.pose.subarray(3)], scale: [1, 1, 1] }; }
    return of.body < 0 ? null : { body: of.body, turn: [...of.pose.subarray(3)], scale: of.scale };
  }

  shown(row) {
    if (row.data.sprite) this.sprites.add(row); else this.sprites.delete(row);
    if (linkOf(row) !== null) this.doors.add(row); else this.doors.delete(row);
  }

  touch(row, path) {
    if (isDoorPath(path)) this.shown(row);
    const root = path.split(".", 1)[0];
    if (root === "joints") { const entry = this.entries.get(row.num); if (entry?.row === row) this.ties.update(entry); return; }
    if (root === "ragdoll") { const entry = this.entries.get(row.num); if (entry?.row === row) this.limp(entry); return; }
    if (root === "forces") { const entry = this.entries.get(row.num); if (entry?.row === row) this.force(entry); return; }
    if (path.startsWith("physics.up")) { const entry = this.entries.get(row.num); if (entry?.row === row && entry.kind === 3) { entry.spec = bodySpec(row) ?? entry.spec; this.stride(entry); return; } }
    if (root === "sprite") this.shown(row);
    if (root === "scale" || root === "parent") { this.dirtyTree(row); return; }
    if (root === "physics" || root === "primitive" || root === "model" || root === "layout" || root === "collider2d" || root === "sprite" || root === "pivot" || root === "spline" || root === "attachment") this.dirty.add(row);
  }

  dirtyTree(row) { this.dirty.add(row); if (row.place === this.name) this.shown(row); else { this.sprites.delete(row); this.doors.delete(row); } for (const child of row.children) this.dirtyTree(child); }

  settle() {
    for (let round = 0; this.dirty.size > 0 && round < 4; round++) {
      const rows = [...this.dirty];
      this.dirty.clear();
      rows.sort((a, b) => depth(a) - depth(b));
      for (const row of rows) if (!row.alive || row.place === this.name) this.lay(row); else { const entry = this.entries.get(row.num); if (entry?.row === row) this.remove(entry); }
    }
  }

  force(entry) {
    const { row } = entry, forces = row.data.forces ?? {}, { pose, mass } = entry;
    let fx = 0, fy = 0, fz = 0, tx = 0, ty = 0, tz = 0;
    entry.forced = false;
    const com = turned(pose, 3, mass?.centerOfMass.x ?? 0, mass?.centerOfMass.y ?? 0, mass?.centerOfMass.z ?? 0, SPOT), cx = pose[0] + com[0], cy = pose[1] + com[1], cz = pose[2] + com[2];
    for (const key in forces) {
      const one = forces[key];
      if (one === null || one === undefined) continue;
      const f = one.force ?? one, x = f.x ?? 0, y = f.y ?? 0, z = f.z ?? 0, at = one.position, t = one.torque;
      fx += x; fy += y; fz += z;
      if (at) { const ax = (at.x ?? 0) - cx, ay = (at.y ?? 0) - cy, az = (at.z ?? 0) - cz; tx += ay * z - az * y; ty += az * x - ax * z; tz += ax * y - ay * x; entry.forced = true; }
      if (t) { tx += t.x ?? 0; ty += t.y ?? 0; tz += t.z ?? 0; }
    }
    if (entry.wet !== null && mass !== null && entry.kind === 2) {
      const size = Math.max(0.05, Math.cbrt(mass.volume)), share = Math.max(0, Math.min(1, 0.5 + (entry.wet.level - cy) / size)), c = this.world.columns, o = row.num * 3, g = Math.hypot(...this.gravity), drag = mass.mass * share * 1.2;
      fy += WATER * g * mass.volume * share;
      fx -= c.velocity[o] * drag; fy -= c.velocity[o + 1] * (drag + WATER * mass.volume * share * 1.5); fz -= c.velocity[o + 2] * drag;
      tx -= c.spin[o] * mass.inertia.x * share * 2; ty -= c.spin[o + 1] * mass.inertia.y * share * 2; tz -= c.spin[o + 2] * mass.inertia.z * share * 2;
      entry.forced = !entry.asleep;
    }
    if (entry.kind !== 2) return;
    const n = numbers();
    n[0] = fx; n[1] = fy; n[2] = fz; n[3] = tx; n[4] = ty; n[5] = tz;
    desk.engine.yard_force(this.yard, entry.body);
  }

  limp(entry) {
    const spec = entry.row.data.ragdoll;
    if (entry.ragdoll !== null) {
      if (spec === null || spec === undefined) { entry.ragdoll.release(); this.dirty.add(entry.row); } else { entry.ragdoll.spec = spec; }
      return;
    }
    if (spec === null || spec === undefined || entry.host !== null) return;
    const doll = new Ragdoll(this, entry, spec);
    if (doll.empty) { this.pending.add(entry); return; }
    entry.ragdoll = doll;
    this.ragdolls.add(doll);
    for (const part of entry.parts) { desk.engine.yard_part_drop(this.yard, part); this.partOwner[part - 1] = undefined; }
    entry.parts.length = 0;
    this.movers.delete(entry);
    this.ties.loosen(entry);
    this.ties.update(entry);
  }

  sync(row) {
    const entry = this.entries.get(row.num);
    if (entry === undefined || entry.row !== row) { for (const child of row.children) this.sync(child); return; }
    const { world } = this;
    world.poseOf(row, POSE);
    if (samePose(POSE, entry.pose) || entry.ragdoll !== null) return;
    if (entry.host !== null) {
      world.poseOf(entry.host.row, HOST);
      const q = back(HOST.subarray(3)), at = turned(q, 0, POSE[0] - HOST[0], POSE[1] - HOST[1], POSE[2] - HOST[2], [0, 0, 0]), turn = multiplied(q, 0, POSE, 3, [0, 0, 0, 1], 0), r = entry.rel;
      if (at.some((v, k) => moreThan(v, r[k], 1e-6)) || turn.some((v, k) => moreThan(v, r[3 + k], 1e-7))) { this.layParts(entry); if (entry.host.kind === 2) this.weigh(entry.host); }
      entry.pose.set(POSE);
      return;
    }
    const { engine } = desk, { pose } = entry, far = Math.hypot(POSE[0] - pose[0], POSE[1] - pose[1], POSE[2] - pose[2]);
    if (entry.kind === 1 && far > 0 && entry.path === undefined) (entry.path = new Path()).add(this.ticks - 1, pose[0], pose[1], pose[2]);
    if (entry.belts) this.dirty.add(row);
    if (entry.kind === 3 && far === 0) { numbers().set(POSE.subarray(3), 0); engine.yard_face(this.yard, entry.body); pose.set(POSE); if (entry.leans) this.wish(entry); return; }
    else { numbers().set(POSE, 0); if (entry.kind === 1 && far < JUMP * this.world.tickSeconds) engine.yard_send(this.yard, entry.body); else engine.yard_place(this.yard, entry.body); }
    pose.set(POSE);
    if (entry.kind === 1 && far > 0) this.tread(entry);
  }

  tread(entry) { (entry.path ??= new Path()).add(this.ticks, POSE[0], POSE[1], POSE[2]); }

  onBatch(batch) {
    for (const row of batch.destroyed) { this.sprites.delete(row); this.doors.delete(row); const entry = this.entries.get(row.num); if (entry?.row === row) this.remove(entry); this.dirty.delete(row); }
    for (const row of batch.spawned) if (row.place === this.name) { this.dirty.add(row); this.shown(row); }
    for (const row of batch.moved) if (row.place === this.name && (row.children.length > 0 || this.entries.has(row.num))) this.sync(row);
    for (const { row, path } of batch.changed) if (row.place === this.name && typeof path === "string") { if (path === "place") this.dirtyTree(row); else this.touch(row, path); } else if (path === "place") this.dirtyTree(row);
  }

  takeAsked() {
    const { asked } = this.world;
    for (const [list, how] of [[asked.pose, 0], [asked.velocity, 1]]) {
      let kept = 0;
      for (const row of list) {
        if (row.alive && row.place !== this.name) { list[kept++] = row; continue; }
        row.asked = 0;
        const entry = row.alive ? this.entries.get(row.num) : undefined;
        if (entry === undefined || entry.row !== row) continue;
        if (how === 0) this.sync(row);
        else if (entry.host === null && entry.ragdoll === null) {
          if (entry.kind === 3) { this.takeAsk(entry); this.wish(entry); if (entry.asleep) this.strode(entry); }
          else if (entry.kind > 0) { const c = this.world.columns, o = row.num * 3, n = numbers(); for (let k = 0; k < 3; k++) { n[k] = c.velocity[o + k]; n[3 + k] = c.spin[o + k]; } desk.engine.yard_speed(this.yard, entry.body); }
        }
      }
      list.length = kept;
    }
    for (const row of asked.forces) if (row.alive && row.place === this.name) { const entry = this.entries.get(row.num); if (entry?.row === row && entry.host === null) this.force(entry); }
  }

  waters(entry) {
    const { pose } = entry, level = this.land.wet ? this.land.ground.waterAt(pose[0], pose[2]) : null, was = entry.wet, isIn = level !== null && pose[1] < level - 0.02;
    if (isIn) {
      if (was === null) { entry.wet = { level, id: "terrain/water" }; this.world.liquidEntered?.(entry.row, { id: "terrain/water", tags: ["terrain"], level, liquidKind: "water", markKind: "water" }); } else was.level = level;
      if (entry.row.liquid) entry.row.liquid.level = level;
      if (entry.kind === 2 && !entry.asleep) this.force(entry);
    } else if (was !== null) { entry.wet = null; this.world.liquidLeft?.(entry.row, { id: "terrain/water", tags: ["terrain"], level: was.level, liquidKind: "water", markKind: "water" }); this.force(entry); }
    if (entry.kind === 3) this.wish(entry);
  }

  nearPlayers() {
    const players = [...(this.world.players?.(this.name) ?? [])];
    if (players.length === 0) return;
    for (const entry of this.movers) {
      const { pose } = entry, isFar = entry.row.kind !== "player" && !players.some((row) => { const c = this.world.columns.feet, o = row.num * 3; return Math.hypot(c[o] - pose[0], c[o + 1] - pose[1], c[o + 2] - pose[2]) < FAR; });
      if (isFar !== entry.far) { entry.far = isFar; this.dirty.add(entry.row); }
    }
  }

  step(dt) {
    const { engine } = desk, { world, land } = this;
    this.ticks += 1;
    if (this.layered !== this.layers.version) { this.layered = this.layers.version; this.layers.write(numbers()); engine.yard_layers(this.yard); }
    if (this.readGravity()) { engine.yard_gravity(this.yard, ...this.gravity); for (const entry of this.movers) if (entry.kind === 3) this.stride(entry); }
    const damping = world.placeRow?.(this.name)?.data.damping ?? 0;
    if (damping !== this.damping) { this.damping = damping; for (const entry of this.movers) if (entry.kind === 2) this.facts(entry); }
    if (this.ticks % 32 === 1) this.nearPlayers();
    if (this.pending.size > 0 && this.ticks % RETRY === 0) for (const entry of this.pending) if (this.ticks >= (entry.again ?? 0)) { entry.wait = Math.min(600, (entry.wait ?? RETRY) * 2); entry.again = this.ticks + entry.wait; this.dirty.add(entry.row); }
    this.settle();
    if (this.ties.waiting.size > 0) this.ties.retry();
    land.refresh();
    this.takeAsked();
    for (const entry of this.led) this.sync(entry.row);
    let central = null;
    const isStirred = this.landAt !== land.epoch;
    this.landAt = land.epoch;
    for (const entry of this.movers) {
      const isMine = entry.row.runs !== false, turns = entry.runs !== isMine;
      if (turns) this.dirty.add(entry.row);
      if (entry.kind < 2 && !(turns && isMine)) continue;
      if (entry.row.kind === "player" && (central === null || entry.row.local)) central = entry;
      if (entry.asleep && !isStirred) continue;
      if (land.kind !== "off") {
        const p = entry.pose, c = world.columns.velocity, o = entry.row.num * 3, fast = Math.sqrt(c[o] * c[o] + c[o + 1] * c[o + 1] + c[o + 2] * c[o + 2]);
        land.under(entry.stand, p[0], p[1], p[2], 1 + entry.high + Math.min(8, fast * dt * 2));
        if (turns) continue;
        if (land.wet || entry.wet !== null) this.waters(entry);
        if (entry.kind === 3 && land.kind === "heightmap") this.raise(entry);
      }
      if (turns) continue;
      if (entry.kind === 3 && !entry.stood) this.hang(entry);
      if (entry.asleep) continue;
      if (entry.leans) this.wish(entry);
      if (entry.forced) this.force(entry);
    }
    if (this.dirty.size > 0) this.settle();
    for (const doll of this.ragdolls) for (const bone of doll.bones) if (bone.body >= 0 && land.kind !== "off") land.need(bone.pose[0], bone.pose[1], bone.pose[2], 1);
    if (central !== null && land.kind !== "off") land.ahead(central.pose[0], central.pose[1], central.pose[2], AROUND);
    land.sweep(() => { for (const entry of this.movers) if (entry.kind >= 2) land.need(entry.pose[0], entry.pose[1], entry.pose[2], 1 + entry.high); });
    const count = engine.yard_step(this.yard, dt, Math.max(1, Math.round(dt * 120)));
    this.read(numbers(count));
    for (const doll of this.ragdolls) if (!doll.after(dt)) { this.ragdolls.delete(doll); if (doll.entry.ragdoll === doll) { doll.entry.ragdoll = null; if (doll.entry.row.alive) this.dirty.add(doll.entry.row); } }
  }

  hang(entry) {
    const isHung = this.kit.drawn === false && this.pending.size > 0 && !this.hasFloor(entry);
    if (isHung === entry.isHung) return;
    entry.isHung = isHung;
    this.wish(entry);
  }

  hasFloor(entry) {
    const { pose: p, up } = entry;
    return this.asker === undefined || up === null || this.asker.cast([p[0] + up[0] / 2, p[1] + up[1] / 2, p[2] + up[2] / 2], [-up[0], -up[1], -up[2]], REACH, {}, entry.parts).length > 0;
  }

  raise(entry) {
    if (entry.leans || entry.parts.length === 0 || entry.row.parent !== null) return;
    const { pose } = entry, ground = this.land.heightAt(pose[0], pose[2]), deep = ground === null ? 0 : ground - pose[1];
    if (deep <= SUNK) { entry.under = 0; return; }
    if (deep >= entry.high) { entry.under = (entry.flags & 1) !== 0 ? 0 : entry.under + 1; if (entry.under < LOST) return; }
    entry.under = 0;
    pose[1] = ground + CLEAR;
    numbers().set(pose, 0);
    desk.engine.yard_place(this.yard, entry.body);
    this.world.moved(entry.row, pose[0], pose[1], pose[2], pose[3], pose[4], pose[5], pose[6]);
  }

  strides(entry, isOn, on, x, y, z) {
    const { ask } = entry, c = this.world.columns.velocity, o = entry.row.num * 3;
    if (ask === null) return;
    if (entry.leans) { turned(back(this.frame(entry)), 0, x, y, z, SPOT); x = SPOT[0]; y = SPOT[1]; z = SPOT[2]; }
    if (isOn) {
      const owner = on === 0 ? undefined : this.partOwner[on - 1], under = owner?.host ?? owner;
      if (under !== undefined && (under.kind !== 0 || owner.belts || owner.spec.surfaceVelocity !== undefined)) { x = ask[0]; z = ask[2]; }
      if (ask[1] <= 0) y = 0;
    }
    if (!moreThan(x, ask[0], SAME)) x = ask[0]; else if (!moreThan(x, 0, SAME)) x = 0;
    if (!moreThan(y, ask[1], SAME)) y = ask[1]; else if (!moreThan(y, 0, SAME)) y = 0;
    if (!moreThan(z, ask[2], SAME)) z = ask[2]; else if (!moreThan(z, 0, SAME)) z = 0;
    const { did } = entry;
    did[0] = x; did[1] = y; did[2] = z;
    if (c[o] !== x || c[o + 1] !== y || c[o + 2] !== z) this.strode(entry);
  }

  strode({ row, ask, did: [x, y, z] }) { this.world.strode(row, x, y, z, x === ask[0] && y === ask[1] && z === ask[2]); }

  read(n) {
    const { world } = this, bodies = n[0], events = n[1], told = 2 + bodies * RECORD, list = events > 0 ? n.slice(told, told + events * EVENT) : null;
    for (let i = 0, at = 2; i < bodies; i++, at += RECORD) {
      const body = n[at], entry = this.bodyOwner[body];
      if (entry === undefined) continue;
      if (entry instanceof Ragdoll) { entry.read(body, n, at); continue; }
      const { row, pose } = entry;
      if (entry.kind === 1 && !entry.runs) continue;
      let same = true;
      for (let k = 0; k < 7; k++) if (pose[k] !== n[at + 1 + k]) { pose[k] = n[at + 1 + k]; same = false; }
      if (!same) { world.moved(row, pose[0], pose[1], pose[2], pose[3], pose[4], pose[5], pose[6]); if (entry.kind === 1) { POSE.set(pose); this.tread(entry); } }
      if (entry.kind === 2) { entry.asleep = n[at + 14] === 1; world.spun(row, n[at + 8], n[at + 9], n[at + 10], n[at + 11], n[at + 12], n[at + 13]); }
      else if (entry.kind === 3) { entry.asleep = n[at + 14] === 1; if ((n[at + 15] & 1) !== 0) entry.stood = true; this.strides(entry, (n[at + 15] & 1) !== 0, n[at + 16], n[at + 8], n[at + 9], n[at + 10]); this.feel(entry, n[at + 15], n[at + 16], n[at + 17], n[at + 18], n[at + 19]); }
    }
    if (list === null) return;
    for (let at = 0; at < list.length; at += EVENT) this.event(list, at);
  }

  feel(entry, flags, on, x, y, z) {
    const m = entry.normal;
    const under = on === 0 ? null : this.partOwner[on - 1]?.row ?? null;
    if (entry.flags === flags && entry.on === under && !moreThan(m[0], x, 1e-3) && !moreThan(m[1], y, 1e-3) && !moreThan(m[2], z, 1e-3)) return;
    entry.flags = flags; entry.on = under; m[0] = x; m[1] = y; m[2] = z;
    const isOn = (flags & 1) !== 0;
    this.world.touching(entry.row, { grounded: isOn, ceiling: (flags & 2) !== 0, wallLeft: (flags & 4) !== 0, wallRight: (flags & 8) !== 0, normal: isOn ? m : null, on: under });
  }

  event(n, at) {
    const what = n[at], { world, land } = this;
    if (what === 4) { this.ties.broke(n[at + 1], n[at + 2] === 1, n[at + 3], n[at + 4]); return; }
    const a = this.partOwner[n[at + 1]], b = this.partOwner[n[at + 2]], onLand = land.parts.has(n[at + 1]) || land.parts.has(n[at + 2]);
    if (what === 1) {
      const one = a ?? b, other = a === undefined ? undefined : b;
      if (one === undefined || one === other || (other === undefined && !onLand)) return;
      const key = other === undefined ? one.row.num : one.row.num * 67108864 + other.row.num, last = this.told.get(key);
      this.told.set(key, this.ticks);
      if (this.told.size > 8192) this.told.clear();
      if (last !== undefined && this.ticks - last < 3) return;
      const way = a === undefined ? -1 : 1, x = n[at + 6] * way, y = n[at + 7] * way, z = n[at + 8] * way, contact = { position: [n[at + 3], n[at + 4], n[at + 5]], impulse: n[at + 9] };
      if (x !== 0 || y !== 0 || z !== 0) contact.normal = [x, y, z];
      if (other === undefined) contact.terrain = true;
      world.collided(one.row, other?.row ?? null, contact);
      const { rooms } = this.kit.ports ?? {};
      if (rooms?.claim && other !== undefined) for (const [mine, theirs] of [[one, other], [other, one]]) if (theirs.spec.body === "dynamic" && !theirs.runs && mine.runs && (mine.kind === 2 || mine.row.local)) rooms.claim(theirs.row);
      return;
    }
    if (a === undefined || b === undefined || a === b) return;
    const [trigger, other] = a.spec.trigger ? [a, b] : [b, a], count = (trigger.inside?.get(other) ?? 0) + (what === 2 ? 1 : -1);
    if (count > 0) { (trigger.inside ??= new Map()).set(other, count); (other.inside ??= new Map()).set(trigger, count); } else { trigger.inside?.delete(other); other.inside?.delete(trigger); }
    if (what === 2 && count === 1) world.entered(trigger.row, other.row);
    if (what === 3 && count === 0) world.left(trigger.row, other.row);
  }

  stop() { desk.engine.yard_drop(this.yard); this.entries.clear(); }
}

function depth(row) { let n = 0; for (let p = row.parent; p !== null; p = p.parent) n += 1; return n; }

