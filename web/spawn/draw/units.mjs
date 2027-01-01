import { desk, detailOf, broken, newId, dropId, tell, isView, numberOf } from "./desk.mjs";
import { bufferOf, previousOf, listOf, buffers, zerosOf } from "./buffers.mjs";
import { pictureState, textures, textureOf, copyOf, formatOf, surfacesNeeded, isFiltered } from "./textures.mjs";
import { standingIn } from "./stand.mjs";
import { stateOf, makeProgram, pendingPrograms, allPrograms, makeGroup, bufferRow, viewRow, OVER, blendOf } from "./programs.mjs";
import { sampledAs } from "./link.mjs";
import { isBackdrop } from "./parts.mjs";
import { modelState } from "./models.mjs";
import { revealed } from "../device/device.mjs";
import * as memory from "../core/memory.mjs";
import { world } from "../core/world.mjs";

const SCREENS = new Set(["surface", "display"]), USAGE = 508, PATIENCE = 60, UNSAID_MS = 60000;
const awayFiles = () => { const { load, order = [] } = world.given ?? {}; if (!load) return []; const first = new Set(order); return Object.keys(load).filter((path) => !first.has(path) && !world.modules.has(path)); };
const untold = new Map();
export function isTold(held) {
  const told = isDue(held); if (told) untold.delete(held.error); else untold.set(held.error, desk.frame); return told;
}
function isDue({ error, at, since }) {
  if (desk.frame - at <= PATIENCE) return false; if (!error.isUnsaid) return true; if (world.coming > 0) return false;
  const away = awayFiles(); if (away.length === 0) return true; if (performance.now() - Math.max(since, world.cameAt) < UNSAID_MS) return false;
  if (!error.isAsked) { error.isAsked = true; error.message += " (" + away.length + " files of the game were not asked for yet, one of them may say it)"; } return true;
}
export const units = new Set();
export const work = { owed: 0, faults: 0 };

export function drawing() {
  let standIns = 0, unlinked = 0; const lost = [];
  for (const unit of units) {
    if (unit.awaits !== null && unit.now === null && unit.seen >= desk.frame - 2) unlinked++;
    if (unit.isLost && unit.fault !== null) continue;
    if (unit.isLost) lost.push((unit.part?.path ?? unit.p.file) + " in the pass '" + unit.p.label + "'");
    else if (unit.now?.isStandIn && !unit.next?.program.isReady) standIns++;
  }
  for (const program of allPrograms().values()) if (program.isLost && !lost.includes(program.where)) lost.push(program.where);
  for (const [error, frame] of untold) if (frame < desk.frame - 2) untold.delete(error);
  return { standIns, building: pendingPrograms() + unlinked, lost, waiting: untold.size + world.coming, textures: pictureState(), models: modelState(), faults: [...broken] };
}
globalThis.__spawnDrawing = drawing;

export class Unit {
  constructor(p, part, look, each, pick) { this.p = p; this.part = part; this.look = look; this.each = each; this.pick = pick; this.turns = 0; this.now = null; this.next = null; this.key = ""; this.lost = ""; this.fault = null; this.awaits = null; this.seen = desk.frame; units.add(this); }
  get isReady() { return this.now !== null && this.now.program.isReady && this.now.group !== 0; }
  get isLost() { return this.lost !== "" && this.lost === unitKey(); }
  get isDone() { return this.isReady && this.next === null ? true : this.isLost && this.now === null; }
  drop() { units.delete(this); for (const made of [this.now, this.next]) if (made) letGo(made); this.now = this.next = null; }
}
const letGo = (made) => { if (made.group) dropId("group", made.group); made.group = 0; };

export const formatsNow = () => { const out = {}; for (const [name, t] of textures) if (!t.own && !t.packed && formatOf(t) !== t.said.format) out[name] = formatOf(t); return out; };
export const depthOf = (p) => p.targets.find((name) => !SCREENS.has(name) && sampledAs(textures.get(name) ? formatOf(textures.get(name)) : "") === "depth") ?? null;

