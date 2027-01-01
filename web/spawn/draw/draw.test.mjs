import assert from "node:assert/strict";
import { Bytes, shapeOf } from "./writer.mjs";
import { test } from "node:test";
import * as start from "../core/start.mjs";
import * as world from "../core/world.mjs";
import * as memory from "../core/memory.mjs";
import { glass, picks } from "../device/device.mjs";
import { desk, Budget } from "./desk.mjs";
import { Registry } from "./parts.mjs";
import { mend } from "./mend.mjs";
import { asksNow, comings, fitTiles, pack, textures } from "./textures.mjs";
import { buffers } from "./buffers.mjs";
import { forms, offload, parts, relieve, room } from "./meshes.mjs";
import { forgets, isHired, mesher } from "./mesher.mjs";
import { hands } from "./mesh-worker.mjs";
import { hearsShort, shorts } from "./short.mjs";
import { CAMERA_STRIDE } from "./prelude.mjs";
import { View, words, cameraWords } from "./cameras.mjs";
import { capture, live as frameNow } from "./frame.mjs";
import { gpu, learn } from "./gpu.mjs";
import * as draw from "./index.mjs";
import { units, settleUnit, drawing } from "./units.mjs";

globalThis.document ??= { visibilityState: "visible", createElement: () => ({ style: {} }) };
globalThis.ImageData ??= class { constructor(data, width, height) { Object.assign(this, { data, width, height }); } };
globalThis.createImageBitmap ??= async (from) => ({ width: from.width, height: from.height, data: from.data });

const live = [new Map(), new Map(), new Map(), new Map()], frames = [], faults = [], refused = new Set(); let now = null, picked = null, tables = new Map(), shown = 0, seen = 1, lag = 0;
const reads = [], said = new Map();
const engine = {
  draw_begin() { now ??= { passes: [], counts: 0, copies: 0, tables: 0 }; }, draw_lag: () => lag, draw_open: () => 0, draw_submit() { if (!now || now.passes.length + now.counts + now.copies + now.tables === 0) return 0; frames.push(now); now = { passes: [], counts: 0, copies: 0, tables: 0 }; return 0; }, draw_show(id) { shown = id; },
  draw_buffer(id, size) { assert.ok(size > 0); live[0].set(id, size); }, draw_texture(id, size, mips, format) { live[1].set(id, { size: [...size], mips, format }); return true; }, draw_drop(kind, id) { live[kind].delete(id); },
  draw_write(id, offset, bytes) { assert.equal(bytes.length % 4, 0); if (id >= 16) assert.ok(offset + bytes.length <= live[0].get(id), "a write past its buffer"); }, draw_write_texture() {}, draw_image: () => true,
  draw_program(id, state, wgsl) { live[2].set(id, { state, wgsl }); }, draw_program_state(id) { return refused.has(live[2].get(id).wgsl) || [...refused].some((r) => r instanceof RegExp && r.test(live[2].get(id).wgsl)) ? 2 : 1; }, draw_program_fault: () => "refused here",
  draw_group(id, program, rows) { const binds = live[2].get(program).state.split("\n").filter((l) => l.startsWith("bind 1 ") && !/sampler/.test(l)); assert.equal(rows.length / 8, binds.length); for (let i = 0; i < rows.length; i += 8) assert.ok(live[rows[i + 1] === 0 ? 0 : 1].has(rows[i + 2]), "a group row of nothing"); live[3].set(id, program); return true; },
  draw_table(id, rows) { tables.set(id, rows.slice()); }, draw_see: (view, ids) => { for (const v of view) assert.ok(Number.isFinite(v)); return ids.length > 0 ? 1 : 0; }, draw_said: () => seen, draw_wanted() { const list = []; for (const [id, levels] of said) for (let k = 0; k < levels.length / 3; k++) if (levels[3 * k] === 0) list.push(0, id, k); return new Uint32Array(list); }, draw_form(id, reach, levels) { said.set(id, [...levels]); }, draw_form_drop(id) { said.delete(id); }, draw_fields: () => false,
  draw_pass(w) { now.passes.push([...w]); for (let i = 0; i < w[19]; i++) assert.ok(live[1].has(w[20 + 8 * i])); return true; }, draw_count() { now.counts++; }, draw_copy() { now.copies++; }, draw_copy_layer(from, to, layer) { now.copies++; (now.layers ??= []).push(layer); }, draw_copy_words() {},
  draw_read_buffer(id, from, size, done) { reads.push(() => done(new Uint8Array(size))); return true; }, draw_read_texture(id, mip, box, row, done) { reads.push(() => done(picked ? new Uint8Array(new Uint32Array([picked, 0, 0, 2]).buffer) : new Uint8Array(row * box[4]))); return true; },
  draw_features: () => ["rg11b10ufloat-renderable"], draw_limits: () => [8192, 2048, 256, 16, 8, 4, 12, 2 ** 27, 2 ** 28, 8, 32, 65535, 256, 1000],
};
for (const name of ["draw_part", "draw_part_drop", "draw_part_lods", "draw_part_lay", "draw_give", "draw_hide", "draw_rows"]) engine[name] = () => {};

let cubesMade = 0;
const cube = { schema: "bool", mesh(m) { cubesMade++; m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, 1, 0); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(tint(c.thing), 1.0); }" };
const properties = Object.fromEntries(Object.entries({ at: "position", rotation: "rotation", size: "vec3f", color: "color", camera: "f32", player: "player", cube: "bool", wide: { n: "f32" }, sways: "bool", tree: { tall: "f32", by: "thing" }, wear: { cut: "f32", far: "f32" }, bulk: { pick: "f32" } }).map(([name, schema]) => [name, { path: name + ".js", schema }]));
const load = { "cube.js": async () => { world.module("cube.js", cube, { game: true }); } };
Budget.prototype.has = () => true;
let clock = 0;
const step = (n = 1) => { for (let i = 0; i < n; i++) start.frame((clock += 40)); };

test("a world with one mesh and no passes of its own is drawn and shown", async () => {
  desk.engine = engine; learn(engine); desk.registry = new Registry({ accessor: world.wgslOf, isHaving: world.isHaving }); desk.registry.stored = new Set(); desk.part = draw.part; desk.benchmark = 1; desk.ready = true;
  glass.element = { clientWidth: 640, clientHeight: 360, style: {} };
  const blocks = [{ file: "a.yml", name: "eye", line: 1, props: { camera: 1, at: [1, 0, 0, 5] } }, { file: "a.yml", name: "box", line: 2, props: { cube: true, at: [1, 0, 0, 0] } }];
  await start.lay({ name: "test", tools: [], parts: {}, properties, types: {}, blocks, order: ["cube.js"], load }, { device: { fault: (error, where) => faults.push(where + ": " + (error.stack ?? error)), beat() {}, still() {}, settle() {}, parses() {} }, draw, net: { runs: () => 1, before() {}, after() {}, me: 1, self: null } });
  await start.fill(); step(8);
  assert.deepEqual(faults, []); assert.ok(parts.has("cube.js")); assert.equal(cubesMade, 1); assert.ok(glass.drawn); assert.ok(shown > 0); assert.ok(frames.at(-1).passes.length >= 2);
});

test("a pass that reads a picture runs after the pass that draws it, whatever the order they are said in", () => {
  draw.part("later.js", { textures: { second: { format: "rgba8unorm", size: [8, 8] } }, passes: [{ label: "reads", shader: "readsFirst", target: "second" }], shader: "fn readsFirst(p: Pixel) -> vec4f { return textureLoad(first, vec2i(p.px), 0); }" }, { game: true });
  draw.part("early.js", { textures: { first: { format: "rgba8unorm", size: [8, 8] } }, passes: [{ label: "writes", shader: "writesFirst", target: "first" }], shader: "fn writesFirst(p: Pixel) -> vec4f { return vec4f(p.uv, 0.0, 1.0); }" }, { game: true });
  step(4); assert.deepEqual(faults, []);
  const into = frames.at(-1).passes.map((w) => (w[19] ? w[20] : 0)); assert.ok(into.indexOf(textures.get("first").id) >= 0); assert.ok(into.indexOf(textures.get("first").id) < into.indexOf(textures.get("second").id));
});

test("a file said again with the same pictures keeps them", () => { const { id, gen } = textures.get("first"), its = desk.registry.files.get("early.js"); draw.part("early.js", { ...its.exports }, { game: true }); step(2); assert.equal(textures.get("first").id, id); assert.equal(textures.get("first").gen, gen); });

test("a refused program is mended once and then said aloud", () => {
  refused.add(/i32\(p\.px\.x\) \* 2u/); const mark = faults.length;
  draw.part("mixed.js", { textures: { mixed: { format: "rgba8unorm", size: [8, 8] } }, passes: [{ shader: "mixes", target: "mixed" }], shader: "fn mixes(p: Pixel) -> vec4f { return vec4f(f32(i32(p.px.x) * 2u)); }" }, { game: true }); step(4);
  assert.equal(faults.length, mark); assert.ok([...live[2].values()].some((p) => /i32\(2u\)/.test(p.wgsl)));
  refused.add(/hopeless/); draw.part("bad.js", { textures: { bad: { format: "rgba8unorm", size: [8, 8] } }, passes: [{ shader: "hopeless", target: "bad" }], shader: "fn hopeless(p: Pixel) -> vec4f { return vec4f(1.0); }" }, { game: true }); step(4);
  assert.equal(faults.length, mark + 1); assert.match(faults.at(-1), /refused here/); faults.length = 0;
});

test("counted passes run the count they say and an empty count runs none", () => {
  const rows = new Float32Array(64); let many = 5; draw.part("counts.js", { buffers: { rows }, passes: [{ shader: "counts", count: () => many }], shader: "var<storage, read_write> rows: array<vec4f>;\nfn counts(i: u32) { rows[i].x += 1.0; }" }, { game: true });
  for (let i = 0; i < 50 && frames.at(-1).counts !== 1; i++) step(1); assert.deepEqual(faults, []); assert.equal(frames.at(-1).counts, 1); many = 0; step(1); assert.equal(frames.at(-1).counts, 0);
});

test("the pointer is answered with the thing under it", async () => {
  const answers = [], was = picks.answer; let row = 0; memory.eachRow(memory.byName.get("cube"), (r) => { row = r; }); picks.answer = (...all) => answers.push(all); picks.wanted = true; picks.serial = 7; picks.x = 320; picks.y = 180; picked = row;
  for (let i = 0; i < 30 && answers.length === 0; i++) { step(1); for (const read of reads.splice(0)) read(); } picks.answer = was; picks.wanted = false; picked = null;
  assert.deepEqual(faults, []); assert.equal(answers[0][0], 7); assert.equal(memory.rowOf(answers[0][1]), row); assert.equal(answers[0][3], 1); assert.ok(Number.isFinite(answers[0][6]));
  const under = (words) => { const got = []; picks.answer = (...all) => got.push(all); picks.wanted = true; picks.serial++; const read = engine.draw_read_texture; engine.draw_read_texture = (id, mip, box, wide, done) => { reads.push(() => done(new Uint8Array(new Uint32Array(words).buffer))); return true; }; for (let i = 0; i < 30 && got.length === 0; i++) { step(1); for (const one of reads.splice(0)) one(); } engine.draw_read_texture = read; picks.answer = was; picks.wanted = false; return got[0]; };
  const ground = under([0, 0, new Uint32Array(new Float32Array([0.5]).buffer)[0], 2]), sky = under([0, 0, 0, 0]); assert.equal(ground[1], null); assert.equal(ground[3], 1); assert.ok(ground[6] < 5); assert.equal(sky[1], null); assert.equal(sky[3], null);
});

test("a still view of still things is drawn once and again only when what it sees or reads changed", () => {
  const cubes = world.having("cube"); let far = 20;
  draw.part("still.js", { textures: { stillDepth: { format: "depth32float", size: [64, 64] } }, cubes, passes: [{ label: "still", shader: "casts", target: "stillDepth", camera: [cubes, (thing, view) => { view.at.y += 9; view.rotation.x = -90; view.size.x = view.size.y = 8; view.size.z = far; view.fov = 0; }], moving: false }], shader: "fn casts(c: VertexOutput) -> bool { return true; }" }, { game: true });
  step(8); assert.deepEqual(faults, []); const passes = frames.at(-1).passes.length; assert.equal(frameNow.kept, 1); seen = 2; step(1); assert.equal(frameNow.kept, 0); assert.equal(frames.at(-1).passes.length, passes + 1); step(1); assert.equal(frameNow.kept, 1); far = 30; step(1); assert.equal(frameNow.kept, 0); step(1); assert.equal(frameNow.kept, 1);
  const { first } = desk.registry.passes.find((p) => p.label === "still").cameras; cameraWords(first).fill(0); step(1); assert.equal(frameNow.kept, 1); assert.ok(cameraWords(first).some((v) => v !== 0));
});

