import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Mesh } from "./meshes.mjs";
import { readColour } from "./colour.mjs";
import { Things, HIDDEN, SHADES, RECEIVES } from "./things.mjs";
import { maker, makers, Shown, where } from "./rows.mjs";
import { MeshGround, bedOf, countOf, reachIn } from "./beds.mjs";
import { dressOf } from "./dress.mjs";
import { moduleOf, deviceNow } from "./pictures.mjs";
import { lodsOf } from "./scripted.mjs";
import { shapeOf, KINDS } from "./shapes.mjs";
import { modelOf, fitOf } from "./models.mjs";
import { cardShape, leanNode, groundTintAt } from "./ground.mjs";
import { scatterOf } from "../world/scatter.mjs";

const { TSL, Matrix4, Vector3, Quaternion } = THREE;
const { wgslFn, varying, positionGeometry, float } = TSL;
const MOST_BLOCK = 128, VARIANTS = 6, SMALL = 1.5, BREEZE = 0.05, RAD = Math.PI / 180;
const APART = ["light", "ui", "fx", "vector", "boxart", "wisp", "path", "room", "spline"], MOST_APART = 4096, FARTHEST = 2048;
class Stray extends Shown {
  constructor(row, data) { super(Object.create(row, { data: { value: data }, children: { value: [] }, parent: { value: null } })); this.host = row; }
  stand(host, matrix) { this.matrix.copy(matrix); this.mask = host.mask; this.isHidden = host.isHidden; this.isUp = true; this.serial++; for (const part of this.parts.values()) { part.place?.(this); part.dress?.(this); } }
}

const feetOf = wgslFn("fn spread_feet() -> vec3<f32> { return world_of(thing_at)[3].xyz; }"), rollOf = wgslFn("fn spread_random() -> f32 { return bitcast<f32>(things[thing_at].facts.z); }"), highOf = wgslFn("fn spread_high(at: vec3<f32>) -> f32 { return clamp(at.y * bitcast<f32>(things[thing_at].facts.w), 0.0, 1.0); }");
let nodes = null;
export function scatterNodes() {
  if (nodes) return nodes;
  const feet = varying(feetOf());
  return (nodes = { id: "scatter", position: feet, random: varying(rollOf()), heightFraction: varying(highOf(positionGeometry)), groundTint: varying(groundTintAt(feetOf().xz)), far: float(0), wind: varying(leanNode(feetOf().xz, float(0.05), float(1), float(1))) });
}

const bits = new DataView(new ArrayBuffer(4));
const bitsOf = (v) => { bits.setFloat32(0, v); return bits.getUint32(0); };
const rollAt = (k, seed) => { let h = Math.imul(k + 1, 0x9e3779b1) ^ Math.imul(seed + 7, 0x85ebca6b); h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d); h ^= h >>> 13; return (h >>> 0) / 4294967296; };

export function windy(shape, wind) {
  const isWritten = Boolean(shape.surface && shape.sways), force = wind?.force ?? (isWritten ? BREEZE : 0);
  if (!force) return isWritten ? { ...shape, sways: false } : shape;
  const many = shape.positions.length / 3, had = shape.surface, surface = new Float32Array(4 * many);
  let top = 1e-3;
  for (let i = 1; i < shape.positions.length; i += 3) top = Math.max(top, shape.positions[i]);
  for (let i = 0; i < many; i++) { surface[4 * i] = had ? had[4 * i] : 1; surface[4 * i + 1] = had ? had[4 * i + 1] : 0; surface[4 * i + 2] = had ? had[4 * i + 2] : 1; surface[4 * i + 3] = Math.min(1, force * 0.5 * (isWritten ? had[4 * i + 3] : (Math.max(0, shape.positions[3 * i + 1]) / top) ** 1.5)); }
  return { ...shape, surface, sways: true };
}

