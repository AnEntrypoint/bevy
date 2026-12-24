import { desk, tell } from "./desk.mjs";
import { moduleOf } from "./pictures.mjs";

const RAD = Math.PI / 180;
export const NO_TURN = [0, 0, 0, 1];
export function times(out, o, a, i, b, j) {
  const ax = a[i], ay = a[i + 1], az = a[i + 2], aw = a[i + 3], bx = b[j], by = b[j + 1], bz = b[j + 2], bw = b[j + 3];
  out[o] = aw * bx + ax * bw + ay * bz - az * by; out[o + 1] = aw * by - ax * bz + ay * bw + az * bx; out[o + 2] = aw * bz + ax * by - ay * bx + az * bw; out[o + 3] = aw * bw - ax * bx - ay * by - az * bz;
  return out;
}
export const undo = (q, i = 0) => [-q[i], -q[i + 1], -q[i + 2], q[i + 3]];
export const chain = (...turns) => turns.reduce((a, b) => times([0, 0, 0, 1], 0, a, 0, b, 0));
export function turnBy(q, i, x, y, z, out) {
  const a = q[i], b = q[i + 1], c = q[i + 2], w = q[i + 3], u = 2 * (b * z - c * y), v = 2 * (c * x - a * z), t = 2 * (a * y - b * x);
  out[0] = x + w * u + b * t - c * v; out[1] = y + w * v + c * u - a * t; out[2] = z + w * t + a * v - b * u;
  return out;
}
export function between(a, b, out = [0, 0, 0, 1]) {
  const long = Math.hypot(...a) * Math.hypot(...b);
  if (long < 1e-12) { out[0] = out[1] = out[2] = 0; out[3] = 1; return out; }
  const dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / long;
  if (dot < -0.999999) { const flat = Math.abs(a[0]) < 0.9 * Math.hypot(...a) ? [0, -a[2], a[1]] : [a[2], 0, -a[0]], size = Math.hypot(...flat); out[0] = flat[0] / size; out[1] = flat[1] / size; out[2] = flat[2] / size; out[3] = 0; return out; }
  out[0] = (a[1] * b[2] - a[2] * b[1]) / long; out[1] = (a[2] * b[0] - a[0] * b[2]) / long; out[2] = (a[0] * b[1] - a[1] * b[0]) / long; out[3] = 1 + dot;
  return level(out, 0);
}
export function level(q, i) { const long = Math.hypot(q[i], q[i + 1], q[i + 2], q[i + 3]) || 1; q[i] /= long; q[i + 1] /= long; q[i + 2] /= long; q[i + 3] /= long; return q; }
export function toward(q, i, to, j, share) {
  const sign = q[i] * to[j] + q[i + 1] * to[j + 1] + q[i + 2] * to[j + 2] + q[i + 3] * to[j + 3] < 0 ? -share : share, rest = 1 - share;
  for (let k = 0; k < 4; k++) q[i + k] = q[i + k] * rest + to[j + k] * sign;
  return level(q, i);
}
export const spun = (x, y, z, angle) => { const s = Math.sin(angle / 2); return [x * s, y * s, z * s, Math.cos(angle / 2)]; };
export function turnXYZ(x, y, z) { return chain(spun(1, 0, 0, x * RAD), spun(0, 1, 0, y * RAD), spun(0, 0, 1, z * RAD)); }
export function turnYXZ(pitch, yaw, roll) { return chain(spun(0, 1, 0, yaw * RAD), spun(1, 0, 0, pitch * RAD), spun(0, 0, 1, roll * RAD)); }
export function turnOf(given) {
  if (given === undefined || given === null) return null;
  if (typeof given === "number") return turnYXZ(0, given, 0);
  if (Array.isArray(given)) return given.length === 4 ? level([...given], 0) : turnXYZ(...given);
  return given.w !== undefined ? level([given.x ?? 0, given.y ?? 0, given.z ?? 0, given.w], 0) : turnYXZ(given.pitch ?? 0, given.yaw ?? 0, given.roll ?? 0);
}

export function placed(out, o, q, i, f, j, s = null, k = 0) {
  const x = q[i], y = q[i + 1], z = q[i + 2], w = q[i + 3], a = s ? s[k] : 1, b = s ? s[k + 1] : 1, c = s ? s[k + 2] : 1;
  out[o] = (1 - 2 * (y * y + z * z)) * a; out[o + 1] = 2 * (x * y - z * w) * b; out[o + 2] = 2 * (x * z + y * w) * c; out[o + 3] = f[j];
  out[o + 4] = 2 * (x * y + z * w) * a; out[o + 5] = (1 - 2 * (x * x + z * z)) * b; out[o + 6] = 2 * (y * z - x * w) * c; out[o + 7] = f[j + 1];
  out[o + 8] = 2 * (x * z - y * w) * a; out[o + 9] = 2 * (y * z + x * w) * b; out[o + 10] = (1 - 2 * (x * x + y * y)) * c; out[o + 11] = f[j + 2];
  return out;
}
export function joined(out, o, a, i, b, j) {
  const b0 = b[j], b1 = b[j + 1], b2 = b[j + 2], b3 = b[j + 3], b4 = b[j + 4], b5 = b[j + 5], b6 = b[j + 6], b7 = b[j + 7], b8 = b[j + 8], b9 = b[j + 9], b10 = b[j + 10], b11 = b[j + 11];
  for (let r = 0; r < 12; r += 4) { const x = a[i + r], y = a[i + r + 1], z = a[i + r + 2], w = a[i + r + 3]; out[o + r] = x * b0 + y * b4 + z * b8; out[o + r + 1] = x * b1 + y * b5 + z * b9; out[o + r + 2] = x * b2 + y * b6 + z * b10; out[o + r + 3] = x * b3 + y * b7 + z * b11 + w; }
  return out;
}
export function undone(m, i = 0) {
  const a = m[i], b = m[i + 1], c = m[i + 2], d = m[i + 4], e = m[i + 5], f = m[i + 6], g = m[i + 8], h = m[i + 9], k = m[i + 10], A = e * k - f * h, B = f * g - d * k, C = d * h - e * g, by = 1 / (a * A + b * B + c * C || 1e-30);
  const out = [A * by, (c * h - b * k) * by, (b * f - c * e) * by, 0, B * by, (a * k - c * g) * by, (c * d - a * f) * by, 0, C * by, (b * g - a * h) * by, (a * e - b * d) * by, 0];
  for (let r = 0; r < 12; r += 4) out[r + 3] = -(out[r] * m[i + 3] + out[r + 1] * m[i + 7] + out[r + 2] * m[i + 11]);
  return out;
}

