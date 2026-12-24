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
const quiet = console.error;
test.before(async () => {
  console.error = () => {};
  if (skip) return;
  const glue = await import(pathToFileURL(resolve(built, name + ".js")));
  const { memory } = await glue.default({ module_or_path: readFileSync(resolve(built, name + "_bg.wasm")) });
  setEngine(glue, memory);
});
test.after(() => { console.error = quiet; });

async function play(rows, { config = {}, place = {}, scripts = {}, draw, runs } = {}) {
  const ports = {}, kit = { ports, draw }, begun = await start({ config, places: main(rows, place), scripts }, { ports }), { world } = begun;
  kit.world = world;
  if (runs) ports.rooms = { runs, claimed: [], claim(row) { this.claimed.push(row.id); } };
  const physics = (kit.physics = createPhysics(kit));
  ports.physics = physics;
  if (draw) ports.draw = draw;
  physics.open();
  if (begun.player) world.handle(begun.player).feetPosition = { x: 0, y: 0, z: 60 };
  return { ...begun, physics, ports, ctx: world.pageContext(begun.player) };
}

const floor = { id: "floor", primitive: { kind: "box", width: 200, height: 1, depth: 200 }, physics: "static", feetPosition: { x: 0, y: -1, z: 0 } };
const crate = (id, x, y, z, more = {}) => ({ id, primitive: { kind: "cube", size: 1 }, physics: "dynamic", feetPosition: { x, y, z }, ...more });
const person = (id, x, y, z, more = {}, state = {}) => ({ id, physics: { body: "character", ...more }, feetPosition: { x, y, z }, state });

test("crates fall, stack, sleep and tell their pose", { skip }, async () => {
  const { run, on, faults, physics, world } = await play([floor, crate("a", 0, 2, 0), crate("b", 0.1, 4, 0)]);
  run(150);
  near(on("a").feetPosition.y, 0); near(on("b").feetPosition.y, 1);
  assert.equal(physics.sleeping(world.row("a")), true);
  assert.deepEqual(faults, []);
});

test("every simple kind lies on its own shape, scaled", { skip }, async () => {
  const kinds = [{ kind: "sphere", radius: 0.5 }, { kind: "cylinder", radius: 0.5, height: 1 }, { kind: "capsule", radius: 0.3, halfHeight: 0.4 }, { kind: "cone", radius: 0.5, height: 1 }, { kind: "box", width: 1, height: 0.5, depth: 2 }];
  const { run, on, faults, physics, world } = await play([floor, ...kinds.map((primitive, i) => ({ id: `k${i}`, primitive, scale: 2, physics: { body: "dynamic", lockedAxes: ["rotX", "rotZ"] }, feetPosition: { x: i * 5, y: 1, z: 0 } }))]);
  run(120);
  kinds.forEach((_, i) => near(on(`k${i}`).feetPosition.y, 0, 0.03, kinds[i].kind));
  near(physics.measure(world.row("k4")).volume, 8, 1e-6);
  near(physics.measure(world.row("k0")).volume, (4 / 3) * Math.PI, 1e-3);
  assert.deepEqual(faults, []);
});

test("a person walks, climbs a step, stops at a wall and knows the ground", { skip }, async () => {
  const wall = { id: "wall", primitive: { kind: "box", width: 1, height: 4, depth: 20 }, physics: "static", feetPosition: { x: 8, y: 0, z: 0 } }, step = { id: "step", primitive: { kind: "box", width: 2, height: 0.25, depth: 20 }, physics: "static", feetPosition: { x: 3, y: 0, z: 0 } };
  const { run, on, faults } = await play([floor, wall, step, person("p", 0, 0.05, 0)]);
  on("p").velocity = { x: 3, y: -2, z: 0 };
  run(30);
  near(on("p").feetPosition.y, 0.25, 0.05);
  assert.equal(on("p").grounded, true);
  run(90);
  near(on("p").feetPosition.x, 7.15, 0.06);
  near(on("p").feetPosition.y, 0, 0.05);
  assert.equal(on("p").velocity.x, 3);
  assert.deepEqual(faults, []);
});

