import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { desk, Budget, faults } from "./desk.mjs";

const drawn = [];
desk.engine = { draw_program: () => undefined, draw_program_state: () => 1, draw_buffer() {}, draw_write() {}, draw_drop() {}, draw_texture: () => true, draw_write_texture() {}, draw_image(id, layer, source) { drawn.push(source); return true; }, draw_group: () => true, draw_batch() {}, draw_pass: () => true, draw_count: () => true, draw_copy() {}, draw_begin: () => false, draw_submit() {} };
desk.limits = { maxTextureDimension2D: 8192, maxTextureDimension3D: 2048 };
desk.quality = "high"; desk.frame = 1; desk.wide = 200; desk.high = 100; desk.cssWide = 200; desk.cssHigh = 100; desk.place = "main"; desk.time = 1;
globalThis.OffscreenCanvas = class { constructor(wide, high) { this.width = wide; this.height = high; } getContext() { const canvas = this, calls = (this.calls ??= []); return new Proxy({ canvas }, { get: (its, name) => its[name] ?? (name === "measureText" ? (text) => ({ width: 32 * text.length }) : name === "createLinearGradient" ? () => ({ addColorStop() {} }) : name === "getImageData" ? () => ({ data: new Uint8ClampedArray(4 * canvas.width * canvas.height) }) : (...given) => { calls.push([name, ...given]); }), set: (its, name, value) => { its[name] = value; return true; } }); } };

const modes = { main: "3d" }, table = [], byName = new Map(), columns = { drawnFeet: new Float64Array(300), drawnTurn: new Float64Array(400), size: new Float64Array(300) }, clips = [], ended = [];
desk.world = { columns, row: (id) => byName.get(id) ?? null, named: (id, place) => byName.get(place + "::" + id) ?? byName.get(id) ?? null, localPlayer: () => null, modeOf: (place) => modes[place], lot: () => ({ pace: 1 }), placeRow: () => null, asset: () => undefined, ground: () => null, clipEvent: (row, facts) => clips.push([row.id, facts]), fxEnded: (row) => ended.push(row.id), view: null };
const sheet = (counts) => ({ texture(ctx) { counts.runs++; const look = ctx.self?.state?.look ?? "plain"; counts.looks.push(look); ctx.atlas({ frameSize: [32, 16], animations: { idle: 2, walk: 4 }, fps: 10, draw(pen, { animation, frame }) { counts.frames.push(animation + frame); } }); } }), counts = { runs: 0, looks: [], frames: [] };
desk.site = { scripts: { "scripts/tex-hero.js": async () => sheet(counts), "scripts/tex-one.js": async () => ({ texture(ctx) { ctx.canvas(64, 128); ctx.canvas(8, 8); } }), "scripts/broken.js": async () => ({ material() { throw new Error("no such thing"); } }), "scripts/band.js": async () => ({ material(ctx) { const m = new THREE.MeshBasicNodeMaterial({ transparent: true }); m.colorNode = ctx.fx.color.rgb.mul(ctx.fx.uvAlong); m.opacityNode = ctx.fx.alpha.mul(ctx.fx.uvAcross); return m; } }), "scripts/glow.js": async () => ({ material(ctx) { const m = new THREE.MeshBasicNodeMaterial({ transparent: true }), got = ctx.sprite.texture; m.colorNode = got.rgb.mul(ctx.param("power", 2)); m.opacityNode = got.a; return m; } }) } };

const THREE = await import("./three.mjs");
const { Buffer } = await import("./gpu.mjs");
const { shared, readyKinds, looks, LOOK, Kind, Look } = await import("./materials.mjs");
readyKinds();
for (const name of ["things", "seen", "looks", "bones", "scene", "lamps"]) shared[name] ??= new Buffer(4096);
const { main, Vector3, Quaternion } = await import("./view.mjs");
const { onBatch, shown, maker } = await import("./rows.mjs");
const { Things, rows } = await import("./things.mjs");
const { paint } = await import("./frame.mjs");
const { allPrograms, settlePrograms } = await import("./gpu.mjs");
const { lamps } = await import("./light.mjs");
const fx = await import("./fx.mjs"), sprites = await import("./sprites.mjs"), panels = await import("./panels.mjs"), acts = await import("./acts.mjs");
const stages = [await sprites.install({}), await fx.install({}), panels.install({}), await acts.install({})];

