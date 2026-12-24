import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Texture, drawPass, screenProgram, makeGroup, viewRow, plain } from "./gpu.mjs";
import { Painted } from "./painted.mjs";
import { Kind, looked, MAIN_FORMAT } from "./materials.mjs";
import { lamps, air, SCREEN, CAMERA, heaven as more } from "./light.mjs";
import { shown, layerBit, where, watchers } from "./rows.mjs";
import { roomFor, drawRoom, dropRooms } from "./rooms.mjs";
import { COMMON } from "./words.mjs";
import { picturedAt, takeSeat, giveSeat, writeSeat, strikeSeat, strikeAt, crossingsSince } from "./portals.mjs";
import { View, main, Matrix4, Vector3, Quaternion } from "./view.mjs";
import { wearSky } from "./sky.mjs";
import { readLink } from "../world/travel.mjs";
import { TSL } from "./nodes.mjs";

const { vec2, vec3, uv, screenUV, mix, float } = TSL;
const WORD = 8, ONE = new Vector3(1, 1, 1), UP = new Vector3(0, 1, 0), NORTH = new Vector3(0, 0, -1), HALF_TURN = new Matrix4().makeRotationY(Math.PI);
const SHARE = { low: 0.4, medium: 0.7, high: 1, ultra: 1 }, WAIT = { low: 0.1, medium: 0.03, high: 0, ultra: 0 }, LONGEST = { low: 256, medium: 512, high: 768, ultra: 1024 }, STEP = 64, BODY = 1.8, BREAST = 1, FLAT = 0.7;
export const METRES = COMMON + "@group(1) @binding(0) var hdr: texture_2d<f32>;\n@group(1) @binding(1) var deep: texture_depth_2d;\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let at = vec2i(p.xy); let d = textureLoad(deep, at, 0); var metres = camera.range.y; if (d > 0.0) { let uv = p.xy * camera.size.zw; let q = camera.unprojection * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0); metres = clamp(-q.z / q.w, 0.0, camera.range.y); } return vec4f(textureLoad(hdr, at, 0).rgb, metres); }";
const finish = { program: null };
const finisher = () => (finish.program ??= screenProgram("bind 1 0 2 texture f32 2d\nbind 1 1 2 texture depth 2d\ntarget " + MAIN_FORMAT + " 15", METRES, "the picture of a view"));
const a = new Vector3(), b = new Vector3(), c = new Vector3(), d = new Vector3(), n = new Vector3(), eye = new Vector3(), turn = new Quaternion(), basis = new Matrix4(), near = new Matrix4(), far = new Matrix4(), pose = new Float64Array(7), size = new Vector3();
const point = (given, out) => (Array.isArray(given) ? out.set(given[0], given[1], given[2]) : out.set(given.x, given.y ?? 0, given.z));