test("hooks hear a contact, a trigger entered and left", { skip }, async () => {
  const told = [];
  const scripts = { "scripts/t.js": { onTriggerEnter(ctx, other) { told.push(["in", other.id]); }, onTriggerExit(ctx, other) { told.push(["out", other.id]); } }, "scripts/c.js": { onCollide(ctx, other, contact) { told.push(["hit", other?.id, Math.sign(contact.normal.y), contact.impulse > 0]); } } };
  const { run, faults } = await play([floor, { id: "zone", primitive: { kind: "box", width: 3, height: 1, depth: 3 }, physics: { body: "static", trigger: true }, feetPosition: { x: 0, y: 2, z: 0 }, behavior: "scripts/t.js" }, crate("a", 0, 5, 0, { behavior: "scripts/c.js" })], { scripts });
  run(90);
  assert.deepEqual(told[0], ["in", "a"]);
  assert.ok(told.some(([what]) => what === "out"));
  assert.deepEqual(told.find(([what]) => what === "hit"), ["hit", "floor", 1, true]);
  assert.deepEqual(faults, []);
});

test("impulses, forces, gravity of the place and of the body", { skip }, async () => {
  const { run, on, ctx, faults } = await play([crate("a", 0, 0, 0), crate("b", 5, 0, 0, { physics: { body: "dynamic", gravityScale: 0, mass: 2 } }), crate("c", 10, 0, 0, { physics: { body: "dynamic", mass: 2 }, forces: { lift: { force: { x: 0, y: 8, z: 0 } } } })], { place: { gravity: { x: 0, y: -4, z: 0 } } });
  ctx.emit("impulse", { target: "b", impulse: { x: 6, y: 0, z: 0 } });
  run(30);
  near(on("a").velocity.y, -4, 0.02);
  near(on("b").velocity.x, 3, 1e-6); near(on("b").velocity.y, 0, 1e-9);
  near(on("c").velocity.y, 0, 1e-6);
  assert.deepEqual(faults, []);
});

test("rays, tags, sensors, swept balls and overlaps", { skip }, async () => {
  const { run, ctx, world } = await play([floor, crate("a", 0, 0, -5, { tags: ["wood"] }), crate("b", 0, 0, -9), { id: "zone", primitive: { kind: "cube", size: 1 }, physics: { body: "static", trigger: true }, feetPosition: { x: 0, y: 0, z: -2 } }]);
  run(2);
  const from = { x: 0, y: 0.5, z: 0 }, ahead = { x: 0, y: 0, z: -3 };
  const hit = builtin.raycast(ctx, from, ahead);
  assert.equal(hit.id, "a"); near(hit.distance, 4.5, 0.01); near(hit.normal.z, 1, 1e-5);
  assert.equal(builtin.raycast(ctx, from, ahead, { excludeTags: ["wood"] }).id, "b");
  assert.equal(builtin.raycast(ctx, from, ahead, { includeSensors: true }).id, "zone");
  assert.equal(builtin.raycast(ctx, from, ahead, 3), null);
  assert.deepEqual(builtin.raycast(ctx, from, ahead, { multiple: true }).map((h) => h.id), ["a", "b"]);
  assert.equal(builtin.raycast(ctx, { x: 0.8, y: 0.6, z: 0 }, ahead, { radius: 0.5 }).id, "a");
  assert.equal(builtin.raycast(ctx, from, ahead, { bodies: "static" }), null);
  assert.equal(builtin.raycast(ctx, from, ahead, { verdict: true }).verdict.queryable, true);
  assert.deepEqual(builtin.overlapPoint(ctx, { x: 0, y: 0.5, z: -5 }).objects.map((o) => o.id), ["a"]);
  assert.deepEqual(builtin.overlapSegment(ctx, { x: 0, y: 0.5, z: -4 }, { x: 0, y: 0.5, z: -12 }).objects.map((o) => o.id).sort(), ["a", "b"]);
  world.row("a").data.visible = true;
});