const near = (a, b, by = 1e-3) => a.forEach((value, k) => assert.ok(Math.abs(value - b[k]) < by, [...a] + " is not " + b));
const see = (x = 0, y = 1, z = 5, flat = false) => { main.look(new Vector3(x, y, z), new Quaternion(), { fov: 60, near: 0.1, far: 500, flat, size: 24, squeeze: 1, wide: 200, high: 100 }); main.layers = 0xffffffff; main.place = desk.place; };
see();
const spawn = (id, data, feet = [0, 0, 0], parent = null) => { const num = table.length, row = { num, id, kind: "object", place: "main", alive: true, data, parent, children: [] }; table.push(row); byName.set(id, row); parent?.children.push(row); columns.drawnFeet.set(feet, 3 * num); columns.drawnTurn.set([0, 0, 0, 1], 4 * num); columns.size.set([1, 1, 1], 3 * num); onBatch({ tick: ++desk.tick, spawned: [row], destroyed: [], changed: [], moved: [], events: [] }); return row; };
const change = (row, path, value) => { const keys = path.split("."); let at = row.data; for (const key of keys.slice(0, -1)) at = at[key] ??= {}; at[keys.at(-1)] = value; onBatch({ tick: ++desk.tick, spawned: [], destroyed: [], changed: [{ row, path, value }], moved: [], events: [] }); };
const kill = (row) => { row.alive = false; byName.delete(row.id); const batch = { tick: ++desk.tick, spawned: [], destroyed: [row], changed: [], moved: [], events: [] }; onBatch(batch); for (const stage of stages) stage.batch?.(batch); };
let serial = 0;
const emit = (name, payload, more = {}) => { const batch = { tick: ++desk.tick, spawned: [], destroyed: [], changed: [], moved: [], events: [{ id: "e" + ++serial, name, payload, sourceId: "me", place: "main", tick: desk.tick, ...more }] }; for (const stage of stages) stage.batch?.(batch); };
const step = (dt = 1 / 60) => { desk.frame++; for (const stage of stages) stage.before?.(dt, 1, new Budget(1000)); settlePrograms((its) => assert.fail(its.lost)); for (const stage of stages) stage.compute?.(); const items = []; for (const stage of stages) stage.glass?.(items, main); return items; };
const rest = async () => { for (let k = 0; k < 8; k++) { await new Promise((done) => setImmediate(done)); step(0); } };
const word = (look, k) => [...looks.data.subarray(4 * (look.from + k), 4 * (look.from + k) + 4)];
const placeOf = (things) => { const at = things.at * 20; return [rows.data[at + 3], rows.data[at + 7], rows.data[at + 11]]; };
const quiet = () => assert.deepEqual(faults.splice(0).map((its) => its.where + ": " + its.message), []);


const BURST = 'fx\npop spark burst=20 life=.5 v=sdir()*(1..2) acc=grav() sz=.1 col=<1,.5,.1> a=1>0 r=sprite(ember,add)';
test("a burst is born, falls, dies and its effect ends by itself", () => {
  emit("fx", { script: BURST, position: { x: 0, y: 1, z: 0 } }, { id: "one" });
  step(); const items = step();
  assert.equal(fx.byId.get("one").state().alive, 20);
  assert.equal(items.length, 1); assert.deepEqual([items[0][0], items[0][4]], [2, 20]);
  for (let k = 0; k < 60; k++) step();
  assert.equal(fx.byId.has("one"), false); assert.equal(fx.total.alive, 0); assert.equal(step().length, 0);
  quiet();
});
test("the same seed gives the same particles, stopFx lets them run out", () => {
  const RATE = 'fx\npop smoke rate=40 life=.4..6e0 v=<0,1,0> sz=.2 a=.5 r=sprite(smoke-puff,alpha)'.replace(".4..6e0", ".4...6"), many = [];
  for (const id of ["a1", "a2"]) emit("fx", { script: RATE, seed: 7, position: { x: 0, y: 1, z: 0 } }, { id });
  for (let k = 0; k < 40; k++) step();
  for (const id of ["a1", "a2"]) { const [crowd] = fx.byId.get(id).crowds; many.push([crowd.alive, ...crowd.V.subarray(0, 40)].map((v) => Math.round(v * 1e4))); }
  assert.ok(many[0][0] > 5); assert.deepEqual(many[0], many[1]);
  emit("stopFx", { id: "a1" }); emit("stopFx", { id: "a2" });
  for (let k = 0; k < 60; k++) step();
  assert.equal(fx.byId.size, 0); quiet();
});
test("bush-doof's gusts and every kind of sink run", () => {
  const SQ = "(((time()*.13).sin*12+.5)~*2-1)", all = ["fx", "pop flame rate=60 life=.5 on=disc(.2) acc=<1,0,0>*" + SQ + "*%gust|2 sz=.1>.3>0 a=1>0 r=sprite(flame-wisp,add,full,0,.2)", "pop chips burst=6 life=1 v=<0,3,0> acc=grav() sz=.1 r=mesh(box)", "pop trail n=2 pos=orbit(1,1) sz=.1 r=rib(.5,.05,12)", "pop glow n=1 sz=.1 a=1 r=light(<1,.5,.2>,2,6)", "pop dark burst=4 life=1 sz=.3 r=sprite(soft-disc,multiply)"].join("\n"), row = spawn("fire", { fx: { script: all, params: { gust: 3 } } });
  for (let k = 0; k < 12; k++) step();
  const state = fx.fxState(shown[row.num]);
  assert.deepEqual(state.populations.map((its) => [its.name, its.alive > 0]), [["flame", true], ["chips", true], ["trail", true], ["glow", true], ["dark", true]]);
  assert.ok(step().length >= 3); assert.ok(lamps.size > 0);
  change(row, "fx.params.gust", 5); step(); change(row, "fx.enabled", false); step(); assert.equal(fx.fxState(shown[row.num]).alive, 0);
  kill(row); step(); assert.equal(fx.effects.size, 0); assert.equal(lamps.size, 0); quiet();
});
test("entity(name) means the row of that name in the effect's own place", () => {
  const far = spawn("well", {}, [9, 0, 0]), own = spawn("main::well", {}, [4, 0, 0]);
  emit("fx", { script: "fx\npop dot n=1 pos=entity(well) sz=.1 r=sprite(mote,alpha)", position: { x: 0, y: 1, z: 0 } }, { id: "tied" }); step(); step();
  near(fx.byId.get("tied").crowds[0].V.subarray(0, 3), [4, 0, 0]);
  fx.byId.get("tied").drop(); kill(far); kill(own); quiet();
});
test("a program that cannot be read is told with its line", () => {
  emit("fx", { script: "fx\npop a rate=3 life=1 sz=nonsense r=sprite()" }); step();
  assert.match(faults.splice(0).map((its) => its.message).join(), /line 2: nonsense/); assert.equal(fx.effects.size, 0);
});