function wantOf(unit) {
  const { p, part } = unit, want = desk.registry.wants(p, part?.source, { formats: desk.formats });
  if (unit.each) want.each = true;
  if (unit.pick) { want.entry = undefined; want.pick = true; want.targets = []; want.depth = false; want.plain = undefined; want.store = 0; }
  return want;
}

const asked = { version: NaN, formats: "", key: "" };
export function unitKey() {
  const { version } = desk.registry, { formatsKey } = desk;
  if (asked.version !== version || asked.formats !== formatsKey) { asked.version = version; asked.formats = formatsKey; asked.key = version + " " + formatsKey; }
  return asked.key;
}
const stir = (unit) => { unit.turns++; desk.stirred++; };
export const isCalm = (unit) => unit.key === unitKey() && unit.isDone && unit.next === null && unit.fault === null;

export function settleUnit(unit, budget) {
  unit.seen = desk.frame;
  const key = unitKey();
  if (unit.fault !== null && (unit.key !== key || isTold(unit.fault))) { if (unit.key === key) tell(unit.fault.error, unit.fault.where); unit.fault = null; }
  if (unit.next !== null) {
    if (unit.next.program.isReady) { if (unit.now && unit.now !== unit.next) letGo(unit.now); unit.now = unit.next; unit.next = null; stir(unit); }
    else if (unit.next.program.isLost) { letGo(unit.next); unit.next = null; unit.lost = unit.key; if (unit.now === null) stir(unit); }
  }
  const isDue = unit.key !== key && unit.next === null;
  if (isDue && (unit.awaits?.() === false || !budget.has())) work.owed++;
  else if (isDue) {
    unit.key = key;
    try {
      const made = make(unit);
      unit.awaits = typeof made === "function" ? made : null;
      if (unit.awaits !== null) { unit.key = ""; work.owed++; }
      else if (unit.now && unit.now.program === made.program) { made.group = unit.now.group; made.held = null; unit.now = made; stir(unit); unit.lost = ""; }
      else if (made.program.isLost) unit.lost = key;
      else { unit.next = made; unit.lost = ""; if (made.program.isReady) settleUnit(unit, budget); }
    } catch (error) { unit.lost = key; work.faults++; unit.fault = { error, where: (unit.part?.path ?? unit.p.file) + " in the pass '" + unit.p.label + "'", at: desk.frame, since: performance.now() }; }
  }
  if (unit.next !== null) { work.owed++; fallBack(unit); }
  if (unit.now !== null && unit.now.program.isReady) settleGroup(unit);
  return unit.isReady;
}

const PLAIN_AFTER_MS = 500;
function fallBack(unit) {
  const next = unit.next;
  if (unit.isWarm || next.plain === null || (unit.now !== null && (!unit.now.isStandIn || unit.now === next.standIn)) || performance.now() - next.since < PLAIN_AFTER_MS) return;
  next.standIn ??= next.plain();
  if (next.standIn === null) { next.plain = null; return; }
  if (unit.now) letGo(unit.now);
  unit.now = next.standIn;
  stir(unit);
}