export function secondsOf(given) { if (given === undefined || given === null) return 0; if (typeof given === "number") return given / 1000; const m = /^\s*([\d.]+)\s*(ms|s|m)?\s*$/.exec(given); if (!m) throw new Error("'" + given + "' is no cadence"); return +m[1] * { ms: 0.001, s: 1, m: 60 }[m[2] ?? "ms"]; }
export function facing(from, to, outTurn) { d.subVectors(from, to); if (d.lengthSq() < 1e-12) d.set(0, 0, 1); d.normalize(); a.crossVectors(Math.abs(d.y) > 0.9999 ? NORTH : UP, d).normalize(); b.crossVectors(d, a); return outTurn.setFromRotationMatrix(basis.makeBasis(a, b, d)); }
export function mirrored(world, at, normal, outEye, outTurn) {
  const { elements: w } = world, over = (x, y, z, out) => { const k = 2 * (x * normal.x + y * normal.y + z * normal.z); return out.set(x - k * normal.x, y - k * normal.y, z - k * normal.z); };
  over(w[0], w[1], w[2], a).negate(); over(w[4], w[5], w[6], b); over(w[8], w[9], w[10], c);
  outTurn.setFromRotationMatrix(basis.makeBasis(a, b, c));
  over(w[12] - at.x, w[13] - at.y, w[14] - at.z, outEye).add(at);
}
export function through(world, from, to, outEye, outTurn) { basis.copy(from).invert().multiply(world).premultiply(HALF_TURN).premultiply(to); basis.decompose(outEye, outTurn, size); }
export function cutAt(view, at, normal) {
  const v = view.view.elements, p = view.projection.elements, nx = v[0] * normal.x + v[4] * normal.y + v[8] * normal.z, ny = v[1] * normal.x + v[5] * normal.y + v[9] * normal.z, nz = v[2] * normal.x + v[6] * normal.y + v[10] * normal.z;
  const w = -(nx * (v[0] * at.x + v[4] * at.y + v[8] * at.z + v[12]) + ny * (v[1] * at.x + v[5] * at.y + v[9] * at.z + v[13]) + nz * (v[2] * at.x + v[6] * at.y + v[10] * at.z + v[14]));
  if (w > -view.near) return false;
  const deep = view.isFlat ? 1 : view.far, qx = (Math.sign(nx) / p[0]) * deep, qy = (Math.sign(ny) / p[5]) * deep, reach = nx * qx + ny * qy - nz * view.far + w;
  if (reach <= 1e-6) return false;
  const s = (view.isFlat ? 1 : view.far) / reach;
  p[2] = p[3] - s * nx; p[6] = p[7] - s * ny; p[10] = p[11] - s * nz; p[14] = p[15] - s * w;
  view.settle(a.fromArray(view.eye));
  return true;
}
export function windowed(from, corners) {
  const [p, q, r] = corners.map((one) => point(one, new Vector3())), right = q.clone().sub(p), up = r.clone().sub(p), wide = right.length(), high = up.length();
  right.normalize(); up.addScaledVector(right, -up.dot(right)).normalize();
  const back = new Vector3().crossVectors(right, up), away = p.clone().sub(from);
  let long = -away.dot(back);
  const flips = long < 0;
  if (flips) { right.negate(); back.negate(); long = -long; }
  if (!(long > 1e-6)) throw new Error("the eye lies in the plane of its corners");
  const x0 = away.dot(right) / long, x1 = x0 + (flips ? -wide : wide) / long, left = Math.min(x0, x1), rightmost = Math.max(x0, x1), low = away.dot(up) / long, top = low + high / long;
  return { turn: new Quaternion().setFromRotationMatrix(new Matrix4().makeBasis(right, up, back)), fov: (2 * Math.atan((top - low) / 2) * 180) / Math.PI, shift: [(rightmost + left) / (rightmost - left), (top + low) / (top - low)], ratio: (rightmost - left) / (top - low) };
}
export function hueOf(name) { let h = 2166136261; for (let k = 0; k < name.length; k++) h = Math.imul(h ^ name.charCodeAt(k), 16777619); return ((h >>> 0) % 360) / 360; }

const held = new Set();
const modeOf = ({ link, camera }) => (link !== undefined ? "door" : camera === "mirror" || camera?.mirror === true ? "mirror" : camera ? "screen" : null);