test("a view that only casts sees coarser levels by its own texel, and its empty layers are cleared once", () => {
  const cubes = world.having("cube"), views = [], { draw_see } = engine; let isMoving = true;
  const cast = (thing, view) => { view.at.y += 9; view.rotation.x = -90; view.size.x = view.size.y = 8; view.size.z = 20; view.fov = 0; };
  draw.part("casting.js", { textures: { castDepth: { format: "depth32float", size: [64, 64] } }, passes: [{ label: "casting", shader: "castsIt", target: "castDepth", camera: [cubes, cast], moving: true }], shader: "fn castsIt(c: VertexOutput) -> bool { return true; }" }, { game: true });
  engine.draw_see = (view, ids, sorted, phase) => { if (view[8] & 1 && ids.length > 0) views.push([view[7], view[8], view[9]]); return view[9] === 1 && !isMoving ? 0 : draw_see(view, ids); }; step(6); assert.deepEqual(faults, []);
  views.length = 0; step(1); const [scale, kind] = views.find((view) => view[2] === 1); assert.equal(kind, 5); assert.ok(Math.abs(scale - 64 / 8 / 3) < 1e-9);
  const passes = frames.at(-1).passes.length; isMoving = false; step(2); assert.equal(frames.at(-1).passes.length, passes - 1); isMoving = true; step(1); assert.equal(frames.at(-1).passes.length, passes);
  engine.draw_see = draw_see; desk.registry.drop("casting.js"); step(2); assert.deepEqual(faults, []);
});

test("detail falls only while the graphics card is what makes frames slow", () => {
  const slow = () => step(200); lag = 3; slow(); assert.equal(desk.detail, 1); lag = 60; slow(); assert.ok(desk.detail < 1); desk.detail = 1; const crawl = () => { for (let i = 0; i < 200; i++) start.frame((clock += 100)); }; lag = 32; crawl(); desk.detail = 1; crawl(); assert.equal(desk.detail, 1); desk.features.add("timestamp-query"); crawl(); assert.ok(desk.detail < 1); desk.features.delete("timestamp-query"); lag = 0; desk.detail = 1; assert.deepEqual(faults, []);
});

test("a capture answers a picture of the glass's size", async () => { const asked = capture({ hud: false }); step(2); for (const read of reads.splice(0)) read(); const got = await asked; assert.equal(got.width, 640); assert.equal(got.height, 360); assert.deepEqual(faults, []); });

test("two cameras of this player split the glass", () => { const eye = world.spawn({ camera: 1, at: [1, 3, 0, 5] }); step(3); assert.deepEqual(faults, []); assert.ok(gpu.cameras.length === 0 || gpu.cameras.every((c) => c.at.length === 3)); assert.ok(textures.get("the surface")?.id > 0 || eye); });

test("views packed into one picture do not overlap and lie inside it", () => {
  for (const sizes of [[[1024, 1024], [1024, 1024], [1024, 1024], [512, 512]], [[256, 256]], [[100, 30], [20, 90], [64, 64], [64, 64], [7, 3]]]) {
    const { w, h, at } = pack(sizes); at.forEach(([x, y], i) => { assert.ok(x + sizes[i][0] <= w && y + sizes[i][1] <= h); at.forEach(([u, v], j) => { if (i !== j) assert.ok(x + sizes[i][0] <= u || u + sizes[j][0] <= x || y + sizes[i][1] <= v || v + sizes[j][1] <= y); }); });
  }
});

test("camera tiles that do not fit the device are shrunk until every view does, and tiles that fit are not", () => {
  const tiles = (n, side) => Array.from({ length: n }, () => ({ isShut: false, cut: [0, 0, side, side] })), few = fitTiles(tiles(4, 1024), 16384);
  assert.equal(few.k, 1); assert.deepEqual([few.w, few.h, few.at], [2048, 2048, pack(Array(4).fill([1024, 1024])).at]);
  for (const [n, side] of [[17, 3904], [32, 3904], [40, 3904], [1, 20000]]) {
    const fit = fitTiles(tiles(n, side), 16384); assert.ok(fit.w <= 16384 && fit.h <= 16384, n + " of " + side);
    fit.at.forEach(([x, y], i) => { assert.ok(x + fit.cuts[i][2] <= 16384 && y + fit.cuts[i][3] <= 16384); fit.at.forEach(([u, v], j) => { if (i !== j) assert.ok(x + fit.cuts[i][2] <= u || u + fit.cuts[j][2] <= x || y + fit.cuts[i][3] <= v || v + fit.cuts[j][3] <= y); }); });
  }
  assert.equal(fitTiles(tiles(16, 4096), 16384).k, 1);
});

test("a scissored view says the same rectangle back through its crop", () => {
  const view = new View(); view.at = { space: 1, x: 0, y: 0, z: 0 }; view.fov = 1; view.resolution = { x: 200, y: 100 }; view.settle(); view.scissor = [0.25, 0.1, 0.5, 0.4]; words(119, view); const [x, y, z, w] = new Float32Array(cameraWords(119).slice().buffer, 76 * 4, 4);
  const a = [(-1 - z) / x, (1 - w) / y], b = [(1 - z) / x, (-1 - w) / y], back = [a[0] * 0.5 + 0.5, 0.5 - a[1] * 0.5, b[0] * 0.5 + 0.5, 0.5 - b[1] * 0.5]; [0.25, 0.1, 0.75, 0.5].forEach((v, i) => assert.ok(Math.abs(back[i] - v) < 1e-5));
});

