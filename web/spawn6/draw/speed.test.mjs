import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { desk, faults } from "./desk.mjs";

let sent = null;
desk.engine = new Proxy({}, { get: (_, name) => (name === "draw_write" ? (id, at, bytes) => sent?.push([id, at, bytes.slice()]) : name === "draw_program_state" ? () => 1 : name === "draw_texture" || name === "draw_group" || name === "draw_pass" ? () => true : () => undefined) });
desk.limits = { maxTextureDimension2D: 8192, maxTextureDimension3D: 2048 };
desk.quality = "high"; desk.frame = 1; desk.wide = 960; desk.high = 540;
const { Buffer, settlePrograms } = await import("./gpu.mjs"), { shared, readyKinds, Kind, Look } = await import("./materials.mjs");
readyKinds();
for (const name of ["things", "seen", "looks", "bones", "scene", "lamps"]) shared[name] ??= new Buffer(4096);
const { Mesh } = await import("./meshes.mjs"), { Things, begin, look, send, tally, SHADES, HIDDEN, UNCULLED } = await import("./things.mjs"), { View, Vector3, Quaternion } = await import("./view.mjs");
const { leaner, broadest, sideOf } = await import("./lean.mjs"), ground = await import("./ground.mjs"), { lodsOf, slicedLods, MORE } = await import("./scripted.mjs");

const rolls = (seed) => () => ((seed = Math.imul(seed ^ (seed >>> 15), 0x2c1b3c6d) + 0x6d2b79f5 | 0) >>> 0) / 4294967296;
const cube = (n = 1) => { const p = [], index = []; for (let i = 0; i < n; i++) { p.push(i, 0, 0, i + 1, 0, 0, i, 1, 0); index.push(3 * i, 3 * i + 1, 3 * i + 2); } return { positions: Float32Array.from(p), indices: Uint32Array.from(index), normals: Float32Array.from(p, (_, i) => +(i % 3 === 2)) }; };
const near32 = (list) => list.map(Math.fround);
const bodyOf = (roll, mesh, dress) => {
  const its = new Things(1), one = { its, spot: near32([roll() * 200 - 100, roll() * 20, roll() * 200 - 100]), r: 0.5, near: 0, far: Infinity, flags: SHADES };
  its.block(0, 0, 1); its.ball(0, ...one.spot, one.r); its.span(0, 0, Infinity); its.wear(mesh, dress, { place: "main" });
  return one;
};
const shows = (view, how) => { for (let k = 0; k < 2; k++) { begin(); look(view, how); settlePrograms((its) => assert.fail(its.lost)); } };
function asked(one, view, isShade) {
  if (one.flags & HIDDEN || (isShade && !(one.flags & SHADES)) || one.near >= 1e9) return false;
  const [x, y, z] = one.spot, { planes, eye, small = 0 } = view, dx = x - eye[0], dy = y - eye[1], dz = z - eye[2], away = Math.sqrt(dx * dx + dy * dy + dz * dz);
  if (away + one.r < one.near || away - one.r > one.far || (small > 0 && one.r < small * away)) return false;
  if (!(one.flags & UNCULLED)) for (let p = 0; p < planes.length; p += 4) if (planes[p] * x + planes[p + 1] * y + planes[p + 2] * z + planes[p + 3] < -one.r) return false;
  return true;
}
const ACTIONS = [
  (one, roll) => { one.spot = near32([roll() * 200 - 100, roll() * 20, roll() * 200 - 100]); one.r = Math.fround(0.2 + roll() * 5); one.its.ball(0, ...one.spot, one.r); },
  (one, roll) => { one.near = roll() < 0.4 ? 1e9 : Math.fround(roll() * 20); one.far = roll() < 0.5 ? Infinity : Math.fround(20 + roll() * 60); one.its.span(0, one.near, one.far); },
  ...[[HIDDEN, 0.4], [SHADES, 0.5], [UNCULLED, 0.1]].map(([flag, share]) => (one, roll) => { const on = roll() < share; one.flags = on ? one.flags | flag : one.flags & ~flag; one.its.flag(flag, on); }),
];