const CORE = {
  Hips: "hips hip pelvis root_x", Spine: "spine chest upper_chest lower_spine upper_spine torso", Neck: "neck", Head: "head",
  Shoulder: "shoulder clavicle collar collar_bone", Arm: "arm upper_arm uparm arm_stretch", ForeArm: "fore_arm forearm lower_arm forearm_stretch elbow", Hand: "hand wrist",
  UpLeg: "up_leg upleg upper_leg thigh thigh_stretch", Leg: "leg lower_leg calf shin knee leg_stretch", Foot: "foot ankle", ToeBase: "toe_base toe toes ball",
};
const MEANS = new Map(Object.entries(CORE).flatMap(([name, words]) => words.split(" ").map((word) => [word.replaceAll("_", ""), name])));
const FINGERS = { thumb: "Thumb", index: "Index", middle: "Middle", mid: "Middle", ring: "Ring", pinky: "Pinky", little: "Pinky" }, STEPS = { proximal: 1, intermediate: 2, distal: 3 };
const SIDED = new Set(["Shoulder", "Arm", "ForeArm", "Hand", "UpLeg", "Leg", "Foot", "ToeBase"]);
const wordsOf = (name) => name.replace(/^.*[|/]/, "").replace(/^(mixamorig\d*|bip\d*|biped|cc_base|j_bip|def|org|valvebiped|b)(?=[:_ .-])/i, "").replace(/([a-z])([A-Z])/g, "$1 $2").replace(/(\D)(\d)/g, "$1 $2").replace(/(\d)(\D)/g, "$1 $2").toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
export function meaningOf(name) {
  let side = "", digit = 0, finger = null;
  const words = [];
  for (const word of wordsOf(name)) {
    if (word === "l" || word === "left") side = "Left"; else if (word === "r" || word === "right") side = "Right";
    else if (/^\d+$/.test(word)) digit = Number(word);
    else if (FINGERS[word]) finger = FINGERS[word]; else if (STEPS[word]) digit = STEPS[word];
    else if (/^(twist|end|nub|roll|ik|pole|target|helper|top|tip|metacarpal)$/.test(word)) return null;
    else if (word !== "x" || words[0] === "root") words.push(word);
  }
  if (finger) return side && digit > 0 && digit < 4 ? side + "Hand" + finger + digit : null;
  const core = MEANS.get(words.join(""));
  if (!core) return null;
  return SIDED.has(core) ? (side ? side + core : null) : side ? null : core;
}
const bare = (name) => wordsOf(name).map((word) => (/^\d+$/.test(word) ? String(Number(word)) : word)).join("");
export const snake = (name) => name.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_|_$/g, "");

export class Skeleton {
  constructor(nodes) {
    const n = (this.count = nodes.length);
    this.names = nodes.map((node) => node.name); this.parent = Int16Array.from(nodes, (node) => node.parent);
    this.feet = new Float32Array(3 * n); this.turn = new Float32Array(4 * n); this.size = new Float32Array(3 * n).fill(1); this.world = new Float32Array(12 * n); this.whole = new Float32Array(4 * n); this.first = new Int16Array(n).fill(-1);
    nodes.forEach((node, i) => { this.feet.set(node.feet ?? [0, 0, 0], 3 * i); this.turn.set(node.turn ?? NO_TURN, 4 * i); this.size.set(node.size ?? [1, 1, 1], 3 * i); });
    layWorld(this, this.feet, this.turn, this.size, this.world, this.whole);
    this.found = new Map(); this.under = new Map();
    this.means = this.names.map(meaningOf);
    const spine = [];
    for (let i = 0; i < n; i++) { const p = this.parent[i]; if (p >= 0 && this.first[p] < 0) this.first[p] = i; if (this.means[i] === "Spine") spine.push(i); }
    spine.forEach((i, k) => { this.means[i] = k ? "Spine" + k : "Spine"; });
    this.spine = spine;
    this.byMeaning = new Map();
    for (let i = n - 1; i >= 0; i--) if (this.means[i]) this.byMeaning.set(this.means[i], i);
    const has = (name) => this.byMeaning.has(name), at = (name, k) => this.world[12 * this.byMeaning.get(name) + 4 * k + 3];
    this.isHuman = ["Hips", "LeftUpLeg", "RightUpLeg", "LeftLeg", "RightLeg", "LeftArm", "RightArm", "Head"].every(has);
    this.hips = has("Hips") ? this.byMeaning.get("Hips") : -1;
    const floor = has("LeftFoot") && has("RightFoot") ? Math.min(at("LeftFoot", 1), at("RightFoot", 1)) : 0;
    this.high = this.hips >= 0 ? Math.max(1e-6, at("Hips", 1) - floor) : 1;
    this.hipsHigh = this.hips >= 0 ? Math.max(1e-6, at("Hips", 1)) : 1;
    this.ahead = [0, 0, -1];
    if (has("LeftUpLeg") && has("RightUpLeg")) { const x = at("RightUpLeg", 0) - at("LeftUpLeg", 0), z = at("RightUpLeg", 2) - at("LeftUpLeg", 2), long = Math.hypot(x, z); if (long > 1e-6) this.ahead = [z / long, 0, -x / long]; }
  }
  find(name) {
    let at = this.found.get(name);
    if (at !== undefined) return at;
    const low = String(name).toLowerCase(), plain = bare(String(name)), means = meaningOf(String(name));
    at = this.names.indexOf(name);
    if (at < 0) at = this.names.findIndex((one) => one.toLowerCase() === low);
    if (at < 0) at = this.names.findIndex((one) => bare(one) === plain && plain !== "");
    if (at < 0 && means === "Spine") { const digit = Number(/(\d+)\D*$/.exec(name)?.[1] ?? 0); at = this.spine[Math.min(digit, this.spine.length - 1)] ?? -1; }
    if (at < 0 && means) at = this.byMeaning.get(means) ?? -1;
    if (at < 0) { const wanted = snake(String(name)); at = this.names.findIndex((one) => snake(one) === wanted); }
    this.found.set(name, at);
    return at;
  }
  below(top) {
    let list = this.under.get(top);
    if (!list) { list = new Uint8Array(this.count); if (top >= 0) { list[top] = 1; for (let i = top + 1; i < this.count; i++) if (this.parent[i] >= 0 && list[this.parent[i]]) list[i] = 1; } this.under.set(top, list); }
    return list;
  }
}
const own = new Float32Array(12);
export function layWorld(skeleton, feet, turn, size, world, whole, from = 0) {
  const { parent, count } = skeleton;
  for (let i = from; i < count; i++) {
    const p = parent[i];
    if (p < 0) { placed(world, 12 * i, turn, 4 * i, feet, 3 * i, size, 3 * i); for (let k = 0; k < 4; k++) whole[4 * i + k] = turn[4 * i + k]; } else { placed(own, 0, turn, 4 * i, feet, 3 * i, size, 3 * i); joined(world, 12 * i, world, 12 * p, own, 0); times(whole, 4 * i, whole, 4 * p, turn, 4 * i); }
  }
}

