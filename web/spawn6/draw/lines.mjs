import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Things, UNCULLED, SHADES } from "./things.mjs";
import { Kind, Look, looked, wired } from "./materials.mjs";
import { Painted } from "./painted.mjs";
import { Texture, mipsOf } from "./gpu.mjs";
import { maker, where } from "./rows.mjs";
import { dressOf, makeSampled, bends } from "./dress.mjs";
import { moduleOf, deviceNow } from "./pictures.mjs";
import { readColour, isColour, encode } from "./colour.mjs";
import { holdMesh, letMesh, ballOf, alongs, factsOf } from "./bodies.mjs";
import { lineShape, pointShape, pathShape, room, splineSteps, svgPath, solidOf } from "./shapes.mjs";
import { expand } from "../read/shape.mjs";
import { buildGeometry, contextOf } from "./scripted.mjs";

const { TSL } = THREE;
const { wgslFn, attribute, positionLocal, positionWorld, varying, vec3, float, uniform, uv, vec2 } = TSL;

export function flowOf(text) {
  let i = 0;
  const skip = () => { while (/\s/.test(text[i] ?? "")) i++; }, fail = () => { throw new Error("'" + text.slice(0, 60) + "' is no flow yaml near " + i); };
  const plain = (word) => (word === "" || word === "null" || word === "~" ? null : word === "true" ? true : word === "false" ? false : Number.isNaN(Number(word)) ? word : Number(word));
  const word = (ends) => { skip(); const quote = text[i]; if (quote === '"' || quote === "'") { const from = ++i; while (i < text.length && text[i] !== quote) i += text[i] === "\\" ? 2 : 1; if (i >= text.length) fail(); return text.slice(from, i++).replace(/\\(.)/g, "$1"); } const from = i; while (i < text.length && !ends.test(text[i])) i++; return plain(text.slice(from, i).trim()); };
  const value = () => {
    skip();
    if (text[i] === "[") { const out = []; i++; for (;;) { skip(); if (text[i] === "]") { i++; return out; } out.push(value()); skip(); if (text[i] === ",") i++; else if (text[i] !== "]") fail(); } }
    if (text[i] === "{") { const out = {}; i++; for (;;) { skip(); if (text[i] === "}") { i++; return out; } const name = String(word(/[:,}]/)); skip(); if (text[i] !== ":") fail(); i++; out[name] = value(); skip(); if (text[i] === ",") i++; else if (text[i] !== "}") fail(); } }
    return word(/[,\]}]/);
  };
  const out = value();
  skip();
  if (i < text.length) fail();
  return out;
}
const read = (value) => (typeof value === "string" ? flowOf(value) : value);
const PLAIN = { colours: false, surface: false, glow: false };
let serial = 0;

class Laid {
  constructor(shown, key) { this.shown = shown; this.key = key; this.held = null; this.next = null; this.isLate = false; this.isOver = false; this.slots = new Map(); this.isGrounded = false; this.at = new Float64Array(16); this.where = where(shown.row, key); }
  begin() { this.ask(); return this; }
  get value() { return read(this.shown.row.data[this.key]); }
  get material() { return this.shown.row.data.material ?? null; }
  ask() {
    if (this.isOver) return;
    if (this.next && !this.next.error) { this.isLate = true; return; }
    if (this.next) { letMesh(this.next); this.next = null; }
    this.isLate = false;
    const { key, make } = this.plan();
    if (key === this.held?.key) { this.wear(); return; }
    const its = (this.next = holdMesh(key, make));
    its.where = this.where;
    if (its.mesh) this.land(its); else its.fns.push(() => this.land(its));
  }
  land(its) {
    if (this.isOver || this.next !== its) return;
    const old = this.held;
    this.held = its; this.next = null;
    this.wear();
    if (old) letMesh(old);
    const { shown } = this;
    if (shown.isUp) { this.place(shown); this.dress(shown); if (shown.data.pivot && shown.data.pivot !== "feet") shown.settle(); }
    desk.onBody?.(shown);
    if (this.isLate) this.ask();
  }
  wear() {
    const { mesh, facts } = this.held, { row } = this.shown, looks = facts.parts?.length ? [...new Set(facts.parts.map((part, k) => part.look ?? k))] : [0];
    for (const [slot, its] of this.slots) if (!looks.includes(slot)) { its.things.drop(); its.dress.drop(); this.slots.delete(slot); }
    for (const slot of looks) {
      const { spec, facts: more } = this.dressing(slot), sign = JSON.stringify(more);
      let its = this.slots.get(slot);
      if (its && its.sign !== sign) { its.things.drop(); its.dress.drop(); its = null; }
      if (!its) { its = { things: new Things(1), dress: dressOf(spec, { row, where: where(row, "material"), ...more }), sign, said: JSON.stringify(spec) }; its.things.block(0, 0, 1); its.things.tint(0, 1, 1, 1); this.slots.set(slot, its); }
      else { const said = JSON.stringify(spec); if (said !== its.said) { its.said = said; its.dress.change("", spec, spec); } }
      its.dress.wear(its.things, mesh, { place: row.place, slot: looks.length > 1 || slot ? slot : -1 });
    }
  }
  place(shown) {
    if (!this.held) return;
    for (const { things } of this.slots.values()) { things.matrix(0, shown.matrix.elements); ballOf(things, 0, this.held.mesh, shown.matrix); }
    if (this.isGrounded && this.at.some((v, k) => v !== shown.matrix.elements[k])) this.ask();
  }
  dress(shown) { for (const { things } of this.slots.values()) shown.dressThings(things); }
  change() { this.ask(); return true; }
  box() { return this.held?.mesh.box ?? null; }
  triangles() { const facts = this.held?.facts; if (!facts) return null; facts.whole ??= { positions: facts.positions, indices: facts.indices, version: ++serial }; return facts.whole; }
  drop() { this.isOver = true; for (const { things, dress } of this.slots.values()) { things.drop(); dress.drop(); } this.slots.clear(); if (this.held) letMesh(this.held); if (this.next) letMesh(this.next); grounded.delete(this); }
}
const repeats = (spec) => spec?.wrap === "repeat", metred = (shape, isMetres) => (isMetres ? alongs(shape) : shape);

