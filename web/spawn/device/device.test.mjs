import test from "node:test";
import assert from "node:assert/strict";
import { KEYS, keyIndex, keyWord, MOUSE0, PAD0, PAD2 } from "./keys.mjs";
import { makeHand } from "./hand.mjs";
import * as device from "./device.mjs";
import { names } from "../core/contract.mjs";
import { setSite, mediaUrl, codeUrl } from "./site.mjs";
import { weighed } from "./sound.mjs";

function setup(more = {}) {
  let typing = false, pads = null, cam = null, eye = [1, 0, 0, 0, 0, 0, 0];
  const hand = makeHand({ size: () => ({ width: 800, height: 400 }), inShell: (e) => e.shell === true, typing: () => typing, camera: () => cam, place: (_, out) => { out.set(eye); return true; }, ray: null, pads: () => pads, coarse: () => more.coarse ?? false });
  const event = (o) => ({ prevented: 0, cancelable: true, preventDefault() { this.prevented++; }, button: 0, buttons: 0, movementX: 0, movementY: 0, pointerType: "mouse", pointerId: 1, clientX: 0, clientY: 0, key: "", code: "", ...o });
  let now = 0;
  return { hand, event, fire: (type, o) => { const e = event(o); hand.hears[type](e); return e; }, beat: (dt = 0.016) => hand.beat((now += dt)), still: (dt = 0.016) => hand.still((now += dt)), set typing(is) { typing = is; }, set pads(is) { pads = is; }, look(c, at) { cam = c; eye = at; } };
}

test("the key table is contiguous where the hand counts on it", () => {
  assert.equal(KEYS[0], "");
  assert.equal(KEYS[MOUSE0 + 5], "PadA");
  assert.equal(keyIndex("PadRight"), PAD0 + 15);
  assert.equal(PAD2, PAD0 + 16);
  assert.equal(keyIndex("Pad3") - PAD2, 17);
  assert.equal(keyIndex("Pad4Right"), KEYS.length - 1);
  assert.equal(keyWord(["KeyA", "ArrowLeft"]), keyIndex("KeyA") | (keyIndex("ArrowLeft") << 8));
  assert.throws(() => keyWord("Spacebar"), /no key/);
});

test("a tap of a key within one frame is seen down for one frame", () => {
  const s = setup();
  s.fire("keydown", { code: "Space", key: " " });
  s.fire("keyup", { code: "Space", key: " " });
  s.beat();
  assert.equal(s.hand.keys.held("Space"), true);
  assert.equal(s.hand.keys.held(), true);
  s.beat();
  assert.equal(s.hand.keys.held("Space"), false);
  assert.equal(s.hand.keys.held(), false);
  s.fire("keydown", { code: "KeyA", key: "a" });
  s.fire("keyup", { code: "KeyA", key: "a" });
  s.fire("keydown", { code: "KeyA", key: "a" });
  const seen = [];
  for (let i = 0; i < 4; i++) { s.beat(); seen.push(s.hand.keys.held("KeyA")); }
  assert.deepEqual(seen, [true, false, true, true]);
  s.hand.release(true); s.beat();
  assert.equal(s.hand.keys.held(), false);
});

test("a quick click is seen down, then up, and lands as a mouse", () => {
  const s = setup(), p = s.hand.pointer;
  s.fire("pointermove", { clientX: 90, clientY: 40, movementX: 5, movementY: 3, button: -1 });
  s.fire("pointerdown", { clientX: 100, clientY: 50, buttons: 1 });
  s.fire("pointerup", { clientX: 100, clientY: 50, buttons: 0 });
  s.beat();
  assert.deepEqual([p.x, p.y, p.dx, p.dy, p.down, p.pressed, p.buttons], [100, 50, 5, 3, true, true, 1]);
  assert.equal(s.hand.pointers[0].buttons, 257);
  s.beat();
  assert.deepEqual([p.down, p.released, p.dx, s.hand.pointers[0].buttons], [false, true, 0, 0]);
  s.beat();
  assert.equal(p.released, false);
});

