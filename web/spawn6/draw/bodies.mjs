import { desk, tell } from "./desk.mjs";
import { Mesh } from "./meshes.mjs";
import { Things, SHADES } from "./things.mjs";
import { Kind, Look } from "./materials.mjs";
import { maker, where } from "./rows.mjs";
import { dressOf, useLighting, isSee } from "./dress.mjs";
import { doorSpec, filledArch } from "./portals.mjs";
import { inkOf, inkBend, flatInk, writeInk, hullOf } from "./ink.mjs";
import { moduleOf, scriptOf, rolls, deviceNow, settlePictures, shrinkPictures } from "./pictures.mjs";
import { shapeOf } from "./shapes.mjs";
import { MORE, slicedLods } from "./scripted.mjs";
import { makeLines } from "./lines.mjs";
import { bodyOf } from "./models.mjs";
import { Painted } from "./painted.mjs";
import { scene, lamps, more, fanOf } from "./light.mjs";
import { SCENE_AT } from "./words.mjs";
import { hearing } from "./nodes.mjs";
import { looked } from "./materials.mjs";
import { readColour } from "./colour.mjs";
import * as THREE from "./three.mjs";
import { weather } from "./sky.mjs";

const { positionGeometry, normalGeometry, positionLocal } = THREE.TSL;
const meshes = new Map(), builds = [];
const ENDLESS = 600;

export function alongs(shape) {
  const { positions: p, uvs, indices } = shape, n = p.length / 3, along = new Float32Array(3 * n), up = new Float32Array(3 * n), many = new Float32Array(n), count = indices ? indices.length : n;
  if (!uvs) return shape;
  for (let i = 0; i < count; i += 3) {
    const a = indices ? indices[i] : i, b = indices ? indices[i + 1] : i + 1, c = indices ? indices[i + 2] : i + 2, u1 = uvs[2 * b] - uvs[2 * a], v1 = uvs[2 * b + 1] - uvs[2 * a + 1], u2 = uvs[2 * c] - uvs[2 * a], v2 = uvs[2 * c + 1] - uvs[2 * a + 1], d = u1 * v2 - u2 * v1;
    if (Math.abs(d) < 1e-12) continue;
    for (const k of [a, b, c]) { many[k]++; for (let x = 0; x < 3; x++) { const e1 = p[3 * b + x] - p[3 * a + x], e2 = p[3 * c + x] - p[3 * a + x]; along[3 * k + x] += (e1 * v2 - e2 * v1) / d; up[3 * k + x] += (e2 * u1 - e1 * u2) / d; } }
  }
  for (let k = 0; k < n; k++) for (let x = 0; x < 3; x++) { const m = many[k] || 1; along[3 * k + x] /= m; up[3 * k + x] /= m; }
  return { ...shape, extra: { ...shape.extra, along: { data: along, size: 3 }, upward: { data: up, size: 3 } } };
}

export function holdMesh(key, make) {
  let its = meshes.get(key);
  if (!its) { its = { key, mesh: null, users: 0, fns: [], end: 0, facts: null, error: null }; meshes.set(key, its); builds.push([its, make]); }
  its.users++; its.end = 0;
  return its;
}
export const letMesh = (its) => { if (--its.users <= 0) its.end = desk.frame + ENDLESS; };
const whenMesh = (its, fn) => { if (its.mesh) fn(its); else its.fns.push(fn); };

export function settleMeshes(budget) {
  let turn = builds.length;
  while (builds.length && turn-- > 0 && budget.has()) {
    const [its, make] = builds.shift();
    try {
      const levels = make();
      if (levels === MORE) { builds.unshift([its, make]); turn++; continue; }
      if (levels === null) { builds.push([its, make]); continue; }
      its.mesh = new Mesh(levels, true); its.facts = Array.isArray(levels) ? levels[0] : levels;
      for (const fn of its.fns) fn(its);
    } catch (error) { its.error = error; tell(error, its.where ?? its.key.slice(0, 120)); }
    its.fns.length = 0;
  }
  if (desk.frame % 240 === 0) for (const [key, its] of meshes) if (its.end && its.end < desk.frame && its.mesh) { meshes.delete(key); its.mesh.drop(); }
}
export const owedMeshes = () => builds.length;

