import { site } from "../device/site.mjs";
import { rowOf } from "../core/memory.mjs";

const MIB = 1048576, BATCH = 2 * MIB, MOST_BATCHES = 24, REST_MS = 3000, OPEN_MS = 800, DEEPEST = 6, EASY_MS = 12, PACK_MS = 4;
export const LEAST_MS = 0.7, MOST_KEPT = 64 * MIB;
const STORES = ["facts", "links", "meshes"];
export const shelf = { base: null, meshes: new Map(), kept: 0, waiting: new Map(), waitingBytes: 0, linkBatches: 0, taken: 0, isFull: false, at: 0, links: null, trees: new Map(), loose: new Set(), proofs: new Map(), proven: new Set(), oldest: 0, packing: null };

const settled = (ask) => new Promise((done, fails) => { ask.onsuccess = () => done(ask.result); ask.onerror = () => fails(ask.error); });
const ended = (deal) => new Promise((done, fails) => { deal.oncomplete = () => done(); deal.onerror = deal.onabort = () => fails(deal.error); });
const isOurs = (batch) => batch?.build === site.build;

function openBase() {
  return new Promise((done) => {
    try {
      const ask = indexedDB.open("spawn-made:" + site.id, 1);
      ask.onupgradeneeded = () => { for (const name of STORES) ask.result.createObjectStore(name, name === "facts" ? undefined : { autoIncrement: true }); };
      ask.onsuccess = () => { ask.result.onversionchange = () => { ask.result.close(); shelf.base = null; }; done(ask.result); };
      ask.onerror = ask.onblocked = () => done(null);
    } catch { done(null); }
  });
}

export async function openShelf() {
  if (typeof indexedDB === "undefined" || !site.build) return [];
  try {
    const base = await openBase(); if (base === null) return [];
    const facts = base.transaction("facts").objectStore("facts"), build = await settled(facts.get("build"));
    if (build !== site.build) { const deal = base.transaction(STORES, "readwrite"), over = ended(deal); for (const name of STORES) deal.objectStore(name).clear(); deal.objectStore("facts").put(site.build, "build"); await over; }
    for (const name of ["loose", "proven"]) for (const path of (await settled(base.transaction("facts").objectStore("facts").get(name))) ?? []) shelf[name].add(path);
    const links = (await settled(base.transaction("links").objectStore("links").getAll())).filter(isOurs);
    shelf.base = base; shelf.linkBatches = links.length; readMeshes(base).catch(() => {}); return links.flatMap(unpackLinks);
  } catch { return []; }
}
async function readMeshes(base) {
  for (const key of await settled(base.transaction("meshes").objectStore("meshes").getAllKeys())) {
    const batch = await settled(base.transaction("meshes").objectStore("meshes").get(key)); if (!isOurs(batch)) continue; shelf.kept += batch.bytes.length;
    for (const { name, at, length, ...its } of batch.entries) { shelf.meshes.set(name, { ...its, bytes: batch.bytes.subarray(at, at + length) }); if (its.reads) grows(name, its.reads); }
  }
}
function grows(name, { of, list }) {
  if (list.length === 0 || shelf.loose.has(of.slice(0, of.lastIndexOf("|")))) return; let node = shelf.trees.get(of); if (!node) shelf.trees.set(of, (node = {}));
  for (const [path, word] of list) { if (!node.path) { node.path = path; node.to = new Map(); } else if (node.path.length !== path.length || node.path.some((key, i) => key !== path[i])) return; let next = node.to.get(word); if (!next) node.to.set(word, (next = {})); node = next; }
  if (!node.path) node.name = name;
}
export const treeOf = (p, lod) => shelf.trees.get(p.path + "|" + lod);
export function readName(p, lod, list) { return shelf.base === null || list === null || list.length === 0 || shelf.loose.has(p.path) ? null : p.path + "|" + lod + "|read|" + JSON.stringify(list); }
export function keepRead(p, lod, list, made, ms) { const name = readName(p, lod, list); if (name === null || shelf.meshes.has(name) || shelf.waiting.has(name)) return; const reads = { of: p.path + "|" + lod, list }; if (keepMesh(name, made, reads, ms)) grows(name, reads); }
export function distrusts(p) {
  if (shelf.base === null) return; shelf.loose.add(p.path); shelf.proofs.delete(p.path); for (const of of [...shelf.trees.keys()]) if (of.slice(0, of.lastIndexOf("|")) === p.path) shelf.trees.delete(of);
  says("loose");
}
function says(name) { try { shelf.base.transaction("facts", "readwrite").objectStore("facts").put([...shelf[name]], name); } catch { shelf.isFull = true; } }
export function trusts(p) { if (shelf.base === null || shelf.proven.has(p.path)) return; shelf.proven.add(p.path); says("proven"); }
export function wantsProof(p, f, level, { ms, bytes }) {
  const had = shelf.proofs.get(p.path); if (had && (had.said === null || had.ms <= ms)) return; if (ms > EASY_MS && shelf.proven.has(p.path)) return;
  shelf.proofs.set(p.path, { p, f, level, ms, said: digestOf(bytes) });
}
export const opensShelf = () => (shelf.links = openShelf());
export async function takeLinks(world) {
  if (shelf.links === null) return; const comes = shelf.links; let timer = 0;
  const got = await Promise.race([comes, new Promise((done) => { timer = setTimeout(done, OPEN_MS, null); })]); clearTimeout(timer);
  if (got === null) { comes.then((late) => world.recalls(late)); return; } world.recalls(got);
}