export class Clip {
  constructor({ name, duration, tracks, source = null, loops = null, offsets = false, units = "metres" }) { Object.assign(this, { name, duration: Math.max(duration, 1e-3), tracks, source, loops, offsets, units, bound: new Map() }); }
  bind(skeleton) { let its = this.bound.get(skeleton); if (!its) this.bound.set(skeleton, (its = this.offsets ? laidOver(this, skeleton) : this.source === skeleton || !this.source ? straight(this, skeleton) : retarget(this, skeleton))); return its; }
}
const WIDE = { turn: 4, feet: 3, size: 3 };
const mended = (tracks) => { for (const track of tracks) if (track.kind === "turn") { const v = track.values; for (let i = 4; i < v.length; i += 4) if (v[i] * v[i - 4] + v[i + 1] * v[i - 3] + v[i + 2] * v[i - 2] + v[i + 3] * v[i - 1] < 0) for (let k = 0; k < 4; k++) v[i + k] = -v[i + k]; } return tracks; };
const bundle = (tracks) => ({ tracks: mended(tracks.filter((track) => track.kind !== "morph")), morphs: tracks.filter((track) => track.kind === "morph") });

function straight(clip, skeleton) {
  return bundle(clip.tracks.flatMap((track) => { if (track.kind === "morph") return [track]; const at = track.at ?? skeleton.find(track.bone); return at < 0 ? [] : [{ ...track, at }]; }));
}
function pushed(skeleton, at, x, y, z) { const p = skeleton.parent[at]; if (p < 0) return [x, y, z]; const m = undone(skeleton.world, 12 * p); return [m[0] * x + m[1] * y + m[2] * z, m[4] * x + m[5] * y + m[6] * z, m[8] * x + m[9] * y + m[10] * z]; }
function laidOver(clip, skeleton) {
  const missed = [], unit = clip.units === "hips" ? skeleton.hipsHigh : 1;
  const tracks = clip.tracks.flatMap((track) => {
    const at = skeleton.find(track.bone);
    if (at < 0) { missed.push(track.bone); return []; }
    const values = new Float32Array(track.values.length), wide = WIDE[track.kind];
    for (let i = 0; i < values.length; i += wide) {
      if (track.kind === "turn") times(values, i, skeleton.turn, 4 * at, track.values, i);
      else if (track.kind === "size") for (let k = 0; k < 3; k++) values[i + k] = skeleton.size[3 * at + k] * track.values[i + k];
      else { const by = pushed(skeleton, at, track.values[i] * unit, track.values[i + 1] * unit, track.values[i + 2] * unit); for (let k = 0; k < 3; k++) values[i + k] = skeleton.feet[3 * at + k] + by[k]; }
    }
    return [{ ...track, at, values }];
  });
  if (missed.length && !tracks.length) tell(new Error("the clip '" + clip.name + "' moves " + missed.join(", ") + ", and this body has only " + skeleton.names.join(", ")), clip.name);
  return bundle(tracks);
}

