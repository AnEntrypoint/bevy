import test from "node:test";
import assert from "node:assert/strict";
import { fault, faults, faultOf, lacking, lacks, missing, missingNote, placeIn, reasonOf } from "./faults.mjs";
import { loading } from "./shell.mjs";
import { setSite } from "./site.mjs";
import * as device from "./device.mjs";

const stackOf = (error, ...lines) => Object.assign(error, { stack: [String(error), ...lines.map((at) => "    at f (https://x.y/spawn/" + at + ")")].join("\n") });
function hears(t) {
  const lines = [];
  t.mock.method(console, "error", (...said) => { lines.push(said[0]); });
  return lines;
}

test("a fault is said once, with the game's own file and line", (t) => {
  const lines = hears(t), error = stackOf(new Error("no wood"), "core/world.mjs:8:1", "game/world/lib/a.js?v=3:12:5", "game/world/hud.js:7:2");
  fault(error); fault(error); fault(error, "hud.js"); fault(error, "hud.js in the pass 'main'"); fault("lost", "c.js:4");
  assert.deepEqual(lines, ["lib/a.js:12: no wood", "hud.js:7: no wood", "hud.js:7 in the pass 'main': no wood", "c.js:4: lost"]);
  assert.deepEqual(faults.slice(-4), lines);
  assert.equal(placeIn("", "the picture"), "the picture");
  assert.equal(placeIn(error.stack, "hud.json"), "hud.json");
});

test("an error event says its file, and a late ResizeObserver is none", (t) => {
  const lines = hears(t);
  faultOf({ message: "ResizeObserver loop completed with undelivered notifications.", filename: "https://x.y/", lineno: 0 });
  faultOf({ message: "Unexpected token", error: new SyntaxError("Unexpected token"), filename: "https://x.y/game/world/b.js", lineno: 31 });
  faultOf({ message: "Script error.", filename: "", lineno: 0 });
  assert.deepEqual(lines, ["b.js:31: Unexpected token", "Script error."]);
});

test("a missing file is said once with who asked, not when the game takes care of it or another fault names it", async (t) => {
  const lines = hears(t);
  t.mock.timers.enable({ apis: ["setTimeout"] });
  setSite({ media: { "cdn/value.a.glb": "media/a.glb" } });
  t.after(() => setSite({}));
  let failed = 0;
  assert.equal(await device.files.bytes("cdn/value.b.png"), null);
  await device.files.bytes("cdn/value.b.png");
  await device.files.bytes("cdn/value.c.png", undefined, () => failed++);
  await device.files.bytes("cdn/value.a.glb.rig");
  await device.files.bytes("cdn/value.d.png");
  fault(new Error("cdn/value.d.png: no such picture in this game"), "hud.js:3");
  missing("cdn/e.ogg", stackOf(new Error("asked here"), "game/world/song.js:9:1"), "the sound did not load");
  t.mock.timers.tick(1000);
  assert.equal(failed, 1);
  assert.deepEqual(lines, ["hud.js:3: cdn/value.d.png: no such picture in this game", "cdn/value.b.png: the site has no such file", "song.js:9: cdn/e.ogg: the sound did not load"]);
});

function pageOf(t) {
  const made = (tag) => ({ tag, dataset: {}, children: [], append(...c) { this.children.push(...c); }, replaceChildren(...c) { this.children = c; }, setAttribute() {}, remove() { this.gone = true; } });
  const at = made("div");
  globalThis.document = { getElementById: (id) => (id === "spawn-loading" ? at : null), createElement: made };
  t.after(() => { delete globalThis.document; });
  const texts = () => { const out = [], walk = (e) => { if (e.textContent) out.push(e.textContent); e.children.forEach(walk); }; walk(at); return out; };
  return { at, texts };
}

test("a failure is one sentence with a button, the first stands, and the game drawn later does not take it away", (t) => {
  const { at, texts } = pageOf(t);
  loading.fail("The game did not start.");
  loading.fail("The game has stopped.", "more");
  assert.deepEqual(texts(), ["The game did not start.", "Try again"]);
  loading.done();
  assert.equal(at.dataset.done, undefined);
});

test("the reason of a failure names the game file and says what broke", () => {
  const error = new TypeError("x.of is not iterable");
  error.stack = "TypeError: x.of is not iterable\n    at http://h/game/world/motion/stored.js:52:74";
  assert.equal(reasonOf(error), "motion/stored.js:52: x.of is not iterable");
  assert.equal(reasonOf("plain words"), "plain words");
});

test("faults never reach the player's page", (t) => {
  hears(t);
  const { texts } = pageOf(t);
  for (let i = 0; i < 5; i++) fault(new Error("broken " + i), "a.js:" + i);
  assert.deepEqual(texts(), []);
});

test("90 broken frames in a row stop the game, 89 do not", (t) => {
  let now = 1;
  const shown = [], lines = hears(t), was = loading.fail;
  loading.fail = (text) => { assert.match(lines.join("\n"), /90 frames in a row did not end.*Error: the picture broke\n\s+at /s); shown.push(text); };
  t.after(() => { loading.fail = was; });
  const why = new Error("the picture broke"), frame = (isWhole) => { device.still(now); device.beat(now); now += 1; return isWhole === null ? undefined : device.settle(isWhole, isWhole ? null : why); };
  for (let i = 0; i < 89; i++) assert.equal(frame(false), true);
  assert.equal(frame(true), true);
  for (let i = 0; i < 45; i++) frame(null);
  for (let i = 0; i < 44; i++) assert.equal(frame(false), true);
  assert.deepEqual(shown, []);
  assert.equal(frame(false), false);
  assert.equal(frame(true), false);
  assert.deepEqual(shown, ["The game has stopped."]);
});

test("a flood of different faults ends with one line", (t) => {
  const lines = hears(t);
  for (let i = 0; i < 400; i++) fault("at " + i);
  assert.match(lines.at(-1), /the rest are not told/);
  assert.equal(faults.length, 201);
});

test("a part that cannot be made is said on the screen, once each, and counted", (t) => {
  const made = [], page = { documentElement: {}, body: { appendChild: (note) => { made.push(note); return note; } }, getElementById: (id) => made.find((note) => note.id === id) ?? null, createElement: () => ({ setAttribute() {} }) };
  globalThis.document = page;
  t.after(() => { delete globalThis.document; });
  lacking.length = 0;
  lacks(new Error("no colour"), "a.js");
  lacks(new Error("no colour"), "a.js");
  lacks(new Error("no mesh"), "b.js");
  assert.equal(made.length, 1);
  assert.equal(made[0].textContent, "Part of this game is missing (2): a.js: no colour");
  assert.equal(lacking.length, 2);
});

test("the missing note leaves the game's screen after a while and stays readable", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  hears(t);
  const made = [];
  globalThis.document = { getElementById: (id) => made.find((node) => node.id === id) ?? null, createElement: () => ({ setAttribute() {} }), body: { appendChild: (node) => { made.push(node); return node; } } };
  t.after(() => { delete globalThis.document; });
  lacks(new Error("a part stayed away"));
  const note = made[0];
  assert.equal(note.hidden, false);
  assert.equal(note.textContent, missingNote());
  t.mock.timers.tick(8000);
  assert.equal(note.hidden, true);
  assert.equal(note.textContent, missingNote());
});