export function parcels(poses, which, template, variants, most = MOST_BLOCK) {
  const kept = [];
  for (let k = 0; k < which.length; k++) if (which[k] === template) kept.push(k);
  let low = Infinity, high = -Infinity, lowZ = Infinity, highZ = -Infinity;
  for (const k of kept) { low = Math.min(low, poses[5 * k]); high = Math.max(high, poses[5 * k]); lowZ = Math.min(lowZ, poses[5 * k + 2]); highZ = Math.max(highZ, poses[5 * k + 2]); }
  const wide = Math.max(8, Math.sqrt(((high - low + 1) * (highZ - lowZ + 1) * 24) / Math.max(1, kept.length))), lists = Array.from({ length: variants }, () => new Map());
  for (const k of kept) { const cells = lists[k % variants], key = Math.floor(poses[5 * k] / wide) + "," + Math.floor(poses[5 * k + 2] / wide); let list = cells.get(key); if (!list) cells.set(key, (list = [])); list.push(k); }
  return lists.map((cells) => { const order = [], blocks = []; for (const list of cells.values()) for (let i = 0; i < list.length; i += most) { const some = list.slice(i, i + most); blocks.push([order.length, some.length]); order.push(...some); } return { order, blocks }; });
}

const at = new Vector3(), turn = new Quaternion(), size = new Vector3(), angles = new THREE.Euler(), up = new Vector3(0, 1, 0);
const read = (v, other) => (v === undefined || v === null ? other : typeof v === "number" ? [v, v, v] : Array.isArray(v) ? v : [v.x ?? other[0], v.y ?? other[1], v.z ?? other[2]]);
export function ownMatrix(spec, isChild) {
  const angle = spec.rotation, p = isChild ? read(spec.feetPosition ?? spec.position, [0, 0, 0]) : [0, 0, 0], r = typeof angle === "number" ? [0, angle, 0] : angle && (angle.yaw ?? angle.pitch ?? angle.roll) !== undefined ? [angle.pitch ?? 0, angle.yaw ?? 0, angle.roll ?? 0] : angle?.w !== undefined ? [angle.x, angle.y, angle.z, angle.w] : read(angle, [0, 0, 0]), s = read(spec.scale, [1, 1, 1]);
  if (r.length === 4) turn.set(...r); else turn.setFromEuler(angles.set(r[0] * RAD, r[1] * RAD, r[2] * RAD, "YXZ"));
  return new Matrix4().compose(at.set(...p), turn, size.set(...s));
}

function drawnOf(spec, line, found = [], matrix = ownMatrix(spec, false)) {
  for (const key of APART) if (spec[key]) found.push({ key, spec, matrix });
  for (const key of ["primitive", "model", "sprite"]) if (spec[key]) found.push({ key, spec, matrix });
  const children = Array.isArray(spec.children) ? spec.children : Object.values(spec.children ?? {});
  for (const child of children) if (child) drawnOf(child, line, found, new Matrix4().multiplyMatrices(matrix, ownMatrix(child, true)));
  return found;
}