export function linkPacker() {
  const texts = [], at = new Map(), entries = [], put = (text) => { let n = at.get(text); if (n === undefined) { at.set(text, (n = texts.length)); texts.push(text); } return n; };
  return { batch: { texts, entries }, add: ({ want, questions, answers, made: { pieces, wgsl, once, clean, fault, ...rest } }) => { entries.push({ want, answers, questions: questions.map((q) => put(typeof q === "string" ? q : q.key)), pieces: pieces.map(put), rest }); } };
}
export function packLinks(entries) {
  const packer = linkPacker(); for (const entry of entries) packer.add(entry); return packer.batch;
}
function packSome() {
  const { queue, packer } = shelf.packing, until = performance.now() + PACK_MS;
  do { packer.add(queue[shelf.packing.next++]); } while (shelf.packing.next < queue.length && performance.now() < until);
  if (shelf.packing.next < queue.length) return; shelf.packing = null; writes("links", packer.batch);
}
export const unpackLinks = ({ texts, entries }) => entries.map(({ want, questions, answers, pieces, rest }) => ({ want, answers, questions: questions.map((n) => texts[n]), made: { ...rest, pieces: pieces.map((n) => texts[n]) }, isUsed: false }));

export function digestOf(bytes) {
  const whole = bytes.length >> 2, words = bytes.byteOffset & 3 ? new Uint32Array(bytes.slice(0, 4 * whole).buffer) : new Uint32Array(bytes.buffer, bytes.byteOffset, whole); let a = 0xdeadbeef ^ bytes.length, b = 0x41c6ce57;
  for (let i = 0; i < whole; i++) { a = Math.imul(a ^ words[i], 2654435761); a ^= a >>> 15; b = Math.imul(b ^ words[i], 1597334677); b ^= b >>> 13; }
  for (let i = 4 * whole; i < bytes.length; i++) { a = Math.imul(a ^ bytes[i], 2654435761); b = Math.imul(b ^ bytes[i], 1597334677); }
  return (a >>> 0).toString(36) + "." + (b >>> 0).toString(36);
}
export function saidOf(value, mayBeThing = true, deep = 0) {
  if (value === undefined) return "u"; if (value === null || typeof value === "boolean") return "" + value;
  if (typeof value === "string") return JSON.stringify(value); if (typeof value === "number") return !mayBeThing && rowOf(value) !== 0 ? null : Object.is(value, -0) ? "-0" : "" + value;
  if (typeof value !== "object" || deep > DEEPEST) return null;
  if (ArrayBuffer.isView(value)) return value.constructor.name + digestOf(new Uint8Array(value.buffer, value.byteOffset, value.byteLength));
  const isList = Array.isArray(value), kind = Object.getPrototypeOf(value); if (!isList && kind !== Object.prototype && kind !== null) return null;
  const out = []; for (const key of isList ? value.keys() : Object.keys(value)) { const said = saidOf(value[key], mayBeThing, deep + 1); if (said === null) return null; out.push(isList ? said : JSON.stringify(key) + ":" + said); }
  return isList ? "[" + out + "]" : "{" + out + "}";
}

