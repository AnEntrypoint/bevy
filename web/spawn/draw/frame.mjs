import { newId, desk, detailOf, dropId, tell, Budget, numberOf, isView } from "./desk.mjs";
import { buffers, bufferOf, settleBuffers, settleListed, sentAt, remakeBuffers } from "./buffers.mjs";
import { textures, textureOf, ownTexture, settleTextures, addTextures, dropLoose, buildMips, blit, widen, fitTiles, heightAsked, pendingPictures, isComing, comings, orderComings, pressTextures, remakeTextures } from "./textures.mjs";
import { drawPass, drawList, drawCorners, wipe, makeGroup, settlePrograms, sweepPrograms, pendingPrograms, isStuck, shelve } from "./programs.mjs";
import { Unit, units, work, isTold, settleUnit, unitKey, isCalm, entryOf, hasLiveCount, counterOf, formatsNow, depthOf, isBackdrop } from "./units.mjs";
import { parts, settleMeshes, afterSee, partsOf, relieve } from "./meshes.mjs";
import { settleShort } from "./short.mjs";
import { isBehind, scaler, scaleBudget, LONGEST_HOLD } from "./pace.mjs";
import { settleModels } from "./models.mjs";
import { View, FIXED, words, sendCameras, cameraWords, readThing, askView, glassView, eyeRect } from "./cameras.mjs";
import * as memory from "../core/memory.mjs";
import * as world from "../core/world.mjs";
import * as players from "../net/players.mjs";
import { canvas, glass, picks } from "../device/device.mjs";
import { own, RENDER_SCALES } from "../device/me.mjs";

const SLOTS = 512, SLOT_WORDS = 64, MOST_EYES = 4, FIRST_WAIT_MS = 20000, CLEAR = [0, 0, 0, 0];
const slotBytes = new ArrayBuffer(SLOTS * SLOT_WORDS * 4), slotU = new Uint32Array(slotBytes), slotF = new Float32Array(slotBytes), slotAll = new Uint8Array(slotBytes);
let slotsUsed = 0, camerasUsed = new Set(), written = new Set(), me = -1, partsSeen = "", passOrder = [], orderKey = "", begunAt = 0, laidWas = 0, pickState = null;
const states = new Map();

const REST = "lib/frame/rest.js", REST_SHADER = `
struct Lit { color: vec3f, at: vec3f, normal: vec3f }
fn lit(s: Lit) -> vec4f { return vec4f(s.color, 1.0); }
fn fragment(c: VertexOutput) -> vec4f { return vec4f(tint(c.thing), 1.0); }
fn overlay(c: VertexOutput) -> vec4f { return vec4f(tint(c.thing), 1.0); }
fn restShown_(p: Pixel) -> vec4f { let c = textureLoad(restScene_, vec2i(p.px), 0); return vec4f(glassColor_(displayColor(c.rgb + clearColor * saturate(1.0 - c.a))), 1.0); }`;

function fallback() {
  const { registry } = desk, own = registry.passes.filter((p) => p.file !== REST), has = (name) => own.some((p) => p.targets.includes(name)), needs = (has("surface") ? 0 : 1) + (has("display") ? 0 : 2);
  if ((states.rest ?? 0) === needs) return; states.rest = needs; registry.drop(REST); if (needs === 0) return;
  registry.add(REST, {
    textures: needs & 1 ? { restScene_: { format: "rgba16float", size: 1 }, restDepth_: { format: "depth32float", size: 1 } } : {}, shader: needs & 1 ? REST_SHADER : "fn overlay(c: VertexOutput) -> vec4f { return vec4f(tint(c.thing), 1.0); }",
    passes: [...(needs & 1 ? [{ label: "things", shader: "fragment", target: ["restScene_", "restDepth_"] }, { label: "things shown", shader: "restShown_", target: "surface", encoded: true }] : []), ...(needs & 2 ? [{ label: "things of the glass", shader: "overlay", target: "display" }] : [])],
  });
}

function stateOf(p) {
  let s = states.get(p.pass); if (!s) states.set(p.pass, (s = { units: new Map(), table: 0, tableKey: "", one: null, views: [], was: undefined, ran: false, lists: null }));
  s.p = p; return s;
}
function forgetPasses() { const now = new Set(desk.registry.passes.map((p) => p.pass)); for (const [pass, s] of states) if (typeof pass === "object" && !now.has(pass)) { for (const u of s.units.values()) u.drop(); s.one?.drop(); states.delete(pass); } }

function order() {
  const { registry } = desk, key = registry.version + " " + desk.stirred; if (key === orderKey) return; orderKey = key;
  const rank = (p) => (p.targets.includes("display") ? 2 : p.targets.includes("surface") ? 1 : 0), all = registry.passes.slice().sort((a, b) => rank(a) - rank(b)), writers = new Map(), reads = new Map();
  for (const p of all) {
    const s = states.get(p.pass), taken = new Set(), made = [s?.one, ...(s?.units.values() ?? [])].map((u) => u?.now).filter(Boolean);
    for (const m of made) { for (const name of m.reads) taken.add(name); for (const name of m.writes) lay(writers, name, p); } for (const name of p.targets) lay(writers, name, p);
    if (p.pass.surfaces === true) { try { const from = registry.storedBy(p); for (const name of from.pass.targets) taken.add(name); } catch { taken.clear(); } }
    reads.set(p, taken);
  }
  const out = [], done = new Set(), open = new Set();
  const isHeld = (w) => { for (const o of open) if (o.file === w.file && o.at < w.at && rank(o) <= rank(w)) return true; return false; };
  const visit = (p) => { if (done.has(p) || open.has(p)) return; open.add(p); for (const q of registry.files.get(p.file)?.own ?? all.filter((q) => q.file === p.file)) if (q.at < p.at && rank(q) <= rank(p)) visit(q); for (const name of reads.get(p)) for (const w of writers.get(name) ?? []) if (w !== p && w.file !== p.file && rank(w) <= rank(p) && !isHeld(w)) visit(w); open.delete(p); if (!done.has(p)) { done.add(p); out.push(p); } };
  for (const p of all) visit(p); passOrder = out;
}
const lay = (map, name, p) => { let set = map.get(name); if (!set) map.set(name, (set = new Set())); set.add(p); };

function flush() {
  if (slotsUsed > 0) desk.engine.draw_write(3, 0, slotAll.subarray(0, slotsUsed * SLOT_WORDS * 4));
  sendCameras(); const draws = desk.engine.draw_submit(); slotsUsed = 0; camerasUsed.clear(); return draws;
}

function slot(p, { count = 0, layer = 0, turn = 0, tiles = 0, words: held = 0 } = {}) {
  if (slotsUsed === SLOTS) flush();
  const at = slotsUsed++, o = at * SLOT_WORDS, detail = detailOf(p.file);
  slotU[o] = count; slotU[o + 1] = layer; slotU[o + 2] = turn; slotF[o + 3] = me; slotF[o + 4] = desk.dt; slotF[o + 5] = detail; slotF[o + 6] = desk.benchmark === desk.benchmark ? desk.benchmark : 0; slotU[o + 7] = held; slotF[o + 8] = desk.clear[0]; slotF[o + 9] = desk.clear[1]; slotF[o + 10] = desk.clear[2]; slotU[o + 11] = tiles; return at;
}

const kept = new Uint32Array(128);
function camera(at, view, more) {
  if (view.clip && !desk.registry.clips) { desk.registry.clips = true; desk.registry.version++; }
  const now = cameraWords(at); kept.set(now); words(at, view, { bare: desk.bare ? 1 : 0, ...more });
  if (camerasUsed.has(at) && now.some((v, i) => v !== kept[i])) { const next = now.slice(); now.set(kept); flush(); now.set(next); words(at, view, { bare: desk.bare ? 1 : 0, ...more }); }
  camerasUsed.add(at); return at;
}