const factsOf = (shape) => ({ colours: Boolean(shape.colours), surface: Boolean(shape.surface), glow: Boolean(shape.glow), sways: Boolean(shape.surface && shape.sways !== false), scatter: scatterNodes(), attribute: Boolean(shape.extra?.attribute) });
class Spread {
  constructor(shown, spec) { this.shown = shown; this.kinds = []; this.runs = []; this.next = null; this.turn = null; this.isOver = false; this.last = new Float64Array(16).fill(NaN); this.version = -1; this.cursor = 0; this.isDue = false; this.owed = []; this.strays = []; this.bed = null; this.read(spec); spreads.add(this); }
  read(spec) {
    this.asked = spec; this.spec = spec = bedOf(this.shown.row, spec); this.bedSign = JSON.stringify(spec);
    const names = spec.surface?.mesh; this.bed = names ? new MeshGround(this.shown.place, [names].flat(), where(this.shown.row, "scatter.surface")) : null;
    const line = where(this.shown.row, "scatter");
    for (const kind of this.kinds) kind.forEach((its) => its.drop());
    this.owed = [];
    this.kinds = (spec.templates ?? []).map((template, t) => drawnOf(template, line).flatMap((its) => this.drawn(its, template, line + " templates[" + t + "]")));
    this.isDue = true;
  }
  drawn({ key, spec, matrix }, template, line) {
    const range = template.visibleRange, wind = spec.wind ?? template.wind, news = () => { if (!this.isOver) this.isDue = true; }, out = [];
    const make = (variant, variants) => { const its = { template, matrix, range, variant, variants, meshes: [], tall: 0, owned: [], drop() { this.isGone = true; for (const one of this.meshes) one.dress.drop(); for (const mesh of this.owned) mesh.drop(); this.meshes = []; } }; out.push(its); return its; };
    const hold = (its, levels, material, facts = {}) => { const mesh = new Mesh(levels, true), dress = dressOf(material ?? {}, { row: this.shown.row, where: line, ...factsOf(levels[0]), ...facts }); its.owned.push(mesh); its.meshes.push({ mesh, dress, slot: -1 }); its.tall = Math.max(its.tall, mesh.box.max[1]); };
    if (APART.includes(key) || (key === "primitive" && spec.primitive.kind !== "scripted" && (!KINDS.includes(spec.primitive.kind) || spec.primitive.kind === "line" || spec.primitive.kind === "points"))) make(0, 1).apart = { key, spec };
    else if (key === "sprite") {
      const its = make(0, 1), sprite = spec.sprite, name = typeof sprite === "string" ? sprite : sprite.texture ?? sprite.image;
      hold(its, [windy(cardShape({ width: sprite.width ?? sprite.size?.[0] ?? 1, height: sprite.height ?? sprite.size?.[1] ?? 1, uvRect: sprite.uvRect, anchor: sprite.anchor }, () => 0.5), wind)], { ...spec.material, texture: name, alphaTest: sprite.alphaTest ?? 0.5, side: "double" });
    } else if (key === "model") {
      const its = make(0, 1), its2 = typeof spec.model === "string" ? { source: spec.model } : spec.model, from = modelOf(its2.source ?? its2.url ?? its2.name);
      from.hold();
      const letGo = its.drop;
      its.drop = function () { letGo.call(this); from.let(); };
      from.when(() => {
        if (its.isGone || from.error || !from.ready) return;
        const { mesh, looks } = from;
        if (mesh.layout.at.joints) { its.apart = { key, spec }; news(); return; }
        its.fit = fitOf(its2, spec.layout, from.box);
        looks.forEach((look, slot) => { const material = spec.material ? dressOf(spec.material, { row: this.shown.row, where: line, scatter: scatterNodes(), colours: Boolean(mesh.layout.at.color) }) : { wear: (things, made, options) => things.wear(made, look, options), unwear() {}, drop() {} }; its.meshes.push({ mesh, dress: material, slot: looks.length > 1 ? slot : -1 }); });
        its.tall = from.box.max[1] * its.fit.getMaxScaleOnAxis();
        news();
      });
    } else if (spec.primitive.kind === "scripted") {
      const { primitive } = spec, from = moduleOf(primitive.script), many = primitive.seed === undefined ? VARIANTS : 1;
      const list = Array.from({ length: many }, (_, n) => make(n, many));
      from.ready.catch((error) => tell(error, primitive.script));
      this.owed.push(() => { const { module } = from; if (!module) return false; while (list.length) { const its = list[0]; if (its.isGone) return true; const levels = lodsOf(module, primitive.script, { params: primitive.params ?? {}, seed: primitive.seed ?? its.variant + 1, quality: desk.quality, device: deviceNow() })?.map((shape) => windy(shape, wind)) ?? null; if (levels === null) return false; this.partwise(its, levels, spec, hold); list.shift(); } news(); return true; });
    } else hold(make(0, 1), [windy(shapeOf(spec.primitive, spec.primitive), wind)], spec.material);
    return out;
  }
  partwise(its, levels, spec, hold) {
    const names = [];
    for (const shape of levels) for (const part of shape.parts ?? []) { const name = part.albedo ?? null; let k = names.indexOf(name); if (k < 0) k = names.push(name) - 1; part.look = k; }
    hold(its, levels, names[0] && spec.material?.kind !== "scripted" ? { ...spec.material, texture: spec.material?.texture ?? names[0], alphaTest: spec.material?.alphaTest ?? 0.5 } : spec.material, names[0] ? { picture: "repeat", pictureName: names[0] } : {});
    if (names.length < 2) return;
    const [first] = its.meshes.splice(-1), { mesh } = first;
    its.meshes.push({ ...first, slot: 0 });
    for (let k = 1; k < names.length; k++) its.meshes.push({ mesh, slot: k, dress: dressOf(names[k] && spec.material?.kind !== "scripted" ? { ...spec.material, texture: names[k], alphaTest: 0.5 } : spec.material ?? {}, { row: this.shown.row, where: where(this.shown.row, "scatter"), ...factsOf(levels[0]), ...(names[k] ? { picture: "repeat", pictureName: names[k] } : {}) }) });
  }
  place(shown) { const { elements } = shown.matrix; for (let k = 0; k < 16; k++) if (this.last[k] !== elements[k]) { this.last.set(elements); this.isDue = true; return; } }
  *build() {
    const { shown } = this, ground = this.bed ?? desk.world.ground(shown.place), e = shown.matrix.elements, yaw = Math.atan2(e[8], e[10]), spec = { ...this.spec, count: countOf(this.spec, ground, e[12], e[14]) }, made = scatterOf(spec, ground, { x: e[12], y: e[13], z: e[14], yaw }), runs = [], strays = (this.nextStrays = []), changes = new Map(), seed = typeof spec.seed === "number" ? spec.seed : 0;
    yield;
    for (const [key, change] of Object.entries(spec.instanceOverrides ?? {})) changes.set(Number(key), change);
    const spot = new Matrix4(), whole = new Matrix4(), which = made.which.subarray(0, made.count);
    for (let t = 0; t < this.kinds.length; t++) {
      const lots = new Map();
      for (const its of this.kinds[t]) {
        if (its.apart) { yield* this.standApart(its, made, which, t, changes, strays); continue; }
        if (!its.meshes.length) continue;
        let split = lots.get(its.variants);
        if (!split) { lots.set(its.variants, (split = parcels(made.pose, which, t, its.variants))); yield; }
        const { order, blocks } = split[its.variant];
        if (!order.length) continue;
        const big = its.meshes.reduce((most, { mesh }) => Math.max(most, mesh.radius + Math.hypot(...mesh.centre)), 0) * its.matrix.getMaxScaleOnAxis() * (its.fit?.getMaxScaleOnAxis() ?? 1), far = its.range?.max ?? Math.min(FARTHEST, spec.maxDistance ?? (its.tall * its.matrix.getMaxScaleOnAxis() <= SMALL ? 100 : reachIn(shown.place)));
        for (const { mesh, dress, slot } of its.meshes) {
          const things = new Things(order.length);
          for (let n = 0; n < order.length; n++) {
            const k = order[n], p = 5 * k, change = changes.get(k), s = made.pose[p + 4];
            spot.compose(at.set(made.pose[p], made.pose[p + 1], made.pose[p + 2]), turn.setFromAxisAngle(up, made.pose[p + 3] * RAD), size.set(s, s, s));
            whole.multiplyMatrices(shown.matrix, spot).multiply(its.matrix);
            if (its.fit) whole.multiply(its.fit);
            if (change?.visible === false || change?.hidden === true) whole.scale(size.set(0, 0, 0)); else if (change?.scale) whole.scale(size.set(...read(change.scale, [1, 1, 1])));
            things.matrix(n, whole.elements);
            const [r, g, b] = change?.color ? readColour(change.color) : [1, 1, 1];
            things.tint(n, r, g, b, 1); things.fact(n, 2, bitsOf(rollAt(k, seed))); things.fact(n, 3, bitsOf(1 / Math.max(1e-3, mesh.box.max[1])));
            if (n % 256 === 255) yield;
          }
          blocks.forEach(([first, count], b) => {
            let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity, most = 0;
            for (let n = first; n < first + count; n++) { const p = 5 * order[n]; at.set(made.pose[p], made.pose[p + 1], made.pose[p + 2]).applyMatrix4(shown.matrix); x0 = Math.min(x0, at.x); y0 = Math.min(y0, at.y); z0 = Math.min(z0, at.z); x1 = Math.max(x1, at.x); y1 = Math.max(y1, at.y); z1 = Math.max(z1, at.z); most = Math.max(most, made.pose[p + 4]); }
            things.block(b, first, count);
            things.ball(b, (x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2, Math.hypot(x1 - x0, y1 - y0, z1 - z0) / 2 + big * most * shown.matrix.getMaxScaleOnAxis());
          });
          things.flag(HIDDEN, true);
          runs.push({ things, dress, mesh, slot, near: its.range?.min ?? 0, far });
          this.next = runs;
          yield;
        }
      }
    }
    for (const { things, dress, mesh, slot } of runs) dress.wear(things, mesh, { place: shown.place, slot });
    const old = this.runs;
    for (const one of this.strays) one.drop();
    this.strays = strays; this.nextStrays = [];
    this.runs = runs; this.next = null; this.count = made.count;
    this.dress(shown);
    for (const run of old) this.letGo(run);
  }
  *standApart(its, made, which, t, changes, strays) {
    const { shown } = this, { key, spec } = its.apart, spot = new Matrix4(), whole = new Matrix4(), { place, count, ...own } = spec, data = Object.fromEntries(Object.entries(own).filter(([name]) => name === key || !(makers.has(name) || name === "children" || name === "weight"))), range = its.range ?? data.visibleRange;
    for (let k = 0; k < which.length; k++) {
      if (which[k] !== t) continue;
      const p = 5 * k, change = changes.get(k), s = made.pose[p + 4];
      if (change?.visible === false || change?.hidden === true) continue;
      if (strays.length >= MOST_APART) { tell(new Error("more than " + MOST_APART + " scattered things with '" + key + "' stand here"), where(shown.row, "scatter")); return; }
      spot.compose(at.set(made.pose[p], made.pose[p + 1], made.pose[p + 2]), turn.setFromAxisAngle(up, made.pose[p + 3] * RAD), size.set(s, s, s));
      whole.multiplyMatrices(shown.matrix, spot).multiply(its.matrix);
      const one = new Stray(shown.row, range ? { ...data, visibleRange: range } : data);
      strays.push(one); one.make(key); one.stand(shown, whole);
      if (strays.length % 8 === 7) yield;
    }
  }
  letGo({ things, dress }) { dress.unwear(things); things.drop(); }
  step(budget) {
    if (this.owed.length && budget.has()) this.owed = this.owed.filter((settle) => { try { return !settle(); } catch (error) { tell(error, where(this.shown.row, "scatter")); return false; } });
    const ground = desk.world.ground(this.shown.place), { changed } = ground;
    if (this.bed?.follow()) this.isDue = true;
    if (this.version !== ground.version) {
      this.version = ground.version;
      if (JSON.stringify(bedOf(this.shown.row, this.asked)) !== this.bedSign) this.read(this.asked);
      const e = this.shown.matrix.elements, reach = this.reachOf();
      for (; this.cursor < changed.length; this.cursor++) { const box = changed[this.cursor]; if (box.minX <= e[12] + reach && box.maxX >= e[12] - reach && box.minZ <= e[14] + reach && box.maxZ >= e[14] - reach) this.isDue = true; }
    }
    if (this.isDue && this.shown.isUp && (!this.bed || this.bed.isReady)) { this.isDue = false; this.stop(); this.turn = this.build(); }
    while (this.turn && budget.has()) try { if (this.turn.next().done) this.turn = null; } catch (error) { this.turn = null; tell(error, where(this.shown.row, "scatter")); }
  }
  reachOf() { const b = this.spec.bounds ?? { radius: 10 }, points = b.points ?? []; return Math.max(b.radius ?? 0, b.outerRadius ?? 0, Math.hypot(b.width ?? 0, b.depth ?? 0), b.shape === "field" ? 142 : 0, ...points.map((p) => Math.hypot(p[0], p[1]) + (b.width ?? 0))) * this.shown.matrix.getMaxScaleOnAxis() + 1; }
  stop() { this.turn = null; for (const one of this.nextStrays ?? []) one.drop(); this.nextStrays = []; for (const { things } of this.next ?? []) things.drop(); this.next = null; }
  dress(shown) {
    const { data } = shown;
    for (const one of this.strays) one.stand(shown, one.matrix);
    for (const { things, near, far } of this.runs) {
      things.flag(HIDDEN, shown.isHidden); things.flag(SHADES, data.castShadow !== false); things.flag(RECEIVES, data.receiveShadow !== false); things.layers(shown.mask);
      const range = data.visibleRange;
      for (let k = 0; k < things.blocks.length; k++) things.span(k, Math.max(near, range?.min ?? 0), Math.min(far, range?.max ?? Infinity));
      things.stir();
    }
  }
  change() { return false; }
  get owes() { return this.turn !== null || this.isDue || this.owed.length > 0; }
  drop() { this.isOver = true; spreads.delete(this); this.stop(); for (const run of this.runs) this.letGo(run); this.runs = []; for (const one of this.strays) one.drop(); this.strays = []; for (const kind of this.kinds) kind.forEach((its) => its.drop()); }
}
const spreads = new Set();
export const owedSpreads = (isFirst = false) => { let many = 0; for (const its of spreads) { if (!its.owes) its.hasStood = true; else if (!isFirst || (!its.hasStood && its.shown.isUp)) many++; } return many; };

export function install() {
  maker("scatter", (shown, spec) => new Spread(shown, spec));
  return { before(dt, alpha, budget) { for (const its of spreads) its.step(budget); }, end() { for (const its of [...spreads]) its.drop(); } };
}