const LIMBS = { LeftArm: "LeftForeArm", RightArm: "RightForeArm", LeftForeArm: "LeftHand", RightForeArm: "RightHand", LeftUpLeg: "LeftLeg", RightUpLeg: "RightLeg", LeftLeg: "LeftFoot", RightLeg: "RightFoot" };
export function pairs(source, target) {
  const out = new Map(), few = source.spine.length < target.spine.length ? source.spine : target.spine, many = few === source.spine ? target.spine : source.spine;
  few.forEach((at, k) => { const other = many[few.length < 2 ? 0 : Math.round((k * (many.length - 1)) / (few.length - 1))]; if (few === source.spine) out.set(at, other); else out.set(other, at); });
  for (const [name, at] of source.byMeaning) if (!name.startsWith("Spine")) { const to = target.byMeaning.get(name); if (to !== undefined) out.set(at, to); }
  if (!source.isHuman || !target.isHuman) source.names.forEach((name, i) => { if (!out.has(i)) { const to = target.names.indexOf(name) >= 0 ? target.names.indexOf(name) : target.find(name); if (to >= 0) out.set(i, to); } });
  return out;
}
function retarget(clip, target) {
  const { source } = clip, map = pairs(source, target), back = new Map([...map].map(([a, b]) => [b, a]));
  if (!map.size) { tell(new Error("no bone of the clip '" + clip.name + "' is on this body, whose bones are " + target.names.join(", ")), clip.name); return { tracks: [], morphs: [] }; }
  const face = between(source.ahead, target.ahead), turned = new Set(clip.tracks.filter((track) => track.kind === "turn").map((track) => track.at ?? source.find(track.bone))), swings = new Map(), way = (skeleton, a, b) => [3, 7, 11].map((k) => skeleton.world[12 * b + k] - skeleton.world[12 * a + k]);
  const swingOf = (at) => {
    if (at < 0) return NO_TURN;
    let its = swings.get(at);
    if (its) return its;
    const from = back.get(at), child = LIMBS[target.means[at]], sourceChild = child && source.byMeaning.get(child), targetChild = child && target.byMeaning.get(child);
    if (from !== undefined && !turned.has(from)) its = NO_TURN;
    else if (from !== undefined && sourceChild !== undefined && targetChild !== undefined) { const [x, y, z] = way(source, from, sourceChild); its = between(way(target, at, targetChild), turnBy(face, 0, x, y, z, [0, 0, 0])); }
    else its = /Hand/.test(target.means[at] ?? "") ? swingOf(target.parent[at]) : NO_TURN;
    swings.set(at, its);
    return its;
  };
  const wholeOf = (skeleton, at) => (at < 0 ? NO_TURN : [...skeleton.whole.subarray(4 * at, 4 * at + 4)]);
  const mappedUp = (at) => { let p = target.parent[at]; while (p >= 0 && !back.has(p)) p = target.parent[p]; return p; };
  const tracks = clip.tracks.flatMap((track) => {
    if (track.kind === "morph") return [track];
    const from = track.at ?? source.find(track.bone), at = map.get(from);
    if (at === undefined || track.kind === "size") return [];
    if (track.kind === "turn") {
      const up = source.parent[from], over = mappedUp(at), upTarget = target.parent[at];
      const before = chain(undo(wholeOf(target, upTarget)), undo(swingOf(over)), face, wholeOf(source, up)), after = chain(undo(wholeOf(source, from)), undo(face), swingOf(at), wholeOf(target, at)), values = new Float32Array(track.values.length), half = [0, 0, 0, 1];
      for (let i = 0; i < values.length; i += 4) { times(half, 0, before, 0, track.values, i); times(values, i, half, 0, after, 0); level(values, i); }
      return [{ ...track, at, values }];
    }
    if (at !== target.hips && (source.isHuman || target.isHuman)) return [];
    const ratio = at === target.hips && from === source.hips ? target.high / source.high : 1, p = source.parent[from], m = p < 0 ? null : source.world, values = new Float32Array(track.values.length), rest = source.feet, w = 12 * p, moved = [0, 0, 0];
    for (let i = 0; i < values.length; i += 3) {
      const x = track.values[i] - rest[3 * from], y = track.values[i + 1] - rest[3 * from + 1], z = track.values[i + 2] - rest[3 * from + 2];
      if (m) turnBy(face, 0, m[w] * x + m[w + 1] * y + m[w + 2] * z, m[w + 4] * x + m[w + 5] * y + m[w + 6] * z, m[w + 8] * x + m[w + 9] * y + m[w + 10] * z, moved); else turnBy(face, 0, x, y, z, moved);
      const by = pushed(target, at, moved[0] * ratio, moved[1] * ratio, moved[2] * ratio);
      for (let k = 0; k < 3; k++) values[i + k] = target.feet[3 * at + k] + by[k];
    }
    return [{ ...track, at, values }];
  });
  return bundle(tracks);
}

const EASES = { linear: (x) => x, easeIn: (x) => x * x, easeOut: (x) => 1 - (1 - x) ** 2, easeInOut: (x) => (x < 0.5 ? 2 * x * x : 1 - 2 * (1 - x) ** 2), step: () => 0, hold: () => 0 };
const FPS = 30, MOST = 4096;
const listOf = (v) => (Array.isArray(v) ? v : [v.x ?? 0, v.y ?? 0, v.z ?? 0]);
export function baked(name, fn, { duration = fn.duration ?? 1, fps = fn.fps ?? FPS, units = fn.units, loops = fn.loop ?? null } = {}) {
  const many = Math.min(MOST, Math.max(2, Math.ceil(duration * fps - 1e-6) + 1)), at = Float32Array.from({ length: many }, (_, k) => (k * duration) / (many - 1)), found = new Map();
  for (let k = 0; k < many; k++) {
    const pose = fn(at[k]) ?? {};
    for (const bone in pose) for (const [key, kind] of [["rotation", "turn"], ["position", "feet"], ["scale", "size"]]) {
      const value = pose[bone]?.[key];
      if (value === undefined || value === null) continue;
      const id = kind + bone, wide = WIDE[kind];
      let track = found.get(id);
      if (!track) { track = { bone, kind, times: at, values: new Float32Array(many * wide), step: false }; for (let i = 0; i < many; i++) track.values.set(kind === "turn" ? NO_TURN : kind === "size" ? [1, 1, 1] : [0, 0, 0], i * wide); found.set(id, track); }
      track.values.set(kind === "turn" ? turnOf(value.w === undefined && !Array.isArray(value) && value.x !== undefined ? listOf(value) : value) : kind === "size" && typeof value === "number" ? [value, value, value] : listOf(value).slice(0, 3), k * wide);
    }
  }
  return new Clip({ name, duration, tracks: [...found.values()], offsets: true, units, loops });
}
function reader(keys, duration) {
  if (!Array.isArray(keys)) { const value = typeof keys === "object" && keys !== null ? keys.value : keys; return () => value; }
  if (typeof keys[0] !== "object") return (t) => { const x = (t / duration) * (keys.length - 1), i = Math.max(0, Math.min(keys.length - 2, Math.floor(x))); return keys.length < 2 ? keys[0] : keys[i] + (keys[i + 1] - keys[i]) * Math.min(1, x - i); };
  const even = duration / Math.max(1, keys.length - 1), long = keys.map((key) => key.duration ?? even);
  return (t) => { let i = 0; while (i < keys.length - 1 && t >= long[i]) t -= long[i++]; if (i >= keys.length - 1) return keys.at(-1).value; const share = (EASES[keys[i].easing] ?? EASES.linear)(Math.min(1, t / long[i])); return keys[i].value + (keys[i + 1].value - keys[i].value) * share; };
}
const PARTS = new Set(["pitch", "yaw", "roll", "x", "y", "z", "scale"]);
export function inline(spec) {
  const duration = spec.duration ?? 1, bones = Object.entries(spec.tracks ?? {}).map(([bone, keys]) => { for (const part in keys) if (!PARTS.has(part)) throw new Error("a clip's track has '" + part + "'; it reads " + [...PARTS].join(", ")); return [bone, Object.fromEntries(Object.entries(keys).map(([part, value]) => [part, reader(value, duration)]))]; });
  return baked("an inline clip", (t) => Object.fromEntries(bones.map(([bone, read]) => {
    const out = {}, number = (part) => read[part]?.(t) ?? 0;
    if (read.pitch || read.yaw || read.roll) out.rotation = [number("pitch"), number("yaw"), number("roll")];
    if (read.x || read.y || read.z) out.position = [number("x"), number("y"), number("z")];
    if (read.scale) out.scale = read.scale(t);
    return [bone, out];
  })), { duration, fps: spec.fps ?? FPS, loops: spec.loop ?? null });
}

