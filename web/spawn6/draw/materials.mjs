import * as THREE from "./three.mjs";
import { desk, tell, List, Budget } from "./desk.mjs";
import { Buffer, Texture, bufferRow, viewRow, makeGroup } from "./gpu.mjs";
import { dropId } from "./desk.mjs";
import { LOOK } from "./words.mjs";
import { weave, shim, wire } from "./weave.mjs";
import { Painted } from "./painted.mjs";
import { storeOf, letStore, dropPasses } from "./compute.mjs";
import { readColour } from "./colour.mjs";

const { TSL } = THREE;
export { LOOK };
export const looks = new List(Float32Array, 256, 4 * LOOK);
export const shared = { things: null, seen: null, looks: null, bones: null, scene: null, lamps: null, shades: null, surround: null, behind: null, deep: null, blank: null, blankDeep: null, blankShades: null, blankRound: null, gen: 1 };

const TYPES = [null, "float", "vec2", "vec3", "vec4"], SWIZZLE = [null, ".x", ".xy", ".xyz", ""];
export const looked = (k, count = 4, value = null) => { const node = TSL.uniform(value ?? [0, 0, new THREE.Vector2(), new THREE.Vector3(), new THREE.Vector4()][count], TYPES[count]); node.words = "looks[look_at + " + k + "u]" + SWIZZLE[count]; return node; };
export const wired = (type, words) => { const node = TSL.uniform(type === "float" ? 0 : type === "uint" ? 0 : new THREE["Vector" + type.at(-1)](), type); node.words = words; return node; };

const BLENDS = {
  normal: "add src-alpha one-minus-src-alpha add one one-minus-src-alpha", premultiplied: "add one one-minus-src-alpha add one one-minus-src-alpha", additive: "add src-alpha one add zero one", subtractive: "add zero one-minus-src add zero one", multiply: "add zero src add zero one", screen: "add one one-minus-src add zero one", none: "",
};
export const MAIN_FORMAT = "rgba16float", DEEP_FORMAT = "depth32float";

let nextKind = 1, plainShade = null;
export const kinds = new Set();
export const counts = { owed: 0, built: 0 };
export class Kind {
  constructor(name, { material = new Painted(), phase = "solid", shades = phase === "solid", blend = "", write = phase !== "glass", test = true, bias = [0, 0], order = 0, mask = 15, slots = {}, where = name } = {}) {
    Object.assign(this, { id: nextKind++, name, material, phase, shades, blend, write, test, bias, order, mask, slots, where, programs: new Map(), used: 0, users: 0 });
    kinds.add(this);
  }
  get isPlain() { const m = this.material; return !m.cuts && !m.positionNode && !m.bendNode && !m.sways && !m.vertexNode && !m.depthNode && !m.castShadowPositionNode; }
  entry(layout, variant, isFlat, budget) {
    if (variant === "shade" && this !== plainShade && this.isPlain) { plainShade ??= new Kind("plain shadow", { where: "a shadow" }); return plainShade.entry(layout, variant, isFlat, budget); }
    const key = variant + (isFlat ? " flat " : " ") + layout.key;
    let its = this.programs.get(key);
    if (its) return its;
    if (budget && !budget.has()) { counts.owed++; return null; }
    its = { key, variant, program: null, groups: new Map(), own: null, seen: -1, fault: null };
    this.programs.set(key, its);
    try {
      const isShade = variant === "shade", isMain = variant === "main", [near, slope] = this.bias, nearer = isMain ? 0 : 4;
      const depth = isShade ? "depth " + DEEP_FORMAT + " 1 less-equal 2 2.5 0" : "depth " + DEEP_FORMAT + " " + (this.write && isMain ? 1 : 0) + " " + (this.test ? "greater-equal" : "always") + " " + (nearer - Math.round(near)) + " " + -slope + " 0";
      const made = weave(this.material, layout, { variant, isFlat, targets: ["target " + MAIN_FORMAT + " " + (isMain ? this.mask + (this.blend ? " " + (BLENDS[this.blend] ?? this.blend) : "") : 15)], depth, where: this.where });
      Object.assign(its, made);
      for (const row of made.pictures) row.slot = row.node.slot ?? null;
      readyOwns(its);
      for (const row of made.stores) { if (row.node.isStorageBufferNode) { row.shared = storeOf(row.node.value); row.shared.users++; row.buffer = row.shared.buffer; continue; } row.buffer = new Buffer(Math.max(16, row.node.value.array ? row.node.value.array.byteLength : row.node.value.byteLength)); row.version = -1; }
      counts.built++;
    } catch (error) { its.fault = error; tell(error, this.where); }
    return its;
  }
  drop() { kinds.delete(this); for (const its of this.programs.values()) { for (const group of its.groups.values()) dropId("group", group.id); its.own?.drop(); for (const row of its.stores ?? []) if (row.shared) letStore(row.node.value); else row.buffer.drop(); } this.programs.clear(); dropPasses(this); }
}