test("a frame without a beat shows no motion or press again, and what came meanwhile arrives whole at the next beat", () => {
  const s = setup(), p = s.hand.pointer, { keys, picks } = s.hand;
  const move = (x, dx) => s.fire("pointermove", { clientX: x, clientY: 40, movementX: dx, movementY: 1, button: -1 });
  move(90, 5);
  s.fire("pointerdown", { clientX: 90, clientY: 40, buttons: 1 }); s.fire("keydown", { code: "KeyW", key: "w" }); s.fire("wheel", { deltaY: 9, deltaMode: 0 });
  s.beat();
  assert.deepEqual([p.dx, p.pressed, p.down, p.wheel, keys.held("KeyW")], [5, true, true, 9, true]);
  const serial = picks.serial, landed = s.hand.pointers[0].buttons;
  s.still();
  assert.deepEqual([p.x, p.dx, p.dy, p.pressed, p.down, p.wheel, keys.held("KeyW"), picks.serial, s.hand.pointers[0].buttons], [90, 0, 0, false, true, 0, true, serial, landed]);
  move(93, 3); s.fire("wheel", { deltaY: 4, deltaMode: 0 }); s.still();
  move(97, 4); s.fire("wheel", { deltaY: 6, deltaMode: 0 }); s.fire("keyup", { code: "KeyW", key: "w" }); s.fire("pointerup", { clientX: 97, clientY: 40, buttons: 0 }); s.still();
  assert.deepEqual([p.x, p.dx, p.wheel, p.down, p.released, keys.held("KeyW")], [90, 0, 0, true, false, true]);
  s.beat();
  assert.deepEqual([p.x, p.dx, p.dy, p.wheel, p.down, p.released, keys.held("KeyW")], [97, 7, 2, 10, false, true, false]);
  s.still();
  assert.deepEqual([p.dx, p.wheel, p.released], [0, 0, false]);
  p.buttons = 1;
  assert.equal(p.pressed, true);
  s.still();
  assert.equal(p.pressed, false);
});

test("a press waits for its pick and keeps its lift until it is told", () => {
  const s = setup({ coarse: true }), { pointer, page, picks, pointers } = s.hand;
  assert.ok(Number.isNaN(pointer.x));
  page.picked(1);
  s.fire("pointerdown", { pointerType: "touch", pointerId: 7, clientX: 30, clientY: 20 });
  s.fire("pointerup", { pointerType: "touch", pointerId: 7 });
  s.beat();
  assert.equal(pointers[0].buttons, 1 | 512);
  assert.equal(pointer.down, false);
  assert.equal(page.picked(), false);
  assert.equal(picks.wanted, true);
  const thing = 4097;
  picks.answer(picks.serial, thing, 3, 1, 4, 5, 6);
  s.beat();
  assert.equal(pointers[0].buttons, 1);
  assert.equal(pointer.down, true);
  assert.equal(page.picked(), true);
  assert.equal(pointer.thing, thing);
  assert.deepEqual([pointer.at.space, pointer.at.x, pointer.instanceIndex], [1, 4, 3]);
  s.beat();
  assert.equal(pointer.down, false);
});