class Path extends Laid {
  plan() { const spec = this.value, isMetres = repeats(this.material); return { key: "path " + isMetres + JSON.stringify(spec), make: () => metred(pathShape(spec), isMetres) }; }
  dressing() { return { spec: this.material ?? {}, facts: PLAIN }; }
}
const SIDES = ["wallMaterial", "floorMaterial", "ceilingMaterial"];
class Room extends Laid {
  plan() { const { material, wallMaterial, floorMaterial, ceilingMaterial, ...spec } = this.value, isMetres = [0, 1, 2].some((slot) => repeats(this.dressing(slot).spec)); return { key: "room " + isMetres + JSON.stringify(spec), make: () => metred(room(spec), isMetres) }; }
  dressing(slot) { const spec = this.value; return { spec: spec[SIDES[slot]] ?? spec.material ?? this.material ?? {}, facts: PLAIN }; }
}

const grounded = new Set(), cursors = new Map();
const under = (matrix, ground, seen) => (x, z) => { const e = matrix, y = e[1] * x + e[9] * z + e[13], h = ground.heightAt(e[0] * x + e[8] * z + e[12], e[2] * x + e[10] * z + e[14]); seen(); return h === null || h === undefined ? null : (h - y) / (e[5] || 1); };
const LAY_SLICE_MS = 3;
class Spline extends Laid {
  plan() {
    const spec = this.value, isMetres = repeats(this.material), { shown } = this, script = spec.kind === "scripted" ? moduleOf(spec.script) : null, said = "spline " + isMetres + JSON.stringify(spec);
    script?.ready.catch((error) => tell(error, this.where));
    if (this.said !== said) { this.said = said; this.isGrounded = false; }
    let steps = null, isGrounded = false, line = null;
    const make = () => {
      if (!shown.isUp || (script && !script.module)) return null;
      if (!steps) {
        this.at.set(shown.matrix.elements);
        const ground = desk.world?.ground?.(shown.place) ?? null;
        steps = splineSteps(spec, { ground: ground && under(this.at, ground, () => { isGrounded = true; }), script: script && ((rail) => { line = rail; return sectionOf(script.module, spec, rail); }) });
      }
      const until = performance.now() + LAY_SLICE_MS;
      let step = steps.next();
      while (!step.done && performance.now() < until) step = steps.next();
      if (!step.done) return null;
      const shape = step.value;
      steps = null;
      this.isGrounded = isGrounded;
      if (isGrounded) grounded.add(this); else grounded.delete(this);
      for (const note of shape.notes ?? []) tell(new Error(note), this.where);
      const laid = metred(shape, isMetres);
      if (typeof script?.module.collider === "function") laid.solid = script.module.collider(railContext(script.module, spec, line)) ?? null;
      if (typeof script?.module.children === "function") laid.kids = script.module.children(railContext(script.module, spec, line)) ?? [];
      return laid;
    };
    return { key: said + " " + ++serial, make };
  }
  ask() { if (this.held && !this.isStale()) { this.wear(); return; } super.ask(); }
  isStale() { const spec = this.value, said = "spline " + repeats(this.material) + JSON.stringify(spec); return this.isNews || said !== this.said || (this.isGrounded && this.at.some((v, k) => v !== this.shown.matrix.elements[k])); }
  land(its) { this.isNews = false; super.land(its); if (this.held === its) this.settleKids(its.facts.kids ?? []); }
  settleKids(specs) {
    const { row } = this.shown, { world } = desk, said = JSON.stringify(specs);
    if (said === (this.kidsSaid ?? "[]")) return;
    this.kidsSaid = said; this.clearKids();
    specs.forEach((spec, k) => { try { for (const one of expand(spec, (path) => world.scripts.need(path), row.id, k)) this.kids.push(world.make(one, world.lotOf(row), { local: true })); } catch (error) { tell(error, this.where + " children(ctx) " + k); } });
  }
  clearKids() { for (const kid of this.kids ?? []) if (kid.alive) desk.world.destroy(kid.id, { force: true, silent: true }); this.kids = []; }
  drop() { this.clearKids(); super.drop(); }
  triangles() { const { facts } = this.held ?? {}; if (!facts) return null; return facts.solid === undefined ? super.triangles() : (facts.whole ??= { ...solidOf(facts.solid), pieces: facts.solid, version: ++serial }); }
  change(key) { if (key === "spline" && isPlacement(this.value)) return false; return super.change(); }
  dressing(slot) { const { material } = this, { facts } = this.held; return facts.isBuilt ? { spec: material ?? { roughness: 1 }, facts: factsOf(facts) } : slot === 0 && material ? { spec: material, facts: PLAIN } : { spec: { roughness: 1 }, facts: { colours: Boolean(facts.colours), surface: Boolean(facts.surface), glow: Boolean(facts.glow) } }; }
  meets({ minX, minZ, maxX, maxZ }) { const { mesh } = this.held ?? {}; if (!mesh) return false; const e = this.at, [x, y, z] = mesh.centre, a = e[0] * x + e[4] * y + e[8] * z + e[12], b = e[2] * x + e[6] * y + e[10] * z + e[14], r = mesh.radius * Math.max(Math.hypot(e[0], e[1], e[2]), Math.hypot(e[8], e[9], e[10])); return a + r >= minX && a - r <= maxX && b + r >= minZ && b - r <= maxZ; }
}
const railOptions = (spec, rail) => ({ params: spec.params ?? {}, seed: spec.seed ?? 0, quality: desk.quality, device: deviceNow(), place: { path: rail.line } });
const railContext = (module, spec, rail) => Object.assign(contextOf(module, spec.script, railOptions(spec, rail)), { length: rail.length, closed: rail.closed, sample: (d) => rail.line.sample(d) });
export function sectionOf(module, spec, rail) {
  const options = railOptions(spec, rail);
  if (typeof module.profile === "function") return module.profile(railContext(module, spec, rail)) ?? {};
  if (typeof module.geometry === "function") return buildGeometry(module, spec.script, options);
  throw new Error(spec.script + " exports no profile(ctx)");
}
function followGround() {
  if (!grounded.size) return;
  for (const its of grounded) { const { place } = its.shown; if (!cursors.has(place)) cursors.set(place, desk.world.ground(place).changed?.length ?? 0); }
  for (const [place, from] of cursors) {
    const list = desk.world.ground(place).changed ?? [];
    if (list.length <= from) continue;
    cursors.set(place, list.length);
    for (const its of grounded) if (its.shown.place === place) for (let k = from; k < list.length; k++) if (its.meets(list[k])) { its.isNews = true; its.ask(); break; }
  }
}

