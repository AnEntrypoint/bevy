import { desk, room as numbers, ballOf, boxOf, capsuleOf } from "./engine.mjs";
import { arc } from "./ties.mjs";

const HIT = 9, REACH = 200, BODIES = { all: 0, static: 1, dynamic: 2, standing: 3 }, UP = [0, 1, 0], STEP = 0.3, CLIMB = 45, RADIUS = 0.35, HEIGHT = 1.9, PACE = 0.1;
const v3 = (v) => (Array.isArray(v) ? [v[0] ?? 0, v[1] ?? 0, v[2] ?? 0] : [v?.x ?? 0, v?.y ?? 0, v?.z ?? 0]);
const xyz = (v) => ({ x: v[0], y: v[1], z: v[2] });
const idOf = (v) => (v !== null && typeof v === "object" ? v.id : v);
const list = (v) => (v === undefined || v === null ? [] : Array.isArray(v) ? v : [v]);

export function toShape(options) {
  const { shape: asked } = options, named = typeof asked === "object" && asked !== null ? ["sphere", "capsule", "box"].find((kind) => asked[kind] !== undefined) : undefined, shape = named === undefined ? asked : named === "sphere" ? { kind: named, radius: asked.sphere?.radius ?? asked.sphere } : { ...asked[named], kind: named }, kind = typeof shape === "string" ? shape : shape?.kind ?? shape?.type, radius = shape?.radius ?? options.radius ?? 0;
  if (kind === undefined && shape) throw new Error(`raycast: no shape ${JSON.stringify(shape)}`);
  if (kind === undefined) return radius > 0 ? { shape: ballOf(radius), low: radius, turn: null } : null;
  if (kind === "sphere") return { shape: ballOf(radius || 0.5), low: radius || 0.5, turn: shape.rotation };
  if (kind === "capsule") { const half = (shape.height ?? 1) / 2, r = radius || 0.5; return { shape: capsuleOf(half, r), low: half + r, turn: shape.rotation }; }
  if (kind === "box") { const h = shape.halfExtents ? v3(shape.halfExtents) : v3(shape.size ?? { x: 1, y: 1, z: 1 }).map((v) => v / 2); return { shape: boxOf(...h), low: h[1], turn: shape.rotation }; }
  throw new Error(`raycast: no shape ${JSON.stringify(kind)}`);
}

export class Asker {
  constructor(yard, owner, land = null) { this.yard = yard; this.owner = owner; this.land = land; }

  begin(options, skips) {
    const { engine } = desk;
    if (skips.length > 0) { numbers(skips.length).set(skips); engine.yard_skip(this.yard, skips.length); } else engine.yard_skip(this.yard, 0);
    if (options.bodies !== undefined && BODIES[options.bodies] === undefined) throw new Error(`no bodies ${JSON.stringify(options.bodies)}`);
    engine.yard_filter(BODIES[options.bodies] ?? 0, options.includeSensors === true, options.ground === true, options.minSize ?? 0);
  }

  cast(from, way, most, options, skips, passes = null) {
    const swept = toShape(options), { land } = this, isLaid = swept !== null && land?.isBlocky === true && options.terrain !== false && options.bodies !== "dynamic";
    if (isLaid) land.along(from, way, most, swept.low);
    this.begin(isLaid ? { ...options, ground: true } : options, skips);
    const n = numbers(), many = options.multiple === true || options.verdict === true || passes !== null;
    n[0] = from[0]; n[1] = from[1]; n[2] = from[2]; n[3] = way[0]; n[4] = way[1]; n[5] = way[2];
    const t = swept?.turn; n[6] = t?.x ?? 0; n[7] = t?.y ?? 0; n[8] = t?.z ?? 0; n[9] = t?.w ?? 1;
    const count = desk.engine.yard_ray(this.yard, swept?.shape ?? 0, most, many), r = numbers(count * HIT), hits = [];
    for (let i = 0, at = 0; i < count; i++, at += HIT) {
      const owner = isLaid && land.parts.has(r[at] - 1) ? null : this.owner(r[at] - 1);
      if (owner === undefined || (owner !== null && passes !== null && !passes(owner))) continue;
      hits.push({ owner, distance: r[at + 1], normal: [r[at + 2], r[at + 3], r[at + 4]], position: [r[at + 5], r[at + 6], r[at + 7]] });
      if (!options.multiple && !options.verdict) break;
    }
    if (this.land !== null && !isLaid && options.terrain !== false && options.bodies !== "dynamic") {
      const least = hits.length > 0 && !options.multiple ? hits[0].distance : most, hit = this.land.ray(from, way, least, swept?.low ?? 0);
      if (hit !== null) { hits.push({ owner: null, distance: hit.distance, normal: hit.normal, position: from.map((v, k) => v + way[k] * hit.distance - (k === 1 ? swept?.low ?? 0 : 0)) }); hits.sort((a, b) => a.distance - b.distance); }
    }
    return hits;
  }

