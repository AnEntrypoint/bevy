import assert from "node:assert/strict";
import { test } from "node:test";
import { setSite } from "../device/site.mjs";
import { World, link } from "./link.mjs";
import { Track } from "./track.mjs";
import { keepRead, treeOf, distrusts, shelf, openShelf, takeLinks, opensShelf, settleShelf, meshName, keptMesh, keepMesh, packLinks, unpackLinks, digestOf, saidOf, MOST_KEPT } from "./keep.mjs";

const bases = new Map();
const later = (ask, act) => { setTimeout(() => { try { ask.result = act(); ask.onsuccess?.(); } catch (error) { ask.error = error; ask.onerror?.(); } }, 0); return ask; };
globalThis.indexedDB = { open(name) {
  const ask = {}; setTimeout(() => {
    const isNew = !bases.has(name), stores = bases.get(name) ?? new Map(); bases.set(name, stores);
    ask.result = { createObjectStore: (of) => { stores.set(of, new Map()); }, close() {}, transaction() {
      const deal = { objectStore: (of) => { const rows = stores.get(of); return { get: (key) => later({}, () => structuredClone(rows.get(key))), getAll: () => later({}, () => structuredClone([...rows.values()])), getAllKeys: () => later({}, () => [...rows.keys()]), put(value, key) { rows.set(key, structuredClone(value)); }, add(value) { rows.set(rows.size + 1, structuredClone(value)); }, clear() { rows.clear(); } }; } };
      setTimeout(() => deal.oncomplete?.(), 1); return deal;
    } };
    if (isNew) ask.onupgradeneeded?.(); ask.onsuccess?.();
  }, 0); return ask;
} };
const goes = (ms = 30) => new Promise((done) => setTimeout(done, ms));
const again = () => Object.assign(shelf, { base: null, meshes: new Map(), kept: 0, waiting: new Map(), waitingBytes: 0, linkBatches: 0, taken: 0, isFull: false, at: 0, links: null, seen: undefined, trees: new Map(), loose: new Set(), proofs: new Map(), proven: new Set(), oldest: 0 });
const land = { kind: "chunk", path: "land.js" }, chunk = (x, given) => ({ space: 1, x, y: 0, z: 0, size: 32, given });
const made = (n) => ({ bytes: new Uint8Array(64).fill(n), solid: Infinity, none: true });
const rest = async (world) => { settleShelf(world); shelf.at = shelf.oldest = -1e9; settleShelf(world); await goes(); };

test("a built mesh is there on the next visit of the same build and gone with another", async () => {
  setSite({ id: "a", build: "one" }); again(); await openShelf(); const world = { fresh: [] };
  const name = meshName(land, 1, chunk(0), ["land/built"], 5), given = made(7); keepMesh(name, given); given.bytes.fill(0); assert.equal(keptMesh(name).bytes[0], 7); await rest(world); assert.equal(shelf.waiting.size, 0);
  again(); await openShelf(); await goes(); const one = keptMesh(name); assert.deepEqual([...one.bytes], Array(64).fill(7)); assert.equal(one.solid, Infinity); assert.equal(one.none, true); assert.equal(shelf.kept, 64);
  for (const other of [meshName(land, 2, chunk(0), ["land/built"], 5), meshName(land, 1, chunk(32), ["land/built"], 5), meshName(land, 1, chunk(0, new Float64Array([1])), ["land/built"], 5), meshName(land, 1, chunk(0), ["land/built"], "5")]) { assert.notEqual(other, name); assert.equal(keptMesh(other), undefined); }
  setSite({ id: "a", build: "two" }); again(); await openShelf(); await goes(); assert.equal(keptMesh(name), undefined); assert.equal(shelf.meshes.size, 0);
  setSite({ id: "a", build: "" }); again(); await openShelf(); assert.equal(shelf.base, null); assert.equal(meshName(land, 1, chunk(0), [], 5), null);
});

test("nothing is kept past its room, and a value that cannot be said makes no name", async () => {
  setSite({ id: "b", build: "one" }); again(); await openShelf(); shelf.kept = MOST_KEPT - 32; keepMesh("big", made(1)); assert.equal(shelf.waiting.size, 0);
  assert.equal(meshName(land, 1, chunk(0), [() => 1], 5), null); assert.equal(meshName({ kind: "one", path: "a.js" }, 1, null, [], 5), null); assert.equal(saidOf(new Map()), null);
  const bytes = Uint8Array.from({ length: 41 }, (_, i) => i), shifted = new Uint8Array(48); shifted.set(bytes, 3); assert.equal(digestOf(bytes), digestOf(shifted.subarray(3, 44))); shifted[43]++; assert.notEqual(digestOf(bytes), digestOf(shifted.subarray(3, 44)));
});

test("linked text is packed once per piece, comes back whole and is used only while its answers hold", async () => {
  const entries = [1, 2].map((n) => ({ want: "w" + n, questions: [{ key: "said\na\n\n" }], answers: [true], made: { pieces: ["shared", "own " + n], wgsl: "x", groups: { 0: [], 1: [] }, vertex: [], entries: ["m"], round: 0 } }));
  const packed = packLinks(entries); assert.equal(packed.texts.length, 4); const back = unpackLinks(structuredClone(packed)); assert.deepEqual(back[1].made.pieces, ["shared", "own 2"]); assert.equal(back[0].made.wgsl, undefined); assert.deepEqual(back[0].questions, ["said\na\n\n"]);
  setSite({ id: "c", build: "one" }); again(); opensShelf(); const world = { fresh: entries.slice(), got: [], recalls(list) { this.got.push(...list); } }; await takeLinks(world); assert.equal(world.got.length, 0); await rest(world); assert.equal(world.fresh.length, 0);
  again(); opensShelf(); await takeLinks(world); assert.deepEqual(world.got.map((one) => one.want), ["w1", "w2"]);
  const table = new World(() => null, () => false); assert.equal(typeof link, "function"); table.recalls(world.got); assert.equal(table.linked.get("w1").length, 1);
});

test("a mesh is found by what its function read of its thing, until it is distrusted", async () => {
  setSite({ id: "d", build: "one" }); again(); await openShelf(); const p = { kind: "each", path: "wreck.js" }, track = new Track(), one = { wreck: 7, look: { tall: 2 } };
  track.record = [[["wreck"], 7], [["look", "tall"], 2]]; keepRead(p, 1, track.said(saidOf), made(9)); track.record = [[["wreck"], 8], [["look", "tall"], 3]]; keepRead(p, 1, track.said(saidOf), made(4)); assert.equal(shelf.waiting.size, 2); await rest({ fresh: [] });
  again(); await openShelf(); await goes(); const at = (thing, lod = 1) => keptMesh(track.follow(thing, treeOf(p, lod), saidOf) ?? null)?.bytes[0]; assert.deepEqual([at(one), at({ wreck: 8, look: { tall: 3 } }), at({ wreck: 7, look: { tall: 3 } }), at({}), at(one, 2)], [9, 4, undefined, undefined, undefined]);
  track.record = [[["by"], 5], [["by", "far"], 2]]; assert.equal(track.said(saidOf), null); track.record = [[[5, "far"], 2]]; assert.equal(track.said(saidOf), null);
  distrusts(p); assert.equal(at(one), undefined); await goes(); again(); await openShelf(); await goes(); assert.equal(treeOf(p, 1), undefined); assert.ok(shelf.loose.has("wreck.js"));
});
