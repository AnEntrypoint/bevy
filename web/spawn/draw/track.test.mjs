import assert from "node:assert/strict";
import { test } from "node:test";
import { Track, Readers } from "./track.mjs";

test("a thing is found by what was read, and a shared step of two paths is taken once", () => {
  const track = new Track(); let read = 0; const thing = (a, b) => ({ get look() { read++; return { a, b }; } }), entry = {}, other = {};
  track.record = [[["look", "a"], 1], [["look", "b"], 2]]; track.end(entry); track.record = [[["look", "a"], 1], [["look", "b"], 3]]; track.end(other);
  assert.equal(track.find(thing(1, 2)), entry); assert.equal(read, 1); assert.equal(track.find(thing(1, 3)), other); assert.equal(track.find(thing(1, 4)), null); assert.equal(track.find(thing(2, 2)), null);
  track.record = [[["by"], null], [["by", "a"], undefined]]; track.root = { path: null, to: null, entry: null }; track.end(entry); assert.equal(track.find({ by: null }), null);
});

test("readers know who read whom and forget it", () => {
  const readers = new Readers(), by = (row) => [...(readers.by.get(row) ?? [])]; readers.met.add(5).add(9).add(1); readers.says(1); readers.met.add(9); readers.says(2);
  assert.deepEqual([by(5), by(9), by(1)], [[1], [1, 2], []]); readers.met.add(9); readers.says(1); assert.deepEqual([by(5), by(9)], [[], [2, 1]]); readers.forgets(2); readers.says(1); assert.equal(readers.by.size, 0); assert.equal(readers.of.size, 0);
});