test("the blocks a view keeps are those a walk over every one of them keeps, whatever moved, hid or left before", () => {
  const dress = new Look(new Kind("speed")), mesh = new Mesh([{ ...cube(6), to: 40 }, cube(2)]), roll = rolls(7), list = Array.from({ length: 400 }, () => bodyOf(roll, mesh, dress)), eyes = [new View(), new View()];
  let most = 0;
  for (let round = 0; round < 60; round++) {
    for (let n = 0; n < 60; n++) {
      const at = (roll() * list.length) | 0, what = (roll() * (ACTIONS.length + 1)) | 0;
      if (what < ACTIONS.length) ACTIONS[what](list[at], roll); else { list[at].its.drop(); list[at] = bodyOf(roll, mesh, dress); }
    }
    const from = new Vector3(roll() * 60 - 30, 5, roll() * 60 - 30), turn = new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), roll() * 6.28);
    eyes[0].look(from, turn, { fov: 60, near: 0.1, far: 90, wide: 960, high: 540 });
    eyes[1].look(from, turn, { flat: true, size: 40, near: 0.1, far: 90, wide: 512, high: 512 }); eyes[1].small = 0.01;
    eyes.forEach((view, isShade) => {
      view.place = "main";
      shows(view, isShade ? { variant: "shade", isFlat: true } : {});
      const want = list.filter((one) => asked(one, view, Boolean(isShade))).length;
      most = Math.max(most, want);
      assert.equal(tally.instances, want, "round " + round + (isShade ? " of a shadow" : ""));
    });
  }
  assert.ok(most > 40);
  for (const one of list) one.its.drop();
});
test("solid things are drawn nearest first", () => {
  const dress = new Look(new Kind("near first")), mesh = new Mesh(cube(1)), roll = rolls(3), list = Array.from({ length: 100 }, () => bodyOf(roll, mesh, dress)), view = new View();
  view.look(new Vector3(0, 5, 0), new Quaternion(), { fov: 90, near: 0.1, far: 500, wide: 960, high: 540 }); view.place = "main";
  shows(view, {}); sent = []; send();
  const { id } = shared.seen, [, , bytes] = sent.filter(([to]) => to === id).at(-1), ids = new Uint32Array(bytes.buffer, bytes.byteOffset, tally.instances), spots = new Map(list.map((one) => [one.its.at, Math.hypot(one.spot[0], one.spot[1] - 5, one.spot[2])])), aways = [...ids].map((at) => spots.get(at));
  sent = null;
  assert.ok(aways.length > 10);
  for (let i = 1; i < aways.length; i++) assert.ok(Math.floor(Math.sqrt(aways[i]) * 4) >= Math.floor(Math.sqrt(aways[i - 1]) * 4), aways.join());
  for (const one of list) one.its.drop();
});

const blade = (x, wide = 0.02, high = 0.3) => ({ positions: [x - wide, 0, 0, x + wide, 0, 0, x + wide, high / 2, 0, x - wide, high / 2, 0, x, high, 0], indices: [0, 1, 2, 0, 2, 3, 3, 2, 4] });
const tuft = () => { const p = [], index = []; for (let k = 0; k < 3; k++) { const its = blade(k * 0.1), base = p.length / 3; p.push(...its.positions); index.push(...its.indices.map((i) => i + base)); } return { positions: Float32Array.from(p), indices: Uint32Array.from(index), normals: Float32Array.from(p, (_, i) => +(i % 3 === 1)), colours: Float32Array.from({ length: (4 * p.length) / 3 }, (_, i) => (i % 4 === 1 || i % 4 === 3 ? 1 : 0.2)) }; };
test("a plant far away is drawn with fewer triangles of the same silhouette and colour", () => {
  const full = tuft(), lean = leaner(full, false), last = leaner(full, true);
  assert.ok(lean.indices.length < 0.7 * full.indices.length && last.indices.length <= lean.indices.length);
  for (const its of [lean, last]) {
    assert.ok(Math.abs(sideOf(its) / sideOf(full) - 1) < 0.1, sideOf(its) + " for " + sideOf(full));
    for (const name of ["positions", "normals", "colours"]) assert.ok(its[name].every(Number.isFinite), name);
    assert.ok(Math.max(...its.indices) < its.positions.length / 3);
    for (let i = 0; i < its.colours.length; i += 4) assert.ok(its.colours[i + 1] > its.colours[i] && Math.abs(its.colours[i + 3] - 1) < 1e-3);
  }
  assert.ok(Math.abs(broadest(full) - 0.04) < 1e-3);
  assert.equal(leaner({ ...full, joints: new Uint8Array(60) }, false), null);
  const plain = cube(1); assert.equal(leaner(plain, false), null);
});
test("a level within another draws the first indices of that one and lays no bytes of its own", () => {
  const shape = tuft(), one = new Mesh([shape]), two = new Mesh([{ ...shape, to: 10 }, { within: 0, count: 9, to: 20 }, { ...cube(1) }]);
  assert.deepEqual([two.levels[1].base, two.levels[1].first, two.levels[1].count, two.levels[1].to], [two.levels[0].base, two.levels[0].first, 9, 20]);
  assert.equal(two.levels[2].first, one.levels[0].count); assert.equal(two.levels[2].to, Infinity);
});
test("a dense meadow begins to thin nearer, a sparse one where it did", () => {
  const { nearFor } = ground;
  assert.equal(nearFor({ density: 1, tall: 0.3, side: 0.01, whole: 80, pixels: 468 }), 80);
  const thick = nearFor({ density: 120, tall: 0.3, side: 0.02, whole: 30, pixels: 468 });
  assert.ok(thick >= 8 && thick < 15, String(thick));
  assert.ok(nearFor({ density: 120, tall: 0.3, side: 0.02, whole: 30, pixels: 1200 }) > thick, "a finer picture keeps more blades");
  assert.equal(nearFor({ density: 1000, tall: 1, side: 1, whole: 5, pixels: 468 }), 5);
});
test("the meadow thins while the graphics card is late, and comes back after a long calm", () => {
  const thrift = new ground.Thrift(), run = (seconds, dt, lag, isBusy = false, isMetered = true) => { for (let t = 0; t < seconds; t += dt) thrift.step(dt, lag, isBusy, isMetered); return thrift.now; };
  assert.equal(run(10, 1 / 60, 0.004), 1);
  assert.equal(run(10, 1 / 30, 0.004), 1, "a slow main thread is no reason");
  assert.equal(run(10, 1 / 30, 0.03, true), 1, "nor is a place still building");
  let last = thrift.now;
  for (let i = 0; i < 300; i++) { const now = thrift.step(1 / 30, 0.03, false, true); assert.ok(last - now <= 0.0041); last = now; }
  assert.ok(last < 0.9);
  assert.ok(run(60, 1 / 30, 0.03) >= 0.6 - 1e-6);
  const low = thrift.now; assert.equal(run(3, 1 / 60, 0.008), low); assert.ok(run(200, 1 / 60, 0.008) > 0.95);
});