function sizes() {
  const css = [Math.max(1, canvas.width || glass.element?.clientWidth || 1), Math.max(1, canvas.height || glass.element?.clientHeight || 1)], dense = Math.min(globalThis.devicePixelRatio || 1, 3), most = desk.limits.maxTextureDimension2D ?? 8192;
  desk.screenWide = Math.min(most, Math.round(css[0] * dense)); desk.screenHigh = Math.min(most, Math.round(css[1] * dense)); desk.density = dense; return css;
}

function findEyes() {
  const prop = memory.byName.get("camera"), own = [], mine = [], open = []; if (!prop) return [];
  memory.eachRow(prop, (row) => { const thing = memory.thingAt(row); if (!thing) return; if (world.groupOf(thing) === 0) own.push(thing); else if (players.me && thing.player === players.me) mine.push(thing); else if (!thing.player) open.push(thing); });
  return (own.length ? own : mine.length ? mine : open.slice(0, 1)).slice(0, MOST_EYES);
}

const mains = Array.from({ length: MOST_EYES }, () => new View()), overGlass = new View(), looked = [];
export const live = { main: mains[0], mainCamera: null, cameras: [], covered: false, kept: 0, skipped: 0, held: 0 };

function lookOut(n, thing, css, rect) {
  const view = mains[n], size = heightAsked(), wide = desk.screenWide * rect[2], high = desk.screenHigh * rect[3];
  if (size === null) { const scale = Math.min(own.renderScale, autoScale); desk.wide = Math.max(1, Math.round(wide * scale)); desk.high = Math.max(1, Math.round(high * scale)); desk.squares = false; desk.isScaled = scale < 1; }
  else { desk.isScaled = false; const [w, h] = size; desk.high = Math.max(1, Math.round(h)); desk.wide = Math.max(1, Math.round(w > 0 ? w : (h * wide) / high)); desk.squares = true; }
  desk.glassWide = css[0] * rect[2]; desk.glassHigh = css[1] * rect[3];
  if (thing) readThing(view, thing); else view.isShut = true;
  view.resolution = { x: desk.wide, y: desk.high }; if (view.isShut) { view.fov = view.fov > 0 ? view.fov : 1; view.at.space = 1; }
  const shut = view.isShut; view.isShut = false; view.settle(); view.isShut ||= shut; return view;
}

function follow() {
  const out = new Float64Array(7), place = (thing) => (world.worldPosition(thing, out) ? [out[0], out[1], out[2], out[3]] : null);
  const own = memory.byName.get("player"), bodies = [];
  if (own && players.me) memory.eachRow(own, (row) => { const thing = memory.thingAt(row); if (thing && thing.player === players.me && thing.at) { const at = place(thing); if (at) bodies.push(at); } });
  return { camera: live.mainCamera ? place(live.mainCamera) : null, bodies, eyes: findEyes().length };
}
globalThis.__spawnFollow = follow;

function hasNoCamera(asked) {
  if (asked === undefined || typeof asked === "function" || typeof asked === "string") return false;
  const things = Array.isArray(asked) ? asked[0] : asked;
  return typeof things?.[Symbol.iterator] === "function" && things[Symbol.iterator]().next().done === true;
}

let held = new Map();
const WARMING = 0, READY = 1, STUCK = 2, refused = new Set();
const warming = new Map(), chosen = (p) => held.get(p) ?? wants(p);
function settleChoice(budget) {
  const wanted = new Map(desk.registry.passes.map((p) => [p, wants(p)]));
  const isSwitch = glass.drawn && [...wanted].some(([p, is]) => held.has(p) && held.get(p) !== is);
  if (isSwitch) {
    const asked = [...wanted].filter(([, is]) => is).map(([p]) => p.label).join();
    if (refused.has(asked)) return;
    const warmth = isWarm(wanted, budget);
    if (warmth === STUCK) { refused.add(asked); shelve([...warming.values()].flatMap((unit) => [unit.now?.program, unit.next?.program].filter(Boolean))); stopWarming(); }
    if (warmth !== READY) return;
  }
  held = wanted;
  stopWarming();
}
function stopWarming() {
  for (const unit of warming.values()) unit.drop();
  warming.clear();
}
const isSubbed = (part) => part.model !== null && !desk.registry.world.files.get(part.path)?.items.has("fragment") && !part.isLoose || part.isLoose;
function isWarm(wanted, budget) {
  const storing = storedBy((p) => wanted.get(p));
  let isReady = true, hasStuck = false;
  const warm = (p, part, look, each, name) => {
    let unit = warming.get(p.label + " " + name);
    if (!unit) { warming.set(p.label + " " + name, (unit = new Unit(p, part, look, each, false))); unit.isWarm = true; }
    settleUnit(unit, budget);
    const program = (unit.next ?? unit.now)?.program;
    if (program && isStuck(program)) hasStuck = true;
    if (!(unit.now?.program.isReady && unit.next === null) && !unit.isLost && unit.fault === null) isReady = false;
  };
  for (const [p, is] of wanted) {
    if (!is) continue;
    const s = states.get(p.pass);
    try {
      if (desk.registry.kindOf(p) !== "draw") { if (!s?.one) warm(p, null, null, false, ""); continue; }
      for (const part of parts.values()) {
        if (s?.units.has(part.path) || !isDrawnBy(p, part, storing)) continue;
        const subbed = isSubbed(part);
        if (!subbed) warm(p, part, null, false, part.path);
        for (const [k, sub] of part.subs) warm(p, part, sub.look, false, part.path + "|" + k);
        if (!subbed && (part.isCopied || part.isLoose) && part.e.instances === undefined) warm(p, part, null, true, part.path + "|each");
      }
    } catch { continue; }
  }
  return hasStuck ? STUCK : isReady ? READY : WARMING;
}

function wants(p) {
  const { pass } = p, { benchmark } = desk;
  if (pass.quicker !== undefined && benchmark > numberOf(pass.quicker, detailOf(p.file))) return false;
  if (pass.slower !== undefined && !(benchmark > numberOf(pass.slower, detailOf(p.file)))) return false;
  if (pass.hdr === true) return false;
  if (pass.antialias === true && !canvas.antialias) return false;
  if (canvas.antialias && pass.antialias === undefined && desk.registry.passes.some((q) => q !== p && q.pass.antialias === true && q.file === p.file && q.targets.join() === p.targets.join())) return false;
  return true;
}
function storedBy(isChosen) {
  const out = new Set(); for (const p of desk.registry.passes) if (p.pass.surfaces === true && desk.registry.kindOf(p) !== "compute" && isChosen(p)) { try { out.add(desk.registry.storedBy(p).pass); } catch (error) { tell(error, p.file); } } return out;
}
function stores() {
  const out = storedBy(chosen); drawnKey = unitKey() + " " + partsSeen + " " + [...out].map((q) => q.label).join(); return out;
}
let drawnKey = "";
function rests(p) {
  const names = p.pass.awake; if (names === undefined || (p.cameras && stateOf(p).firstCamera !== p.cameras.first)) return false;
  for (const name of Array.isArray(names) ? names : [names]) { if (textures.has(name)) return false; const b = buffers.get(name); if (!b) return false; bufferOf(name); if (!b.array || gpuWrites.has(name) || b.array.some((v) => v !== 0)) return false; }
  return true;
}
const gpuWrites = new Set(); let gpuWritesKey = "";
function noteWrites() { if (gpuWritesKey === orderKey) return; gpuWritesKey = orderKey; gpuWrites.clear(); for (const u of units) { for (const name of u.now?.writes ?? []) gpuWrites.add(name); if (u.p.kind === "compute") for (const name of u.p.targets) gpuWrites.add(name); } }

function isDrawnBy(p, part, storing) {
  const how = desk.registry.drawsIn(part.source, p); if (how === null || desk.registry.leavesNothing(part.source, p)) return false; const { pass } = p, canStore = p.entry === "fragment" && desk.registry.storable(part.source);
  if (typeof pass.surfaces === "number") return canStore;
  if (pass.plainer === "over") return !canStore; if (pass.plainer === true || pass.plainer === "lit") return canStore;
  if (canStore && storing.size > 0 && p.entry === "fragment") for (const q of storing) if (depthOf(q) !== null && depthOf(q) === depthOf(p)) return false;
  return true;
}

