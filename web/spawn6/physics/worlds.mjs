import { desk, room as numbers, bytes, loadEngine, ballOf, boxOf, capsuleOf } from "./engine.mjs";
import { turnOf } from "./shapes.mjs";
import { Asker, moverOf, optionsOf, reachOf, wayOf, v3, xyz, list } from "./asks.mjs";

const KIND = { static: 0, kinematic: 1, dynamic: 2 }, LOCK = { x: 8, y: 16, z: 32, rotX: 64, rotY: 128, rotZ: 256 }, RECORD = 20;
const four = (q) => ({ x: q[0], y: q[1], z: q[2], w: q[3] });

class Vec {
  constructor(body, name, keys) { this.body = body; this.name = name; for (const key of keys) Object.defineProperty(this, key, { enumerable: true, get: () => body[name][key], set: (v) => { if (body[name][key] === v) return; body[name][key] = v; body.wrote(name); } }); Object.defineProperties(this, { body: { enumerable: false }, name: { enumerable: false } }); }
}

class PhysicsBody {
  #world; #slot; #views = {}; #passes = []; #asleep = false;
  constructor(world, slot, spec) {
    this.#world = world; this.#slot = slot;
    const q = turnOf(spec.rotation), inner = { position: xyz(v3(spec.position)), rotation: four(q), velocity: xyz(v3(spec.velocity)), angularVelocity: xyz(v3(spec.angularVelocity)) };
    Object.defineProperty(this, "inner", { value: { ...inner, wrote: (name) => world.wrote(slot, name, this) } });
    for (const [name, keys] of [["position", "xyz"], ["rotation", "xyzw"], ["velocity", "xyz"], ["angularVelocity", "xyz"]]) {
      this.#views[name] = new Vec(this.inner, name, [...keys]);
      Object.defineProperty(this, name, { enumerable: true, get: () => this.#views[name], set: (v) => { const to = name === "rotation" ? four(turnOf(v)) : xyz(v3(v)), at = this.inner[name]; let same = true; for (const key of keys) if (at[key] !== to[key]) { at[key] = to[key]; same = false; } if (!same) this.inner.wrote(name); } });
    }
    Object.defineProperty(this, "slot", { value: slot });
    this.body = spec.body ?? "dynamic"; this.collider = spec.collider;
  }
  get sleeping() { return this.#asleep; }
  set sleeping(v) { this.#asleep = Boolean(v); if (v) desk.engine.yard_sleep(this.#world.yard, this.#slot); else desk.engine.yard_wake(this.#world.yard, this.#slot); }
  get passThrough() { return this.#passes; }
  set passThrough(v) { this.#passes = Object.freeze([...v]); const n = numbers(v.length); this.#passes.forEach((b, i) => { n[i] = b.slot; }); desk.engine.yard_strangers(this.#world.yard, this.#slot, v.length); }
  read(n, at) {
    const { position: p, rotation: q, velocity: v, angularVelocity: w } = this.inner;
    p.x = n[at]; p.y = n[at + 1]; p.z = n[at + 2]; q.x = n[at + 3]; q.y = n[at + 4]; q.z = n[at + 5]; q.w = n[at + 6]; v.x = n[at + 7]; v.y = n[at + 8]; v.z = n[at + 9]; w.x = n[at + 10]; w.y = n[at + 11]; w.z = n[at + 12];
  }
  rest(isAsleep) { this.#asleep = isAsleep; }
}

const forgets = typeof FinalizationRegistry === "undefined" ? null : new FinalizationRegistry((yard) => desk.engine?.yard_drop(yard));

export class PhysicsWorld {
  constructor(options) {
    this.gravity = options.gravity === undefined ? xyz([0, -9.81, 0]) : xyz(v3(options.gravity));
    this.bodies = new Map();
    this.owners = [];
    this.yard = -1;
    this.weight = null;
    if (desk.engine !== null) this.open();
  }

  open() {
    this.weight = [this.gravity.x, this.gravity.y, this.gravity.z];
    this.yard = desk.engine.yard_new(...this.weight);
    forgets?.register(this, this.yard);
    this.asker = new Asker(this.yard, (part) => this.owners[part]);
  }

  ready() { if (this.yard < 0) { if (desk.engine === null) throw new Error("createWorld: the physics engine is still loading here; write await createWorld(…)"); this.open(); } return desk.engine; }

  add(spec) {
    const engine = this.ready(), kind = KIND[spec.body ?? "dynamic"], shape = spec.collider ?? "box", radius = spec.radius ?? 0.5;
    if (kind === undefined) throw new Error(`createWorld: no body ${JSON.stringify(spec.body)}`);
    let part = 0;
    if (shape === "box") { const s = v3(spec.size ?? { x: 1, y: 1, z: 1 }); part = boxOf(s[0] / 2, s[1] / 2, s[2] / 2); } else if (shape === "sphere") part = ballOf(radius); else if (shape === "capsule") part = capsuleOf(Math.max(0, (spec.height ?? 2) / 2 - radius), radius); else throw new Error(`createWorld: no collider ${JSON.stringify(shape)}`);
    if (part === 0) throw new Error("createWorld: a body needs a size above zero");
    const n = numbers(), q = turnOf(spec.rotation);
    n.set(v3(spec.position), 0); n.set(q, 3);
    const slot = engine.yard_body(this.yard, kind), body = new PhysicsBody(this, slot, { ...spec, collider: shape }), m = numbers();
    m.fill(0, 0, 11); m[6] = 1; m[7] = spec.friction ?? 0.5; m[8] = spec.restitution ?? 0;
    this.owners[engine.yard_part(this.yard, slot, part, 0, false) - 1] = body;
    engine.yard_weigh(this.yard, slot, spec.mass ?? 0, spec.density ?? 1, false);
    const f = numbers();
    f.fill(0, 0, 7); f[0] = spec.linearDamping ?? 0; f[1] = spec.angularDamping ?? 0; f[2] = spec.gravityScale ?? 1;
    let lock = 0;
    for (const axis of spec.lockedAxes ?? []) { if (LOCK[axis] === undefined) throw new Error(`createWorld: no axis ${JSON.stringify(axis)}`); lock |= LOCK[axis]; }
    engine.yard_body_facts(this.yard, slot, lock);
    this.bodies.set(slot, body);
    if (spec.velocity || spec.angularVelocity) this.wrote(slot, "velocity", body);
    if (spec.passThrough) body.passThrough = spec.passThrough;
    return body;
  }

  wrote(slot, name, body) {
    if (this.bodies.get(slot) !== body) return;
    const { position: p, rotation: q, velocity: v, angularVelocity: w } = body.inner, n = numbers();
    if (name === "position" || name === "rotation") { n[0] = p.x; n[1] = p.y; n[2] = p.z; n[3] = q.x; n[4] = q.y; n[5] = q.z; n[6] = q.w; desk.engine.yard_place(this.yard, slot); } else { n[0] = v.x; n[1] = v.y; n[2] = v.z; n[3] = w.x; n[4] = w.y; n[5] = w.z; desk.engine.yard_speed(this.yard, slot); }
    body.rest(false);
  }

  step(dt = 1 / 60) {
    const engine = this.ready(), g = this.gravity, was = this.weight;
    if (g.x !== was[0] || g.y !== was[1] || g.z !== was[2]) { was[0] = g.x; was[1] = g.y; was[2] = g.z; engine.yard_gravity(this.yard, g.x, g.y, g.z); }
    const n = numbers(engine.yard_step(this.yard, dt, Math.max(1, Math.round(dt * 120))));
    for (let i = 0, at = 2; i < n[0]; i++, at += RECORD) { const body = this.bodies.get(n[at]); if (body !== undefined) { body.read(n, at + 1); body.rest(n[at + 14] === 1 && !body.walks); } }
  }

  save(into, bodies) {
    const engine = this.ready(), isInto = into instanceof Uint8Array, only = isInto ? bodies : into, n = numbers(only?.length ?? 0);
    only?.forEach((body, i) => { n[i] = body.slot; });
    if (only?.length === 0) return isInto ? 0 : new Uint8Array(0);
    const count = engine.yard_save(this.yard, only?.length ?? 0), from = bytes(count);
    if (!isInto) return from.slice();
    if (into.length < count) throw new RangeError(`save: ${count} bytes do not fit in ${into.length}`);
    into.set(from);
    return count;
  }

  restore(from, bodies) {
    const engine = this.ready();
    bytes(from.length).set(from);
    const n = numbers(bodies?.length ?? 0);
    bodies?.forEach((body, i) => { n[i] = body.slot; });
    if (!engine.yard_restore(this.yard, bodies?.length ?? 0)) throw new Error("restore: these bytes are not a whole save of this world");
    for (const [slot, body] of this.bodies) { const isAsleep = engine.yard_read(this.yard, slot); body.read(numbers(), 0); body.rest(Boolean(isAsleep)); }
  }

  remove(body) {
    if (this.bodies.get(body?.slot) !== body) return;
    this.bodies.delete(body.slot);
    this.owners.forEach((owner, part) => { if (owner === body) this.owners[part] = undefined; });
    desk.engine.yard_body_drop(this.yard, body.slot);
  }

  skips(options) { const ignored = new Set(list(options.ignoreEntities)), out = []; if (ignored.size > 0) this.owners.forEach((owner, part) => { if (ignored.has(owner)) out.push(part + 1); }); return out; }

  raycast(origin, direction, asked) {
    this.ready();
    const options = optionsOf(asked), way = wayOf(direction), answer = ({ owner, distance, normal, position }) => ({ position: xyz(position), normal: xyz(normal), distance, id: null, body: owner });
    const hits = way === null ? [] : this.asker.cast(v3(origin), way, reachOf(options), options, this.skips(options)).map(answer);
    if (options.verdict) return { hit: hits[0] ?? null, hits, verdict: { queryable: true, pendingColliders: [], pendingColliderCount: 0, terrain: null } };
    return options.multiple ? hits : hits[0] ?? null;
  }

  overlapPoint(point, options = {}) { this.ready(); return { objects: [...this.asker.overlap(ballOf(options.radius ?? 0.001), v3(point), [0, 0, 0, 1], options, this.skips(options))], approximate: [], terrain: null }; }
  overlapSegment(a, b, options = {}) { this.ready(); return { objects: [...this.asker.segment(v3(a), v3(b), options.radius ?? 0, options, this.skips(options), null)], approximate: [], terrain: null }; }
  mover(options) { const { body } = options; return { ...moverOf(null, null, null), ...(body ? { capsuleRadius: body.radius ?? 0.35 } : {}) }; }
  passed(options) { const skips = this.skips(options); if (options.body) this.owners.forEach((owner, part) => { if (owner === options.body) skips.push(part + 1); }); return skips; }
  traverseCheck(from, to, options = {}) { this.ready(); return this.asker.traverse(v3(from), v3(to), this.mover(options), this.passed(options), () => undefined, options.includeDynamicBodies ? "all" : "static"); }
  jumpCheck(from, to, options) { this.ready(); return this.asker.jump(v3(from), v3(to), { speed: options.speed, jumpSpeed: options.jumpSpeed, gravity: Math.hypot(this.gravity.x, this.gravity.y, this.gravity.z) }, this.mover(options), this.passed(options), () => "body", options.includeDynamicBodies ? "all" : "static"); }
}

export function createWorld(options = {}) {
  const world = new PhysicsWorld(options);
  Object.defineProperty(world, "then", { configurable: true, value: (done, fail) => loadEngine().then(() => { world.ready(); delete world.then; done(world); }).catch(fail) });
  return world;
}