const HALF = "fn half_metres(away: f32, px: f32, ratio: f32, metres: f32) -> f32 { if (metres > 0.0) { return px * 0.5; } let one = 2.0 / (camera.projection[1][1] * camera.size.y); return max(px * ratio, 1.0) * 0.5 * one * select(max(away, camera.range.x), 1.0, camera.flags.w > 0.0); }";
const half = wgslFn(HALF);
const strokeAt = wgslFn("fn stroke_at(p: vec3<f32>, q: vec3<f32>, corner: vec2<f32>, px: f32, ratio: f32, metres: f32) -> vec3<f32> { let m = world_of(thing_at); var a = (m * vec4f(p, 1.0)).xyz; let b = (m * vec4f(q, 1.0)).xyz; let near = camera.range.x * 1.01; let da = dot(a - camera.eye.xyz, camera.ahead.xyz); let db = dot(b - camera.eye.xyz, camera.ahead.xyz); if (da < near && db > near) { a = mix(a, b, (near - da) / (db - da)); } let to = select(a - camera.eye.xyz, camera.ahead.xyz, camera.flags.w > 0.0); let along = (b - a) * -corner.x; var side = cross(along, to); let long = length(side); side = select(camera.world[0].xyz, side / max(long, 1e-9), long > 1e-9); let cap = normalize(cross(to, side)); let h = half_metres(dot(a - camera.eye.xyz, camera.ahead.xyz), px, ratio, metres); return (unworld_of(thing_at) * vec4f(a + (side * corner.y + cap * corner.x * select(-1.0, 1.0, dot(cap, along) >= 0.0)) * h * 1.05, 1.0)).xyz; }", [half]);
const strokeHolds = wgslFn("fn stroke_holds(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, px: f32, ratio: f32, metres: f32) -> bool { let way = b - a; let t = clamp(dot(p - a, way) / max(dot(way, way), 1e-12), 0.0, 1.0); let to = select(normalize(p - camera.eye.xyz), camera.ahead.xyz, camera.flags.w > 0.0); var off = p - (a + way * t); off -= to * dot(off, to); return length(off) <= half_metres(dot(p - camera.eye.xyz, camera.ahead.xyz), px, ratio, metres); }", [half]);
const dotAt = wgslFn("fn dot_at(p: vec3<f32>, corner: vec2<f32>, px: f32, ratio: f32, nears: f32, css_high: f32) -> vec3<f32> { let c = (world_of(thing_at) * vec4f(p, 1.0)).xyz; let away = dot(c - camera.eye.xyz, camera.ahead.xyz); let wide = px * select(1.0, 0.5 * css_high / max(away, camera.range.x), nears > 0.0 && camera.flags.w <= 0.0); let h = half_metres(away, wide, ratio, 0.0); return (unworld_of(thing_at) * vec4f(c + (camera.world[0].xyz * corner.x + camera.world[1].xyz * corner.y) * h, 1.0)).xyz; }", [half]);
const inWorld = wgslFn("fn in_world(p: vec3<f32>) -> vec3<f32> { return (world_of(thing_at) * vec4f(p, 1.0)).xyz; }");
const ratioNow = () => uniform(1).onRenderUpdate(() => desk.ratio), highNow = () => uniform(1).onRenderUpdate(() => desk.cssHigh ?? desk.high);

