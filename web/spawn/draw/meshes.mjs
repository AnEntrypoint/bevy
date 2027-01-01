import { desk, detailOf, Budget, newId, dropId, tell, joinPath, bytesOf, isView } from "./desk.mjs";
import { shapeOf, Bytes, read, place } from "./writer.mjs";
import { Track, Readers } from "./track.mjs";
import { meshName, keptMesh, keepMesh, keepRead, treeOf, saidOf, distrusts, trusts, wantsProof, digestOf, shelf, LEAST_MS } from "./keep.mjs";
import { modelOf, onModel, MODEL } from "./models.mjs";
import * as memory from "../core/memory.mjs";
import * as mesher from "./mesher.mjs";
import { attempt, keyOf } from "./mesh-worker.mjs";
import * as world from "../core/world.mjs";
import { files } from "../device/device.mjs";
import { lacks } from "../device/faults.mjs";

export const MARK_MESH = 32;
const USE = 4 | 8 | 32 | 128, EMPTY = 6, LONE = 7, MIB = 1048576, KEEP_BYTES = 96 * MIB, RINGS = 9, CHUNK = 32, NEAR = 2, SLOW_MS = 30, RECHECK_FRAMES = 1200, SPARE_FORMS = 128, SPARE_BYTES = 32 * MIB, REST_MS = 1000, TRIM_FRAMES = 30, ASKED_FRAMES = 600, MANY = 4, FRESH_FRAMES = 16, READ_FRAMES = 600, TABLE_MS = 2000, PROOF_MS = 3000;
const HOLDS = new Error("a table is on its way"), holding = new Set();
function frees(f) { holding.delete(f); const levels = f.holds; f.holds = null; if (f.id && levels) for (const k of levels) order(f, k, true); }
function holdsFor(f, level) { (f.holds ??= new Set()).add(level); if (holding.has(f)) return; holding.add(f); setTimeout(() => { if (holding.has(f)) frees(f); }, TABLE_MS + 20); }
export const room = { most: 384 * MIB, held: 0, coarser: 0, trimmed: 0 };
const shares = new Map(), shapeNames = new WeakMap(), restsSoon = new Set(), restsLater = new Set(); let lastShape = 0, lastBuild = 0, trimAt = 0;
const TALL = 1, FORMLESS = 2, BLENDED = 4, HIDDEN = 8, OVERLAID = 16;
export const parts = new Map(), forms = new Map();
const byMesh = new Map(), byProp = new Map(), out = new Bytes();
const jobs = []; let jobsSorted = true, keptBytes = 0, making = null;
const drawnHearers = [], numbers = new Map(); let lastNumber = 0;

world.world.onHeard = (name, hearer) => { if (name === "drawn") { drawnHearers.push(hearer); for (const p of parts.values()) p.told = new Map(); } };

const boundsOf = (b) => (b === undefined ? NaN : typeof b === "number" ? (b * Math.sqrt(3)) / 2 : Math.hypot(...b) / 2);

export function addPart(source, base) {
  dropPart(source.path);
  const e = source.exports, isModel = e.model !== undefined, blend = !!source.blend;
  const p = {
    id: newId("part"), path: source.path, file: source.file, name: source.name, source, e, prop: source.property === null ? null : (memory.byName.get(source.property) ?? null), property: source.property,
    fn: typeof e.mesh === "function" ? e.mesh : null, model: isModel ? e.model : null, blend, shape: shapeOf(isModel ? MODEL : e.attributes, e.instanceAttributes), subs: new Map(), track: new Track(), readers: new Readers(), unsure: new Set(), rows: new Map(), live: new Set(),
    dirty: new Set(), queued: new Set(), one: null, chunks: null, told: new Map(), placed: false, isBool: base?.schema === "bool", own: null, news: true, version: -1, isLoose: e.loose === true,
  };
  p.kind = isModel ? (typeof e.model === "string" ? "one" : "each") : p.fn ? (e.chunkSize !== undefined || (source.property === null && p.fn.length >= 3) ? "chunk" : p.fn.length >= 3 ? "each" : "one") : "quads";
  if (p.kind === "each" && !p.prop) p.kind = "one";
  p.lods = !isModel && p.kind !== "chunk" && Array.isArray(e.lods) ? e.lods.slice() : [];
  p.isHidden = p.isLoose || isPlaced(p, base);
  const own = desk.registry.world.files.get(p.path)?.items.get("vertex"), free = own && !own.words.includes("toWorld");
  const meters = boundsOf(e.bounds); p.reach = Number.isNaN(meters) ? (free || (e.instances !== undefined && own) ? Infinity : -1) : meters;
  parts.set(p.path, p); if (p.fn) byMesh.set(p.fn, p);
  if (p.kind === "one") p.one = newForm(p); else if (p.kind === "quads") { p.one = newForm(p); p.one.reach = [0.5, 0.5, 0.01]; desk.forms++; desk.engine.draw_form(p.one.id, new Float32Array(p.one.reach), new Uint32Array(0), new Uint32Array(0)); }
  if (p.kind === "chunk") p.chunks = new Chunks(p);
  declare(p);
  if (p.prop) { let set = byProp.get(p.prop); if (!set) byProp.set(p.prop, (set = new Set())); set.add(p); kinds.clear(); }
  if (p.kind === "each") memory.eachRow(p.prop, (row) => p.dirty.add(row));
  return p;
}

function declare(p) {
  const facts = (p.model !== null && !p.isLoose ? TALL : 0) | (p.kind === "quads" ? FORMLESS : 0) | (p.blend ? BLENDED : 0) | (p.isHidden || (p.property !== null && !p.prop) ? HIDDEN : 0) | (desk.registry.world.files.get(p.path)?.items.has("overlay") ? OVERLAID : 0);
  desk.engine.draw_part(p.id, p.prop?.name ?? "", p.isBool && p.prop ? 0 : -1, p.reach, facts, p.one?.id ?? 0);
  if (p.lods.length) desk.engine.draw_part_lods(p.id, new Float32Array(p.lods));
}

function isPlaced(p, base) {
  if (p.placed) return true; if (!p.fn || p.name === "" || !base) return false;
  const word = new RegExp("\\b" + p.name + "_mesh\\b|[\"'`]" + p.name + "[\"'`]");
  return Object.keys(base).some((k) => k !== p.name + "_mesh" && (k === "mesh" || k.endsWith("_mesh")) && typeof base[k] === "function" && word.test(String(base[k])));
}

export function dropPart(path) {
  const p = parts.get(path); if (!p) return;
  parts.delete(path); if (p.fn && byMesh.get(p.fn) === p) byMesh.delete(p.fn); byProp.get(p.prop)?.delete(p); kinds.clear();
  for (const f of [...p.live]) dropForm(f); p.chunks?.clear(); for (const s of p.subs.values()) dropId("part", s.id); dropId("part", p.id);
}

function newForm(p, id = newId("form")) {
  const f = { id, p, levels: Array.from({ length: p.lods.length + 1 }, () => null), reach: [1e5, 1e5, 1e5], of: null, rows: 0, used: desk.frame, leaf: null, made: false, version: 0, users: new Set(), isChunk: false, path: null, keys: [] };
  forms.set(id, f); p.live.add(f); desk.forms++; desk.engine.draw_form(id, new Float32Array(f.reach), new Uint32Array(3 * f.levels.length), new Uint32Array(0)); return f;
}
function dropForm(f) {
  holding.delete(f); f.holds = null;
  for (const l of f.levels) freeLevel(l); forms.delete(f.id); f.p.live.delete(f); if (f.leaf) f.leaf.entry = null; dropId("form", f.id); f.id = 0;
}
function freeLevel(l) { if (!l) return; if (l.copies) dropId("buffer", l.copies); if (l.stock) release(l.stock); else if (l.buffer !== EMPTY) dropId("buffer", l.buffer); }
function release(s) { if (--s.uses > 0) return; if (s.buffer !== EMPTY) dropId("buffer", s.buffer); room.held -= s.size; if (s.bytes) { keptBytes -= s.bytes.length; s.bytes = null; } if (s.name !== null && shares.get(s.name) === s) shares.delete(s.name); }
const alike = (a, b) => a.length === b.length && a.every((v, i) => Object.is(v, b[i]));
function shareName(p, lod, list, key, everyLevel) {
  if (p.kind !== "each" || !Array.isArray(list) || (typeof key !== "string" && typeof key !== "number")) return null;
  const shape = p.e.attributes ?? p, isOwn = p.e.attributes === undefined || p.e.instanceAttributes !== undefined; let n = shapeNames.get(isOwn ? p : shape); if (!n) shapeNames.set(isOwn ? p : shape, (n = ++lastShape));
  return n + (everyLevel ? "|" : "|" + lod + "|") + typeof key + key;
}

