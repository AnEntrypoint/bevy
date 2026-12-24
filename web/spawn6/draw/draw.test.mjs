import test from "node:test";
import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { execFile } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { desk, List, Budget, faults } from "./desk.mjs";
import * as THREE from "./three.mjs";
import { readColour, fromOklch, toOklab } from "./colour.mjs";
import { weave, layoutOf } from "./weave.mjs";
import { Painted } from "./painted.mjs";
import { Mesh, normalsOf } from "./meshes.mjs";
import { Things, begin, look, setCount, HIDDEN, rows } from "./things.mjs";
import { Kind, Look, counts, looks } from "./materials.mjs";
import { View, Vector3, Quaternion, Matrix4 } from "./view.mjs";

const sent = [], shaders = [];
desk.engine = { draw_program: (id, state, words) => { shaders.push(words); }, draw_program_state: () => 1, draw_buffer() {}, draw_write() {}, draw_drop() {}, draw_texture: () => true, draw_write_texture() {}, draw_group: () => true, draw_batch(id, lines) { sent.push(lines.slice()); }, draw_pass: () => true };
desk.limits = { maxTextureDimension2D: 8192, maxTextureDimension3D: 2048 };
const near = (a, b, by = 1e-3) => a.forEach((v, k) => assert.ok(Math.abs(v - b[k]) < by, a + " is not " + b));
const quad = (extra = {}) => ({ positions: new Float32Array([-1, 0, 0, 1, 0, 0, 1, 2, 0, -1, 2, 0]), uvs: new Float32Array([0, 0, 1, 0, 1, 1, 0, 1]), indices: new Uint32Array([0, 1, 2, 0, 2, 3]), ...extra });

test("colours of every writing come out linear", () => {
  near(readColour("#ff0000"), [1, 0, 0, 1]);
  near(readColour("oklch(0.6279554 0.25768330 29.2338)"), [1, 0, 0, 1], 0.01);
  near(readColour("oklch(1 0 0 / 50%)"), [1, 1, 1, 0.5]);
  near(readColour("rgba(0, 255, 0, 0.25)"), [0, 1, 0, 0.25]);
  near(readColour("#0000ff80"), [0, 0, 1, 0.502]);
  assert.throws(() => readColour("no such colour"), /is no colour/);
  assert.ok(fromOklch(0.7, 0.4, 150).every((v) => v >= 0 && v <= 1));
  near(toOklab(1, 1, 1), [1, 0, 0]);
});

test("a list grows, reuses places and knows what changed", () => {
  const list = new List(Float32Array, 2, 4), a = list.take(), b = list.take(), c = list.take();
  assert.deepEqual([a, b, c], [0, 1, 2]);
  assert.ok(list.data.length >= 12 && list.grew);
  list.sent(); list.give(b); assert.equal(list.take(), b); list.touch(b);
  assert.deepEqual([list.low, list.high], [1, 2]);
});

test("a mesh lays its attributes into one buffer", () => {
  const mesh = new Mesh([quad({ colours: new Float32Array(12).fill(0.5), to: 10 }), quad()]);
  assert.equal(mesh.layout.stride, 12 + 8 + 8 + 8);
  assert.deepEqual(mesh.levels.map(({ base, first, count }) => [base, first, count]), [[0, 0, 6], [4, 6, 6]]);
  near(mesh.centre, [0, 1, 0]);
  near([...normalsOf(quad().positions, quad().indices)].slice(0, 3), [0, 0, 1]);
});