const PAINTS_ONCE = new URLSearchParams(globalThis.location?.search ?? "").get("once") === "1";
const isStandIn = (pass) => pass.plainer === true || pass.plainer === "lit";
const paintsOver = (q, p) => q.entry === "fragment" && q.pass.plainer === undefined && q.pass.surfaces === undefined && q.pass.times === undefined && q.pass.moving === undefined && q.pass.camera === p.pass.camera && depthOf(q) === depthOf(p) && q.targets.join() === p.targets.join();
function unpaintedSolids(p, s) {
  if (!PAINTS_ONCE || !isStandIn(p.pass) || depthOf(p) === null) return s.solids;
  const painted = new Set();
  for (const q of passOrder.slice(passOrder.indexOf(p) + 1)) {
    const t = states.get(q.pass); if (!t?.isReady || !chosen(q) || !paintsOver(q, p)) continue;
    const unready = new Set(); for (const e of t.entries) if (!e.unit.isReady || (e.alone && !e.alone.isReady)) unready.add(e.part.id);
    for (const id of t.solids) if (!unready.has(id)) painted.add(id);
  }
  return painted.size === 0 ? s.solids : s.solids.filter((id) => !painted.has(id));
}

function drawingOf(p, storing, budget) {
  const s = stateOf(p);
  if (s.listKey !== drawnKey) {
    s.listKey = drawnKey; s.solids = []; s.overs = []; s.backs = []; s.entries = []; s.tableKey = ""; s.calmAt = "";
    const isOver = p.entry === "overlay", colours = p.targets.length > (depthOf(p) ? 1 : 0), used = new Set();
    for (const part of parts.values()) {
      let takes; try { takes = isDrawnBy(p, part, storing); } catch (error) { tell(error, part.path); continue; } if (!takes) continue;
      const subbed = isSubbed(part);
      const add = (id, look, name) => { used.add(name); let u = s.units.get(name); if (!u) s.units.set(name, (u = new Unit(p, part, look, false, false))); u.look = look; const each = part.isCopied || part.isLoose ? name + "|each" : null; let alone = null; if (each && part.e.instances === undefined) { used.add(each); alone = s.units.get(each); if (!alone) s.units.set(each, (alone = new Unit(p, part, look, true, false))); alone.look = look; } s.entries.push({ id, unit: u, alone, part }); };
      if (!subbed) add(part.id, null, part.path); for (const [k, sub] of part.subs) add(sub.id, sub.look, part.path + "|" + k);
      const blend = { ...(part.e.pipeline ?? {}), ...(p.pass.pipeline ?? {}) };
      if (isOver) s.overs.push(part.id); else if (isBackdrop(blend)) { if (colours || blend.stencilFront || blend.stencilBack) s.backs.push(part.id); } else { if (!part.blend) s.solids.push(part.id); if (colours && (part.blend || part.mixes)) s.overs.push(part.id); }
    }
    for (const [name, u] of s.units) if (!used.has(name)) { u.drop(); s.units.delete(name); }
    s.solids = new Uint32Array(s.solids); s.overs = new Uint32Array(s.overs); s.backs = new Uint32Array(s.backs); s.live = s.entries.filter((e) => hasLiveCount(e.part.e));
  }
  if (s.calmAt === unitKey() && s.calmGen === desk.gen) for (const [pipeline, is] of s.runs) running.set(pipeline, is && running.get(pipeline) !== false);
  else {
    const { gen } = desk; let isWhole = true, isQuiet = true; s.isReady = s.entries.length === 0; s.runs = [];
    for (const e of s.entries) {
      const is = settleUnit(e.unit, budget); if (e.alone) settleUnit(e.alone, budget); if (is) s.isReady = true; if (!e.unit.isDone) isWhole = false;
      const isLost = !is && e.unit.isLost && e.unit.now === null, pipeline = e.part.e.pipeline; if (is) e.part.isReady = true; else if (isLost) e.part.isLost = true; if (pipeline && !isLost) { s.runs.push([pipeline, is]); running.set(pipeline, is && running.get(pipeline) !== false); }
      if (!isCalm(e.unit) || (e.alone && !isCalm(e.alone))) isQuiet = false;
    }
    s.isWhole = isWhole; s.calmGen = gen; s.calmAt = isQuiet && gen === desk.gen ? unitKey() : "";
  }
  layTable(s); return s;
}
const isSameRow = (a, b) => { if (!a || !b) return a === b; for (let k = 0; k < b.length; k++) if (a[k] !== b[k]) return false; return true; };
function layTable(s) {
  const key = desk.stirred + " " + desk.gen + " " + desk.detail, isAll = s.tableKey !== key; if (!isAll && s.live.length === 0) return;
  let isNews = isAll; s.tableKey = key;
  for (const e of isAll ? s.entries : s.live) {
    let row = null; e.unit.fed = null; if (e.unit.isReady) try { row = entryOf(e.unit, e.alone, e.id) ?? null; } catch (error) { tell(error, e.part.path); }
    const turns = e.unit.turns + (e.alone?.turns ?? 0); if (e.turns === turns && isSameRow(e.row, row)) continue;
    e.row = row; e.turns = turns; isNews = true; if (hasLiveCount(e.part.e)) (s.stirredAt ??= new Map()).set(e.id, desk.frame); else s.restVersion = (s.restVersion ?? 0) + 1;
  }
  s.fed = []; for (const e of s.entries) if (e.unit.fed) s.fed.push(e.unit.fed); if (!isNews) return;
  s.table ||= nextTable++; const rows = []; for (const e of s.entries) if (e.row) rows.push(...e.row); desk.engine.draw_table(s.table, new Uint32Array(rows));
}
let nextTable = 1;

function singleOf(p, budget) {
  const s = stateOf(p); s.one ??= new Unit(p, null, null, false, false); s.one.p = p; s.isReady = settleUnit(s.one, budget); s.isWhole = s.one.isDone; return s;
}

function targetsOf(p, screen) {
  const out = { colours: [], depth: null, w: desk.wide, h: desk.high, first: null };
  const depth = depthOf(p);
  for (const name of p.targets) { const t = name === "surface" ? screen.surface : name === "display" ? screen.display : textureOf(name); if (!t) continue; if (name === depth) out.depth = t; else out.colours.push(t); out.first ??= t; }
  if (out.first) { out.w = out.first.w; out.h = out.first.h; } return out;
}

const layered = (t) => t && (t.solid || t.said.dimension === "2d-array" || t.d > 1);
function viewsOf(p, s, main, into) {
  const asked = p.pass.camera, file = desk.registry.files.get(p.file), list = [], isTiled = Array.isArray(asked) && into.first.said?.tiled === true, room = isTiled ? into.first.tile : [into.w, into.h], where = p.file + ": the camera of '" + p.label + "'", fnOf = (f) => { const fn = typeof f === "string" ? file?.exports[f] : f; if (typeof fn !== "function") throw new Error(where + ": no function '" + f + "'"); return fn; };
  const at = (i) => (s.views[i] ??= new View());
  if (typeof asked === "function" || typeof asked === "string") list.push(askView(at(0), main, fnOf(asked), null, room, where));
  else {
    const [things, fn] = Array.isArray(asked) ? asked : [asked, null], most = Array.isArray(asked) || layered(into.first) ? Math.max(p.cameras?.layers ?? 1, layered(into.first) ? into.first.d : 1) : 1; let i = 0;
    for (const thing of things) { if (i >= most) { if (into.first && layered(into.first)) tell(new Error("the pass has room for " + most + " cameras and more things ask"), where); else if (widenRange(p, [...things].length)) { desk.registry.measured = false; desk.registry.version++; } break; } const view = at(i); if (fn) askView(view, main, fnOf(fn), thing, room, where); else { readThing(view, thing); view.resolution = { x: room[0], y: room[1] }; view.settle(); } list.push(view); i++; }
  }
  const slots = [], isLayered = layered(into.first); let packed = null;
  const cutOf = (view) => { const [pw, ph] = view.pixels, sc = view.scissor ?? null; return sc ? [Math.round(sc[0] * pw), Math.round(sc[1] * ph), Math.max(1, Math.round(sc[2] * pw)), Math.max(1, Math.round(sc[3] * ph))] : [0, 0, pw, ph]; };
  if (isTiled) { packed = fitTiles(list.map((view) => ({ isShut: view.isShut, cut: cutOf(view) })), desk.limits.maxTextureDimension2D); for (const t of [...into.colours, into.depth]) if (t?.said?.tiled) widen(t, packed.w, packed.h); into.w = into.first.w; into.h = into.first.h; }
  list.forEach((view, i) => {
    const sc = view.scissor ?? null, cut = packed ? packed.cuts[i] : cutOf(view), [left, top] = packed ? packed.at[i] : [0, 0];
    if (packed && packed.k < 1) view.pixels = view.pixels.map((n) => Math.max(1, Math.floor(n * packed.k)));
    const [pw, ph] = view.pixels;
    if (sc) view.scissor = [cut[0] / pw, cut[1] / ph, cut[2] / pw, cut[3] / ph];
    const fits = left + cut[2] <= into.w && top + cut[3] <= into.h; if (!fits && !view.isShut) tell(new Error("its " + (i + 1) + " views do not fit in " + into.w + " x " + into.h), where);
    slots.push({ view, layer: isLayered ? i : 0, box: [left - cut[0], top - cut[1], pw, ph], cut: [left, top, cut[2], cut[3]], isShut: view.isShut || !fits, at: (p.cameras?.first ?? FIXED.first) + i });
  });
  return slots;
}

