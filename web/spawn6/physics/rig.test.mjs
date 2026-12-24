import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { start, main } from "../world/test/site.mjs";
import { setEngine } from "./engine.mjs";
import { createPhysics } from "./index.mjs";
import * as builtin from "../builtin/physics.mjs";

const built = process.env.SPAWN_PHYSICS_WASM ?? fileURLToPath(new URL("../../spawn/engine", import.meta.url)), name = ["jayzee_spawn", "spawn"].find((one) => existsSync(resolve(built, one + "_bg.wasm")));
let skip = name === undefined ? "no engine wasm in web/spawn/engine and no SPAWN_PHYSICS_WASM" : false;
if (!skip && !readFileSync(resolve(built, name + ".js"), "utf8").includes("yard_strangers")) skip = "the engine here is older than its yards: build it anew or name one in SPAWN_PHYSICS_WASM";
const near = (is, wants, within = 0.03, what = "") => assert.ok(Math.abs(is - wants) <= within, `${what} ${is} is not ${wants} within ${within}`);

const BONES = [["Hips", -1, [0, 1, 0]], ["Spine", 0, [0, 0.2, 0]], ["Head", 1, [0, 0.4, 0]], ["HeadEnd", 2, [0, 0.25, 0]], ["LeftUpLeg", 0, [0.25, -0.1, 0]], ["LeftLeg", 4, [0, -0.45, 0]], ["LeftFoot", 5, [0, -0.4, 0]], ["RightUpLeg", 0, [-0.25, -0.1, 0]], ["RightLeg", 7, [0, -0.45, 0]], ["RightFoot", 8, [0, -0.4, 0]]];
const BLOCKS = [[0, [-0.35, 0.9, -0.12], [0.35, 1.2, 0.12]], [1, [-0.25, 1.2, -0.12], [0.25, 1.6, 0.12]], [2, [-0.12, 1.6, -0.12], [0.12, 1.85, 0.12]], [4, [0.17, 0.45, -0.08], [0.33, 0.9, 0.08]], [5, [0.17, 0, -0.08], [0.33, 0.45, 0.08]], [7, [-0.33, 0.45, -0.08], [-0.17, 0.9, 0.08]], [8, [-0.33, 0, -0.08], [-0.17, 0.45, 0.08]]];
const SIDES = [[0, 2, 1, 1, 2, 3], [4, 5, 6, 5, 7, 6], [0, 1, 4, 1, 5, 4], [2, 6, 3, 3, 6, 7], [0, 4, 2, 2, 4, 6], [1, 3, 5, 3, 7, 5]].flat();

function rigged() {
  const chunks = [], views = [], accessors = [], positions = [], joints = [], indices = [], spots = [];
  let long = 0;
  const add = (data, type, kind, more = {}) => { const bytes = new Uint8Array(data.buffer), wide = { SCALAR: 1, VEC3: 3, VEC4: 4, MAT4: 16 }[type]; chunks.push([long, bytes]); views.push({ buffer: 0, byteOffset: long, byteLength: bytes.length }); long += (bytes.length + 3) & ~3; return accessors.push({ bufferView: views.length - 1, componentType: kind, count: data.length / wide, type, ...more }) - 1; };
  for (const [bone, low, high] of BLOCKS) {
    const first = positions.length / 3;
    for (let k = 0; k < 8; k++) { positions.push(k & 1 ? high[0] : low[0], k & 2 ? high[1] : low[1], k & 4 ? high[2] : low[2]); joints.push(bone, 0, 0, 0); }
    indices.push(...SIDES.map((k) => k + first));
  }
  for (const [, up, feet] of BONES) spots.push(feet.map((v, k) => v + (up < 0 ? 0 : spots[up][k])));
  const count = positions.length / 3, inverse = new Float32Array(spots.flatMap(([x, y, z]) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -x, -y, -z, 1]));
  const attributes = { POSITION: add(new Float32Array(positions), "VEC3", 5126), NORMAL: add(new Float32Array(Array.from({ length: count }, () => [0, 0, 1]).flat()), "VEC3", 5126), JOINTS_0: add(new Uint8Array(joints), "VEC4", 5121), WEIGHTS_0: add(new Uint8Array(Array.from({ length: count }, () => [255, 0, 0, 0]).flat()), "VEC4", 5121, { normalized: true }) };
  const json = {
    asset: { version: "2.0" }, scene: 0, scenes: [{ nodes: [0, 1] }], meshes: [{ name: "man", primitives: [{ attributes, indices: add(new Uint16Array(indices), "SCALAR", 5123), material: 0 }] }], materials: [{ name: "Skin", pbrMetallicRoughness: { baseColorFactor: [0.8, 0.6, 0.5, 1] } }],
    nodes: [{ name: "man", mesh: 0, skin: 0 }, ...BONES.map(([name, , translation], i) => ({ name, translation, children: BONES.flatMap(([, up], k) => (up === i ? [k + 1] : [])) })).map(({ children, ...node }) => (children.length ? { ...node, children } : node))],
    skins: [{ joints: BONES.map((_, i) => i + 1), inverseBindMatrices: add(inverse, "MAT4", 5126) }],
  };
  Object.assign(json, { accessors, bufferViews: views, buffers: [{ byteLength: long }] });
  let text = JSON.stringify(json); while (text.length % 4) text += " ";
  const out = new Uint8Array(28 + text.length + long), view = new DataView(out.buffer);
  [0x46546c67, 2, out.length, text.length, 0x4e4f534a].forEach((word, k) => view.setUint32(4 * k, word, true));
  out.set(new TextEncoder().encode(text), 20); view.setUint32(20 + text.length, long, true); view.setUint32(24 + text.length, 0x004e4942, true);
  for (const [at, bytes] of chunks) out.set(bytes, 28 + text.length + at);
  return out;
}