  overlap(shape, at, turn, options, skips, passes = null) {
    this.begin(options, skips);
    const n = numbers();
    n[0] = at[0]; n[1] = at[1]; n[2] = at[2]; n[3] = turn[0]; n[4] = turn[1]; n[5] = turn[2]; n[6] = turn[3];
    const count = desk.engine.yard_overlap(this.yard, shape), r = numbers(count), owners = new Set();
    for (let i = 0; i < count; i++) { const owner = this.owner(r[i] - 1); if (owner !== undefined && (passes === null || passes(owner))) owners.add(owner); }
    return owners;
  }

  segment(a, b, radius, options, skips, passes) {
    const way = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], long = Math.hypot(...way), mid = a.map((v, k) => v + way[k] / 2);
    return this.overlap(capsuleOf(long / 2, Math.max(radius, 0.001)), mid, long > 1e-9 ? arc(UP, way.map((v) => v / long)) : [0, 0, 0, 1], options, skips, passes);
  }

  floor(x, z, top, depth, options, skips) {
    const hits = this.cast([x, top, z], [0, -1, 0], depth, options, skips);
    return hits.length === 0 ? null : hits[0];
  }

  traverse(from, to, mover, skips, name, bodies) {
    const { maxStep, maxSlopeDeg, capsuleRadius: r, capsuleHeight: tall } = mover, options = { bodies }, params = { ...mover }, dx = to[0] - from[0], dz = to[2] - from[2], run = Math.hypot(dx, dz), count = Math.max(1, Math.ceil(run / PACE)), done = (more) => ({ traversable: false, approximate: [], params, ...more });
    let last = this.floor(from[0], from[2], from[1] + maxStep + 0.05, tall + maxStep, options, skips);
    if (last === null) return done({ reason: this.land?.kind === "off" || this.land === null ? "gap" : "terrain_unloaded", blockedAt: xyz(from), detail: { drop: tall } });
    let y = last.position[1], from0 = y, back = 0;
    const flat = run > 1e-6 ? [dx / run, 0, dz / run] : [1, 0, 0], slope = Math.tan((maxSlopeDeg * Math.PI) / 180);
    for (let i = 1; i <= count; i++) {
      const x = from[0] + (dx * i) / count, z = from[2] + (dz * i) / count, at = { x, y, z }, hit = this.floor(x, z, y + tall * 0.9, tall * 0.9 + maxStep + 1, options, skips);
      if (hit === null) return done({ reason: "gap", blockedAt: at, detail: { drop: maxStep + 1 } });
      const now = hit.position[1], rise = now - y, steep = (Math.acos(Math.max(-1, Math.min(1, hit.normal[1]))) * 180) / Math.PI;
      if (rise > maxStep + 1e-3) return done({ reason: "riser_exceeds_autostep", blockedAt: at, blockedBy: name(hit.owner), detail: { riser: rise, maxStep } });
      if (-rise > maxStep + 1e-3) return done({ reason: "gap", blockedAt: at, detail: { drop: -rise } });
      if (steep > maxSlopeDeg + 0.5 && steep < 89) { back += run / count; if (back > r || now - from0 > maxStep) return done({ reason: "slope_exceeds_max", blockedAt: at, blockedBy: name(hit.owner), detail: { slopeDeg: steep, maxSlopeDeg } }); } else { back = 0; from0 = now; }
      const low = now + maxStep + r, above = this.cast([x, low, z], UP, Math.max(0, tall - maxStep - 2 * r), { ...options, radius: r * 0.9 }, skips);
      if (above.length > 0) return done({ reason: "ceiling", blockedAt: at, blockedBy: name(above[0].owner), detail: { clearance: above[0].position[1] - now, requiredClearance: tall } });
      const wall = this.cast([x - (dx * 1) / count, low, z - (dz * 1) / count], flat, run / count, { ...options, radius: r * 0.9 }, skips).find((h) => h.normal[1] < slope && h.normal[1] < 0.7);
      if (wall !== undefined) return done({ reason: "riser_exceeds_autostep", blockedAt: at, blockedBy: name(wall.owner), detail: { riser: tall, maxStep } });
      y = now; last = hit;
    }
    if (to[1] < y - maxStep - 0.5) return done({ reason: "destination_below_floor", blockedAt: xyz(to), detail: { drop: y - to[1] } });
    return { traversable: true, approximate: [], params };
  }

  jump(from, to, { speed, jumpSpeed, gravity }, mover, skips, name, bodies, paths = null) {
    const options = { bodies }, find = (p) => this.floor(p[0], p[2], p[1] + mover.maxStep + 0.05, mover.capsuleHeight + mover.maxStep + 1, options, skips), a = find(from), b = find(to), run = Math.hypot(to[0] - from[0], to[2] - from[2]), apex = (jumpSpeed * jumpSpeed) / (2 * gravity);
    const params = { speed, jumpSpeed, gravity, capsuleRadius: mover.capsuleRadius, capsuleHeight: mover.capsuleHeight, maxStep: mover.maxStep, body: mover.body }, floor = (hit) => (hit === null ? null : { top: hit.position[1], by: name(hit.owner) ?? "terrain" });
    const out = { reachable: false, floorFrom: floor(a), floorTo: floor(b), run, apex, approximate: [], params };
    if (a === null || b === null) return { ...out, reason: a === null ? "no_floor_at_from" : "no_floor_at_to" };
    out.rise = b.position[1] - a.position[1];
    const judge = (rise, run) => {
      if (rise > apex + mover.maxStep) return { reachable: false, reason: "rise_exceeds_apex", short: rise - apex + Math.max(0, run - (speed * jumpSpeed) / gravity) };
      const time = (jumpSpeed + Math.sqrt(Math.max(0, jumpSpeed * jumpSpeed - 2 * gravity * Math.min(rise, apex)))) / gravity, maxRun = speed * time;
      return maxRun + 1e-6 < run ? { reachable: false, time, maxRun, reason: "run_exceeds_reach", short: run - maxRun } : { reachable: true, time, maxRun };
    };
    const { short, ...got } = judge(out.rise, run), moves = paths?.(a.owner, b.owner, { run, rise: out.rise, floors: { from, to }, judge });
    return { ...out, ...got, ...(moves ? { mover: moves } : {}) };
  }
}

export const moverOf = (spec, scale, body) => {
  const s = scale ?? [1, 1, 1], step = spec?.autostep;
  return { maxStep: step === false ? 0 : step?.maxHeight ?? STEP * s[1], maxSlopeDeg: spec?.maxSlopeClimbAngle ?? CLIMB, capsuleRadius: (spec?.capsule?.radius ?? RADIUS) * s[0], capsuleHeight: (spec?.capsule?.height ?? HEIGHT) * s[1], body };
};

export const optionsOf = (options) => (typeof options === "number" ? { distance: options } : options ?? {});
export const reachOf = (options) => options.distance ?? options.maxDistance ?? REACH;
export function wayOf(direction) { const v = v3(direction), n = Math.hypot(...v); return n > 1e-12 ? v.map((k) => k / n) : null; }
export { v3, xyz, idOf, list };