const put = (its, row, value) => {
  const { at, count, whole } = row, out = whole === 2 ? its.whole : whole === 1 ? its.signed : its.data;
  if (typeof value === "number" || typeof value === "boolean") out[at] = +value;
  else if (value?.isColor) { out[at] = value.r; out[at + 1] = value.g; out[at + 2] = value.b; }
  else if (value?.elements) { const e = value.elements; if (count === 12) for (let c = 0; c < 3; c++) for (let r = 0; r < 3; r++) out[at + 4 * c + r] = e[3 * c + r]; else for (let k = 0; k < count; k++) out[at + k] = e[k]; }
  else if (value) { out[at] = value.x ?? value[0] ?? 0; if (count > 1) out[at + 1] = value.y ?? value[1] ?? 0; if (count > 2) out[at + 2] = value.z ?? value[2] ?? 0; if (count > 3) out[at + 3] = value.w ?? value[3] ?? 0; }
};
const frameNow = { renderer: shim, scene: null, object: null, camera: null, material: null, time: 0, deltaTime: 0, frameId: 0 };
export const BASE_AT = 19;
export function readyOwns(its) { if (its.owns.length) { its.data = new Float32Array(its.ownBytes / 4); its.whole = new Uint32Array(its.data.buffer); its.signed = new Int32Array(its.data.buffer); its.last = new Float32Array(its.data.length).fill(NaN); its.own = new Buffer(its.ownBytes); } }
export function refreshOwns(its, kind) {
  frameNow.time = desk.time; frameNow.deltaTime = desk.dt; frameNow.frameId = desk.frame; frameNow.material = kind.material; frameNow.camera = desk.camera; shim.size[0] = desk.wide; shim.size[1] = desk.high; shim.ratio = desk.ratio;
  frameNow.object = kind.object ??= { material: kind.material, matrixWorld: new THREE.Matrix4() };
  for (const node of its.updates) node.update(frameNow);
  if (its.own) {
    for (const row of its.owns) put(its, row, row.node.value);
    let isNews = false;
    for (let k = 0; k < its.data.length; k++) if (its.data[k] !== its.last[k] && !(Number.isNaN(its.data[k]) && Number.isNaN(its.last[k]))) { isNews = true; break; }
    if (isNews) { its.last.set(its.data); its.own.write(0, its.data); }
  }
}
export function refresh(its, kind) {
  if (its.seen === desk.frame) return;
  its.seen = desk.frame;
  refreshOwns(its, kind);
  for (const row of its.stores) { if (row.shared) { storeOf(row.node.value); continue; } const { value } = row.node, version = value.version ?? (row.node.updateType !== "none" ? desk.frame : 0); if (row.version === version) continue; row.version = version; const data = value.array ?? value; if (row.buffer.room(data.byteLength)) shared.gen++; row.buffer.write(0, data); }
}

const pictureOf = (row, look) => (row.slot ? look.pictures[row.slot] : row.node.value.userData?.gpu) ?? shared.blank;
export function groupOf(its, look, phase) {
  const isShade = phase === "shade", isGlass = phase === "glass";
  let key = isGlass ? phase + " " + shared.behind.id + " " + shared.deep.id : phase;
  for (const row of its.pictures) { const picture = pictureOf(row, look); key += " " + picture.id; }
  let group = its.groups.get(key), gen = shared.gen + (isGlass ? shared.behind.gen + shared.deep.gen : 0);
  for (const row of its.pictures) gen += pictureOf(row, look).gen;
  if (group && group.gen === gen) return group.id;
  const rows = [bufferRow(0, shared.things), bufferRow(1, shared.seen), bufferRow(2, shared.looks), bufferRow(3, shared.bones), bufferRow(4, shared.scene), bufferRow(5, shared.lamps), viewRow(6, isShade ? shared.blankShades : shared.shades, "2d-array"), viewRow(7, isShade ? shared.blankRound : shared.surround, "2d-array"), viewRow(8, isGlass ? shared.behind : shared.blank), viewRow(9, isGlass ? shared.deep : shared.blankDeep)];
  if (its.own) rows.push(bufferRow(10, its.own));
  for (const row of its.pictures) { const picture = pictureOf(row, look); rows.push(viewRow(row.binding, picture, row.dimension)); }
  for (const row of its.stores) rows.push(bufferRow(row.binding, row.buffer));
  const id = makeGroup(its.program, rows, group?.id);
  its.groups.set(key, { id, gen });
  return id;
}

let nextLook = 1;
export class Look {
  constructor(kind, pictures = {}) { this.id = nextLook++; this.kind = kind; this.at = looks.take(); this.pictures = pictures; this.sign = signOf(pictures); kind.users++; this.write(0, [1, 1, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 0]); }
  get from() { return this.at * LOOK; }
  write(k, values) { const start = this.at * looks.wide + 4 * k, { data } = looks; for (let i = 0; i < values.length; i++) data[start + i] = values[i]; looks.touch(this.at); }
  put(word, value) { looks.data[this.at * looks.wide + word] = value; looks.touch(this.at); }
  get(word) { return looks.data[this.at * looks.wide + word]; }
  wear(pictures) { this.pictures = pictures; this.sign = signOf(pictures); }
  drop() { looks.give(this.at); this.kind.users--; this.at = -1; }
}
const signOf = (pictures) => Object.keys(pictures).sort().map((name) => name + pictures[name].id).join(" ");

export function readyKinds() {
  shared.blank = new Texture({ wide: 1, high: 1 }); shared.blank.write(new Uint8Array([255, 255, 255, 255]), { row: 4 });
  shared.blankDeep = new Texture({ wide: 1, high: 1, format: DEEP_FORMAT });
  shared.blankShades = new Texture({ wide: 1, high: 1, layers: 2, format: DEEP_FORMAT });
  shared.shades ??= shared.blankShades; shared.blankRound = new Texture({ wide: 1, high: 1, layers: 2 }); shared.surround ??= shared.blankRound; shared.behind ??= shared.blank; shared.deep ??= shared.blankDeep;
}
export { Budget, readColour, wire };