function childOf(p, mesh) {
  if (typeof mesh === "function") {
    const to = byMesh.get(mesh); if (to) return { to };
    const made = desk.registry.unnamed(p, mesh); if (made) return { to: addPart(made, {}) };
    throw new Error("m.instance: the file of this mesh is gone");
  }
  if (typeof mesh !== "string") throw new Error("m.instance takes a mesh, its local name, or the path of a .js or .glb file");
  if (/\.glb(\?|$)/.test(mesh)) return { to: looseModels(), model: joinPath(p.file, mesh) };
  const at = joinPath(p.file, mesh), lib = p.file.startsWith("lib/"), to = parts.get(p.file + "#" + mesh) ?? parts.get(at) ?? (lib ? parts.get("lib/" + at) : undefined) ?? parts.get(at + ".js");
  if (!to) throw new Error('m.instance("' + mesh + '"): no such mesh in this file and no file of that path draws one'); return { to };
}
let loose = null;
function looseModels() {
  if (loose && parts.get(loose.path) === loose) return loose;
  desk.registry.add("models of meshes", { model: "", loose: true }, { game: true }); loose = addPart(desk.registry.parts.get("models of meshes"), {}); loose.byPath = new Map(); return loose;
}
function modelForm(p, path) { p.byPath ??= new Map(); let f = p.byPath.get(path); if (!f || f.id === 0) { f = p.one && p.model === path ? p.one : newForm(p); f.path = path; p.byPath.set(path, f); } return f; }

function waitsFor(p, name, made) { const one = p.tables?.get(name); if (!made.canHold || !one || one.is !== undefined || performance.now() - one.from >= TABLE_MS) return; made.isHeld = true; throw HOLDS; }
function tableOf(p, name, f) {
  const table = p.e.tables; if (!table) throw new Error("m.table(" + JSON.stringify(name) + "): this file exports no tables");
  p.tables ??= new Map(); const had = p.tables.get(name); if (had !== undefined) { if (had.is === undefined) { f.waits = true; had.forms.add(f); } return had.is ?? null; }
  const is = table[name]; if (is === undefined || is === null) return null; if (isView(is) || is instanceof ArrayBuffer) return is;
  const one = { is: undefined, forms: new Set([f]), from: performance.now() }; p.tables.set(name, one); f.waits = true;
  const comes = (got) => { one.is = got ?? null; for (const g of one.forms) if (g.id && ![...p.tables.values()].some((its) => its.is === undefined && its.forms.has(g))) { if (g.holds) frees(g); for (let k = 0; k < g.levels.length; k++) if (g.levels[k]) order(g, k, true); } one.forms.clear(); };
  one.wait = Promise.resolve(typeof is === "function" ? is() : is).then((got) => (typeof got === "string" ? files.bytes(joinPath(p.file, got)) : got)).then(comes, (error) => { tell(error, p.file + ": tables." + name); comes(null); });
  return null;
}

const quaternion = new Float64Array(4);
function lentSurfaces(p) {
  const first = desk.registry.world.files.get(p.path)?.items.get("meshFirst_"); if (!first) return undefined;
  for (const at of first.names) for (const file of desk.registry.files.values()) if (file.exports.surfaces?.[first.words[at]] !== undefined) return file.exports.surfaces;
  return undefined;
}

function sameAs(p, made, f, was, level, lod, of, list, key, keysOfLevels) {
  const now = Array.isArray(list) ? [...list, key] : [list, key]; if (f && was && f.levels[level] && alike(was, now)) { made.kept = true; made.keys = was; return true; }
  made.keys = now; made.name = shareName(p, lod, list, key, typeof keysOfLevels === "function" || keysOfLevels === true); const had = f && made.name !== null ? shares.get(made.name) : undefined;
  if (had && alike(had.keys, now) && (had.p === p || had.instances.length === 0)) { made.stock = had; return true; }
  const name = f ? meshName(p, lod, of, list, key) : null, one = keptMesh(name); if (one) { made.kin = one; return true; }
  made.shelf = name; return false;
}

function run(p, fn, lod, of, f, level) {
  const { shape } = p; out.top = 0; const made = { bytes: null, instances: [], solid: Infinity, kept: false, waits: false, isHeld: false, canHold: f?.id > 0 && !f.isChunk && f.users?.size === 0 }, lists = new Map(), was = f?.keys[level];
  if (f) f.waits = false; const asks = f?.asks; let madeFrom = 0, asksAt = 0;
  const vertex = (p.vertexOf ??= shape.make(out)), stride = shape.layout.stride;
  vertex.places ??= (array, from = 0, count = array.length / 3) => { const n = count > array.length / 3 ? Math.floor(count / 3) : count; out.need(n * stride); for (let i = 0, k = from; i < n; i++) vertex(array[k++], array[k++], array[k++]); };
  const own = desk.registry.files.get(p.file)?.exports;
  const m = {
    lod, surfaces: p.e.surfaces ?? own?.surfaces ?? lentSurfaces(p), textures: p.e.textures ?? own?.textures,
    vertex, dye(r, g, b) { made.dye = [r, g, b]; }, within(meters) { made.within = meters; }, none() { made.none = true; }, drawn() { if (made.solid === Infinity) { made.solid = out.top / stride; for (const one of lists.values()) one.solid = one.copies.length / 10; made.drawnFrom = true; } },
    table: (name) => tableOf(p, name, f ?? made), waits: (name) => waitsFor(p, name, made),
    same(list, key, keysOfLevels) {
      if (sameAs(p, made, f, was, level, lod, of, list, key, keysOfLevels)) return true;
      if (made.shelf) { madeFrom = performance.now(); asksAt = asks?.length ?? 0; }
      return false;
    },
    rests(fn, soon) { (soon ? restsSoon : restsLater).add(fn); return soon ? true : performance.now(); },
    instance(mesh, x, y, z, turn = 0, size = 1, ...given) {
      let one = lists.get(mesh); if (!one) { const child = childOf(p, mesh); lists.set(mesh, (one = { mesh, ...child, copies: [], seven: [], given: [] })); }
      if (typeof turn === "number") { quaternion[0] = quaternion[2] = 0; quaternion[1] = Math.sin(turn / 2); quaternion[3] = Math.cos(turn / 2); } else if (turn.length === 4) quaternion.set(turn); else memory.turnOf(quaternion, turn[0], turn[1], turn[2]);
      const [sx, sy, sz] = typeof size === "number" ? [size, size, size] : size;
      one.copies.push(x, y, z, quaternion[0], quaternion[1], quaternion[2], quaternion[3], sx, sy, sz); one.seven.push(x, y, z, typeof turn === "number" ? turn : 2 * Math.atan2(quaternion[1], quaternion[3]), sx, sy, sz); if (given.length) one.given.push(given); else one.given.push(NONE);
    },
  };
  const before = making; making = made; made.asks = [];
  try { fn(m, lod, of); } catch (error) { if (error !== HOLDS) { made.fault = error; if (!made.isHeld) { tell(error, p.path); lacks(error, p.path); } } } finally { making = before; }
  if (made.isHeld) { made.waits = true; f.keys[level] = undefined; return made; }
  made.bytes = made.kept ? null : out.taken(); made.instances = [...lists.values()]; if (out.room > 1 << 25) out.lay(new ArrayBuffer(65536));
  if (made.kin) { const { bytes, reads, ms, ...its } = made.kin; Object.assign(made, its); made.bytes = bytes.slice(); }
  if (made.kept) made.bytes = null; else if (made.stock) { made.bytes = null; made.instances = made.stock.instances; made.solid = made.stock.solid; }
  lastBuild = performance.now(); if (made.shelf && !made.fault && !f.waits && made.instances.length === 0 && (asks?.length ?? 0) === asksAt && lastBuild - madeFrom >= LEAST_MS) keepMesh(made.shelf, made);
  if (f) { made.waits = f.waits; f.keys[level] = made.waits || made.fault ? undefined : made.keys; }
  return made;
}
const NONE = [];

function extents(reach, bytes, stride) { const f = new Float32Array(bytes.buffer, bytes.byteOffset, bytes.length >> 2), step = stride >> 2; for (let i = 0; i < f.length; i += step) for (let k = 0; k < 3; k++) { const v = Math.abs(f[i + k]); if (v > reach[k]) reach[k] = v; } }

function recall(p, f, level) {
  const tree = treeOf(p, level + 1); if (tree === undefined) return null;
  const { track } = p, one = keptMesh(track.follow(f.of, tree, saidOf) ?? null); if (!one) { track.stop(); track.begin(f.of); return null; }
  const { bytes, reads, ms, ...its } = one; f.waits = false; f.keys[level] = undefined; lastBuild = performance.now(); wantsProof(p, f, level, one);
  return { instances: [], waits: false, isHeld: false, kept: false, ...its, bytes: bytes.slice() };
}
function proves() {
  for (const [path, { p, f, level, said }] of shelf.proofs) {
    shelf.proofs.set(path, { said: null }); if (said === null || !f.id || parts.get(path) !== p || world.rowOf(f.of) === 0 || p.track.find(f.of) !== f) continue;
    const made = run(p, p.fn, level + 1, f.of, null, 0); if (made.waits || made.fault) return; if (digestOf(made.bytes) === said) { trusts(p); return; }
    distrusts(p); for (const g of p.live) g.levels.forEach((l, k) => { if (l) { g.keys[k] = undefined; order(g, k); } }); return;
  }
}
export const offload = { verify: globalThis.__spawnMeshVerify === true, compared: new Map(), differed: [], every: RECHECK_FRAMES, sent: 0, landed: 0, proofs: 0, rechecks: 0, waiting: 0, refused: new Map(), diagnosed: [] };
const landed = []; let checkedAt = 0, checkTurn = 0;
if (offload.verify) globalThis.__spawnMesh = offload;