export function nearest(names, want) {
  const plain = (text) => text.replace(/^.*\|/, "").toLowerCase().replace(/[^a-z0-9]/g, ""), wanted = plain(want), all = names.map(plain);
  for (const fits of [(one) => one === wanted, (one) => one.startsWith(wanted), (one) => one.includes(wanted)]) { let best = -1; all.forEach((one, i) => { if (wanted && fits(one) && (best < 0 || one.length < all[best].length)) best = i; }); if (best >= 0) return best; }
  return -1;
}
export const library = { file: null, has: () => false };
const authored = new Map(), inlines = new Map();
const isAddress = (text) => /\.glb($|\?)/.test(text) || /^\/?cdn\//.test(text);
function authoredClip(ref) {
  const had = authored.get(ref);
  if (had !== undefined) return had;
  let fn = desk.world?.clipOf?.(ref) ?? null;
  const [path, name] = ref.split("#");
  if (!fn && path) { const its = moduleOf(path); if (its.module) { fn = its.module[name] ?? null; if (!fn) throw new Error(path + " exports no clip '" + name + "'"); } }
  if (!fn) return null;
  const clip = baked(ref, fn);
  authored.set(ref, clip);
  return clip;
}
export function forgetAuthored(ref) { if (ref === undefined) authored.clear(); else authored.delete(ref); }
export function clipFor(ref, clips) {
  if (typeof ref === "function") { let key = authored.get(ref); if (!key) authored.set(ref, (key = baked(ref.name || "a clip", ref))); return key; }
  if (ref !== null && typeof ref === "object") {
    const key = JSON.stringify(ref);
    let its = inlines.get(key);
    if (!its) { if (inlines.size > 511) inlines.clear(); inlines.set(key, (its = inline(ref))); }
    return its;
  }
  if (ref.includes("#")) return authoredClip(ref);
  if (isAddress(ref)) { const its = library.file(ref); if (its.error) return fallback(clips, ref, its.error); return its.isRead ? its.clips[0] ?? (its.isStandIn ? standsIn(clips, ref) : fallback(clips, ref, new Error("it holds no clip"))) : null; }
  const at = nearest(clips.map((clip) => clip.name), ref);
  if (at >= 0) return clips[at];
  const words = snake(ref).replaceAll("_", "-");
  for (const name of ["cdn/clip-" + words + "-loop.glb", "cdn/clip-" + words + ".glb"]) if (library.has(name)) return clipFor(name, clips);
  return fallback(clips, ref, new Error("no such clip"));
}
const missed = new Set();
export function warnOnce(name, words) { if (missed.has(name)) return; missed.add(name); console.warn(words); }
const calm = (clips) => clips[Math.max(0, nearest(clips.map((clip) => clip.name), "idle"))] ?? false;
function standsIn(clips, ref) { warnOnce(ref, "the clip '" + ref + "' is an empty stand-in until the pages workflow has fetched the real one"); return calm(clips); }
function fallback(clips, ref, error) {
  tell(new Error("the clip '" + ref + "' is not played: " + error.message + (clips.length ? "; this body has " + clips.map((clip) => clip.name).join(", ") : "")), ref);
  return calm(clips);
}

const VOICE = 0.15;
const ONCE = /^(jump|land|die|death|dead|attack|hit|kick|throw|roll|open|close|fire|shoot|reload)/i, EASE = 0.2;
const loopOf = (spec, clip) => { const { loop } = spec, own = plainLoop(spec, clip); return own === 1 && spec.direction === "alternate" ? 2 : own; };
const plainLoop = (spec, clip) => { const { loop } = spec; if (loop !== undefined && loop !== null) return loop === true || loop === "loop" || loop === "repeat" ? 1 : loop === "pingpong" ? 2 : 0; if (typeof spec.clip === "string" && isAddress(spec.clip)) return /-loop\.glb/.test(spec.clip) ? 1 : 0; if (clip.loops !== null) return clip.loops ? 1 : 0; return ONCE.test(clip.name.replace(/^.*\|/, "")) ? 0 : 1; };
const keyOf = (ref) => (typeof ref === "object" && ref !== null ? JSON.stringify(ref) : ref);
const isAdded = (spec) => spec.additive === true || spec.blend === "additive" || spec.blend === "add", isOver = (spec) => spec.blend === "override", paceIn = (spec) => (spec.speed ?? 1) * (spec.direction === "reverse" ? -1 : 1);