const strip = { geometry(ctx) { const n = 400 >> ctx.lod; ctx.color("#884422"); ctx.smooth(); for (let i = 0; i < n; i++) ctx.quad(i, 0, 0, i + 1, 0, 0, i + 1, 1, 0, i, 1, 0); } };
test("a script's mesh is built in slices, kept by its inputs, and welded where every number is equal", () => {
  const next = slicedLods(strip, "strip.js"), turns = [];
  let got; while (!(got = next())) turns.push(got);
  assert.ok(turns.length === 2 * 5 && turns.every((turn) => turn === MORE));
  const levels = lodsOf(strip, "strip.js", { params: { a: 1 }, seed: 2 });
  assert.equal(lodsOf(strip, "strip.js", { params: { a: 1 }, seed: 2 }), levels); assert.notEqual(lodsOf(strip, "strip.js", { params: { a: 2 }, seed: 2 }), levels);
  assert.notEqual(lodsOf(strip, "strip.js", { params: { f: () => 1 } }), lodsOf(strip, "strip.js", { params: { f: () => 1 } }));
  assert.equal(levels[0].positions.length / 3, 2 * (levels[0].indices.length / 6 + 1));
  assert.deepEqual([...got[0].positions], [...levels[0].positions]);
  const split = { geometry(ctx) { ctx.tri(0, 0, 0, 1, 0, 0, 0, 1, 0); ctx.color("#ff0000"); ctx.tri(1, 0, 0, 1, 1, 0, 0, 1, 0); } };
  assert.equal(lodsOf(split, "split.js")[0].positions.length / 3, 6, "corners of two colours are two");
  const signs = { geometry(ctx) { ctx.tri(0, 0, 0, 1, 0, 0, 0, 1, 0); ctx.tri(1, 0, 0, 1, 1, -0, -0, 1, 0); } };
  assert.equal(lodsOf(signs, "signs.js")[0].positions.length / 3, 4, "minus nothing is nothing");
});

const GLB = new URL("../../../scripts/spawn/fixtures/water/models/", import.meta.url);
test("packed models are opened in a worker, and here when it stops", { skip: !existsSync(GLB) }, async () => {
  const { createRequire } = await import("node:module"), { reads } = await import("../../spawn/draw/unpack.mjs"), { answer } = await import("../../spawn/draw/unpacker.mjs"), { opened } = await import("./models.mjs");
  globalThis.require ??= createRequire(import.meta.url); globalThis.__dirname ??= ""; globalThis.__filename ??= "";
  reads.bytes = async (url) => new Uint8Array(readFileSync(url));
  const read = async (name) => { const its = await opened(new Uint8Array(readFileSync(new URL(name + ".glb", GLB)))), out = []; for (const mesh of its.json.meshes) for (const p of mesh.primitives) { const face = its.faces(p); out.push(face ? face.attributes.POSITION : its.accessor(p.attributes.POSITION)); } return out; };
  const here = [await read("meshopt"), await read("draco")];
  let posts = 0, breaks = false;
  globalThis.Worker = class { postMessage(data) { posts++; const its = structuredClone(data); if (breaks) { queueMicrotask(() => this.onerror()); return; } answer(its).then(([said, buffers]) => this.onmessage({ data: structuredClone(said, { transfer: buffers }) })); } terminate() {} };
  try {
    assert.deepEqual([await read("meshopt"), await read("draco")], here); assert.equal(posts, 2);
    const { pictureUnpacked } = await import("../../spawn/draw/unpacking.mjs");
    await assert.rejects(pictureUnpacked(new Uint8Array(200), true, false), /one of its pictures/);
    breaks = true;
    assert.deepEqual(await read("draco"), here[1]); const had = posts;
    assert.deepEqual(await read("meshopt"), here[0]); assert.equal(posts, had, "a worker that stopped is not asked again");
  } finally { delete globalThis.Worker; }
});
test("nothing was told as a fault", () => assert.deepEqual(faults.map((its) => its.message), []));