export function ballOf(things, block, mesh, matrix) {
  const e = matrix.elements, [x, y, z] = mesh.centre, big = Math.sqrt(Math.max(e[0] * e[0] + e[1] * e[1] + e[2] * e[2], e[4] * e[4] + e[5] * e[5] + e[6] * e[6], e[8] * e[8] + e[9] * e[9] + e[10] * e[10]));
  things.ball(block, e[0] * x + e[4] * y + e[8] * z + e[12], e[1] * x + e[5] * y + e[9] * z + e[13], e[2] * x + e[6] * y + e[10] * z + e[14], mesh.radius * big);
}

export const factsOf = (shape) => ({ colours: Boolean(shape.colours), surface: Boolean(shape.surface), glow: Boolean(shape.glow), sways: Boolean(shape.surface && shape.sways !== false), attribute: Boolean(shape.extra?.attribute), wears: shape.wears, side: "double" });
const wornBy = (spec, name) => (name && spec.kind !== "scripted" ? { ...spec, texture: spec.texture ?? name, alphaTest: spec.alphaTest ?? 0.5 } : spec);
export class Body {
  constructor(shown, spec) {
    this.shown = shown; this.spec = spec; this.pieces = []; this.held = null; this.edges = []; this.hull = null; this.inked = null; this.rig = null; this.isOver = false;
    const { row } = shown, repeats = this.material.wrap === "repeat", fills = spec.kind === "arch" && Boolean(doorSpec(this.material, row).view), at = where(row, "primitive"), { materialKey, overrides, ...own } = spec;
    const key = (fills ? "glass " : "") + (repeats ? "metres " : "") + desk.quality + JSON.stringify(own);
    this.makeAgain = () => {
      if (spec.kind !== "scripted") return () => this.finish([fills ? shapeOf(filledArch(spec)) : shapeOf(spec, spec)], repeats);
      const its = moduleOf(spec.script);
      its.ready.catch((error) => tell(error, at));
      let step = null;
      return () => { if (!its.module) return null; step ??= slicedLods(its.module, spec.script, { params: spec.params ?? {}, seed: spec.seed ?? 0, quality: desk.quality, device: deviceNow(), forward: spec.forward }); const levels = step(); return levels ? this.finish(levels, repeats) : levels; };
    };
    this.held = holdMesh(key, this.makeAgain()); this.held.where = at;
    whenMesh(this.held, () => { if (!this.isOver) this.build(); });
  }
  get material() { const { material } = this.shown.row.data, { overrides } = this.spec; return overrides ? { ...material, ...overrides } : material ?? {}; }
  finish(levels, repeats) {
    const names = [];
    for (const shape of levels) for (const part of shape.parts ?? []) { const name = part.albedo ?? null; let k = names.indexOf(name); if (k < 0) k = names.push(name) - 1; part.look = k; }
    if (repeats) levels = levels.map(alongs);
    levels[0].names = names.length ? names : [null];
    return levels;
  }
  build() {
    const { shown, held } = this, { mesh, facts } = held, { row } = shown, spec = this.material, at = where(row, "material");
    facts.names.forEach((name, k) => {
      const things = new Things(1), wears = wornBy(spec, name);
      const dress = dressOf(wears, { row, where: at, ...factsOf(facts), picture: name ? facts.meta?.wrap ?? "repeat" : undefined, pictureName: name });
      things.block(0, 0, 1); things.tint(0, 1, 1, 1);
      dress.wear(things, mesh, { place: row.place, slot: facts.names.length > 1 ? k : -1 });
      this.pieces.push({ things, dress, name });
    });
    if (facts.joints) this.rig = bodyOf(shown, facts);
    this.outline(spec);
    if (shown.isUp) { this.place(shown); this.dress(shown); if (shown.data.pivot && shown.data.pivot !== "feet") shown.settle(); }
    desk.onBody?.(shown);
  }
  outline(spec) {
    const ink = isSee(spec) ? null : inkOf(spec.outline), sign = ink ? JSON.stringify([spec, ink]) : null;
    if (sign === this.inked) return;
    this.inked = sign;
    for (const { things, dress, look } of this.edges) { things.drop(); dress?.drop(); look?.drop(); }
    this.edges.length = 0;
    if (!ink) { if (this.hull) letMesh(this.hull); this.hull = null; return; }
    if (!this.hull) { const make = this.makeAgain(); this.hull = holdMesh("ink " + this.held.key, () => make()?.map(hullOf) ?? null); this.hull.where = this.held.where; }
    whenMesh(this.hull, () => { if (!this.isOver && this.inked === sign) this.ink(spec, ink); });
  }
  ink(spec, ink) {
    const { shown, held, hull } = this, { row } = shown, { facts } = held, options = { place: row.place };
    if (ink.colour) { const things = new Things(1), look = new Look(flatInk()); writeInk(look, ink); things.block(0, 0, 1); things.wear(hull.mesh, look, options); this.edges.push({ things, look }); }
    else facts.names.forEach((name, k) => {
      const things = new Things(1), dress = dressOf(wornBy(spec, name), { row, where: held.where, ...factsOf(facts), picture: name ? facts.meta?.wrap ?? "repeat" : undefined, pictureName: name, bend: inkBend, ink });
      things.block(0, 0, 1); things.tint(0, 1, 1, 1); dress.wear(things, hull.mesh, { ...options, slot: facts.names.length > 1 ? k : -1 });
      this.edges.push({ things, dress });
    });
    if (shown.isUp) { this.place(shown); this.dress(shown); }
  }
  place(shown) {
    const { mesh } = this.held;
    if (!mesh) return;
    this.rig?.place?.(shown);
    const at = this.rig?.leader ? this.rig.toPlace : shown.matrix;
    for (const { things } of this.pieces) { things.matrix(0, at.elements); ballOf(things, 0, mesh, at); if (this.rig) things.fact(0, 1, this.rig.offset); }
    for (const { things } of this.edges) { things.matrix(0, at.elements); ballOf(things, 0, mesh, at); if (this.rig) things.fact(0, 1, this.rig.offset); }
  }
  dress(shown) { for (const { things } of this.pieces) shown.dressThings(things); for (const { things } of this.edges) { shown.dressThings(things); things.flag(SHADES, false); } }
  change(key, rest, value) {
    if (key === "primitive") return false;
    if (key === "material") {
      const spec = this.material;
      if (!this.held.mesh) return true;
      if ((spec.wrap === "repeat") !== this.held.key.startsWith("metres ")) return false;
      for (const { dress, name } of this.pieces) dress.change(rest, value, wornBy(spec, name));
      this.outline(spec);
      return true;
    }
    return true;
  }
  box() { return this.held.mesh?.box ?? null; }
  triangles() { const { facts } = this.held; if (!facts) return null; facts.whole ??= { positions: facts.positions, indices: facts.indices ?? Uint32Array.from({ length: facts.positions.length / 3 }, (_, i) => i), version: 1 }; return facts.whole; }
  drop() { this.isOver = true; for (const { things, dress } of this.pieces) { things.drop(); dress.drop(); } this.pieces.length = 0; for (const { things, dress, look } of this.edges) { things.drop(); dress?.drop(); look?.drop(); } if (this.hull) letMesh(this.hull); this.rig?.drop?.(); letMesh(this.held); }
}

