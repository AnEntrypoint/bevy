import test from "node:test";
import assert from "node:assert/strict";
import { start, main } from "../world/test/site.mjs";
import { animate } from "./tween.mjs";
import { sampleSpline, splineLength, projectToSpline } from "./spline.mjs";
import { findPath } from "./nav.mjs";
import { envAt } from "./env.mjs";
import * as vibe from "./vibe.mjs";
import * as voxels from "./voxels.mjs";
import * as FX from "./fx.mjs";

const near = (a, b, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);

test("animate moves numbers, steps, colours and waypoints; the same path replaces the older tween", async () => {
  const { world, player, run, on, faults } = await start({ places: main([{ id: "a", state: { v: 1 }, material: { color: "oklch(0.2 0 0)" }, feetPosition: { x: 0, y: 0, z: 0 } }]) }), ctx = world.pageContext(player);
  animate(ctx, "a", { "state.v": "+=9", "feetPosition.y": [0, 2, 0], "material.color": "oklch(0.8 0 0)" }, { duration: 1 });
  run(16);
  near(on("a").state.v, 5.5, 0.4);
  near(on("a").feetPosition.y, 2, 0.2);
  animate(ctx, on("a"), { "state.v": 100 }, { duration: 0.1 });
  run(20);
  assert.equal(on("a").state.v, 100);
  near(on("a").feetPosition.y, 0);
  assert.match(on("a").material.color, /^oklch\(0?\.8/);
  assert.equal(world.tweens.length, 0);
  assert.throws(() => animate(ctx, "a", { "material.color": "#ffffff" }, { duration: 1 }));
  animate(ctx, "a", { "rotation.yaw": 360 }, { duration: 0.5, loop: true });
  run(100);
  assert.equal(world.tweens.length, 1);
  assert.deepEqual(faults, []);
});

test("splines: length, sample, projection and a rider", async () => {
  const { world, player, run, on } = await start({ places: main([{ id: "road", feetPosition: { x: 0, y: 1, z: 0 }, spline: { kind: "road", cornerMode: "hard", points: [[0, 0, 0], [0, 0, -10], [10, 0, -10]] } }, { id: "cart", spline: { id: "road", at: 0.25 } }]) }), ctx = world.pageContext(player);
  near(splineLength(ctx, "road"), 20);
  assert.equal(splineLength(ctx, "cart"), 0);
  assert.equal(sampleSpline(ctx, "nothing", 0), null);
  const s = sampleSpline(ctx, "road", 5, { space: "distance" });
  near(s.position.z, -5); near(s.position.y, 1); near(s.tangent.z, -1);
  near(projectToSpline(ctx, "road", { x: 4, y: 0, z: -12 }).distance, 14);
  run(1);
  near(on("cart").feetPosition.z, -5);
  on("cart").spline.at = 0.75;
  run(1);
  near(on("cart").feetPosition.x, 5);
});

test("findPath walks round a hole in the ground", async () => {
  const { world, player } = await start({ places: main([], { terrain: { kind: "heightmap", generator: "g.js" } }), scripts: { "g.js": { heightAt: ({ x, z }) => (Math.abs(x) < 1 && z < 6 && z > -20 ? 5 : 0) } } }), ctx = world.pageContext(player);
  let out;
  for (let i = 0; i < 40; i++) { out = findPath(ctx, { x: -6, y: 0, z: 0 }, { x: 6, y: 0, z: 0 }, { radius: 0.4 }); if (!out.partial) break; }
  assert.equal(out.ok, true);
  assert.ok(Math.max(...out.points.map((p) => p.z)) >= 5.5);
  assert.ok(out.points.length < 12);
  near(out.points.at(-1).x, 6);
  assert.equal(envAt(ctx, [0, 0, 0]).water.depth, 0);
});

test("vibe: mini notation, scales, stacks and transforms", () => {
  const at = (p, n = 1) => vibe.reify(p).events(0, n).map((e) => [+e.at.toFixed(4), +e.length.toFixed(4), e.value]);
  assert.deepEqual(at("a b [c d]"), [[0, 0.3333, "a"], [0.3333, 0.3333, "b"], [0.6667, 0.1667, "c"], [0.8333, 0.1667, "d"]]);
  assert.deepEqual(at("a*2 ~"), [[0, 0.25, "a"], [0.25, 0.25, "a"]]);
  assert.deepEqual(at("<a b>", 3).map((e) => e[2]), ["a", "b", "a"]);
  assert.deepEqual(at("x(3,8)").map((e) => e[0]), [0, 0.375, 0.75]);
  assert.deepEqual(vibe.note("c4 e4").s("triangle").gain(0.5).events(0, 1).map((e) => e.value), [{ note: 60, s: "triangle", gain: 0.5 }, { note: 64, s: "triangle", gain: 0.5 }]);
  assert.deepEqual(vibe.scale("C4:major", [0, 2, 7]), [60, 64, 72]);
  assert.deepEqual(vibe.chord("Am7", 3), [57, 60, 64, 67]);
  assert.equal(vibe.stack(vibe.s("bd"), vibe.s("hh*4")).events(0, 1).length, 5);
  assert.equal(vibe.compile({ pattern: (ctx) => { ctx.setBpm(100); return vibe.s("bd").gain(ctx.params.g); } }, { g: 0.2 }).events(0, 1)[0].value.gain, 0.2);
});

test("voxel parts serialize one palette and can be stacked", () => {
  const a = voxels.part().fill({ from: [0, 0, 0], to: [1, 0, 1], material: "stone" }).set({ x: 0, y: 0, z: 0, material: null });
  const s = a.serialize();
  assert.deepEqual(s.palette, ["stone"]);
  assert.equal(s.voxels.length, 4);
  assert.deepEqual(s.bounds, [[0, 0, 0], [1, 0, 1]]);
  assert.equal(voxels.part().add(s, { at: [5, 0, 0] }).bounds()[0][0], 5);
});

test("an effect written as text is the effect written as code", () => {
  const text = FX.readProgram("fx\npop spark rate=20 on=disc(.5) v=up(2) life=1..2 acc=grav+drag(1) col=<2,1,.2> a=1>0 sz=.1..>.2 r=sprite(soft-disc,add)".replace("sz=.1..>.2", "sz=.1..0.2"));
  const code = FX.fx(FX.pop("spark", { spawn: { rate: 20, on: FX.disc({ r: 0.5 }) }, init: { v: FX.up(2) }, lifetime: [1, 2], accel: FX.gravity().add(FX.drag(1)), color: FX.vec3(2, 1, 0.2), alpha: FX.curve([0, 1], [1, 0]), size: FX.range(0.1, 0.2), render: FX.sprite({ texture: "soft-disc", blend: "add" }) }));
  assert.deepEqual(JSON.parse(JSON.stringify(text)), JSON.parse(JSON.stringify(code)));
  assert.throws(() => FX.readProgram("fx\npop a nonsense"), /effect line 2/);
  const marked = FX.readProgram("fx\npop spark rate=20 on=disc(.5) v=up(((3*3+4*4)^.5/1.5)~) life=1 col=<2,1,.2> r=sprite(soft-disc,add)"), written = FX.fx(FX.pop("spark", { spawn: { rate: 20, on: FX.disc({ r: 0.5 }) }, init: { v: FX.up(FX.node(3).mul(3).add(FX.node(4).mul(4)).pow(0.5).div(1.5).clamp01()) }, lifetime: 1, color: FX.vec3(2, 1, 0.2), render: FX.sprite({ texture: "soft-disc", blend: "add" }) }));
  assert.deepEqual(JSON.parse(JSON.stringify(marked)), JSON.parse(JSON.stringify(written)));
});
test("a curve between colours in brackets ends its value where the next key begins", () => {
  const read = (rest) => FX.readProgram("fx\npop soot rate=7 " + rest + " r=sprite(soft-disc,alpha)").pops[0];
  const mixed = read("col=(<.12,.02,.01>><.05,.03,.03>)*(.3+.7*flick(9,.9)) a=0>.08:.9>.7:.7>0 rot=spin(3)");
  const fade = FX.curve([0, FX.vec3(0.12, 0.02, 0.01)], [1, FX.vec3(0.05, 0.03, 0.03)]);
  const same = (one, two) => assert.deepEqual(JSON.parse(JSON.stringify(one)), JSON.parse(JSON.stringify(two)));
  same(mixed.color, fade.mul(FX.node(0.3).add(FX.node(0.7).mul(FX.flicker(9, 0.9)))));
  same(mixed.alpha, FX.curve([0, 0], [0.08, 0.9], [0.7, 0.7], [1, 0]));
  same(mixed.rotation, FX.spin(3));
  same(read("sz=$size*(.5>.25:1>.7:.72>.14) a=1").size, FX.attr("size").mul(FX.curve([0, 0.5], [0.25, 1], [0.7, 0.72], [1, 0.14])));
  same(read("col=((<1,0,0>><0,1,0>)*2>.5:<0,0,1>><1,1,1>) a=1").color.keys.map((key) => key[0]), [0, 0.5, 1]);
  const lit = FX.readProgram("fx\npop halo n=1 sz=1 r=light((<1,0,0>><0,1,0>)*2,30>0,12)").pops[0].render[0];
  assert.deepEqual([lit.color.k, lit.intensity.k, lit.radius.v], ["call", "curve", 12]);
});

test("a builtin and a sink answer to their long names too", () => {
  const same = (long, short) => assert.deepEqual(FX.readProgram("fx\npop one n=1 " + long), FX.readProgram("fx\npop one n=1 " + short));
  same("v=sphereDir() pos=circle() acc=gravity()+buoyancy(2) col=<1,1,1>*firelight(1.2,2) a=flicker(8,.2) sz=floorHeight()", "v=sdir() pos=ci() acc=grav()+buoy(2) col=<1,1,1>*fire(1.2,2) a=flick(8,.2) sz=floorh()");
  same("a=envelope(0>.2:80>1.7:0) sz=$size.normalize.length.smoothstep(0,1)", "a=env(0>.2:80>1.7:0) sz=$size.norm.len.smooth(0,1)");
  same("r=ribbon(.5,.05,12)", "r=rib(.5,.05,12)");
  same("floor=bounce(.05)", "floor=bounce bounce=.05");
  same("collide=bounce(.3)", "collide=bounce bounce=.3");
});