const LANES_ROW = { at: { row: 0 } };
function make(unit) {
  const { p, part } = unit, { registry } = desk, want = wantOf(unit), linked = registry.link(want, { paced: revealed() }), pass = p.pass, kind = want.kind;
  if (typeof linked === "function") return linked;
  const targets = want.targets.map((t) => ({ format: t.format })), depthName = depthOf(p);
  let look;
  if (kind === "compute") look = { compute: true };
  else if (kind === "screen") { const pipeline = pass.pipeline ?? {}, blend = blendOf(pipeline.blend); if (blend) for (const t of targets) if (blends(t.format)) t.blend = blend; look = { targets, pipeline: { ...pipeline, topology: undefined, cullMode: "none", depthCompare: "always" }, depth: targets.length === 0 && depthName ? formatOf(textures.get(depthName)) : null }; }
  else {
    const own = unit.look?.blend ? { blend: OVER, ...(part.e.pipeline ?? {}) } : (part.e.pipeline ?? {}), pipeline = { ...own, ...(pass.pipeline ?? {}) }, isOver = p.entry === "overlay", blend = want.store ? null : pipeline.blend === undefined ? (isOver ? OVER : null) : blendOf(pipeline.blend);
    if (blend) { for (const t of targets) if (blends(t.format)) t.blend = blend; if (pipeline.depthWriteEnabled === undefined) pipeline.depthWriteEnabled = false; }
    if (want.backdrop) pipeline.depthCompare = "less-equal";
    const quads = part.kind === "quads", isEach = want.each === true;
    const lanes = { mesh: quads ? { stride: 0, step: "vertex", at: {} } : { stride: part.shape.layout.stride, step: "vertex", at: part.shape.layout.at }, row: { stride: isEach && !want.packs ? 0 : 8, step: "instance", ...LANES_ROW }, copy: { stride: unit.each ? part.shape.copy.stride : 0, step: "instance", at: { place_: 0, turn_: 12, size_: 28, ...part.shape.copy.at } } };
    look = { targets: unit.pick ? [{ format: "rgba32uint" }] : targets, lanes, pipeline, depth: unit.pick ? (isOver ? null : "depth32float") : isOver && !depthName ? null : depthName ? formatOf(textures.get(depthName)) : p.targets.some((t) => SCREENS.has(t)) && isOver ? null : "depth32float" };
  }
  for (const row of linked.groups[1]) if (row.resource === "storage texture" && !registry.stored.has(row.texture)) registry.stored.add(row.texture);
  const where = (part?.path ?? p.file) + " in the pass '" + p.label + "'", program = makeProgram(stateOf(linked, look), linked.wgsl, where, false, linked.plain, linked.clean);
  const made = { program, isPacked: want.packs !== undefined, rows: linked.groups[1], round: linked.round, group: 0, held: null, gen: -1, copies: [], olds: [], writes: [], usesCamera: linked.groups[0].some((b) => b.name === "camera" || b.name === "cameras_"), isClocked: /\bcamera\.(time|dt)\b|\bpass_\.(dt|me)\b/.test(linked.wgsl), reads: linked.groups[1].map((r) => r.texture ?? r.buffer ?? r.list).filter(Boolean) };
  const isSolid = kind !== "compute" && kind !== "screen" && !unit.pick && part.kind !== "quads" && targets.length > 0 && !blendOf(look.pipeline?.blend) && !targets.some((t) => t.blend);
  made.since = performance.now(); made.standIn = null;
  made.plain = !isSolid || program.isReady ? null : () => {
    const wgsl = standingIn(linked.wgsl);
    return wgsl === null ? null : { ...made, program: makeProgram(stateOf(linked, look), wgsl, where, true), isStandIn: true, copies: [], olds: [], writes: [] };
  };
  return made;
}
const blends = (format) => sampledAs(format) === "f32" && (!/32float/.test(format) || desk.features.has("float32-blendable"));

function havingOf(name, file) { const own = desk.registry.files.get(file)?.exports[name]; if (own !== undefined && desk.registry.isHaving(own)) return own; for (const f of desk.registry.files.values()) if (desk.registry.isHaving(f.exports[name])) return f.exports[name]; return null; }

export function leastOf(row, file) { try { const size = desk.registry.rowSize(row.type, file); return row.type.startsWith("array<") ? Math.max(size[0], size[2] ?? 0) : size[0]; } catch { return 16; } }