test("every pointer whose thing is read gets its own pick in turn, and only the first one's answer frees a press", () => {
  const s = setup({ coarse: true }), { pointer, pointers, picks, page } = s.hand;
  s.fire("pointerdown", { pointerType: "touch", pointerId: 1, clientX: 10, clientY: 10 });
  s.fire("pointerdown", { pointerType: "touch", pointerId: 2, clientX: 200, clientY: 10 });
  s.beat();
  assert.equal(picks.wanted, false);
  assert.deepEqual([pointer.thing, pointers[1].thing, pointers[1].at], [null, null, null]);
  const asked = [];
  for (let i = 0; i < 4; i++) {
    s.beat();
    asked.push(picks.x);
    picks.answer(picks.serial, picks.x === 10 ? 11 : 22, picks.x === 10 ? 1 : 2, 1, picks.x, picks.y, 0);
  }
  assert.deepEqual([...new Set(asked)].sort((a, b) => a - b), [10, 200]);
  assert.ok(asked.every((x, i) => i === 0 || x !== asked[i - 1]));
  assert.deepEqual([pointer.thing, pointers[0].thing, pointers[1].thing, pointers[1].at.x, pointers[1].instanceIndex], [11, 11, 22, 200, 2]);
  s.fire("pointerup", { pointerType: "touch", pointerId: 2 });
  s.fire("pointerdown", { pointerType: "touch", pointerId: 3, clientX: 300, clientY: 10 });
  s.beat(); s.beat();
  assert.equal(pointers[1].thing, null);
  assert.equal(page.picked(), true);
});

test("a press whose pick never comes goes on by itself", () => {
  const s = setup();
  s.hand.page.picked(1);
  s.fire("pointerdown", { buttons: 1 });
  s.beat();
  assert.equal(s.hand.pointer.down, false);
  s.beat(0.3);
  assert.equal(s.hand.pointer.down, true);
});

test("fingers take slots, a canceled one is told, a taken one is not down", () => {
  const s = setup(), { pointers, pointer, page } = s.hand;
  s.fire("pointerdown", { pointerType: "touch", pointerId: 1, clientX: 10, clientY: 10 });
  s.fire("pointerdown", { pointerType: "touch", pointerId: 2, clientX: 200, clientY: 10 });
  s.fire("pointermove", { pointerType: "touch", pointerId: 2, clientX: 220, clientY: 15 });
  s.beat();
  assert.deepEqual([pointers[0].buttons & 1, pointers[1].buttons, pointers[1].x, pointers[1].dx], [1, 1, 220, 20]);
  pointers[0].taken = true;
  assert.equal(pointer.down, false);
  s.fire("pointercancel", { pointerType: "touch", pointerId: 2 });
  s.beat();
  assert.equal(page.canceled(), 2);
  assert.equal(pointers[1].down, false);
  s.fire("pointerdown", { pointerType: "touch", pointerId: 3 });
  s.beat();
  assert.equal(pointers[1].down, true);
  assert.equal(page.canceled(), 0);
  pointer.buttons = 1;
  assert.equal(pointer.down, true);
  s.beat();
  assert.equal(pointer.down, false);
});

test("the wheel can be taken by a box, and stops hold the browser back", () => {
  const s = setup(), { page, pointer } = s.hand;
  s.fire("wheel", { deltaY: 100, deltaMode: 0 });
  s.fire("wheel", { deltaY: 3, deltaMode: 1 });
  assert.equal(Math.round(page.wheel()), 100);
  s.beat();
  assert.equal(pointer.wheel, 100);
  page.stops("KeyS", 1, "r"); page.stops("Tab");
  assert.equal(s.fire("keydown", { code: "KeyS", key: "s", ctrlKey: true }).prevented, 1);
  assert.equal(s.fire("keydown", { code: "KeyS", key: "r", ctrlKey: true }).prevented, 0);
  assert.equal(s.fire("keydown", { code: "KeyS", key: "s", metaKey: true }).prevented, 0);
  assert.equal(s.fire("keydown", { code: "Tab", key: "Tab", ctrlKey: true }).prevented, 0);
  page.stops();
  assert.equal(s.fire("keydown", { code: "Tab", key: "Tab" }).prevented, 0);
  assert.throws(() => page.stops("Nope"), /no key/);
});

test("letters typed in a box press no key, Enter does", () => {
  const s = setup();
  s.typing = true;
  s.fire("keydown", { code: "KeyW", key: "w" }); s.fire("keydown", { code: "ArrowLeft", key: "ArrowLeft" }); s.fire("keydown", { code: "Enter", key: "Enter" });
  s.beat();
  assert.deepEqual([s.hand.keys.held("KeyW"), s.hand.keys.held("ArrowLeft"), s.hand.keys.held("Enter")], [false, false, true]);
});