test("the ground of a place carries, stops rays and is dug anew", { skip }, async () => {
  const { run, on, ctx, world, faults } = await play([crate("a", 4, 8, 0, { physics: { body: "dynamic", friction: 1, lockedAxes: ["rotX", "rotY", "rotZ"] } })], { place: { terrain: { kind: "heightmap", generator: "scripts/land.js" } }, scripts: { "scripts/land.js": { heightAt: ({ x, z }) => 2 + Math.sin(x / 9) + z * 0.05 } } });
  const ground = world.ground("main");
  run(90);
  const { x, y, z } = on("a").feetPosition;
  near(y, ground.heightAt(x, z), 0.15);
  const hit = builtin.raycast(ctx, { x: 20, y: 30, z: 5 }, { x: 0, y: -1, z: 0 });
  near(hit.position.y, ground.heightAt(20, 5), 0.02);
  assert.match(hit.id, /^terrain\//);
  const slant = builtin.raycast(ctx, { x: 0, y: 6, z: 0 }, { x: 1, y: -0.3, z: 0 });
  near(slant.position.y, ground.heightAt(slant.position.x, 0), 0.02);
  const old = ground.heightAt(20, 5);
  ctx.place.terrain.stroke("terrain:height", { center: { x: 20, z: 5 }, radius: 3, fn: (p, inset, now) => now + 1 });
  run(1);
  const above = builtin.raycast(ctx, { x: 20, y: 30, z: 5 }, { x: 0, y: -1, z: 0 });
  assert.ok(above.position.y > old + 0.5);
  assert.deepEqual(faults, []);
});

test("a light crate floats in the sea of a place, a heavy one sinks, and hooks hear it", { skip }, async () => {
  const told = [], scripts = { "scripts/land.js": { heightAt: () => -10 }, "scripts/w.js": { onLiquidEnter(ctx) { told.push(ctx.self.id); } } };
  const { run, on, faults, physics, world } = await play([crate("cork", 0, 1, 0, { physics: { body: "dynamic", density: 300 }, behavior: "scripts/w.js" }), crate("lead", 5, 1, 0, { physics: { body: "dynamic", density: 5000 } })], { place: { terrain: { kind: "heightmap", generator: "scripts/land.js", marks: { sea: { kind: "sea", level: -1 } } } }, scripts });
  run(240);
  assert.ok(on("cork").feetPosition.y > -2 && on("cork").feetPosition.y < -1.2, `the cork lies at ${on("cork").feetPosition.y}`);
  near(on("lead").feetPosition.y, -10, 0.1);
  assert.equal(told[0], "cork");
  assert.equal(physics.liquid(world.row("cork")).level, -1);
  assert.deepEqual(faults, []);
});

test("blocks carry and a block taken away lets fall", { skip }, async () => {
  const { run, on, ctx, faults } = await play([crate("a", 3.5, 2, 3.5)], { place: { terrain: { kind: "voxel", generator: "scripts/v.js", verticalRange: { min: -16, max: 16 }, materials: { stone: { tags: ["rock"] } } } }, scripts: { "scripts/v.js": { materialAt: ({ y }) => (y < 0 ? "stone" : "air") } } });
  run(60);
  near(on("a").feetPosition.y, 0);
  near(builtin.raycast(ctx, { x: 8.5, y: 5, z: 8.5 }, { x: 0, y: -1, z: 0 }).distance, 5, 1e-6);
  const v = ctx.place.voxels;
  for (let x = 1; x < 7; x++) for (let z = 1; z < 7; z++) v[x][-1][z] = null;
  on("a").velocity = { x: 0, y: 0.1, z: 0 };
  run(60);
  near(on("a").feetPosition.y, -1);
  assert.deepEqual(faults, []);
});

test("a collider a script gives stands where it says, an unknown one is a fault", { skip }, async () => {
  const lone = (id, script) => ({ id, primitive: { kind: "scripted", script }, physics: "static", feetPosition: { x: 0, y: 0, z: 0 } });
  const { run, ctx, faults } = await play([lone("arch", "scripts/arch.js"), lone("odd", "scripts/odd.js")], { scripts: { "scripts/arch.js": { collider: ({ params }) => [{ kind: "box", width: 1, height: 3, depth: 1, center: [-2, 1.5, 0] }, { kind: "cylinder", radiusTop: 0.5, radiusBottom: 0.5, height: 3, center: [2, 1.5, 0] }] }, "scripts/odd.js": { collider: () => ({ kind: "blob" }) } } });
  run(1);
  const down = (x) => builtin.raycast(ctx, { x, y: 9, z: 0 }, { x: 0, y: -1, z: 0 })?.distance;
  near(down(-2), 6); near(down(2), 6);
  assert.equal(down(0), undefined);
  assert.equal(faults.length, 1);
  assert.match(faults[0].message, /scripts\/odd\.js.*blob/);
});

test("a person with an up of its own stands under a ceiling", { skip }, async () => {
  const { run, on, faults } = await play([{ id: "roof", primitive: { kind: "box", width: 20, height: 1, depth: 20 }, physics: "static", feetPosition: { x: 0, y: 5, z: 0 } }, person("p", 0, 4.5, 0, { up: { x: 0, y: -1, z: 0 } })]);
  on("p").velocity = { x: 0, y: -2, z: -1 };
  run(30);
  near(on("p").feetPosition.y, 5, 0.06);
  assert.equal(on("p").grounded, true);
  near(Math.abs(on("p").feetPosition.z), 1, 0.1);
  assert.deepEqual(faults, []);
});

test("what hangs on a body moves with it and is one body", { skip }, async () => {
  const { run, on, physics, world } = await play([floor, { id: "table", primitive: { kind: "box", width: 4, height: 1, depth: 4 }, physics: "kinematic", feetPosition: { x: 0, y: 0, z: 0 }, children: [{ id: "leg", primitive: { kind: "cube", size: 1 }, physics: "static", feetPosition: { x: 0, y: 1, z: 0 } }] }, crate("a", 0, 2.02, 0)]);
  run(30);
  near(on("a").feetPosition.y, 2);
  for (let i = 0; i < 30; i++) { on("table").feetPosition = { x: 0, y: (i + 1) / 30, z: 0 }; run(1); }
  run(5);
  near(on("a").feetPosition.y, 3, 0.05);
  assert.equal(physics.entry(world.row("table/leg")).host.row.id, "table");
});

test("joints hold, turn, reach their target and break", { skip }, async () => {
  const told = [];
  const free = { body: "dynamic", gravityScale: 0, mass: 1, angularDamping: 0.5 };
  const { run, on, faults } = await play([
    { id: "post", primitive: { kind: "cube", size: 0.2 }, physics: "static", feetPosition: { x: 0, y: 5, z: 0 } },
    crate("door", 1, 5, 0, { physics: free, joints: { hinge: { to: "post", type: "revolute", anchor: { x: -1, y: 0, z: 0 }, axis: { x: 0, y: 1, z: 0 }, target: 0.8, strength: 1 } } }),
    crate("bob", 5, 3, 0, { joints: { rope: { to: "hook", type: "fixed", anchor: { x: 0, y: 2, z: 0 }, breakForce: 1 } }, behavior: "scripts/j.js" }),
    { id: "hook", primitive: { kind: "cube", size: 0.2 }, physics: "static", feetPosition: { x: 5, y: 5, z: 0 } },
  ], { scripts: { "scripts/j.js": { onJointBreak(ctx, event) { told.push(event.jointId); } } } });
  run(40);
  assert.deepEqual(told, ["rope"]);
  assert.ok(on("bob").feetPosition.y < 0);
  run(80);
  near(Math.hypot(on("door").feetPosition.x, on("door").feetPosition.z), 1, 0.05);
  assert.ok(Math.abs(on("door").feetPosition.z) > 0.4, `the door stands at ${on("door").feetPosition.z}`);
  assert.deepEqual(faults, []);
});

test("layers pass through as the table of the world says, players through each other", { skip }, async () => {
  const { run, on, world } = await play([floor, crate("a", 0, 3, 0, { physics: { body: "dynamic", layer: "ghost" } }), { ...floor, id: "shelf", feetPosition: { x: 0, y: 1, z: 0 }, physics: { body: "static", layer: "ghost" } }, person("p", 5, 2, 0), person("q", 6, 2, 0)], { config: { passThrough: { ghost: ["ghost"] } } });
  run(1);
  on("p").velocity = { x: 2, y: 0, z: 0 };
  run(60);
  near(on("a").feetPosition.y, 0);
  near(on("p").feetPosition.x, 9, 0.2);
  assert.ok(world.row("q").alive);
});

test("a follower run elsewhere goes where it is put and is claimed when it is pushed", { skip }, async () => {
  const { run, on, ports } = await play([floor, crate("far", 2, 0, 0), crate("mine", 0, 0, 0)], { runs: (row) => row.id !== "far" });
  for (const id of ["far"]) on(id);
  const { world } = ports.physics;
  world.reassigned(null);
  run(2);
  on("mine").velocity = { x: 6, y: 0, z: 0 };
  run(40);
  near(on("far").feetPosition.x, 2, 1e-6);
  assert.ok(ports.rooms.claimed.includes("far"));
});

test("walks and jumps are judged before they are made", { skip }, async () => {
  const { run, ctx } = await play([{ ...floor, primitive: { kind: "box", width: 10, height: 1, depth: 10 } }, { id: "wall", primitive: { kind: "box", width: 1, height: 3, depth: 10 }, physics: "static", feetPosition: { x: 3, y: 0, z: 0 } }, { id: "isle", primitive: { kind: "box", width: 4, height: 1, depth: 4 }, physics: "static", feetPosition: { x: -10, y: -1, z: 0 } }]);
  run(1);
  assert.equal(builtin.traverseCheck(ctx, { x: 0, y: 0, z: 0 }, { x: -3, y: 0, z: 0 }).traversable, true);
  const stopped = builtin.traverseCheck(ctx, { x: 0, y: 0, z: 0 }, { x: 5, y: 0, z: 0 });
  assert.equal(stopped.traversable, false); assert.equal(stopped.blockedBy, "wall");
  assert.equal(builtin.traverseCheck(ctx, { x: 0, y: 0, z: 0 }, { x: -9, y: 0, z: 0 }).reason, "gap");
  const from = { x: -4.5, y: 0, z: 0 }, to = { x: -8.5, y: 0, z: 0 };
  assert.equal(builtin.jumpCheck(ctx, from, to, { speed: 6, jumpSpeed: 5 }).reachable, true);
  assert.equal(builtin.jumpCheck(ctx, from, to, { speed: 2, jumpSpeed: 5 }).reason, "run_exceeds_reach");
});

test("a world of its own goes back and plays the same bytes again", { skip }, async () => {
  const world = await builtin.createWorld({ gravity: { x: 0, y: -9.81, z: 0 } });
  world.add({ body: "static", collider: "box", size: { x: 40, y: 1, z: 40 }, position: { x: 0, y: -0.5, z: 0 } });
  const bodies = [0, 1, 2, 3].map((i) => world.add({ collider: i % 2 ? "sphere" : "box", position: { x: i * 0.3, y: 1 + i * 1.2, z: 0 } }));
  for (let i = 0; i < 20; i++) world.step(1 / 60);
  const kept = world.save(), go = () => { for (let i = 0; i < 60; i++) { if (i === 10) bodies[1].velocity = { x: 3, y: 2, z: 0 }; world.step(1 / 60); } return world.save(); }, first = go();
  world.restore(kept);
  assert.deepEqual(world.save(), kept);
  assert.deepEqual(go(), first);
  const into = new Uint8Array(first.length);
  assert.equal(world.save(into), first.length);
  assert.deepEqual(into, first);
  bodies[0].position.y = 9;
  const hit = builtin.raycast(world, { x: 0, y: 20, z: 0 }, { x: 0, y: -1, z: 0 });
  assert.equal(hit.body, bodies[0]);
  bodies[0].passThrough = [bodies[2]];
  assert.deepEqual(bodies[0].passThrough, [bodies[2]]);
  world.remove(bodies[0]);
  assert.notEqual(builtin.raycast(world, { x: 0, y: 20, z: 0 }, { x: 0, y: -1, z: 0 })?.body, bodies[0]);
});

test("a skeleton goes limp, falls, settles and gets up", { skip }, async () => {
  const bones = [["hips", -1, 1], ["spine", 0, 1.3], ["head", 1, 1.6], ["top", 2, 1.85], ["thigh", 0, 0.9], ["shin", 4, 0.5], ["foot", 5, 0.05]].map(([name, parent, y]) => ({ name, parent, y }));
  const draw = { skeleton: () => ({ bones }), socket(row, name, out) { const c = row.num * 3, { feet } = kitWorld.columns, bone = bones.find((b) => b.name === name); out[0] = feet[c]; out[1] = feet[c + 1] + bone.y; out[2] = feet[c + 2]; out[3] = out[4] = out[5] = 0; out[6] = 1; return true; } };
  let kitWorld = null;
  const { run, on, physics, world, faults } = await play([floor, person("p", 0, 0, 0)], { draw });
  kitWorld = world;
  run(2);
  on("p").ragdoll = { impulse: { x: 60, y: 0, z: 0 }, settleSeconds: 1 };
  run(1);
  const doll = physics.ragdoll(world.row("p"));
  assert.equal(doll.bones.length, 5);
  run(240);
  assert.ok(doll.bones.every((bone) => bone.feet[1] > -0.1 && bone.feet[1] < 0.8), JSON.stringify(doll.bones));
  assert.equal(doll.settled, true);
  on("p").ragdoll = null;
  run(20);
  assert.equal(physics.ragdoll(world.row("p")), null);
  assert.deepEqual(faults, []);
});

test("what is taken away is gone from the room, and a place dropped is laid anew", { skip }, async () => {
  const { run, ctx, physics, on } = await play([floor, crate("a", 0, 0, -3)]);
  run(2);
  ctx.destroy("a");
  run(1);
  assert.equal(builtin.raycast(ctx, { x: 0, y: 0.5, z: 0 }, { x: 0, y: 0, z: -1 }), null);
  physics.drop("main");
  ctx.spawn(crate("b", 0, 3, 0));
  run(90);
  near(on("b").feetPosition.y, 0);
});

test("two thousand bodies at rest cost next to nothing", { skip }, async () => {
  const { run, physics, world } = await play([floor, ...Array.from({ length: 2000 }, (_, i) => crate(`c${i}`, (i % 50) * 1.5 - 37, 0, Math.floor(i / 50) * 1.5 - 30))]);
  run(120);
  const from = performance.now();
  for (let i = 0; i < 60; i++) physics.step(1 / 30, "main");
  const each = (performance.now() - from) / 60;
  console.log(`2000 bodies at rest: ${each.toFixed(3)} ms a step`);
  assert.equal(physics.sleeping(world.row("c7")), true);
  assert.ok(each < 5, `${each} ms`);
});