const spoken = (reply) => (reply.branch ? "branch" : saidOf(reply.v, true));
const summary = (bytes, its) => digestOf(bytes) + saidOf([its.dye, "" + (its.solid ?? Infinity), its.within, its.none, its.drawnFrom], true);
const bytesOfMade = (made) => made.bytes ?? made.stock?.bytes ?? null;

function refuses(p, why) {
  if (p.off.state === "refused") return;
  p.off.state = "refused"; offload.refused.set(p.path, why);
}

const madeFor = () => ({ bytes: null, instances: [], solid: Infinity, kept: false, waits: false, isHeld: false, canHold: false });

async function tableFor(p, name) {
  const holder = { id: 0, waits: false, levels: [] };
  let is = tableOf(p, name, holder);
  const one = p.tables?.get(name);
  if (is === null && one) { await one.wait; is = one.is; }
  return is ?? null;
}

function answersFor(p, f, level, of, made, given) {
  const was = f?.keys[level];
  return async (need) => {
    let reply;
    if (need.read) { if (world.rowOf(of) === 0) return null; reply = mesher.encode(mesher.lookAt(of, need.read)); }
    else if (need.table !== undefined) reply = mesher.encode(await tableFor(p, need.table));
    else { const [list, key, everyLevel] = need.same; reply = { v: sameAs(p, made, f, was, level, level + 1, of, list, key, everyLevel) }; }
    if (reply) given.set(keyOf(need), reply);
    return reply;
  };
}

function jobFor(p, level, given, isProof) {
  const { off } = p;
  return { with: [...world.world.modules.keys()].map(mesher.mesher.urlOf), url: off.url, name: off.name, attributes: p.shape.attributes, instanceAttributes: p.shape.instanceAttributes, hasSurfaces: off.hasSurfaces, hasTextures: off.hasTextures, lod: level + 1, known: [...given], isProof };
}

async function eligible(p) {
  const { off } = p, url = mesher.mesher.urlOf(desk.registry.files.get(p.file)?.facts.module ?? p.file), module = await mesher.mesher.load(url);
  const name = Object.keys(module).find((key) => module[key] === p.fn);
  const own = desk.registry.files.get(p.file)?.exports, surfaces = p.e.surfaces ?? own?.surfaces ?? lentSurfaces(p), textures = p.e.textures ?? own?.textures;
  if (!name) throw new Error("the mesh is no export of its file");
  if ((surfaces !== undefined && surfaces !== module.surfaces) || (textures !== undefined && textures !== module.textures)) throw new Error("the mesh is lent what another file says");
  Object.assign(off, { url, name, hasSurfaces: surfaces !== undefined, hasTextures: textures !== undefined });
}

function compare(p, level, of, digest, again, then) {
  offload.proofs++; offload.waiting++;
  const done = (is) => { offload.waiting--; landed.push(() => then(is)); };
  const given = new Map(), job = jobFor(p, level, given, true);
  mesher.ask(job, answersFor(p, null, level, of, madeFor(), given), (said) => {
    if (!said.done) return done(said.refuse);
    const theirs = summary(said.done.bytes, said.done);
    if (theirs === digest) return done(null);
    const now = again();
    const why = now !== null && theirs === now ? null : "the worker made other bytes at level " + (level + 1);
    if (why && offload.verify && world.rowOf(of) !== 0) diagnoses(p, level, of, job, said, given).then(() => done(why), (error) => done(why + ", " + String(error?.stack ?? error)));
    else done(why);
  }, true);
}

async function diagnoses(p, level, of, job, said, known) {
  const page = run(p, p.fn, level + 1, of, null, 0), pageBytes = bytesOfMade(page)?.slice(), theirs = said.done.bytes;
  const here = attempt(await mesher.mesher.load(job.url), { ...job, known: [...known] }, new Map(known));
  const hereSays = here.done?.bytes ? summary(here.done.bytes, here.done) : null;
  offload.diagnosed.push({
    path: p.path, level: level + 1, pageBytes: pageBytes?.length ?? null, workerBytes: theirs?.length ?? null,
    firstByte: pageBytes && theirs ? pageBytes.findIndex((byte, i) => byte !== theirs[i]) : null, stride: p.shape.layout.stride,
    pageSays: pageBytes ? summary(pageBytes, page) : null, workerSays: theirs ? summary(theirs, said.done) : null,
    harnessOnPage: hereSays, harnessRefused: here.refuse ?? null, harnessNeeds: here.need ?? null, reads: said.done.reads.map((path) => path.join(".")),
  });
}

function pageSummary(p, level, of) {
  if (world.rowOf(of) === 0) return null;
  const made = run(p, p.fn, level + 1, of, null, 0), bytes = bytesOfMade(made);
  return made.waits || made.fault || !bytes || made.instances.length ? null : summary(bytes, made);
}

function proves1(p, level, of, made) {
  const bytes = bytesOfMade(made); if (!bytes || made.waits || made.fault || made.instances.length > 0) return;
  const digest = summary(bytes, made), off = p.off;
  off.state = "proving"; offload.waiting++;
  eligible(p).then(() => {
    offload.waiting--;
    compare(p, level, of, digest, () => pageSummary(p, level, of), (why) => { if (why) refuses(p, why); else off.state = "trusted"; releases(p); });
  }, (error) => { offload.waiting--; refuses(p, String(error?.message ?? error)); landed.push(() => releases(p)); });
}

function releases(p) {
  for (const [f, level] of p.off.waiting.splice(0)) {
    f.away?.delete(level);
    if (!f.id) continue;
    if (p.off.state === "trusted") sends(f, level); else order(f, level, true);
  }
}

function sends(f, level) {
  const p = f.p, of = f.of; if (world.rowOf(of) === 0) return;
  const made = madeFor(), given = new Map();
  for (const path of p.off.paths) {
    try { const reply = mesher.encode(mesher.lookAt(of, path)); if (reply) given.set(keyOf({ read: path }), reply); } catch {}
  }
  (f.away ??= new Set()).add(level); f.used = desk.frame; f.given = given; offload.sent++; offload.waiting++;
  mesher.ask(jobFor(p, level, given, offload.verify), answersFor(p, f, level, of, made, given), (said) => { offload.waiting--; landed.push(() => lands(f, level, of, made, said, given)); }, false, () => isWanted(f));
}

function stillSame(of, f) {
  if (!f.given) return false;
  for (const [key, reply] of f.given) {
    if (key[0] !== "r") continue;
    let now; try { now = mesher.encode(mesher.lookAt(of, key.slice(1).split("\u0000"))); } catch { return false; }
    if (!now || spoken(now) !== spoken(reply)) return false;
  }
  return true;
}

function lands(f, level, of, made, said, given) {
  const p = f.p; f.away?.delete(level);
  if (!f.id || parts.get(p.path) !== p || world.rowOf(of) === 0 || said.isUnwanted) return;
  if (!said.done) { refuses(p, said.refuse); order(f, level, true); return; }
  let isSame = true;
  p.track.begin(of);
  try {
    for (const path of said.done.reads) {
      const now = mesher.encode(mesher.lookAt(of, path)), had = given.get(keyOf({ read: path }));
      if (!now || !had || spoken(now) !== spoken(had)) { isSame = false; break; }
    }
  } catch { isSame = false; } finally { p.track.stop(); }
  for (const path of said.done.reads) { const key = path.join("\u0000"); if (!p.off.seen.has(key)) { p.off.seen.add(key); p.off.paths.push(path); } }
  if (isSame && offload.verify) {
    const page = pageSummary(p, level, of), name = p.path + "|" + (level + 1), one = offload.compared.get(name) ?? { same: 0, differed: 0, unsaid: 0 };
    if (page === null || !said.done.bytes) one.unsaid++; else if (page === summary(said.done.bytes, said.done)) one.same++; else { one.differed++; offload.differed.push(name); }
    offload.compared.set(name, one);
  }
  if (isSame) { const had = p.track.end(f); if (had && had !== f && had.id) for (const [row, g] of p.rows) if (g === had) give(p, row, f); }
  else for (const [row, g] of [...p.rows, ...(p.awaits ?? [])]) if (g === f) p.dirty.add(row);
  offload.landed++;
  if (!made.kept) {
    if (made.kin) { const { bytes, reads, ms, ...its } = made.kin; Object.assign(made, its); made.bytes = bytes.slice(); }
    else if (made.stock) { made.instances = made.stock.instances; made.solid = made.stock.solid; }
    else { const { bytes, reads, kept, isKept, ...its } = said.done; Object.assign(made, its); made.bytes = bytes; if (!bytes) { sends(f, level); return; } }
    f.keys[level] = made.keys; f.fromWorker = true; f.used = desk.frame; lastBuild = performance.now();
    setLevel(f, level, made);
  }
  handsOver(f);
}