const at = new THREE.Vector3(), way = new THREE.Vector3();
const NAMES = { point: 0, spot: 1, rect: 2, directional: 3 }, PASSES_ = { screen: 1, camera: 2 }, FARTHEST = 1000, FAINT = 0.015;
let fans = 0;
export class LampOf {
  constructor(shown, spec) { this.shown = shown; this.lamp = { position: [0, 0, 0], direction: [0, -1, 0], colour: [0, 0, 0], range: 0, kind: 0, place: shown.place, hidden: false }; this.read(spec); lamps.add(this.lamp); }
  read(spec) {
    const { lamp } = this, [r, g, b] = readColour(spec.color ?? "#ffffff"), power = Math.PI * (spec.intensity ?? 1) * (NAMES[spec.kind] === undefined ? 0 : 1);
    this.spec = spec; lamp.kind = NAMES[spec.kind] ?? 0;
    lamp.colour = [r * power, g * power, b * power]; lamp.range = spec.distance ?? 0; lamp.decay = spec.decay ?? 2; lamp.specular = spec.specular ?? 1; lamp.shades = (spec.shadow?.enabled ?? spec.castShadow) === true; lamp.softness = spec.shadow?.softness; lamp.follows = spec.followCamera; lamp.passes = spec.passes ? spec.passes.reduce((mask, name) => mask | (PASSES_[name] ?? 0), 0) : 3;
    if (!(spec.distance > 0) && lamp.kind < 2 && lamp.decay > 0) lamp.range = Math.min(FARTHEST, Math.pow(Math.max(...lamp.colour, 1e-3) / FAINT, 1 / lamp.decay));
    if (this.points !== spec.fan) { this.points = spec.fan; lamp.fan = spec.fan?.length > 1 ? fanOf(spec.fan) : null; lamp.fanId = ++fans; lamp.fanStands = desk.world.modeOf?.(this.shown.place) === "2d-side"; }
    if (lamp.kind === 1) { const wide = (Math.min(89, spec.angle ?? 60) * Math.PI) / 180; lamp.a = Math.cos(wide); lamp.b = Math.cos(wide * (1 - (spec.penumbra ?? 0))) + 1e-4; }
    if (lamp.kind === 2) { lamp.a = (spec.width ?? 1) / 2; lamp.b = (spec.height ?? 1) / 2; }
    if (spec.kind === "ambient" || spec.kind === "hemisphere") tell(new Error("a light of the kind '" + spec.kind + "' belongs to a place's atmosphere, not to a thing"), "light");
  }
  place(shown) {
    const { lamp, spec } = this, e = shown.matrix.elements;
    lamp.position[0] = e[12]; lamp.position[1] = e[13]; lamp.position[2] = e[14];
    const { aim } = spec;
    if (aim === "down") way.set(0, -1, 0); else if (typeof aim === "string") way.set(-e[8], -e[9], -e[10]); else if (Array.isArray(aim) || (aim && "x" in aim)) { way.set(aim.x ?? aim[0], aim.y ?? aim[1], aim.z ?? aim[2]).sub(at.set(e[12], e[13], e[14])); } else if (aim?.direction) { const d = aim.direction; way.set(d.x ?? d[0], d.y ?? d[1], d.z ?? d[2]); } else if (aim?.target || aim?.to) { const to = aim.target ?? aim.to; way.set(to.x ?? to[0], to.y ?? to[1], to.z ?? to[2]).sub(at.set(e[12], e[13], e[14])); } else if (spec.kind === "spot" && !aim) way.set(-e[4], -e[5], -e[6]); else way.set(-e[8], -e[9], -e[10]);
    way.normalize(); lamp.direction[0] = way.x; lamp.direction[1] = way.y; lamp.direction[2] = way.z;
  }
  dress(shown) { this.lamp.hidden = shown.isHidden; }
  change() { this.read(this.shown.data.light); if (this.shown.isUp) this.place(this.shown); return true; }
  drop() { lamps.delete(this.lamp); }
}

export async function install(kit) {
  maker("primitive", (shown, spec) => (spec.kind === "line" || spec.kind === "points" ? makeLines(shown, spec) : new Body(shown, spec)), ["material", "bones"]);
  maker("light", (shown, spec) => new LampOf(shown, spec));
  const own = kit.site?.scripts?.["scripts/lighting.js"];
  if (own) { try { useLighting(await scriptOf("scripts/lighting.js")(), kit.site.config?.lighting?.params ?? {}); } catch (error) { tell(error, "scripts/lighting.js"); } }
  return {
    before(dt, alpha, budget) {
      settleMeshes(budget); settlePictures(budget);
      const at = SCENE_AT.sound, { audio } = desk.page ?? {};
      scene[at + 2] = weather.wet; scene[at + 3] = weather.rain;
      if (hearing.users && audio) { audio.listen?.(); scene[at] = audio.level ?? 0; const from = audio.spectrum; if (from) for (let k = 0; k < 128; k++) scene[SCENE_AT.spectrum + k] = (from[2 * k] + from[2 * k + 1]) / 510; }
    },
    compute() { shrinkPictures(); },
  };
}
export { rolls, positionGeometry, more };
