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

async function play(rows, { config = {}, place = {}, others = {}, scripts = {}, draw, runs } = {}) {
  const ports = {}, kit = { ports, draw }, begun = await start({ config, places: { ...main(rows, place), ...others }, scripts }, { ports }), { world } = begun;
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
  assert.equal(on("p").velocity.x, 0);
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

const gate = (id, link, x, z, rotation, more = {}) => ({ id, primitive: { kind: "arch", width: 2.6, height: 3.4, depth: 0.3 }, physics: { body: "static", trigger: true }, state: { link }, feetPosition: { x, y: 0, z }, rotation, ...more });

test("a ray goes through a door into the place behind it, as deep as it may, and says where it stopped", { skip }, async () => {
  const others = {
    cellar: { rows: [gate("west", "+main#east", 100, 0, 270), crate("cask", 105, 0, -1, { physics: "static" }), gate("down", "+pit#up", 120, 0, 90), crate("hidden", 99, 0, 0, { physics: "static" })] },
    pit: { rows: [gate("up", "+cellar#down", 0, 0, 0), crate("bone", 0, 0, -6, { physics: "static" })] },
  };
  const { run, ctx, world, faults } = await play([floor, gate("east", "+cellar#west", 10, 0, 90), crate("near", 14, 0, 0, { physics: "static" }), gate("out", "@else/world +main", 0, 10, 180), gate("blind", "+cellar", 0, -10, 0), crate("side", 5, 0, 5, { physics: "static" })], { others });
  run(1);
  const eye = { x: 5, y: 0.5, z: -1 }, east = { x: 1, y: 0, z: 0 }, hit = builtin.raycast(ctx, eye, east);
  assert.ok(hit !== null, "the ray meets the cask in the cellar");
  assert.equal(world.named(hit.id, "main").name, "cask");
  assert.deepEqual(hit.doors, [{ id: "east", link: "+cellar#west", world: "test", exit: "west" }]);
  assert.equal(hit.address, "world:test +cellar#cask");
  near(hit.distance, 5 + 4.5, 0.01); near(hit.position.x, 14.5, 0.01); near(hit.position.z, -1, 1e-6); near(hit.far.position.x, 104.5, 0.01);
  near(hit.normal.x, -1, 1e-5); near(hit.far.normal.x, -1, 1e-5);
  assert.equal(builtin.raycast(ctx, { ...eye, z: 0 }, east, 30).door.verdict, "through-spent");
  const deep = builtin.raycast(ctx, { ...eye, z: 0 }, east, { through: 2 });
  assert.equal(world.named(deep.id, "main").name, "bone"); assert.deepEqual(deep.doors.map((one) => one.exit), ["west", "up"]); near(deep.distance, 5 + 20 + 5.5, 0.01);
  assert.deepEqual([builtin.raycast(ctx, eye, east, { through: 0 }).door.verdict, builtin.raycast(ctx, eye, east, { through: 0 }).id], ["through-spent", "east"]);
  assert.equal(builtin.raycast(ctx, eye, { x: 0, y: 0, z: 1 }, 5.4), null);
  assert.equal(builtin.raycast(ctx, { x: 0, y: 1, z: 5 }, { x: 0, y: 0, z: 1 }).door.verdict, "unheld");
  assert.equal(builtin.raycast(ctx, { x: 0, y: 1, z: -5 }, { x: 0, y: 0, z: -1 }).door.verdict, "no-exit");
  assert.equal(builtin.raycast(ctx, { x: 0, y: 1, z: 5 }, { x: 0, y: 0, z: 1 }, { tags: ["enemy"] }), null);
  assert.deepEqual(builtin.raycast(ctx, { ...eye, x: 5 }, east, { multiple: true, ignoreEntities: ["cask"] }).filter((one) => one.far && !one.door).length, 0);
  assert.equal(ctx.getObject(hit.id).id !== undefined, true);
  assert.deepEqual(faults, []);
});

test("a drawn sprite stops a ray where its picture stands, and only a look at colliders passes it", { skip }, async () => {
  const { run, ctx } = await play([{ id: "ghost", sprite: { size: [1, 2] }, feetPosition: { x: 0, y: 0, z: -4 } }, crate("a", 0, 0, -8, { physics: "static" })]);
  run(1);
  const from = { x: 0.4, y: 1.5, z: 0 }, ahead = { x: 0, y: 0, z: -1 }, hit = builtin.raycast(ctx, from, ahead);
  assert.equal(hit.id, "ghost"); near(hit.distance, 4, 0.1);
  assert.equal(builtin.raycast(ctx, { ...from, x: 0.7 }, ahead), null);
  assert.equal(builtin.raycast(ctx, { ...from, y: 0.5 }, ahead, { physicsOnly: true }).id, "a");
  assert.equal(builtin.raycast(ctx, { ...from, y: 2.2 }, ahead), null);
});

test("the ray of an input is its pointer's, else its camera's", () => {
  const ctx = { row: { input: { axes: { pointerDirX: 0, pointerDirY: -1, pointerDirZ: 0, pointerOriginX: 1, pointerOriginY: 2, pointerOriginZ: 3 } } } };
  assert.deepEqual(builtin.getInputRay(ctx), { origin: { x: 1, y: 2, z: 3 }, direction: { x: 0, y: -1, z: 0 }, source: "pointer" });
  const held = builtin.getInputRay(ctx, { axes: { camPosX: 0, camPosY: 1, camPosZ: 0, aimPitchN: 0, aimYawSin: 0, aimYawCos: 1 } });
  assert.equal(held.source, "camera"); near(held.direction.z, -1, 1e-9);
});

test("people who stand cost nothing until something concerns them", { skip }, async () => {
  const land = { terrain: { kind: "heightmap", generator: "scripts/land.js" } }, scripts = { "scripts/land.js": { heightAt: ({ x }) => x * 0.1 } };
  const { run, on, ctx, physics, world, faults } = await play([...Array.from({ length: 12 }, (_, i) => person(`p${i}`, i * 3, i * 0.3 + 0.2, 0))], { place: land, scripts });
  for (let i = 0; i < 12; i++) on(`p${i}`).velocity = { x: 0, y: -2, z: 0 };
  run(40);
  const room = physics.room("main"), entries = [...room.movers].filter((entry) => entry.kind === 3 && entry.row.kind !== "player");
  assert.equal(entries.length, 12);
  assert.ok(entries.every((entry) => entry.asleep), "all rest");
  let told = 0;
  const { moved, touching } = world;
  world.moved = (...given) => { if (given[0].name.startsWith("p")) told += 1; return moved.apply(world, given); };
  world.touching = (...given) => { told += 1; return touching.apply(world, given); };
  for (let i = 0; i < 20; i++) physics.step(1 / 30, "main");
  assert.equal(told, 0);
  on("p3").velocity = { x: 1, y: -2, z: 0 };
  run(30);
  near(on("p3").feetPosition.x, 10, 0.1); assert.equal(on("p3").grounded, true);
  const low = on("p5").feetPosition.y;
  ctx.place.terrain.stroke("terrain:height", { center: { x: 15, z: 0 }, radius: 4, fn: (p, inset, now) => now - 1 });
  run(30);
  near(on("p5").feetPosition.y, low - 1, 0.15);
  assert.deepEqual(faults, []);
});

test("a conveyor carries what lies and who stands on it along its line", { skip }, async () => {
  const spline = { kind: "conveyor", points: [[0, 1, 0], [0, 1, -20]], width: 2, beltSpeed: 1.5, cornerMode: "hard" };
  const { run, on, faults, physics, world } = await play([floor, { id: "belt", spline }, crate("load", 0, 1.1, -2), person("rider", 0, 1.1, -5), { id: "wrong", spline: { kind: "fence", points: [[30, 0, 0], [30, 0, 5]], beltSpeed: 1 } }]);
  on("rider").velocity = { x: 0, y: -2, z: 0 };
  run(90);
  near(on("load").feetPosition.y, 1, 0.05); near(on("load").feetPosition.z, -2 - 1.5 * 3, 0.5); near(on("rider").feetPosition.z, -5 - 1.5 * 3, 0.5);
  assert.equal(physics.room("main").entries.get(world.row("belt").num).belts.length, 1);
  on("belt").spline = { ...spline, beltSpeed: 0 };
  run(20);
  const still = on("rider").feetPosition.z;
  run(20);
  near(on("rider").feetPosition.z, still, 0.02);
  assert.equal(faults.length, 1); assert.match(String(faults[0].error ?? faults[0].message ?? faults[0]), /conveyor/);
});

test("a jump onto a lift says when it works, how often and how near it comes", { skip }, async () => {
  const lift = (id, x) => ({ id, primitive: { kind: "box", width: 2, height: 0.5, depth: 2 }, physics: "kinematic", feetPosition: { x, y: 0, z: 0 } });
  const { run, on, ctx } = await play([floor, lift("lift", 4)]);
  const seconds = 1 / 30, period = 60;
  for (let k = 0; k <= 200; k++) { on("lift").feetPosition = { x: 4, y: 1.5 - 1.5 * Math.cos((2 * Math.PI * k) / period), z: 0 }; run(1); }
  const y = on("lift").feetPosition.y + 0.5, got = builtin.jumpCheck(ctx, { x: 0, y: 0, z: 0 }, { x: 4, y, z: 0 }, { speed: 5, jumpSpeed: 6 }), { mover } = got;
  assert.equal(mover.id, "lift"); assert.equal(mover.side, "to"); near(mover.period, period * seconds, 0.04); assert.ok(mover.periodFit > 0.95 && mover.sampledSeconds > 5);
  assert.ok(mover.share > 0.4 && mover.share < 0.75, "share " + mover.share);
  near(mover.windows.reduce((sum, [a, b]) => sum + b - a, 0), mover.share * mover.period, 1e-6);
  const never = builtin.jumpCheck(ctx, { x: 0, y: 0, z: 0 }, { x: 4, y, z: 0 }, { speed: 1, jumpSpeed: 6 }).mover;
  assert.equal(never.share, 0); assert.equal(never.closest.reason, "run_exceeds_reach"); near(never.closest.rise, 0.5, 0.05);
  assert.equal(builtin.jumpCheck(ctx, { x: 0, y: 0, z: 0 }, { x: -3, y: 0, z: 0 }, { speed: 5, jumpSpeed: 6 }).mover, undefined);
});

test("a ray sees what has no body only when asked, says what is not drawn yet, and passes its own rig", { skip }, async () => {
  const draw = { bounds: (row) => (row.name === "a" ? { min: [-0.5, 0, -0.5], max: [0.5, 1, 0.5] } : null), triangles: () => null };
  const { run, ctx, world, physics } = await play([crate("a", 0, 0, -5, { physics: "static" }), crate("decor", 3, 0, -3, { physics: undefined, rotation: 90 }), crate("car", 6, 0, -3, { physics: "kinematic" }), crate("wheel", 6, 0, -2, { physics: "none", parent: "car" })], { draw });
  run(1);
  const at = (x, options, z = 0) => builtin.raycast(ctx, { x, y: 0.5, z }, { x: 0, y: 0, z: -1 }, options);
  assert.equal(at(3), null);
  const seen = at(3, { visuals: true });
  assert.equal(seen.id, "decor"); assert.equal(seen.objectId, "decor"); assert.equal(seen.approximate, true); near(seen.distance, 2.5, 1e-6); near(seen.normal.z, 1, 1e-6);
  assert.equal(at(3, { visuals: true, physicsOnly: true }), null);
  assert.ok(at(0, { verdict: true, hits: "both" }).verdict.pendingGeometry.includes("decor"));
  assert.equal(at(0, { verdict: true }).verdict.pendingGeometry, undefined); assert.equal(at(0).durableId, undefined);
  const wheel = [...world.rows("main")].find((row) => row.name === "wheel");
  assert.equal(physics.raycast("main", { x: 6, y: 0.5, z: 3 }, { x: 0, y: 0, z: -1 }, {}, wheel), null);
  near(at(0.7, { shape: { sphere: 0.4 } }).distance, 4.2, 0.2); near(at(0.7, { shape: { box: { halfExtents: { x: 0.4, y: 0.2, z: 0.3 } } } }).distance, 4.2, 0.03);
  assert.throws(() => at(0, { shape: { prism: 1 } }), /shape/);
});

test("the damping of the place slows what names none of its own", { skip }, async () => {
  const { run, on, ctx } = await play([crate("a", 0, 0, 0), crate("b", 5, 0, 0, { physics: { body: "dynamic", linearDamping: 0 } })], { place: { gravity: { x: 0, y: 0, z: 0 }, damping: 2 } });
  for (const id of ["a", "b"]) on(id).velocity = { x: 0, y: 1, z: 0 };
  run(30);
  near(on("a").velocity.y, Math.exp(-2), 0.03); near(on("b").velocity.y, 1, 1e-3);
  ctx.place.damping = 0;
  run(2);
  const v = on("a").velocity.y;
  run(20);
  near(on("a").velocity.y, v, 1e-3);
});

test("a ball with rolling resistance stops, a belt of the surface carries, a step is climbed up to its height", { skip }, async () => {
  const ball = (id, z, rollingResistance) => ({ id, primitive: { kind: "sphere", radius: 0.3 }, physics: { body: "dynamic", rollingResistance }, feetPosition: { x: 0, y: 0, z } });
  const stair = (id, z, height) => ({ id, primitive: { kind: "box", width: 2, height, depth: 2 }, physics: "static", feetPosition: { x: 22, y: 0, z } });
  const { run, on, faults } = await play([floor, ball("free", 0, 0), ball("held", 3, 0.2), { id: "plate", primitive: { kind: "box", width: 10, height: 0.2, depth: 3 }, physics: { body: "static", surfaceVelocity: [2, 0, 0], friction: 1 }, feetPosition: { x: 0, y: 0, z: 10 } }, crate("load", -4, 0.2, 10), person("rider", -3, 0.2, 9),
    stair("low", 20, 0.45), stair("high", 26, 0.45), person("able", 20, 0, 20, { autostep: { maxHeight: 0.5, minWidth: 0.1 } }), person("unable", 20, 0, 26, { autostep: { maxHeight: 0.3, minWidth: 0.1 } })]);
  for (const id of ["free", "held"]) on(id).velocity = { x: 2, y: 0, z: 0 };
  on("rider").velocity = { x: 0, y: -2, z: 0 };
  for (const id of ["able", "unable"]) on(id).velocity = { x: 1.5, y: -2, z: 0 };
  run(60);
  assert.ok(on("held").feetPosition.x < on("free").feetPosition.x - 0.5, on("held").feetPosition.x + " " + on("free").feetPosition.x);
  near(on("load").feetPosition.x, -4 + 4, 0.6); near(on("rider").feetPosition.x, -3 + 4, 0.4);
  near(on("able").feetPosition.y, 0.45, 0.05); near(on("unable").feetPosition.y, 0, 0.05); assert.ok(on("unable").feetPosition.x < 21);
  assert.deepEqual(faults, []);
});

test("the solid tiles of a flat place carry, wall in and stop rays, and a painted one counts at once", { skip }, async () => {
  const scripts = { "scripts/m.js": { tileAt: ({ x, y }) => (y >= 6 || (x === 14 && y >= 3) ? 1 : x === 3 ? 2 : 0) } }, terrain = { kind: "tilemap", tileSize: 0.5, width: 20, height: 10, tileset: "t.png", solidTiles: [1], generator: "scripts/m.js" };
  const { run, on, ctx, physics, faults } = await play([crate("a", 0, 1, 0), person("walks", -3, 0, 0)], { place: { mode: "2d-side", terrain }, scripts });
  on("walks").velocity = { x: 2, y: -2, z: 0 };
  run(20);
  near(on("a").feetPosition.y, -0.5, 0.03); near(on("walks").feetPosition.y, -0.5, 0.05); assert.equal(on("walks").grounded, true);
  on("a").feetPosition = { x: -4.5, y: 0, z: 0 };
  run(100);
  near(on("walks").feetPosition.x, 2 - 0.35, 0.05);
  const down = { x: 0, y: -1, z: 0 }, hit = builtin.raycast(ctx, { x: 0, y: 2, z: 0 }, down);
  assert.equal(hit.id, "terrain/ground"); near(hit.distance, 2.5, 1e-6); near(hit.normal.y, 1, 1e-6);
  near(builtin.raycast(ctx, { x: 0, y: 2, z: 0 }, down, { radius: 0.25 }).distance, 2.25, 0.02);
  near(builtin.raycast(ctx, { x: 1.8, y: 2, z: 0 }, down, { radius: 0.3, ignoreEntities: ["walks"] }).distance, 2 - 1 - Math.sqrt(0.09 - 0.04), 0.02);
  near(builtin.raycast(ctx, { x: 0, y: 0, z: 0 }, { x: 1, y: 0, z: 0 }, { ignoreEntities: ["walks"] }).distance, 2, 1e-6);
  assert.equal(physics.room("main").land.inside(0, -1, 0), true);
  for (const x of [0, 1, 2]) ctx.place.tiles[x][6] = 0;
  run(40);
  near(on("a").feetPosition.y, -1, 0.05);
  ctx.place.tiles[10][2] = 1;
  near(builtin.raycast(ctx, { x: 0.2, y: 3, z: 0 }, down).distance, 1.5, 1e-6);
  assert.deepEqual(faults, []);
});

test("the solid tiles of a place seen from above are walls", { skip }, async () => {
  const scripts = { "scripts/m.js": { tileAt: ({ x }) => (x >= 4 ? 1 : 0) } };
  const { run, on, ctx } = await play([person("walks", 0, 0, 0)], { place: { mode: "2d-top", gravity: { x: 0, y: 0, z: 0 }, terrain: { kind: "tilemap", tileSize: 1, tileset: "t.png", solidTiles: [1], generator: "scripts/m.js" } }, scripts });
  on("walks").velocity = { x: 3, y: 0, z: 1 };
  run(90);
  near(on("walks").feetPosition.x, 4 - 0.35, 0.05); near(on("walks").feetPosition.z, 3, 0.2);
  near(builtin.raycast(ctx, { x: 0, y: 0.5, z: -3 }, { x: 1, y: 0, z: 0 }).distance, 4, 1e-6);
});

test("a shape without measures is as large as it is drawn", { skip }, async () => {
  const flat = { body: "static" };
  const { ctx } = await play([
    { id: "ball", feetPosition: { x: 0, y: 0, z: 0 }, primitive: { kind: "sphere" }, physics: flat },
    { id: "drum", feetPosition: { x: 5, y: 0, z: 0 }, primitive: { kind: "cylinder" }, physics: flat },
    { id: "hat", feetPosition: { x: 10, y: 0, z: 0 }, primitive: { kind: "cone" }, physics: flat },
    { id: "pill", feetPosition: { x: 15, y: 0, z: 0 }, primitive: { kind: "capsule" }, physics: flat },
    { id: "wall", feetPosition: { x: 20, y: 0, z: 0 }, primitive: { kind: "wall" }, physics: flat },
  ]);
  const top = (x) => 10 - builtin.raycast(ctx, { x, y: 10, z: 0 }, { x: 0, y: -1, z: 0 }).distance;
  for (const [x, high] of [[0, 2], [5, 1], [5.9, 1], [15, 3], [20, 3], [21.9, 3]]) near(top(x), high, 0.02);
});

const flatLand = (heightAt = () => 0) => ({ place: { worldBounds: { bottom: false }, terrain: { kind: "heightmap", generator: "scripts/land.js" } }, scripts: { "scripts/land.js": { heightAt } } });
const speedOf = (world, id) => { const o = world.row(id).num * 3; return [...world.columns.velocity.subarray(o, o + 3)]; };

test("a walker's velocity reads what the body did: nothing down on the ground, nothing into a wall, so gravity does not add up", { skip }, async () => {
  const wall = { id: "wall", primitive: { kind: "box", width: 1, height: 4, depth: 20 }, physics: "static", feetPosition: { x: 4, y: 0, z: 0 } };
  const { run, on, world, faults } = await play([wall, person("p", 0, 0, 0)], flatLand());
  const walk = (x) => { const v = on("p").velocity; on("p").velocity = { x, y: v.y - 24 / 30, z: 0 }; run(1); };
  for (let k = 0; k < 60; k++) { walk(2); assert.equal(speedOf(world, "p")[1], 0); if (k < 30) assert.equal(speedOf(world, "p")[0], 2); }
  for (let k = 0; k < 60; k++) walk(2);
  assert.equal(speedOf(world, "p")[0], 0); near(on("p").feetPosition.y, 0, 0.03);
  const { x } = on("p").feetPosition;
  on("wall").feetPosition = { x: 4, y: 0, z: 40 }; walk(2); walk(2);
  assert.ok(on("p").feetPosition.x > x + 0.05, "the same wish written anew moves the body when the wall is gone");
  on("p").velocity = { x: 0, y: 8, z: 0 }; run(1); near(speedOf(world, "p")[1], 8, 1e-3); walk(0); near(speedOf(world, "p")[1], 8 - 0.8, 1e-3);
  assert.deepEqual(faults, []);
});

test("a body run elsewhere is never moved by the physics of this page", { skip }, async () => {
  const { run, world, ports } = await play([person("p", 0, 0, 0)], { ...flatLand(), runs: (row) => row.id !== "p" });
  world.reassigned(null); run(2);
  const moved = []; world.subscribe((batch) => { for (const row of batch.moved) if (row.id === "p" && !batch.remote) moved.push(row.id); });
  world.moved(world.row("p"), 0.1, -0.25, 0, 0, 0.3826834, 0, 0.9238795); world.flush(true);
  run(5);
  assert.deepEqual(moved, []); assert.equal(world.columns.feet[world.row("p").num * 3 + 1], -0.25);
  assert.equal(ports.physics.rooms.get("main").entries.get(world.row("p").num).kind, 1);
});

test("a walker taken over stands on ground no body has asked for yet, also when it was left inside it or far below", { skip }, async () => {
  let mine = false;
  const { run, on, world } = await play([person("p", 300, 0, 300, {}, {})], { ...flatLand(({ x }) => Math.sin(x / 20)), runs: (row) => mine || row.id !== "p" });
  const ground = world.ground("main"), fall = () => { const v = on("p").velocity; on("p").velocity = { x: 0, y: v.y - 0.8, z: 0 }; run(1); }, high = () => on("p").feetPosition.y - ground.heightAt(300, 300);
  world.reassigned(null); on("p").feetPosition = { x: 300, y: ground.heightAt(300, 300), z: 300 }; run(3);
  mine = true; world.reassigned(null);
  for (let k = 0; k < 10; k++) { fall(); near(high(), 0, 0.03, "tick " + k); }
  for (const deep of [0.4, 0.73, 1.2]) { on("p").feetPosition = { x: 300, y: ground.heightAt(300, 300) - deep, z: 300 }; fall(); fall(); near(high(), 0, 0.06, "inside by " + deep); }
  on("p").feetPosition = { x: 300, y: -50, z: 300 };
  for (let k = 0; k < 20; k++) fall();
  assert.ok(high() < -45, "a body put into the deep may be there for a while");
  for (let k = 0; k < 60; k++) fall();
  near(high(), 0, 0.03, "after falling for two seconds");
});

test("who stands in a cellar under the ground stays there", { skip }, async () => {
  const { run, on } = await play([{ ...floor, id: "cellar", primitive: { kind: "box", width: 20, height: 1, depth: 20 }, feetPosition: { x: 0, y: -21, z: 0 } }, person("p", 0, -20, 0)], flatLand());
  for (let k = 0; k < 150; k++) { on("p").velocity = { x: 0, y: on("p").velocity.y - 0.8, z: 0 }; run(1); }
  near(on("p").feetPosition.y, -20, 0.03);
});

test("before the start picture is gone, who stands on a floor whose shape still loads waits for it", { skip }, async () => {
  let isThere = false, tell = null;
  const box = { positions: Float32Array.from([-9, -1, -9, 9, -1, -9, 9, 0, -9, -9, 0, -9, -9, -1, 9, 9, -1, 9, 9, 0, 9, -9, 0, 9]), indices: Uint32Array.from([0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 3, 6, 2, 3, 7, 6, 0, 1, 5, 0, 5, 4, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5]), key: "stage" };
  const draw = { onModel(fn) { tell = fn; return () => {}; }, bounds: () => null, triangles: () => (isThere ? box : null) };
  const { run, on, world, physics } = await play([{ id: "stage", model: "cdn/stage.glb", physics: { body: "static", collider: "mesh" }, feetPosition: { x: 0, y: 5, z: 0 } }, person("p", 0, 5, 0)], { draw });
  physics.kit.drawn = false;
  const fall = () => { on("p").velocity = { x: 0, y: on("p").velocity.y - 0.8, z: 0 }; run(1); };
  for (let k = 0; k < 90; k++) fall();
  near(on("p").feetPosition.y, 5, 0.03, "while the floor loads");
  isThere = true; tell(world.row("stage"));
  for (let k = 0; k < 30; k++) fall();
  near(on("p").feetPosition.y, 5, 0.03, "on the floor");
  on("stage").feetPosition = { x: 100, y: 5, z: 0 }; physics.kit.drawn = true;
  for (let k = 0; k < 30; k++) fall();
  assert.ok(on("p").feetPosition.y < 3, "without a floor and after the start it falls");
});