const seekOf = (spec) => (spec.time === undefined || spec.time === null ? null : spec.timeAt === undefined || spec.timeAt === null ? spec.time : spec.time + (paceIn(spec) * ((desk.world?.now?.() ?? spec.timeAt) - spec.timeAt)) / 1000);
class Play {
  constructor(channel, spec) { this.channel = channel; this.key = keyOf(spec.clip); this.spec = spec; this.clip = null; this.bound = null; this.at = 0; this.ran = 0; this.fade = 0; this.leaves = false; this.done = false; this.lost = false; this.mask = null; this.cursors = null; this.seek = seekOf(spec); this.loop = 0; this.voice = 1; }
}
let sumTurn = new Float32Array(256), sumFeet = new Float32Array(192), sumSize = new Float32Array(192), weighs = new Float32Array(192), fades = new Float32Array(192);
const roomFor = (n) => { if (4 * n > sumTurn.length) { sumTurn = new Float32Array(8 * n); sumFeet = new Float32Array(6 * n); sumSize = new Float32Array(6 * n); weighs = new Float32Array(6 * n); fades = new Float32Array(6 * n); } };
const got = new Float32Array(4), first = new Float32Array(4), none = new Float32Array([0, 0, 0, 1]);

export function sample(track, t, cursor, out, wide = WIDE[track.kind]) {
  const { times: at, values, step } = track, last = at.length - 1;
  let i = cursor;
  if (i > last || at[i] > t) i = 0;
  if (last - i > 32 && at[Math.min(last, i + 16)] <= t) { let low = i, high = last; while (low < high) { const mid = (low + high + 1) >> 1; if (at[mid] <= t) low = mid; else high = mid - 1; } i = low; }
  while (i < last && at[i + 1] <= t) i++;
  const a = i * wide;
  if (i === last || step || t <= at[i]) { for (let k = 0; k < wide; k++) out[k] = values[a + k]; return i; }
  const share = (t - at[i]) / (at[i + 1] - at[i] || 1), b = a + wide;
  for (let k = 0; k < wide; k++) out[k] = values[a + k] + (values[b + k] - values[a + k]) * share;
  if (track.kind === "turn") level(out, 0);
  return i;
}

function treadsOf(skeleton) {
  if (skeleton.treads) return skeleton.treads;
  const { byMeaning, world, count, first } = skeleton, sides = ["Left", "Right"].map((side) => ["Foot", "ToeBase"].map((name) => byMeaning.get(side + name)).filter((at) => at !== undefined));
  let low = Infinity, top = -Infinity;
  for (let i = 0; i < count; i++) { low = Math.min(low, world[12 * i + 7]); top = Math.max(top, world[12 * i + 7]); }
  const isPair = sides.every((side) => side.length > 0), feet = isPair ? sides : Array.from({ length: count }, (_, i) => [i]).filter(([i]) => first[i] < 0 && skeleton.parent[i] >= 0 && world[12 * i + 7] <= low + 0.15 * (top - low));
  return (skeleton.treads = { feet, isPair, high: isPair ? skeleton.high : top - low });
}
const middleOf = (list) => list.sort((a, b) => a - b)[list.length >> 1];
const LEAST_PACE = 0.12, PLANTED = 0.15, LEAST_LIFT = 0.02;
export function paceOf(skeleton, clip) {
  const { feet: sides, isPair, high } = treadsOf(skeleton), { tracks } = clip.bind(skeleton);
  if (!sides.length || !tracks.length || clip.duration < 0.1) return 0;
  const many = Math.max(24, Math.min(240, Math.ceil(clip.duration * 60))), dt = clip.duration / many, n = skeleton.count, feet = Float32Array.from(skeleton.feet), turn = Float32Array.from(skeleton.turn), size = Float32Array.from(skeleton.size), world = new Float32Array(12 * n), whole = new Float32Array(4 * n), value = new Float32Array(4), cursors = new Uint16Array(tracks.length);
  const joints = sides.flat(), lead = skeleton.hips >= 0 ? skeleton.hips : Math.max(0, skeleton.parent.findIndex((up) => up < 0)), paths = joints.map(() => new Float32Array(3 * (many + 1))), way = [0, 0], from = [0, 0];
  for (let k = 0; k <= many; k++) {
    for (let i = 0; i < tracks.length; i++) { const { at, kind } = tracks[i], wide = WIDE[kind], out = kind === "turn" ? turn : kind === "feet" ? feet : size; cursors[i] = sample(tracks[i], k * dt, cursors[i], value); for (let e = 0; e < wide; e++) out[wide * at + e] = value[e]; }
    layWorld(skeleton, feet, turn, size, world, whole);
    joints.forEach((at, j) => { for (let e = 0; e < 3; e++) paths[j][3 * k + e] = world[12 * at + 4 * e + 3]; });
    if (k === 0) { from[0] = world[12 * lead + 3]; from[1] = world[12 * lead + 11]; }
  }
  const drift = [(world[12 * lead + 3] - from[0]) / clip.duration, (world[12 * lead + 11] - from[1]) / clip.duration], steps = [];
  for (const path of paths) {
    let low = Infinity, top = -Infinity;
    for (let i = 1; i < path.length; i += 3) { low = Math.min(low, path[i]); top = Math.max(top, path[i]); }
    if (top - low < LEAST_LIFT * high) continue;
    const least = low + PLANTED * (top - low);
    for (let k = 0; k < many; k++) { const a = 3 * k, b = a + 3; if (path[a + 1] <= least && path[b + 1] <= least) steps.push([(path[b] - path[a]) / dt - drift[0], (path[b + 2] - path[a + 2]) / dt - drift[1]]); }
  }
  if (!steps.length) return 0;
  for (const [x, z] of steps) { way[0] += x; way[1] += z; }
  const long = Math.hypot(way[0], way[1]);
  if (long < 1e-6) return 0;
  way[0] /= long; way[1] /= long;
  const pace = middleOf(steps.map(([x, z]) => x * way[0] + z * way[1]));
  if (pace < LEAST_PACE || long / steps.length < 0.5 * middleOf(steps.map(([x, z]) => Math.hypot(x, z)))) return 0;
  if (isPair) {
    const along = (path) => { const list = Array.from({ length: many + 1 }, (_, k) => path[3 * k] * way[0] + path[3 * k + 2] * way[1] - k * dt * (drift[0] * way[0] + drift[1] * way[1])), mean = list.reduce((sum, v) => sum + v, 0) / list.length; return list.map((v) => v - mean); }, left = along(paths[0]), right = along(paths[sides[0].length]);
    if (left.reduce((sum, v, k) => sum + v * right[k], 0) >= 0) return 0;
  }
  return pace;
}