test("pads merge unless one is claimed, and a stick at rest reads nought", () => {
  const s = setup(), pad = (down, axes) => ({ connected: true, axes, buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: i === down, value: 0 })) });
  s.pads = [pad(0, [0.1, 0.05, 0, 0]), null, pad(1, [0.8, 0, 0, -0.5])];
  s.beat();
  const { keys, page } = s.hand, axes = s.hand.pad.axes;
  assert.deepEqual([keys.held("PadA"), keys.held("PadB"), keys.held("Pad2B"), keys.held("Pad2"), keys.held("Pad2A")], [true, true, true, true, false]);
  assert.deepEqual([axes[0], axes[3], axes[5], axes[8]], [0.8, -0.5, 0.8, -0.5]);
  page.stops("Pad2"); s.beat();
  assert.deepEqual([keys.held("PadB"), keys.held("Pad2B"), axes[0], axes[5]], [false, true, 0, 0.8]);
  assert.equal(keys.held(), false);
});

test("the ray starts at the eye and goes through the pointer", () => {
  const s = setup(), out = new Float64Array(11), near = (a, b) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < 1e-9, a + " against " + b));
  s.beat();
  assert.equal(s.hand.pointer.ray(out)[0], -1);
  s.look({ camera: Math.PI / 2 }, [2, 10, 20, 30, 0, 0, 0]);
  near([...s.hand.pointer.ray(out)].slice(0, 7), [2, 10, 20, 30, 0, 0, -1]);
  s.look({ camera: Math.PI / 2 }, [2, 0, 0, 0, Math.PI / 2, 0, 0]);
  near([...s.hand.pointer.ray(out)].slice(4, 7), [-1, 0, 0]);
  s.look({ camera: Math.PI / 2 }, [2, 0, 0, 0, 0, Math.PI / 2, 0]);
  near([...s.hand.pointer.ray(out)].slice(4, 7), [0, 1, 0]);
  s.look({ camera: 0, size: { x: 8, y: 4 } }, [2, 0, 0, 5, 0, 0, 0]);
  s.fire("pointermove", { clientX: 800, clientY: 0, button: -1 }); s.beat();
  near([...s.hand.pointer.ray(out)].slice(1, 7), [4, 2, 5, 0, 0, -1]);
  const { origin, direction } = s.hand.pointer;
  assert.deepEqual([origin.space, origin.x, direction.z], [2, 4, -1]);
});

test("under a lock the pointer stands in the middle and only its travel is told", () => {
  const s = setup();
  s.hand.hears.pointerlockchange(true);
  s.fire("pointermove", { clientX: 5, clientY: 5, movementX: 12, movementY: -4, button: -1 }); s.beat();
  assert.deepEqual([s.hand.pointer.x, s.hand.pointer.y, s.hand.pointer.dx, s.hand.pointer.dy], [400, 200, 12, -4]);
});

test("what the page's own panel hears is not the game's", () => {
  const s = setup();
  s.fire("pointerdown", { buttons: 1, shell: true }); s.fire("keydown", { code: "KeyW", key: "w", shell: true }); s.fire("wheel", { deltaY: 9, deltaMode: 0, shell: true }); s.beat();
  assert.deepEqual([s.hand.pointer.down, s.hand.keys.held(), s.hand.pointer.wheel], [false, false, 0]);
});

test("every name the contract gives the device is exported", () => {
  const lacks = Object.keys(names).filter((n) => names[n] === "device/device.mjs" && !(n in device));
  assert.deepEqual(lacks, []);
});

test("paths lead to the stored file, else to the world's own", () => {
  setSite({ id: "t", media: { "cdn/a.png": "media/ff.png" } });
  assert.match(mediaUrl("cdn/a.png"), /\/media\/ff\.png$/);
  assert.match(mediaUrl("./art/b c.json"), /\/game\/world\/art\/b%20c\.json$/);
  assert.equal(mediaUrl("blob:x"), "blob:x");
  assert.match(codeUrl("way/thread.js"), /\/game\/world\/way\/thread\.js$/);
});