class Picture {
  constructor(spec, row, isScripted = false) { this.seat = isScripted ? takeSeat(where(row, "material")) : 0; this.exitAt = [0, 0, 0]; this.isSeen = false; this.isShut = false; this.row = row; this.texture = null; this.calls = new Set(); this.view = new View(); this.look = null; this.last = -Infinity; this.lamp = null; this.isOver = false; this.fault = null; this.set(spec); held.add(this); }
  set(spec) {
    const { view } = spec, sign = JSON.stringify(view);
    if (sign === this.sign) return;
    this.sign = sign; this.spec = view; this.mode = modeOf(view); this.fault = null; this.last = -Infinity; this.link = null;
    if (!this.mode) throw new Error("a view names neither a link nor a camera");
    if (this.mode === "door") { this.link = readLink(view.link); if (!this.link) throw new Error("'" + view.link + "' is no address of a place"); }
    this.isOut = Boolean(this.link?.world); this.fits = this.mode === "screen" && view.size === undefined && view.cadence === undefined;
    this.wait = secondsOf(view.cadence);
    const names = view.camera?.layers; this.mask = names ? names.reduce((mask, name) => mask | layerBit(name), 0) : 1;
    this.shine(null);
  }
  onReady(fn) { this.calls.add(fn); if (this.texture) fn(this); return () => this.calls.delete(fn); }
  drop() { if (this.isOver) return; this.isOver = true; held.delete(this); giveSeat(this.seat); this.seat = 0; this.texture?.drop(); this.texture = null; this.shine(null); this.calls.clear(); }
  mark(on, isVeiled = false) { const now = on ? 1 : isVeiled ? 2 : 0; if (this.look && this.look.at >= 0 && this.isOn !== now) { this.isOn = now; this.look.put(4 * WORD, on ? 1 : 0); this.look.put(4 * WORD + 1, isVeiled ? 1 : 0); } }
  shine(place) {
    const power = this.spec.spill ?? (this.mode === "door" ? 1 : 0);
    if (!place || !(power > 0)) { if (this.lamp) { lamps.delete(this.lamp); this.lamp = null; } return; }
    if (!this.lamp) lamps.add((this.lamp = { position: [0, 0, 0], direction: [0, 0, -1], colour: [0, 0, 0], range: 0, kind: 1, a: 0.15, b: 0.9, decay: 2, specular: 0, shades: false, place: null, hidden: false }));
    const { lamp } = this, its = this.face;
    for (let k = 0; k < 3; k++) { lamp.colour[k] = power * (0.35 * (more[32 + k] + more[36 + k]) + air.sky[k] + air.ambient[k]) * Math.min(6, its.wide * its.high); lamp.position[k] = its.at.getComponent(k) + its.out.getComponent(k) * 0.1; lamp.direction[k] = its.out.getComponent(k) * 0.9 - (k === 1 ? 0.43 : 0); }
    lamp.place = place; lamp.range = 4 + 3 * Math.max(its.wide, its.high);
  }
  seen() {
    const { row } = this, its = shown[row.num];
    if (!row.alive || row.place !== desk.place || !its || its.isHidden) return false;
    const box = its.box();
    if (!box) return false;
    const m = its.matrix.elements, spans = [0, 1, 2].map((k) => (box.max[k] - box.min[k]) * Math.hypot(m[4 * k], m[4 * k + 1], m[4 * k + 2])), least = spans.indexOf(Math.min(...spans)), thin = this.mode === "door" && !(least === 1 && spans[1] < 0.25 * spans[2]) ? 2 : least, face = this.face ??= { at: new Vector3(), out: new Vector3(), axes: [0, 0, 0], wide: 1, high: 1, deep: 0, away: 1, thin: 2, shape: 0 };
    face.at.set((box.min[0] + box.max[0]) / 2, (box.min[1] + box.max[1]) / 2, (box.min[2] + box.max[2]) / 2).applyMatrix4(its.matrix); face.out.set(m[4 * thin], m[4 * thin + 1], m[4 * thin + 2]).normalize().negate();
    face.thin = thin; face.spans = spans; face.low = box.min; face.top = box.max; face.deep = spans[thin] / 2; face.wide = spans[thin === 0 ? 2 : 0]; face.high = spans[thin === 1 ? 2 : 1];
    const r = Math.hypot(...spans) / 2, { planes } = main, { x, y, z } = face.at;
    for (let k = 0; k < planes.length; k += 4) if (planes[k] * x + planes[k + 1] * y + planes[k + 2] * z + planes[k + 3] < -r) return false;
    const away = Math.hypot(x - main.eye[0], y - main.eye[1], z - main.eye[2]);
    if (!main.isFlat && r < away * 0.004) return false;
    this.side = main.isFlat ? (main.ahead[0] * face.out.x + main.ahead[1] * face.out.y + main.ahead[2] * face.out.z < 0 ? 1 : -1) : (main.eye[0] - x) * face.out.x + (main.eye[1] - y) * face.out.y + (main.eye[2] - z) * face.out.z >= 0 ? 1 : -1;
    this.isShut = Boolean(this.fault) || this.isOut || (this.mode === "door" && this.spec.oneWay === true && this.side < 0);
    face.away = away; this.stand(m);
    if (this.isShut) { this.mark(false, !this.isOut && !this.fault); return false; }
    if (this.texture) this.mark(true);
    return true;
  }
  stand(m) {
    const { face, side } = this, { thin, axes } = face, u = thin === 0 ? 2 : 0, v = thin === 1 ? 2 : 1, flip = thin === 0 ? side < 0 : side > 0;
    axes[0] = axes[1] = axes[2] = 0;
    const lu = Math.hypot(m[4 * u], m[4 * u + 1], m[4 * u + 2]) || 1, lv = Math.hypot(m[4 * v], m[4 * v + 1], m[4 * v + 2]) || 1;
    for (let k = 0; k < 3; k++) { const d = main.eye[k] - face.at.getComponent(k); axes[0] += (d * m[4 * u + k]) / lu; axes[1] += (d * m[4 * v + k]) / lv; axes[2] += d * face.out.getComponent(k) * side; }
    if (flip) axes[0] = -axes[0];
    if (thin === 1) axes[1] = -axes[1];
    const { primitive } = this.row.data, type = primitive?.type ?? primitive?.kind;
    face.shape = type === "arch" ? 1 : ["circle", "disc", "cylinder", "sphere"].includes(type) ? 2 : 0;
  }
  aim() {
    const { world } = desk, { view, spec, row, face, mode } = this, { camera } = spec, share = SHARE[desk.quality] ?? 1, facts = { fov: main.last[7], near: main.near, far: main.far, flat: main.isFlat, size: main.last[11], squeeze: main.last[16], wide: Math.max(1, Math.round(desk.wide * share)), high: Math.max(1, Math.round(desk.high * share)) };
    let place = desk.place;
    view.layers = this.mask; view.small = 0.002;
    if (mode === "mirror") {
      n.copy(face.out).multiplyScalar(this.side); c.copy(face.at).addScaledVector(n, face.deep); const at = c.clone();
      mirrored(main.world, at, n, eye, turn);
      view.version = 0; view.look(eye, turn, facts); cutAt(view, at, n);
    } else if (mode === "door") {
      place = this.link.place ?? desk.place;
      const lot = world.lots.get(place) ?? world.layPlace(place), exit = this.exitOf(lot);
      near.compose(a.set(...world.poseOf(row, pose, true).subarray(0, 3)), turn.set(pose[3], pose[4], pose[5], pose[6]), ONE);
      if (exit) { world.poseOf(exit, pose, true); far.compose(a.set(pose[0], pose[1], pose[2]), turn.set(pose[3], pose[4], pose[5], pose[6]), ONE); }
      else { const spot = world.travel.spawnPoint(lot), yaw = typeof spot.turn === "number" ? spot.turn : spot.turn?.yaw ?? 0; far.compose(point(spot.feet, a), turn.setFromAxisAngle(UP, (yaw * Math.PI) / 180), ONE); }
      through(main.world, near, far, eye, turn);
      view.version = 0; view.look(eye, turn, facts);
      this.exitAt[0] = far.elements[12]; this.exitAt[1] = far.elements[13] + 1; this.exitAt[2] = far.elements[14];
      if (Math.abs(face.out.y) > FLAT) {
        const above = main.eye[1] >= face.at.y ? 1 : -1, floor = far.elements[13] + BODY;
        eye.set(far.elements[12] + main.eye[0] - face.at.x, floor + main.eye[1] - face.at.y, far.elements[14] + main.eye[2] - face.at.z); turn.setFromRotationMatrix(main.world);
        view.version = 0; view.look(eye, turn, facts); cutAt(view, c.set(eye.x, floor, eye.z).clone(), n.set(0, -above, 0));
        view.place = place;
        return;
      }
      const m = far.elements; n.set(-m[8], -m[9], -m[10]).multiplyScalar(this.side); c.set(m[12], m[13] + 1, m[14]).addScaledVector(n, face.deep + 0.03); cutAt(view, c.clone(), n);
    } else {
      place = camera.place ?? desk.place;
      const parent = camera.parent ? world.named(camera.parent, row.place) : null, lot = world.lots.get(place) ?? world.layPlace(place), longest = this.fits ? this.pixels() : Math.min(2048, spec.size ?? LONGEST[desk.quality] ?? 512);
      if (camera.parent && !parent) throw new Error("the view's camera rides '" + camera.parent + "', which is not here");
      let ratio = face.wide / Math.max(face.high, 1e-3), shift = null, { fov = 60 } = camera;
      basis.identity();
      if (parent) { world.poseOf(parent, pose, true); basis.compose(a.set(pose[0], pose[1], pose[2]), turn.set(pose[3], pose[4], pose[5], pose[6]), ONE); place = parent.place; }
      far.copy(basis);
      if (camera.eye) point(camera.eye, eye).applyMatrix4(far); else eye.setFromMatrixPosition(far);
      if (camera.corners) { const its = windowed(eye, camera.corners); turn.copy(its.turn); fov = its.fov; shift = its.shift; ratio = its.ratio; }
      else {
        const { aim } = camera;
        if (typeof aim === "string" && aim !== "forward") { const its = world.named(aim, lot.row.id); if (!its) throw new Error("the view's camera aims at '" + aim + "', which is not there"); world.poseOf(its, pose, true); const box = shown[its.num]?.box(); b.set(pose[0], pose[1] + (box ? ((box.min[1] + box.max[1]) / 2) * world.scaleOf(its).y : 0), pose[2]); c.copy(b); facing(eye, c, turn); }
        else if (aim && aim !== "forward") { point(aim, c).applyMatrix4(far); facing(eye, c, turn); }
        else if (parent) turn.setFromRotationMatrix(far); else throw new Error("the view's camera has no aim");
      }
      const wide = ratio >= 1 ? longest : Math.max(1, Math.round(longest * ratio)), high = ratio >= 1 ? Math.max(1, Math.round(longest / ratio)) : longest;
      view.look(eye, turn, { fov, near: 0.05, far: main.far, flat: camera.projection === "orthographic", size: 2 * (camera.orthoSize ?? 12), wide, high, shift });
    }
    view.place = place;
  }
  pixels() { const { face } = this, tall = (Math.max(face.wide, face.high) * main.projection.elements[5] * main.high) / 2, px = (main.isFlat ? tall : tall / Math.max(face.away, 0.5)) * (SHARE[desk.quality] ?? 1); return Math.min(2048, 2 * (LONGEST[desk.quality] ?? 512), Math.max(STEP, Math.ceil(px / STEP) * STEP)); }
  exitOf(lot) {
    const { exit } = this.link, { world } = desk;
    if (exit) { const its = world.named(exit, lot.row.id); if (its && its.place === lot.row.id) return its; }
    for (const other of lot.rows) { const back = other.data.state?.link ?? other.data.material?.view?.link; if (other !== this.row && back !== undefined && readLink(back)?.exit === this.row.name) return other; }
    return null;
  }
  draw() {
    const program = finisher(), { view } = this, isAway = view.place !== desk.place, { wide, high } = view, room = roomFor(wide, high);
    if (!program.ready) return;
    view.write();
    view.pass = this.mode === "screen" ? CAMERA : SCREEN;
    let isLitApart = isAway;
    if (!isAway && view.pass === CAMERA) for (const lamp of lamps) if ((lamp.passes ?? 3) !== 3) { isLitApart = true; break; }
    const isNew = !this.texture;
    try {
      if (isAway) wearSky(view.place);
      this.shine(desk.place);
      if (isNew) this.texture = new Texture({ wide, high, format: MAIN_FORMAT }); else this.texture.fit(wide, high);
      const isDrawn = drawRoom([view], room, { isAway: isLitApart, finish: () => { const gen = room.hdr.gen + " " + room.depth.gen + " " + program.id; if (room.finishedBy !== gen) { room.finishedBy = gen; room.group = makeGroup(program, [viewRow(0, room.hdr), viewRow(1, room.depth)], room.group); } drawPass({ camera: view.slot, colours: [{ id: this.texture.id }], items: [plain(program, room.group)] }); } });
      if (!isDrawn) { if (isNew) { this.texture.drop(); this.texture = null; } return; }
      this.last = desk.time;
      if (isNew) { for (const fn of [...this.calls]) fn(this); this.isOn = null; this.mark(true); }
    } finally { if (isAway) wearSky(desk.place); }
  }
}