export class Mixer {
  constructor(skeleton, clips, { morphs = [], where = "a clip", onEnd = null, talks = null } = {}) { Object.assign(this, { skeleton, clips, morphs, where, onEnd, talks, plays: [], hasPosed: false, keys: new Float32Array(3 * morphs.length) }); }
  play(channel) { for (const play of this.plays) if (play.channel === channel && !play.leaves) return play; return null; }
  set(channel, given) {
    const had = this.play(channel), spec = typeof given === "string" ? { clip: given } : typeof given === "number" ? had && { ...had.spec, weight: given } : given && typeof given === "object" && !given.clip && had ? { ...had.spec, ...given, clip: had.spec.clip } : given;
    if (!spec || typeof spec !== "object" || !spec.clip) { if (had) this.leave(had); return; }
    if (had && had.key === keyOf(spec.clip)) { if (spec.time !== undefined && (spec.time !== had.spec.time || spec.timeAt !== had.spec.timeAt)) had.seek = seekOf(spec); if (JSON.stringify(spec.mask) !== JSON.stringify(had.spec.mask)) had.mask = this.maskOf(spec.mask); had.spec = spec; if (had.clip) had.loop = loopOf(spec, had.clip); return; }
    if (had) this.leave(had, spec.blendIn);
    this.plays.push(new Play(channel, spec));
  }
  sync(anim) { for (const play of this.plays) if (!play.leaves && (anim?.[play.channel] ?? null) === null) this.leave(play); for (const channel in anim ?? {}) this.set(channel, anim[channel]); }
  leave(play, blend) { play.leaves = true; play.blend = play.spec.blendOut ?? blend ?? EASE; }
  maskOf(mask) {
    if (!mask) return null;
    const { skeleton } = this, spec = typeof mask === "string" ? { from: mask } : Array.isArray(mask) ? { bones: mask } : mask, out = new Uint8Array(skeleton.count), names = [spec.from ?? []].flat();
    const seat = (name) => { const at = skeleton.find(name); if (at < 0) tell(new Error("a mask names the bone '" + name + "', and this body has " + skeleton.names.join(", ")), this.where); return at; };
    for (const name of names) { const under = skeleton.below(seat(name)); for (let i = 0; i < out.length; i++) out[i] |= under[i]; }
    for (const name of spec.bones ?? []) { const at = seat(name); if (at >= 0) out[at] = 1; }
    if (!names.length && !spec.bones) out.fill(1);
    for (const name of [spec.except ?? []].flat()) { const under = skeleton.below(seat(name)); for (let i = 0; i < out.length; i++) if (under[i]) out[i] = 0; }
    return out;
  }
  ready(play) {
    if (play.clip) return true;
    if (play.lost) return false;
    let clip = null;
    try { clip = clipFor(play.spec.clip, this.clips); if (clip) play.bound = clip.bind(this.skeleton); } catch (error) { clip = false; tell(error, this.where + " " + play.channel); }
    if (clip === null) return false;
    if (clip === false) { play.lost = true; return false; }
    play.clip = clip; play.cursors = new Uint16Array(play.bound.tracks.length + play.bound.morphs.length); play.mask = this.maskOf(play.spec.mask); play.loop = loopOf(play.spec, clip);
    if (paceIn(play.spec) < 0) play.at = clip.duration;
    if (!this.hasPosed) play.fade = 1;
    return true;
  }
  tick(dt) {
    let isLive = false, others = 0;
    for (const play of this.plays) if (!play.leaves && !play.done && play.clip) others++;
    for (let i = this.plays.length - 1; i >= 0; i--) {
      const play = this.plays[i];
      if (!this.ready(play)) { if (play.leaves) this.plays.splice(i, 1); else if (!play.lost) isLive = true; continue; }
      const { spec, clip } = play, { duration } = clip, step = dt * paceIn(spec);
      if (play.seek !== null) { play.at = play.seek; play.seek = null; play.done = false; } else if (!play.done) play.at += step;
      play.ran += dt;
      if (spec.talking === true) { const wants = this.talks?.() === false ? 0 : 1; if (play.voice !== wants) { play.voice = wants ? Math.min(1, play.voice + dt / VOICE) : Math.max(0, play.voice - dt / VOICE); isLive = true; } } else play.voice = 1;
      if (play.loop === 1) play.at = ((play.at % duration) + duration) % duration; else if (play.loop === 2) play.at = ((play.at % (2 * duration)) + 2 * duration) % (2 * duration);
      const isPast = play.loop === 0 && (step < 0 ? play.at <= 0 : play.at >= duration), isOut = spec.duration !== undefined && play.ran >= spec.duration;
      if (!play.done && !play.leaves && (isPast || isOut)) { play.done = true; others--; this.onEnd?.(play.channel); }
      if (play.loop === 0) play.at = Math.max(0, Math.min(duration, play.at));
      const goes = play.leaves || (play.done && spec.clampWhenFinished !== true && others > 0), blend = goes ? play.blend ?? spec.blendOut ?? EASE : spec.blendIn ?? EASE;
      const change = blend > 0 ? dt / blend : 1;
      play.fade = goes ? Math.max(0, play.fade - change) : Math.min(1, play.fade + change);
      if (goes ? play.fade > 0 : !play.done || play.fade < 1) isLive = true;
      if (play.leaves && play.fade <= 0) { this.plays.splice(i, 1); this.isNews = true; }
    }
    const news = isLive || this.isNews === true;
    this.isNews = isLive;
    return news;
  }
  time(play) { const { duration } = play.clip; return play.loop === 2 && play.at > duration ? 2 * duration - play.at : play.at; }
  lay(feet, turn, size, morph = null) {
    const { skeleton } = this, n = skeleton.count;
    feet.set(skeleton.feet); turn.set(skeleton.turn); size.set(skeleton.size); morph?.fill(0);
    if (!this.plays.length) return;
    roomFor(n);
    sumTurn.fill(0, 0, 4 * n); sumFeet.fill(0, 0, 3 * n); sumSize.fill(0, 0, 3 * n); weighs.fill(0, 0, 3 * n); fades.fill(0, 0, 3 * n);
    const { keys } = this, many = this.morphs.length;
    keys.fill(0);
    for (const play of this.plays) {
      if (!play.clip || play.fade <= 0) continue;
      this.hasPosed = true;
      if (isAdded(play.spec) || isOver(play.spec)) continue;
      const { tracks, morphs } = play.bound, { mask, cursors } = play, share = play.fade * play.voice, weight = share * (play.spec.weight ?? 1), t = this.time(play);
      if (weight <= 0) continue;
      if (morph) for (let k = 0; k < morphs.length; k++) { const track = morphs[k]; cursors[tracks.length + k] = sample(track, t, cursors[tracks.length + k], got, 1); const at = this.morphs.indexOf(track.bone); if (at >= 0) { keys[at] += got[0] * weight; keys[many + at] += weight; keys[2 * many + at] += share; } }
      for (let k = 0; k < tracks.length; k++) {
        const track = tracks[k], { at, kind } = track;
        if (mask && !mask[at]) continue;
        cursors[k] = sample(track, t, cursors[k], got);
        if (kind === "turn") { const o = 4 * at, sign = sumTurn[o] * got[0] + sumTurn[o + 1] * got[1] + sumTurn[o + 2] * got[2] + sumTurn[o + 3] * got[3] < 0 ? -weight : weight; for (let e = 0; e < 4; e++) sumTurn[o + e] += got[e] * sign; weighs[at] += weight; fades[at] += share; }
        else { const out = kind === "feet" ? sumFeet : sumSize, o = 3 * at, w = (kind === "feet" ? n : 2 * n) + at; for (let e = 0; e < 3; e++) out[o + e] += got[e] * weight; weighs[w] += weight; fades[w] += share; }
      }
    }
    for (let i = 0; i < n; i++) {
      if (weighs[i] > 0) { level(sumTurn, 4 * i); toward(turn, 4 * i, sumTurn, 4 * i, Math.min(1, fades[i])); }
      if (weighs[n + i] > 0) { const share = Math.min(1, fades[n + i]), by = share / weighs[n + i]; for (let e = 0; e < 3; e++) feet[3 * i + e] = feet[3 * i + e] * (1 - share) + sumFeet[3 * i + e] * by; }
      if (weighs[2 * n + i] > 0) { const share = Math.min(1, fades[2 * n + i]), by = share / weighs[2 * n + i]; for (let e = 0; e < 3; e++) size[3 * i + e] = size[3 * i + e] * (1 - share) + sumSize[3 * i + e] * by; }
    }
    if (morph) for (let k = 0; k < many; k++) if (keys[many + k] > 0) morph[k] = (keys[k] / keys[many + k]) * Math.min(1, keys[2 * many + k]);
    for (const play of this.plays) if (play.clip && play.fade > 0 && isOver(play.spec) && !isAdded(play.spec)) this.cover(play, feet, turn, size, morph);
    for (const play of this.plays) if (play.clip && play.fade > 0 && isAdded(play.spec)) this.add(play, feet, turn, morph);
  }
  cover(play, feet, turn, size, morph) {
    const { tracks, morphs } = play.bound, { mask, cursors } = play, weight = Math.min(1, play.fade * play.voice * (play.spec.weight ?? 1)), t = this.time(play);
    if (weight <= 0) return;
    for (let k = 0; k < tracks.length; k++) {
      const track = tracks[k], { at, kind } = track;
      if (mask && !mask[at]) continue;
      cursors[k] = sample(track, t, cursors[k], got);
      if (kind === "turn") toward(turn, 4 * at, got, 0, weight); else { const out = kind === "feet" ? feet : size; for (let e = 0; e < 3; e++) out[3 * at + e] += (got[e] - out[3 * at + e]) * weight; }
    }
    if (morph) for (let k = 0; k < morphs.length; k++) { const n = tracks.length + k, at = this.morphs.indexOf(morphs[k].bone); cursors[n] = sample(morphs[k], t, cursors[n], got, 1); if (at >= 0) morph[at] += (got[0] - morph[at]) * weight; }
  }
  add(play, feet, turn, morph) {
    const { tracks, morphs } = play.bound, { mask, cursors } = play, weight = play.fade * play.voice * (play.spec.weight ?? 1), t = this.time(play), { skeleton } = this, isOffset = play.clip.offsets;
    if (morph) for (let k = 0; k < morphs.length; k++) { const n = tracks.length + k, at = this.morphs.indexOf(morphs[k].bone); cursors[n] = sample(morphs[k], t, cursors[n], got, 1); if (at >= 0) morph[at] += (got[0] - morphs[k].values[0]) * weight; }
    for (let k = 0; k < tracks.length; k++) {
      const track = tracks[k], { at, kind, values } = track;
      if (mask && !mask[at]) continue;
      cursors[k] = sample(track, t, cursors[k], got);
      if (kind === "turn") {
        const from = isOffset ? skeleton.turn : values, o = isOffset ? 4 * at : 0;
        first[0] = -from[o]; first[1] = -from[o + 1]; first[2] = -from[o + 2]; first[3] = from[o + 3];
        times(first, 0, first, 0, got, 0); got.set(none); toward(got, 0, first, 0, Math.min(1, weight)); times(turn, 4 * at, turn, 4 * at, got, 0);
      } else if (kind === "feet") for (let e = 0; e < 3; e++) feet[3 * at + e] += weight * (got[e] - (isOffset ? skeleton.feet[3 * at + e] : values[e]));
    }
  }
}