const newOff = () => ({ state: "new", waiting: [], paths: [], seen: new Set() });

function handsOver(f) {
  const { p } = f; if (!p.awaits || f.away?.size) return;
  for (const [row, g] of p.awaits) if (g === f) { p.awaits.delete(row); give(p, row, f); }
}

const isWanted = (f) => f.id > 0 && (f.rows > 0 || f.users.size > 0 || [...(f.p.awaits?.values() ?? [])].includes(f));

function lessAway(p, f, level) {
  if (!mesher.isHired() || f.users.size > 0 || !(p.lods.length > 0 || p.isSlow)) return false;
  const off = (p.off ??= newOff()), last = p.lods.length;
  if (off.state === "refused") return false;
  if (f.away?.has(level)) return true;
  if (off.state === "trusted") { sends(f, level); return true; }
  if (level >= last) return false;
  if (!f.levels[last]) build(f, last);
  if (off.state === "new") { if (!f.holds?.has(last)) return false; holdsFor(f, level); return true; }
  if (off.state !== "proving") return lessAway(p, f, level);
  (f.away ??= new Set()).add(level); off.waiting.push([f, level]); return true;
}

function rechecks() {
  checkedAt = desk.frame;
  const trusted = [...parts.values()].filter((p) => p.off?.state === "trusted" && p.lods.length > 0 && p.rows.size > 0);
  if (trusted.length === 0) return;
  const p = trusted[checkTurn++ % trusted.length], last = p.lods.length, rows = [...p.rows.values()], f = rows[checkTurn % rows.length];
  if (!f.id || world.rowOf(f.of) === 0) return;
  const digest = pageSummary(p, last, f.of); if (digest === null) return;
  offload.rechecks++;
  compare(p, last, f.of, digest, () => pageSummary(p, last, f.of), (why) => {
    if (!why) return;
    refuses(p, why);
    for (const g of p.live) if (g.fromWorker) g.levels.forEach((l, k) => { if (l) { if (l.stock?.name != null) { shares.delete(l.stock.name); l.stock.name = null; } g.keys[k] = undefined; order(g, k); } });
  });
}

function build(f, level) {
  const p = f.p; if (!f.id) return;
  if (p.model !== null) return buildModel(f);
  let of = p.kind === "each" ? f.of : undefined; if (p.kind === "each" && world.rowOf(of) === 0) return;
  if (p.kind === "each" && lessAway(p, f, level)) return;
  let made; if (p.kind === "each") p.track.begin(of); const from = performance.now(); try { made = (p.kind === "each" ? recall(p, f, level) : null) ?? run(p, p.fn, level + 1, of, f, level); } finally { if (p.kind === "each") p.track.stop(); }
  f.used = desk.frame; if (made.isHeld) { holdsFor(f, level); return; } if (made.kept) return;
  if (p.kind === "each" && performance.now() - from >= SLOW_MS) p.isSlow = true;
  if (p.kind === "each" && p.off?.state === "new" && (level >= p.lods.length) && mesher.isHired()) proves1(p, level, of, made);
  else if (p.kind === "each" && !p.off && p.isSlow && mesher.isHired()) { p.off = newOff(); proves1(p, level, of, made); }
  if (p.kind === "each") { const had = p.track.end(f); if (had && had !== f && had.id) for (const [row, g] of p.rows) if (g === had) give(p, row, f); }
  if (p.kind === "each" && shelf.base !== null && !made.keys && !made.waits && !made.fault && made.instances.length === 0 && lastBuild - from >= LEAST_MS) keepRead(p, level + 1, p.track.said(saidOf), made, lastBuild - from);
  setLevel(f, level, made);
}

const NOBODY = Object.freeze({});

function setLevel(f, level, made, corner = null) {
  const { p } = f, stride = p.shape.layout.stride, bytes = made.bytes, was = f.levels[level], again = was !== null;
  const s = made.stock ?? twinOf(f, level, made) ?? stockOf(p, made, corner, stride); s.uses++;
  const l = { stock: s, buffer: s.buffer, count: s.count, get bytes() { return s.bytes; }, set bytes(to) { s.bytes = to; }, solid: s.solid, instances: s.instances, copies: 0, placed: [], reach: s.reach.slice() };
  f.levels[level] = l; layCopies(f, level, corner); freeLevel(was);
  f.made = true; f.version++; if (keptBytes > KEEP_BYTES) lightens();
  finishForm(f); handsOver(f);
  for (const parent of f.users) if (parent.id) for (let k = 0; k < parent.levels.length; k++) if (parent.levels[k]) { layCopies(parent, k, parent.corner ?? null); finishForm(parent); }
  if (p.kind === "each") for (const [row, g] of p.rows) if (g === f) p.told.delete(row);
  if (p.kind !== "chunk") world.emit("meshed", p.fn, p.kind === "each" ? f.of : NOBODY, level + 1, again);
}
function twinOf(f, level, made) {
  if (made.instances.length > 0) return null;
  for (let k = 0; k < f.levels.length; k++) { const s = k === level ? undefined : f.levels[k]?.stock; if (s?.bytes && s.instances.length === 0 && s.solid === made.solid && s.bytes.length === made.bytes.length && isEqual(s.bytes, made.bytes)) return s; }
  return null;
}
const isEqual = (a, b) => { for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false; return true; };
function stockOf(p, made, corner, stride) {
  const { bytes } = made, reach = [0, 0, 0]; extents(reach, bytes, stride);
  const s = { p, buffer: EMPTY, count: bytes.length / stride, size: 0, bytes: null, solid: made.solid, instances: made.instances, reach, uses: 0, name: null, keys: null, born: desk.frame };
  if (s.count > 0) { s.buffer = newId("buffer"); s.size = bytes.length + (-bytes.length & 15); room.held += s.size; desk.engine.draw_buffer(s.buffer, s.size, USE); desk.engine.draw_write(s.buffer, 0, bytes.length & 3 ? padded(bytes) : bytes); if (!corner) { s.bytes = bytes; keptBytes += bytes.length; } weld(s, bytes, stride); }
  if (made.name && !made.waits && !made.fault) { s.name = made.name; s.keys = made.keys; shares.set(s.name, s); }
  return s;
}
function weld(s, bytes, stride) {
  if (desk.registry.isNumbered(s.p.path)) return;
  const more = desk.engine.draw_weld?.(s.buffer, bytes, stride) ?? 0; s.size += more; room.held += more;
}
const padded = (bytes) => { const whole = new Uint8Array((bytes.length + 3) & ~3); whole.set(bytes); return whole; };
function lightens() { for (const f of forms.values()) { if (keptBytes < KEEP_BYTES * 0.8) return; for (const l of f.levels) if (l?.stock?.bytes && l.bytes.length > 65536) { keptBytes -= l.bytes.length; l.bytes = null; } } }