function plan(p, main, eye, screen, storing, budget) {
  const { registry } = desk, { pass } = p, s = stateOf(p); s.ran = false; let kind;
  try { kind = registry.kindOf(p); s.unsaid = null; } catch (error) { if (error.isUnsaid && !isTold((s.unsaid ??= { error, at: desk.frame, since: performance.now() }))) return null; if (s.fault !== registry.version) { s.fault = registry.version; tell(s.unsaid?.error ?? error, p.file); } return null; }
  if (!chosen(p)) return say(p, false);
  if (typeof pass.surfaces === "number" && !storing.has(p)) return say(p, false);
  const isDisplay = p.targets.includes("display");
  if (isDisplay ? eye !== null : eye === null) return null;
  if (eye > 0 && (kind === "compute" || pass.camera !== undefined) && !(s.one?.now?.usesCamera && pass.mainCamera)) return null;
  if (live.covered && glass.drawn && kind !== "compute" && !isDisplay && pass.camera === undefined) return say(p, false);
  if (kind === "draw" && hasNoCamera(pass.camera)) return say(p, false);
  const its = kind === "draw" ? drawingOf(p, storing, budget) : singleOf(p, budget); if (kind !== "draw" && !its.isReady) { if (kind === "compute") foretell(p, its.one); return say(p, false); }
  if (kind === "compute" && making.size > 0 && pass.ran !== true && (making.has(p.file) || its.one.now.rows.some((row) => making.has(row.buffer)))) { foretell(p, its.one); return say(p, false); }
  if (its.isReady && lacks(p, its, kind)) { if (kind === "compute") foretell(p, its.one); return say(p, false); }
  const turns = its.isReady ? Math.max(0, Math.floor(numberOf(pass.times ?? 1, detailOf(p.file)) || 0)) : 1;
  if (turns === 0 || rests(p)) { return say(p, false); }
  const step = { p, s: its, kind, turns, into: null, views: null, count: 0, lists: null, keys: null, held: null };
  if (kind === "compute") {
    let n = pass.count; if (typeof n === "function") { n = n(detailOf(p.file), s.was); s.was = n; } if (typeof n === "boolean") n = +n;
    if (n === undefined) { const name = p.targets[0], t = textures.has(name) ? textureOf(name) : null; if (t) n = t.w * t.h * t.d; else if (buffers.has(name)) { const b = bufferOf(name), row = its.one.now?.rows.find((r) => r.buffer === name); n = row ? Math.floor(b.size / strideOf(row, p.file)) : 0; if (b.array) n = Math.min(n, Math.floor(b.array.byteLength / Math.max(1, row ? strideOf(row, p.file) : 1))); } else n = 1; }
    if (typeof n === "string") { const b = bufferOf(n); if (!b) { tell(new Error("count: no file says the buffer " + n), p.file); return say(p, false); } if (b.array && !gpuWrites.has(n)) n = b.array[0]; else step.from = b; }
    if (!step.from) { step.count = Math.max(0, Math.floor(+n || 0)); if (step.count === 0) return say(p, false); }
  } else {
    step.into = targetsOf(p, screen); if (!step.into.first) return say(p, false);
    if (pass.camera !== undefined) { try { step.views = viewsOf(p, s, main, step.into); } catch (error) { tell(error, p.file); return say(p, false); } if (step.views.length === 0) return say(p, false); if (p.entry === "fragment" && step.into.colours.length > 0) for (const v of step.views) if (!v.isShut) looked.push(v.view); }
    if (kind === "draw") {
      const isShade = step.views !== null && step.into.colours.length === 0 && step.into.depth !== null, isAlone = step.views !== null && turns === 1 && its.overs.length === 0 && its.backs.length === 0;
      if (isShade) for (const { view, isShut } of step.views) if (!isShut && !isSeenFrom(view, main)) { view.see[7] /= SHADE_TEXELS; view.see[8] += 4; }
      if (pass.moving === false && isAlone) { step.keys = []; step.rests = []; step.parts = []; step.held = []; settleRest(its); }
      const isEmptied = pass.moving === true && isAlone && isShade; if (isEmptied) step.keys = [];
      const mayHold = step.held && isShade && new Set(step.views.map((v) => v.layer)).size === step.views.length, finest = mayHold ? step.views.reduce((most, v) => (v.isShut || v.view.fov !== 0 ? most : Math.max(most, v.view.scale)), 0) : 0;
      const see = (view, nth, layer) => {
        const moving = pass.moving === undefined ? -1 : pass.moving ? 1 : 0, { engine } = desk, lists = []; if (view.isShut) return lists;
        const isKept = step.held !== null, one = (ids, sorted, phase) => { if (ids.length === 0) return; const begin = drawsBegun, count = (view.see[9] = moving, engine.draw_see(view.see, ids, sorted, phase)); drawsBegun += count; if (count > 0) lists.push([begin, count]); if (isKept) said += " " + engine.draw_said(); return count; };
        let said = "";
        if (p.entry === "overlay") one(its.overs, true, -1); else if (isKept) {
          one(its.resting, false, 0); const rests = lists.length, key = restingKey(view, its, said), laid = its.laid?.get(layer), { depth } = step.into;
          const isHeld = mayHold && (desk.frame + nth) % turnsOf(view, finest) !== 0 && laid?.key === key && laid.gen === depth.gen && keeps.get(depth.id + ":" + layer) === laid.kept;
          const stirs = !isHeld && one(its.restless, false, 0) > 0; step.held.push(isHeld); step.keys.push(stirs || isHeld ? null : key); step.rests.push(key); step.parts.push([lists.slice(rests), lists.slice(0, rests)]);
        } else { one(its.backs, false, -1); one(unpaintedSolids(p, its), false, 0); one(its.overs, true, 1); if (isEmptied) step.keys.push(lists.length === 0 ? "nothing" : null); } return lists;
      };
      step.lists = step.views ? step.views.map((v, i) => (v.isShut ? (step.keys?.push(null), step.held?.push(false), step.rests?.push(null), step.parts?.push([[], []]), []) : see(v.view, i, v.layer))) : [see(p.entry === "overlay" ? overGlass : main, 0, 0)];
    }
  }
  if (its.isReady && pass.moving !== false) { for (const name of p.targets) wroteAt.set(name, desk.frame); for (const name of its.one?.now?.writes ?? []) wroteAt.set(name, desk.frame); for (const e of its.entries ?? []) for (const name of e.unit.now?.writes ?? []) wroteAt.set(name, desk.frame); }
  say(p, its.isReady); return its.isReady ? step : null;
}
function lacks(p, its, kind) {
  if (p.pass.spared === true || (kind !== "compute" && typeof p.pass.times !== "function")) return false;
  const misses = (unit, isWhole) => unit?.now?.reads.some((name) => isComing(name, isWhole)) === true; return kind === "draw" ? its.entries.some((e) => misses(e.unit, false)) : misses(its.one, true);
}
const making = new Set();
function foretell(p, unit) { if (p.pass.spared === true) return; const made = unit?.next ?? unit?.now; if (made) { for (const row of made.rows) if (row.access === "read_write") making.add(row.buffer); } else if (!unit?.isLost) making.add(p.file); }
const wroteAt = new Map(), keeps = new Map();
const wiping = new Map();
function wiped(into) {
  const program = wipe(into.colours.map((t) => t.format), into.depth.format); let group = wiping.get(program); if (!group) { group = newId("group"); makeGroup(group, program, []); wiping.set(program, group); } return drawCorners(program, group);
}
const SHADE_TEXELS = 3, RAREST = 8;
const isSeenFrom = (view, main) => view.at.space === main.at.space && view.at.x === main.at.x && view.at.y === main.at.y && view.at.z === main.at.z && view.forward.every((v, k) => v === main.forward[k]);
const turnsOf = (view, finest) => (view.fov === 0 ? Math.min(RAREST, 2 ** (1 + Math.round(Math.log2(finest / view.scale)))) : 1);
let sameInputs = true, inputAt = 0;
function noteInput(inputs, value) { if (inputs[inputAt] !== value) { sameInputs = false; inputs[inputAt] = value; } inputAt++; }
function noteInputs(inputs, list) { for (let k = 0; k < list.length; k++) noteInput(inputs, list[k]); }
function restingKey(view, its, said) {
  const had = (view.resting ??= { inputs: [], key: "" }), { inputs } = had; sameInputs = true; inputAt = 0;
  noteInput(inputs, its.restVersion); noteInput(inputs, desk.detail); noteInput(inputs, view.see.length); noteInputs(inputs, view.see); noteInput(inputs, view.wide); noteInput(inputs, view.tall); noteInput(inputs, view.deep); noteInputs(inputs, view.right); noteInputs(inputs, view.up); noteInput(inputs, said); noteInput(inputs, its.restKey);
  if (!sameInputs || inputs.length !== inputAt) { inputs.length = inputAt; had.key = [its.restVersion, desk.detail, view.see.join(), view.wide, view.tall, view.deep, view.right.join(), view.up.join(), said, its.restKey].join(" "); }
  return had.key;
}
function twinOf(step, spots) {
  const { into, parts, p } = step, deep = into.depth; if (!parts || into.colours.length > 0 || !deep || deep.mips > 1 || !(parts.some(([moves]) => moves.length > 0) || step.held.some(Boolean))) return null;
  const layers = new Set(spots.map((spot) => spot.layer)); if (layers.size < deep.d) return null; for (const layer of layers) if (written.has(deep.id + ":" + layer)) return null;
  return ownTexture("what rests in " + p.file + " " + p.at + " " + deep.name, deep.w, deep.h, deep.d, deep.format);
}
function keepsOf(step, spots, into = step.into, keys = step.keys) {
  const targets = [...into.colours, into.depth], gens = targets.map((t) => t.id + "." + t.gen).join(), now = (step.kept = new Map()), same = new Set(); let whole = !wipe(into.colours.map((t) => t.format), into.depth.format).isReady;
  spots.forEach((spot, i) => { let one = now.get(spot.layer); if (!one) now.set(spot.layer, (one = new Map())); if (!spot.isShut && keys[i]) one.set(spot.cut.join(), keys[i] + " " + gens); });
  for (const [layer, one] of now) { const had = keeps.get(targets[0].id + ":" + layer); if (!had || targets.some((t) => written.has(t.id + ":" + layer) || keeps.get(t.id + ":" + layer) !== had)) { whole = true; break; } spots.forEach((spot, i) => { const cut = spot.cut.join(); if (spot.layer === layer && !spot.isShut && one.has(cut) && one.get(cut) === had.get(cut)) same.add(i); }); }
  if (whole) return null; for (const layer of now.keys()) for (const t of targets) written.add(t.id + ":" + layer); return same;
}
const QUIET = 180;
function settleRest(s) {
  const since = s.keptAt ?? 0, ids = new Set(); s.keptAt = desk.frame;
  for (const e of s.entries) for (const unit of [e.unit, e.alone]) { const made = unit?.now; if (!made) continue; if (unit.fed || made.isClocked || made.reads.some((name) => Math.max(sentAt(name), textures.get(name)?.sent ?? 0, wroteAt.get(name) ?? 0) >= since)) (s.stirredAt ??= new Map()).set(e.id, desk.frame); if (desk.frame - (s.stirredAt?.get(e.id) ?? -Infinity) < QUIET) ids.add(e.id); }
  const key = [...ids].join(); if (s.restKey === key && s.restOf === s.solids) return; s.restKey = key; s.restOf = s.solids; s.restless = s.solids.filter((id) => ids.has(id)); s.resting = s.solids.filter((id) => !ids.has(id));
}
let drawsBegun = 0;
const strideOf = (row, file) => { const size = desk.registry.rowSize(row.type, file); return Math.max(4, size[2] ?? size[0]); };
const running = new Map();
function marks(object, ran) { if (object.ran !== ran && Object.isExtensible(object)) object.ran = ran; }
function say(p, ran) { stateOf(p).ran = ran; if (ran) marks(p.pass, true); return null; }

