import { desk, tell } from "./desk.mjs";
import { shared } from "./materials.mjs";
import { moved } from "./things.mjs";
import { shown as rowsShown, where } from "./rows.mjs";
import { main, Matrix4, WIND } from "./view.mjs";
import { Skeleton, Mixer, layWorld, joined, undone, times, turnBy, between, toward, level, spun, turnXYZ, turnOf, snake, clipFor, NO_TURN } from "./clips.mjs";

const RAD = Math.PI / 180, ROWS = 3, EASE = 0.15;
let bones = new Float32Array(4 * 1024), taken = 0, isNews = false, low = Infinity, high = 0;
const spare = new Map();
export const rigs = new Map(), awake = [];
let turnOfRigs = 0, posedNow = 0;

function takeBones(count) {
  const list = spare.get(count);
  if (list?.length) return list.pop();
  const at = taken;
  taken += count;
  if (4 * taken > bones.length) { const more = new Float32Array(Math.max(2 * bones.length, 4 * taken)); more.set(bones); bones = more; }
  return at;
}
function giveBones(at, count) { let list = spare.get(count); if (!list) spare.set(count, (list = [])); list.push(at); }
const touch = (at, count) => { if (at < low) low = at; if (at + count > high) high = at + count; isNews = true; };
export function sendBones() {
  if (!isNews || !shared.bones) return;
  if (shared.bones.room(bones.byteLength)) { shared.gen++; shared.bones.write(0, bones.subarray(0, 4 * taken)); } else shared.bones.write(16 * low, bones.subarray(4 * low, 4 * high));
  isNews = false; low = Infinity; high = 0; moved.shade++; moved.main++; moved.bones++;
}
export const paletteOf = (rig) => bones.subarray(4 * rig.offset, 4 * (rig.offset + rig.many * ROWS));

const vec = (p) => (Array.isArray(p) ? p : [p.x ?? 0, p.y ?? 0, p.z ?? 0]);
const minus = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], plus = (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], long = (a) => Math.hypot(a[0], a[1], a[2]);
const unit = (a) => { const size = long(a); return size > 1e-9 ? [a[0] / size, a[1] / size, a[2] / size] : [0, 0, 0]; };
const through = (e, p) => [e[0] * p[0] + e[4] * p[1] + e[8] * p[2] + e[12], e[1] * p[0] + e[5] * p[1] + e[9] * p[2] + e[13], e[2] * p[0] + e[6] * p[1] + e[10] * p[2] + e[14]];
const sizeOf = (e) => Math.hypot(e[0], e[1], e[2]) || 1;
const facing = (e, out = [0, 0, 0, 1]) => {
  const a = Math.hypot(e[0], e[1], e[2]) || 1, b = Math.hypot(e[4], e[5], e[6]) || 1, c = Math.hypot(e[8], e[9], e[10]) || 1, xx = e[0] / a, yx = e[1] / a, zx = e[2] / a, xy = e[4] / b, yy = e[5] / b, zy = e[6] / b, xz = e[8] / c, yz = e[9] / c, zz = e[10] / c, trace = xx + yy + zz;
  if (trace > 0) { const s = 0.5 / Math.sqrt(trace + 1); out[3] = 0.25 / s; out[0] = (zy - yz) * s; out[1] = (xz - zx) * s; out[2] = (yx - xy) * s; } else if (xx > yy && xx > zz) { const s = 2 * Math.sqrt(1 + xx - yy - zz); out[3] = (zy - yz) / s; out[0] = 0.25 * s; out[1] = (xy + yx) / s; out[2] = (xz + zx) / s; } else if (yy > zz) { const s = 2 * Math.sqrt(1 + yy - xx - zz); out[3] = (xz - zx) / s; out[0] = (xy + yx) / s; out[1] = 0.25 * s; out[2] = (yz + zy) / s; } else { const s = 2 * Math.sqrt(1 + zz - xx - yy); out[3] = (yx - xy) / s; out[0] = (xz + zx) / s; out[1] = (yz + zy) / s; out[2] = 0.25 * s; }
  return level(out, 0);
};