function layCopies(f, level, corner) {
  const l = f.levels[level], rows = [], blocks = []; let size = 0; for (let k = 0; k < 3; k++) l.reach[k] = Math.max(l.reach[k], 0);
  const lays = (part, form, copies, given, shape) => {
    const stride = shape.copy.stride, count = copies.length / 10, w = new Bytes(Math.max(64, count * stride));
    for (let i = 0; i < count; i++) { const o = i * stride, at = o >> 2; for (let k = 0; k < 10; k++) w.f32[at + k] = copies[10 * i + k]; if (corner) for (let k = 0; k < 3; k++) w.f32[at + k] += corner[k]; if (given) shape.copies(w, o, given[i]); }
    rows.push([level, part, form, 0, size, stride, count]); blocks.push(w.u8.subarray(0, count * stride)); size += count * stride;
  };
  const deep = (one, copies, given, depth) => {
    if (depth > 8) throw new Error(f.p.path + ": its meshes stand each other without end");
    const child = one.to, g = one.model !== undefined ? modelForm(child, one.model) : child.kind === "one" ? child.one : null;
    if (!child.isCopied) { child.isCopied = true; child.news = true; }
    if (!g) throw new Error(f.p.path + ": m.instance: " + child.path + " reads its thing, so it has no one mesh to stand");
    if (child.name !== "" && !child.placed && child.kind === "one") { child.placed = true; if (!child.isHidden && child.source.property === null) { child.isHidden = true; declare(child); child.news = true; } }
    g.users.add(f); const at = Math.min(level, g.levels.length - 1); if (!g.levels[at]) build(g, at); const inner = g.levels[at]; if (!inner) return;
    const far = g.reach; for (let i = 0; i < copies.length; i += 10) { const r = Math.hypot(far[0] * copies[i + 7], far[1] * copies[i + 8], far[2] * copies[i + 9]); for (let k = 0; k < 3; k++) l.reach[k] = Math.max(l.reach[k], Math.abs(copies[i + k]) + r); }
    if (child.blend || inner.subs?.some((s) => s.look.blend)) f.p.mixes = true;
    if (inner.subs) for (const s of inner.subs) lays(subOf(child, s).id, subOf(child, s).form, copies, null, child.shape); else if (inner.count > 0) lays(child.id, g.id, copies, given, child.shape);
    for (const next of inner.instances) { const all = [], more = []; for (let i = 0; i < copies.length; i += 10) for (let j = 0; j < next.copies.length; j += 10) { all.push(...compose(copies, i, next.copies, j)); more.push(next.given[j / 10] ?? NONE); } deep(next, all, more, depth + 1); }
  };
  try { for (const one of l.instances) deep(one, one.copies, one.given, 0); } catch (error) { tell(error, f.p.path); }
  if (l.subs) for (const s of l.subs) { const sub = subOf(f.p, s); if (sub.blend) f.p.mixes = true; rows.push([level, sub.id, sub.form, LONE, 0, 0, 1]); }
  if (l.copies) { dropId("buffer", l.copies); l.copies = 0; }
  if (size > 0) { l.copies = newId("buffer"); const all = new Uint8Array(size); let o = 0; for (const b of blocks) { all.set(b, o); o += b.length; } desk.engine.draw_buffer(l.copies, size + (-size & 15), USE); desk.engine.draw_write(l.copies, 0, all); for (const r of rows) if (r[3] === 0) r[3] = l.copies; }
  l.placed = rows;
}
function compose(a, i, b, j) {
  const o = [0, 0, 0, 0, 0, 0, 0, a[i + 7] * b[j + 7], a[i + 8] * b[j + 8], a[i + 9] * b[j + 9]]; place(a, i, b[j], b[j + 1], b[j + 2], o, 0);
  const [x, y, z, w] = [a[i + 3], a[i + 4], a[i + 5], a[i + 6]], [p, q, r, s] = [b[j + 3], b[j + 4], b[j + 5], b[j + 6]];
  o[3] = w * p + x * s + y * r - z * q; o[4] = w * q - x * r + y * s + z * p; o[5] = w * r + x * q - y * p + z * s; o[6] = w * s - x * p - y * q - z * r; return o;
}

function finishForm(f) {
  const reach = [1e-4, 1e-4, 1e-4]; for (const l of f.levels) if (l) for (let k = 0; k < 3; k++) reach[k] = Math.max(reach[k], l.reach[k]); f.reach = reach; const far = Math.hypot(...reach); if (far > 0.001) f.p.known = Math.max(f.p.known ?? 0, far);
  const levels = new Uint32Array(3 * f.levels.length); f.levels.forEach((l, k) => { if (l) levels.set([l.buffer, 0, l.count], 3 * k); });
  desk.forms++; desk.engine.draw_form(f.id, new Float32Array(reach), levels, new Uint32Array(f.levels.flatMap((l) => l?.placed.flat() ?? [])));
}

function subOf(p, s) {
  let sub = p.subs.get(s.key);
  if (!sub) {
    sub = { id: newId("part"), form: s.form, look: s.look, blend: p.blend || s.look.blend, owner: p }; p.subs.set(s.key, sub); p.news = true; desk.engine.draw_part(sub.id, "", -1, 0, HIDDEN | (sub.blend ? BLENDED : 0), 0);
  }
  return sub;
}

function buildModel(f) {
  const { p } = f, path = f.path ?? (typeof p.model === "function" ? null : joinPath(p.file, p.model));
  if (path === null) { const of = f.of; if (world.rowOf(of) === 0) return; let to = null; p.track.begin(of); try { to = p.model(of, detailOf(p.file)); } catch (error) { tell(error, p.path); } finally { p.track.stop(); } p.track.end(f); if (!to) { f.levels[0] = { buffer: EMPTY, count: 0, bytes: null, solid: 0, instances: [], copies: 0, placed: [], reach: [0, 0, 0] }; finishForm(f); return; } f.path = joinPath(p.file, to); }
  else f.path = path;
  const model = modelOf(f.path); if (model.is === null) { model.forms.add(f); return; } if (model.is === false) { f.levels[0] ??= { buffer: EMPTY, count: 0, bytes: null, solid: 0, instances: [], copies: 0, placed: [], reach: [0, 0, 0] }; finishForm(f); return; }
  const own = desk.registry.world.files.get(p.path).items.has("fragment"), m = model.is, l = { buffer: EMPTY, count: m.count, bytes: m.bytes, solid: Infinity, instances: [], copies: 0, placed: [], reach: m.reach.slice(), subs: null, model: m };
  if (own) l.buffer = m.buffer; else { l.subs = m.subs; l.buffer = m.none; }
  f.levels[0] = l; layCopies(f, 0, null); f.made = true; f.version++;
  const reach = l.reach; f.reach = reach.slice(); desk.forms++; desk.engine.draw_form(f.id, new Float32Array(reach), new Uint32Array([own ? l.buffer : EMPTY, 0, own ? l.count : 0]), new Uint32Array(l.placed.flat()));
  for (const parent of f.users) if (parent.id) for (let k = 0; k < parent.levels.length; k++) if (parent.levels[k]) { layCopies(parent, k, parent.corner ?? null); finishForm(parent); }
  world.emit("meshed", f.path, p.kind === "each" ? f.of : NOBODY, 1, false);
}
onModel(modelCame);
function modelCame(model) { for (const f of model.forms) if (f.id) order(f, 0, true); model.forms.clear(); }

function order(f, level, first = false) { const key = f.id * 16 + level; if (ordered.has(key)) return; ordered.add(key); const job = { f, level, key }; if (first) jobs.push(job); else jobs.unshift(job); }
const ordered = new Set();

function give(p, row, f) {
  const was = p.rows.get(row); if (was === f) return; if (was) { was.rows--; was.used = desk.frame; } p.rows.set(row, f); f.rows++; f.used = desk.frame; p.told.delete(row); if (world.rowOf(f.of) === 0) f.of = memory.thingAt(row); desk.engine.draw_give(p.id, row, f.id);
}
function take(p, row) { p.awaits?.delete(row); const was = p.rows.get(row); p.rows.delete(row); p.readers.forgets(row); p.unsure.delete(row); p.told.delete(row); if (was) { was.rows--; desk.engine.draw_give(p.id, row, 0); } }