test("a drawn sheet gives a sprite its clips, size and frames", async () => {
  const row = spawn("hero", { sprite: { texture: "scripts/tex-hero.js", events: { walk: { 2: "step" } } }, anim: {} }, [2, 0, -1]);
  await rest();
  const part = shown[row.num].parts.get("sprite");
  assert.equal(part.picture.texture.wide, 128); assert.deepEqual(counts.frames, ["idle0", "idle1", "walk0", "walk1", "walk2", "walk3"]);
  near(word(part.look, 5), [0.5, 0.25, 0.5, 0]); near(word(part.look, 6), [0, 0.5, 0.25, 0.5]); assert.equal(word(part.look, 7)[0], 1);
  near(placeOf(part.things), [2, 0, -1]); assert.equal(part.kind.phase, "solid"); assert.ok(part.kind.material.cuts);
  step(0.11); near(word(part.look, 6), [0.25, 0.5, 0.25, 0.5]);
  change(row, "anim", { base: { clip: "walk", weight: 1 } }); near(word(part.look, 6), [0, 0, 0.25, 0.5]);
  step(0.11); step(0.1); assert.deepEqual(clips, [["hero", { name: "step", animation: "walk", frame: 2 }]]);
  change(row, "sprite.flipX", true); assert.ok(word(part.look, 6)[2] < 0);
  change(row, "sprite.tint", "#ff0000"); near(word(part.look, 0), [1, 0, 0, 1]);
  quiet();
});
test("a drawing that reads state is drawn again only when that changes", async () => {
  const row = byName.get("hero"), runs = counts.runs;
  change(row, "state", { hp: 3 }); await rest(); assert.equal(counts.runs, runs);
  change(row, "state.look", "angry"); await rest(); assert.equal(counts.runs, runs + 1); assert.equal(counts.looks.at(-1), "angry");
  const other = spawn("hero2", { sprite: { texture: "scripts/tex-hero.js" }, state: { look: "calm" } }); await rest();
  assert.equal(counts.looks.at(-1), "calm"); assert.notEqual(shown[other.num].parts.get("sprite").picture, shown[row.num].parts.get("sprite").picture);
  kill(row); kill(other); quiet();
});
test("the first canvas is the picture; flat places turn cutouts into glass, light by lamps and drift by parallax", async () => {
  modes.main = "2d-side"; see(4, 2, 50, true);
  const row = spawn("tree", { sprite: { texture: "scripts/tex-one.js", size: [2, 4], sortingLayer: 1, sortingOrder: 5, parallax: [0.5, 1] } }, [1, 0, 0]);
  await rest();
  const part = shown[row.num].parts.get("sprite");
  assert.deepEqual([part.picture.texture.wide, part.picture.texture.high], [64, 128]);
  assert.equal(part.kind.phase, "glass"); assert.equal(part.kind.test, false); assert.equal(part.order, 105); assert.equal(word(part.look, 7)[0], 0);
  step(); near(placeOf(part.things), [3, 0, 0]); see(8, 2, 50, true); step(); near(placeOf(part.things), [5, 0, 0]);
  const plain = spawn("rock", { sprite: { texture: "scripts/tex-one.js" } }); await rest(); const its = shown[plain.num].parts.get("sprite"), before = its.kind;
  lamps.add("lamp"); step(); assert.notEqual(its.kind, before); assert.equal(its.kind.material.unlit, false); lamps.clear(); step(); assert.equal(its.kind, before);
  kill(row); kill(plain); modes.main = "3d"; see(); quiet();
});
test("a sprite tiles, trails, blends, wears a script's material and gives all back", async () => {
  const free = looks.free.length, taken = looks.count, tiled = spawn("wall", { sprite: { texture: "scripts/tex-one.js", size: [4, 4], uvRect: { x: 0, y: 0, width: 3, height: 2 }, blend: "add" } }), ghost = spawn("ghost", { sprite: { texture: "scripts/tex-one.js", trail: { interval: 0.02, life: 0.2, count: 3 } } }), glow = spawn("glow", { sprite: { texture: "scripts/tex-one.js", size: [1, 1], material: { script: "scripts/glow.js", params: { power: 3 } } } });
  await rest();
  near(word(shown[tiled.num].parts.get("sprite").look, 6), [0, 0, 3, 2]);
  const part = shown[ghost.num].parts.get("sprite");
  for (let k = 0; k < 6; k++) { columns.drawnFeet[3 * ghost.num] += 0.5; onBatch({ tick: ++desk.tick, spawned: [], destroyed: [], changed: [], moved: [ghost], events: [] }); shown[ghost.num].settle(); step(0.03); }
  assert.equal(part.trail.ghosts.filter(Boolean).length, 3);
  const own = shown[glow.num].parts.get("sprite"); assert.ok(own.look && own.dress_); near([word(own.look, 8)[0]], [3]); near(word(own.look, 5), [1, 1, 0.5, 0]);
  emit("flash", { target: "wall", color: "#ff0000", duration: 0.2 }); step(0.01); assert.ok(word(shown[tiled.num].parts.get("sprite").look, 2)[3] > 0.8); for (let k = 0; k < 20; k++) step(0.02); near(word(shown[tiled.num].parts.get("sprite").look, 2), [0, 0, 0, 0]);
  const kinds = [tiled, ghost, glow].map((row) => shown[row.num].parts.get("sprite").look.kind); assert.equal(new Set(kinds).size, 3);
  kill(tiled); kill(ghost); kill(glow); const keptForFlashes = 1; assert.equal(looks.free.length - free + keptForFlashes, looks.count - taken); quiet();
});

