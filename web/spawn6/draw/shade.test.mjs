import test from "node:test";
import assert from "node:assert/strict";
import { desk } from "./desk.mjs";
import * as THREE from "./three.mjs";

const passes = [], NEXT = { draw_texture: true, draw_group: true, draw_pass: true, draw_count: true, draw_program_state: 1, draw_open: 0, draw_lag: 0 };
desk.engine = new Proxy({ draw_pass: (words) => { passes.push(words.slice()); return true; }, draw_features: () => [] }, { get: (its, name) => its[name] ?? (() => NEXT[name]) });
desk.limits = { maxTextureDimension2D: 8192, maxTextureDimension3D: 2048 };
Object.assign(desk, { quality: "high", frame: 1, wide: 640, high: 360, cssWide: 640, cssHigh: 360, ready: true, place: "main" });
desk.world = { view: null, localPlayer: () => null, now: () => 0, columns: {} };
const { Buffer } = await import("./gpu.mjs"), { shared, readyKinds, Kind, Look } = await import("./materials.mjs"), { settlePrograms } = await import("./gpu.mjs"), { Mesh } = await import("./meshes.mjs"), { Things, begin, look } = await import("./things.mjs"), { View, main, Vector3, Quaternion, Matrix4 } = await import("./view.mjs"), { draw, stats } = await import("./frame.mjs"), { sun, readyLight } = await import("./light.mjs"), { Painted } = await import("./painted.mjs");
readyKinds();
for (const name of ["things", "seen", "looks", "bones", "scene", "lamps"]) shared[name] ??= new Buffer(4096);
readyLight();

const cube = (n) => { const p = [], index = []; for (let i = 0; i < n; i++) { p.push(i, 0, 0, i + 1, 0, 0, i, 1, 0); index.push(3 * i, 3 * i + 1, 3 * i + 2); } return { positions: Float32Array.from(p), indices: Uint32Array.from(index), normals: Float32Array.from(p, (_, i) => +(i % 3 === 2)) }; };
const place = (mesh, dress, x, y, z) => { const its = new Things(1); its.block(0, 0, 1); its.span(0, 0, Infinity); its.wear(mesh, dress, { place: "main" }); its.go = (a, b, c) => { its.matrix(0, new Matrix4().makeTranslation(a, b, c).elements); its.ball(0, a, b, c, 1); }; its.go(x, y, z); return its; };
const readied = (view) => { begin(); look(view, { variant: "shade" }); settlePrograms(() => {}); };
const shadeWord = (view, asked = {}) => { begin(); return look(view, { variant: "shade", ...asked }); };

test("the word of a shadow view changes only when something it holds is moved, changed or gone", () => {
  const view = new View(), mesh = new Mesh([cube(4)]), dress = new Look(new Kind("still")), seen = place(mesh, dress, 0, 0, -10), other = place(mesh, dress, 0, 0, 40);
  view.look(new Vector3(0, 0, 0), new Quaternion(), { fov: 60, near: 0.1, far: 90, wide: 512, high: 512 }); view.place = "main";
  readied(view); const was = shadeWord(view).word;
  other.go(3, 0, 50); assert.equal(shadeWord(view).word, was, "what is behind the lamp says nothing");
  seen.go(0.5, 0, -10); const moved = shadeWord(view).word; assert.notEqual(moved, was);
  mesh.vertices.write(0, new Uint8Array(16)); const bent = shadeWord(view).word; assert.notEqual(bent, moved);
  other.go(0, 0, -20); const more = shadeWord(view).word; assert.notEqual(more, bent);
  other.drop(); assert.equal(shadeWord(view).word, bent); seen.drop();
});

test("a shadow view takes the level its own texel can show", () => {
  const view = new View(), mesh = new Mesh([{ ...cube(8), to: 20 }, { ...cube(4), to: 60 }, cube(1)]), dress = new Look(new Kind("levels")), one = place(mesh, dress, 0, 0, -10);
  view.look(new Vector3(0, 0, 0), new Quaternion(), { fov: 60, near: 0.1, far: 90, wide: 512, high: 512 }); view.place = "main";
  const triangles = async (asked) => { const { tally } = await import("./things.mjs"); begin(); const from = tally.triangles; look(view, { variant: "shade", ...asked }); return tally.triangles - from; };
  readied(view);
  return triangles({}).then(async (near) => {
    assert.equal(near, 8); assert.equal(await triangles({ least: 30 }), 4); assert.equal(await triangles({ least: 100 }), 1); assert.equal(await triangles({ coarser: 3 }), 4);
    one.drop();
  });
});

test("resting things keep their shadows, a mover renews them, and what sways renews them now and then", () => {
  const mesh = new Mesh([cube(4)]), dress = new Look(new Kind("resting")), one = place(mesh, dress, 0, 0, -6), far = place(mesh, dress, 0, 0, 4000);
  Object.assign(sun, { colour: [3, 3, 3], to: [0.3, 1, 0.2], shadow: 1, far: 200 });
  desk.world.view = null; desk.camera = { position: new Vector3(0, 1, 0), quaternion: new Quaternion(), fov: 60, near: 0.1, far: 300 };
  const run = (frames, each = () => {}) => { let all = 0; for (let k = 0; k < frames; k++) { each(k); desk.frame++; draw(1 / 60, 1); all += stats.shades; } return all; };
  desk.frame = 1024; assert.ok(run(12) > 0, "the shadows are drawn at first");
  desk.frame = 1024 + 16; assert.ok(run(12) <= 2);
  const still = run(12); assert.ok(still <= 2, still + " drawn while nothing moved");
  const away = run(12, (k) => far.go(k, 0, 4000)); assert.ok(away <= 2, away + " drawn for what no view holds");
  const walking = run(12, (k) => one.go(k / 10, 0, -6)); assert.ok(walking >= 12, walking + " drawn for a mover");
  const swaying = new Painted(); swaying.positionNode = THREE.TSL.positionLocal.add(THREE.TSL.vec3(THREE.TSL.time.sin(), 0, 0));
  const reed = place(mesh, new Look(new Kind("reed", { material: swaying })), 0, 0, -6); run(4);
  const bending = run(16, (k) => far.go(k, 0, 4000)); assert.ok(bending >= 24 && bending <= 40, bending + " drawn for what sways");
  const node = THREE.TSL.uniform(0), pushed = new Painted(); pushed.positionNode = THREE.TSL.positionLocal.add(THREE.TSL.vec3(node, 0, 0)); reed.drop();
  const own = place(mesh, new Look(new Kind("pushed", { material: pushed })), 0, 0, -6); run(4);
  const rests = run(8); assert.ok(rests <= 2, rests + " drawn while its number rests");
  const told = run(8, (k) => { node.value = k + 1; }); assert.ok(told >= 8, told + " drawn while its number changes");
  own.drop(); one.drop(); far.drop();
});
