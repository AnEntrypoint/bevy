import { desk, tell } from "./desk.mjs";
import { Matrix4, Vector3, Quaternion } from "./view.mjs";
import { SHADES, HIDDEN, RECEIVES, UNSEEN } from "./things.mjs";

export const makers = new Map();
export const cares = new Map();
export const shown = [];
const gliding = new Set();
const at = new Vector3(), turn = new Quaternion(), size = new Vector3(), local = new Matrix4(), back = new Matrix4();
const CENTRE = [0.5, 0.5, 0.5], TOP = [0.5, 1, 0.5];

export function maker(key, make, alsoCares = []) { makers.set(key, make); for (const name of alsoCares) { if (!cares.has(name)) cares.set(name, new Set()); cares.get(name).add(key); } }

export class Shown {
  constructor(row) { this.row = row; this.matrix = new Matrix4(); this.parts = new Map(); this.serial = 0; this.tick = 0; this.isHidden = false; this.isUnseen = false; this.firstPerson = null; this.isUp = false; this.rides = null; this.pivot = null; this.mask = 0xffffffff; }
  get data() { return this.row.data; }
  get place() { return this.row.place; }
  box() { for (const part of this.parts.values()) { const box = part.box?.(); if (box) return box; } return null; }
  make(key) {
    const had = this.parts.get(key), value = this.data[key];
    if (had) { this.parts.delete(key); had.drop(); }
    if (value === undefined || value === null || value === false) return;
    try { const part = makers.get(key)(this, value); if (part) { this.parts.set(key, part); if (this.isUp) { part.place?.(this); } part.dress?.(this); } } catch (error) { tell(error, where(this.row, key)); }
  }
  remake(key) { this.make(key); if (key === "model" || key === "primitive") this.settle(); }
  lay() {
    const { row } = this, c = desk.world.columns, a = 3 * row.num, b = 4 * row.num, up = row.parent ? shown[row.parent.num] : null;
    at.set(c.drawnFeet[a], c.drawnFeet[a + 1], c.drawnFeet[a + 2]); turn.set(c.drawnTurn[b], c.drawnTurn[b + 1], c.drawnTurn[b + 2], c.drawnTurn[b + 3]); size.set(c.size[a], c.size[a + 1], c.size[a + 2]);
    const { pivot } = this.data;
    local.compose(at, turn, size);
    if (pivot !== undefined && pivot !== null && pivot !== "feet") this.turnAbout(pivot);
    if (up) { const ridden = this.rides?.(up) ?? up.matrix; this.matrix.multiplyMatrices(ridden, local); } else this.matrix.copy(local);
    this.serial++; this.isUp = true;
    for (const part of this.parts.values()) part.place?.(this);
  }
  turnAbout(pivot) {
    const p = pivot === "center" ? CENTRE : pivot === "top" ? TOP : Array.isArray(pivot) ? pivot : [pivot.x, pivot.y, pivot.z], box = this.box();
    if (!box) return;
    const { min, max } = box, x = min[0] + p[0] * (max[0] - min[0]), y = min[1] + p[1] * (max[1] - min[1]), z = min[2] + p[2] * (max[2] - min[2]);
    at.x += x * size.x; at.y += y * size.y; at.z += z * size.z;
    local.compose(at, turn, size).multiply(back.makeTranslation(-x, -y, -z));
  }
  settle() { this.lay(); for (const child of this.row.children) shown[child.num]?.settle(); }
  see() {
    const { data, row } = this, up = row.parent ? shown[row.parent.num] : null, isHidden = data.visible === false || data.render === false || data.visibleTo === "editors" || (up?.isHidden ?? false);
    this.firstPerson = data.visibleInFirstPerson ?? up?.firstPerson ?? null;
    this.isUnseen = this.firstPerson !== true && (desk.hiddenRows?.has(row.num) === true || (up?.isUnseen ?? false) || this.onHidden?.() === true || (this.firstPerson === false && desk.insideSelf === true && isMine(row)));
    const { layers } = data; this.mask = layers ? layers.reduce((mask, name) => mask | layerBit(name), 0) : 1;
    this.isHidden = isHidden;
    for (const part of this.parts.values()) part.dress?.(this);
    for (const child of row.children) shown[child.num]?.see();
  }
  dressThings(things) {
    const { data } = this, range = data.visibleRange;
    things.flag(HIDDEN, this.isHidden); things.flag(UNSEEN, this.isUnseen); things.flag(SHADES, data.castShadow !== false); things.flag(RECEIVES, data.receiveShadow !== false); things.layers(this.mask);
    for (let k = 0; k < things.blocks.length; k++) things.span(k, range?.min ?? 0, range?.max ?? Infinity);
  }
  drop() { for (const part of this.parts.values()) part.drop(); this.parts.clear(); }
}