test("storage keeps bytes without a database, and what is missing is undefined", async () => {
  const from = Float64Array.of(1, 2);
  await device.storage.write("a", from);
  from[0] = 9;
  const back = await device.storage.read("a");
  assert.deepEqual([...new Float64Array(back.buffer)], [1, 2]);
  assert.equal(await device.storage.read("b"), undefined);
  await assert.rejects(device.storage.write("c", { no: 1 }), /bytes/);
});

test("files come once for two askers, a missing one is null, and a save is refused", async (t) => {
  let asked = 0;
  t.mock.method(globalThis, "fetch", async (url) => { asked++; return url.endsWith("none.bin") ? new Response("", { status: 404 }) : new Response(Uint8Array.of(1, 2, 3)); });
  const [a, b] = await Promise.all([device.files.bytes("x.bin"), device.files.bytes("x.bin")]);
  a[0] = 7;
  assert.deepEqual([asked, b[0]], [1, 1]);
  let failed = 0;
  assert.equal(await device.files.bytes("none.bin", undefined, () => failed++), null);
  assert.equal(failed, 1);
  await assert.rejects(device.files.save([]), /without Spawn/);
});

test("store names: a query is the whole file, a form has its size ahead, a name not in the store is null", async (t) => {
  setSite({ id: "t", media: { "cdn/a.png": "media/a1.png", "cdn/a.png.pbr.json": "media/b2.json", "cdn/song.mp3?lyrics=la": "media/c3.mp3" } });
  t.after(() => setSite({}));
  const asked = [], closed = [], drawn = [];
  t.mock.method(globalThis, "fetch", async (url) => { asked.push(url.split("/").at(-1)); return new Response(Uint8Array.of(9, 8, 7)); });
  globalThis.createImageBitmap = async () => ({ width: 600, height: 300, close: () => closed.push(1) });
  globalThis.OffscreenCanvas = class { constructor(w, h) { drawn.push([w, h]); } getContext() { return { drawImage() {} }; } async convertToBlob() { return new Blob([Uint8Array.of(5)]); } };
  t.after(() => { delete globalThis.createImageBitmap; delete globalThis.OffscreenCanvas; });
  const [small, side] = await Promise.all([device.files.bytes("cdn/a.png?side=16"), device.files.bytes("cdn/a.png?side=150")]);
  assert.deepEqual([[...small], [...side], asked, closed.length], [[88, 2, 44, 1, 5], [88, 2, 44, 1, 5], ["a1.png"], 1]);
  assert.deepEqual([...await device.files.bytes("cdn/a.png?side=2048")], [88, 2, 44, 1, 9, 8, 7]);
  await device.files.bytes("./cdn/a.png?contain=100x100"); await device.files.bytes("cdn/a.png?cover=100x100");
  assert.deepEqual(drawn, [[16, 8], [150, 75], [100, 50], [200, 100]]);
  assert.deepEqual([...await device.files.bytes("cdn/a.png?v=2")], [9, 8, 7]);
  assert.match(mediaUrl("cdn/song.mp3?lyrics=la"), /\/media\/c3\.mp3$/);
  assert.match(mediaUrl("media/a1.png"), /[^d]\/media\/a1\.png$/);
  const before = asked.length; let failed = 0;
  assert.equal(await device.files.bytes("cdn/none.png?side=16", undefined, () => failed++), null);
  assert.deepEqual([asked.length, failed], [before, 1]);
});