const spot = new Float64Array(4);
function levelOf(p, row) {
  const last = p.lods.length; if (last === 0) return 0; const eyes = desk.eyes; if (eyes.length === 0) return 0; if (!memory.worldPlace(row, spot)) return last;
  const size = memory.thingAt(row)?.size, reach = p.reach > 0 && p.reach < Infinity ? p.reach : (p.known ?? 1), long = reach * (size ? Math.max(size.x, size.y, size.z) : 1); let level = last;
  for (const e of eyes) if (e.space === spot[0]) { const wide = (2 * long * e.scale) / Math.max(1e-3, Math.hypot(spot[1] - e.at[0], spot[2] - e.at[1], spot[3] - e.at[2]) - long); let k = 0; while (k < last && wide < p.lods[k]) k++; level = Math.min(level, k); }
  return Math.min(last, level + room.coarser);
}
const isIdle = (f) => f.rows === 0 && !f.away?.size && f.users.size === 0 && !f.isChunk && f.p.kind === "each" && desk.frame - f.used > 120;
const bytesIn = (f) => f.levels.reduce((sum, l) => sum + (l?.stock ? l.stock.size / l.stock.uses : 0), 0);
function trim() {
  const upTo = room.most * 0.85; room.trimmed++;
  for (const f of [...forms.values()].filter(isIdle).sort((a, b) => a.used - b.used)) { if (room.held <= upTo) return; dropForm(f); }
  const loose = [];
  for (const p of parts.values()) if (p.kind === "each" && p.lods.length > 0) {
    const needs = new Map(); for (const [row, f] of p.rows) needs.set(f, Math.min(needs.get(f) ?? p.lods.length, levelOf(p, row)));
    for (const [f, need] of needs) { if (f.users.size > 0 || !f.levels.some((l, k) => l && k >= need)) continue; f.levels.forEach((l, k) => { if (l?.stock?.size > 0 && k < need && desk.frame - (f.asked?.[k] ?? -Infinity) > ASKED_FRAMES) loose.push({ f, k, over: need - k, size: l.stock.size }); }); }
  }
  loose.sort((a, b) => b.over - a.over || b.size - a.size);
  for (const { f, k } of loose) { if (room.held <= upTo) return; freeLevel(f.levels[k]); f.levels[k] = null; f.keys[k] = undefined; finishForm(f); }
  if (room.held <= room.most || room.coarser >= 4 || jobs.length > 0) return;
  room.coarser++; for (const p of parts.values()) if (p.kind === "each" && p.lods.length > 0) for (const [row, f] of p.rows) { const k = levelOf(p, row); f.asked = null; if (!f.levels[k]) order(f, k); }
}
export function relieve() {
  room.most = Math.max(48 * MIB, Math.min(room.most, room.held) / 2); if (room.coarser < 4) room.coarser++;
  for (const f of [...forms.values()]) { if (!f.id) continue; if (isIdle(f)) { dropForm(f); continue; }
    f.levels.forEach((l, k) => { if (!l?.stock || l.stock.buffer === EMPTY || desk.frame - l.stock.born > FRESH_FRAMES) return; if (l.stock.name !== null) { shares.delete(l.stock.name); l.stock.name = null; } if (f.isChunk) { f.p.chunks.renew(f); return; } freeLevel(l); f.levels[k] = null; f.keys[k] = undefined; finishForm(f); order(f, f.p.kind === "each" ? Math.min(f.p.lods.length, k + 1) : k); });
  }
  trimAt = 0;
}
function restAll(set) { const all = [...set]; set.clear(); for (const fn of all) try { fn(); } catch (error) { tell(error, "a mesh at rest"); } }
function nears(p, budget) {
  if (p.dirty.size === 0) return true;
  const rows = [...p.dirty];
  if (rows.length > 1 && desk.eye) { const e = desk.eye; for (const row of rows) p.far.set(row, memory.worldPlace(row, spot) ? (spot[0] !== e.space ? 1e18 : (spot[1] - e.at[0]) ** 2 + (spot[2] - e.at[1]) ** 2 + (spot[3] - e.at[2]) ** 2) : 0); rows.sort((a, b) => p.far.get(a) - p.far.get(b)); p.far.clear(); }
  for (const row of rows) {
    const thing = memory.thingAt(row); if (thing === null || !memory.has(p.prop.id, row)) { p.dirty.delete(row); take(p, row); continue; }
    const { track, readers } = p, wanted = p.awaits?.get(row); if (wanted?.id && wanted.away?.size && stillSame(thing, wanted)) { p.dirty.delete(row); continue; }
    readers.met.clear(); let f = track.find(thing, track.isForeign ? readers.met : null);
    if (f === null || f.id === 0) {
      if (!budget.has()) return false;
      if (p.rows.has(row) && p.fn) world.emit("mesh", p.fn, thing);
      const level = levelOf(p, row), last = p.lods.length, isMany = p.dirty.size > MANY && level < last; f = newForm(p); f.of = thing; build(f, isMany ? last : level); if (isMany && !f.levels[level] && !f.holds?.has(level)) order(f, level);
      readers.met.clear(); if (track.isForeign && track.find(thing, readers.met) !== f) { p.unsure.add(row); readers.met.clear(); }
      if (f.away?.size) p.unsure.delete(row); else p.unsure.delete(row);
    } else p.unsure.delete(row);
    p.dirty.delete(row); if (f.away?.size) (p.awaits ??= new Map()).set(row, f); else p.awaits?.delete(row);
    if (!f.away?.size || !p.rows.has(row)) give(p, row, f); if (track.isForeign) readers.says(row);
  }
  return true;
}

const kinds = new Map(), rowKinds = new Map(), OF_NONE = [];
export function partsOf(thing) {
  const row = world.rowOf(thing); if (row <= 0) return OF_NONE; let key = "";
  for (const [prop, set] of byProp) if (set.size > 0 && memory.has(prop.id, row)) key += prop.id + ",";
  if (key === "") return OF_NONE; let list = kinds.get(key);
  if (!list) { list = []; for (const [prop, set] of byProp) if (set.size > 0 && memory.has(prop.id, row)) for (const p of set) if (!p.isHidden) list.push(shownPart(p)); kinds.set(key, list); }
  return list;
}
const shownPart = (p) => (p.shown ??= { property: p.property, mesh: p.fn ?? undefined, model: p.model ?? undefined, pointerEvents: p.e.pointerEvents, third: p.kind === "each", lods: p.e.lods, vertexCount: p.e.vertexCount, attributes: p.e.attributes, blend: p.e.pipeline?.blend });

const versions = new Map(); let landWaited = false;
export function settleMeshes(budget) {
  const from = performance.now(); try { settleAll(budget); } finally { desk.meshMs = performance.now() - from; }
}
function settleAll(budget) {
  const watched = new Map();
  for (const [prop, set] of byProp) if (set.size) watched.set(prop, [...set].filter((p) => p.kind === "each"));
  for (const p of parts.values()) if (p.kind === "each") { p.far ??= new Map(); for (const prop of p.track.props) { let list = watched.get(prop); if (!list) watched.set(prop, (list = [])); if (!list.includes(p)) list.push(p); } }
  const chunked = [...parts.values()].filter((p) => p.chunks); for (const p of chunked) for (const prop of p.chunks.asked.keys()) if (!watched.has(prop)) watched.set(prop, []);
  const changed = [];
  for (const [prop, list] of watched) {
    memory.eachMark(prop, MARK_MESH, (row) => {
      for (const p of list) { if (p.track.isForeign) { for (const r of p.readers.by.get(row) ?? OF_NONE) p.dirty.add(r); for (const r of p.unsure) p.dirty.add(r); } if (memory.has(p.prop.id, row)) p.dirty.add(row); }
      if (byProp.has(prop)) kindOf(row);
      for (const p of chunked) if (p.chunks.asked.has(prop)) changed.push([p.chunks, prop, row]);
    });
    const version = memory.versionOf(prop); if (versions.get(prop) === version) continue; versions.set(prop, version);
    if (byProp.has(prop)) for (const row of rowKinds.keys()) if (rowKinds.get(row).props.has(prop) && !memory.has(prop.id, row)) kindOf(row);
    for (const p of list) if (p.prop === prop) for (const row of p.rows.keys()) if (!memory.has(prop.id, row)) take(p, row);
    for (const p of chunked) if (p.chunks.asked.has(prop)) p.chunks.gone(prop);
  }
  for (const [chunks, prop, row] of changed) chunks.changed(prop, row);
  for (const p of parts.values()) if (p.kind === "each") { if (p.track.isLoose && desk.frame % 8 === 0) for (const row of p.rows.keys()) p.dirty.add(row); nears(p, budget); }
  const isLate = !budget.has() && !landWaited, land = new Budget(Math.max(1, (budget.end - performance.now()) / 2)); landWaited = isLate; for (const p of chunked) p.chunks.settle(land, isLate);
  while (jobs.length > 0 && budget.has()) { const job = jobs.pop(); ordered.delete(job.key); if (job.f.id * 16 + job.level === job.key) build(job.f, job.level); }
  while (asked.length > 0 && budget.has()) asked.shift()();
  while (landed.length > 0 && budget.has()) landed.shift()();
  if (drawnHearers.length) tellDrawn();
  if (desk.frame % 120 === 0) sweep(); if (room.held > room.most && desk.frame - trimAt >= TRIM_FRAMES) { trimAt = desk.frame; trim(); }
  desk.owed = jobs.length + asked.length + holding.size + offload.waiting + landed.length + [...parts.values()].reduce((n, p) => n + p.dirty.size + (p.chunks?.owed ?? 0), 0);
  if (desk.owed === 0 && restsSoon.size > 0) restAll(restsSoon); if (restsLater.size > 0 && performance.now() - lastBuild > REST_MS) restAll(restsLater);
  if (jobs.length === 0 && offload.waiting === 0 && budget.has() && desk.frame - checkedAt >= offload.every) rechecks();
  if (desk.owed === 0 && shelf.proofs.size > 0 && performance.now() - lastBuild > PROOF_MS) proves();
}
export function afterSee() {
  const list = desk.engine.draw_wanted();
  for (let i = 0; i < list.length; i += 3) { const f = forms.get(list[i + 1]); if (!f || f.isChunk) continue; const level = Math.min(list[i + 2] + (f.p.kind === "each" ? room.coarser : 0), f.levels.length - 1); (f.asked ??= [])[level] = desk.frame; if (!f.levels[level] && !f.holds?.has(level) && !f.away?.has(level)) order(f, level); }
}

function kindOf(row) {
  const thing = memory.thingAt(row), now = thing ? partsOf(thing) : OF_NONE, was = rowKinds.get(row); if (was && was.is === now && was.thing === thing) return;
  if (now === OF_NONE) rowKinds.delete(row); else { const props = new Set(); for (const [prop, set] of byProp) if (set.size && memory.has(prop.id, row)) props.add(prop); rowKinds.set(row, { is: now, thing, props }); }
  if (thing && world.isHeard("kind")) world.emit("kind", thing);
}