function lineBend(m, made = {}) {
  const corner = attribute("corner", "vec2"), px = float(made.linewidthNode ?? made.linewidth ?? 1), metres = float(made.worldUnits ? 1 : 0), ratio = ratioNow(), own = m.positionNode;
  const here = own ? vec3(own) : positionLocal, there = own ? TSL.isolate(vec3(own).context({ knot: 1 })).setParent(false) : attribute("tail", "vec3"), p = here.toVar(), q = there.toVar(), first = corner.x.lessThan(0);
  m.positionNode = strokeAt(p, q, corner, px, ratio, metres);
  m.maskNode = strokeHolds(positionWorld, varying(inWorld(first.select(p, q))), varying(inWorld(first.select(q, p))), px, ratio, metres);
  if (made.lineColorNode && !made.colorNode) m.colorNode = made.lineColorNode;
  m.side = THREE.DoubleSide; m.cuts = true; m.unlit = true;
}
function pointBend(m, made = {}) {
  const corner = attribute("corner", "vec2"), own = m.positionNode;
  m.positionNode = dotAt(own ? vec3(own) : positionLocal, corner, float(made.sizeNode ?? made.size ?? 1), ratioNow(), float(made.sizeAttenuation === false ? 0 : 1), highNow());
  const round = corner.length().lessThanEqual(1);
  m.maskNode = made.maskNode ? round.and(made.maskNode) : round;
  m.side = THREE.DoubleSide; m.cuts = true; m.unlit = true;
}
bends.points = pointBend;
const strokes = new Map();
function strokeKind(spec, isDots = false) {
  const see = spec.transparent === true || (spec.opacity ?? 1) < 1 || (spec.blending !== undefined && spec.blending !== "normal" && spec.blending !== "none"), blend = see ? spec.blending ?? "normal" : "", sign = [isDots ? "dots " + (spec.sizeAttenuation !== false) : "", see, blend, spec.worldUnits === true, spec.depthTest ?? "", spec.depthWrite ?? "", spec.renderOrder ?? 0].join("|");
  let kind = strokes.get(sign);
  if (kind) return kind;
  const m = new Painted(), base = looked(0, 4), glow = looked(2, 4);
  m.colorNode = base.rgb.add(glow.rgb); m.opacityNode = base.a; m.transparent = see; m.additive = blend === "additive";
  const wide = wired("float", "looks[look_at + 8u].x");
  if (isDots) pointBend(m, { sizeNode: wide, sizeAttenuation: spec.sizeAttenuation }); else lineBend(m, { linewidthNode: wide, worldUnits: spec.worldUnits === true });
  strokes.set(sign, (kind = new Kind("line " + sign, { material: m, phase: see ? "glass" : "solid", shades: false, blend, write: spec.depthWrite ?? !see, test: spec.depthTest ?? true, order: spec.renderOrder ?? 0, where: "a line" })));
  return kind;
}
class Stroke {
  constructor(spec, isDots = false) { this.isDots = isDots; this.worn = null; this.look = null; this.change("", spec, spec); }
  wear(things, mesh, options) { this.worn = { things, mesh, options }; things.wear(mesh, this.look, options); }
  change(rest, value, spec) {
    const kind = strokeKind(spec, this.isDots), old = this.look;
    if (old?.kind !== kind) { this.look = new Look(kind); if (this.worn) this.worn.things.wear(this.worn.mesh, this.look, this.worn.options); old?.drop(); }
    const [r, g, b, a] = readColour(spec.color ?? null), light = readColour(spec.emissive ?? [0, 0, 0]), power = spec.emissiveIntensity ?? 1;
    this.look.write(0, [r, g, b, a * (spec.opacity ?? 1)]); this.look.write(2, [light[0] * power, light[1] * power, light[2] * power, 0]); this.look.write(8, [(this.isDots ? spec.size : spec.linewidth) ?? 1, 0, 0, 0]);
    return true;
  }
  drop() { this.look?.drop(); this.look = null; }
}
class Strokes extends Laid {
  constructor(shown, spec) { super(shown, "primitive"); this.kind = spec.kind; }
  get material() { const { material } = this.shown.row.data, { overrides } = this.value ?? {}; return overrides ? { ...material, ...overrides } : material ?? null; }
  plan() { const spec = this.value; return { key: "strokes " + JSON.stringify(spec), make: () => (spec.kind === "points" ? pointShape(spec) : lineShape(spec)) }; }
  wear() {
    const { mesh } = this.held, { row } = this.shown, spec = this.material ?? {}, isScripted = spec.kind === "scripted";
    let its = this.slots.get(0);
    if (its && its.isScripted !== isScripted) { its.things.drop(); its.dress.drop(); this.slots.delete(0); its = null; }
    if (!isScripted && (this.kind === "points" || !this.value.points)) { tell(new Error(this.kind === "points" ? "points are placed by a scripted material (PointsNodeMaterial)" : "a line without points is placed by a scripted material"), this.where); }
    if (!its) { its = { isScripted, things: new Things(1), dress: isScripted ? dressOf(spec, { row, where: where(row, "material"), ...PLAIN, bend: this.kind === "points" ? pointBend : lineBend }) : new Stroke(spec, this.kind === "points") }; its.things.block(0, 0, 1); its.things.tint(0, 1, 1, 1); its.things.flag(UNCULLED, isScripted && !this.value.bounds); this.slots.set(0, its); }
    else its.dress.change("", spec, spec);
    its.dress.wear(its.things, mesh, { place: row.place });
  }
  dress(shown) { for (const { things } of this.slots.values()) { shown.dressThings(things); things.flag(SHADES, false); } }
  change(key, rest, value) { if (key === "primitive" && this.value?.kind !== this.kind) return false; this.ask(); return true; }
  triangles() { return null; }
}
export const makeLines = (shown, spec) => new Strokes(shown, spec).begin();