export function bent(a, b, c, goal, pole) {
  const one = long(minus(b, a)), two = long(minus(c, b)), to = minus(goal, a), want = long(to), far = Math.min(Math.max(want, Math.abs(one - two) + 1e-5), (one + two) * 0.9999), way = want > 1e-6 ? unit(to) : unit(minus(c, a));
  let side = minus(pole, a);
  side = unit(plus(side, way, -dot(side, way)));
  if (long(side) < 0.5) side = unit(cross(way, Math.abs(way[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0]));
  const along = (one * one + far * far - two * two) / (2 * far), out = Math.sqrt(Math.max(0, one * one - along * along));
  return { middle: plus(plus(a, way, along), side, out), end: plus(a, way, far) };
}

const wanted = (skeleton, name) => { if (!name.includes("*")) return [skeleton.find(name)]; const fits = new RegExp("^" + name.split("*").map((word) => word.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*") + "$", "i"); return skeleton.names.flatMap((one, i) => (fits.test(one) ? [i] : [])); };
const HAIR = /hair|tail|ear(?!ing)|cape|cloak|skirt|braid|pony|belly|breast|jiggle|antenna|scarf|ribbon|dangl/i, STEP = 1 / 30;
class Springs {
  constructor(rig, given) {
    this.rig = rig; this.links = []; this.at = -1; this.before = null; this.back = new Matrix4();
    for (const spec of (Array.isArray(given) ? given : [given === true ? {} : given]).filter(Boolean)) {
      const { skeleton } = rig, tops = spec.bones ? [spec.bones].flat().flatMap((name) => { const its = wanted(skeleton, name); if (!its.length || its[0] < 0) tell(new Error("jiggle names the bone '" + name + "', and this body has " + skeleton.names.join(", ")), rig.where); return its; }).filter((at) => at >= 0) : skeleton.names.map((name, i) => (HAIR.test(name) && !skeleton.means[i] ? i : -1)).filter((at) => at >= 0);
      const chosen = new Set(tops);
      if (!spec.bones) for (const top of tops) skeleton.below(top).forEach((is, i) => { if (is) chosen.add(i); });
      const facts = { pull: 88, rides: 1 - Math.max(0, Math.min(1, spec.amount ?? 0.5)), keep: 0.85 + 0.145 * (spec.bounce ?? 0.5), gravity: 9.81 * (spec.gravity ?? 0), wind: spec.wind?.force ?? 0, limit: Math.cos(Math.min(180, spec.limit ?? 180) * RAD), radius: spec.radius ?? 0, colliders: spec.colliders ?? [] };
      for (const at of [...chosen].sort((a, b) => a - b)) if (!this.links.some((link) => link.at === at)) this.links.push({ at, facts, tip: null, last: null, reach: this.reachOf(at) });
    }
  }
  reachOf(at) { const { skeleton } = this.rig, child = skeleton.first[at]; if (child >= 0 && long(skeleton.feet.subarray(3 * child, 3 * child + 3)) > 1e-6) return [...skeleton.feet.subarray(3 * child, 3 * child + 3)]; const own = [...skeleton.feet.subarray(3 * at, 3 * at + 3)]; if (skeleton.parent[at] < 0 || long(own) < 1e-6) return [0, 0.1, 0]; const back = [-skeleton.turn[4 * at], -skeleton.turn[4 * at + 1], -skeleton.turn[4 * at + 2], skeleton.turn[4 * at + 3]]; return turnBy(back, 0, own[0], own[1], own[2], [0, 0, 0]); }
  run(dt) {
    const { rig } = this, e = rig.toPlace.elements, scale = sizeOf(e), steps = Math.max(1, Math.min(4, Math.ceil(dt / STEP))), h = Math.min(dt, 4 * STEP) / steps, { before } = this;
    let carry = null;
    if (before && before.elements.some((v, k) => v !== e[k])) { this.back.copy(before).invert(); carry = this.back.premultiply(rig.toPlace).elements; }
    (this.before ??= new Matrix4()).copy(rig.toPlace);
    for (const link of this.links) {
      const { at, facts } = link, root = through(e, rig.spot(at)), m = 12 * at, w = rig.world, [x, y, z] = link.reach, own = [w[m] * x + w[m + 1] * y + w[m + 2] * z, w[m + 4] * x + w[m + 5] * y + w[m + 6] * z, w[m + 8] * x + w[m + 9] * y + w[m + 10] * z], rest = through(e, plus(rig.spot(at), own)), size = long(minus(rest, root));
      if (carry && link.tip && facts.rides > 0) for (const key of ["tip", "last"]) { const ridden = through(carry, link[key]); link[key] = plus(link[key], minus(ridden, link[key]), facts.rides); }
      if (!link.tip || long(minus(link.tip, rest)) > 8 * size + 2 * scale) { link.tip = rest; link.last = rest; continue; }
      for (let k = 0; k < steps; k++) {
        const v = minus(link.tip, link.last), keep = facts.keep ** (h * 60), pull = 1 - Math.exp(-facts.pull * h * h);
        let tip = plus(link.tip, v, keep);
        tip = plus(tip, minus(rest, tip), pull);
        tip[1] -= facts.gravity * h * h;
        if (facts.wind) { const push = facts.wind * h * h * (0.6 + 0.4 * Math.sin(desk.time * 2.1 + root[0])); tip[0] += WIND[0] * push; tip[2] += WIND[1] * push; }
        for (const ball of facts.colliders) tip = this.out(tip, ball, facts.radius);
        let way = unit(minus(tip, root));
        const straight = unit(minus(rest, root)), cos = dot(way, straight);
        if (cos < facts.limit) { const side = unit(plus(way, straight, -cos)); way = plus([straight[0] * facts.limit, straight[1] * facts.limit, straight[2] * facts.limit], side, Math.sqrt(1 - facts.limit * facts.limit)); }
        link.last = link.tip; link.tip = plus(root, way, size);
      }
      const swing = between(rig.inModel(minus(rest, root)), rig.inModel(minus(link.tip, root)));
      rig.swing(at, swing);
    }
  }
  out(tip, ball, radius) {
    const { rig } = this;
    const other = ball.entity ? rowsShown[desk.world?.named?.(ball.entity, rig.shown.row.place)?.num] : rig.shown;
    if (!other) return tip;
    const its = ball.entity ? rigs.get(other) : rig, at = ball.bone && its ? its.skeleton.find(ball.bone) : -1, e = at >= 0 ? its.toPlace.elements : ball.entity ? other.matrix.elements : rig.toPlace.elements, spot = (p) => through(e, at < 0 ? p : plus(its.spot(at), turnBy(its.whole, 4 * at, p[0], p[1], p[2], [0, 0, 0])));
    if (ball.bone && at < 0) return tip;
    let a = spot(vec(ball.offset ?? [0, 0, 0]));
    if (ball.tail) { const line = minus(spot(vec(ball.tail)), a), size = dot(line, line); if (size > 1e-12) a = plus(a, line, Math.max(0, Math.min(1, dot(minus(tip, a), line) / size))); }
    const from = minus(tip, a), away = long(from), least = ball.radius + radius;
    return away >= least || away < 1e-6 ? tip : plus(a, from, least / away);
  }
  get isStill() { return this.links.every((link) => link.tip && long(minus(link.tip, link.last)) < 1e-5); }
}

const FINGER = /^(Left|Right)Hand(Thumb|Index|Middle|Ring|Pinky)([123])$/;
function fingersOf(skeleton) {
  skeleton.fingers ??= [...skeleton.byMeaning].flatMap(([name, at]) => {
    const its = FINGER.exec(name);
    if (!its) return [];
    const spot = (one) => { const i = skeleton.byMeaning.get(its[1] + "Hand" + one); return i === undefined ? null : [3, 7, 11].map((k) => skeleton.world[12 * i + k]); }, index = spot("Index1"), pinky = spot("Pinky1") ?? spot("Ring1") ?? spot("Middle1"), hand = skeleton.byMeaning.get(its[1] + "Hand"), child = skeleton.first[at];
    if (!index || !pinky || hand === undefined) return [];
    const from = [3, 7, 11].map((k) => skeleton.world[12 * hand + k]), way = unit(minus(plus(index, minus(pinky, index), 0.5), from)), across = unit(minus(pinky, index)), body = Math.sign(from[0]) || 1;
    let axis = its[2] === "Thumb" ? way : across;
    const palm = unit([-body * 0.7, -0.7, 0]), tried = turnBy(spun(axis[0], axis[1], axis[2], 1), 0, ...(its[2] === "Thumb" ? unit(minus(index, pinky)) : way), [0, 0, 0]);
    if (dot(tried, palm) < 0) axis = [-axis[0], -axis[1], -axis[2]];
    const q = [...skeleton.whole.subarray(4 * at, 4 * at + 4)], own = turnBy([-q[0], -q[1], -q[2], q[3]], 0, axis[0], axis[1], axis[2], [0, 0, 0]);
    return [{ at, side: its[1], curl: spun(own[0], own[1], own[2], (its[2] === "Thumb" ? 28 : 62) * RAD), child }];
  });
  return skeleton.fingers;
}

const WRIST = 75 * RAD;
const KNEES = [["LeftFoot", "LeftLeg", "LeftUpLeg"], ["RightFoot", "RightLeg", "RightUpLeg"]];
export class Rig {
  constructor(shown, skeleton, entries, { clips = [], morphs = [], fit = null, radius = 1, where: at = "a body" } = {}) {
    const n = skeleton.count;
    Object.assign(this, { shown, skeleton, entries, clips, morphs, radius, where: at, many: entries.nodes.length, feet: Float32Array.from(skeleton.feet), turn: Float32Array.from(skeleton.turn), size: Float32Array.from(skeleton.size), world: Float32Array.from(skeleton.world), whole: Float32Array.from(skeleton.whole), morph: morphs.length ? new Float32Array(morphs.length) : null });
    this.offset = takeBones(this.many * ROWS); this.fit = fit ?? new Matrix4(); this.toPlace = new Matrix4(); this.under = new Matrix4(); this.isUnder = false;
    this.mixer = null; this.asks = new Map(); this.springs = null; this.clock = 0; this.isAwake = false; this.wasSeen = false; this.isOver = false; this.onMorph = null; this.leader = null; this.serial = 0; this.probes = [null, null]; this.sunk = 0; this.grips = [false, false]; this.doll = false; this.count = n; this.isPlaced = false; this.cut = null; this.isCut = false; this.selfAt = -1; this.eyeSign = "";
    rigs.set(shown, this);
    this.send();
    this.read();
  }
  get data() { return this.shown.row.data; }
  spot(at) { const w = this.world, i = 12 * at; return [w[i + 3], w[i + 7], w[i + 11]]; }
  locate() { this.toPlace.multiplyMatrices((this.leader ?? this).shown.matrix, (this.leader ?? this).fit); this.isUnder = false; return this.toPlace; }
  inverse() { if (!this.isUnder) { this.under.copy(this.toPlace).invert(); this.isUnder = true; } return this.under.elements; }
  inModel(way) { const e = this.inverse(); return [e[0] * way[0] + e[4] * way[1] + e[8] * way[2], e[1] * way[0] + e[5] * way[1] + e[9] * way[2], e[2] * way[0] + e[6] * way[1] + e[10] * way[2]]; }
  wake() { if (this.isAwake || this.isOver) return; this.isAwake = true; awake.push(this); }
  read(key = null) {
    const { data } = this;
    if (key === null || key === "anim" || key === "mixer") {
      const given = data.anim ?? data.mixer, own = data.model?.animation, anim = own && !Object.values(given ?? {}).some((one) => one !== null && one !== undefined) ? { model: { loop: "loop", ...own, clip: own.clip ?? this.clips[0]?.name } } : given;
      if (anim && !this.mixer) this.mixer = new Mixer(this.skeleton, this.clips, { morphs: this.morphs, where: this.where, talks: () => this.shown.row.talking ?? data.talking ?? null, onEnd: (channel) => desk.world?.clipEnded?.(this.shown.row, channel) });
      this.mixer?.sync(anim);
    }
    if (key === null || key === "bones") this.ask(data.bones ?? null);
    if (key === null || key === "jiggle") this.springs = data.jiggle ? new Springs(this, data.jiggle) : null;
    if (key === null || key === "morph") for (const name in data.morph ?? {}) if (this.morphAt(name) < 0) tell(new Error("this body has no shape key '" + name + "'; it has " + (this.morphs.join(", ") || "none")), this.where + " morph");
    this.wake();
  }
  morphAt(name) { let at = this.morphs.indexOf(name); if (at < 0 && /^\d+$/.test(name) && Number(name) < this.morphs.length) at = Number(name); if (at < 0) at = this.morphs.findIndex((one) => one.toLowerCase() === name.toLowerCase()); return at; }
  ask(given) {
    const { asks, skeleton } = this;
    for (const one of asks.values()) one.isHeld = false;
    for (const name in given ?? {}) {
      const spec = given[name], at = skeleton.find(name);
      if (at < 0 || !spec) continue;
      let one = asks.get(at);
      if (!one) asks.set(at, (one = { at, name, isHeld: true, turn: null, offset: null, scale: null, reach: null, reached: 0, aim: null, aimed: 0, ground: undefined }));
      one.isHeld = true;
      one.turn = spec.rotate ? turnXYZ(...vec(spec.rotate)) : spec.pitch !== undefined || spec.yaw !== undefined || spec.roll !== undefined ? turnXYZ(spec.pitch ?? 0, spec.yaw ?? 0, spec.roll ?? 0) : turnOf(spec.rotation);
      one.offset = spec.offset ? vec(spec.offset) : spec.x !== undefined || spec.y !== undefined || spec.z !== undefined ? vec(spec) : null; one.shows = spec.visibleInFirstPerson; one.scale = spec.scale ?? null; one.ground = spec.ground ?? undefined;
      one.wantsReach = Boolean(spec.reach); if (spec.reach) one.reach = spec.reach;
      one.wantsAim = Boolean(spec.aim); if (spec.aim) one.aim = spec.aim;
    }
    for (const one of asks.values()) if (!one.isHeld) { one.turn = one.offset = one.scale = null; one.shows = undefined; one.ground = undefined; one.wantsReach = one.wantsAim = false; }
    let sign = "";
    for (const one of asks.values()) if (one.shows !== undefined) sign += one.at + ":" + one.shows + ",";
    if (sign !== this.eyeSign) { this.eyeSign = sign; if (this.shown.isUp) this.shown.see(); }
  }
  eyes(isInside, isWhole = false) {
    this.isCut = false;
    if (!isInside) return false;
    const { skeleton, leader } = this, cut = (this.cut ??= new Int16Array(skeleton.count)), head = isWhole ? -1 : skeleton.byMeaning.get("Head") ?? -1, map = leader ? (this.map ??= skeleton.names.map((name) => this.leadOf(name))) : null;
    for (let i = 0; i < cut.length; i++) {
      const p = skeleton.parent[i], shows = this.asks.get(i)?.shows ?? (!leader && i === head ? false : undefined);
      cut[i] = shows === true ? -1 : map && map[i] >= 0 ? (leader.isCut ? leader.cut[map[i]] : -1) : p >= 0 && cut[p] >= 0 ? cut[p] : shows === false && !leader ? i : -1;
      if (cut[i] >= 0) this.isCut = true;
    }
    if (this.isCut) { if (this.selfAt < 0) this.selfAt = takeBones(this.many * ROWS); this.send(); }
    return this.isCut;
  }
  hides(name) { const at = this.isCut && name ? this.skeleton.find(name) : -1; return at >= 0 && this.cut[at] >= 0; }
  grip() { const { skeleton } = this; if (!skeleton.isHuman) return; this.grips[0] = this.grips[1] = false; for (const child of this.shown.row.children) { const name = child.data.attachment?.bone, at = name ? skeleton.find(name) : -1; if (at >= 0) { if (skeleton.means[at] === "LeftHand") this.grips[0] = true; if (skeleton.means[at] === "RightHand") this.grips[1] = true; } } this.wake(); }
  compose(from = 0) { layWorld(this.skeleton, this.feet, this.turn, this.size, this.world, this.whole, from); }
  setWhole(at, q) { const p = this.skeleton.parent[at]; if (p < 0) { for (let k = 0; k < 4; k++) this.turn[4 * at + k] = q[k]; } else { const w = this.whole, back = [-w[4 * p], -w[4 * p + 1], -w[4 * p + 2], w[4 * p + 3]]; times(this.turn, 4 * at, back, 0, q, 0); } level(this.turn, 4 * at); this.compose(at); }
  swing(at, by) { this.setWhole(at, times([0, 0, 0, 1], 0, by, 0, this.whole, 4 * at)); }
  goalOf(given) {
    const spec = given.to ?? given;
    let place, turn = null;
    if (spec.object !== undefined) {
      const row = desk.world?.named?.(spec.object, this.shown.row.place), its = row ? rowsShown[row.num] : null;
      if (!its) { tell(new Error("a bone reaches for '" + spec.object + "', which is not here"), this.where + " bones"); return null; }
      const by = vec(spec.offset ?? [0, 0, 0]), q = facing(its.matrix.elements), e = its.matrix.elements, at = turnBy(q, 0, by[0], by[1], by[2], [0, 0, 0]);
      place = [e[12] + at[0], e[13] + at[1], e[14] + at[2]];
      if (spec.rotation !== undefined) turn = times([0, 0, 0, 1], 0, q, 0, turnOf(spec.rotation), 0);
    } else { place = vec(spec); if (spec.rotation !== undefined) turn = turnOf(spec.rotation); }
    return { spot: through(this.inverse(), place), turn: turn && this.turnInModel(turn) };
  }
  turnInModel(q) { const f = facing(this.toPlace.elements); return times([0, 0, 0, 1], 0, [-f[0], -f[1], -f[2], f[3]], 0, q, 0); }
  reach(at, goal, weight, { pole = null, keeps = false } = {}) {
    const { skeleton } = this, middle = skeleton.parent[at], root = middle < 0 ? -1 : skeleton.parent[middle], c = this.spot(at), aim = plus(c, minus(goal.spot, c), weight), was = [...this.whole.subarray(4 * at, 4 * at + 4)];
    if (middle < 0) { const by = pushedBy(this, at, minus(aim, c)); for (let k = 0; k < 3; k++) this.feet[3 * at + k] += by[k]; this.compose(at); } else {
      const b = this.spot(middle), a = root < 0 ? null : this.spot(root);
      if (!a) { const child = skeleton.first[at], q = skeleton.whole, since = times([0, 0, 0, 1], 0, this.whole, 4 * at, [-q[4 * at], -q[4 * at + 1], -q[4 * at + 2], q[4 * at + 3]], 0), limb = child < 0 ? turnBy(since, 0, 0, -1, 0, [0, 0, 0]) : minus(this.spot(child), c); this.swing(at, toward([0, 0, 0, 1], 0, between(limb, minus(goal.spot, c)), 0, weight)); return; }
      if (long(minus(b, a)) < 1e-5) this.swing(middle, between(minus(c, b), minus(aim, b)));
      else {
        const isLeg = /Leg|Foot/.test(skeleton.means[at] ?? ""), ahead = skeleton.ahead, straight = unit(minus(c, a)), off = plus(minus(b, a), straight, -dot(minus(b, a), straight)), bend = pole ?? plus(a, plus(isLeg ? [ahead[0], 0, ahead[2]] : [-ahead[0], -0.6, -ahead[2]], unit(off), long(off) > 0.04 * long(minus(c, a)) ? 6 : 0), long(minus(c, a)) + 1e-3);
        const its = bent(a, b, c, aim, bend);
        this.swing(root, between(minus(b, a), minus(its.middle, a)));
        this.swing(middle, between(minus(this.spot(at), this.spot(middle)), minus(its.end, this.spot(middle))));
      }
    }
    if (goal.turn) { if (skeleton.isHuman && /Hand$/.test(skeleton.means[at] ?? "") && root >= 0) this.bendWrist(at, middle, root, goal.turn, pole !== null); toward(was, 0, goal.turn, 0, weight); this.setWhole(at, was); } else if (keeps) this.setWhole(at, was);
  }
  bendWrist(at, middle, root, turn, isPoled) {
    const { skeleton } = this, a = this.spot(root), b = this.spot(middle), c = this.spot(at), line = unit(minus(c, a)), q = skeleton.whole, rest = unit([0, 1, 2].map((k) => skeleton.world[12 * at + 4 * k + 3] - skeleton.world[12 * middle + 4 * k + 3])), own = turnBy([-q[4 * at], -q[4 * at + 1], -q[4 * at + 2], q[4 * at + 3]], 0, rest[0], rest[1], rest[2], [0, 0, 0]), straight = turnBy(turn, 0, own[0], own[1], own[2], [0, 0, 0]);
    const elbow = (angle) => { const by = minus(b, a), out = turnBy(spun(line[0], line[1], line[2], angle), 0, by[0], by[1], by[2], [0, 0, 0]); return plus(a, out); }, over = (angle) => Math.max(0, Math.acos(Math.max(-1, Math.min(1, dot(unit(minus(c, elbow(angle))), straight)))) - WRIST);
    let best = 0, least = over(0);
    if (least > 0) for (let k = 1; k <= 24; k++) { const angle = (k & 1 ? 1 : -1) * Math.ceil(k / 2) * 0.2618, cost = over(angle) + Math.abs(angle) * (isPoled ? 0.35 : 0.08); if (cost < least) { least = cost; best = angle; } }
    if (best) { const to = elbow(best); this.swing(root, between(minus(b, a), minus(to, a))); this.swing(middle, between(minus(this.spot(at), this.spot(middle)), minus(c, this.spot(middle)))); }
    const fore = unit(minus(this.spot(at), this.spot(middle))), beyond = Math.acos(Math.max(-1, Math.min(1, dot(fore, straight)))) - WRIST;
    if (beyond > 1e-4) { const axis = unit(cross(straight, fore)); if (long(axis) > 0.5) times(turn, 0, spun(axis[0], axis[1], axis[2], beyond), 0, turn, 0); }
  }
  aimAt(at, goal, weight) {
    const { skeleton } = this, q = skeleton.whole, back = [-q[4 * at], -q[4 * at + 1], -q[4 * at + 2], q[4 * at + 3]], since = times([0, 0, 0, 1], 0, this.whole, 4 * at, back, 0), front = turnBy(since, 0, ...skeleton.ahead, [0, 0, 0]), by = between(front, minus(goal.spot, this.spot(at))), part = [0, 0, 0, 1];
    this.swing(at, toward(part, 0, by, 0, weight));
  }
  floor(k, spot) {
    const physics = desk.kit?.physics ?? desk.kit?.ports?.physics, { shown } = this, base = shown.matrix.elements[13];
    let its = this.probes[k];
    if (its && Math.hypot(its.x - spot[0], its.z - spot[2]) < 0.04 && Math.abs(its.base - base) < 0.02 && desk.frame - its.frame < 30) return its;
    its ??= this.probes[k] = { x: 0, z: 0, base: 0, frame: 0, high: 0, lift: 0 };
    its.x = spot[0]; its.z = spot[2]; its.base = base; its.frame = desk.frame;
    let high = null;
    if (physics?.raycast) { const hit = physics.raycast(shown.place, { x: spot[0], y: base + 0.55, z: spot[2] }, { x: 0, y: -1, z: 0 }, { distance: 1.1, physicsOnly: true, bodies: "static" }, shown.row); if (hit && !Array.isArray(hit)) high = hit.position.y ?? hit.position[1]; }
    else high = desk.world?.ground?.(shown.place)?.heightAt?.(spot[0], spot[2]) ?? null;
    its.high = high === null || Math.abs(high - base) > 0.45 ? 0 : high - base;
    return its;
  }
  plant(dt) {
    const { skeleton, shown } = this, { row } = shown;
    if (!skeleton.isHuman || this.doll || row.touch?.grounded === false || row.parent || !(row.kind === "player" || row.data.physics === "character" || row.data.physics?.type === "character" || [...this.asks.values()].some((one) => one.ground > 0))) return;
    const ease = 1 - Math.exp(-14 * dt);
    let sink = 0, any = false;
    const lifts = this.lifts ??= [0, 0];
    KNEES.forEach(([foot], k) => {
      const at = skeleton.byMeaning.get(foot), weight = this.asks.get(at)?.ground ?? 1;
      if (at === undefined || weight <= 0) { lifts[k] = 0; if (this.probes[k]) this.probes[k].lift = 0; return; }
      const its = this.floor(k, through(this.toPlace.elements, this.spot(at)));
      its.lift += (its.high * weight - its.lift) * ease;
      lifts[k] = Math.abs(its.lift) < 0.004 ? 0 : its.lift;
      if (lifts[k]) any = true;
      if (lifts[k] < sink) sink = lifts[k];
    });
    if (!any) return;
    const up = this.inModel([0, 1, 0]), feet = KNEES.map(([foot]) => { const at = skeleton.byMeaning.get(foot); return at === undefined ? null : { at, spot: this.spot(at) }; });
    if (sink < 0) { const by = pushedBy(this, skeleton.hips, [up[0] * sink, up[1] * sink, up[2] * sink]); for (let k = 0; k < 3; k++) this.feet[3 * skeleton.hips + k] += by[k]; this.compose(skeleton.hips); }
    feet.forEach((foot, k) => { if (foot && (lifts[k] || sink)) this.reach(foot.at, { spot: plus(foot.spot, up, lifts[k]) }, 1, { keeps: true }); });
  }
  follow() {
    const { leader, skeleton } = this, map = (this.map ??= skeleton.names.map((name) => this.leadOf(name))), parts = (skeleton.parts ??= skeleton.names.map((_, i) => (skeleton.parent[i] < 0 ? null : joined(new Float32Array(12), 0, undone(skeleton.world, 12 * skeleton.parent[i]), 0, skeleton.world, 12 * i))));
    for (let i = 0; i < skeleton.count; i++) {
      const to = map[i], p = skeleton.parent[i];
      if (to >= 0) { for (let k = 0; k < 12; k++) this.world[12 * i + k] = leader.world[12 * to + k]; for (let k = 0; k < 4; k++) this.whole[4 * i + k] = leader.whole[4 * to + k]; } else if (p >= 0) joined(this.world, 12 * i, this.world, 12 * p, parts[i], 0);
    }
  }
  leadOf(name) { const { map } = this.data.attachment?.skin ?? {}, wanted = map?.[name] ?? name; return this.leader.skeleton.find(wanted); }
  lead(leader) { if (this.leader === leader) return; this.leader = leader; this.map = null; this.wake(); }
  ragdoll() {
    const its = this.data.ragdoll ? (desk.kit?.physics ?? desk.kit?.ports?.physics)?.ragdoll?.(this.shown.row) : null;
    this.doll = Boolean(this.data.ragdoll);
    if (!its) return;
    const { skeleton } = this, blend = its.blend ?? 1, seats = (its.seats ??= its.bones.map((bone) => skeleton.find(bone.name)));
    const order = seats.map((at, k) => [at, k]).filter(([at]) => at >= 0).sort((a, b) => a[0] - b[0]);
    for (const [at, k] of order) {
      const bone = its.bones[k], q = [...this.whole.subarray(4 * at, 4 * at + 4)];
      toward(q, 0, this.turnInModel(bone.turn), 0, blend);
      if (k === order[0][1] || at === skeleton.hips) { const by = pushedBy(this, at, minus(through(this.inverse(), bone.feet), this.spot(at))); for (let e = 0; e < 3; e++) this.feet[3 * at + e] += by[e] * blend; }
      this.setWhole(at, q);
    }
  }
  step(dt) {
    this.clock = 0; this.serial++;
    this.locate();
    let isLive = this.mixer?.tick(dt) ?? false;
    if (this.leader) { this.follow(); this.morph?.fill(0); this.express(); this.send(); return false; }
    if (this.mixer) this.mixer.lay(this.feet, this.turn, this.size, this.morph); else { this.feet.set(this.skeleton.feet); this.turn.set(this.skeleton.turn); this.size.set(this.skeleton.size); this.morph?.fill(0); }
    if (this.grips[0] || this.grips[1]) for (const { at, side, curl } of fingersOf(this.skeleton)) if (this.grips[side === "Left" ? 0 : 1] && !this.asks.get(at)?.turn) { for (let k = 0; k < 4; k++) this.turn[4 * at + k] = this.skeleton.turn[4 * at + k]; times(this.turn, 4 * at, this.turn, 4 * at, curl, 0); }
    let needs = false;
    for (const one of this.asks.values()) {
      if (one.turn) times(this.turn, 4 * one.at, this.turn, 4 * one.at, one.turn, 0);
      if (one.scale !== null) { const s = vec(typeof one.scale === "number" ? [one.scale, one.scale, one.scale] : one.scale); for (let k = 0; k < 3; k++) this.size[3 * one.at + k] *= s[k]; }
      if (one.offset) { const p = this.skeleton.parent[one.at], w = this.skeleton.world, by = p < 0 ? 1 : 1 / (Math.hypot(w[12 * p], w[12 * p + 4], w[12 * p + 8]) || 1); for (let k = 0; k < 3; k++) this.feet[3 * one.at + k] += one.offset[k] * by; }
      if (one.reach || one.aim) needs = true;
    }
    this.compose();
    if (needs) for (const one of this.asks.values()) {
      if (one.aim) { this.ease(one, "aim", "aimed", "wantsAim", dt); if (one.aimed > 0) { const goal = this.goalOf(one.aim); if (goal) this.aimAt(one.at, goal, smooth(one.aimed) * (one.aim.weight ?? 1)); isLive = true; } else if (!one.wantsAim) one.aim = null; }
      if (one.reach) { this.ease(one, "reach", "reached", "wantsReach", dt); if (one.reached > 0) { const goal = this.goalOf(one.reach); if (goal) { const pole = one.reach.pole ? this.goalOf(one.reach.pole)?.spot : null; this.reach(one.at, goal, smooth(one.reached) * (one.reach.weight ?? 1), { pole }); } isLive = true; } else if (!one.wantsReach) one.reach = null; }
    }
    this.plant(dt);
    if (this.data.ragdoll || this.doll) { this.ragdoll(); isLive = this.doll || isLive; }
    if (this.springs) { this.springs.run(dt); if (!this.springs.isStill || this.springs.links.some((link) => link.facts.wind)) isLive = true; }
    this.express();
    if (this.probes.some((its) => its && Math.abs(its.high - its.lift) > 0.004)) isLive = true;
    this.send();
    return isLive;
  }
  express() {
    if (!this.morph) return;
    const { morph } = this.data, { row } = this.shown, its = this.data.attachment, over = row.parent && (its?.bone || its?.skin) ? rigs.get(rowsShown[row.parent.num]) : null;
    if (over?.morph) { if (this.echoOf !== over) { this.echoOf = over; this.echo = this.morphs.map((name) => over.morphs.indexOf(name)); } for (let k = 0; k < this.echo.length; k++) if (this.echo[k] >= 0) this.morph[k] = over.morph[this.echo[k]]; }
    for (const name in morph ?? {}) { const at = this.morphAt(name); if (at >= 0 && typeof morph[name] === "number") this.morph[at] = morph[name]; }
    this.onMorph?.(this.morph);
  }
  ease(one, key, share, wants, dt) { const time = one[wants] ? one[key].blendIn ?? EASE : one[key].blendOut ?? EASE, by = time > 0 ? dt / time : 1; one[share] = Math.max(0, Math.min(1, one[share] + (one[wants] ? by : -by))); }
  send() {
    const { nodes, inverse } = this.entries;
    for (let k = 0; k < this.many; k++) joined(bones, 4 * (this.offset + ROWS * k), this.world, 12 * nodes[k], inverse, 12 * k);
    touch(this.offset, this.many * ROWS);
    if (!this.isCut) return;
    const { cut } = this, from = (this.leader ?? this).world;
    for (let k = 0; k < this.many; k++) {
      const joint = cut[nodes[k]], o = 4 * (this.selfAt + ROWS * k);
      if (joint < 0) { joined(bones, o, this.world, 12 * nodes[k], inverse, 12 * k); continue; }
      bones.fill(0, o, o + 12); for (let r = 0; r < 3; r++) bones[o + 4 * r + 3] = from[12 * joint + 4 * r + 3];
    }
    touch(this.selfAt, this.many * ROWS);
  }
  isSeen() {
    const { shown } = this, e = shown.matrix.elements, r = this.radius * sizeOf(e), { planes, eye } = main;
    if (shown.isHidden || !shown.isUp || (shown.place !== main.place && main.place !== null)) return -1;
    const x = e[12], y = e[13] + r / 2, z = e[14], away = Math.hypot(x - eye[0], y - eye[1], z - eye[2]);
    if (away > 30 + r) for (let k = 0; k < 16; k += 4) if (planes[k] * x + planes[k + 1] * y + planes[k + 2] * z + planes[k + 3] < -2 * r) return -1;
    return (r * main.detail) / Math.max(away, 0.1);
  }
  riders() { for (const child of this.shown.row.children) { const one = rowsShown[child.num]; if (!one) continue; if (one.rides) one.settle(); const rig = rigs.get(one); if (rig?.leader === this) rig.step(0); else if (rig?.morph && this.morph && child.data.attachment?.bone) rig.wake(); } }
  freshen() { if (this.clock > 0 && this.isAwake) this.step(this.clock); else this.locate(); }
  drop() { this.isOver = true; giveBones(this.offset, this.many * ROWS); if (this.selfAt >= 0) giveBones(this.selfAt, this.many * ROWS); if (rigs.get(this.shown) === this) rigs.delete(this.shown); for (const rig of rigs.values()) if (rig.leader === this) { rig.leader = null; rig.wake(); } this.mixer = null; }
}
const smooth = (x) => x * x * (3 - 2 * x);
function pushedBy(rig, at, by) { const p = rig.skeleton.parent[at]; if (p < 0) return by; const m = undone(rig.world, 12 * p); return [m[0] * by[0] + m[1] * by[1] + m[2] * by[2], m[4] * by[0] + m[5] * by[1] + m[6] * by[2], m[8] * by[0] + m[9] * by[1] + m[10] * by[2]]; }

export function runRigs(dt, budget) {
  posedNow = 0;
  const many = awake.length;
  let left = 0;
  for (let k = 0; k < many; k++) {
    const rig = awake[(turnOfRigs + k) % many];
    if (rig.isOver) { rig.isAwake = false; left++; continue; }
    rig.clock += dt;
    const big = rig.isSeen();
    if (big < 0) { rig.wasSeen = false; if (rig.mixer && (desk.frame + rig.shown.row.num) % 8 === 0) { rig.mixer.tick(rig.clock); rig.clock = 1e-6; } continue; }
    const every = big > 0.08 ? 1 : big > 0.03 ? 2 : big > 0.012 ? 4 : 8;
    if (rig.wasSeen && every > 1 && ((desk.frame + rig.shown.row.num) % every !== 0 || (budget && !budget.has()))) continue;
    rig.wasSeen = true; posedNow++;
    let isLive = false;
    try { isLive = rig.step(rig.clock); rig.riders(); } catch (error) { tell(error, rig.where); }
    if (!isLive) { rig.isAwake = false; left++; }
  }
  if (many) turnOfRigs = (turnOfRigs + 1) % many;
  if (left) { let n = 0; for (const rig of awake) if (rig.isAwake) awake[n++] = rig; awake.length = n; }
}
export const rigCounts = () => ({ rigs: rigs.size, awake: awake.length, posed: posedNow });

const KEYS = new Set(["anim", "mixer", "bones", "morph", "jiggle", "ragdoll", "attachment", "parent"]);
export function onChange(row, path, value) {
  const dotAt = path.indexOf("."), key = dotAt < 0 ? path : path.slice(0, dotAt);
  if (!KEYS.has(key)) return;
  if (key === "attachment" || key === "parent") { for (const rig of rigs.values()) if (rig.grips[0] || rig.grips[1]) rig.grip(); return; }
  const its = rowsShown[row.num], rig = its && rigs.get(its);
  if (rig) { if (value === undefined && key === "morph") rig.wake(); rig.read(key); }
}

const RIDE = new Matrix4(), TURN = [0, 0, 0, 1];
function poseIn(shown, name, out) {
  const rig = rigs.get(shown), file = rests.get(shown), skeleton = rig?.skeleton ?? file?.skeleton, own = shown.row.data.primitive?.sockets?.[name];
  if (own) {
    const e = shown.matrix.elements, p = through(e, vec(own.position ?? own)), whole = facing(e, TURN);
    if (own.direction) times(whole, 0, whole, 0, between([0, 0, -1], vec(own.direction)), 0);
    for (let k = 0; k < 3; k++) out[k] = p[k];
    for (let k = 0; k < 4; k++) out[3 + k] = whole[k];
    return true;
  }
  if (!skeleton) return false;
  const asset = socketFacts(shown, name);
  let at = asset?.bone ? skeleton.find(asset.bone) : skeleton.find(name);
  if (at < 0 && !asset) return false;
  const turn = rig?.whole ?? skeleton.whole, world = rig?.world ?? skeleton.world;
  if (rig) rig.freshen();
  const place = rig ? rig.toPlace : RIDE.multiplyMatrices(shown.matrix, file.fit), e = place.elements;
  let spot, whole;
  if (at < 0) { const p = vec(asset.position); spot = through(shown.matrix.elements, p); facing(shown.matrix.elements, TURN); whole = TURN; } else {
    spot = [world[12 * at + 3], world[12 * at + 7], world[12 * at + 11]];
    if (asset?.boneOffset) { const [x, y, z] = asset.boneOffset, m = 12 * at; spot = [0, 1, 2].map((r) => world[m + 4 * r] * x + world[m + 4 * r + 1] * y + world[m + 4 * r + 2] * z + world[m + 4 * r + 3]); }
    spot = through(e, spot); facing(asset ? shown.matrix.elements : e, TURN);
    whole = asset ? TURN : times([0, 0, 0, 1], 0, TURN, 0, turn, 4 * at);
  }
  for (let k = 0; k < 3; k++) out[k] = spot[k];
  for (let k = 0; k < 4; k++) out[3 + k] = whole[k];
  return true;
}
export const rests = new Map();
const socketFacts = (shown, name) => { const { model } = shown.row.data, id = typeof model === "string" ? model : model?.id, assets = desk.site?.assets; if (!id || !assets) return null; const key = id.replace(/^\//, "").split("?")[0]; return assets[key]?.sockets?.[name] ?? null; };
export const socket = (shown, name, out) => (shown ? poseIn(shown, name, out) : false);

const seat = new Float64Array(7), BONE = new Matrix4();
const seatMatrix = (up, out) => {
  const [x, y, z, a, b, c, w] = seat, e = out.elements, m = up.matrix.elements, s = sizeOf(m);
  e[0] = (1 - 2 * (b * b + c * c)) * s; e[1] = 2 * (a * b + c * w) * s; e[2] = 2 * (a * c - b * w) * s; e[3] = 0; e[4] = 2 * (a * b - c * w) * s; e[5] = (1 - 2 * (a * a + c * c)) * s; e[6] = 2 * (b * c + a * w) * s; e[7] = 0; e[8] = 2 * (a * c + b * w) * s; e[9] = 2 * (b * c - a * w) * s; e[10] = (1 - 2 * (a * a + b * b)) * s; e[11] = 0; e[12] = x; e[13] = y; e[14] = z; e[15] = 1;
  return out;
};
export function attach(shown) {
  const { row } = shown, its = row.data.attachment, up = row.parent ? rowsShown[row.parent.num] : null, name = its?.bone ?? its?.socket ?? its?.part;
  shown.rides = name === undefined || name === null ? null : (over) => {
    if (poseIn(over, name, seat)) return seatMatrix(over, BONE);
    if (rigs.has(over) || rests.has(over)) tell(new Error("the body '" + over.row.id + "' has no '" + name + "'; it has " + (rigs.get(over) ?? rests.get(over)).skeleton.names.join(", ")), where(row, "attachment"));
    return over.matrix;
  };
  shown.onHidden = up && name ? () => rigs.get(up)?.hides(name) === true : null;
  const rig = rigs.get(shown);
  if (rig) rig.lead(its?.skin && up ? rigs.get(up) ?? null : null);
  if (up) rigs.get(up)?.grip();
}
export function settleChildren(shown) { for (const child of shown.row.children) { const one = rowsShown[child.num]; if (!one) continue; if (child.data.attachment) attach(one); if (one.isUp) one.settle(); } }

const skeletons = new WeakMap();
export function skeletonOf(facts) {
  let its = skeletons.get(facts);
  if (its) return its;
  const given = facts.bones ?? facts.skeleton, list = Array.isArray(given) ? given.map((bone) => ({ ...bone })) : Object.entries(given ?? {}).map(([name, bone]) => ({ name, ...bone }));
  if (!list.length) throw new Error("a geometry gives joints and no bones");
  const spots = list.map((bone) => vec(bone.pivot ?? bone.feet ?? [0, 0, 0])), named = new Map(list.map((bone, i) => [bone.name, i])), ups = list.map((bone) => (bone.parent === undefined || bone.parent === null ? -1 : typeof bone.parent === "number" ? bone.parent : named.get(bone.parent) ?? -1));
  const order = [], been = new Uint8Array(list.length), walk = (i) => { if (been[i]) return; been[i] = 1; if (ups[i] >= 0) walk(ups[i]); order.push(i); };
  list.forEach((_, i) => walk(i));
  const seatOf = new Map(order.map((i, k) => [i, k]));
  const skeleton = new Skeleton(order.map((i) => ({ name: list[i].name, parent: ups[i] < 0 ? -1 : seatOf.get(ups[i]), feet: ups[i] < 0 ? spots[i] : minus(spots[i], spots[ups[i]]) })));
  const inverse = new Float32Array(12 * list.length), nodes = Uint16Array.from(list, (_, i) => seatOf.get(i));
  spots.forEach((p, i) => inverse.set([1, 0, 0, -p[0], 0, 1, 0, -p[1], 0, 0, 1, -p[2]], 12 * i));
  its = { skeleton, entries: { nodes, inverse } };
  skeletons.set(facts, its);
  return its;
}
const shapes = new Map();
export function bodyOf(shown, facts) {
  const { skeleton, entries } = skeletonOf(facts), box = facts.box, rig = new Rig(shown, skeleton, entries, { radius: box ? Math.hypot(...[0, 1, 2].map((k) => box.max[k] - box.min[k])) / 2 : 1, where: where(shown.row, "primitive") });
  shapes.set(shown, facts);
  rig.locate(); rig.grip(); settleChildren(shown);
  for (const tellIt of told) tellIt(shown.row);
  return { offset: rig.offset, rig, place() { rig.locate(); if (rig.skeleton.isHuman || rig.springs) rig.wake(); }, drop() { rig.drop(); shapes.delete(shown); } };
}

const told = new Set();
export const onModel = (fn) => { told.add(fn); return () => told.delete(fn); };
export const tellModel = (row) => { for (const fn of told) fn(row); };
const place3 = (e, p) => { const [x, y, z] = through(e, p); return { x, y, z }; };
export function skeleton(shown) {
  const rig = shown && rigs.get(shown);
  if (!rig) return null;
  rig.freshen();
  const its = rig.skeleton, e = rig.toPlace.elements, own = facing(e), scale = sizeOf(e), fit = rig.fit.elements, spots = its.names.map((_, i) => through(e, rig.spot(i)));
  const list = its.names.map((name, i) => {
    const turn = times([0, 0, 0, 1], 0, own, 0, rig.whole, 4 * i), parentName = its.parent[i] < 0 ? null : its.names[its.parent[i]], spot = spots[i];
    return { index: i, name, parentName, parent: parentName, feet: spot, turn, localPosition: { x: rig.feet[3 * i], y: rig.feet[3 * i + 1], z: rig.feet[3 * i + 2] }, modelPosition: place3(fit, rig.spot(i)), currentWorldPosition: { x: spot[0], y: spot[1], z: spot[2] }, currentWorldRotation: { x: turn[0], y: turn[1], z: turn[2], w: turn[3] }, currentWorldScale: { x: scale, y: scale, z: scale }, timestamp: desk.world?.now?.() ?? null, fist: fistOf(rig, i) };
  });
  list.bones = list;
  return list;
}
function fistOf(rig, at) {
  const { skeleton: its } = rig, side = /^(Left|Right)Hand$/.exec(its.means[at] ?? "")?.[1];
  if (!side) return null;
  const spot = (name) => { const i = its.byMeaning.get(side + "Hand" + name); return i === undefined ? null : [3, 7, 11].map((k) => its.world[12 * i + k]); }, hand = [3, 7, 11].map((k) => its.world[12 * at + k]), fore = its.byMeaning.get(side + "ForeArm"), index = spot("Index1"), pinky = spot("Pinky1") ?? spot("Ring1"), body = Math.sign(hand[0]) || 1, q = its.whole, back = [-q[4 * at], -q[4 * at + 1], -q[4 * at + 2], q[4 * at + 3]];
  const way = index && pinky ? unit(minus(plus(index, minus(pinky, index), 0.5), hand)) : unit(minus(hand, [3, 7, 11].map((k) => its.world[12 * fore + k]))), grip = index && pinky ? unit(minus(index, pinky)) : [its.ahead[0], its.ahead[1], its.ahead[2]];
  let palm = unit(cross(way, grip));
  if (dot(palm, [-body * 0.7, -0.7, 0]) < 0) palm = [-palm[0], -palm[1], -palm[2]];
  const reach = index && pinky ? 0.8 * long(minus(plus(index, minus(pinky, index), 0.5), hand)) : 0.045 * its.high, at3 = plus([way[0] * reach, way[1] * reach, way[2] * reach], palm, 0.03 * its.high), own = (p) => { const [x, y, z] = turnBy(back, 0, p[0], p[1], p[2], [0, 0, 0]); return { x, y, z }; }, scale = sizeOf(rig.fit.elements);
  return { position: own(at3.map((v) => v * scale)), grip: own(grip), fingers: own(way), palm: own(palm) };
}
export const boneNames = (shown) => (shown && rigs.get(shown)?.skeleton.names.slice()) || [];
export const morphNames = (shown) => (shown && rigs.get(shown)?.morphs.slice()) || [];
export const clipNames = (shown) => (shown && rigs.get(shown)?.clips.map((clip) => clip.name)) || [];
export function clipLength(shown, name) { const rig = shown && rigs.get(shown), its = clipFor(name, rig?.clips ?? []); return its ? its.duration : null; }

const skins = new WeakMap();
export function skinned(source, palette, fit, out = null) {
  const { positions, joints, weights } = source, n = positions.length / 3, e = fit?.elements ?? null;
  out ??= new Float32Array(positions.length);
  for (let v = 0; v < n; v++) {
    const x = positions[3 * v], y = positions[3 * v + 1], z = positions[3 * v + 2];
    let a = x, b = y, c = z;
    if (joints) { a = b = c = 0; for (let k = 0; k < 4; k++) { const w = weights[4 * v + k]; if (w <= 0) continue; const m = 12 * joints[4 * v + k]; a += w * (palette[m] * x + palette[m + 1] * y + palette[m + 2] * z + palette[m + 3]); b += w * (palette[m + 4] * x + palette[m + 5] * y + palette[m + 6] * z + palette[m + 7]); c += w * (palette[m + 8] * x + palette[m + 9] * y + palette[m + 10] * z + palette[m + 11]); } }
    if (e) { out[3 * v] = e[0] * a + e[4] * b + e[8] * c + e[12]; out[3 * v + 1] = e[1] * a + e[5] * b + e[9] * c + e[13]; out[3 * v + 2] = e[2] * a + e[6] * b + e[10] * c + e[14]; } else { out[3 * v] = a; out[3 * v + 1] = b; out[3 * v + 2] = c; }
  }
  return out;
}
const boneIds = new Uint16Array(12), boneSums = new Float32Array(12);
function heaviest(rig, { joints, weights, indices }, face) {
  if (!joints) return null;
  const { nodes } = rig.entries;
  let many = 0, best = 0;
  for (let corner = 0; corner < 3; corner++) {
    const v = indices ? indices[3 * face + corner] : 3 * face + corner;
    if (!(4 * v + 3 < joints.length)) return null;
    for (let k = 4 * v; k < 4 * v + 4; k++) {
      if (weights[k] <= 0) continue;
      const bone = nodes[joints[k]];
      let at = 0;
      while (at < many && boneIds[at] !== bone) at++;
      if (at === many) { boneIds[many] = bone; boneSums[many++] = 0; }
      boneSums[at] += weights[k];
    }
  }
  for (let at = 1; at < many; at++) if (boneSums[at] > boneSums[best]) best = at;
  return many ? rig.skeleton.names[boneIds[best]] ?? null : null;
}
export function posed(shown, into = null) {
  const rig = shown && rigs.get(shown), source = shown && (shapes.get(shown) ?? rests.get(shown)?.shape);
  if (!rig || !source) return null;
  rig.freshen();
  let its = into ?? skins.get(rig);
  if (!its) skins.set(rig, (its = { positions: new Float32Array(source.positions.length), indices: source.indices, serial: -1 }));
  if (its.positions?.length !== source.positions.length) its.positions = new Float32Array(source.positions.length);
  if (its.serial !== rig.serial || into) { skinned(source, paletteOf(rig), rig.fit, its.positions); its.serial = rig.serial; }
  its.indices = source.indices;
  if (its.rig !== rig || its.source !== source) { its.rig = rig; its.source = source; its.boneAt = (face) => heaviest(rig, source, face); }
  return its;
}
export { NO_TURN, facing, sizeOf };
