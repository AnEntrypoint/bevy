import test from "node:test";
import assert from "node:assert/strict";
import { own, avatars, arrived, heard, figureOf, pictureOf, setOwn, FIGURE_FRAMES } from "./me.mjs";

const tick = () => new Promise((done) => setImmediate(done));
const drawn = [];
globalThis.OffscreenCanvas = class {
  constructor(wide, high) { this.wide = wide; this.high = high; this.colours = []; this.clips = []; drawn.push(this); }
  getContext() {
    const sheet = this;
    return new Proxy({}, { get: (held, name) => held[name] ?? (name === "rect" ? (...box) => sheet.clips.push(box) : () => {}), set: (held, name, value) => { if (name === "fillStyle" || name === "strokeStyle") sheet.colours.push(value); held[name] = value; return true; } });
  }
  async convertToBlob({ type }) { return new Blob([type + " " + this.wide + "x" + this.high]); }
};
const person = (seed) => ({ skin: { tone: "#123456" }, hair: { like: "braid", tone: "#abcdef" }, wear: [{ kind: "top", tone: "#111111" }, { kind: "legs", tone: "#222222" }], seed });

test("person is valid JSON from the start, then the one the id seeds, told to whoever listens", async () => {
  own.begin("0123456789abcdef");
  avatars.load = async () => ({ roll: person });
  const told = [];
  const off = heard((it) => told.push(it.person));
  assert.deepEqual(JSON.parse(own.person), {});
  await arrived();
  const first = own.person;
  assert.equal(JSON.parse(first).skin.tone, "#123456");
  assert.equal(told.at(-1), first);
  own.begin("fedcba9876543210");
  own.person;
  await arrived();
  assert.notEqual(JSON.parse(own.person).seed, JSON.parse(first).seed);
  const late = [];
  const offLate = heard((it) => late.push(it.person));
  await tick();
  assert.deepEqual(late, [own.person]);
  off();
  offLate();
});

test("the figure is 23 frames side by side in webp, in the person's colours, also when only an id is known", async () => {
  avatars.load = async () => ({ roll: person });
  const bytes = await figureOf("00000000000000aa");
  const sheet = drawn.at(-1);
  assert.equal(FIGURE_FRAMES, 23);
  assert.equal(new TextDecoder().decode(bytes), "image/webp " + 23 * 48 + "x72");
  assert.deepEqual(sheet.clips.map((box) => box[0]), Array.from({ length: 23 }, (_, at) => at * 48));
  for (const colour of ["#123456", "#abcdef", "#111111", "#222222"]) assert.ok(sheet.colours.includes(colour), colour);
  await pictureOf("not a person", 64);
  assert.ok(!drawn.at(-1).colours.includes("#123456"));
  setOwn({ person: JSON.stringify(person(1)) });
  assert.equal(JSON.parse(own.person).seed, 1);
});