const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0" }, plainText = (text) => text.replace(/&(#x?[\da-f]+|\w+);/gi, (whole, name) => (name[0] === "#" ? String.fromCodePoint(name[1] === "x" ? parseInt(name.slice(2), 16) : +name.slice(1)) : ENTITIES[name] ?? whole));
export function svgTree(text) {
  const root = { tag: "", at: {}, kids: [], text: "" }, stack = [root], tags = /<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<!\[CDATA\[([\s\S]*?)\]\]>|<(\/?)([\w:-]+)((?:\s+[\w:-]+\s*=\s*(?:"[^"]*"|'[^']*'))*)\s*(\/?)>|([^<]+)/g;
  for (const m of text.matchAll(tags)) {
    const top = stack.at(-1);
    if (m[1] !== undefined || m[6] !== undefined) { top.text += m[1] ?? plainText(m[6]); continue; }
    if (!m[3]) continue;
    if (m[2]) { if (top.tag !== m[3]) throw new Error("the drawing closes <" + m[3] + "> inside <" + top.tag + ">"); stack.pop(); continue; }
    const node = { tag: m[3], at: {}, kids: [], text: "" };
    for (const [, name, a, b] of m[4].matchAll(/([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g)) node.at[name] = plainText(a ?? b);
    for (const row of (node.at.style ?? "").split(";")) { const k = row.indexOf(":"); if (k > 0) node.at[row.slice(0, k).trim()] = row.slice(k + 1).trim(); }
    top.kids.push(node);
    if (!m[5]) stack.push(node);
  }
  const svg = root.kids.find((node) => node.tag === "svg");
  if (!svg) throw new Error("a vector is one <svg> drawing");
  if (stack.length > 1) throw new Error("the drawing leaves <" + stack.at(-1).tag + "> open");
  return svg;
}
const metresOf = (value) => { const m = /^\s*([\d.]+)\s*(m|cm|px)?\s*$/.exec(value ?? ""); return m ? +m[1] * (m[2] === "cm" ? 0.01 : 1) : null; };
export function svgFacts(svg) {
  const { at } = svg, box = at.viewBox?.trim().split(/[\s,]+/).map(Number), wide = metresOf(at.width), high = metresOf(at.height), [x, y, w, h] = box?.length === 4 && box.every(Number.isFinite) && box[2] > 0 && box[3] > 0 ? box : [0, 0, wide ?? 1, high ?? 1], shape = w / h;
  const layer = Number(at.sortingLayer ?? 0), order = Number(at.sortingOrder ?? 0);
  if (!Number.isFinite(layer) || !Number.isFinite(order)) throw new Error("a vector's sortingLayer and sortingOrder are numbers, not '" + (at.sortingLayer ?? "") + "' and '" + (at.sortingOrder ?? "") + "'");
  return { x, y, w, h, order: at.sortingLayer === undefined && at.sortingOrder === undefined ? null : 100 * layer + order, wide: wide ?? (high !== null ? high * shape : 1), high: high ?? (wide !== null ? wide / shape : 1 / shape), billboard: at.billboard ?? "none" };
}
const HANDED = ["stroke-miterlimit", "fill", "stroke", "stroke-width", "fill-opacity", "stroke-opacity", "stroke-dasharray", "stroke-dashoffset", "stroke-linecap", "stroke-linejoin", "fill-rule", "font-family", "font-size", "font-weight", "font-style", "font-variation-settings", "letter-spacing", "text-anchor", "dominant-baseline", "color"], FONTS = { serif: "Georgia, 'Times New Roman', serif", "sans-serif": "Inter, system-ui, 'Helvetica Neue', Arial, sans-serif", display: "'Bebas Neue', Oswald, Impact, system-ui, sans-serif" };
const HELD = new Set([...HANDED, ..."id class style transform opacity filter display visibility d x y x1 y1 x2 y2 cx cy r rx ry points width height dx dy viewBox xmlns version role preserveAspectRatio billboard sortingLayer sortingOrder stroke-miterlimit".split(" ")]);
const mixedInk = (a, b, t) => { const p = readColour(a), q = readColour(b), eight = (v) => Math.round(255 * encode(v)), at = (k) => p[k] + (q[k] - p[k]) * t; return "rgba(" + [eight(at(0)), eight(at(1)), eight(at(2)), at(3)].join() + ")"; };
const NUMBERS = /-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/gi;
const mixedText = (a, b, t) => { if (a === b) return b; if (isColour(a) && isColour(b)) return mixedInk(a, b, t); const from = a.match(NUMBERS) ?? [], to = b.match(NUMBERS) ?? []; if (!to.length || from.length !== to.length || a.replace(NUMBERS, "#") !== b.replace(NUMBERS, "#")) return t < 0.5 ? a : b; let k = 0; return b.replace(NUMBERS, () => String(+from[k] + (to[k++] - from[k - 1]) * t)); };
const faded = (node, share) => ({ ...node, at: { ...node.at, opacity: String(Number(node.at.opacity ?? 1) * share) } });
export function svgBetween(a, b, t) {
  if (t >= 1) return b;
  const at = {}, kids = [], alone = { opacity: "1", "fill-opacity": "1", "stroke-opacity": "1" };
  for (const name of new Set([...Object.keys(a.at), ...Object.keys(b.at)])) { const from = a.at[name] ?? alone[name], to = b.at[name] ?? alone[name]; if (from !== undefined && to !== undefined) at[name] = mixedText(from, to, t); else if ((t < 0.5 ? from : to) !== undefined) at[name] = from ?? to; }
  for (let k = 0; k < Math.max(a.kids.length, b.kids.length); k++) { const from = a.kids[k], to = b.kids[k]; if (from && to && from.tag === to.tag && from.text === to.text) kids.push(svgBetween(from, to, t)); else { if (from) kids.push(faded(from, 1 - t)); if (to) kids.push(faded(to, t)); } }
  return { tag: b.tag, at, kids, text: b.text };
}
const matrixOf = (text) => { let out = [1, 0, 0, 1, 0, 0]; const times = (a, b) => [a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]]; for (const [, name, list] of text.matchAll(/(\w+)\s*\(([^)]*)\)/g)) { const n = list.trim().split(/[\s,]+/).map(Number), r = (n[0] * Math.PI) / 180, c = Math.cos(r), s = Math.sin(r); const by = name === "matrix" ? n : name === "translate" ? [1, 0, 0, 1, n[0], n[1] ?? 0] : name === "scale" ? [n[0], 0, 0, n[1] ?? n[0], 0, 0] : name === "rotate" ? times(times([1, 0, 0, 1, n[1] ?? 0, n[2] ?? 0], [c, s, -s, c, 0, 0]), [1, 0, 0, 1, -(n[1] ?? 0), -(n[2] ?? 0)]) : name === "skewX" ? [1, 0, Math.tan(r), 1, 0, 0] : name === "skewY" ? [1, Math.tan(r), 0, 1, 0, 0] : null; if (!by) throw new Error("the drawing has no transform '" + name + "'"); out = times(out, by); } return out; };
const share = (value, whole = 1) => (typeof value === "string" && value.endsWith("%") ? (parseFloat(value) / 100) * whole : Number(value));

export function paintSvg(pen, svg, fail = () => {}) {
  const named = {}, walk = (node, fn) => { fn(node); for (const kid of node.kids) walk(kid, fn); }, told = new Set(), odd = (text) => { if (!told.has(text)) { told.add(text); fail(new Error(text)); } };
  walk(svg, (node) => { if (node.at.id) named[node.at.id] = node; });
  const outline = (tag, at) => {
    const n = (name, other = 0) => (at[name] === undefined ? other : share(at[name]));
    if (tag === "path") return svgPath(at.d ?? "", 24).map(({ points, closed }) => [points, closed]);
    if (tag === "line") return [[[[n("x1"), n("y1")], [n("x2"), n("y2")]], false]];
    if (tag === "polyline" || tag === "polygon") { const list = (at.points ?? "").trim().split(/[\s,]+/).map(Number), points = []; for (let i = 0; i + 1 < list.length; i += 2) points.push([list[i], list[i + 1]]); return points.length ? [[points, tag === "polygon"]] : []; }
    if (tag === "circle" || tag === "ellipse") { const rx = tag === "circle" ? n("r") : n("rx"), ry = tag === "circle" ? rx : n("ry"), x = n("cx"), y = n("cy"); return [[Array.from({ length: 72 }, (_, k) => [x + rx * Math.cos((k / 36) * Math.PI), y + ry * Math.sin((k / 36) * Math.PI)]), true]]; }
    const x = n("x"), y = n("y"), w = n("width"), h = n("height"), rx = Math.min(w / 2, n("rx", n("ry"))), ry = Math.min(h / 2, n("ry", n("rx")));
    if (!rx || !ry) return [[[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true]];
    const points = [];
    for (const [cx, cy, from] of [[x + w - rx, y + ry, -0.5], [x + w - rx, y + h - ry, 0], [x + rx, y + h - ry, 0.5], [x + rx, y + ry, 1]]) for (let k = 0; k <= 10; k++) { const a = (from + k / 20) * Math.PI; points.push([cx + rx * Math.cos(a), cy + ry * Math.sin(a)]); }
    return [[points, true]];
  };
  const inkOf = (value, box, isUnit) => {
    const link = /^url\(\s*['"]?#([^'")]+)['"]?\s*\)/.exec(value);
    if (!link) return { ink: value === "currentColor" ? "#000000" : value };
    const node = named[link[1]];
    if (!node || !/^(linear|radial)Gradient$/.test(node.tag)) { odd("the drawing has no gradient '#" + link[1] + "'"); return { ink: "transparent" }; }
    const inBox = node.at.gradientUnits !== "userSpaceOnUse", near = (v, k) => (inBox && !isUnit ? box[k] + v * box[k + 2] : v), n = (name, other) => share(node.at[name] ?? other), isLine = node.tag[0] === "l", turn = matrixOf(node.at.gradientTransform ?? ""), big = Math.sqrt(Math.abs(turn[0] * turn[3] - turn[1] * turn[2])), spot = (x, y) => [near(turn[0] * x + turn[2] * y + turn[4], 0), near(turn[1] * x + turn[3] * y + turn[5], 1)];
    for (const name of ["spreadMethod", "href", "xlink:href"]) if (node.at[name] !== undefined && node.at[name] !== "pad") odd("a vector does not draw the attribute " + name + " of <" + node.tag + ">");
    const made = isLine ? pen.createLinearGradient(...spot(n("x1", 0), n("y1", 0)), ...spot(n("x2", 1), n("y2", 0))) : pen.createRadialGradient(...spot(n("fx", node.at.cx ?? 0.5), n("fy", node.at.cy ?? 0.5)), 0, ...spot(n("cx", 0.5), n("cy", 0.5)), big * (inBox && !isUnit ? n("r", 0.5) * Math.max(box[2], box[3]) : n("r", 0.5)));
    for (const stop of node.kids) { if (stop.tag !== "stop") continue; const { at } = stop, [r, g, b, a] = readColour(at["stop-color"] ?? "#000000"), eight = (v) => Math.round(255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055)); made.addColorStop(Math.min(1, Math.max(0, share(at.offset ?? 0))), "rgba(" + [eight(r), eight(g), eight(b), a * Number(at["stop-opacity"] ?? 1)].join() + ")"); }
    return { ink: made, inBox };
  };
  const boxOf = (paths) => { let a = Infinity, b = Infinity, c = -Infinity, d = -Infinity; for (const [points] of paths) for (const [x, y] of points) { a = Math.min(a, x); b = Math.min(b, y); c = Math.max(c, x); d = Math.max(d, y); } return [a, b, c - a || 1, d - b || 1]; };
  const shadowOf = (value) => { const m = /^drop-shadow\(([\s\S]*)\)$/.exec(value.trim()); if (!m) { odd("the drawing's filter '" + value + "' is not drawn: only drop-shadow(x y blur colour) is"); return null; } const words = m[1].match(/[\w#.%-]+\([^)]*\)|[^\s]+/g) ?? [], sizes = words.filter((word) => /^-?[\d.]+(px)?$/.test(word)).map(parseFloat); return { x: sizes[0] ?? 0, y: sizes[1] ?? 0, blur: sizes[2] ?? 0, colour: words.find((word) => !/^-?[\d.]+(px)?$/.test(word)) ?? "#000000" }; };
  const draw = (node, had, seen) => {
    const { tag, at, kids } = node;
    if (tag === "defs" || tag === "title" || tag === "desc" || tag === "metadata" || at.display === "none" || at.visibility === "hidden") return;
    const now = { ...had };
    for (const name of HANDED) if (at[name] !== undefined) now[name] = at[name];
    const alpha = seen * Number(at.opacity ?? 1), isGroup = tag === "svg" || tag === "g";
    if (!isGroup && !/^(path|rect|circle|ellipse|line|polyline|polygon|text)$/.test(tag)) { odd("<" + tag + "> is outside what a vector draws"); return; }
    for (const name in at) if (!HELD.has(name) && !/^(xmlns:|data-|aria-|xml:)/.test(name)) odd("a vector does not draw the attribute " + name + " of <" + tag + ">");
    pen.save();
    if (at.transform) pen.transform(...matrixOf(at.transform));
    const shadow = at.filter && at.filter !== "none" ? shadowOf(at.filter) : had.shadow;
    now.shadow = shadow;
    if (isGroup) { for (const kid of kids) draw(kid, now, alpha); pen.restore(); return; }
    if (shadow) { const m = pen.getTransform?.() ?? { a: 1, b: 0 }, big = Math.hypot(m.a, m.b); pen.shadowColor = shadow.colour; pen.shadowBlur = shadow.blur * big * 2; pen.shadowOffsetX = shadow.x * big; pen.shadowOffsetY = shadow.y * big; }
    const fill = now.fill ?? "#000000", stroke = now.stroke ?? "none", wide = parseFloat(now["stroke-width"] ?? 1), lay = () => { pen.lineWidth = wide; pen.lineCap = now["stroke-linecap"] ?? "butt"; pen.lineJoin = now["stroke-linejoin"] ?? "miter"; pen.miterLimit = parseFloat(now["stroke-miterlimit"] ?? 4); const dashes = now["stroke-dasharray"]; pen.setLineDash(dashes && dashes !== "none" ? dashes.trim().split(/[\s,]+/).map(parseFloat) : []); pen.lineDashOffset = parseFloat(now["stroke-dashoffset"] ?? 0); pen.globalAlpha = alpha * Number(now["stroke-opacity"] ?? 1); };
    if (tag === "text") {
      const words = kids.length ? node.text + kids.map((kid) => { if (kid.tag !== "tspan" || Object.keys(kid.at).length) odd("<" + kid.tag + "> inside <text> is drawn as plain words"); return kid.text; }).join("") : node.text, size = parseFloat(now["font-size"] ?? 16), weight = /"wght"\s+(\d+)|'wght'\s+(\d+)/.exec(now["font-variation-settings"] ?? ""), said = (now["font-family"] ?? "sans-serif").replace(/^['"]|['"]$/g, "");
      pen.font = [now["font-style"], weight?.[1] ?? weight?.[2] ?? now["font-weight"] ?? (said === "display" ? 700 : 400), size + "px", FONTS[said] ?? said].filter(Boolean).join(" ");
      pen.textAlign = { middle: "center", end: "right" }[now["text-anchor"]] ?? "left"; pen.textBaseline = { middle: "middle", central: "middle", hanging: "hanging", "text-before-edge": "top" }[now["dominant-baseline"]] ?? "alphabetic";
      if (now["letter-spacing"]) pen.letterSpacing = parseFloat(now["letter-spacing"]) + "px";
      const x = share(at.x ?? 0) + parseFloat(at.dx ?? 0), y = share(at.y ?? 0) + parseFloat(at.dy ?? 0), text = words.replace(/\s+/g, " ").trim(), long = pen.measureText(text).width, box = [x - (pen.textAlign === "center" ? long / 2 : pen.textAlign === "right" ? long : 0), y - size * 0.8, long || 1, size];
      if (fill !== "none") { pen.fillStyle = inkOf(fill, box).ink; pen.globalAlpha = alpha * Number(now["fill-opacity"] ?? 1); pen.fillText(text, x, y); }
      if (stroke !== "none") { lay(); pen.strokeStyle = inkOf(stroke, box).ink; pen.strokeText(text, x, y); }
      pen.restore(); return;
    }
    const paths = outline(tag, at), box = boxOf(paths);
    pen.beginPath();
    for (const [points, isClosed] of paths) { points.forEach(([x, y], k) => (k ? pen.lineTo(x, y) : pen.moveTo(x, y))); if (isClosed) pen.closePath(); }
    if (fill !== "none" && tag !== "line") {
      const { ink, inBox } = inkOf(fill, box, true);
      pen.globalAlpha = alpha * Number(now["fill-opacity"] ?? 1); pen.fillStyle = ink;
      if (inBox) { pen.save(); pen.transform(box[2], 0, 0, box[3], box[0], box[1]); pen.fill(now["fill-rule"] ?? "nonzero"); pen.restore(); } else pen.fill(now["fill-rule"] ?? "nonzero");
    }
    if (stroke !== "none" && wide > 0) { lay(); pen.strokeStyle = inkOf(stroke, box).ink; pen.stroke(); }
    pen.restore();
  };
  draw(svg, {}, 1);
}

const signKinds = new Map(), facing = wgslFn("fn facing_eye(p: vec3<f32>, is_full: f32) -> vec3<f32> { let m = world_of(thing_at); let big = scale_of(thing_at); let to = select(camera.eye.xyz - m[3].xyz, -camera.ahead.xyz, camera.flags.w > 0.0); var x = camera.world[0].xyz; var y = camera.world[1].xyz; if (is_full <= 0.0) { let flat_ = vec2f(to.x, to.z) / max(length(to.xz), 1e-6); x = vec3f(flat_.y, 0.0, -flat_.x); y = vec3f(0.0, 1.0, 0.0); } return (unworld_of(thing_at) * vec4f(m[3].xyz + x * p.x * big.x + y * p.y * big.y, 1.0)).xyz; }");
export function signKind(billboard) {
  let kind = signKinds.get(billboard);
  if (kind) return kind;
  if (!["none", "yaw", "full"].includes(billboard)) throw new Error("a vector's billboard is none, yaw or full, not '" + billboard + "'");
  const m = new Painted(), got = makeSampled("texture", { wrap: "clamp" })(vec2(uv().x, uv().y));
  m.unlit = true; m.side = THREE.DoubleSide; m.transparent = true; m.colorNode = got.rgb.mul(looked(0, 3)); m.opacityNode = got.a;
  if (billboard !== "none") m.bendNode = facing(positionLocal, float(billboard === "full" ? 1 : 0));
  signKinds.set(billboard, (kind = new Kind("vector " + billboard, { material: m, phase: "glass", shades: false, blend: "normal", where: "a vector" })));
  return kind;
}
const signShape = (wide, high) => ({ positions: new Float32Array([-wide / 2, -high / 2, 0, wide / 2, -high / 2, 0, wide / 2, high / 2, 0, -wide / 2, high / 2, 0]), normals: new Float32Array([0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1]), uvs: new Float32Array([0, 1, 1, 1, 1, 0, 0, 0]), indices: new Uint32Array([0, 1, 2, 0, 2, 3]), radius: Math.hypot(wide, high) / 2 });
const TEXELS = { low: 512, medium: 1024, high: 1536, ultra: 2048 }, owedSigns = new Set(), shrinking = new Set();
class Sign {
  constructor(shown) { this.shown = shown; this.things = new Things(1); this.things.block(0, 0, 1); this.things.tint(0, 1, 1, 1); this.look = null; this.held = null; this.texture = null; this.canvas = null; this.isOver = false; this.where = where(shown.row, "vector"); this.change(); }
  change() {
    const value = this.shown.row.data.vector, text = typeof value === "string" ? value : value.svg ?? value.source ?? "", next = svgTree(text), svg = typeof value.from === "string" ? svgBetween(svgTree(value.from), next, value.mix ?? 1) : next, facts = svgFacts(svg), kind = signKind(value.billboard ?? facts.billboard);
    this.svg = svg; this.facts = facts;
    if (this.look?.kind !== kind) { this.look?.drop(); this.look = new Look(kind); if (this.texture) this.look.wear({ texture: this.texture }); }
    const key = "vector " + facts.wide + " " + facts.high;
    if (this.held?.key !== key) { const old = this.held; this.held = holdMesh(key, () => signShape(facts.wide, facts.high)); this.held.where = this.where; if (old) letMesh(old); if (!this.held.mesh) { const its = this.held; its.fns.push(() => { if (!this.isOver && this.held === its) this.wear(); }); } }
    owedSigns.add(this);
    this.wear();
    return true;
  }
  paint() {
    const { facts, svg } = this, most = Math.min(TEXELS[desk.quality] ?? 1536, desk.limits.maxTextureDimension2D || 8192), scale = most / Math.max(facts.wide, facts.high), wide = Math.max(1, Math.round(facts.wide * scale)), high = Math.max(1, Math.round(facts.high * scale));
    const canvas = (this.canvas ??= new OffscreenCanvas(wide, high));
    if (canvas.width !== wide || canvas.height !== high) { canvas.width = wide; canvas.height = high; }
    const pen = canvas.getContext("2d"), fit = Math.min(wide / facts.w, high / facts.h);
    pen.setTransform(1, 0, 0, 1, 0, 0); pen.clearRect(0, 0, wide, high); pen.translate((wide - fit * facts.w) / 2, (high - fit * facts.h) / 2); pen.scale(fit, fit); pen.translate(-facts.x, -facts.y);
    paintSvg(pen, svg, (error) => tell(error, this.where));
    if (!this.texture) this.texture = new Texture({ wide, high, mips: mipsOf(wide, high), format: "rgba8unorm-srgb" }); else if (this.texture.wide !== wide || this.texture.high !== high) this.texture.make({ wide, high, mips: mipsOf(wide, high) });
    this.texture.paint(canvas); shrinking.add(this.texture);
    this.look.wear({ texture: this.texture });
    this.wear();
  }
  wear() {
    if (!this.held?.mesh || !this.texture) return;
    const { shown } = this, { data } = shown.row;
    this.things.wear(this.held.mesh, this.look, { place: shown.row.place, order: this.facts.order ?? 100 * (data.sortingLayer ?? 0) + (data.sortingOrder ?? 0) });
    if (shown.isUp) { this.place(shown); this.dress(shown); }
  }
  place(shown) { if (!this.held?.mesh) return; this.things.matrix(0, shown.matrix.elements); ballOf(this.things, 0, this.held.mesh, shown.matrix); }
  dress(shown) { shown.dressThings(this.things); this.things.flag(SHADES, false); }
  box() { return this.held?.mesh?.box ?? null; }
  triangles() { return null; }
  drop() { this.isOver = true; owedSigns.delete(this); shrinking.delete(this.texture); this.things.drop(); this.look?.drop(); if (this.held) letMesh(this.held); this.texture?.drop(); }
}

const isPlacement = (spec) => spec === null || typeof spec !== "object" || (spec.id !== undefined && !spec.points && !spec.beziers && !spec.shape) || spec.kind === "data-only";
export async function install() {
  maker("path", (shown) => new Path(shown, "path").begin(), ["material"]);
  maker("room", (shown) => new Room(shown, "room").begin(), ["material"]);
  maker("spline", (shown, value) => (isPlacement(read(value)) ? undefined : new Spline(shown, "spline").begin()), ["material"]);
  maker("vector", (shown) => new Sign(shown), ["sortingOrder", "sortingLayer"]);
  return {
    before(dt, alpha, budget) {
      followGround();
      for (const sign of owedSigns) { if (!budget.has()) break; owedSigns.delete(sign); try { sign.paint(); } catch (error) { tell(error, sign.where); } }
    },
    compute() { for (const texture of shrinking) if (texture.shrink(true)) shrinking.delete(texture); },
  };
}
export { lineBend, pointBend, strokeKind };