test("a preview is known by the picture's name and by its site path, and counts as stored", (t) => {
  setSite({ id: "t", media: { "cdn/a.png": "media/a1.webp", "cdn/b.png": "media/b1.webp" }, previews: { "media/a1.webp": { at: "media/a0.webp", wide: 900, high: 600 }, "media/map1.webp": { at: "media/map0.webp", wide: 8, high: 8 } } });
  t.after(() => setSite({}));
  const its = { path: "media/a0.webp", wide: 900, high: 600 }, { files } = device;
  assert.deepEqual([files.preview("cdn/a.png"), files.preview("./cdn/a.png"), files.preview("media/a1.webp")], [its, its, its]);
  assert.deepEqual([files.preview("cdn/a.png?w=64"), files.preview("cdn/b.png"), files.preview("cdn/none.png")], [null, null, null]);
  for (const name of ["a0", "map1", "map0"]) assert.ok(mediaUrl("media/" + name + ".webp").endsWith("/media/" + name + ".webp") && !mediaUrl("media/" + name + ".webp").includes("/world/"));
  setSite({ id: "t", media: { "cdn/a.png": "media/a1.webp" } });
  assert.equal(files.preview("cdn/a.png"), null);
});

test("a large picture without a preview comes alone, once nothing else has been asked for a while", async (t) => {
  setSite({ id: "t", media: {}, previews: { "late.webp": { late: true, bytes: 9 } } });
  t.after(() => setSite({}));
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const asked = [], open = new Map(), { files } = device;
  t.mock.method(globalThis, "fetch", (url) => new Promise((done) => { const name = url.split("/").at(-1); asked.push(name); open.set(name, () => done(new Response(Uint8Array.of(1, 2)))); }));
  const settles = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setImmediate(r)); }, ends = async (name) => { open.get(name)(); await settles(); };
  assert.deepEqual([files.isLate("late.webp"), files.isLate("other"), files.preview("late.webp")], [true, false, null]);
  const last = files.late("late.webp"), next = files.late("later");
  t.mock.timers.tick(2000);
  const first = files.bytes("first");
  assert.deepEqual(asked.splice(0), ["first"]);
  t.mock.timers.tick(5000);
  await ends("first");
  t.mock.timers.tick(2900);
  assert.deepEqual(asked, []);
  t.mock.timers.tick(100);
  await settles();
  assert.deepEqual(asked.splice(0), ["late.webp"]);
  await ends("late.webp");
  t.mock.timers.tick(3000);
  await settles();
  assert.deepEqual(asked.splice(0), ["later"]);
  await ends("later");
  await Promise.all([first, last, next]);
});

test("full pictures come two at a time, nearest first, after what the game waits for", async (t) => {
  setSite({ id: "t", media: { "cdn/c.png": "media/c.webp" } });
  t.after(() => setSite({}));
  const asked = [], open = new Map(), { files } = device;
  t.mock.method(globalThis, "fetch", (url) => new Promise((done) => { const name = url.split("/").at(-1); asked.push(name); open.set(name, () => done(new Response(Uint8Array.of(1, 2)))); }));
  const ends = async (name) => { open.get(name)(); await new Promise((r) => setTimeout(r, 5)); };
  const all = [files.full("a", 5), files.full("b", 5), files.full("cdn/c.png", 9), files.full("d", 3), files.full("e", 4)];
  assert.deepEqual(asked, ["a", "b"]);
  files.nears("e", 1);
  await ends("a");
  assert.deepEqual(asked.splice(0), ["a", "b", "e"]);
  const own = files.bytes("media/c.webp");
  assert.deepEqual(asked.splice(0), ["c.webp"]);
  const many = Array.from({ length: 8 }, (_, i) => files.bytes("n" + i));
  assert.equal(asked.splice(0).length, 7);
  await ends("b");
  assert.deepEqual(asked, []);
  await ends("c.webp");
  assert.deepEqual(asked.splice(0), ["n7", "d"]);
  for (const name of ["d", "e", "n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7"]) await ends(name);
  const [full, bytes] = [await all[2], await own];
  full[0] = 9;
  assert.deepEqual([bytes[0], asked], [1, []]);
  await Promise.all([...all, ...many]);
});