export function meshName(p, lod, of, list, key) {
  if (shelf.base === null || (p.kind !== "each" && p.kind !== "chunk") || !Array.isArray(list) || (typeof key !== "string" && typeof key !== "number")) return null;
  const things = saidOf(list, false), word = saidOf(key), said = things + word; if (things === null || word === null) return null; if (p.kind === "each") return p.path + "|" + lod + "|" + said;
  const given = saidOf(of.given); return given === null ? null : [p.path, lod, of.space, of.x, of.y, of.z, of.size, given, said].join("|");
}
export function keptMesh(name) { const one = name === null ? undefined : (shelf.meshes.get(name) ?? shelf.waiting.get(name)); if (one) shelf.taken++; return one; }
export function keepMesh(name, { bytes, solid, dye, within, none, drawnFrom }, reads, ms = 0) {
  if (shelf.base === null || shelf.isFull || shelf.meshes.has(name) || shelf.waiting.has(name) || shelf.kept + shelf.waitingBytes + bytes.length > MOST_KEPT) return false;
  if (shelf.waiting.size === 0) shelf.oldest = performance.now(); shelf.waiting.set(name, { bytes: bytes.slice(), solid, dye, within, none, drawnFrom, reads, ms }); shelf.waitingBytes += bytes.length; return true;
}

async function writes(store, batch) {
  try { const deal = shelf.base.transaction(store, "readwrite"), over = ended(deal); deal.objectStore(store).add({ build: site.build, ...batch }); await over; } catch { shelf.isFull = true; }
}
export function settleShelf(world) {
  if (shelf.base === null || shelf.isFull) { world.fresh.length = 0; return; }
  const now = performance.now(); if (world.fresh.length !== shelf.seen) { shelf.seen = world.fresh.length; shelf.at = now; }
  if (shelf.waiting.size > 0 && (shelf.waitingBytes >= BATCH || now - shelf.oldest > REST_MS)) {
    const entries = [], parts = []; let at = 0;
    for (const [name, { bytes, ...its }] of shelf.waiting) { if (at > 0 && at + bytes.length > BATCH) break; entries.push({ name, at, length: bytes.length, ...its }); parts.push(bytes); at += bytes.length; }
    const all = new Uint8Array(at); entries.forEach((one, i) => { const { name } = one; all.set(parts[i], one.at); shelf.meshes.set(name, { ...shelf.waiting.get(name), bytes: all.subarray(one.at, one.at + one.length) }); shelf.waiting.delete(name); });
    shelf.waitingBytes -= at; shelf.kept += at; shelf.oldest = now; writes("meshes", { bytes: all, entries });
  } else if (shelf.packing) { packSome(); }
  else if (world.fresh.length > 0 && now - shelf.at > REST_MS) { const fresh = world.fresh.splice(0); shelf.seen = 0; if (shelf.linkBatches < MOST_BATCHES) { shelf.linkBatches++; shelf.packing = { queue: fresh, packer: linkPacker(), next: 0 }; packSome(); } }
}