export const viewPicture = (spec, row) => { if (!row) throw new Error("a view needs a thing to be seen on"); return new Picture(spec, row, true); };
const kinds = new Map();
function kindOf(mode, side) {
  const key = mode + " " + side;
  let kind = kinds.get(key);
  if (kind) return kind;
  const m = new Painted(), base = looked(0, 4), at = mode === "mirror" ? vec2(float(1).sub(screenUV.x), screenUV.y) : mode === "door" ? screenUV : vec2(uv().x, float(1).sub(uv().y));
  m.unlit = true; m.fog = mode === "screen"; m.side = side === "double" || mode === "door" ? THREE.DoubleSide : side === "back" ? THREE.BackSide : THREE.FrontSide;
  const seen = vec3(picturedAt(at).rgb), told = looked(WORD, 4);
  m.colorNode = mix(mix(base.rgb, base.rgb.mul(0.3).add(0.03), told.y), mode === "door" ? seen.mul(base.rgb) : seen, told.x); m.opacityNode = float(1);
  kind = new Kind("view " + key, { material: m, where: "a view" });
  kinds.set(key, kind);
  return kind;
}
export function viewKind(spec, facts = {}) {
  const { view } = spec, link = view.link === undefined ? null : readLink(view.link), isOut = Boolean(link?.world), mode = modeOf(view);
  if (!mode) throw new Error("a view names neither a link nor a camera");
  if (!isOut && !facts.row) throw new Error("a view needs a thing to be seen on");
  const picture = isOut ? null : new Picture(spec, facts.row);
  const write = (look, its) => {
    look.write(WORD, [0, 0, 0, 0]);
    if (isOut) { const hue = hueOf(link.world) * 6, tone = (k) => 0.05 + 0.13 * Math.min(1, Math.max(0, Math.abs(((hue + k) % 6) - 3) - 1)); look.write(0, [tone(0), tone(4), tone(2), 1]); return; }
    picture.look = look; picture.isOn = null;
    try { picture.set(its); } catch (error) { tell(error, facts.where ?? where(facts.row, "material")); }
    if (picture.texture) picture.mark(true);
  };
  return { kind: kindOf(mode, spec.side ?? "front"), write, pictures: picture ? { view: { held: picture } } : {} };
}