function tellDrawn() {
  for (const p of parts.values()) {
    if (p.kind !== "each" || !(p.isReady || p.isLost)) continue;
    for (const [row, f] of p.rows) {
      const at = p.isLost ? -1 : f.levels.findIndex((l) => l && (l.count > 0 || l.placed.length > 0)) + 1; if (at === 0 || p.told.get(row) === at) continue; p.told.set(row, at);
      const thing = memory.thingAt(row); for (const h of drawnHearers) if (h.path === null || h.path === p.property || h.path === p.path || "lib/" + h.path === p.path) h.hear([p.fn, thing, at]);
    }
  }
}

function sweep() {
  for (const p of parts.values()) {
    if (p.kind !== "each") continue;
    const idle = [...p.live].filter((f) => f.rows === 0 && !f.away?.size && f.users.size === 0 && desk.frame - f.used > 120).sort((a, b) => a.used - b.used);
    let spare = idle.reduce((sum, f) => sum + bytesIn(f), 0); for (let k = 0; k < idle.length && (idle.length - k > SPARE_FORMS || spare > SPARE_BYTES); k++) { spare -= bytesIn(idle[k]); dropForm(idle[k]); }
  }
  let kept = 0; const old = desk.frame - READ_FRAMES; for (const one of numbers.values()) kept += one.model ? 0 : one.bytes.length;
  for (const [n, one] of numbers) { if (numbers.size <= 4096 && kept <= SPARE_BYTES) break; if (one.model || one.at > old) continue; kept -= one.bytes.length; numbers.delete(n); }
}

const asked = [];
export function meshNumber(mesh, of, lod) {
  return new Promise((done, fails) => asked.push(() => { try { numbered(mesh, of, lod, done); } catch (error) { tell(error, "gpu.mesh"); fails(error); } }));
}
const numberOf = (one) => { if (one.count === 0 && one.instances.length === 0) return 0; const n = ++lastNumber; one.at = desk.frame; numbers.set(n, one); return n; };
const bares = new WeakMap();
function bareOf(mesh) {
  let p = bares.get(mesh); if (p) return p; let path = "gpu.mesh", e = {};
  for (const its of world.world.modules.values()) if (Object.values(its.exports ?? {}).includes(mesh)) { path = its.path; e = its.exports; break; }
  bares.set(mesh, (p = { path, file: path === "gpu.mesh" ? "" : path, shape: shapeOf(e.attributes, e.instanceAttributes), fn: mesh, e, kind: "bare", lods: [] })); return p;
}
function numbered(mesh, of, lod, done, turn = 0, own = null) {
  const from = lod, again = () => void setTimeout(() => asked.push(() => numbered(mesh, of, from, done, turn + 1, f)), 100);
  let p, f = own; const isChunk = of !== null && typeof of === "object" && of !== undefined && typeof of.size === "number";
  if (typeof mesh === "string") {
    if (/\.glb(\?|$)/.test(mesh)) { const model = modelOf(mesh); const is = () => done(model.is ? (model.number ??= numberOf({ shape: shapeOf(MODEL), bytes: model.is.bytes, count: model.is.count, solid: Infinity, instances: [], reach: model.is.reach, model: model.is })) : 0); return model.is === null ? void model.calls.push(is) : is(); }
    p = parts.get(mesh) ?? parts.get("lib/" + mesh) ?? parts.get(mesh + ".js"); if (!p?.fn) throw new Error('gpu.mesh("' + mesh + '"): no file of that path exports a mesh');
  } else if (typeof mesh === "function") p = byMesh.get(mesh) ?? bareOf(mesh); else return done(0);
  const isAny = lod === undefined; if (isAny) lod = 1;
  if (isChunk || p.kind === "bare" || p.kind === "chunk") {
    const chunk = isChunk ? { ...of } : of; if (isChunk) chunk.given = world.emit("given", p.fn, chunk, lod, undefined);
    const holder = { waits: false, keys: [], levels: [null] }, made = run(p, p.fn, lod, chunk, holder, 0); if (made.waits && turn < 100) return again(); return done(numberOf(standing(p, made, null)));
  }
  if (p.kind === "each") {
    if (world.rowOf(of) === 0) { if (!of) { const made = run(p, p.fn, lod, of, null, 0); return done(numberOf(standing(p, made, null))); } return done(0); }
    f = p.track.find(of) ?? p.rows.get(world.rowOf(of)) ?? own; if (f === null || f.id === 0) { f = newForm(p); f.of = of; build(f, isAny ? levelOf(p, world.rowOf(of)) : Math.min(Math.max(lod - 1, 0), p.lods.length)); }
  } else f = p.one;
  f.used = desk.frame; if (isAny) { const at = f.levels.findIndex(Boolean); lod = (at < 0 ? (p.kind === "each" ? levelOf(p, world.rowOf(of)) : 0) : at) + 1; }
  if (lod === 0 || lod > f.levels.length) { if (p.fn.length > 1 && lod !== 1 && lod === 0) { const made = run(p, p.fn, lod, p.kind === "each" ? of : undefined, null, 0); return done(numberOf(standing(p, made, null))); } lod = f.levels.length; }
  if (!f.levels[lod - 1] && !f.holds?.has(lod - 1)) build(f, lod - 1); const l = f.levels[lod - 1]; if (!l) return f.holds ? again() : done(0);
  if (f.waits) return again();
  if (l.number && numbers.has(l.number)) { numbers.get(l.number).at = desk.frame; return done(l.number); }
  if (!l.bytes && l.count > 0) { const made = run(p, p.fn, lod, p.kind === "each" ? of : undefined, null, 0); l.bytes = made.bytes; keptBytes += made.bytes.length; }
  l.number = numberOf(standing(p, l, f)); done(l.number);
}
function standing(p, l, f) { const reach = [0, 0, 0]; extents(reach, l.bytes ?? new Uint8Array(0), p.shape.layout.stride); return { shape: p.shape, bytes: l.bytes ?? new Uint8Array(0), count: (l.bytes?.length ?? 0) / p.shape.layout.stride, solid: l.solid, instances: l.instances, reach: f?.levels.find((x) => x === l) ? l.reach : reach, f }; }

export function readMesh(n) {
  const one = numbers.get(n); if (!one) return null;
  const at = read(one.shape, one.bytes, "at", one.solid), got = { vertices: at, instances: one.instances.filter((i) => (i.solid ?? Infinity) > 0).map((i) => [i.model ?? i.mesh, new Float32Array(i.solid === undefined ? i.seven : i.seven.slice(0, 7 * i.solid))]) };
  for (const lane of one.shape.lanes) { const is = read(one.shape, one.bytes, lane.name, one.solid); if (is !== undefined && got[lane.name] === undefined) got[lane.name] = is; }
  if (one.model) got.slots = one.model.slots; return got;
}
export const reachOf = (n) => { const one = numbers.get(n); return one ? one.reach.map((r) => 2 * r) : null; };

const overlaps = (a, b) => a[0] === b[0] && a[1] <= b[4] && a[4] >= b[1] && a[2] <= b[5] && a[5] >= b[2] && a[3] <= b[6] && a[6] >= b[3];
class Chunks {
  constructor(p) { this.p = p; this.side = p.e.chunkSize ?? CHUNK; this.reach = NEAR * Math.max(1, Math.floor(p.e.lodBias ?? 1)); this.all = new Set(); this.tops = new Map(); this.turn = 0; this.asked = new Map(); this.boxes = new Map(); this.seeded = new Set(); this.owed = 0; this.laid = new Float64Array(0); this.due = []; this.turns = 0; this.at = null; }
  clear() { for (const c of this.all) this.drop(c); this.all.clear(); this.tops.clear(); }
  renew(f) { for (const c of this.all) if (c.f === f) { c.stale = true; if (c.holder) c.holder.keys = []; this.news = true; } }
  drop(c) { if (c.f) dropForm(c.f); world.emit("meshed", this.p.fn, c.of, undefined, false); }

  chunk(space, x, y, z, ring, up, nth) {
    const size = this.side * 2 ** ring, c = { ring, up, nth, kids: null, wanted: 0, seen: 0, of: { space, x: x * size, y: y * size, z: z * size, size, given: undefined }, f: null, isBuilt: false, stale: true, used: 0, asks: [], number: 0 };
    this.all.add(c); return c;
  }
  top(space, x, y, z) { const key = space + " " + x + " " + y + " " + z; let c = this.tops.get(key); if (!c) this.tops.set(key, (c = this.chunk(space, x, y, z, RINGS, null, key))); return c; }
  forgetsChunk(c) { this.all.delete(c); if (c.up) c.up.kids[c.nth] = null; else this.tops.delete(c.nth); this.drop(c); }