export const isMine = (row) => { const me = desk.world.localPlayer?.(); for (let at = row; at; at = at.parent) if (at === me) return true; return false; };
const layerNames = new Map([["default", 1]]);
export function layerBit(name) { let bit = layerNames.get(name); if (bit === undefined) { bit = layerNames.size < 31 ? 1 << layerNames.size : 1 << 30; layerNames.set(name, bit); } return bit; }

export const where = (row, key) => { const line = desk.site?.lines?.[row.place + "/" + row.id]; return (line ? line[0] + ":" + line[1] : row.place + "/" + row.id) + (key ? " " + key : ""); };
const isDrawn = (row) => row.kind === "object" || row.kind === "player";

function begin(row) {
  if (!isDrawn(row) || shown[row.num]) return;
  const its = new Shown(row);
  shown[row.num] = its;
  for (const key in row.data) if (makers.has(key)) its.make(key);
  desk.onShown?.(its);
}
function glide(row) { const its = shown[row.num]; if (!its) return; its.tick = desk.tick; gliding.add(its); for (const child of row.children) glide(child); }

const seen = new Set();
export const watchers = [];
export function onBatch(batch) {
  desk.tick = batch.tick ?? desk.tick + 1;
  for (const row of batch.destroyed) { const its = shown[row.num]; if (!its || its.row !== row) continue; its.drop(); shown[row.num] = undefined; gliding.delete(its); }
  for (const row of batch.spawned) if (row.alive) begin(row);
  for (const row of batch.spawned) if (shown[row.num]) seen.add(shown[row.num]);
  for (const { row, path, value, delta } of batch.changed) {
    for (const watch of watchers) watch(row, path, value, delta);
    const its = shown[row.num];
    if (!its || !row.alive) continue;
    const dot = path.indexOf("."), key = dot < 0 ? path : path.slice(0, dot), rest = dot < 0 ? "" : path.slice(dot + 1);
    if (makers.has(key)) { const part = its.parts.get(key); if (!part || dot < 0 || !part.change || part.change(key, rest, value) === false) stale.push(its, key); continue; }
    const by = cares.get(key);
    if (by) for (const [name, part] of its.parts) if (by.has(name) && (!part.change || part.change(key, rest, value) === false)) stale.push(its, name);
    if (key === "visible" || key === "render" || key === "visibleTo" || key === "visibleInFirstPerson" || key === "layers" || key === "castShadow" || key === "receiveShadow" || key === "visibleRange") seen.add(its);
    else if (key === "parent" || key === "attachment" || key === "pivot" || key === "scale") { if (key === "attachment" || key === "parent") desk.onAttach?.(its); seen.add(its); glide(row); }
  }
  for (let i = 0; i < stale.length; i += 2) { const its = stale[i], key = stale[i + 1]; if (its.row.alive && !done.has(its.row.num + key)) { done.add(its.row.num + key); its.remake(key); } }
  stale.length = 0; done.clear();
  for (const its of seen) if (its.row.alive) { if (!its.isUp) { desk.onAttach?.(its); its.settle(); } its.see(); }
  seen.clear();
  for (const row of batch.moved) glide(row);
}
const stale = [], done = new Set();

export function placeRows() {
  for (const its of gliding) { if (!its.row.alive) { gliding.delete(its); continue; } const up = its.row.parent; if (!up || !gliding.has(shown[up.num])) down(its); if (desk.tick - its.tick > 2 && !desk.world.gliding?.has(its.row)) gliding.delete(its); }
}
function down(its) { its.lay(); for (const child of its.row.children) { const one = shown[child.num]; if (one) down(one); } }
export const stirRow = (row) => glide(row);
export function* everyShown() { for (const its of shown) if (its) yield its; }