const FILE = "cdn/man.glb", quiet = console.error;
let parts = null;
test.before(async () => {
  if (skip) return;
  console.error = () => {};
  const glue = await import(pathToFileURL(resolve(built, name + ".js"))), { memory } = await glue.default({ module_or_path: readFileSync(resolve(built, name + "_bg.wasm")) });
  setEngine(glue, memory);
  const { desk, Budget } = await import("../draw/desk.mjs");
  Object.assign(desk, { engine: new Proxy({ draw_program_state: () => 1, draw_group: () => true, draw_image: () => true, draw_texture: () => true }, { get: (its, key) => its[key] ?? (() => undefined) }), limits: { maxTextureDimension2D: 8192 }, quality: "high", place: "main", wide: 640, high: 360 });
  const models = await import("../draw/models.mjs"), { shared, readyKinds } = await import("../draw/materials.mjs"), gpu = await import("../draw/gpu.mjs"), rows = await import("../draw/rows.mjs"), { main: eye } = await import("../draw/view.mjs");
  readyKinds(); shared.bones = new gpu.Buffer(65536);
  const bytes = rigged();
  models.fetching.bytes = async () => bytes;
  eye.look({ x: 0, y: 1, z: 6 }, { x: 0, y: 0, z: 0, w: 1 }, { wide: 640, high: 360 }); eye.place = "main";
  parts = { desk, Budget, models, gpu, rows, stage: null };
});
test.after(() => { console.error = quiet; });

async function stageOf(rows) {
  const { desk, Budget, models, gpu, rows: shownRows } = parts, its = (row) => shownRows.shown[row.num] ?? null;
  const draw = { triangles: (row, options) => { for (const part of its(row)?.parts.values() ?? []) { const got = part.triangles?.(options); if (got) return got; } return null; }, bounds: (row) => its(row)?.box() ?? null, skeleton: (row) => models.skeleton(its(row)), socket: (row, bone, pose) => models.socket(its(row), bone, pose), posed: (row, into) => models.posed(its(row), into), onModel: (fn) => models.onModel(fn) };
  const ports = { draw }, kit = { ports, draw }, begun = await start({ places: main(rows) }, { ports }), { world } = begun;
  kit.world = world;
  const physics = (kit.physics = ports.physics = createPhysics(kit));
  Object.assign(desk, { world, site: { media: (name) => (name === FILE ? name : null), assets: {} }, kit });
  shownRows.shown.length = 0;
  parts.stage ??= models.install(kit);
  world.subscribe((batch) => shownRows.onBatch(batch));
  physics.open();
  if (begun.player) world.handle(begun.player).feetPosition = { x: 0, y: 0, z: 60 };
  const frame = () => { world.frame(1 / 60, 1); desk.frame++; desk.dt = 1 / 60; desk.time += 1 / 60; gpu.settlePrograms(() => {}); shownRows.placeRows(); parts.stage.before(1 / 60, 1, new Budget(1000)); parts.stage.compute(); };
  shownRows.onBatch({ tick: 0, spawned: [...world.rows("main")], destroyed: [], changed: [], moved: [] });
  for (let k = 0; k < 12; k++) { await new Promise((done) => setTimeout(done, 1)); frame(); }
  begun.run(3); frame();
  return { ...begun, physics, draw, frame, ctx: world.pageContext(begun.player) };
}

const floor = { id: "floor", primitive: { kind: "box", width: 200, height: 1, depth: 200 }, physics: "static", feetPosition: { x: 0, y: -1, z: 0 } };
const man = (id, x, collider, more = {}) => ({ id, model: FILE, physics: { body: "static", collider }, feetPosition: { x, y: 0, z: 0 }, ...more });
const ahead = { x: 0, y: 0, z: -1 };