function feed(made) { for (const [from, to] of made.copies) desk.engine.draw_copy(false, from, to); for (const [from, to] of made.olds) desk.engine.draw_copy(true, from, to); }
const first = (t, layer) => { const key = t.id + ":" + layer; keeps.delete(key); if (written.has(key)) return false; written.add(key); return true; };

function encode(step, screen) {
  const { p, s, kind, into } = step, { pass } = p, { engine } = desk; stateOf(p).firstCamera = p.cameras?.first;
  for (let k = 0; k < step.turns; k++) {
    const turn = pass.turn ?? k;
    if (kind === "compute") {
      const made = s.one.now; feed(made); const round = pass.round ?? made.round ?? 64, groups = Math.ceil(step.count / round), most = 65535, own = slot(p, { count: step.count, turn });
      if (step.from) { const args = counted(step.from, round, own); if (args) engine.draw_count(FIXED.main, own, made.program.id, made.group, 1, 1, 1, args, 0); }
      else engine.draw_count(FIXED.main, own, made.program.id, made.group, Math.min(groups, most), Math.max(1, Math.ceil(groups / most)), 1, 0, 0);
      for (const name of made.writes) { const t = textures.get(name); if (t && t.mips > 1) buildMips(t); } continue;
    }
    if (kind === "screen") {
      const made = s.one.now; feed(made);
      const [tw = 0, th = 0] = Array.isArray(pass.tiles) ? pass.tiles : [], tiles = tw * th, solid = into.first.solid;
      const spots = step.views ?? Array.from({ length: layered(into.first) ? into.first.d : 1 }, (_, layer) => ({ view: null, layer, box: [0, 0, into.w, into.h], cut: [0, 0, into.w, into.h], at: FIXED.main }));
      for (const spot of spots) {
        if (spot.isShut) continue; const at = spot.view ? camera(spot.at, spot.view, shareOf(spot, into)) : FIXED.main;
        const own = slot(p, { layer: spot.layer, turn, tiles: tiles ? tw | (th << 16) : solid ? into.first.d : 0 }), group = made.group;
        drawPass({ camera: at, own, viewport: spot.box, scissor: spot.cut, blend: colourOf(pass.blendConstant), colours: into.colours.map((t) => ({ id: t.id, layer: spot.layer, load: !first(t, spot.layer) || tiles > 0 || pass.pipeline?.blend !== undefined })), depth: into.colours.length === 0 && into.depth ? { id: into.depth.id, layer: spot.layer, load: !first(into.depth, spot.layer) } : null, items: [tiles ? drawCorners(made.program, group, 6, tiles) : drawCorners(made.program, group)] });
      }
    } else {
      for (const e of s.entries) if (e.unit.isReady) feed(e.unit.now); for (const [from, offset, to] of s.fed ?? []) engine.draw_copy_words(from, offset, to, 4, 4);
      const isOver = p.entry === "overlay", spots = step.views ?? [{ view: null, layer: 0, box: [0, 0, into.w, into.h], cut: [0, 0, into.w, into.h], at: isOver ? FIXED.glass : FIXED.main }];
      const deep = into.depth ?? (isOver ? null : ownTexture("depth of its own " + into.w + " " + into.h, into.w, into.h, 1, "depth32float"));
      const twin = twinOf(step, spots), drawn = (into, deep, keep, listsAt) => spots.forEach((spot, i) => {
        if (keep?.has(i)) { live.kept++; camera(spot.at, spot.view, shareOf(spot, into)); return; } const isPatched = keep !== null;
        const starts = into.colours.map((t) => first(t, spot.layer)), fresh = deep ? first(deep, spot.layer) || !into.depth : false; if (spot.isShut && !starts.some(Boolean) && !fresh) return;
        const at = spot.view ? camera(spot.at, spot.view, shareOf(spot, into)) : spot.at, own = slot(p, { layer: spot.layer, turn });
        const items = spot.isShut ? [] : listsAt(i).map(([begin, count]) => drawList(s.table, begin, count));
        if (isPatched && !spot.isShut) { drawPass({ camera: at, own, viewport: spot.box, scissor: spot.cut, colours: into.colours.map((t) => ({ id: t.id, layer: spot.layer, load: true })), depth: { id: into.depth.id, layer: spot.layer, load: true }, items: [wiped(into), ...items] }); return; }
        const whole = starts.some(Boolean) || fresh;
        if (whole && step.views && (spot.cut[2] < into.w || spot.cut[3] < into.h)) drawPass({ camera: at, own, colours: into.colours.map((t, n) => ({ id: t.id, layer: spot.layer, load: !starts[n] })), depth: deep ? { id: deep.id, layer: spot.layer, load: !fresh } : null, items: [] });
        const again = whole && step.views && (spot.cut[2] < into.w || spot.cut[3] < into.h); if (items.length === 0 && again) return;
        drawPass({ camera: at, own, stencil: numberOf(pass.stencilReference ?? 0), blend: colourOf(pass.blendConstant), viewport: spot.box, scissor: spot.cut, colours: into.colours.map((t, n) => ({ id: t.id, layer: spot.layer, load: again || !starts[n], clear: CLEAR })), depth: deep ? { id: deep.id, layer: spot.layer, load: again || !fresh } : null, items });
      }), keepsAre = (targets) => { for (const [layer, kept] of step.kept) for (const t of targets) keeps.set(t.id + ":" + layer, kept); };
      if (twin) {
        const still = { ...into, depth: twin }; drawn(still, twin, keepsOf(step, spots, still, step.rests), (i) => step.parts[i][1]); keepsAre([twin]);
        const news = new Set(spots.filter((_, i) => !step.held[i]).map((spot) => spot.layer)); s.laid ??= new Map();
        for (const layer of new Set(spots.map((spot) => spot.layer))) { const place = into.depth.id + ":" + layer; if (!news.has(layer)) { written.add(place); live.held++; continue; } first(into.depth, layer); engine.draw_copy_layer(twin.id, into.depth.id, layer); }
        spots.forEach((spot, i) => { if (step.held[i]) return; const kept = new Map(); s.laid.set(spot.layer, { key: step.rests[i], gen: into.depth.gen, kept }); keeps.set(into.depth.id + ":" + spot.layer, kept); const items = step.parts[i][0].map(([begin, count]) => drawList(s.table, begin, count)); if (!spot.isShut && items.length > 0) drawPass({ camera: camera(spot.at, spot.view, shareOf(spot, into)), own: slot(p, { layer: spot.layer, turn }), viewport: spot.box, scissor: spot.cut, colours: [], depth: { id: into.depth.id, layer: spot.layer, load: true }, items }); });
      } else { drawn(into, deep, step.keys && into.depth ? keepsOf(step, spots) : null, (i) => step.lists[i]); if (step.keys && into.depth) keepsAre([...into.colours, into.depth]); }
    }
    for (const t of into.colours) if (t.mips > 1) buildMips(t);
  }
  void screen;
}
const colourOf = (c) => (c === undefined ? undefined : Array.isArray(c) ? c : [c.r ?? 0, c.g ?? 0, c.b ?? 0, c.a ?? 0]);
const shareOf = (spot, into) => ({ viewport: [spot.box[0] / into.w, spot.box[1] / into.h, spot.box[2] / into.w, spot.box[3] / into.h], target: [into.w, into.h], layer: spot.layer });

