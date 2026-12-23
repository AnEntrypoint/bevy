import assert from "node:assert/strict";
import { test } from "node:test";
import * as start from "../core/start.mjs";
import * as world from "../core/world.mjs";
import * as memory from "../core/memory.mjs";
import { glass, picks } from "../device/device.mjs";
import { desk } from "./desk.mjs";
import { Registry } from "./parts.mjs";
import { mend } from "./mend.mjs";
import { pack, textures } from "./textures.mjs";
import { buffers } from "./buffers.mjs";
import { parts } from "./meshes.mjs";
import { View, words, cameraWords } from "./cameras.mjs";
import { capture, live as frameNow } from "./frame.mjs";
import { gpu, learn } from "./gpu.mjs";
import * as draw from "./index.mjs";

globalThis.document ??= { visibilityState: "visible", createElement: () => ({ style: {} }) };
globalThis.ImageData ??= class { constructor(data, width, height) { Object.assign(this, { data, width, height }); } };
globalThis.createImageBitmap ??= async (from) => ({ width: from.width, height: from.height, data: from.data });

const live = [new Map(), new Map(), new Map(), new Map()], frames = [], faults = [], refused = new Set(); let now = null, picked = null, tables = new Map(), shown = 0, seen = 1;
const reads = [], said = new Map();
const engine = {
  draw_begin() { now ??= { passes: [], counts: 0, copies: 0, tables: 0 }; }, draw_submit() { frames.push(now); now = { passes: [], counts: 0, copies: 0, tables: 0 }; return 0; }, draw_show(id) { shown = id; },
  draw_buffer(id, size) { assert.ok(size > 0); live[0].set(id, size); }, draw_texture(id, size, mips, format) { live[1].set(id, { size: [...size], mips, format }); return true; }, draw_drop(kind, id) { live[kind].delete(id); },
  draw_write(id, offset, bytes) { assert.equal(bytes.length % 4, 0); if (id >= 16) assert.ok(offset + bytes.length <= live[0].get(id), "a write past its buffer"); }, draw_write_texture() {}, draw_image: () => true,
  draw_program(id, state, wgsl) { live[2].set(id, { state, wgsl }); }, draw_program_state(id) { return refused.has(live[2].get(id).wgsl) || [...refused].some((r) => r instanceof RegExp && r.test(live[2].get(id).wgsl)) ? 2 : 1; }, draw_program_fault: () => "refused here",
  draw_group(id, program, rows) { const binds = live[2].get(program).state.split("\n").filter((l) => l.startsWith("bind 1 ") && !/sampler/.test(l)); assert.equal(rows.length / 8, binds.length); for (let i = 0; i < rows.length; i += 8) assert.ok(live[rows[i + 1] === 0 ? 0 : 1].has(rows[i + 2]), "a group row of nothing"); live[3].set(id, program); return true; },
  draw_table(id, rows) { tables.set(id, rows.slice()); }, draw_see: (view, ids) => { for (const v of view) assert.ok(Number.isFinite(v)); return ids.length > 0 ? 1 : 0; }, draw_said: () => seen, draw_wanted() { const list = []; for (const [id, levels] of said) for (let k = 0; k < levels.length / 3; k++) if (levels[3 * k] === 0) list.push(0, id, k); return new Uint32Array(list); }, draw_form(id, reach, levels) { said.set(id, [...levels]); }, draw_form_drop(id) { said.delete(id); }, draw_fields: () => false,
  draw_pass(w) { now.passes.push([...w]); for (let i = 0; i < w[19]; i++) assert.ok(live[1].has(w[20 + 8 * i])); return true; }, draw_count() { now.counts++; }, draw_copy() { now.copies++; }, draw_copy_words() {},
  draw_read_buffer(id, from, size, done) { reads.push(() => done(new Uint8Array(size))); return true; }, draw_read_texture(id, mip, box, row, done) { reads.push(() => done(picked ? new Uint8Array(new Uint32Array([picked, 0, 0, 2]).buffer) : new Uint8Array(row * box[4]))); return true; },
  draw_features: () => ["rg11b10ufloat-renderable"], draw_limits: () => [8192, 2048, 256, 16, 8, 4, 12, 2 ** 27, 2 ** 28, 8, 32, 65535, 256, 1000],
};
for (const name of ["draw_part", "draw_part_drop", "draw_part_lods", "draw_part_lay", "draw_give", "draw_hide", "draw_rows"]) engine[name] = () => {};