test("numbers rise, decals fade and slashes and waves end", async () => {
  const reads = paint.reads;
  emit("damageNumber", { position: [0, 1, 0], value: -12 }); emit("damageNumber", { position: [0, 1, 0], text: "miss", lifetime: 0.4 });
  emit("decal", { position: [0, 0, 0], normal: [0, 1, 0], texture: "scripts/tex-one.js", lifetime: 1, fade: 0.5, rotation: 0 });
  emit("slash", { position: [0, 1, 0], shape: "crescent", noise: "forward", timing: "quick" }); emit("shockwave", { position: [0, 1, 0], speed: 2, scale: 4 });
  await rest(); assert.equal(faults.length, 0, JSON.stringify(faults));
  desk.frame++; for (const stage of stages) stage.compute?.();
  assert.equal(paint.reads, reads + 2);
  const items = step(); assert.ok(items.length >= 3, String(items.length)); assert.ok(items.every((item) => item[0] === 2 && item[4] > 0));
  for (let k = 0; k < 150; k++) step(0.02);
  assert.equal(step().length, 0); assert.equal(paint.reads, reads); quiet();
});
test("a decal's box and a voxel's edges face outward", () => {
  const words = acts.SHADERS.decal[1], corner = (i) => { const face = Math.floor(i / 6), k = i % 6, s = [1, 2, 4].includes(k) ? 0.5 : -0.5, t = [2, 4, 5].includes(k) ? 0.5 : -0.5, even = face % 2 === 0, side = even ? 0.5 : -0.5, q = even ? [s, t] : [t, s], axis = face >> 1; return axis === 0 ? [q[0], q[1], side] : axis === 1 ? [side, q[0], q[1]] : [q[1], side, q[0]]; };
  assert.match(words, /select\(vec2f|select\(t, s/);
  for (let i = 0; i < 36; i += 3) { const [a, b, c] = [0, 1, 2].map((k) => new Vector3(...corner(i + k))), way = b.clone().sub(a).cross(c.clone().sub(a)); assert.ok(way.dot(a.add(b).add(c)) > 0, "corner " + i); }
  assert.equal(acts.edgeBoxes(0.01).length, 12);
});
const box = () => { const part = { things: new Things(1), place(its) { this.things.matrix(0, its.matrix.elements); this.things.ball(0, 0, 0, 0, 1); }, dress() {}, drop() { this.things.drop(); this.look.drop(); } }; part.look = new Look(new Kind("a body")); part.things.block(0, 0, 1); part.things.wear(sprites.spriteMesh(), part.look, { place: "main" }); return part; };
test("squash, shake and flash play on a body and leave it as it was", () => {
  maker("testbody", box);
  const row = spawn("crate", { testbody: true }), child = spawn("lid", { testbody: true }, [0, 1, 0], row), its = shown[row.num], first = [...its.matrix.elements];
  emit("squash", { target: "crate", intensity: 1, duration: 0.2 }); step(0.1); near([its.matrix.elements[0], its.matrix.elements[5]], [1.5, 0.05]); near(placeOf(shown[child.num].parts.get("testbody").things), [0, 0.05, 0]);
  emit("shake", { target: "crate", intensity: 0.5, duration: 0.3 }); step(0.05); assert.notDeepEqual([...its.matrix.elements], first);
  emit("flash", { target: "crate" }); step(0.02);
  for (let k = 0; k < 30; k++) step(0.02);
  near(its.matrix.elements, first, 1e-9); near(placeOf(shown[child.num].parts.get("testbody").things), [0, 1, 0]);
  kill(child); kill(row); quiet();
});
test("the camera shakes and is punched, unless the player wants no motion", () => {
  desk.world.view = { place: "main", position: [0, 1, 5], quaternion: [0, 0, 0, 1] }; see();
  emit("cameraPunch", { direction: { x: 0, y: 0, z: 1 }, intensity: 1 }); step(0.036); near(main.eye, [0, 1, 4.88], 1e-3);
  see(); emit("screenShake", { intensity: 1, duration: 0.5 }); step(0.02); assert.ok(Math.hypot(main.eye[0], main.eye[1] - 1) > 1e-3);
  see(); desk.page = { settings: { reduceMotion: true } }; step(0.02); near(main.eye, [0, 1, 5], 1e-9); desk.page = null;
  for (let k = 0; k < 40; k++) step(0.02); see(); step(); near(main.eye, [0, 1, 5], 1e-9); desk.world.view = null; quiet();
});
test("a voxel is marked, pulses and is cleared", () => {
  const free = rows.free.length, taken = rows.count;
  emit("voxelMarkSet", { markId: "m", voxel: { x: 1, y: 2, z: 3 }, outline: { color: "#ffff00" }, fill: {}, pulse: {} }); step();
  emit("voxelMarkSet", { markId: "m", voxel: { x: 2, y: 2, z: 3 }, duration: 0.1 }); step(); emit("voxelMarkClear", { markId: "m" });
  assert.equal(rows.free.length - free, rows.count - taken); quiet();
});
test("an act that lacks what it needs is told", () => { emit("decal", {}); emit("slash", { position: [0, 0, 0], shape: "square" }); assert.deepEqual(faults.splice(0).map((its) => its.where), ["decal from me", "slash from me"]); });

test("a panel is laid on its body and picked where it is hit", () => {
  const canvas = new OffscreenCanvas(200, 100); desk.page = { panels: { of: () => ({ canvas, width: 200, height: 100, metres: 2, serial: 1 }) } };
  const row = spawn("sign", { ui: '<panel facing="screen">hi</panel>' }, [0, 1, 0]);
  const stage = stages[2], got = stage.pick(110, 50);
  assert.equal(stage.pick(1, 1), null); assert.ok(got); assert.equal(got.row, row); near([got.v, got.distance], [0.5, Math.hypot(5, 10 * Math.tan(Math.PI / 6) / 10)], 1e-3); assert.ok(got.u > 0.5);
  kill(row); assert.equal(stage.pick(110, 50), null); desk.page = null; quiet();
});

const RAIN = "fx follow=camera\npop rain n=14000 on=box(45,12,45).c(12) wrap=24 v=<-.6,-15,0>*(.9..1.1) size=.018..0.026 floor=die col=<.72,.78,.9> a=.45 sz=$size r=sprite(droplet,alpha,velocity,.035)\npop splash on=@rain?.6 life=.2..0.35 v=up(1..2)+sdir()*.7 acc=grav() size=.03..0.05 col=<.8,.85,.95> a=.7>0 sz=$size r=sprite(droplet,alpha)";
test("a rain of 14,000 runs on the graphics card with its splashes and costs no array per drop", () => {
  const ground = desk.world.ground; desk.world.ground = () => ({ kind: "heightmap", ready: () => true, heightAt: () => 0 });
  const row = spawn("rain", { fx: { script: RAIN } });
  for (let k = 0; k < 20; k++) step();
  quiet();
  const state = fx.fxState(shown[row.num]), [effect] = fx.effects;
  assert.ok(effect.crowds.every((crowd) => crowd.isSwarm)); assert.equal(state.totalAlive, null); assert.ok(state.totalExpectedAlive >= 14000);
  assert.deepEqual(state.populations.map((its) => its.name), ["rain", "splash"]); assert.ok(effect.crowds.every((crowd) => crowd.room > 0)); assert.ok(step().length >= 2);
  kill(row); step(); assert.equal(fx.effects.size, 0); quiet(); desk.world.ground = ground;
});
test("every word of motion is written for the graphics card", () => {
  const all = ["fx", "pop a n=5000 on=sphere(3) v=curl(.4)*.5+ci()+up(.2) acc=buoy(.4)+radial(.5)+vortex(1)+force(<0,1,0>)+wind()*.5 sz=.05 a=flick(8,.3)*noise(time()) rot=spin(.5) r=sprite(mote,add)", "pop b burst=6000 every=1 life=1..2 size=.02..0.05 v=blast(3)+sdir()*(1..4) acc=grav()+drag(.4) floor=bounce bounce=.4 sz=$size>0 col=<1,.5,.1>*fire() a=1>.75:1>0 r=sprite(ember,add,velocity,.05)", "pop c rate=6000 life=1 v=cone(20)*(2..4) acc=attract(2)+seek(<0,3,0>,2) floor=stick sz=.05 r=sprite(stalk,alpha)", "pop d n=4500 pos=orbit(2,1) sz=.05 r=sprite(mote,alpha)", "pop e on=@b life=.3 v=sdir()*.2 sz=.02 a=1>0 r=sprite(ember,add)"].join("\n");
  emit("fx", { script: all, position: { x: 0, y: 1, z: 0 } }, { id: "all" });
  const said = faults.splice(0).map((its) => its.message);
  assert.deepEqual(said, []);
  assert.ok(fx.byId.get("all").crowds.filter((crowd) => crowd.isSwarm).length >= 4, fx.byId.get("all").crowds.map((crowd) => crowd.isSwarm === true).join());
  for (let k = 0; k < 10; k++) step();
  assert.deepEqual(faults.splice(0).map((its) => its.message), []); assert.ok([...allPrograms()].filter(([key]) => key.startsWith("bind 1 0 4") || /\ncompute compute_/.test(key)).length >= 6);
  fx.byId.get("all").drop();
});
test("an effect nobody sees goes on in slower steps, its light goes on, and it is up to date when it is seen", () => {
  const FIRE = 'fx\npop flame rate=60 on=disc(.25) life=.5..0.9 v=up(1.6) sz=.3 acc=curl(.5)+drag(1) a=1 r=sprite(flame-wisp,add)\npop glow n=1 r=light(<1,.5,.2>,2,8)';
  const count = (x) => { emit("fx", { script: FIRE, seed: 4, position: { x, y: 1, z: 0 } }, { id: "fire" + x }); const its = fx.byId.get("fire" + x), [flame, glow] = its.crowds, turns = { flame: 0, glow: 0 }; for (const [name, crowd] of [["flame", flame], ["glow", glow]]) { const { tick } = crowd; crowd.tick = (dt) => { turns[name]++; tick.call(crowd, dt); }; } return { its, flame, turns }; };
  const seen = count(0), away = count(400);
  for (let k = 0; k < 240; k++) step(1 / 60);
  assert.ok(seen.turns.flame >= 239 && away.turns.glow >= 239, JSON.stringify([seen.turns, away.turns]));
  assert.ok(away.turns.flame < 60 && away.turns.flame > 30, String(away.turns.flame));
  assert.ok(Math.abs(away.flame.alive - seen.flame.alive) <= 8, away.flame.alive + " for " + seen.flame.alive);
  const ages = Array.from({ length: away.flame.top }, (_, i) => i).filter((i) => away.flame.L[i]).map((i) => away.flame.D[i * away.flame.S + 6]);
  assert.ok(new Set(ages.map((age) => age.toFixed(3))).size > ages.length / 2, "they are not born in bunches"); assert.ok(ages.every((age) => age >= 0));
  see(400, 1, 5); step(1 / 60); step(1 / 60); const from = away.turns.flame; for (let k = 0; k < 10; k++) step(1 / 60);
  assert.equal(away.turns.flame - from, 10); assert.ok(away.its.rest < 1e-9);
  see(); for (const { its } of [seen, away]) its.drop(); quiet();
});
test("the sine of effects is the sine", () => { for (let x = -40; x < 40; x += 0.0137) assert.ok(Math.abs(fx.sine(x) - Math.sin(x)) < 1e-6); });
test("a choice stands inside a sum and is read once per effect", () => {
  emit("fx", { script: "fx\npop k n=flick(.45,.2)*?mobile:16|28 sz=.1 r=sprite(mote,alpha)\npop m n=1 v=(?mobile:1|2)+1 sz=.1 r=sprite(mote,alpha)" }, { id: "pick" }); step(); step();
  quiet(); fx.byId.get("pick").drop();
});
test("a ribbon wears a script's material and faces where it is told", async () => {
  const row = spawn("band", { fx: { script: "fx\npop t n=2 pos=orbit(1,1) sz=.1 r=rib(.5,.05,12,facing=ground,script=scripts/band.js)" } });
  for (let k = 0; k < 20; k++) step(0.03); await rest();
  const said = faults.splice(0).map((its) => its.message); assert.deepEqual(said, []);
  kill(row); step();
});
test("a slash is as long as its size, turns with its caller and glows outward", () => {
  const row = spawn("knight", {}, [1, 0, 0]); columns.drawnTurn.set([0, Math.SQRT1_2, 0, Math.SQRT1_2], 4 * row.num); shown[row.num].settle();
  emit("slash", { position: [1, 1, 0], size: 3, bodyColor1: "#ffffff", bodyColor1Alpha: 0.25, bodyColor2Alpha: 0.5, bodyColor3Alpha: 0.75, edgeAlpha: 0.6, outwardGlow: 1, outwardGlowWidth: 0.5, outwardGlowSpeed: 2, attachTo: "knight" }, { sourceId: "knight" });
  step(0.05); const raw = acts.swings.raw; near([raw[3]], [1.5]); near(raw.subarray(8, 11), [-1, 0, 0]); near([raw[19], raw[23], raw[27], raw[31]], [0.6, 0.25, 0.5, 0.75]); near([raw[36], raw[37], raw[38]], [1, 0.5, 0.1]);
  columns.drawnTurn.set([0, 0, 0, 1], 4 * row.num); columns.drawnFeet.set([5, 0, 0], 3 * row.num); shown[row.num].settle(); step(0.01); near(raw.subarray(0, 3), [5, 1, 0]); near(raw.subarray(8, 11), [0, 0, -1]);
  kill(row); step(); assert.equal(acts.swings.count, 0); assert.equal(acts.punchAt(0.18), 0); assert.equal(acts.punchAt(0.036), 1); quiet();
});
test("a shockwave presses the ground cover where it stands", () => {
  const felt = []; emit("shockwave", { position: [2, 0, 1], scale: 6, speed: 1 }); step(0.25); desk.pressing("main", (x, y, z, how) => felt.push([x, z, how.radius])); near(felt[0], [2, 1, 1.5]);
  for (let k = 0; k < 40; k++) step(0.05); felt.length = 0; desk.pressing("main", () => felt.push(1)); assert.equal(felt.length, 0); quiet();
});
test("a sprite takes its size and feet from what is known of its picture", () => {
  near(sprites.measureOf({ kind: "sprite", world_height: 2, content_box: [0.25, 0.25, 0.5, 0.5] }, 64, 64).size, [4, 4]); near(sprites.measureOf({ kind: "sprite", content_box: [0.25, 0.25, 0.5, 0.5] }, 64, 64).anchor, [0.5, 0.25]);
  near(sprites.measureOf({ kind: "sprite", view: "topdown" }, 64, 64).anchor, [0.5, 0.5]); near(sprites.measureOf({ kind: "sprite", anchor_uv: [0.4, 0.9] }, 64, 64).anchor, [0.4, 0.1]); assert.equal(sprites.measureOf({ world_height: 2 }, 64, 64).size, null);
});
test("a scripted sprite keeps tint, blend and flash, and a broken script leaves the plain sprite", async () => {
  const good = spawn("lamp", { sprite: { texture: "scripts/tex-one.js", tint: "#ff0000", opacity: 0.5, blend: "add", normalStrength: 1, material: { script: "scripts/glow.js" } } }), bad = spawn("torn", { sprite: { texture: "scripts/tex-one.js", tint: "#00ff00", material: { script: "scripts/broken.js" } } });
  await rest();
  const one = shown[good.num].parts.get("sprite"), two = shown[bad.num].parts.get("sprite");
  assert.equal(one.look.kind.blend, "additive"); near(word(one.look, 0), [1, 0, 0, 0.5]); one.flash(1, 0, 0, 0.5); near(word(one.look, 7).slice(1, 3), [0xff0000, 0.5]);
  assert.match(faults.splice(0).map((its) => its.message).join(), /no such thing/); assert.ok(two.isBroken); near(word(two.look, 0), [0, 1, 0, 1]); near([word(two.look, 1)[2]], [1]); assert.equal(two.things.set.look, two.look);
  const none = spawn("nil", { sprite: { texture: "scripts/tex-one.js", uvRect: { x: 0, y: 0, width: 0, height: 1 } } }); await rest(); assert.match(faults.splice(0).map((its) => its.message).join(), /uvRect/);
  kill(good); kill(bad); kill(none); quiet();
});
test("a wall in front of a panel takes the press; a panel is lit unless it is a screen", () => {
  const canvas = new OffscreenCanvas(200, 100); desk.page = { panels: { of: () => ({ canvas, width: 200, height: 100, metres: 2, serial: 1 }) } };
  const row = spawn("sign2", { ui: '<panel facing="screen">hi</panel>' }, [0, 1, 0]), glowing = spawn("sign3", { ui: '<panel facing="screen" emissive>hi</panel>' }, [0, 1, -9]), stage = stages[2];
  assert.equal(shown[row.num].parts.get("ui").sheet.look.kind.material.unlit, false); assert.equal(shown[glowing.num].parts.get("ui").sheet.look.kind.material.unlit, true);
  desk.world.ports = { physics: { raycast: () => ({ distance: 2, id: "wall" }) } }; assert.equal(stage.pick(100, 50), null);
  desk.world.ports = { physics: { raycast: () => ({ distance: 2, id: "sign2" }) } }; assert.equal(stage.pick(100, 50).row, row);
  desk.world.ports = undefined; kill(row); kill(glowing); desk.page = null; quiet();
});
test("a game's box opens on a press, holds a door before the presser and shuts again", () => {
  const row = spawn("box", { boxart: { game: "@you/your-game" } }, [0, 0.5, 0]), part = shown[row.num].parts.get("boxart"), stage = stages[2];
  const got = stage.pick(100, 50); assert.equal(got.row, row); got.press(); for (let k = 0; k < 50; k++) step(0.02);
  assert.equal(part.open, 1); const asked = []; globalThis.confirm = (text) => { asked.push(text); return false; };
  stage.pick(100, 40).press(); assert.deepEqual(asked, ["Open https://spawn.co/@you/your-game ?"]); delete globalThis.confirm;
  part.press(); for (let k = 0; k < 50; k++) step(0.02); assert.equal(part.door, null); kill(row);
  spawn("box2", { boxart: { game: "nothing" } }); assert.match(faults.splice(0).map((its) => its.message).join(), /@handle/); kill(byName.get("box2"));
});

test("every shader made here is written for the checker", () => {
  const checker = process.env.WGSL_CHECK ?? "/data/workspace/tmp/bevy-scratch/draw6/wgsl-check", folder = process.env.WGSL_OUT ?? (existsSync(checker) ? mkdtempSync(join(tmpdir(), "fx-")) : null);
  for (const blend of ["normal", "additive", "multiply", "subtractive", "screen"]) for (const flags of [0, 1, 2, 3, 4, 5, 6, 7]) sprites.spriteKind({ blend, isCut: blend === "normal" && (flags & 1) > 0, isLit: (flags & 2) > 0, isPixel: (flags & 4) > 0, repeats: (flags & 1) > 0, isFlat: false }).entry(sprites.spriteMesh().layout, "main", false);
  sprites.spriteKind({ blend: "normal", isCut: true, isLit: true, isPixel: true, repeats: false, isFlat: false }).entry(sprites.spriteMesh().layout, "shade", true);
  return import("./materials.mjs").then(async ({ kinds }) => {
    for (const kind of kinds) if (!kind.name.startsWith("standard")) kind.entry((/panel$/.test(kind.name) ? panels.cardMesh() : sprites.spriteMesh()).layout, "main", false);
    for (const way of ["over", "multiply", "subtract"]) for (const kind of ["grain", "strip"]) for (const isTested of [true, false]) for (const isPixel of [true, false]) fx.sheetProgram(kind, way, isTested, isPixel);
    const { makeProgram } = await import("./gpu.mjs"); makeProgram(panels.lettersState, panels.lettersWords, "letters");
    for (const name in acts.SHADERS) makeProgram(...acts.SHADERS[name], name);
    if (folder) { mkdirSync(folder, { recursive: true }); for (const [key, its] of allPrograms()) { const name = its.where.replace(/\W+/g, "-").slice(0, 40) + "-" + its.id; writeFileSync(folder + "/" + name + ".wgsl", its.words); writeFileSync(folder + "/" + name + ".state", key.slice(0, key.indexOf("\n\n"))); } }
    if (folder && existsSync(checker)) { let said = ""; try { said = execFileSync(checker, [folder], { encoding: "utf8" }); } catch (error) { said = String(error.stdout) + error.stderr; } if (!process.env.WGSL_OUT) rmSync(folder, { recursive: true }); assert.match(said, /WRONG 0/, said.slice(0, 6000)); }
    quiet();
  });
});

const placed = (on, stream, seconds) => {
  const id = "arc" + ++serial;
  emit("fx", { script: "fx\npop a " + stream + " on=" + on + " r=sprite(soft-disc)", seed: 3, position: { x: 0, y: 0, z: 0 } }, { id });
  for (let k = 0; k < Math.round(seconds * 60); k++) step();
  const effect = fx.byId.get(id), [crowd] = effect.crowds, at = [];
  for (let i = 0; i < crowd.top; i++) if (crowd.L[i]) { const [x, y, z] = crowd.D.subarray(i * crowd.S, i * crowd.S + 3); at.push({ y, r: Math.hypot(x, z), turn: Math.atan2(x, z) }); }
  emit("destroyFx", { id }); emit("stopFx", { id });
  return at;
};
const spread = (at, key) => [Math.min(...at.map((p) => p[key])), Math.max(...at.map((p) => p[key]))];
const about = (got, want, by) => assert.ok(Math.abs(got[0] - want[0]) < by && Math.abs(got[1] - want[1]) < by, got + " is not " + want);
const HALF = Math.PI / 2;
const onProcessor = (run) => () => { const had = desk.limits; desk.limits = { ...had, maxStorageBuffersPerShaderStage: 4 }; try { run(); } finally { desk.limits = had; } };

test("arc is placed as Spawn places it: radians about +z, one unit and a quarter turn by default", async () => {
  const { arc } = await import("../builtin/fx.mjs");
  assert.deepEqual([arc().radius.v, arc().angle.v, arc().thickness, arc().sweep, arc({ r: 3 }).radius.v, arc(6, 90).angle.v], [1, HALF, undefined, undefined, 1, HALF]);
  const bare = placed("arc()", "n=500", 0.2);
  about(spread(bare, "r"), [1, 1], 1e-4); about(spread(bare, "turn"), [-HALF / 2, HALF / 2], 0.05);
  about(spread(placed("arc(3,3.14159)", "n=500", 0.2), "turn"), [-HALF, HALF], 0.05);
  about(spread(placed("arc(3,1.5708,1)", "n=500", 0.2), "r"), [2.5, 3.5], 0.05);
  about(spread(placed("arc(3).c(2)", "n=50", 0.2), "y"), [2, 2], 1e-4);
  quiet();
});
test("arc sweep is the seconds the emission takes to cross the arc, kept within one lifetime", onProcessor(() => {
  const start = placed("arc(4,3.14159,0,4)", "n=300", 1);
  about(spread(start, "turn"), [-HALF, -HALF], 0.03);
  about(spread(placed("arc(4,3.14159,0,8)", "rate=300 life=30", 3.4), "turn"), [-HALF, -HALF + Math.PI * 3.4 / 8], 0.08);
  about(spread(placed("arc(4,3.14159,0,20)", "rate=200 life=2", 7), "turn"), [-HALF, -HALF + Math.PI / 10], 0.08);
  about(spread(placed("arc(4,3.14159,0,2)", "rate=200 life=8", 6), "turn"), [-HALF, HALF], 0.08);
  about(spread(placed("arc(4,3.14159,0,-4)", "rate=200 life=2", 3), "turn"), [-HALF, HALF], 0.08);
  quiet();
}));
test("a swept arc is written for the graphics card too", async () => {
  const { simWords } = await import("./swarm.mjs"), { readProgram } = await import("../builtin/fx.mjs");
  const plan = fx.planOf(readProgram("fx\npop a rate=200 life=2 on=arc(4,3.14159,1,4) r=sprite(soft-disc)"), {}), { words } = simWords(plan.pops[0], plan);
  const birth = words.slice(words.indexOf("fn birth("), words.indexOf("fn tick("));
  assert.match(birth, /step_\(4\.0,1e-6\)/); assert.doesNotMatch(birth, /\?|Math\.|U\./);
});
test("smoke that mixes a colour curve with flicker, and a glow of fire light, both run", () => {
  const script = ["fx", "pop soot rate=40 on=disc(.3).c(.5) life=.7..1.3 v=up(1.1..1.8) size=.01..0.03 acc=curl(.9)+drag(3) col=(<.12,.02,.01>><.05,.03,.03>)*(.3+.7*flick(9,.9)) a=0>.08:.9>.7:.7>0 rot=spin(3) r=sprite(soft-disc,alpha)",
    "pop halo n=1 at=point().c(1) size=1 col=<1,.5,.16>*firelight(1.2,2)*%dim|1 a=.035 r=sprite(soft-disc,add)",
    "pop roll rate=12 on=box(11,.05,.3) life=1 v=<0,-.5,1.1> floor=bounce(.05) sz=.2 a=.2 r=sprite(smoke-puff,alpha,soft=1.5)"].join("\n");
  emit("fx", { script, position: { x: 0, y: 1, z: 0 } }, { id: "soot" });
  for (let k = 0; k < 20; k++) step();
  assert.ok(fx.byId.get("soot").state().alive > 1);
  emit("stopFx", { id: "soot" });
  for (let k = 0; k < 120; k++) step();
  quiet();
});