function counted(from, round, own) {
  const got = counterOf(from.id, from.gen, round); if (!got) return 0; const at = slot({ file: "" }, {}); desk.engine.draw_count(FIXED.main, at, got.program.id, got.group, 1, 1, 1, 0, 0); desk.engine.draw_copy_words(from.id, 0, 3, own * SLOT_WORDS * 4, 4); return got.args;
}

function pointed(screen) {
  if (!picks.wanted || pickState?.busy || !glass.drawn) return; if (pickState && pickState.serial === picks.serial) return;
  pickState ??= { units: new Map(), worldPass: { kind: "draw", pass: {}, file: "", at: 0, label: "the pointer", entry: "fragment", targets: [] }, glassPass: { kind: "draw", pass: {}, file: "", at: 0, label: "the pointer on the glass", entry: "overlay", targets: [] }, tables: [nextTable++, nextTable++], views: [new View(), new View()] };
  const { serial, x, y } = picks, eyes = mains.slice(0, desk.eyes.length), scale = desk.screenHigh / Math.max(1, desk.glassHigh); let eye = -1, rect = null;
  eyes.forEach((_, i) => { const r = eyeRect(i, eyes.length), px = (x * scale) / desk.screenWide, py = (y * scale) / desk.screenHigh; if (px >= r[0] && px <= r[0] + r[2] && py >= r[1] && py <= r[1] + r[3]) { eye = i; rect = r; } });
  const budget = new Budget(2), sets = [[], []]; let owed = false;
  for (const part of parts.values()) {
    if (part.e.pointerEvents === "none") continue;
    for (const [n, p] of [pickState.worldPass, pickState.glassPass].entries()) {
      let how; try { how = desk.registry.drawsIn(part.source, p); } catch { continue; } if (how === null || (n === 0 && part.blend && part.kind === "quads" && part.reach === Infinity)) continue;
      const takes = [[part.id, null, part.path], ...[...part.subs].map(([k, sub]) => [sub.id, sub.look, part.path + "|" + k])];
      for (const [id, look, name] of takes) { const key = n + name; let u = pickState.units.get(key); if (!u) pickState.units.set(key, (u = new Unit(p, part, look, false, true))); settleUnit(u, budget); if (u.isReady) { try { const row = entryOf(u, null, id); if (row) sets[n].push(...row); } catch (error) { tell(error, part.path); } } else if (!u.isDone) owed = true; }
      (sets[n].ids ??= []).push(part.id);
    }
  }
  if (owed) return;
  const { engine } = desk, spot = ownTexture("the pointed", 1, 1, 1, "rgba32uint"), deep = ownTexture("the pointed deep", 1, 1, 1, "depth32float"), main = eye >= 0 ? mains[eye] : null; let begun = false;
  engine.draw_begin(false); let at = 0; const lists = [[], []], take = (n, view, sorted, phase) => { const count = engine.draw_see(view.see, new Uint32Array(sets[n].ids ?? []), sorted, phase); if (count > 0) lists[n].push([at, count]); at += count; };
  if (main && !main.isShut) take(0, main, false, -1); take(1, overGlass, true, -1); engine.draw_rows();
  sets.forEach((rows, n) => engine.draw_table(pickState.tables[n], new Uint32Array(rows)));
  const shots = []; if (main) { const w = main.pixels[0], h = main.pixels[1], px = ((x * scale) / desk.screenWide - rect[0]) / rect[2], py = ((y * scale) / desk.screenHigh - rect[1]) / rect[3]; shots.push([0, main, Math.min(w - 1, Math.floor(px * w)), Math.min(h - 1, Math.floor(py * h)), w, h]); }
  shots.push([1, overGlass, Math.floor(x * scale), Math.floor(y * scale), desk.screenWide, desk.screenHigh]);
  for (const [n, view, px, py, w, h] of shots) {
    const cam = camera(FIXED.pick + n, view, { viewport: [-px, -py, w, h], target: [1, 1] }), own = slot({ file: "" }, {});
    drawPass({ camera: cam, own, viewport: [-px, -py, w, h], scissor: [0, 0, 1, 1], colours: [{ id: spot.id, load: begun }], depth: n === 0 ? { id: deep.id, load: false } : null, items: lists[n].map(([begin, count]) => drawList(pickState.tables[n], begin, count)) }); begun = true;
  }
  pickState.busy = true; pickState.serial = serial; const held = main ? { at: { ...main.at }, right: [...main.right], up: [...main.up], forward: [...main.forward], wide: main.wide, tall: main.tall, deep: main.deep, isFlat: main.fov === 0, ndc: [(2 * (shots[0][2] + 0.5)) / shots[0][4] - 1, 1 - (2 * (shots[0][3] + 0.5)) / shots[0][5]] } : null, view = new Float32Array(1);
  const asked = engine.draw_read_texture(spot.id, 0, new Uint32Array([0, 0, 0, 1, 1, 1]), 256, (bytes) => {
    pickState.busy = false; if (bytes === null) return; const got = new Uint32Array(bytes.buffer, bytes.byteOffset, 4), thing = got[3] !== 0 && got[0] !== 0 ? memory.thingAt(got[0]) : null; if (got[3] === 0 || (got[0] !== 0 && !thing)) { picks.answer(serial, null, 0, null, 0, 0, 0); return; }
    new Uint32Array(view.buffer)[0] = got[2]; const z = view[0];
    if (got[3] === FIXED.glassPick) { picks.answer(serial, thing, got[1], 0, x, y, 0); return; }
    const far = held.isFlat ? z * held.deep - held.deep / 2 : held.deep / Math.max(1 - z, 1e-9), wide = held.isFlat ? 1 : far, out = [0, 1, 2].map((k) => [held.at.x, held.at.y, held.at.z][k] + held.forward[k] * far + (held.right[k] * held.ndc[0] * held.wide + held.up[k] * held.ndc[1] * held.tall) * wide); picks.answer(serial, thing, got[1], held.at.space, ...out);
  });
  if (!asked) pickState.busy = false; flush(); void screen;
}