test("the hull of a model closes the gap between its legs, its mesh leaves it open", { skip }, async () => {
  const { ctx, faults, physics, world, run } = await stageOf([floor, man("hulled", 0, "hull"), man("meshed", 5, "mesh"), man("falls", 10, "hull", { physics: { body: "dynamic", collider: "hull" }, feetPosition: { x: 10, y: 1, z: 0 } })]);
  assert.equal(builtin.raycast(ctx, { x: 0, y: 0.3, z: 3 }, ahead, { physicsOnly: true })?.id, "hulled");
  assert.equal(builtin.raycast(ctx, { x: 5, y: 0.3, z: 3 }, ahead, { physicsOnly: true, bodies: "all", terrain: false }), null);
  assert.equal(builtin.raycast(ctx, { x: 5.25, y: 0.3, z: 3 }, ahead, { physicsOnly: true })?.id, "meshed");
  near(builtin.raycast(ctx, { x: 5, y: 1.4, z: 3 }, ahead, { physicsOnly: true }).distance, 2.88, 0.02);
  const { volume } = physics.measure(world.row("falls"));
  assert.ok(volume > 0.2 && volume < 0.32, "volume " + volume);
  run(120);
  assert.ok(world.handle(world.row("falls")).feetPosition.y < 0.4);
  assert.deepEqual(faults, []);
});

test("a ray at what is drawn names the triangle and the bone it hit, in the frame of that bone", { skip }, async () => {
  const { ctx, faults } = await stageOf([floor, { id: "ghost", model: FILE, feetPosition: { x: 0, y: 0, z: 0 } }]);
  assert.equal(builtin.raycast(ctx, { x: 0, y: 1.7, z: 3 }, ahead, { physicsOnly: true }), null);
  const head = builtin.raycast(ctx, { x: 0.05, y: 1.7, z: 3 }, ahead, { hits: "geometry" });
  assert.equal(head.id, "ghost"); assert.ok(Number.isInteger(head.faceIndex)); near(head.distance, 2.88, 0.005); near(Math.abs(head.normal.z), 1, 1e-3);
  assert.equal(head.bone.name, "Head"); near(head.bone.position.x, 0.05, 0.005); near(head.bone.position.y, 0.1, 0.005); near(head.bone.position.z, 0.12, 0.005);
  assert.equal(builtin.raycast(ctx, { x: 0.25, y: 0.2, z: 3 }, ahead, { hits: "geometry" }).bone.name, "LeftLeg");
  const ball = builtin.raycast(ctx, { x: 0, y: 0.35, z: 3 }, ahead, { hits: "geometry", radius: 0.25 });
  assert.equal(ball.id, "ghost"); assert.ok(ball.distance > 2.6 && ball.distance < 2.95, "a ball too wide for the gap: " + ball.distance);
  near(builtin.raycast(ctx, { x: 0, y: 1.05, z: 3 }, ahead, { hits: "geometry", radius: 0.1 }).distance, 2.78, 0.02);
  assert.equal(builtin.raycast(ctx, { x: 0, y: 0.3, z: 3 }, ahead, { hits: "geometry", radius: 0.1 }), null);
  assert.equal(builtin.raycast(ctx, { x: 0, y: 0.3, z: 3 }, ahead, { hits: "geometry" }), null);
  assert.deepEqual(faults, []);
});

test("a rigged model goes limp, lies on the ground as it is drawn and stands again", { skip }, async () => {
  const { ctx, faults, physics, world, run, frame, draw } = await stageOf([floor, { id: "man", model: FILE, physics: { body: "character" }, feetPosition: { x: 0, y: 0, z: 0 } }]);
  const row = world.row("man"), pose = new Float64Array(7), spot = (bone) => { assert.ok(draw.socket(row, bone, pose), bone); return [...pose]; };
  near(spot("Head")[1], 1.6, 0.05);
  world.handle(row).ragdoll = { impulse: { x: 0, y: 0, z: -40 }, settleSeconds: 1 };
  run(1); frame();
  const doll = physics.ragdoll(row);
  assert.ok(doll.bones.length >= 6, doll.bones.map((bone) => bone.name).join());
  for (let k = 0; k < 240; k++) { run(1); frame(); }
  assert.equal(doll.settled, true);
  for (const bone of doll.bones) { assert.ok(bone.feet[1] > -0.05 && bone.feet[1] < 0.8, bone.name + " " + bone.feet); const drawn = spot(bone.name); for (let k = 0; k < 3; k++) near(drawn[k], bone.feet[k], 0.12, bone.name); }
  assert.ok(spot("Head")[1] < 0.6);
  world.handle(row).ragdoll = null;
  for (let k = 0; k < 40; k++) { run(1); frame(); }
  assert.equal(physics.ragdoll(row), null);
  near(spot("Head")[1] - world.handle(row).feetPosition.y, 1.6, 0.05);
  assert.deepEqual(faults, []);
});
