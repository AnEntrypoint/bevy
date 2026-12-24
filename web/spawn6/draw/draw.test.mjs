import test from "node:test";
import assert from "node:assert/strict";
import { desk, List, Budget, faults } from "./desk.mjs";
import * as THREE from "./three.mjs";
import { readColour, fromOklch, toOklab } from "./colour.mjs";
import { weave, layoutOf } from "./weave.mjs";
import { Painted } from "./painted.mjs";
import { Mesh, normalsOf } from "./meshes.mjs";
import { Things, begin, look, setCount, HIDDEN, rows } from "./things.mjs";
import { Kind, Look, counts, looks } from "./materials.mjs";
import { View, Vector3, Quaternion, Matrix4 } from "./view.mjs";

const sent = [];
desk.engine = { draw_program: () => undefined, draw_program_state: () => 1, draw_buffer() {}, draw_write() {}, draw_drop() {}, draw_texture: () => true, draw_write_texture() {}, draw_group: () => true, draw_batch(id, lines) { sent.push(lines.slice()); }, draw_pass: () => true };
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
  const woven = (facts) => { const kind = dressOf({ color: "#fff", clippingPlanes: planes, ...facts }, { where: "a test", colours: false }).look.kind; assert.ok(kind.material.cuts); return [kind, weave(kind.material, mesh.layout, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" })]; };
  const [any, first] = woven({}), [every, second] = woven({ clipIntersection: true });
  assert.notEqual(any, every);
  for (const made of [first, second]) assert.match(JSON.stringify(made), /discard/);
});

export { counts, looks, rows, Budget, faults, layoutOf };