function settleGroup(unit) {
  const made = unit.now; if (made.gen === desk.gen && made.group !== 0) return;
  const { p, part } = unit, file = part?.path ?? p.file, rows = [], gens = [], drawn = new Set([...p.targets]), missing = [];
  for (const row of made.rows) if (row.resource === "storage texture") drawn.add(row.texture);
  made.copies = []; made.olds = []; made.writes = [];
  for (const row of made.rows) {
    if (row.resource === "buffer") {
      let id = 0, gen = 0;
      if (row.list) { const having = havingOf(row.list, file); if (having) ({ id, gen } = listOf(row.list, having)); }
      else if (row.buffer === "modelLook_") id = unit.look?.modelLook_ ?? 0;
      else {
        const least = (row.least ??= leastOf(row, file)), b = bufferOf(row.buffer, least) ?? (row.access === "uniform" || row.isLowered ? zerosOf(row.buffer) : null);
        if (b && row.previous) { const old = previousOf(row.buffer, least); made.olds.push([b.id, old.id]); ({ id, gen } = old); } else if (b) ({ id, gen } = b);
        if (row.access === "read_write") { made.writes.push(row.buffer); if (b) b.isWritten = true; }
      }
      if (!id) { missing.push("the buffer " + (row.buffer ?? row.list)); continue; }
      rows.push(bufferRow(row.binding, id)); gens.push(gen);
    } else if (row.resource === "sampler") continue;
    else {
      const its = /^model(Color|Relief|Rough|Glow)_$/.test(row.texture) ? unit.look?.[row.texture] : null;
      if (its) { rows.push(viewRow(row.binding, its.id, "2d", 0, 0, 0, 1)); gens.push(its.gen ?? 0); continue; }
      if (/^surfaces_(color|normal)$/.test(row.texture)) surfacesNeeded();
      const t = textureOf(row.texture); if (!t) { missing.push("the picture " + row.texture); continue; }
      const dimension = row.dimension ?? "2d";
      if (row.resource === "storage texture") { made.writes.push(row.texture); rows.push(viewRow(row.binding, t.id, dimension, 0, 1, 0, dimension === "2d" ? 1 : 0)); gens.push(t.gen); continue; }
      let from = t; if (drawn.has(row.texture) && !(unit.p.kind === "screen" && depthOf(p) === row.texture && p.targets.length > 1)) { from = copyOf(t); made.copies.push([t.id, from.id]); }
      rows.push(viewRow(row.binding, from.id, dimension, 0, 0, 0, dimension === "2d" ? 1 : 0)); gens.push(from.gen);
    }
  }
  made.gen = desk.gen;
  if (missing.length) { if (made.group) letGo(made); tell(new Error("no file says " + missing.join(", ") + " its shader reads"), file + " in the pass '" + p.label + "'"); return; }
  const key = made.program.id + " " + rows.join(" ") + " " + gens.join(" "); if (made.held === key && made.group) return;
  made.group ||= newId("group"); made.held = key;
  if (!makeGroup(made.group, made.program, rows)) { letGo(made); made.held = null; } stir(unit);
}

const plain = (name) => name.replace(/[/.]/g, "_"), fields = new Map();
export function fieldOf(word) {
  if (fields.has(word)) return fields.get(word);
  let got = null;
  for (const prop of memory.props) { if (!prop || !word.startsWith(plain(prop.name))) continue; const rest = word.slice(plain(prop.name).length); for (const leaf of prop.leaves) if (leaf.many === 0 && rest === (leaf.name === "" ? "" : "_" + plain(leaf.name))) got = { prop, offset: leaf.offset, isFloat: leaf.kind === "f32" }; if (got) break; }
  fields.set(word, got); return got;
}

function countOf(made, name, file) { const b = bufferOf(name); if (!b) return -1; const row = made.rows.find((r) => r.buffer === name); if (!row) { const array = isView(b.given) ? b.given : b.array; return array ? array.length : Math.floor(b.size / 16); } const size = desk.registry.rowSize(row.type, file); return Math.floor(b.size / Math.max(4, size[2] ?? size[0])); }