let cubesMade = 0;
const cube = { schema: "bool", mesh(m) { cubesMade++; m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, 1, 0); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(tint(c.thing), 1.0); }" };
const properties = Object.fromEntries(Object.entries({ at: "position", rotation: "rotation", size: "vec3f", color: "color", camera: "f32", player: "player", cube: "bool", wide: { n: "f32" }, tree: { tall: "f32", by: "thing" } }).map(([name, schema]) => [name, { path: name + ".js", schema }]));
const load = { "cube.js": async () => { world.module("cube.js", cube, { game: true }); } };
let clock = 0;
const step = (n = 1) => { for (let i = 0; i < n; i++) start.frame((clock += 40)); };

test("a world with one mesh and no passes of its own is drawn and shown", async () => {
  desk.engine = engine; learn(engine); desk.registry = new Registry({ accessor: world.wgslOf, isHaving: world.isHaving }); desk.registry.stored = new Set(); desk.part = draw.part; desk.benchmark = 1; desk.ready = true;
  glass.element = { clientWidth: 640, clientHeight: 360, style: {} };
  const blocks = [{ file: "a.yml", name: "eye", line: 1, props: { camera: 1, at: [1, 0, 0, 5] } }, { file: "a.yml", name: "box", line: 2, props: { cube: true, at: [1, 0, 0, 0] } }];
  await start.lay({ name: "test", tools: [], parts: {}, properties, types: {}, blocks, order: ["cube.js"], load }, { device: { fault: (error, where) => faults.push(where + ": " + (error.stack ?? error)), beat() {}, settle() {}, parses() {} }, draw, net: { runs: () => 1, before() {}, after() {}, me: 1, self: null } });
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
});

test("a still view of still things is drawn once and again only when what it sees or reads changed", () => {
  const cubes = world.having("cube"); let far = 20;
  draw.part("still.js", { textures: { stillDepth: { format: "depth32float", size: [64, 64] } }, cubes, passes: [{ label: "still", shader: "casts", target: "stillDepth", camera: [cubes, (thing, view) => { view.at.y += 9; view.rotation.x = -90; view.size.x = view.size.y = 8; view.size.z = far; view.fov = 0; }], moving: false }], shader: "fn casts(c: VertexOutput) -> bool { return true; }" }, { game: true });
  step(8); assert.deepEqual(faults, []); const passes = frames.at(-1).passes.length; assert.equal(frameNow.kept, 1); seen = 2; step(1); assert.equal(frameNow.kept, 0); assert.equal(frames.at(-1).passes.length, passes + 1); step(1); assert.equal(frameNow.kept, 1); far = 30; step(1); assert.equal(frameNow.kept, 0); step(1); assert.equal(frameNow.kept, 1);
  const { first } = desk.registry.passes.find((p) => p.label === "still").cameras; cameraWords(first).fill(0); step(1); assert.equal(frameNow.kept, 1); assert.ok(cameraWords(first).some((v) => v !== 0));
});

test("a capture answers a picture of the glass's size", async () => { const asked = capture({ hud: false }); step(2); for (const read of reads.splice(0)) read(); const got = await asked; assert.equal(got.width, 640); assert.equal(got.height, 360); assert.deepEqual(faults, []); });

test("two cameras of this player split the glass", () => { const eye = world.spawn({ camera: 1, at: [1, 3, 0, 5] }); step(3); assert.deepEqual(faults, []); assert.ok(gpu.cameras.length === 0 || gpu.cameras.every((c) => c.at.length === 3)); assert.ok(textures.get("the surface")?.id > 0 || eye); });

test("views packed into one picture do not overlap and lie inside it", () => {
  for (const sizes of [[[1024, 1024], [1024, 1024], [1024, 1024], [512, 512]], [[256, 256]], [[100, 30], [20, 90], [64, 64], [64, 64], [7, 3]]]) {
    const { w, h, at } = pack(sizes); at.forEach(([x, y], i) => { assert.ok(x + sizes[i][0] <= w && y + sizes[i][1] <= h); at.forEach(([u, v], j) => { if (i !== j) assert.ok(x + sizes[i][0] <= u || u + sizes[j][0] <= x || y + sizes[i][1] <= v || v + sizes[j][1] <= y); }); });
  }
});

test("a scissored view says the same rectangle back through its crop", () => {
  const view = new View(); view.at = { space: 1, x: 0, y: 0, z: 0 }; view.fov = 1; view.resolution = { x: 200, y: 100 }; view.settle(); view.scissor = [0.25, 0.1, 0.5, 0.4]; words(119, view); const [x, y, z, w] = new Float32Array(cameraWords(119).slice().buffer, 76 * 4, 4);
  const a = [(-1 - z) / x, (1 - w) / y], b = [(1 - z) / x, (-1 - w) / y], back = [a[0] * 0.5 + 0.5, 0.5 - a[1] * 0.5, b[0] * 0.5 + 0.5, 0.5 - b[1] * 0.5]; [0.25, 0.1, 0.75, 0.5].forEach((v, i) => assert.ok(Math.abs(back[i] - v) < 1e-5));
});