export function dueOf(pictures, now) {
  let best = null, most = -Infinity;
  for (const its of pictures) { if (its.fault || !its.isSeen) continue; let past = now - its.last; if (past < 0) past = Infinity; if (past < Math.max(its.wait, WAIT[desk.quality] ?? 0)) continue; if (past > most) { most = past; best = its; } }
  return best;
}
export function soundsThrough(fn) {
  for (const its of held) { const { row, view, spec, face } = its; if (its.mode !== "door" || its.isOut || its.fault || !face || row.place !== desk.place || !its.texture) continue; fn({ row, place: view.place, share: spec.sound ?? 1, at: face.at, exit: its.exitAt }); }
}
function crossed(note) {
  for (const its of held) {
    if (!its.seat || its.row.name !== note.actorId) continue;
    const { face, row } = its, strength = note.state === "refused" ? 0.5 : 1, matrix = shown[row.num]?.matrix;
    if (!note.feet || !face || !matrix) { strikeSeat(its.seat, 0.5, 0.35, strength); continue; }
    point(note.feet, a);
    if (Math.abs(face.out.y) <= FLAT) a.y += BREAST;
    strikeAt(its.seat, a.applyMatrix4(basis.copy(matrix).invert()), strength);
  }
}
function relink(row, path) {
  if (path !== "state" && path !== "state.link" && path !== "physics" && path !== "physics.trigger") return;
  for (const part of shown[row.num]?.parts.values() ?? []) for (const { dress } of part.pieces ?? []) dress?.relink?.();
}
export async function install() {
  if (!watchers.includes(relink)) watchers.push(relink);
  return {
    enter() { for (const its of held) { its.last = -Infinity; its.shine(null); } },
    before() {
      if (!held.size || !desk.place) return;
      crossingsSince(desk.world, crossed);
      for (const its of held) { its.isSeen = its.seen(); writeSeat(its, desk.dt); }
      const its = dueOf(held, desk.time);
      if (!its) return;
      try { its.aim(); its.draw(); } catch (error) { its.fault = error; its.isShut = true; its.mark(false); tell(error, where(its.row, "material.view")); }
    },
    end() { for (const its of [...held]) its.drop(); dropRooms(); finish.program = null; },
  };
}
export { Picture };