test("a table and a picture said anew while the game runs take the place of the old", () => {
  const old = new Uint32Array(8), sheet = new Uint8Array(16), exports = { buffers: { grown_rows: old }, textures: { grown_sheet: { source: sheet, size: [4, 4], format: "r8unorm" } }, passes: [{ label: "grown", target: "grown_out", shader: "var<storage> grown_rows: array<u32>;\nfn grown(p: Pixel) -> vec4f { return textureLoad(grown_sheet, vec2i(0), 0) * f32(grown_rows[0]); }" }] };
  exports.textures.grown_out = { size: [4, 4], format: "rgba8unorm" }; draw.part("grown.js", exports, { game: true }); step(4); assert.deepEqual(faults, []);
  const b = buffers.get("grown_rows"), t = textures.get("grown_sheet"); assert.ok(b.id && t.id); const copies = () => frames.reduce((n, f) => n + f.copies, now.copies), before = copies();
  const more = new Uint32Array(32); more.begins = 8; exports.buffers.grown_rows = more; gpu.writeBuffer(more, 20, 4); assert.equal(b.array, more); assert.equal(live[0].get(b.id), 128);
  const to = new Uint8Array(32); to.begins = 16; exports.textures.grown_sheet.source = to; exports.textures.grown_sheet.size[1] = 8; step(2); assert.deepEqual(live[1].get(t.id).size, [4, 8, 1]); assert.equal(copies() - before, 0);
  exports.buffers.grown_rows = new Uint32Array(4); step(2); assert.equal(live[0].get(b.id), 16);
});
test("a table that grows keeps what a shader wrote and brings all the page gained", () => {
  const exports = { buffers: { told_rows: new Uint32Array(8), made_rows: new Uint32Array(8) }, passes: [{ label: "makes", target: "made_rows", count: 8, shader: "var<storage> told_rows: array<u32>;\nvar<storage, read_write> made_rows: array<u32>;\nfn makes(i: u32) { made_rows[i] = told_rows[i]; }" }] };
  draw.part("grows.js", exports, { game: true }); for (let i = 0; i < 6; i++) step(1); assert.deepEqual(faults, []);
  const log = [], { draw_write, draw_copy } = engine, grown = () => { const to = new Uint32Array(32); to.begins = 16; return to; };
  engine.draw_write = (id, at, bytes) => { for (const name of ["told_rows", "made_rows"]) if (id === buffers.get(name).id) log.push([name, at, bytes.length]); return draw_write(id, at, bytes); };
  engine.draw_copy = (is, from, to) => { for (const name of ["told_rows", "made_rows"]) if (is && to === buffers.get(name).id) log.push([name, "copy"]); return draw_copy(is, from, to); };
  exports.buffers.told_rows = grown(); exports.buffers.made_rows = grown(); step(1); Object.assign(engine, { draw_write, draw_copy });
  assert.deepEqual(log, [["told_rows", 0, 128], ["made_rows", "copy"], ["made_rows", 32, 96]]);
});
test("a mesh made for each thing is shared by things alike in what it reads and made again when that changes", () => {
  const made = [], tree = { schema: { tall: "f32", by: "thing" }, mesh(m, lod, t) { made.push(t); m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, t.tree.tall * (t.tree.by?.size?.x ?? 1), t.at.y > 50 ? 1 : 0); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" };
  draw.part("tree.js", tree, { game: true, property: "tree" }); world.module("tree.js", tree, { game: true });
  const holder = world.spawn({ size: [2, 1, 1] }), a = world.spawn({ tree: { tall: 2 }, at: [1, 0, 0, 0] }), b = world.spawn({ tree: { tall: 2 }, at: [1, 5, 0, 0] }); step(4); assert.deepEqual(faults, []);
  const p = parts.get("tree.js"), formOf = (t) => p.rows.get(world.rowOf(t)); assert.equal(typeof made[0], "number"); assert.ok(formOf(a)); assert.equal(formOf(a), formOf(b)); assert.equal(memory.lens.on, null);
  b.tree.tall = 3; step(4); assert.notEqual(formOf(a), formOf(b)); const was = formOf(b); b.tree.tall = 2; step(4); assert.equal(formOf(a), formOf(b));
  a.tree.by = holder; step(4); const on = formOf(a); assert.notEqual(on, formOf(b)); holder.size.x = 4; step(4); assert.notEqual(formOf(a), on); assert.notEqual(was, on); assert.deepEqual(faults, []);
});
test("a large picture is drawn from its preview at its full size and taken over in place", async () => {
  const { files } = await import("../device/device.mjs"), was = { ...files }, made = []; let arrive; const bitmap = (w, h) => ({ width: w, height: h, close() { this.closed = true; } });
  const before = globalThis.createImageBitmap, wait = () => new Promise((done) => setTimeout(done, 5)); globalThis.createImageBitmap = async (from, how) => { const one = bitmap(how?.resizeWidth ?? 512, how?.resizeHeight ?? 256); made.push([one, how]); return one; };
  Object.assign(files, { url: (path) => path, preview: () => ({ path: "media/small.webp", wide: 512, high: 256 }), bytes: async () => new Uint8Array(4), full: () => new Promise((done) => { arrive = () => done(new Uint8Array(9)); }), nears() {} });
  try {
    draw.part("large.js", { textures: { large: { source: "large.png", format: "rgba8unorm" } }, passes: [{ label: "largely", shader: "takes", target: "surface" }], shader: "fn takes(p: Pixel) -> vec4f { return large(p.uv); }" }, { game: true });
    for (let i = 0; i < 20 && textures.get("large")?.w !== 512; i++) { step(1); await wait(); } const t = textures.get("large"), { id, gen } = t; assert.equal(t.w, 512); assert.equal(t.h, 256); assert.equal(made[0][1].resizeQuality, "pixelated"); assert.equal(comings.size, 1);
    const sent = t.sent; step(2); arrive(); await wait(); step(1); assert.equal(comings.size, 0); assert.ok(t.sent > sent); assert.equal(t.id, id); assert.equal(t.gen, gen); assert.ok(made.at(-1)[0].closed); assert.deepEqual(faults, []);
  } finally { Object.assign(files, was); globalThis.createImageBitmap = before; }
});
test("a canvas source is sent again when it is painted and an empty one is never copied", () => {
  globalThis.OffscreenCanvas ??= class { constructor(width, height) { this.width = width; this.height = height; this.pen = { fillRect() {} }; } getContext() { return this.pen; } };
  const canvas = new OffscreenCanvas(0, 0), pen = canvas.getContext("2d"), was = engine.draw_image, sent = []; engine.draw_image = (id, layer, from, x, y, w, h) => { sent.push([layer, x, y, w, h]); return true; };
  draw.part("sheet.js", { textures: { sheet: { source: canvas, cell: [64, 64] } }, passes: [{ label: "sheeted", shader: "sheeted", target: "surface" }], shader: "fn sheeted(p: Pixel) -> vec4f { return sheet(p.uv, 0u); }" }, { game: true });
  for (let i = 0; i < 20; i++) step(1); assert.deepEqual(sent, []); assert.deepEqual(faults, []);
  canvas.width = 128; canvas.height = 64; pen.fillRect(0, 0, 1, 1); step(2); assert.deepEqual(sent, [[0, 0, 0, 64, 64], [1, 64, 0, 64, 64]]);
  step(3); assert.equal(sent.length, 2); pen.fillRect(0, 0, 1, 1); step(2); assert.equal(sent.length, 4); engine.draw_image = was;
});
test("quads counted by a thing's own field are packed into one draw", () => {
  draw.part("wide.js", { schema: { n: "f32" }, vertexCount: 6, instances: "wide_n", shader: "fn vertex(v: VertexInput, k: Thing) -> VertexOutput { var c: VertexOutput; c.at = toWorld(v.at + vec3f(f32(v.instanceIndex), 0.0, 0.0), k); return c; }\nfn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  world.spawn({ wide: { n: 3 }, at: [1, 0, 0, 0] }); step(20); assert.deepEqual(faults, []);
  const id = parts.get("wide.js").id, one = [...live[2].values()].find((p) => /wide_n/.test(p.wgsl)); assert.match(one.wgsl, /at_ % 6u/); assert.match(one.state, /lane 8 instance/);
  assert.ok([...tables.values()].some((rows) => { for (let i = 0; i < rows.length; i += 11) if (rows[i] === id && rows[i + 4] === 6 && rows[i + 5] === 4) return true; return false; }));
});
test("a name that a later file says is no fault and one that no file says is told", () => {
  draw.part("awaits.js", { textures: { awaits_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "awaits", target: "awaits_out", shader: "fn awaits(p: Pixel) -> vec4f { return vec4f(comesLate(p.uv.x)); }" }] }, { game: true }); step(5); assert.deepEqual(faults, []);
  draw.part("comes.js", { shader: "fn comesLate(x: f32) -> f32 { return x * 2.0; }" }, { game: true }); step(80); assert.deepEqual(faults, []);
  draw.part("lacks.js", { textures: { lacks_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "lacks", target: "lacks_out", shader: "fn lacks(p: Pixel) -> vec4f { return vec4f(neverSaid(p.uv.x)); }" }] }, { game: true }); step(80); assert.equal(faults.length, 1); assert.match(faults[0], /lacks\.js/); assert.match(faults[0], /neverSaid/); faults.length = 0;
  draw.part("lacks.js", {}, { game: true });
});
test("a part that waits for a word is not told lost once the file has come and before it is linked again", () => {
  draw.part("waits.js", { textures: { waits_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "waits", target: "waits_out", shader: "fn waits(p: Pixel) -> vec4f { return vec4f(comesLast(p.uv.x)); }" }] }, { game: true }); step(5);
  const unit = [...units].find((u) => u.p.label === "waits"), named = () => drawing().lost.filter((where) => where.includes("waits.js"));
  assert.notEqual(unit.fault, null); assert.deepEqual(named(), []);
  draw.part("last.js", { shader: "fn comesLast(x: f32) -> f32 { return x * 2.0; }" }, { game: true });
  const { has } = Budget.prototype; Budget.prototype.has = () => false; step(1); Budget.prototype.has = has;
  assert.deepEqual(named(), []); assert.equal(unit.isDone, false);
  step(5); assert.deepEqual(named(), []); assert.equal(unit.isDone, true); assert.deepEqual(faults, []);
});
test("a thing whose program waits for its turn still follows a replaced picture", () => {
  const exports = { textures: { swaps_in: { source: new Uint8Array(4), size: [1, 1], format: "rgba8unorm" }, swaps_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "swaps", target: "swaps_out", shader: "fn swaps(p: Pixel) -> vec4f { return textureLoad(swaps_in, vec2i(0), 0); }" }] };
  draw.part("swaps.js", exports, { game: true }); const its = () => [...units].find((u) => u.p.label === "swaps"); for (let i = 0; i < 50 && !its()?.now?.held; i++) step(1); assert.deepEqual(faults, []); const unit = its(), was = unit.now.held; desk.gen++; const t = textures.get("swaps_in"); t.gen++; unit.key = "old";
  settleUnit(unit, { has: () => false }); assert.notEqual(unit.now.held, was); step(4); assert.deepEqual(faults, []);
});
test("a function that ends in a discard still returns", () => {
  draw.part("gone.js", { passes: [{ label: "gone", shader: "gone", target: "surface" }], shader: "fn gone(p: Pixel) -> vec4f { if (p.uv.x > 0.5) { return vec4f(1.0); } else { let a = p.uv; } discard; }" }, { game: true });
  for (let i = 0; i < 50 && ![...live[2].values()].some((one) => /fn gone/.test(one.wgsl)); i++) step(1); assert.deepEqual(faults, []);
  assert.match([...live[2].values()].find((one) => /fn gone/.test(one.wgsl)).wgsl, /discard;\s*return vec4f\(\);\s*\}/);
});
test("a camera's row in the shader is as long as the row that is written", () => {
  draw.part("looks.js", { passes: [{ label: "looks", shader: "looks", target: "surface" }], shader: "fn looks(p: Pixel) -> vec4f { return vec4f(mainCamera.at + stillDepth_camera[1].at, 1.0); }" }, { game: true });
  for (let i = 0; i < 50 && ![...live[2].values()].some((one) => /fn looks/.test(one.wgsl)); i++) step(1); assert.deepEqual(faults, []);
  const all = [...live[2].values()].map((one) => one.wgsl).filter((words) => /cameras_\s*\[/.test(words)); assert.ok(all.length > 0);
  for (const words of all) { assert.equal(+/struct CameraRow_ \{ *@size\((\d+)\)/.exec(words.replace(/\s+/g, " "))[1], CAMERA_STRIDE); assert.ok(!/cameras_\s*\[[^\]]*\](?!\s*\.c\b)/.test(words)); }
});
test("mending changes only what mixes kinds of number", () => {
  const same = "struct A { x: f32, n: vec2u }\nfn f(a: A, i: u32) -> f32 { let v = vec3f(a.x) * 2.0; var s = 0.0; for (var k = 0u; k < a.n.x; k++) { s += v[k % 3u]; } if (any(v > vec3f(1.0))) { s = -s; } return s; }"; assert.equal(mend(same), same);
  assert.equal(mend("fn f(d: vec4f) -> vec4f { return select(d, vec4f(1.0), d > .5); }"), "fn f(d: vec4f) -> vec4f { return select(d, vec4f(1.0), d > vec4<f32>(.5)); }");
  assert.equal(mend("fn g(c: u32) -> u32 { return c; }\nfn f(i: i32) -> u32 { return g(i); }"), "fn g(c: u32) -> u32 { return c; }\nfn f(i: i32) -> u32 { return g(u32(i)); }");
  assert.equal(mend("fn f(a: f32, b: u32) -> bool { return a != b; }"), "fn f(a: f32, b: u32) -> bool { return a != f32(b); }");
  assert.equal(mend("fn f(a: bool, b: f32) -> bool { return a || b > 1. && b < 2.; }"), "fn f(a: bool, b: f32) -> bool { return a || (b > 1. && b < 2.); }");
  assert.equal(mend("fn f(a: u32) -> u32 { return a & 1u | a << 2u; }"), "fn f(a: u32) -> u32 { return (a & 1u) | (a << 2u); }");
});
test("a swaying part is drawn again over what rests in a still view", () => {
  draw.part("sways.js", { schema: "bool", mesh: cube.mesh, shader: "fn vertex(v: VertexInput, k: Thing) -> VertexOutput { var c: VertexOutput; c.at = toWorld(v.at + vec3f(sin(camera.time), 0.0, 0.0), k); return c; }\nfn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  const leaf = world.spawn({ sways: true, at: [1, 0, 0, 0] }); const was = engine.draw_see; engine.draw_see = (view, ids) => (ids.length > 0 ? 1 : 0); step(200); assert.deepEqual(faults, []);
  const from = frames.length; let held = 0, kept = 0; for (let i = 0; i < 8; i++) { step(1); held += frameNow.held; kept += frameNow.kept; } assert.deepEqual([held, kept, frames.slice(from).reduce((sum, frame) => sum + frame.copies, 0)], [4, 8, 4], "what sways is laid over the resting part every second frame"); assert.deepEqual(frames.slice(from).flatMap((frame) => frame.layers ?? []), [0, 0, 0, 0]);
  const { draw_said } = engine; let word = 1; engine.draw_said = () => word; step(4); word = 2; for (let i = 0; i < 2; i++) { step(1); if (i === 0) assert.equal(frameNow.held, 0, "a view whose resting part changed is not held"); } engine.draw_said = draw_said; step(4);
  const its = [...textures.values()].find((t) => /^what rests in still\.js/.test(t.name)); assert.ok(its); step(1); assert.equal(frameNow.kept, 1); engine.draw_see = was; world.destroy(leaf); step(1);
});

test("a part whose shader keeps no pixel of a depth picture is not drawn into it", () => {
  const cubes = world.having("cube"), drawnIn = (label) => [...units].filter((unit) => unit.p.label === label).map((unit) => unit.part.path).sort(), its = (says) => ({ schema: "bool", mesh: cube.mesh, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }\nfn lays(c: VertexOutput) -> bool { return " + says + "; }" });
  draw.part("laying.js", { textures: { laidDepth: { format: "depth32float", size: [64, 64] } }, passes: [{ label: "laying", shader: "lays", target: "laidDepth", camera: [cubes, (thing, view) => { view.at.y += 9; view.rotation.x = -90; view.size.x = view.size.y = 8; view.size.z = 20; view.fov = 0; }], moving: false }], shader: "fn lays(c: VertexOutput) -> bool { return true; }" }, { game: true });
  draw.part("sways.js", its("c.at.y > 0.5"), { game: true }); step(6); assert.deepEqual(faults, []); assert.deepEqual(drawnIn("laying"), ["sways.js"]);
  draw.part("sways.js", its("false"), { game: true }); step(6); assert.deepEqual(faults, []); assert.deepEqual(drawnIn("laying"), []); assert.ok([...units].some((unit) => unit.part?.path === "sways.js" && unit.p.label !== "laying"));
  desk.registry.drop("laying.js"); step(2); assert.deepEqual(faults, []);
});

test("a library's own displayColor does not take the glass's encoding away", () => {
  draw.part("toned.js", { textures: { toned: { format: "rgba8unorm", size: [8, 8] } }, passes: [{ shader: "tones", target: "surface" }], shader: "fn displayColor(light: vec3f) -> vec3f { return light / (light + 1.0); }\nfn tones(p: Pixel) -> vec4f { return vec4f(displayColor(vec3f(0.5)), 1.0); }" }, { game: true });
  const its = () => [...live[2].values()].find((one) => /fn tones/.test(one.wgsl)); for (let i = 0; i < 50 && !its(); i++) step(1); assert.deepEqual(faults, []);
  assert.match(its().wgsl, /1\.055/); assert.match(its().wgsl, /vec4f\(glassColor_\(/); assert.match(its().wgsl, /light \/\s*\(light \+ 1\.0\)/); desk.registry.drop("toned.js"); step(2);
});

test("a count that runs out is asked only once its program is made and what ran is said on the pass and the part", () => {
  const state = engine.draw_program_state; engine.draw_program_state = () => 0;
  let left = 2; const pass = { shader: "once", count: () => (left > 0 ? (left--, 3) : 0) }, pipeline = { cullMode: "back" }; draw.part("once.js", { buffers: { kept: new Float32Array(16) }, passes: [pass], shader: "var<storage, read_write> kept: array<vec4f>;\nfn once(i: u32) { kept[i].x += 1.0; }" }, { game: true });
  draw.part("cube.js", { ...cube, pipeline }, { game: true }); step(6); assert.equal(left, 2); assert.ok(!pass.ran);
  engine.draw_program_state = state; for (let i = 0; i < 50 && left > 0; i++) step(1); step(2); assert.deepEqual(faults, []); assert.equal(left, 0); assert.equal(pass.ran, true); assert.equal(pipeline.ran, true);
});

test("a model packed by meshopt, draco or basis comes out as the plain one", async () => {
  const { createRequire } = await import("node:module"), { readFileSync } = await import("node:fs"), { prepared } = await import("./models.mjs"), { reads, unpackPicture } = await import("./unpack.mjs");
  globalThis.require ??= createRequire(import.meta.url); globalThis.__dirname ??= ""; globalThis.__filename ??= ""; reads.bytes = async (url) => new Uint8Array(readFileSync(url));
  const take = (name) => prepared(name, new Uint8Array(readFileSync(new URL("../../../scripts/spawn/fixtures/water/models/" + name + ".glb", import.meta.url)))), plain = await take("plain");
  for (const name of ["meshopt", "draco", "basis"]) {
    const its = await take(name); assert.equal(its.count, plain.count, name); its.reach.forEach((v, i) => assert.ok(Math.abs(v - plain.reach[i]) < 0.002, name + " reaches " + its.reach));
    const spots = (m) => { const v = new DataView(m.bytes.buffer, m.bytes.byteOffset, m.bytes.byteLength), stride = m.bytes.byteLength / m.count, sum = [0, 0, 0, 0, 0, 0]; for (let n = 0; n < m.count; n++) for (let k = 0; k < 6; k++) sum[k] += Math.abs(v.getFloat32(n * stride + 4 * k, true)); return sum.map((x) => x / m.count); };
    const a = spots(plain); spots(its).forEach((v, k) => assert.ok(Math.abs(v - a[k]) < 0.004, name + " number " + k + ": " + v + " for " + a[k]));
  }
  const basis = await take("basis"), picture = [...basis.pictures.values()][0]; assert.equal(picture.format, "rgba8unorm-srgb"); assert.equal(picture.levels.length, 9); assert.equal(picture.levels[0].length, 256 * 256 * 4); assert.ok(picture.mean[3] > 0);
  await assert.rejects(unpackPicture(new Uint8Array(200), true, false)); desk.features.add("texture-compression-bc"); const packed = [...(await take("basis")).pictures.values()][0]; desk.features.delete("texture-compression-bc"); assert.equal(packed.format, "bc7-rgba-unorm-srgb"); assert.equal(packed.levels[0].length, 256 * 256);
});

test("a lost graphics device is told and the page does not load itself again", async () => {
  const { onLoss } = await import("./loss.mjs"), kept = new Map(), shown = []; let loads = 0;
  const page = { sessionStorage: { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v) }, location: { reload() { loads++; } } };
  const { loading } = await import("../device/shell.mjs"), was = loading.fail; loading.fail = (title) => shown.push(title);
  try {
    assert.equal(onLoss({ reason: "destroyed" }, page), "ended"); assert.equal(onLoss({ reason: "unknown", message: "reset" }, page), "told");
    assert.deepEqual([loads, shown.length], [0, 1]); assert.equal(onLoss({ reason: "unknown" }, { get sessionStorage() { throw new Error("blocked"); }, location: page.location }), "told"); assert.equal(loads, 0);
  } finally { loading.fail = was; }
});

test("a picture that no shader reads in its smaller copies is found by how it is read", async () => {
  const { deepNames } = await import("./parts.mjs");
  const deep = (text) => [...deepNames([text])].filter((n) => /^[a-h]Pic$/.test(n)).sort();
  assert.deepEqual(deep("let x = aPic(uv) + textureLoad(bPic, vec2i(p.xy), 0) + textureSampleLevel(cPic, linearSampler, f(uv, 2), 0.0); // dPic\nlet n = textureDimensions(ePic); let g = textureGather(1, fPic, linearSampler, uv);"), []);
  assert.deepEqual(deep("textureSample(aPic, s, uv) + textureSampleLevel(bPic, s, uv, 1.5) + textureLoad(cPic, p, lod) + textureNumLevels(dPic) + triplanar(ePic, c, 2.0) + max(aPic(uv), textureSampleLevel(fPic, s, uv, 0))"), ["aPic", "bPic", "cPic", "dPic", "ePic"]);
});

test("a picture pressed for a device with little memory stays close to itself", async () => {
  const { squeezed } = await import("./squeeze.mjs"), W = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
  const opened = (blocks, w, h) => { const out = new Uint8Array(4 * w * h); for (let b = 0; b < blocks.length / 16; b++) { let bit = 0; const take = (n) => { let v = 0; for (let i = 0; i < n; i++, bit++) v |= ((blocks[16 * b + (bit >> 3)] >> (bit & 7)) & 1) << i; return v; }; assert.equal(take(7), 64); const e = Array.from({ length: 8 }, () => take(7)), p = [take(1), take(1)]; for (let i = 0; i < 16; i++) { const k = W[take(i ? 4 : 3)], x = 4 * (b % (w / 4)) + (i & 3), y = 4 * Math.floor(b / (w / 4)) + (i >> 2); for (let c = 0; c < 4; c++) out[4 * (y * w + x) + c] = ((64 - k) * (2 * e[2 * c] + p[0]) + k * (2 * e[2 * c + 1] + p[1]) + 32) >> 6; } } return out; };
  const w = 64, h = 32, from = new Uint8Array(4 * w * h); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) from.set([x * 4, 255 - y * 7, x < 32 ? 40 : 90 + ((x + y) & 1) * 60, x > 48 && y > 16 ? 0 : 255], 4 * (y * w + x));
  const levels = squeezed(from, w, h, true); assert.equal(levels.length, 7); assert.equal(levels[0].length, w * h); assert.equal(levels[6].length, 16); assert.equal(squeezed(from, w, h, false).length, 1);
  const back = opened(levels[0], w, h); let sum = 0; for (let i = 0; i < back.length; i++) sum += (back[i] - from[i]) ** 2; assert.ok(Math.sqrt(sum / back.length) < 9, "off by " + Math.sqrt(sum / back.length)); for (let i = 3; i < back.length; i += 4) if (from[i] === 255 && !(((i >> 2) % w) > 47 && i >= 16 * w * 16)) assert.equal(back[i], 255);
  const flat = opened(squeezed(new Uint8Array(4 * 64).fill(200), 8, 8, false)[0], 8, 8); assert.ok(flat.every((v) => Math.abs(v - 200) <= 1));
  const many = new Uint8Array(4 * 1024 * 1024).map((_, i) => (i * 7919) >> 5); const t = performance.now(); squeezed(many, 1024, 1024, false); console.log("1 Mpx pressed in", Math.round(performance.now() - t), "ms");
});

test("a pass that shares a buffer with an earlier one waits until that one's program is made too", () => {
  const state = engine.draw_program_state; let isHeld = true; engine.draw_program_state = (id) => (isHeld && /77\.0/.test(live[2].get(id).wgsl) ? 0 : 1);
  const first = { shader: "welds", count: 4 }, second = { shader: "tags", count: 4 }, apart = { shader: "alone", count: 4 };
  draw.part("weld.js", { buffers: { welded: new Float32Array(16), lonely: new Float32Array(16) }, passes: [first, second, apart], shader: "var<storage, read_write> welded: array<vec4f>;\nvar<storage, read_write> lonely: array<vec4f>;\nfn welds(i: u32) { welded[i].x = 77.0; }\nfn tags(i: u32) { welded[i].y = 1.0; }\nfn alone(i: u32) { lonely[i].x = 2.0; }" }, { game: true });
  step(30); assert.deepEqual(faults, []); assert.deepEqual([first.ran, second.ran, apart.ran].map(Boolean), [false, false, true]);
  isHeld = false; step(3); engine.draw_program_state = state; assert.deepEqual([first.ran, second.ran], [true, true]);
});

test("a picture whose size a shader asks for shows its preview in its own size, and one without a preview is held until those beside it show", async () => {
  const { files } = await import("../device/device.mjs"), was = { ...files }, arrive = {}, small = {}, before = globalThis.createImageBitmap, wait = () => new Promise((done) => setTimeout(done, 5));
  globalThis.createImageBitmap = async (from, how) => ({ width: how?.resizeWidth ?? 512, height: how?.resizeHeight ?? 256, close() {} });
  Object.assign(files, { url: (path) => path, preview: (path) => (path.endsWith("table.png") ? null : { path: "media/" + path.split("/").at(-1) + ".small", wide: 512, high: 256 }), bytes: (path) => (path.startsWith("media/") ? new Promise((done) => { small[path] = () => done(new Uint8Array(4)); }) : Promise.resolve(new Uint8Array(4))), full: (path) => new Promise((done) => { arrive[path] = () => done(new Uint8Array(9)); }), nears() {} });
  try {
    draw.part("sized.js", { textures: { sizedOne: { source: "one.png" }, sizedTwo: { source: "two.png" }, sizedTable: { source: "table.png" } }, passes: [{ label: "sizes", shader: "sizes", target: "surface" }], shader: "fn sizes(p: Pixel) -> vec4f { if (textureDimensions(sizedOne, 0).x != 512u) { return vec4f(); } return sizedOne(p.uv) + sizedTwo(p.uv) + sizedTable(p.uv) + vec4f(vec2f(textureDimensions(sizedTable, 0)), 0.0, 0.0); }" }, { game: true });
    const turns = async (count) => { for (let i = 0; i < count; i++) { step(1); await wait(); } }, shown = () => ["sizedOne", "sizedTwo", "sizedTable"].map((name) => textures.get(name).w), comes = (table, name) => table[Object.keys(table).find((path) => path.includes(name))]();
    await turns(20); assert.deepEqual(shown(), [1, 1, 1]); const { blankPictures } = await import("./textures.mjs"); assert.deepEqual(blankPictures().filter((name) => name.startsWith("sized")), ["sizedOne", "sizedTwo"]);
    comes(small, "one.png"); await turns(4); assert.deepEqual(shown(), [512, 1, 1]);
    comes(small, "two.png"); await turns(4); assert.deepEqual(shown(), [512, 512, 512]);
    comes(arrive, "one.png"); comes(arrive, "two.png"); await turns(4); assert.deepEqual(shown(), [512, 512, 512]); assert.equal(textures.get("sizedOne").isFull, true); assert.deepEqual(faults, []);
  } finally { Object.assign(files, was); globalThis.createImageBitmap = before; }
});

test("a large table without a preview holds nothing: what is beside it shows, the loading screen does not wait, and it lands when it comes", async () => {
  const { files } = await import("../device/device.mjs"), was = { ...files }, arrive = {}, before = globalThis.createImageBitmap, wait = () => new Promise((done) => setTimeout(done, 5));
  globalThis.createImageBitmap = async (from, how) => ({ width: how?.resizeWidth ?? 512, height: how?.resizeHeight ?? 256, close() {} });
  const held = (path) => new Promise((done) => { arrive[path] = () => done(new Uint8Array(9)); });
  Object.assign(files, { url: (path) => path, preview: (path) => (path.endsWith("late.png") ? null : { path: "media/" + path.split("/").at(-1) + ".small", wide: 512, high: 256, bytes: 9 }), isLate: (path) => path.endsWith("late.png"), bytes: async () => new Uint8Array(4), full: held, late: held, nears() {} });
  try {
    draw.part("behind.js", { textures: { behindSeen: { source: "seen.png" }, behindTable: { source: "late.png" } }, passes: [{ label: "behind", shader: "behind", target: "surface" }], shader: "fn behind(p: Pixel) -> vec4f { if (textureDimensions(behindTable, 0).x != 512u) { return behindSeen(p.uv); } return behindSeen(p.uv) + behindTable(p.uv) + vec4f(vec2f(textureDimensions(behindSeen, 0)), 0.0, 0.0); }" }, { game: true });
    const turns = async (count) => { for (let i = 0; i < count; i++) { step(1); await wait(); } }, comes = (name) => arrive[Object.keys(arrive).find((path) => path.includes(name))]();
    await turns(20); assert.deepEqual([textures.get("behindSeen").w, textures.get("behindTable").w], [512, 1]);
    comes("seen.png"); await turns(6); assert.equal(comings.size, 0); assert.equal(glass.making, false);
    comes("late.png"); await turns(6); assert.equal(textures.get("behindTable").w, 512); assert.equal(textures.get("behindTable").isFull, true); assert.deepEqual(faults, []);
  } finally { Object.assign(files, was); globalThis.createImageBitmap = before; draw.part("behind.js", {}, { game: true }); step(2); }
});

test("the passes of one file keep their order when another file reads one and writes for the other", () => {
  const seen = [], pass = (shader) => ({ shader, count: () => { seen.push(shader); return 4; } });
  draw.part("ordered.js", { buffers: { orderA: new Float32Array(16), orderTag: new Float32Array(16) }, passes: [pass("ordersOne"), pass("ordersTwo")], shader: "var<storage, read_write> orderA: array<vec4f>;\nvar<storage, read_write> orderTag: array<vec4f>;\nfn ordersOne(i: u32) { orderA[i] = orderB[i]; }\nfn ordersTwo(i: u32) { orderTag[i].x = 1.0; }" }, { game: true });
  draw.part("between.js", { buffers: { orderB: new Float32Array(16) }, passes: [pass("betweens")], shader: "var<storage, read_write> orderB: array<vec4f>;\nfn betweens(i: u32) { orderB[i] = orderTag[i]; }" }, { game: true });
  step(20); assert.deepEqual(faults, []); seen.length = 0; step(1); assert.ok(seen.includes("betweens")); assert.ok(seen.indexOf("ordersOne") < seen.indexOf("ordersTwo"), seen.join(" "));
});

test("what was read between two frames is submitted before a table it reads is given up", () => {
  const rows = new Uint32Array(8), exports = { buffers: { read_rows: rows }, textures: { read_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "readsRows", target: "read_out", shader: "var<storage> read_rows: array<u32>;\nfn readsRows(p: Pixel) -> vec4f { return vec4f(f32(read_rows[0])); }" }] };
  draw.part("read.js", exports, { game: true }); step(4); assert.deepEqual(faults, []); const { draw_begin, draw_submit, draw_read_buffer } = engine; let open = 0, begun = 0;
  engine.draw_read_buffer = (...all) => { open++; return draw_read_buffer(...all); }; engine.draw_submit = () => { open = 0; return draw_submit(); }; engine.draw_begin = (whole) => { begun++; assert.equal(open, 0, "a copy still waits"); return draw_begin(whole); };
  gpu.readBuffer(rows); assert.equal(open, 1); exports.buffers.read_rows = new Uint32Array(32); step(1); Object.assign(engine, { draw_begin, draw_submit, draw_read_buffer }); assert.ok(begun > 0); assert.deepEqual(faults, []);
});

test("a picture read by its size that never comes keeps its preview, a stand-in is drawn in the size of the picture, and each is said once", async () => {
  const { files } = await import("../device/device.mjs"), was = { ...files }, before = globalThis.createImageBitmap, wait = () => new Promise((done) => setTimeout(done, 5)), small = { "sites/lost.png": "media/small.webp", "sites/stand.png": "sites/stand.png" }, of = (path) => "sites/" + path.split("/").at(-1);
  globalThis.createImageBitmap = async (from, how) => ({ width: how?.resizeWidth ?? 64, height: how?.resizeHeight ?? 64, close() {} });
  Object.assign(files, { url: (path) => (path.startsWith("media/") ? path : of(path)), preview: (path) => ({ path: small[of(path)], wide: 512, high: 256 }), bytes: async () => new Uint8Array(4), full: async () => null, nears() {} });
  try {
    draw.part("lost.js", { textures: { lostOne: { source: "lost.png" } }, passes: [{ label: "losts", shader: "losts", target: "surface" }], shader: "fn losts(p: Pixel) -> vec4f { if (textureDimensions(lostOne, 0).x != 512u) { return vec4f(); } return lostOne(p.uv); }" }, { game: true });
    draw.part("stood.js", { textures: { standOne: { source: "stand.png" } }, passes: [{ label: "stands", shader: "stands", target: "surface" }], shader: "fn stands(p: Pixel) -> vec4f { if (textureDimensions(standOne, 0).x != 512u) { return vec4f(); } return standOne(p.uv); }" }, { game: true });
    for (let i = 0; i < 20; i++) { step(1); await wait(); } assert.equal(textures.get("lostOne").w, 512); assert.deepEqual([textures.get("standOne").w, textures.get("standOne").h], [512, 256]); assert.equal(faults.length, 2); assert.match(faults.join("\n"), /lost\.png: no such picture/); assert.match(faults.join("\n"), /only a stand-in/); faults.length = 0;
  } finally { Object.assign(files, was); globalThis.createImageBitmap = before; }
});

test("a list of pictures told of a change is laid again, and a colour stands for what is not there", async () => {
  const before = globalThis.createImageBitmap, laid = [], wait = () => new Promise((done) => setTimeout(done, 5)); globalThis.createImageBitmap = async (from) => { if (from.data) laid.push([...from.data]); return { width: 1, height: 1, close() {} }; };
  try {
    const list = ["#cb0000"]; draw.part("listed.js", { textures: { listedOnes: { source: list } }, passes: [{ label: "lists", shader: "lists", target: "surface" }], shader: "fn lists(p: Pixel) -> vec4f { return listedOnes(p.uv, 0u); }" }, { game: true });
    for (let i = 0; i < 6; i++) { step(1); await wait(); } assert.deepEqual(laid, [[203, 0, 0, 255]]); list[0] = "#AAABgID/gA=="; gpu.writeBuffer(list); for (let i = 0; i < 6; i++) { step(1); await wait(); }
    assert.deepEqual(laid[1], [128, 128, 255, 128]); assert.throws(() => gpu.writeBuffer([1, 2])); assert.deepEqual(faults, []);
  } finally { globalThis.createImageBitmap = before; }
});

test("a pass of the main camera into another picture is not the eye's own", () => {
  draw.part("beyond.js", { textures: { beyondOne: { size: [8, 8], format: "rgba8unorm" }, eyesOne: { size: [8, 8], format: "rgba8unorm" } }, passes: [
    { label: "beyond a door", shader: "tellsWhose", target: "beyondOne", camera: (main, view) => { view.at.y += 1; }, mainCamera: true },
    { label: "the eye", shader: "tellsWhose", target: "eyesOne" }],
    shader: "fn tellsWhose(p: Pixel) -> vec4f { if (isEye) { return vec4f(0.125); } if (isMainCamera) { return vec4f(0.375); } return vec4f(0.625); }" }, { game: true });
  step(4); assert.deepEqual(faults, []); const texts = [...live[2].values()].map((p) => p.wgsl).filter((text) => /0\.(125|375|625)\b/.test(text));
  assert.ok(texts.some((text) => text.includes("0.375") && !text.includes("0.125")), "no program of the view beyond"); assert.ok(texts.some((text) => text.includes("0.125")), "no program of the eye"); assert.equal(texts.length, 2);
});

test("more cameras than a shader can read are drawn, and the ones it reads come first", () => {
  const many = (n) => ({ size: [4, 4, n], format: "rgba8unorm" }), one = world.spawn({ cube: true, at: [1, 2, 0, 0] }), all = (n) => [new Array(n).fill(one), (thing, view) => { view.at.y += 1; }];
  draw.part("crowd.js", { textures: { crowdWide: many(100), crowdRead: many(40) }, passes: [{ label: "wide", shader: "crowds", target: "crowdWide", camera: all(100) }, { label: "read", shader: "crowds", target: "crowdRead", camera: all(40) }, { label: "reads", shader: "readsCrowd", target: "surface" }],
    shader: "fn crowds(p: Pixel) -> vec4f { return vec4f(camera.at, 1.0); }\nfn readsCrowd(p: Pixel) -> vec4f { return vec4f(crowdRead_camera[3].at, 1.0) + crowdWide(p.uv, 0u); }" }, { game: true });
  step(6); assert.deepEqual(faults, []); const of = (label) => desk.registry.passes.find((p) => p.label === label).cameras; assert.ok(of("read").first + 40 <= 120); assert.ok(of("wide").first >= of("read").first + 40); assert.equal(of("wide").layers, 100);
  const slots = frames.at(-1).passes.map((w) => w[0]); assert.ok(Math.max(...slots) > 120, "the crowd is drawn: " + Math.max(...slots)); draw.part("crowd.js", {}, { game: true }); step(2);
});

test("a backdrop lies behind what already stands", () => {
  draw.part("heaven.js", { textures: { heavenly: { size: 1, format: "rgba8unorm" }, heavenDeep: { size: 1, format: "depth32float" } }, passes: [{ label: "heaven", shader: "fragment", target: ["heavenly", "heavenDeep"] }], vertexCount: 3, pipeline: { depthWriteEnabled: false, depthCompare: "always" }, shader: "struct VertexOutput { @builtin(position) to: vec4f }\nfn vertex(v: VertexInput, k: Thing) -> VertexOutput { let on = vec2f(f32(v.vertexIndex / 2u), f32(v.vertexIndex % 2u)) * 4.0 - 1.0; return VertexOutput(vec4f(on, 0.625, 1.0)); }\nfn fragment(c: VertexOutput) -> vec4f { return vec4f(0.4375); }" }, { game: true });
  step(4); assert.deepEqual(faults, []); const made = [...live[2].values()].filter((p) => p.wgsl.includes("0.4375")); assert.ok(made.length > 0);
  for (const p of made) { assert.match(p.state, /^depth \S+ 0 less-equal/m); assert.match(p.wgsl, /place_\.z = o_\.place_\.w/); assert.match(p.wgsl, /o_\.place_ = vec4f\(c_\.to\.xy \* camera\.crop_\.xy/, "the place a part gives itself is not used"); }
});

test("a spared pass that is still being made holds no other back", () => {
  const run = (isSpared) => {
    const name = isSpared ? "spareA" : "spareB", was = engine.draw_program_state, before = frames.length; let ran = 0; engine.draw_program_state = (id) => (live[2].get(id).wgsl.includes("0.8125") ? 0 : was(id));
    draw.part(name + ".js", { buffers: { [name + "Rows"]: new Float32Array(16) }, passes: [{ label: "slowly", shader: name + "Slow", spared: isSpared, count: 4 }, { label: "goes", shader: name + "Goes", count: () => { ran++; return 4; } }], shader: `var<storage, read_write> ${name}Rows: array<vec4f>;\nfn ${name}Slow(i: u32) { ${name}Rows[i].x = 0.8125; }\nfn ${name}Goes(i: u32) { ${name}Rows[i].y = 1.0; }` }, { game: true });
    step(4); const goes = desk.registry.passes.find((p) => p.shader === name + "Goes" || p.entry === name + "Goes").pass.ran === true; engine.draw_program_state = was; step(2); assert.ok(frames.length > before); return goes;
  };
  assert.equal(run(false), false); assert.equal(run(true), true); assert.deepEqual(faults, []);
});

test("no frame is begun while the device is truly behind, and the detail goes down", () => {
  let open = 0; lag = 300; const was = { open: engine.draw_open, detail: desk.detail }, begun = () => frames.length; engine.draw_open = () => open; step(3); const before = begun(), skipped = frameNow.skipped; step(1); assert.ok(begun() > before); assert.equal(frameNow.skipped, skipped);
  open = 3; const at = begun(); step(5); assert.equal(begun(), at); assert.equal(frameNow.skipped, skipped + 5); open = 2; step(1); assert.ok(begun() > at); assert.ok(desk.dt > 0.2, "the time that passed: " + desk.dt);
  open = 3; lag = 60; const near = begun(); step(5); assert.ok(begun() - near >= 5, "a word that comes late holds no frame back"); lag = 300; open = 9; const stuck = begun(); step(100); assert.ok(begun() > stuck, "a device that never answers stops the picture for good"); desk.detail = 1; for (let i = 0; i < 12; i++) { open = 3; step(9); open = 0; step(1); }
  assert.ok(desk.detail < 1, "the detail stays at " + desk.detail); engine.draw_open = was.open; lag = 0; step(2); desk.detail = was.detail; assert.deepEqual(faults, []);
});

test("a library's pass through a camera that no part joins only clears its pictures", () => {
  const say = (path, label) => { draw.part(path, { textures: { [label + "Ids"]: { format: "r32uint", size: 1 }, [label + "Deep"]: { format: "depth32float", size: 1 } }, passes: [{ label, shader: label + "Id", target: [label + "Ids", label + "Deep"], camera: (main, view) => { view.at.y += 1; } }], shader: "const " + label + "One_ = 1u;" }, { game: !path.startsWith("lib/") }); step(4); };
  say("lib/openings.js", "lonely"); assert.deepEqual(faults, []); assert.equal(desk.registry.kindOf(desk.registry.passes.find((p) => p.label === "lonely")), "draw");
  say("misnamed.js", "misnamed"); assert.equal(faults.length, 1); assert.match(faults[0], /names fn misnamedId/); faults.length = 0;
});

test("what is laid down once from a picture waits for the whole picture when the player starts where it is seen", async () => {
  const { files } = await import("../device/device.mjs"), was = { ...files }, arrive = {}, before = globalThis.createImageBitmap, wait = () => new Promise((done) => setTimeout(done, 5));
  globalThis.createImageBitmap = async (from, how) => ({ width: how?.resizeWidth ?? 512, height: how?.resizeHeight ?? 256, close() {} });
  Object.assign(files, { url: (path) => path, preview: () => ({ path: "media/small.webp", wide: 512, high: 256 }), bytes: async () => new Uint8Array(4), full: (path) => new Promise((done) => { arrive[path] = (bytes) => done(bytes); }), nears() {} });
  const mark = faults.length, taken = {}, due = {}, seat = (name, more = {}) => {
    due[name] = 64; taken[name] = [];
    draw.part(name + ".js", { textures: { [name + "Ink"]: { source: name + ".png", format: "rgba8unorm" } }, buffers: { [name + "Texels"]: () => 1024, [name + "After"]: () => 1024 }, passes: [
      { label: name + " laid", shader: name + "Lays", count: () => { const n = due[name]; due[name] = 0; if (n > 0) taken[name].push(textures.get(name + "Ink").isFull === true); return n; }, ...more }],
      shader: `var<storage, read_write> ${name}Texels: array<vec4f>;\nfn ${name}Lays(i: u32) { ${name}Texels[i] = textureSampleLevel(${name}Ink, nearestSampler, vec2f(f32(i) / 64.0, 0.5), 0.0); }` }, { game: true });
  }, passOf = (name) => desk.registry.passes.find((p) => p.label === name + " laid").pass;
  try {
    seat("seated"); seat("spares", { spared: true }); seat("nowhere"); for (let i = 0; i < 12; i++) { step(1); await wait(); }
    assert.deepEqual(faults.slice(mark), []); assert.deepEqual(taken.seated, [], "its count was spent before its picture was there"); assert.equal(due.seated, 64); assert.notEqual(passOf("seated").ran, true); assert.equal(taken.spares.length, 1);
    for (const path of Object.keys(arrive)) arrive[path](path.includes("nowhere") ? null : new Uint8Array(9)); for (let i = 0; i < 12; i++) { step(1); await wait(); }
    assert.deepEqual(taken.seated, [true]); assert.equal(due.seated, 0); assert.deepEqual(taken.nowhere, [true], "a picture that never comes holds its pass for good"); assert.equal(faults.length, mark + 1); assert.match(faults.at(-1), /nowhere\.png: no such picture/); faults.length = mark;
    due.seated = 8; step(2); assert.equal(taken.seated.length, 2);
  } finally { Object.assign(files, was); globalThis.createImageBitmap = before; for (const name of Object.keys(due)) draw.part(name + ".js", {}, { game: true }); step(2); }
});

const refusing = async (act) => {
  const { files } = await import("../device/device.mjs"), was = { ...files }, before = globalThis.createImageBitmap, wait = () => new Promise((done) => setTimeout(done, 5)), site = { isRefused: true, asked: [], open: 0 };
  globalThis.createImageBitmap = async (from, how) => { if (from.closed) throw new Error("closed"); site.open++; return { width: how?.resizeWidth ?? from.width ?? 64, height: how?.resizeHeight ?? from.height ?? 32, data: from.data, close() { if (!this.closed) site.open--; this.closed = true; } }; };
  const answers = async (path) => { site.asked.push(path); if (path.startsWith("small/")) return new Uint8Array(4); if (path.endsWith(".pbr.json")) return new TextEncoder().encode(JSON.stringify({ maps: { basecolor: "seen/" + path + ".color.png", normal: path + ".normal.png", roughness: path + ".rough.png" } })); if (site.isRefused) throw new Error(path + ": the site answered 403"); return new Uint8Array(9); };
  Object.assign(files, { url: (path) => path, preview: (path) => (path.startsWith("seen/") ? { path: "small/" + path, wide: 512, high: 256 } : null), bytes: answers, full: answers, nears() {} });
  const goes = async (n = 12) => { for (let i = 0; i < n; i++) { step(1); await wait(); } };
  try { await act(site, goes); } finally { Object.assign(files, was); globalThis.createImageBitmap = before; }
};

test("a picture the site refuses leaves its preview or a plain layer, holds no pass, and is there once it can be had", () => refusing(async (site, goes) => {
  const mark = faults.length; let ran = 0;
  draw.part("refused.js", { textures: { refusedSeen: { source: "seen/a.png" }, refusedPlain: { source: "b.png" }, refusedNormal: { source: "c.png", format: "rgba8unorm" }, refusedMany: { source: ["d.png", "e.png"] } }, buffers: { refusedRows: new Float32Array(16) }, passes: [{ label: "refuses", shader: "refuses", count: () => { ran++; return 4; } }],
    shader: "var<storage, read_write> refusedRows: array<vec4f>;\nfn refuses(i: u32) { let at = vec2f(0.5); refusedRows[i] = textureSampleLevel(refusedSeen, nearestSampler, at, 0.0) + textureSampleLevel(refusedPlain, nearestSampler, at, 0.0) + textureSampleLevel(refusedNormal, nearestSampler, at, 0.0) + textureSampleLevel(refusedMany, nearestSampler, at, 0u, 0.0); }" }, { game: true });
  await goes(); const size = (name) => { const t = textures.get(name); return [t.w, t.h, t.d]; };
  assert.ok(ran > 0, "the pass waits for pictures that do not come"); assert.deepEqual(["refusedSeen", "refusedPlain", "refusedMany"].map(size), [[512, 256, 1], [1, 1, 1], [1, 1, 2]]); assert.equal(faults.length, mark + 5); const asked = site.asked.length; await goes(); assert.equal(site.asked.length, asked, "it is asked for again at once");
  asksNow(); await goes(); assert.equal(faults.length, mark + 5, "it is said again"); assert.ok(site.asked.length > asked);
  site.isRefused = false; asksNow(); await goes(); assert.deepEqual(["refusedSeen", "refusedPlain", "refusedNormal", "refusedMany"].map(size), [[512, 256, 1], [64, 32, 1], [64, 32, 1], [64, 32, 2]]); assert.equal(faults.length, mark + 5); faults.length = mark; draw.part("refused.js", {}, { game: true }); step(2);
}));

test("a surface whose maps the site refuses is laid once from what is there, and again when they come", () => refusing(async (site, goes) => {
  const mark = faults.length; draw.part("plated.js", { surfaces: { plated: "plates.pbr.json" }, textures: { platedOut: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "plates", target: "platedOut", shader: "fn plates(p: Pixel) -> vec4f { return textureSampleLevel(surfaces_color, repeatSampler, p.uv, plated, 0.0); }" }] }, { game: true });
  await goes(30); assert.ok(desk.registry.surfaceList.some((s) => s.source === "plates.pbr.json")); const held = live[1].size; await goes(20); assert.equal(live[1].size, held, "a picture is made in every frame"); assert.equal(site.open, 0); assert.equal(faults.length, mark + 3); assert.match(faults.slice(mark).join(" "), /answered 403/);
  const passes = () => frames.slice(-40).reduce((n, f) => n + f.passes.length, 0), still = passes(); await goes(40); assert.equal(passes(), still);
  site.isRefused = false; let laid = 0; const { draw_image } = engine; engine.draw_image = (...all) => { laid++; return draw_image(...all); }; asksNow(); await goes(20); engine.draw_image = draw_image; assert.equal(laid, 3); assert.equal(site.open, 0); assert.equal(faults.length, mark + 3); faults.length = mark; draw.part("plated.js", {}, { game: true }); step(2);
}));

test("words that a file on its way may say are no fault until every file has come", () => {
  const mark = faults.length, was = world.world.coming; world.world.coming = 1;
  draw.part("early2.js", { textures: { early2_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "early2", target: "early2_out", shader: "fn early2(p: Pixel) -> vec4f { return vec4f(comesLater2(p.uv.x)); }" }] }, { game: true });
  step(300); assert.equal(faults.length, mark); draw.part("late2.js", { shader: "fn comesLater2(x: f32) -> f32 { return x; }" }, { game: true }); world.world.coming = was; step(100); assert.equal(faults.length, mark); draw.part("early2.js", {}, { game: true }); step(2);
});

test("things that say the same key stand on one mesh, each at the level it needs, and a mesh asked for without a level makes none", async () => {
  const built = [], wear = { schema: { cut: "f32", far: "f32" }, lods: [200, 40], mesh(m, lod, t) { const list = ["wear", t.wear.cut]; if (m.same([], list.join(), () => [1])) return; built.push(lod); for (let i = 0; i < 96; i++) m.vertex(i % 3, i % 5, 0.1 * lod); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" };
  draw.part("wear.js", wear, { game: true, property: "wear" }); world.module("wear.js", wear, { game: true }); const all = []; for (let i = 0; i < 6; i++) all.push(world.spawn({ wear: { cut: i % 2, far: i }, at: [1, i, 0, -400] }));
  step(6); assert.deepEqual(faults, []); const p = parts.get("wear.js"), its = () => all.map((t) => p.rows.get(world.rowOf(t))); assert.ok(built.length <= 2, "built " + built); assert.ok(!built.includes(1), "a thing far away is built at the finest level");
  const before = built.length, asked = gpu.mesh(wear.mesh, all[0]); step(2); assert.ok((await asked) > 0); assert.equal(built.length, before); const stocks = new Set(its().map((f) => f.levels.find(Boolean).stock)); assert.equal(stocks.size, 2);
  for (const t of all) world.remove?.(t); step(2);
});

test("meshes over the limit go back to what is seen, and a device that runs short gets less detail, then one sentence", async () => {
  const { loading } = await import("../device/shell.mjs"), was = loading.fail, shown = [], held = { most: room.most, coarser: room.coarser, detail: desk.detail }; loading.fail = (text) => shown.push(text);
  const wide = { schema: { pick: "f32" }, lods: [300, 60], mesh(m, lod, t) { for (let i = 0; i < 3000 / lod; i++) m.vertex(i % 7, t.bulk.pick, 1 / lod); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }; let now = 1e6;
  try {
    draw.part("bulk.js", wide, { game: true, property: "bulk" }); world.module("bulk.js", wide, { game: true }); const all = []; for (let i = 0; i < 8; i++) all.push(world.spawn({ bulk: { pick: i }, at: [1, i, 0, -30] })); step(8); assert.deepEqual(faults, []);
    const full = room.held, sum = () => { const seen = new Set(); let n = 0; for (const f of forms.values()) for (const l of f.levels) if (l?.stock && !seen.has(l.stock)) { seen.add(l.stock); n += l.stock.size; } return n; }; assert.equal(full, sum()); assert.ok(full > 100000);
    const mark = faults.length; assert.equal(hearsShort({ message: "a plain fault" }, now), false); assert.equal(hearsShort({ message: "Out of memory" }, now), true); step(1); assert.ok(desk.detail < held.detail || held.detail === 0.25); assert.equal(faults.length, mark + 1); assert.match(faults.at(-1), /graphics memory ran out/); step(12); assert.equal(room.held, sum()); assert.ok(room.coarser > held.coarser); assert.deepEqual(shown, []); faults.length = mark;
    for (let i = 0; i < 4; i++) { hearsShort({ message: "[Invalid Buffer (unlabeled)] is invalid due to a previous error." }, (now += 11000)); step(8); } assert.deepEqual(shown, ["This device has too little graphics memory for this game: close other pages that draw much."]); assert.equal(desk.ready, false); const sent = frames.length; step(5); assert.equal(frames.length, sent, "it goes on sending broken work"); faults.length = mark;
  } finally { loading.fail = was; desk.ready = true; Object.assign(room, { most: held.most, coarser: held.coarser }); desk.detail = held.detail; Object.assign(shorts, { count: 0, at: -Infinity, isDue: false, remakeAt: 0 }); }
});

test("a camera's scissor is said in pixels of its own picture, each camera keeps its own, and one without width is shut", () => {
  const holes = [], CUT = [0, 0, 0, 0]; let cuts = [[10.5, 20, 100, 50], [0, 0, 0, 0], [600, 300, 999, 999]], mark = faults.length;
  for (let i = 0; i < 3; i++) holes.push(i);
  const things = holes.map((i) => world.spawn({ wide: { n: i }, at: [1, i, 0, 0] })), looks = (thing, view) => { const c = cuts[things.indexOf(thing)]; c.forEach((v, k) => { CUT[k] = v; }); view.scissor = CUT; };
  draw.part("holes.js", { textures: { holed: { size: 1, format: "rgba8unorm" } }, passes: [{ label: "holed", target: "holed", camera: [things, looks], shader: "fn holed(p: Pixel) -> vec4f { return vec4f(p.uv, 0.0, 1.0); }" }] }, { game: true });
  step(8); const t = textures.get("holed"), own = () => frames.at(-1).passes.filter((w) => w[20] === t.id).map((w) => w.slice(11, 15));
  assert.deepEqual(faults.slice(mark), []); assert.deepEqual([t.w, t.h], [desk.wide, desk.high]); assert.deepEqual(own().map(([, , w, h]) => [w, h]).sort((a, b) => a[0] - b[0]), [[desk.wide - 600, desk.high - 300], [101, 50]].sort((a, b) => a[0] - b[0]));
  cuts = cuts.map(() => [0, 0, desk.wide, desk.high]); step(3); const grown = t.w * t.h; assert.ok(grown >= 3 * desk.wide * desk.high && grown <= 6 * desk.wide * desk.high); const { gen } = t; step(20); assert.equal(t.gen, gen, "it is made again in every frame");
  cuts = cuts.map(() => [0, 0, 8, 8]); step(1300); assert.deepEqual([t.w, t.h], [desk.wide, desk.high], "its room is never given back"); assert.deepEqual(faults.slice(mark), []); draw.part("holes.js", {}, { game: true }); step(2);
});

test("a device that runs short has its large pictures pressed, the largest first, each in its place, before the picture may stop", () => refusing(async (site, goes) => {
  const { files } = await import("../device/device.mjs"), { pressTextures } = await import("./textures.mjs"), was = { Worker: globalThis.Worker, ImageDecoder: globalThis.ImageDecoder }, mark = faults.length, sent = [], sides = { "large.png": [1024, 1024], "larger.png": [2048, 1024], "little.png": [64, 64] };
  const png = (path) => { const [w, h] = sides[path] ?? [64, 32], bytes = new Uint8Array(32), v = new DataView(bytes.buffer); bytes.set([0x89, 0x50]); v.setUint32(16, w); v.setUint32(20, h); return bytes; };
  Object.assign(files, { full: async (path) => png(path), bytes: async (path) => png(path), preview: () => null }); globalThis.createImageBitmap = async (from) => { const at = from.arrayBuffer ? new DataView(await from.arrayBuffer()) : null; return { width: at ? at.getUint32(16) : 64, height: at ? at.getUint32(20) : 32, close() {} }; };
  globalThis.ImageDecoder = class {}; globalThis.Worker = class { postMessage({ id, bytes }) { const v = new DataView(bytes.buffer), w = v.getUint32(16), h = v.getUint32(20); sent.push(w * h); setTimeout(() => this.onmessage({ data: { id, w, h, levels: [new Uint8Array(w * h)] } }), 1); } terminate() {} };
  const held = { detail: desk.detail, count: shorts.count, at: shorts.at }, had = desk.features.has("texture-compression-bc"); desk.features.add("texture-compression-bc"); const draw_image = engine.draw_image;
  try {
    draw.part("heavy.js", { textures: { heavyA: { source: "large.png", format: "rgba8unorm" }, heavyB: { source: "larger.png", format: "rgba8unorm" }, heavyC: { source: "little.png", format: "rgba8unorm" }, heavyOut: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "heavy", target: "heavyOut", shader: "fn heavy(p: Pixel) -> vec4f { return textureLoad(heavyA, vec2i(p.px), 0) + textureLoad(heavyB, vec2i(p.px), 0) + textureLoad(heavyC, vec2i(p.px), 0); }" }] }, { game: true });
    await goes(20); const formats = () => ["heavyA", "heavyB", "heavyC"].map((name) => live[1].get(textures.get(name).id).format), ids = () => ["heavyA", "heavyB"].map((name) => textures.get(name).id), before = ids(); assert.deepEqual(faults.slice(mark), []); assert.deepEqual(formats(), Array(3).fill("rgba8unorm")); assert.deepEqual(sent, []);
    let now = 9e6; for (let i = 0; i < 6; i++) hearsShort({ message: "Out of memory" }, (now += 2000)); step(1); assert.equal(desk.ready, true, "it stops before it has tried"); await goes(30);
    assert.deepEqual(sent.slice(0, 2), [2048 * 1024, 1024 * 1024]); assert.deepEqual(formats(), ["bc7-rgba-unorm", "bc7-rgba-unorm", "rgba8unorm"]); assert.deepEqual(ids(), before); assert.equal(pressTextures(), false); assert.deepEqual([textures.get("heavyB").w, textures.get("heavyB").h], [2048, 1024]);
  } finally { faults.length = mark; Object.assign(globalThis, was); if (!had) desk.features.delete("texture-compression-bc"); desk.detail = held.detail; Object.assign(shorts, { count: 0, at: -Infinity, isDue: false, remakeAt: 0 }); engine.draw_image = draw_image; draw.part("heavy.js", {}, { game: true }); step(2); }
}));

test("where pictures are pressed to save memory, one that has a preview still shows it before the full picture comes", async () => {
  const { files } = await import("../device/device.mjs"), { goLean } = await import("./lean.mjs"), was = { ...files }, held = { Worker: globalThis.Worker, ImageDecoder: globalThis.ImageDecoder, createImageBitmap: globalThis.createImageBitmap }, had = desk.features.has("texture-compression-bc"), arrive = [], wait = () => new Promise((done) => setTimeout(done, 5));
  globalThis.ImageDecoder = class {}; globalThis.Worker = class {}; desk.features.add("texture-compression-bc"); globalThis.createImageBitmap = async (from, how) => ({ width: how?.resizeWidth ?? 512, height: how?.resizeHeight ?? 256, close() {} });
  Object.assign(files, { url: (path) => path, preview: () => ({ path: "media/shown.small", wide: 512, high: 256 }), bytes: async () => new Uint8Array(4), full: () => new Promise((done) => arrive.push(() => done(new Uint8Array(9)))), nears() {} });
  try {
    assert.equal(goLean(), true);
    draw.part("leanly.js", { textures: { leanOne: { source: "leanly.png", format: "rgba8unorm" } }, passes: [{ label: "leanly", shader: "leanly", target: "surface" }], shader: "fn leanly(p: Pixel) -> vec4f { return leanOne(p.uv); }" }, { game: true });
    for (let i = 0; i < 6; i++) { step(1); await wait(); }
    assert.equal(textures.get("leanOne").w, 512); assert.equal(textures.get("leanOne").isFull, false);
    for (const comes of arrive) comes(); for (let i = 0; i < 4; i++) { step(1); await wait(); }
    assert.equal(textures.get("leanOne").isFull, true); assert.deepEqual(faults, []);
  } finally { Object.assign(files, was); Object.assign(globalThis, held); if (!had) desk.features.delete("texture-compression-bc"); draw.part("leanly.js", {}, { game: true }); step(2); }
});

test("a table is laid again only when a row of it changed", () => {
  let many = 3, asked = 0; const { draw_table } = engine, laid = []; engine.draw_table = (id, rows) => { laid.push(id); draw_table(id, rows); };
  draw.part("counted.js", { schema: "bool", vertexCount: 6, instances: () => { asked++; return many; }, shader: "fn vertex(v: VertexInput, k: Thing) -> VertexOutput { var c: VertexOutput; c.at = toWorld(vec3f(f32(v.index)), k); return c; }\nfn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  step(12); assert.deepEqual(faults, []); laid.length = asked = 0; step(5); assert.ok(asked >= 5); assert.equal(laid.length, 0); many = 4; step(1); assert.ok(laid.length > 0); laid.length = 0; step(3); assert.equal(laid.length, 0); engine.draw_table = draw_table;
});

test("a mesh that reads another thing is looked at again only when that one changed", () => {
  const mark = faults.length, made = []; draw.part("bulk.js", { schema: { pick: "f32" }, mesh(m, lod, thing) { made.push(thing.tree?.by?.wide?.n ?? -1); m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, 1, thing.tree?.by?.wide?.n ?? 0); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  const read = [4, 5].map((n) => world.spawn({ wide: { n }, at: [1, n, 0, 0] })), things = read.map((by, i) => world.spawn({ bulk: { pick: i }, tree: { tall: 1, by }, at: [1, i, 9, 0] })); step(12); assert.deepEqual(made.filter((n) => n > 0).sort(), [4, 5]);
  const p = parts.get("bulk.js"), { track } = p, { find } = track; let finds = 0; track.find = (...all) => { finds++; return find.apply(track, all); }; made.length = 0; step(4); assert.equal(finds, 0);
  read[1].wide.n = 7; step(3); assert.deepEqual(made, [7]); assert.ok(finds > 0 && finds <= 3, finds + " looks"); finds = 0; read[0].wide.n = 4; step(3); assert.deepEqual(made, [7]);
  things[0].tree.by = read[1]; step(3); assert.deepEqual(made, [7]); const [a, b] = things.map((t) => p.rows.get(memory.rowOf(+t))); assert.equal(a, b); read[1].wide.n = 8; step(3); assert.deepEqual(made, [7, 8]);
  assert.deepEqual(faults.slice(mark), []); for (const t of [...things, ...read]) world.destroy(t); step(3); assert.equal(p.readers.of.size, 0); draw.part("bulk.js", {}, { game: true }); step(2);
});

test("ground chunks tile the land once, are laid again only when the cut changes, and a chunk made again keeps its place", () => {
  const mark = faults.length, laid = [], made = [], { draw_part_lay } = engine; let salt = 0; engine.draw_part_lay = (id, rows) => laid.push(rows);
  draw.part("soil.js", { chunkSize: 32, mesh(m, lod, chunk) { made.push(chunk.size); if (chunk.y !== 0) return; for (const [x, z] of [[0, 0], [1, 0], [0, 1]]) m.vertex(x * chunk.size, salt, z * chunk.size); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  step(400); assert.deepEqual(faults.slice(mark), []); const p = parts.get("soil.js"), rows = laid.at(-1), flat = [...p.chunks.all].filter((c) => c.f && c.seen === p.chunks.turn).map((c) => c.of); assert.equal(rows.length / 6, flat.length); assert.ok(flat.length > 50); assert.equal(p.chunks.owed, 0);
  for (const a of flat) for (const b of flat) if (a !== b) assert.ok(a.x >= b.x + b.size || b.x >= a.x + a.size || a.z >= b.z + b.size || b.z >= a.z + a.size, "two chunks lie on each other");
  const { turn } = p.chunks; laid.length = made.length = 0; step(20); assert.deepEqual([laid.length, made.length, p.chunks.turn], [0, 0, turn]);
  const one = [...p.chunks.all].find((c) => c.f && c.seen === turn); one.stale = p.chunks.news = true; step(6); assert.equal(made.length, 1); assert.equal(laid.length, 0); assert.equal(p.chunks.turn, turn + 1);
  engine.draw_part_lay = draw_part_lay; draw.part("soil.js", {}, { game: true }); step(2); assert.deepEqual(faults.slice(mark), []);
});

test("a number that is no thing leaves no trace in what a mesh read", () => {
  const mark = faults.length; let made = 0; draw.part("bulk.js", { schema: { pick: "f32" }, mesh(m, lod, thing) { made++; let sum = thing.bulk.pick; for (let i = 0; i < 40; i++) if ((i + made / 7).length !== undefined || (3 * i).i) sum++; m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, sum, 0); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  const things = [3, 3, 4, 3].map((pick, i) => world.spawn({ bulk: { pick }, at: [1, i, 9, 0] })); step(20); const { track } = parts.get("bulk.js"); assert.deepEqual(faults.slice(mark), []); const first = made; assert.equal(first, new Set(parts.get("bulk.js").rows.values()).size); assert.equal(track.isLoose, false); assert.equal(track.isForeign, false);
  things[1].bulk.pick = 4; step(4); assert.equal(made, first); for (const t of things) world.destroy(t); step(3); draw.part("bulk.js", {}, { game: true }); step(2);
});
test("a pass reads its buffer as a uniform and writes it under the _next_ name, and a uniform no file feeds reads as zeros", () => {
  const exports = { buffers: { eyed_rows: new Float32Array(4) }, passes: [{ label: "settles", target: "eyed_rows", shader: "settles", count: 1 }], shader: "var<uniform> eyed_rows: vec4f;\nvar<uniform> unfed_rows: array<vec4f, 8>;\nvar<storage, read_write> eyed_rows_next_: array<vec4f>;\nfn settles(i: u32) { eyed_rows_next_[0] = eyed_rows + unfed_rows[1]; }" };
  draw.part("next.js", exports, { game: true }); step(4);
  assert.deepEqual(faults, []); assert.ok(buffers.get("unfed_rows").id && buffers.get("eyed_rows").previous);
});
test("a texture entry is layered when a shader reads it as an array", () => {
  assert.deepEqual([{ source: ["a.png", "b.png"] }, { source: "a.png", cell: 16 }, { dimension: "2d-array" }, { source: "a.png" }, "a.png", ["a.png"], { source: ["a"], dimension: "3d" }, undefined].map(gpu.layered), [true, true, true, false, false, true, false, false]);
});
test("a uniform no file feeds stays bound for every part that reads it, also once its program is kept", () => {
  const shader = "var<uniform> unfed_drawn: array<vec4f, 8>;\nfn dotted(i: u32) { let seen = unfed_drawn[0]; }";
  draw.part("unfed-a.js", { passes: [{ label: "dots", shader: "dotted", count: 3 }], shader }, { game: true }); step(4);
  draw.part("unfed-b.js", { textures: { unfed_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "tints", target: "unfed_out", shader: "tints" }], shader: "var<uniform> unfed_drawn: array<vec4f, 8>;\nfn tints(p: Pixel) -> vec4f { return unfed_drawn[1]; }" }, { game: true }); step(4);
  assert.deepEqual(faults, []); assert.ok(buffers.get("unfed_drawn").id);
});
test("a texture may be written in the turn its file arrives, before any frame has laid it", () => {
  const source = new Uint32Array(16);
  draw.part("late-source.js", { textures: { lateRows: { format: "rgba32uint", size: [2, 2], source } } }, { game: true });
  gpu.writeTexture(source);
  assert.throws(() => gpu.writeTexture(new Uint32Array(4)), /in no file's textures/); step(2); assert.deepEqual(faults, []);
});
test("a surface another file names is known to a shader that says its name", () => {
  draw.part("skins-of.js", { surfaces: { slabOfAnother: "slab.pbr.json" } }, { game: true });
  draw.part("wears.js", { textures: { wears_out: { size: [4, 4], format: "rgba8unorm" } }, passes: [{ label: "wears", target: "wears_out", shader: "fn wears(p: Pixel) -> vec4f { return textureSampleLevel(surfaces_color, repeatSampler, p.uv, slabOfAnother, 0.0); }" }] }, { game: true });
  step(4); assert.deepEqual(faults, []); draw.part("wears.js", {}, { game: true }); draw.part("skins-of.js", {}, { game: true }); step(2);
});
test("writing a texture's size array asks for it to be measured again", () => {
  const size = [2, 2];
  draw.part("grows.js", { textures: { grows: { format: "rgba8unorm", size } } }, { game: true });
  step(2); size[0] = 4; gpu.writeTexture(size); step(2); assert.equal(textures.get("grows").w === 4 || textures.get("grows").id === 0, true); assert.deepEqual(faults, []); draw.part("grows.js", {}, { game: true }); step(2);
});
test("texels written into a texture that no pass has read yet are kept", () => {
  const source = new Uint8Array(16), sent = [];
  draw.part("early-sheet.js", { textures: { earlySheet: { format: "rgba8unorm", size: [2, 2], source } } }, { game: true });
  const real = desk.engine.draw_write_texture; desk.engine.draw_write_texture = (...given) => { sent.push([...given[5]]); return real?.(...given); };
  try { gpu.writeTexture(source, [1, 0], [1, 1], new Uint8Array([7, 7, 7, 7])); } finally { desk.engine.draw_write_texture = real; }
  assert.deepEqual(sent.at(-1), [7, 7, 7, 7]);
});
test("a buffer read with something to do on arrival does it, and says it was taken", async () => {
  const rows = new Float32Array(4); draw.part("read-back.js", { buffers: { readBackRows: rows } }, { game: true }); step(1);
  const real = desk.engine.draw_read_buffer;
  desk.engine.draw_read_buffer = (id, start, size, done) => { done(new Uint8Array(new Float32Array([1, 2, 3, 4]).buffer, 0, size)); return true; };
  try {
    const heard = [];
    assert.equal(gpu.readBuffer(rows, 0, 4, false, (array) => heard.push(array[3])), true);
    assert.equal(gpu.readBuffer(rows, 0, 4, false, true), true);
    await gpu.readBuffer(rows); assert.deepEqual(heard, [4]);
  } finally { desk.engine.draw_read_buffer = real; }
});
test("a part that says it casts no shadow says it of itself and not of every other part", () => {
  draw.part("own-cast.js", { shader: "fn fragment() -> vec4f { return vec4f(1.0); }\nfn castShadow() -> bool { return false; }" }, { game: true });
  assert.equal(desk.registry.world.table().get("castShadow")?.file.path === "own-cast.js", false);
});

test("a solid part whose program is still being built is drawn plain after a moment", async () => {
  const was = engine.draw_program_state; engine.draw_program_state = (id) => (/pondering = 1\.0/.test(live[2].get(id).wgsl) && !/slope_/.test(live[2].get(id).wgsl) ? 0 : was(id));
  try {
    draw.part("slow.js", { schema: { n: "f32" }, shader: "fn vertex(v: VertexInput, k: Thing) -> VertexOutput { var c: VertexOutput; c.at = toWorld(v.at, k); return c; }\nfn fragment(c: VertexOutput) -> vec4f { let pondering = 1.0; return vec4f(pondering); }", mesh(m) { m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, 1, 0); } }, { game: true });
    world.spawn({ slow: { n: 1 }, at: [1, 0, 0, 0] });
    const plain = () => [...units].filter((u) => u.part?.path === "slow.js" && u.now?.isStandIn);
    step(3); assert.equal(plain().length, 0);
    await new Promise((done) => setTimeout(done, 600)); step(3);
    assert.ok(plain().length > 0); assert.ok(plain().every((u) => u.isReady));
  } finally { engine.draw_program_state = was; step(3); }
});

test("a see-through part whose program is still being built is never drawn plain", async () => {
  const was = engine.draw_program_state; engine.draw_program_state = (id) => (/brooding = 1\.0/.test(live[2].get(id).wgsl) && !/slope_/.test(live[2].get(id).wgsl) ? 0 : was(id));
  const added = { color: { srcFactor: "src-alpha", dstFactor: "one" }, alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha" } };
  try {
    for (const [path, blend] of [["mist.js", true], ["glow.js", added]]) {
      const name = path.slice(0, -3);
      draw.part(path, { schema: { [name + "_n"]: "f32" }, pipeline: { blend, depthWriteEnabled: false }, shader: "fn vertex(v: VertexInput, k: Thing) -> VertexOutput { var c: VertexOutput; c.at = toWorld(v.at, k); return c; }\nfn fragment(c: VertexOutput) -> vec4f { let brooding = 1.0; return vec4f(brooding, 0.0, 0.0, 0.2); }", mesh(m) { m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, 1, 0); } }, { game: true });
      world.spawn({ [name]: { [name + "_n"]: 1 }, at: [1, 0, 0, 0] });
    }
    step(3); await new Promise((done) => setTimeout(done, 600)); step(3);
    const own = [...units].filter((u) => u.part?.path === "mist.js" || u.part?.path === "glow.js");
    assert.ok(own.length > 0); assert.deepEqual(own.filter((u) => u.now?.isStandIn), []);
  } finally { engine.draw_program_state = was; step(3); }
});

test("a change of the chosen passes keeps the old ones drawn until the new ones are built", () => {
  const was = engine.draw_program_state, bench = desk.benchmark; let isSlowToBuild = true;
  engine.draw_program_state = (id) => (isSlowToBuild && /coarsely/.test(live[2].get(id).wgsl) ? 0 : was(id));
  try {
    const target = { format: "rgba8unorm", size: [8, 8] };
    draw.part("choice.js", { textures: { fineOut: target, coarseOut: target }, passes: [{ label: "fine", shader: "finely", target: "fineOut", slower: 0.5 }, { label: "coarse", shader: "coarsely", target: "coarseOut", quicker: 0.5 }], shader: "fn finely(p: Pixel) -> vec4f { return vec4f(p.uv, 0.0, 1.0); }\nfn coarsely(p: Pixel) -> vec4f { return vec4f(p.uv, 1.0, 1.0); }" }, { game: true });
    const into = () => frames.at(-1).passes.map((w) => (w[19] ? w[20] : 0)), drawsFine = () => textures.get("fineOut").id > 0 && into().includes(textures.get("fineOut").id), drawsCoarse = () => textures.get("coarseOut").id > 0 && into().includes(textures.get("coarseOut").id);
    desk.benchmark = 1; step(4); assert.ok(drawsFine()); assert.ok(!drawsCoarse());
    desk.benchmark = 0; step(4); assert.ok(drawsFine()); assert.ok(!drawsCoarse());
    isSlowToBuild = false; step(4); assert.ok(drawsCoarse()); assert.ok(!drawsFine());
    assert.deepEqual(faults, []);
  } finally { engine.draw_program_state = was; desk.benchmark = bench; step(3); }
});

test("a change of passes is given up when one of its programs is stuck, and nothing is left building", () => {
  const was = engine.draw_program_state, bench = desk.benchmark, now = performance.now.bind(performance); let later = 0;
  performance.now = () => now() + later;
  engine.draw_program_state = (id) => (/endlessly/.test(live[2].get(id).wgsl) ? 0 : was(id));
  try {
    const target = { format: "rgba8unorm", size: [8, 8] };
    draw.part("stuck.js", { textures: { keptOut: target, hungOut: target }, passes: [{ label: "kept", shader: "keeping", target: "keptOut", slower: 0.5 }, { label: "hung", shader: "endlessly", target: "hungOut", quicker: 0.5 }], shader: "fn keeping(p: Pixel) -> vec4f { return vec4f(p.uv, 0.0, 1.0); }\nfn endlessly(p: Pixel) -> vec4f { return vec4f(p.uv, 1.0, 1.0); }" }, { game: true });
    const into = () => frames.at(-1).passes.map((w) => (w[19] ? w[20] : 0)), drawsInto = (name) => textures.get(name).id > 0 && into().includes(textures.get(name).id);
    desk.benchmark = 1; step(4); desk.benchmark = 0; step(4);
    assert.ok(drawsInto("keptOut")); assert.ok(globalThis.__spawnDrawing().building > 0);
    later = 31000; step(4);
    assert.ok(drawsInto("keptOut")); assert.ok(!drawsInto("hungOut")); assert.equal(globalThis.__spawnDrawing().building, 0);
    assert.deepEqual(faults, []);
  } finally { performance.now = now; engine.draw_program_state = was; desk.benchmark = bench; step(3); }
});

test("a backdrop leaves nothing in a depth pass, so what rests there stays kept", () => {
  const cubes = desk.registry.passes.find((p) => p.label === "still").pass.camera[0];
  draw.part("firmament.js", { vertexCount: 3, pipeline: { depthWriteEnabled: false, depthCompare: "always" }, shader: "struct VertexOutput { @builtin(position) to: vec4f }\nfn vertex(v: VertexInput, k: Thing) -> VertexOutput { return VertexOutput(vec4f(0.0, 0.0, 1.0, 1.0)); }\nfn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  draw.part("dusk.js", { textures: { duskDepth: { format: "depth32float", size: [64, 64] } }, passes: [{ label: "dusk", shader: "casts", target: "duskDepth", camera: [cubes, (thing, view) => { view.at.y += 9; view.rotation.x = -90; view.size.x = view.size.y = 8; view.size.z = 20; view.fov = 0; }], moving: false }] }, { game: true });
  step(8); assert.deepEqual(faults, []);
  const kept = frameNow.kept; step(1);
  assert.equal(frameNow.kept, kept); assert.ok(kept >= 1);
  const its = globalThis.__spawnDrawing(); assert.equal(its.building, 0);
});

test("a mesh is offered to the engine for welding unless its part reads the corner number", () => {
  const asked = [], was = engine.draw_weld, strip = (m) => { for (let i = 0; i < 6; i++) m.vertex(i % 3, 0, 1.25); };
  engine.draw_weld = (id, bytes, stride) => (asked.push(bytes.length / stride), 24);
  draw.part("evened.js", { schema: "bool", mesh: strip, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  world.spawn({ evened: true, at: [1, 0, 0, 0] }); const see = engine.draw_see; engine.draw_see = (view, ids) => (ids.length > 0 ? 1 : 0); step(8);
  assert.deepEqual(faults.filter((f) => String(f).includes("evened")), []); assert.deepEqual(asked, [6]);
  draw.part("numbered.js", { schema: "bool", mesh: strip, shader: "fn vertex(v: VertexInput, k: Thing) -> VertexOutput { var c: VertexOutput; c.at = toWorld(v.at + vec3f(0.0, 0.0, f32(v.vertexIndex)), k); return c; }\nfn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }, { game: true });
  world.spawn({ numbered: true, at: [1, 0, 0, 0] }); step(8);
  assert.deepEqual(asked, [6]);
  engine.draw_weld = was; engine.draw_see = see;
});

test("a lower render resolution draws the surface smaller and leaves the display whole", async () => {
  const { setOwn } = await import("../device/me.mjs");
  const size = (name) => { const t = textures.get(name); return t && [t.w, t.h]; };
  step(2); const whole = size("the display");
  setOwn({ renderScale: 0.5 }); step(2);
  assert.deepEqual(size("the display"), whole); assert.deepEqual(size("the surface"), whole.map((v) => Math.round(v / 2)));
  setOwn({ renderScale: 1 }); step(2); assert.deepEqual(faults.filter((f) => String(f).includes("surface")), []);
});

test("a file's detailRange bounds the detail its counts, turns, tables, pictures and instances are asked with, and a file without one gets the device's", () => {
  const was = desk.detail, asked = new Map(), say = (name) => (d) => { asked.set(name, d); return 1; };
  desk.detail = 0.25;
  for (const [x, range] of [["k", [1, 1]], ["c", undefined]]) draw.part(x + "ranged.js", { detailRange: range, buffers: { [x + "rows"]: (d) => { asked.set(x + " buffers", d); return 64; } }, textures: { [x + "pic"]: { format: "rgba8unorm", size: (d) => { asked.set(x + " size", d); return [4, 4]; } } }, passes: [{ shader: "turns" + x, times: say(x + " times"), count: say(x + " count") }, { shader: "draws" + x, target: x + "pic" }], shader: "var<storage, read_write> " + x + "rows: array<vec4f>;\nfn turns" + x + "(i: u32) { " + x + "rows[i].x += 1.0; }\nfn draws" + x + "(p: Pixel) -> vec4f { return vec4f(1.0); }" }, { game: true });
  draw.part("kept-many.js", { schema: "bool", detailRange: [1, 1], mesh: cube.mesh, instances: say("instances"), shader: cube.shader }, { game: true });
  step(4);
  for (const name of ["times", "count", "size", "buffers"]) { assert.equal(asked.get("k " + name), 1, name); assert.equal(asked.get("c " + name), 0.25, name); }
  assert.equal(asked.get("instances"), 1); desk.detail = was; assert.deepEqual(faults, []);
});

test("a slow mesh is built away only after its coarse level matched byte for byte, keeps its old mesh meanwhile, and comes back to the page on any difference", async () => {
  const mark = faults.length, here = [], there = [], imported = [], lie = { salt: 0 }, was = { ...mesher }, coarser = room.coarser; room.coarser = 0;
  const shape = (log, salt) => (m, lod, t) => { const cut = t.wear?.cut ?? 0; if (m.same([], "away" + cut + "at" + lod)) return; log.push(lod); for (let i = 0; i < 96; i++) m.vertex(i % 3, cut + salt(), 0.1 * lod); };
  const stands = (log) => (m) => { log.push("stands"); m.instance("cube.js", 0, 0, 0); };
  const pages = { "deep/wear.js": shape(here, () => 0), "bulk.js": shape(here, () => 0) }, away = { "deep/wear.js": shape(there, () => lie.salt), "bulk.js": shape(there, () => 1) };
  const pump = async () => { for (let i = 0; i < 40 || (offload.waiting > 0 && i < 4000); i++) { await new Promise((done) => setImmediate(done)); step(1); } };
  mesher.urlOf = (file) => file; mesher.load = async (file) => ({ mesh: pages[file] });
  assert.equal(isHired(), false, "a build that records anything outside its bytes would be lost away from the page, so no mesh goes there unasked"); mesher.isOn = true; mesher.hire = () => { const worker = { terminate() {} }, hear = hands((said) => setImmediate(() => worker.onmessage({ data: structuredClone(said) })), async (file) => { imported.push(file); return { mesh: away[file] }; }); worker.postMessage = (data) => { const copy = structuredClone(data); setImmediate(() => hear(copy)); }; return worker; };
  const say = (file, prop) => { const exports = { schema: { cut: "f32", far: "f32" }, lods: [0.002, 0.001], mesh: pages[file], shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" }; draw.part(file, exports, { property: prop, game: !file.startsWith("deep/") }); };
  const bytesOfFine = (p, t) => p.rows.get(world.rowOf(t)).levels[0].stock.bytes;
  try {
    assert.ok(was.urlOf("avatar/art.js").endsWith("/game/world/avatar/art.js"));
    say("deep/wear.js", "wear"); const p = parts.get("lib/deep/wear.js"), thing = world.spawn({ wear: { cut: 1, far: 0 }, at: [1, 0, 0, 4] }); await pump();
    assert.equal(p.off.state, "trusted", String(offload.refused.get("lib/deep/wear.js"))); assert.deepEqual(here.filter((lod) => lod === 1), [], "the page built the finest level"); assert.ok(there.includes(1));
    assert.ok(imported.includes("cube.js"), "the worker did not load what the page has registered");
    const old = p.rows.get(world.rowOf(thing)); assert.ok(old.levels[0].count > 0); here.length = 0; thing.wear.cut = 2; step(1); assert.equal(p.rows.get(world.rowOf(thing)), old, "the thing lost its mesh while waiting"); await pump();
    const next = p.rows.get(world.rowOf(thing)); assert.notEqual(next, old); assert.equal(new Float32Array(bytesOfFine(p, thing).buffer.slice(0))[1], 2); assert.deepEqual(here, []);
    lie.salt = 5; offload.every = 0; await pump(); offload.every = 1200; await pump();
    assert.equal(p.off.state, "refused"); assert.equal(new Float32Array(bytesOfFine(p, thing).buffer.slice(0))[1], 2, "a mesh made away stayed after a difference was seen");
    say("bulk.js", "bulk"); pages["bulk.js"] = parts.get("bulk.js").fn; const q = parts.get("bulk.js"), other = world.spawn({ bulk: { pick: 1 }, wear: { cut: 3, far: 0 }, at: [1, 2, 0, 4] }); await pump();
    assert.equal(q.off.state, "refused"); assert.match(offload.refused.get("bulk.js"), /other bytes/); assert.equal(new Float32Array(bytesOfFine(q, other).buffer.slice(0))[1], 3);
    assert.deepEqual(faults.slice(mark), []); assert.equal(offload.waiting, 0); world.destroy(thing); world.destroy(other); step(3);
    forgets(); say("deep/wear.js", "wear"); away["deep/wear.js?again"] = stands(there); pages["deep/wear.js?again"] = pages["deep/wear.js"]; mesher.urlOf = (file) => file + "?again"; const r = parts.get("lib/deep/wear.js"), third = world.spawn({ wear: { cut: 4, far: 0 }, at: [1, 0, 0, 4] }); await pump();
    assert.equal(r.off.state, "refused"); assert.match(offload.refused.get("lib/deep/wear.js"), /stands other meshes/); assert.ok(bytesOfFine(r, third).length > 0); world.destroy(third); step(3);
  } finally { Object.assign(mesher, was); room.coarser = coarser; forgets(); offload.every = 1200; draw.part("deep/wear.js", {}, {}); draw.part("bulk.js", {}, { game: true }); step(2); }
});

test("the bytes a vertex format leaves between and after its attributes are zero, whatever the buffer held before", () => {
  const shape = shapeOf({ normal: "float16x2", tint: "unorm8x2", lean: "float16" }, { at: "float32x3", seed: "uint16" });
  const dirty = new Bytes(256); dirty.u8.fill(171);
  shape.make(dirty)(1, 2, 3, 0, 0, 0, 0, 0);
  assert.deepEqual([shape.layout.stride, ...dirty.taken().slice(12)], [24, ...new Array(12).fill(0)]);
  dirty.u8.fill(171); shape.copies(dirty, 0, []);
  const { copy } = shape;
  assert.deepEqual([...dirty.u8.slice(copy.at.seed + 2, copy.stride)], [0, 0]);
});