export function entryOf(unit, alone, id) {
  const { part } = unit, made = unit.now, e = part.e, words = [id, made.program.id, alone?.isReady ? alone.now.program.id : 0, made.group, 0, 0, 0, 0, 0, 0, part.kind === "quads" || part.e.mesh === undefined && part.e.model === undefined ? 0 : 1];
  if (part.kind === "quads") { words[4] = Math.max(0, Math.floor(numberOf(e.vertexCount, detailOf(part.file)) || 0)); if (words[4] === 0) return null; }
  let first = 0;
  if (e.indexBuffer !== undefined) { const [name, from = 0] = Array.isArray(e.indexBuffer) ? e.indexBuffer : [e.indexBuffer], b = bufferOf(name); if (!b) throw new Error("indexBuffer: no file says the buffer " + name); words[8] = b.id; words[9] = first = numberOf(from) >>> 0; }
  if (e.instances !== undefined) {
    let n = typeof e.instances === "function" ? e.instances(detailOf(part.file)) : e.instances;
    if (Array.isArray(n)) {
      const [name, k = 0] = n, b = bufferOf(name, 4 * (k + 1)); if (!b) throw new Error("instances: no file says the buffer " + name);
      const vertices = words[4] || (part.one?.levels[0]?.count ?? 0), args = (unit.args ??= { id: newId("buffer"), said: "" }), said = [vertices, first, words[8]].join(" ");
      if (args.said !== said) { if (args.said === "") desk.engine.draw_buffer(args.id, 32, USAGE); args.said = said; desk.engine.draw_write(args.id, 0, new Uint8Array(new Uint32Array(words[8] ? [vertices, 0, first, 0, 0] : [vertices, 0, 0, 0, 0]).buffer)); }
      unit.fed = [b.id, 4 * k, args.id]; words[5] = 3; words[6] = args.id;
    } else if (typeof n === "string") {
      const field = buffers.has(n) ? null : fieldOf(n);
      if (field) { words[5] = made.isPacked ? 4 : 2; words[6] = field.prop.id; words[7] = field.offset | (field.isFloat ? 1 << 16 : 0); }
      else { const many = countOf(made, n, part.path); if (many < 0) throw new Error("instances: '" + n + "' is no buffer and no property's field"); if (many === 0) return null; if (made.isPacked) words[4] *= many; else { words[5] = 1; words[6] = many; } }
    } else { n = Math.max(0, Math.floor(+n || 0)); if (n === 0) return null; if (made.isPacked) words[4] *= n; else { words[5] = 1; words[6] = n; } }
  }
  return words;
}
const counters = new Map();
export function counterOf(buffer, gen, round) {
  let one = counters.get(buffer + " " + round);
  if (!one || one.gen !== gen) {
    const program = makeProgram("bind 1 0 4 read\nbind 1 1 4 write\ncompute compute_", "@group(1) @binding(0) var<storage, read> from_: array<u32>;\n@group(1) @binding(1) var<storage, read_write> to_: array<u32>;\n@compute @workgroup_size(1) fn compute_() { let n = (from_[0] + " + (round - 1) + "u) / " + round + "u; to_[0] = min(n, 65535u); to_[1] = select((n + 65534u) / 65535u, 0u, n == 0u); to_[2] = 1u; }", "the drawing part's own count"); program.generic = true;
    one = { program, gen, args: one?.args ?? newId("buffer"), group: one?.group ?? newId("group"), isLaid: false }; desk.engine.draw_buffer(one.args, 16, USAGE); counters.set(buffer + " " + round, one);
  }
  if (!one.program.isReady) return null; if (!one.isLaid) { one.isLaid = true; makeGroup(one.group, one.program, [bufferRow(0, buffer), bufferRow(1, one.args)]); } return one;
}
export const hasLiveCount = (e) => typeof e.instances === "function" || typeof e.vertexCount === "function" || typeof e.instances === "string" || (Array.isArray(e.indexBuffer) && typeof e.indexBuffer[1] === "function");
export { isBackdrop, isFiltered };