const pace = { floor: 0, sum: 0, count: 0, lag: 0, calm: 0, hold: 480, busy: 0, held: 0, late: 0 };
const SOON = 1.5, GPU_SHARE = 0.7, STEPS = [1, 0.75, 0.5, 0.25];
const autoBudget = scaleBudget(new URLSearchParams(globalThis.location?.search ?? "").get("scale"));
const autoStep = autoBudget > 0 ? scaler(autoBudget, RENDER_SCALES) : null;
let autoScale = 1;
function govern(dt) {
  if (autoStep && glass.drawn && desk.isSteady && work.owed === 0 && desk.features.has("timestamp-query")) autoScale = autoStep(desk.engine.draw_lag());
  if (!glass.drawn || work.owed > 0 || document.visibilityState === "hidden" || !(dt > 0) || (dt > 0.24 && pace.held === 0)) return; if (!desk.isSteady) { pace.sum = pace.count = pace.lag = pace.late = 0; return; } if ((desk.owed ?? 0) === 0) pace.busy = 0; else if (++pace.busy < 900) { pace.sum = pace.count = pace.lag = pace.late = 0; return; } pace.sum += dt; pace.lag += pace.held > 0 ? dt : desk.engine.draw_lag() / 1000; pace.late += pace.held; pace.count++; if (pace.count < 90 && !(pace.late > SOON / 2 && pace.sum > SOON)) return;
  const mean = pace.sum / pace.count, isGpu = pace.lag > pace.sum * GPU_SHARE || (desk.features.has("timestamp-query") && pace.lag > pace.count / 38), at = STEPS.indexOf(desk.detail); pace.sum = pace.count = pace.lag = pace.late = 0;
  if (mean > 1 / 38 && isGpu && at < STEPS.length - 1) { desk.detail = STEPS[at + 1]; if (pace.calm > 0) pace.hold = Math.min(pace.hold * 2, 7200); pace.calm = 0; } else if (mean < 1 / 55 || (mean > 1 / 38 && !isGpu)) { pace.calm += 90; if (pace.calm >= pace.hold && at > pace.floor) { desk.detail = STEPS[at - 1]; pace.calm = 1; } } else pace.calm = Math.min(pace.calm, 1);
}

const relief = {
  relieve, press: pressTextures, remake(since) { remakeBuffers(since); remakeTextures(since); },
  detail() { const at = STEPS.indexOf(desk.detail); pace.floor = Math.min(STEPS.length - 1, Math.max(at, 0) + 1); desk.detail = STEPS[pace.floor]; pace.calm = 0; },
};
const LAYERS = [1, 2, 4, 8, 16, 32, 64];
function widenRange(p, count) {
  const { registry } = desk, name = p.targets.find((t) => registry.world.textures.has(t)); if (!name || count <= Math.max(1, registry.layers.get(name) ?? p.cameras?.layers ?? 1)) return false;
  registry.layers.set(name, LAYERS.find((n) => n >= count) ?? count); return true;
}
function roomy() { desk.registry.world.table(); for (const p of desk.registry.passes) if (Array.isArray(p.pass.camera)) { let n = 0; for (const thing of p.pass.camera[0]) if (thing) n++; widenRange(p, n); } }
function catchUp() {
  const { registry } = desk;
  for (const f of registry.files.values()) if (Array.isArray(f.exports.passes) && f.exports.passes !== f.passes) desk.part(f.path, f.exports, f.facts);
  fallback(); if (desk.version !== registry.version) { desk.version = registry.version; roomy(); try { registry.measure(); } catch (error) { tell(error, "the passes"); } addTextures(); forgetPasses(); writeFours(); }
  const alpha = [...parts.values()].some((p) => p.blend || p.mixes || isBackdrop(p.e.pipeline ?? {})); desk.alpha = alpha;
  desk.formats = formatsNow(); desk.formatsKey = JSON.stringify(desk.formats) + alpha; desk.bare = !alpha && [...textures.values()].some((t) => t.said.through !== undefined && t.said.format === "rg11b10ufloat" && desk.formats[t.name] === undefined);
  partsSeen = ""; let subs = 0; for (const p of parts.values()) { subs += p.subs.size * 7 + (p.isCopied ? 1 : 0) + (p.mixes ? 3 : 0); } partsSeen = parts.size + " " + subs ;
}
function writeFours() { const list = new Int32Array(1024); desk.registry.surfaceList.slice(0, 1024).forEach((s, run) => { list[run] = s.layer; }); desk.engine.draw_write(4, 0, new Uint8Array(list.buffer)); }

const AHEAD = 0.5, ALL_ROUND_M = 3, BEHIND_TIMES = 8, BEHIND_M = 50;
function farOf(eye, x, y, z) {
  const far = Math.hypot(x, y, z), isSeen = far < ALL_ROUND_M || x * eye.forward[0] + y * eye.forward[1] + z * eye.forward[2] > AHEAD * far;
  return isSeen ? far : BEHIND_M + BEHIND_TIMES * far;
}
function orderOf(name) {
  let order = 1e6; const eyes = desk.eyes ?? [], seen = new Set();
  for (const { now, part } of units) {
    if (!now?.reads.includes(name)) continue; if (!part) return 0; if (seen.has(part)) continue; seen.add(part); if (!part.prop) { order = Math.min(order, 1); continue; }
    memory.eachRow(part.prop, (row) => { const at = memory.thingAt(row)?.at; if (!at) return; for (const eye of eyes) if (eye.space === at.space) order = Math.min(order, farOf(eye, at.x - eye.at[0], at.y - eye.at[1], at.z - eye.at[2])); });
  }
  return order;
}