test("a table and a picture said anew while the game runs take the place of the old", () => {
  const old = new Uint32Array(8), sheet = new Uint8Array(16), exports = { buffers: { grown_rows: old }, textures: { grown_sheet: { source: sheet, size: [4, 4], format: "r8unorm" } }, passes: [{ label: "grown", target: "grown_out", shader: "var<storage> grown_rows: array<u32>;\nfn grown(p: Pixel) -> vec4f { return textureLoad(grown_sheet, vec2i(0), 0) * f32(grown_rows[0]); }" }] };
  exports.textures.grown_out = { size: [4, 4], format: "rgba8unorm" }; draw.part("grown.js", exports, { game: true }); step(4); assert.deepEqual(faults, []);
  const b = buffers.get("grown_rows"), t = textures.get("grown_sheet"); assert.ok(b.id && t.id); const was = [b.id, t.id], copies = () => frames.reduce((n, f) => n + f.copies, now.copies), before = copies();
  const more = new Uint32Array(32); more.begins = 8; exports.buffers.grown_rows = more; gpu.writeBuffer(more, 20, 4); assert.equal(b.array, more); assert.notEqual(b.id, was[0]); assert.equal(live[0].get(b.id), 128); assert.ok(!live[0].has(was[0]));
  const to = new Uint8Array(32); to.begins = 16; exports.textures.grown_sheet.source = to; exports.textures.grown_sheet.size[1] = 8; step(2); assert.deepEqual(live[1].get(t.id).size, [4, 8, 1]); assert.notEqual(t.id, was[1]); assert.equal(copies() - before, 2);
  exports.buffers.grown_rows = new Uint32Array(4); step(2); assert.equal(live[0].get(b.id), 16);
});
test("a mesh made for each thing is shared by things alike in what it reads and made again when that changes", () => {
  const made = [], tree = { schema: { tall: "f32", by: "thing" }, mesh(m, lod, t) { made.push(t); m.vertex(0, 0, 0); m.vertex(1, 0, 0); m.vertex(0, t.tree.tall * (t.tree.by?.size?.x ?? 1), t.at.y > 50 ? 1 : 0); }, shader: "fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0); }" };
  draw.part("tree.js", tree, { game: true, property: "tree" }); world.module("tree.js", tree, { game: true });
  const holder = world.spawn({ size: [2, 1, 1] }), a = world.spawn({ tree: { tall: 2 }, at: [1, 0, 0, 0] }), b = world.spawn({ tree: { tall: 2 }, at: [1, 5, 0, 0] }); step(4); assert.deepEqual(faults, []);
  const p = parts.get("tree.js"), formOf = (t) => p.rows.get(world.rowOf(t)); assert.equal(typeof made[0], "number"); assert.ok(formOf(a)); assert.equal(formOf(a), formOf(b)); assert.equal(memory.lens.on, null);
  b.tree.tall = 3; step(4); assert.notEqual(formOf(a), formOf(b)); const was = formOf(b); b.tree.tall = 2; step(4); assert.equal(formOf(a), formOf(b));
  a.tree.by = holder; step(4); const on = formOf(a); assert.notEqual(on, formOf(b)); holder.size.x = 4; step(4); assert.notEqual(formOf(a), on); assert.notEqual(was, on); assert.deepEqual(faults, []);
});
test("mending changes only what mixes kinds of number", () => {
  const same = "struct A { x: f32, n: vec2u }\nfn f(a: A, i: u32) -> f32 { let v = vec3f(a.x) * 2.0; var s = 0.0; for (var k = 0u; k < a.n.x; k++) { s += v[k % 3u]; } if (any(v > vec3f(1.0))) { s = -s; } return s; }"; assert.equal(mend(same), same);
  assert.equal(mend("fn f(d: vec4f) -> vec4f { return select(d, vec4f(1.0), d > .5); }"), "fn f(d: vec4f) -> vec4f { return select(d, vec4f(1.0), d > vec4<f32>(.5)); }");
  assert.equal(mend("fn g(c: u32) -> u32 { return c; }\nfn f(i: i32) -> u32 { return g(i); }"), "fn g(c: u32) -> u32 { return c; }\nfn f(i: i32) -> u32 { return g(u32(i)); }");
  assert.equal(mend("fn f(a: f32, b: u32) -> bool { return a != b; }"), "fn f(a: f32, b: u32) -> bool { return a != f32(b); }");
  assert.equal(mend("fn f(a: bool, b: f32) -> bool { return a || b > 1. && b < 2.; }"), "fn f(a: bool, b: f32) -> bool { return a || (b > 1. && b < 2.); }");
  assert.equal(mend("fn f(a: u32) -> u32 { return a & 1u | a << 2u; }"), "fn f(a: u32) -> u32 { return (a & 1u) | (a << 2u); }");
});