  settle(budget, isLate = false) {
    const { p } = this, foci = desk.eyes.map((e) => ({ space: e.space, at: e.at, drawn: true })); for (const a of desk.ahead ?? []) foci.push(a);
    const step = this.side / 4, at = foci.map((f) => [f.space, ...f.at.map((v) => Math.floor(v / step))].join(" ")).join("|");
    if (at !== this.at || this.news) {
      this.at = at; this.news = false; const items = [], due = [], turn = ++this.turn, top = this.side * 2 ** RINGS;
      for (const f of foci) {
        const [a, b, c] = f.at.map((v) => Math.floor(v / top));
        for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) for (let k = -1; k <= 1; k++) {
          if (this.away(f, a + i, b + j, c + k, top) > this.reach * top) continue;
          const from = items.length; if (!this.cut(f, this.top(f.space, a + i, b + j, c + k), a + i, b + j, c + k, due, items) || !f.drawn) items.length = from;
          let to = from; for (let n = from; n < items.length; n++) if (items[n].seen !== turn) { items[n].seen = turn; items[to++] = items[n]; } items.length = to;
        }
      }
      this.due = due.sort((a, b) => b.first - a.first || (a.c.ring !== b.c.ring && (a.cover || b.cover) ? b.c.ring - a.c.ring : a.far - b.far)); this.lay(items);
      for (const c of this.all) if (c.wanted !== turn && desk.frame - c.used > 240) this.forgetsChunk(c);
    }
    let made = 0; while (!isLate && this.due.length > 0 && budget.has()) {
      const next = this.turns++ % 2 === 0 ? 0 : Math.max(0, this.due.findIndex((d) => !d.c.isBuilt)), [{ c }] = this.due.splice(next, 1); if (!c.stale) continue;
      const was = c.f, wasBuilt = c.isBuilt, wasFar = c.far; this.make(c); made++; if (!wasBuilt || c.stale || c.f !== was || c.far !== wasFar) this.news = true;
    }
    this.owed = this.due.length;
  }

  away(f, x, y, z, size) { const [a, b, c] = f.at, i = Math.max(x * size - a, 0, a - (x + 1) * size), j = Math.max(y * size - b, 0, b - (y + 1) * size), k = Math.max(z * size - c, 0, c - (z + 1) * size); return Math.sqrt(i * i + j * j + k * k); }

  cut(f, c, x, y, z, due, items) {
    const { ring } = c, size = this.side * 2 ** ring, away = this.away(f, x, y, z, size), splits = ring > 0 && away < this.reach * (size / 2);
    c.used = desk.frame; c.wanted = this.turn; if (c.stale) due.push({ c, far: away, first: c.isBuilt && !splits ? 2 : 1, cover: splits });
    if (!splits) { if (c.isBuilt) items.push(c); return c.isBuilt; }
    const from = items.length, kids = (c.kids ??= [null, null, null, null, null, null, null, null]); let whole = true;
    for (let n = 0; n < 8; n++) { const i = 2 * x + (n & 1), j = 2 * y + ((n >> 1) & 1), k = 2 * z + (n >> 2); if (!this.cut(f, (kids[n] ??= this.chunk(f.space, i, j, k, ring - 1, c, n)), i, j, k, due, items)) whole = false; }
    if (!whole && c.isBuilt) { items.length = from; items.push(c); } return true;
  }

  lay(items) {
    const rows = []; for (const c of items) if (c.f) rows.push(c.f.id, c.of.space, c.middle[0], c.middle[1], c.middle[2], c.far);
    if (alike(rows, this.laid)) return; this.laid = Float64Array.from(rows); desk.engine.draw_part_lay(this.p.id, this.laid.slice());
  }

  make(c) {
    const { p } = this, chunk = c.of, asks = [], had = world.world.onAsked, half = chunk.size / 2, box = [chunk.space, chunk.x, chunk.y, chunk.z, chunk.x + chunk.size, chunk.y + chunk.size, chunk.z + chunk.size];
    world.world.onAsked = (region, names) => { asks.push({ region, names }); };
    let made; const again = c.isBuilt, holder = (c.holder ??= { waits: false, keys: [], levels: [null] }); holder.asks = asks;
    if (again) world.emit("mesh", p.fn, chunk);
    try { chunk.given = world.emit("given", p.fn, chunk, 1, (pad) => { for (const a of asks) if (a.region) { const by = pad * chunk.size; a.region = [a.region[0], a.region[1] - by, a.region[2] - by, a.region[3] - by, a.region[4] + by, a.region[5] + by, a.region[6] + by]; } }); made = run(p, p.fn, 1, chunk, holder, 0); }
    finally { world.world.onAsked = had; }
    c.stale = false; c.isBuilt = true; this.forget(c); c.asks = asks.map((a) => ({ box: a.region ?? null, names: a.names }));
    for (const a of c.asks) { const key = a.names.join(); for (const name of a.names.length ? a.names : ["at"]) { const prop = memory.byName.get(name); if (!prop) continue; let groups = this.asked.get(prop); if (!groups) { this.asked.set(prop, (groups = new Map())); memory.eachMark(prop, MARK_MESH, () => {}); } let group = groups.get(key); if (!group) groups.set(key, (group = { names: a.names, asks: new Map() })); let boxes = group.asks.get(c); if (!boxes) group.asks.set(c, (boxes = [])); boxes.push(a.box); } }
    for (const a of c.asks) this.seed(a.names.length ? a.names : ["at"]);
    if (made.waits) c.stale = true;
    if (made.kept) return;
    if (made.bytes.length === 0 && made.instances.length === 0) { if (c.f) { dropForm(c.f); c.f = null; } holder.levels[0] = {}; if (again) world.emit("meshed", p.fn, chunk, 1, again); return; }
    const stride = p.shape.layout.stride, f32 = new Float32Array(made.bytes.buffer), step = stride >> 2; let far = 0;
    for (let i = 0; i < f32.length; i += step) { const dx = Math.abs(f32[i] - half), dy = Math.abs(f32[i + 1] - half), dz = Math.abs(f32[i + 2] - half), d = dx * dx + dy * dy + dz * dz; if (d > far) far = d; f32[i] += chunk.x; f32[i + 1] += chunk.y; f32[i + 2] += chunk.z; }
    for (const one of made.instances) far = Math.max(far, (half * 2) ** 2 * 3);
    c.middle = [chunk.x + half, chunk.y + half, chunk.z + half]; c.far = Math.sqrt(far) + 0.01;
    if (!c.f) { c.f = newForm(p); c.f.isChunk = true; } c.f.corner = [chunk.x, chunk.y, chunk.z]; setLevel(c.f, 0, made, c.f.corner); holder.levels[0] = c.f.levels[0];
    world.emit("meshed", p.fn, chunk, 1, again);
  }

  forget(c) { for (const a of c.asks) { const key = a.names.join(); for (const name of a.names.length ? a.names : ["at"]) this.asked.get(memory.byName.get(name))?.get(key)?.asks.delete(c); } }

  seed(names) {
    const key = names.join(); if (this.seeded.has(key)) return; this.seeded.add(key); const props = names.map((n) => memory.byName.get(n)); if (props.some((p) => !p)) return;
    memory.eachRow(props[0], (row) => { if (!props.every((p) => memory.has(p.id, row)) || props.every((p) => this.boxes.get(p)?.has(row))) return; const box = this.boxOf(row, true); if (box) for (const p of props) { let its = this.boxes.get(p); if (!its) this.boxes.set(p, (its = new Map())); its.set(row, box); } });
  }
  holds(names, prop, row) { return names.length === 0 || (names.includes(prop.name) && names.every((n) => { const p = memory.byName.get(n); return p === prop || (p && (memory.has(p.id, row) || this.boxes.get(p)?.has(row) === true)); })); }

  boxOf(row, came) {
    const thing = memory.thingAt(row); if (!thing || !memory.worldPlace(row, spot)) return null;
    const told = world.isHeard("bears") ? world.emit("bears", thing, came) : undefined; if (told) return told.length === 7 ? [...told] : [spot[0], ...told];
    const size = thing.size, r = size ? Math.hypot(size.x, size.y, size.z) / 2 : 0; return [spot[0], spot[1] - r, spot[2] - r, spot[3] - r, spot[1] + r, spot[2] + r, spot[3] + r];
  }
  changed(prop, row) {
    let its = this.boxes.get(prop); if (!its) this.boxes.set(prop, (its = new Map())); const was = its.get(row), now = this.boxOf(row, was === undefined); if (now) its.set(row, now); else its.delete(row); this.stirs(prop, row, was, now);
  }
  gone(prop) { const its = this.boxes.get(prop); if (its) for (const [row, box] of its) if (!memory.has(prop.id, row)) { its.delete(row); this.stirs(prop, row, box, null); } }
  stirs(prop, row, was, now) {
    if (!was && !now) return;
    for (const { names, asks } of this.asked.get(prop)?.values() ?? []) {
      if (asks.size === 0 || !this.holds(names, prop, row)) continue;
      for (const [c, boxes] of asks) if (!c.stale && boxes.some((box) => box === null || (was && overlaps(box, was)) || (now && overlaps(box, now)))) { c.stale = true; this.news = true; }
    }
  }
}