test("a part of a stored file is asked by its first and last byte and tells the whole length", async (t) => {
  setSite({ id: "t", media: { "cdn/a.mp3": "media/a.mp3" } });
  t.after(() => setSite({}));
  const all = Uint8Array.from({ length: 10 }, (_, i) => i), asked = [];
  let cuts = true;
  t.mock.method(globalThis, "fetch", async (url, how) => {
    const [, low, high] = /bytes=(\d+)-(\d+)/.exec(how.headers.range).map(Number); asked.push([low, high]);
    if (!cuts) return new Response(all);
    if (low >= all.length) return new Response("", { status: 416 });
    return new Response(all.slice(low, high + 1), { status: 206, headers: { "content-range": "bytes " + low + "-" + Math.min(9, high) + "/10" } });
  });
  const { files } = device, [a, b] = await Promise.all([files.bytes("cdn/a.mp3.2_5"), files.bytes("cdn/a.mp3.2_5")]);
  assert.deepEqual([[...a], a.total, [...b], b.total, asked], [[2, 3, 4, 5], 10, [2, 3, 4, 5], 10, [[2, 5]]]);
  assert.equal(await files.bytes("cdn/a.mp3.10_12"), null);
  assert.equal(await files.bytes("cdn/none.mp3.0_3"), null);
  cuts = false;
  const whole = await files.bytes("cdn/a.mp3.0_3"), part = await files.bytes("cdn/a.mp3.4_6");
  assert.deepEqual([whole.length, whole.total, [...part], part.total], [10, 10, [4, 5, 6], 10]);
});

test("a decoded sound tells its peak, its loudest stretch and its mean", async () => {
  const made = (...waves) => ({ length: waves[0].length, numberOfChannels: waves.length, sampleRate: 100, getChannelData: (c) => waves[c] });
  const wave = new Float32Array(200); wave.fill(0.5, 100, 140); wave[0] = -0.25; wave[150] = -0.75;
  const is = await weighed(made(wave)), near = (a, b) => assert.ok(Math.abs(a - b) < 1e-6, a + " is not " + b);
  near(is.peak, 0.75); near(is.first, -0.25); near(is.loudest, 0.5); near(is.mean, Math.sqrt((40 * 0.25 + 0.0625 + 0.5625) / 200));
  const short = await weighed(made(new Float32Array(5).fill(0.5), new Float32Array(5).fill(0.5)));
  near(short.loudest, 0.5); near(short.mean, 0.5);
  const empty = await weighed(made(new Float32Array(0)));
  assert.deepEqual([empty.peak, empty.loudest, empty.mean, empty.first], [0, 0, 0, 0]);
});

test("what a game may call on page is there, also where nothing can answer it", () => {
  assert.equal(device.page.moment("x", 1, 2), null);
  assert.equal(device.page.breather(10), null);
  assert.equal(typeof device.page.cross, "function");
  assert.equal(typeof device.page.back, "function");
});

test("the faces of the page are told to a thread, each as the same row", async (t) => {
  const set = new Set();
  globalThis.FontFace = class { constructor(family) { this.family = family; this.status = "unloaded"; } };
  globalThis.fonts = set;
  t.after(() => { delete globalThis.FontFace; delete globalThis.fonts; });
  const { FontFace, facesHere } = await import("./natives.mjs?faces"), bytes = Uint8Array.of(1, 2), how = { weight: "1 1000" };
  const face = new FontFace("one", bytes, how);
  set.add(face); set.add(new globalThis.FontFace("other"));
  assert.deepEqual(facesHere(), []);
  face.status = "loaded"; bytes[0] = 9;
  assert.deepEqual(facesHere(), [["one", Uint8Array.of(1, 2), how]]);
  assert.equal(facesHere()[0], facesHere()[0]);
  assert.equal(typeof device.canvas.faces, "function");
});