test("the woven shader reads things, looks and own uniforms", () => {
  const m = new Painted(), node = THREE.TSL.uniform(0.25);
  m.roughnessNode = node;
  const made = weave(m, new Mesh(quad()).layout, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" });
  assert.match(made.words, /seen\[seen_index\]/);
  assert.equal(made.owns.filter((row) => row.node === node).length, 1);
  assert.match(made.state, /lane 28 vertex/);
});

const ready = (kind) => { for (const its of kind.programs.values()) if (its.program) its.program.ready = true; };
test("a view culls, picks levels and joins equal things into one draw", async () => {
  const kind = new Kind("test"), one = new Look(kind), mesh = new Mesh([quad({ to: 20 }), quad()]), view = new View();
  view.look(new Vector3(0, 1, 5), new Quaternion(), { fov: 60, near: 0.1, far: 100, wide: 100, high: 100 });
  const things = [];
  for (let k = 0; k < 10; k++) { const its = new Things(1); its.block(0, 0, 1); its.wear(mesh, one, { place: "a" }); its.matrix(0, new Matrix4().makeTranslation(0, 0, k < 5 ? -k : 50 + k).elements); its.ball(0, 0, 1, k < 5 ? -k : 50 + k, 1.5); things.push(its); }
  view.place = "a";
  desk.frame++; begin(); look(view); const { shared, readyKinds } = await import("./materials.mjs");
  readyKinds();
  const { Buffer } = await import("./gpu.mjs"); for (const name of ["things", "seen", "looks", "bones", "scene", "lamps"]) shared[name] ??= new Buffer(64);
  ready(kind);
  begin(); const seen = look(view), { sendLines } = await import("./things.mjs"); sendLines();
  assert.deepEqual(seen.solid, [0, 1]);
  assert.equal(sent.at(-1)[8], 5);
  things[0].flag(HIDDEN, true); begin(); look(view); sendLines(); assert.equal(sent.at(-1)[8], 4);
  view.place = "b"; begin(); assert.deepEqual(look(view).solid, [0, 0]);
  const before = setCount(); for (const its of things) its.drop(); assert.equal(setCount(), before - 1);
});

test("runs of instances are lent and given back", () => {
  const a = new Things(100), b = new Things(50), from = a.at; a.drop(); const c = new Things(60); assert.equal(c.at, from); b.drop(); c.drop();
});

test("a view tells points and rays apart", () => {
  const view = new View(), out = new Float64Array(6);
  view.look(new Vector3(0, 0, 5), new Quaternion(), { fov: 90, near: 0.1, far: 100, wide: 200, high: 100 });
  assert.ok(view.project(1, 1, 0, out)); near([out[0], out[1], out[2]], [0.55, 0.4, 5]);
  view.ray(0.55, 0.4, out); near([out[0] + out[3] * 5 / -out[5], out[1] + out[4] * 5 / -out[5]], [1, 1]);
});

test("a clipped body drops what lies beyond any plane, or beyond all of them", async () => {
  const { dressOf } = await import("./dress.mjs"), mesh = new Mesh(quad()), planes = [{ normal: [0, 1, 0], constant: 1 }, { normal: [1, 0, 0], constant: 0 }];
  const woven = (facts) => { const kind = dressOf({ color: "#fff", clippingPlanes: planes, ...facts }, { where: "a test", colours: false }).look.kind; assert.equal(kind.material.cuts, facts.clipShadows === true); return [kind, weave(kind.material, mesh.layout, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" })]; };
  const [any, first] = woven({}), [every, second] = woven({ clipIntersection: true });
  assert.notEqual(any, every);
  const [whole, third] = woven({ clipShadows: true });
  assert.notEqual(any, whole);
  for (const made of [first, second, third]) assert.match(JSON.stringify(made), /discard/);
  const shade = (kind) => /@fragment/.test(weave(kind.material, mesh.layout, { variant: "shade", depth: "depth depth32float 1 less-equal 0 0 0" }).words);
  assert.equal(shade(any), false); assert.equal(shade(whole), true);
});

test("a compute pass is woven with its buffers, pictures, counters and own look", async () => {
  const { weaveCount } = await import("./weave.mjs"), { groupsOf, storeOf, noting, storesNamed, fillStore, note } = await import("./compute.mjs"), { TSL } = THREE;
  const { Fn, instancedArray, instanceIndex, textureStore, ivec2, vec4, vec3, workgroupArray, invocationLocalIndex, workgroupBarrier, atomicAdd, uint, float } = TSL;
  const spots = instancedArray(new Float32Array([1, 2, 3, 4, 5, 6]), "vec3").setName("spots"), tally_ = instancedArray(4, "uint").toAtomic(), picture = new THREE.StorageTexture(8, 4), near_ = workgroupArray("float", 64);
  const pass = Fn(() => { near_.element(invocationLocalIndex).assign(float(instanceIndex)); workgroupBarrier(); spots.element(instanceIndex).assign(vec3(near_.element(uint(0)))); atomicAdd(tally_.element(0), uint(1)); textureStore(picture, ivec2(instanceIndex.mod(8), 0), vec4(1)); })().compute(100);
  const made = weaveCount(pass);
  assert.match(made.words, /@compute @workgroup_size\(64, 1, 1\)/); assert.match(made.words, /var<storage, read_write>/); assert.match(made.words, /atomic<u32>/); assert.match(made.words, /texture_storage_2d<rgba8unorm, write>/); assert.match(made.words, /var<workgroup>/); assert.match(made.words, /workgroupBarrier/);
  assert.match(made.state, /4 write/); assert.match(made.state, /4 storage rgba8unorm 2d/); assert.match(made.state, /compute count_/);
  desk.limits.maxComputeWorkgroupsPerDimension = 65535;
  assert.deepEqual(groupsOf(pass), [2, 1, 1]); assert.deepEqual(groupsOf(pass, [1, 1, 1]), [100, 1, 1]);
  const its = storeOf(spots.value); assert.equal(its.buffer.size, 32); assert.equal(storeOf(spots.value), its);
  const named = storesNamed(noting(() => note(spots))[1]); assert.equal(named.get("spots"), spots.value);
  fillStore(named.get("spots"), [9, 9, 9]); assert.equal(spots.value.array[0], 9);
  assert.throws(() => fillStore(named.get("spots"), new Array(7).fill(0)), /was given 7/);
});

test("an instance knows its own number, not its place in the list", () => {
  const { TSL } = THREE, m = new Painted(); m.positionNode = TSL.positionLocal.add(TSL.instancedArray(8, "vec3").element(TSL.instanceIndex));
  assert.match(weave(m, new Mesh(quad()).layout, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" }).words, /thing_at - u32\(looks\[look_at \+ 4u\]\.w\)/);
});

test("what the first person hides is still drawn for shadows and other cameras", async () => {
  const { UNSEEN } = await import("./things.mjs"), kind = new Kind("seen"), one = new Look(kind), mesh = new Mesh(quad()), view = new View(), its = new Things(1);
  view.look(new Vector3(0, 1, 5), new Quaternion(), { fov: 60, near: 0.1, far: 100, wide: 100, high: 100 }); view.place = "c";
  its.block(0, 0, 1); its.wear(mesh, one, { place: "c" }); its.matrix(0, new Matrix4().elements); its.ball(0, 0, 1, 0, 1.5); its.flag(UNSEEN, true);
  desk.frame++; begin(); look(view); look(view, { variant: "shade" }); ready(kind); for (const { program } of [...(await import("./materials.mjs")).kinds].flatMap((one_) => [...one_.programs.values()])) if (program) program.ready = true;
  view.isMain = true; begin(); assert.deepEqual(look(view).solid, [0, 0]); assert.notDeepEqual(look(view, { variant: "shade" }).shade, [0, 0]);
  view.isMain = false; begin(); assert.deepEqual(look(view).solid, [0, 1]); its.drop();
});

test("an outline swells a smooth hull and takes its colour from the surface or as given", async () => {
  const { inkOf, hullOf, inkBend, flatInk } = await import("./ink.mjs"), { dressOf } = await import("./dress.mjs");
  assert.equal(inkOf(false), null); assert.deepEqual(inkOf(true).words.slice(0, 1), [2]); assert.equal(inkOf({ width: 90 }).words[0], 63); assert.equal(inkOf({ color: "#ffffff" }).colour[0], 0.9);
  const corner = hullOf({ positions: new Float32Array([0, 0, 0, 0, 0, 0, 0, 0, 0]), normals: new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1]), indices: new Uint32Array([0, 1, 2]) });
  near([...corner.normals.slice(0, 3)], [0.577, 0.577, 0.577]); near([...corner.normals.slice(6)], [0.577, 0.577, 0.577]);
  const mesh = new Mesh(quad()), facts = { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" }, dress = dressOf({ color: "#884422" }, { where: "a test", bend: inkBend, ink: inkOf(true) });
  assert.equal(dress.look.kind.shades, false);
  for (const kind of [dress.look.kind, flatInk()]) { const made = weave(kind.material, mesh.layout, facts); assert.match(made.words, /ink_pushed/); assert.match(made.state, /ccw front/); }
});

test("a fan of light is cut into bins that hold every edge", async () => {
  const { fanOf } = await import("./light.mjs"), fan = fanOf([[1, 0], [0, 1], [-1, 0], [0, -1]]), bins = fan.subarray(0, 64);
  assert.ok([...bins].every((bin) => (bin & 4095) >= 1));
});

test("the memory of buffers and pictures is counted and given back", async () => {
  const { held, bitsOf, Buffer, Texture } = await import("./gpu.mjs"), before = held.bytes, buffer = new Buffer(100), picture = new Texture({ wide: 4, high: 4, mips: 3, format: "rgba16float" });
  assert.equal(held.bytes - before, 112 + 8 * 21); assert.deepEqual(["bc1-rgba-unorm", "bc7-rgba-unorm", "r8unorm", "depth32float", "rg32float"].map(bitsOf), [4, 8, 8, 32, 64]);
  buffer.drop(); picture.drop(); assert.equal(held.bytes, before);
});

test("pixel art is drawn on the grid of its own texels, each a whole block", async () => {
  const { gridOf, noteGrain, grainOf, snap, blowUp } = await import("./grain.mjs"), { Texture } = await import("./gpu.mjs"), a = {}, b = {}, c = {};
  assert.deepEqual(gridOf(1920, 1080, 11.25, 16), { block: 6, wide: 320, high: 180, size: 11.25, step: 1 / 16 });
  assert.equal(gridOf(1920, 1080, 100, 16), null); assert.equal(gridOf(1920, 1080, 10, 0), null);
  noteGrain("p", a, 16); noteGrain("p", b, 16); noteGrain("p", c, 32); assert.equal(grainOf("p"), 16); noteGrain("p", a, 0); noteGrain("p", b, 0); assert.equal(grainOf("p"), 32); assert.equal(grainOf("q"), 0);
  const small = new Texture({ wide: 320, high: 180 }); assert.equal(blowUp(small, 6, 1920, 1080), small);
  near(snap(new Vector3(0.26, 1.01, 5.3), new Quaternion(), 0.25).toArray(), [0.25, 1, 5.3]);
});

test("a lamp reads its cone in degrees, its aim by word or point, its reach from its strength", async () => {
  const { LampOf } = await import("./bodies.mjs"), row = { num: 990, place: "p", data: {} }, shownAs = (light) => ({ row, place: "p", isUp: true, data: { light }, matrix: new Matrix4().makeTranslation(1, 4, 0) });
  desk.world ??= {};
  const of = (light) => { const its = new LampOf(shownAs(light), light); its.place(its.shown); its.drop(); return its.lamp; };
  const spot = of({ kind: "spot", angle: 30, aim: "down" }); near([spot.a, ...spot.direction], [Math.cos(Math.PI / 6), 0, -1, 0]);
  near([of({ kind: "spot" }).a], [0.5]); near(of({ kind: "spot", aim: { x: 1, y: 0, z: 0 } }).direction, [0, -1, 0]); near(of({ kind: "spot", aim: "forward" }).direction, [0, 0, -1]);
  assert.ok(of({ kind: "point", intensity: 1 }).range > 5 && of({ kind: "point", intensity: 1 }).range < 100); assert.equal(of({ kind: "point", decay: 0 }).range, 0); assert.equal(of({ kind: "point", distance: 7 }).range, 7);
  assert.deepEqual([of({ kind: "point" }).passes, of({ kind: "point", passes: ["camera"] }).passes, of({ kind: "point", passes: ["screen"] }).passes], [3, 2, 1]);
  const fanned = of({ kind: "point", fan: [[1, 0], [0, 1], [-1, 0]] }); assert.ok(fanned.fan.length > 64 && fanned.fanId > 0);
});

const CHECK = process.env.WGSL_CHECK ?? "/data/workspace/tmp/bevy-scratch/draw6/wgsl-check";
test("a billboard turns whole, about one axis or not at all", async () => {
  const { billboarding, positionLocal } = await import("../builtin/tsl.mjs"), mesh = new Mesh(quad()), words = (flags) => { const m = new Painted(); m.vertexNode = billboarding({ position: positionLocal, ...flags }); const { words: made } = weave(m, mesh.layout, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" }); shaders.push(made); return made; };
  const all = [{ horizontal: true, vertical: true }, { horizontal: true, vertical: false }, { horizontal: false, vertical: true }, { horizontal: false, vertical: false }].map(words);
  assert.equal(new Set(all).size, 4);
});

test("every shader of this part is sound", { skip: !existsSync(CHECK) }, async () => {
  const folder = await mkdtemp(join(tmpdir(), "draw-")), all = [...new Set(shaders)];
  assert.ok(all.some((one) => /@compute/.test(one)) && all.some((one) => /ink_pushed/.test(one)) && all.some((one) => /source_, vec2i/.test(one)));
  try { for (const [k, words] of all.entries()) await writeFile(join(folder, k + ".wgsl"), words);
    const said = await new Promise((done) => execFile(CHECK, [folder], { maxBuffer: 1 << 26 }, (error, out, err) => done(out + err))); assert.match(said, new RegExp("CHECKED " + all.length + " WRONG 0"), said.slice(0, 6000)); } finally { await rm(folder, { recursive: true, force: true }); }
});

export { counts, looks, rows, Budget, faults, layoutOf };