export function draw(seconds, dt) {
  if (!desk.ready || !settleShort(relief)) return;
  if (glass.drawn && pace.held < LONGEST_HOLD && isBehind(desk.engine.draw_open(), desk.engine.draw_lag(), desk.features.has("timestamp-query"))) { pace.held += dt; live.skipped++; return; }
  const since = dt + pace.held; dt = Math.min(since, Math.max(dt, 0.25));
  desk.frame++; desk.seconds = seconds; desk.dt = dt; begunAt ||= performance.now(); me = players.me ? players.me.number : -1; work.owed = 0;
  govern(since); pace.held = 0; catchUp(); const css = sizes(), eyes = findEyes(); live.mainCamera = eyes[0] ?? null; const count = Math.max(1, eyes.length);
  const budget = new Budget(glass.drawn ? 6 : 30), rects = Array.from({ length: count }, (_, i) => eyeRect(i, count)), alike = count > 1;
  desk.glassWide = css[0]; desk.glassHigh = css[1]; for (let i = 0; i < count; i++) lookOut(i, eyes[i] ?? null, css, rects[i]);
  desk.eyes = mains.slice(0, count).filter((v) => !v.isShut).map((v) => ({ space: v.at.space, at: [v.at.x, v.at.y, v.at.z], forward: [...v.forward], scale: v.see[7] })); desk.eye = desk.eyes[0] ?? null; const ahead = buffers.get("preload")?.given; desk.ahead = null;
  if (isView(ahead)) for (let i = 0; i + 3 < ahead.length && ahead[i] !== 0; i += 4) (desk.ahead ??= []).push({ space: ahead[i], at: [ahead[i + 1], ahead[i + 2], ahead[i + 3]], drawn: false });
  settlePrograms(); settleBuffers(); settleListed(); settleModels(budget); settleMeshes(budget); settleTextures();
  if (desk.engine.draw_fields()) desk.gen++;
  desk.engine.draw_submit(); dropLoose(); desk.engine.draw_begin(true); drawsBegun = 0; looked.length = 0; written.clear(); live.kept = live.held = 0;
  const display = ownTexture("the display", desk.screenWide, desk.screenHigh, 1, "rgba8unorm"), apart = alike || desk.wide !== desk.screenWide || desk.high !== desk.screenHigh || desk.capturing === "bare", surface = apart ? ownTexture("the surface", desk.wide, desk.high, 1, "rgba8unorm") : display, screen = { display, surface };
  settleChoice(new Budget(glass.drawn ? 4 : 30)); running.clear(); making.clear(); order(); noteWrites(); const storing = stores(), linking = new Budget(glass.drawn ? 8 : Math.max(40, Math.min(500, desk.meshMs))); let shown = false, whole = true;
  for (let i = 0; i < count; i++) {
    const main = mains[i], steps = []; if (i > 0) written.clear(), written.add(display.id + ":0"); desk.glassWide = css[0] * rects[i][2]; desk.glassHigh = css[1] * rects[i][3];
    for (const p of passOrder) { let step = null; try { step = plan(p, main, i, screen, storing, linking); } catch (error) { tell(error, p.file + " in the pass '" + p.label + "'"); } if (step) { steps.push(step); if (p.targets.includes("surface") || p.targets.includes("display")) shown = true; } }
    desk.engine.draw_rows(); camera(FIXED.main, main); for (const step of steps) encode(step, screen);
    if (apart) { const [x, y, w, h] = placeOf(rects[i], surface); if (i === 0) { written.add(display.id + ":0"); drawPass({ colours: [{ id: display.id }], items: [] }); } blit(surface, display, x, y, w, h, desk.isScaled ? "grow" : "lay"); } if (alike) flush();
  }
  desk.glassWide = css[0]; desk.glassHigh = css[1]; glassView(overGlass); { const steps = []; for (const p of passOrder) { let step = null; try { step = plan(p, mains[0], null, screen, storing, linking); } catch (error) { tell(error, p.file + " in the pass '" + p.label + "'"); } if (step) { steps.push(step); shown = true; } } desk.engine.draw_rows(); camera(FIXED.glass, overGlass); for (const step of steps) encode(step, screen); }
  for (const p of desk.registry.passes) { const s = states.get(p.pass); if (s && s.isWhole === false && p.pass.spared !== true) whole = false; }
  for (const [pipeline, ran] of running) marks(pipeline, ran);
  afterSee(); for (const take of desk.afterFrame.splice(0)) take();
  const isLate = performance.now() - begunAt > FIRST_WAIT_MS; if (shown && (glass.drawn || (whole && desk.owed === 0) || isLate)) { desk.engine.draw_show(display.id); glass.drawn = true; }
  desk.calls = flush(); dropLoose(); pointed(screen); remember(count, eyes);
  const owes = work.owed + pendingPrograms() + pendingPictures() + (desk.owed ?? 0); glass.left = owes; glass.making = owes > 0; glass.holding = false; if (pendingPictures() < laidWas) glass.laid++; laidWas = pendingPictures(); desk.most = Math.max(desk.most ?? 0, owes); glass.share = desk.most === 0 ? 1 : 1 - owes / desk.most; if (owes === 0) desk.most = 0;
  if (comings.size > 0 && desk.frame % 30 === 0) orderComings(orderOf);
  if (desk.frame % 600 === 0) sweepPrograms(new Set([...units].flatMap((u) => [u.now?.program, u.next?.program])));
}
function placeOf(rect, from) {
  const x = Math.round(rect[0] * desk.screenWide), y = Math.round(rect[1] * desk.screenHigh), w = Math.round(rect[2] * desk.screenWide), h = Math.round(rect[3] * desk.screenHigh); if (!desk.squares) return [x, y, w, h];
  const by = Math.min(w / from.w, h / from.h), wide = Math.round(from.w * by), high = Math.round(from.h * by); return [x + ((w - wide) >> 1), y + ((h - high) >> 1), wide, high];
}
function remember(count, eyes) {
  const list = []; const one = (v) => list.push({ space: v.at.space, at: [v.at.x, v.at.y, v.at.z], rotation: [v.rotation.x, v.rotation.y, v.rotation.z], size: [v.size.x, v.size.y, v.size.z], fov: v.fov, clip: v.clip ? [...v.clip] : null });
  for (let i = 1; i < count; i++) if (eyes[i] && !mains[i].isShut) one(mains[i]); for (const v of looked) one(v); for (const a of desk.ahead ?? []) list.push({ space: a.space, at: a.at, rotation: [0, 0, 0], size: [1, 1, 1], fov: -1, clip: null }); live.cameras = list;
}

export function capture({ hud = true } = {}) {
  return new Promise((done, fails) => {
    const take = () => {
      const t = textures.get(!hud && textures.get("the surface")?.id ? "the surface" : "the display"); if (!t?.id) { desk.capturing = null; fails(new Error("nothing is drawn yet")); return; } const row = Math.ceil((t.w * 4) / 256) * 256, { w, h } = t; desk.capturing = null;
      const asked = desk.engine.draw_read_texture(t.id, 0, new Uint32Array([0, 0, 0, w, h, 1]), row, (bytes) => { if (bytes === null) return fails(new Error("this device answered no picture")); const all = new Uint8ClampedArray(w * h * 4); for (let y = 0; y < h; y++) all.set(bytes.subarray(y * row, y * row + w * 4), y * w * 4); for (let i = 3; i < all.length; i += 4) all[i] = 255; createImageBitmap(new ImageData(all, w, h)).then(done, fails); });
      if (!asked) fails(new Error("this device cannot read its picture")); };
    desk.capturing = hud ? "whole" : "bare"; desk.afterFrame.push(take);
  });
}
export { partsOf, dropId };