test("the picture is whole once drawn, made and nothing is pending", () => {
  const { glass, canvas } = device;
  let left = 2;
  const told = [];
  canvas.pending((whole, at, waits) => { told.push(waits); return left; });
  device.beat(1); glass.drawn = true;
  globalThis.requestAnimationFrame = () => {};
  globalThis.document ??= { getElementById: () => null };
  device.settle(); assert.equal(canvas.painted, false);
  left = 0; glass.making = true; device.settle(); assert.equal(canvas.painted, false);
  glass.making = false; device.settle(); assert.equal(canvas.painted, true);
  assert.ok(told.length > 0 && told.every((waits) => waits === undefined));
  delete globalThis.requestAnimationFrame; delete globalThis.document;
});

test("an unfinished picture, model or shader holds the reveal and is named", async () => {
  const { unfinished, countsOf } = await import("./whole.mjs");
  const drawing = { standIns: 0, building: 2, lost: [], waiting: 0, textures: { all: 3, left: ["floor"] }, models: { all: 1, left: ["door.glb"] } };
  assert.deepEqual(unfinished(drawing, false, 0, 0), ["texture floor", "model door.glb", "2 shaders"]);
  assert.equal(countsOf(drawing, 0), "Textures 2 of 3 · Models 0 of 1 · Shaders left 2");
  assert.deepEqual(unfinished({ ...drawing, building: 0, textures: { all: 3, left: [] }, models: { all: 1, left: [] } }, false, 0, 0), []);
});

test("a ttf font of the store is found by its name and by its address in a face's source, and sharing is the browser's own", async (t) => {
  setSite({ id: "t", media: { "cdn/value.f6.ttf": "media/f6.ttf" } });
  t.after(() => { setSite({}); delete globalThis.FontFace; delete globalThis.navigator.canShare; });
  const sources = [];
  globalThis.FontFace = class { constructor(family, source) { sources.push(source); } };
  const { FontFace } = await import("./natives.mjs?ttf");
  new FontFace("own", 'url("cdn/value.f6.ttf") format("truetype")');
  assert.match(sources[0], /^url\("[^"]*\/media\/f6\.ttf"\) format\("truetype"\)$/);
  t.mock.method(globalThis, "fetch", async (url) => new Response(url.endsWith("/media/f6.ttf") ? Uint8Array.of(0, 1, 0, 0) : "", { status: url.endsWith("/media/f6.ttf") ? 200 : 404 }));
  assert.deepEqual([...await device.files.bytes("cdn/value.f6.ttf")], [0, 1, 0, 0]);
  globalThis.navigator.canShare = () => true;
  assert.equal(device.navigator.canShare({}), true);
});

test("a player's words: name, id and settings", () => {
  const { own } = device;
  assert.match(own.id, /^[0-9a-f]{16}$/);
  assert.match(own.name, /^\w+ \w+$/);
  assert.deepEqual([own.guest, own.person, own.god, own.lookSensitivity, own.fov], [true, "{}", false, 1, 0]);
});

test("a count the game keeps unchanged after the engine is done stops holding the reveal", async () => {
  const { glass, canvas, settles } = await import("./glass.mjs?held");
  Object.assign(glass, { drawn: true, making: false });
  let count = 2;
  canvas.pending(() => count);
  const done = { standIns: 0, building: 0, lost: [], waiting: 0 };
  assert.deepEqual(settles({ ...done, building: 1 }, 0, undefined, 1000), ["1 shaders", "2 things the game is preparing"]);
  assert.deepEqual(settles({ ...done, building: 1 }, 0, undefined, 59000), ["1 shaders", "2 things the game is preparing"]);
  assert.deepEqual(settles(done, 0, undefined, 60000), ["2 things the game is preparing"]);
  count = 1;
  assert.deepEqual(settles(done, 0, undefined, 75000), ["1 things the game is preparing"]);
  assert.deepEqual(settles(done, 0, undefined, 90000), ["1 things the game is preparing"]);
  assert.deepEqual(settles(done, 0, undefined, 95000), []);
  assert.equal(canvas.painted, true);
});
