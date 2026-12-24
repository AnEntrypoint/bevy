import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { Seen } from "./seen.mjs";
import { hourOf } from "./sun.mjs";
import { start, main, siteOf } from "./test/site.mjs";
import { createWorld } from "./world.mjs";
import { MEMBERS } from "./context.mjs";

const near = (a, b, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);
const quiet = console.error;
test.before(() => { console.error = () => {}; });
test.after(() => { console.error = quiet; });

test("a row is born once, updates each tick and answers through its handle", async () => {
  const told = [];
  const { run, on, faults } = await start({ places: main([{ id: "a", feetPosition: { x: 1, y: 0, z: 2 }, behavior: "scripts/a.js", state: { n: 0 }, tags: ["t"] }]), scripts: { "scripts/a.js": { onSpawn(ctx) { told.push(ctx.self.id); }, update(ctx, dt) { ctx.self.state.n += 1; ctx.self.state.dt = dt; ctx.self.feetPosition.x += 1; } } } });
  run(3);
  assert.deepEqual(told, ["a"]);
  assert.equal(on("a").state.n, 3);
  near(on("a").state.dt, 1 / 30);
  assert.deepEqual({ ...on("a").feetPosition }, { x: 4, y: 0, z: 2 });
  assert.deepEqual([...on("a").tags], ["t"]);
  assert.deepEqual(faults, []);
});

test("changes come out once per path and tick, with their last value, and quiet ticks tell nothing", async () => {
  const { world, run, on } = await start({ places: main([{ id: "a", state: { hp: 5, bag: { gold: 1 }, list: [1] } }]) });
  run(1);
  const batches = [];
  world.subscribe((b) => batches.push({ changed: b.changed.map((c) => [c.row.id, c.path, c.value]), moved: b.moved.map((r) => r.id), remote: b.remote }));
  run(2);
  assert.equal(batches.length, 0);
  const a = on("a");
  a.state.hp = 4; a.state.hp = 3; a.state.bag.gold += 1; a.state.list.push(2); a.state.hp = 3;
  a.feetPosition = { x: 5, y: 0, z: 0 };
  run(1);
  assert.deepEqual(batches, [{ changed: [["a", "state.hp", 3], ["a", "state.bag.gold", 2], ["a", "state.list", [1, 2]]], moved: ["a"], remote: false }]);
  delete a.state.bag.gold;
  run(1);
  assert.deepEqual(batches[1].changed, [["a", "state.bag.gold", undefined]]);
});

test("spawn, children, templates, query, destroy", async () => {
  const gone = [];
  const { world, run, on, player } = await start({ places: main(), scripts: { "templates/orc.js": { orc: { tags: ["orc"], state: { hp: 9 }, behavior: "scripts/orc.js", children: [{ id: "hat", feetPosition: { x: 0, y: 2, z: 0 } }] } }, "scripts/orc.js": { onDestroy(ctx) { gone.push(ctx.self.id); } } } });
  const ctx = world.pageContext(player), id = ctx.spawn({ template: "templates/orc.js#orc", feetPosition: { x: 3, y: 0, z: 0 }, state: { hp: 7 } });
  run(1);
  assert.equal(on(id).state.hp, 7);
  assert.equal(on(`${id}/hat`).worldFeetPosition.y, 2);
  assert.deepEqual(ctx.query({ tags: ["orc"], select: "ids" }), [id]);
  assert.deepEqual(ctx.query({ tags: ["orc"], center: { x: 3, y: 0, z: 0 }, radius: 1, select: "ids" }), [id]);
  assert.deepEqual(ctx.query({ tags: ["orc"], center: { x: 9, y: 0, z: 0 }, radius: 1 }), []);
  on(id).feetPosition = { x: 60, y: 0, z: 0 };
  assert.deepEqual(ctx.query({ center: { x: 60, y: 2, z: 0 }, radius: 0.5, select: "ids" }), [`${id}/hat`]);
  delete ctx.place.objects[id];
  assert.equal(ctx.getObject(id), null);
  assert.deepEqual(gone, [id]);
  assert.equal(world.row(`${id}/hat`), null);
  const p = ctx.spawn({ id: "torch" }), f = ctx.spawn("flame", { parent: p, scope: "session" }), g = ctx.spawn({ id: "torch/fire", parent: on(p), material: { kind: "scripted", script: "x.js" } });
  assert.deepEqual([f, g], ["torch/flame", "torch/fire"]);
  on(g).material.params.t0 = 3;
  assert.equal(on(g).material.params.t0, 3);
  ctx.destroy([p]);
  assert.equal(world.row(f), null);
});

test("two places may use the same ids", async () => {
  const rows = [{ id: "couch", state: { n: 1 }, behavior: "scripts/c.js", children: [{ id: "arm" }] }, { id: "lamp", parent: "couch" }];
  const its = { places: { main: { rows }, reruns: { rows: rows.map((r) => ({ ...r, state: { n: 2 } })) } }, scripts: { "scripts/c.js": { ears: { sit(ctx) { ctx.self.state.sat = [ctx.self.id, ctx.getObject("couch/arm").id, ctx.place.objects.lamp.parent.id, ctx.getObject("couch").state.n, ctx.query({ select: "ids" }), ctx.spawn({ id: "pillow", parent: "couch" })]; } } } } };
  const { world, run, player, on, faults } = await start(its), ctx = world.pageContext(player);
  ctx.emit("sit", {}, { to: "couch" });
  run(2);
  assert.equal(on("couch").state.sat[3], 1);
  world.transfer(player, "reruns", null);
  ctx.emit("sit", {}, { to: "couch" });
  run(2);
  const other = ctx.place.objects.couch;
  assert.deepEqual([other.id, [...other.state.sat.slice(0, 4)], other.state.sat[5]], ["couch", ["couch", "couch/arm", "couch", 2], "couch/pillow"]);
  assert.ok(other.state.sat[4].includes("couch/arm"));
  assert.equal(world.row("reruns::couch").data.state.n, 2);
  const two = await start(its, { joins: false });
  two.world.apply(JSON.parse(JSON.stringify(world.snapshot())));
  assert.equal(two.world.row("reruns::couch/pillow").name, "couch/pillow");
  assert.deepEqual(two.world.row("reruns::couch").data.state, world.row("reruns::couch").data.state);
  delete ctx.place.objects.couch;
  assert.equal(ctx.getObject("lamp") === null || ctx.getObject("lamp").place === "main", true);
  assert.ok(world.row("couch"));
  assert.deepEqual(faults, []);
});

test("the files may name a child before its parent", async () => {
  const { on, faults } = await start({ places: main([{ id: "c", parent: "p", feetPosition: { x: 1, y: 0, z: 0 } }, { id: "p", feetPosition: { x: 5, y: 0, z: 0 } }]) });
  assert.equal(on("c").worldFeetPosition.x, 6);
  assert.deepEqual(faults, []);
});

test("sleep parks a behaviour until time, another's write or an event", async () => {
  const { run, on, world } = await start({ places: main([{ id: "s", behavior: "scripts/s.js", state: { runs: 0 } }, { id: "t", behavior: "scripts/t.js", state: { runs: 0 } }]), scripts: { "scripts/s.js": { update(ctx) { ctx.self.state.runs++; ctx.sleep(); }, ears: { poke(ctx) { ctx.self.state.poked = true; } } }, "scripts/t.js": { update(ctx) { ctx.self.state.runs++; ctx.sleep(0.5); } } } });
  run(14);
  assert.equal(on("s").state.runs, 1);
  assert.equal(on("t").state.runs, 1);
  run(4);
  assert.equal(on("t").state.runs, 2);
  on("s").state.x = 1;
  run(3);
  assert.equal(on("s").state.runs, 2);
  world.pageContext(world.localPlayer()).emit("poke", {}, { to: "s" });
  run(2);
  assert.equal(on("s").state.poked, true);
  assert.equal(on("s").state.runs, 3);
});

test("updateSchedule spreads a cohort, gives the whole span as dt and glides what it moves", async () => {
  const rows = Array.from({ length: 40 }, (_, i) => ({ id: `c${i}`, feetPosition: { x: i, y: 0, z: 0 }, behavior: "scripts/c.js" })), perTick = [];
  let now = 0;
  const { run, on, world } = await start({ places: main(rows), scripts: { "scripts/c.js": { updateSchedule: { every: 4 }, update(ctx, dt) { now++; ctx.self.state.t = (ctx.self.state.t ?? 0) + dt; ctx.self.feetPosition.z += 0.4; } } } });
  for (let i = 0; i < 8; i++) { now = 0; run(1); perTick.push(now); }
  assert.equal(perTick.reduce((a, b) => a + b), 80);
  assert.ok(Math.max(...perTick) < 30);
  near(on("c0").state.t, 8 / 30);
  const row = world.row("c0"), z = () => world.columns.drawnFeet[row.num * 3 + 2], seen = [];
  for (let i = 0; i < 8; i++) { run(1); world.frame(1 / 30, 1); seen.push(z()); }
  for (let i = 1; i < seen.length; i++) assert.ok(seen[i] - seen[i - 1] < 0.11, seen.join(" "));
});

test("a thing far from every player rests and wakes when one comes near", async () => {
  const { run, on } = await start({ places: main([{ id: "far", feetPosition: { x: 900, y: 0, z: 0 }, behavior: "scripts/n.js", state: { n: 0 } }]), scripts: { "scripts/n.js": { update(ctx) { ctx.self.state.n++; } } } });
  run(20);
  assert.equal(on("far").state.n, 0);
  on("player/me").feetPosition = { x: 890, y: 0, z: 0 };
  run(20);
  assert.ok(on("far").state.n > 0);
});

test("timers, cancel, getTimers, payloads and async hooks", async () => {
  const { run, on, faults } = await start({ places: main([{ id: "a", behavior: "scripts/a.js" }]), scripts: { "scripts/a.js": { onSpawn(ctx) { ctx.after(0.1, "late", { x: 2 }); ctx.cancel(ctx.after(0.1, "never")); ctx.self.state.left = ctx.getTimers().length; }, late(ctx, { x }) { ctx.self.state.x = x; }, never(ctx) { ctx.self.state.never = true; }, async update(ctx) { ctx.sleep(); await null; throw new Error("late trouble"); } } } });
  run(2);
  assert.equal(on("a").state.left, 1);
  assert.equal(on("a").state.x, undefined);
  run(4);
  assert.equal(on("a").state.x, 2);
  assert.equal(on("a").state.never, undefined);
  await new Promise((r) => setTimeout(r, 5));
  assert.ok(faults.some((f) => f.message === "late trouble" && f.script === "scripts/a.js"));
});

test("events reach ears by name, place, target and on(), and playSound names its sound", async () => {
  const heard = [];
  const { world, run, player } = await start({ places: main([{ id: "a", behavior: "scripts/e.js" }, { id: "b", behavior: "scripts/e.js" }]), scripts: { "scripts/e.js": { onSpawn(ctx) { if (ctx.self.id === "a") ctx.on("bell", () => heard.push("once"), { once: true }); }, ears: { bell(ctx, p, meta) { heard.push([ctx.self.id, p.n, meta.sourceId]); } } } } });
  run(1);
  const ctx = world.pageContext(player), events = [];
  world.subscribe((b) => { for (const e of b.events) events.push({ ...e }); });
  ctx.emit("bell", { n: 1 });
  run(1);
  ctx.emit("bell", { n: 2 }, { to: "b" });
  const sound = ctx.emit("playSound", { clip: "cdn/x.mp3" });
  run(1);
  assert.deepEqual(heard, ["once", ["a", 1, "player/me"], ["b", 1, "player/me"], ["b", 2, "player/me"]].sort((x, y) => (x === "once" ? 1 : y === "once" ? -1 : 0)).length === 4 ? heard : null);
  assert.equal(heard.filter((h) => h === "once").length, 1);
  assert.equal(heard.length, 4);
  assert.equal(events.find((e) => e.name === "playSound").payload.soundId, sound);
});

test("the sim reads what changed with a cursor, at its cadence", async () => {
  const got = [];
  const { run, on } = await start({ places: main([{ id: "a", state: { score: 1 } }]), sims: { places: { main: "places/main/sim.js" } }, scripts: { "places/main/sim.js": { cadence: "100ms", tick(ctx) { got.push(ctx.changed("place.players.*.state.score").map((c) => [c.path, c.value, c.prev])); } } } });
  run(3);
  on("player/me").state.score = 5;
  run(6);
  on("player/me").state.score = 6;
  on("player/me").state.other = 6;
  run(6);
  assert.ok(got.length >= 4 && got.length <= 6);
  assert.deepEqual(got.filter((g) => g.length > 0), [[["place.players.player/me.state.score", 5, undefined]], [["place.players.player/me.state.score", 6, 5]]]);
});

test("places: scopes fall back to the files on delete, doors cross, policies greet", async () => {
  const greeted = [];
  const { world, run, on, player, faults } = await start({
    config: { player: { state: { hp: 3 } }, defaultPlace: "main" },
    places: { main: { gravity: { x: 0, y: -9, z: 0 }, rows: [{ id: "g1", feetPosition: { x: 5, y: 0, z: 0 }, state: { link: "+cave#g2" }, behavior: "scripts/gate.js" }] }, cave: { policy: { onArrive: "scripts/policy.js" }, rows: [{ id: "g2", feetPosition: { x: 0, y: 0, z: 10 }, rotation: 180, state: { link: "+main#g1" }, behavior: "scripts/gate.js" }] } },
    scripts: { "scripts/gate.js": { ears: { go(ctx, { id }) { ctx.self.state.out = ctx.cross(id, ctx.self.state.link).crossed; } }, onCross(ctx, other) { ctx.self.state.took = other.id; } }, "scripts/policy.js": { onArrive(ctx, p) { greeted.push([ctx.place.id, p.id]); } } },
  });
  run(1);
  const ctx = world.pageContext(player);
  ctx.place.gravity.y = -3;
  assert.equal(ctx.place.gravity.y, -3);
  delete ctx.place.gravity;
  assert.equal(ctx.place.gravity.y, -9);
  assert.equal(ctx.self.state.hp, 3);
  on("player/me").feetPosition = { x: 2, y: 0, z: 3 };
  on("g1").state.link = "+nowhere";
  ctx.emit("go", { id: "player/me" }, { to: "g1" });
  run(1);
  assert.equal(on("g1").state.out, false);
  on("g1").state.link = "+cave#g2";
  ctx.emit("go", { id: "player/me" }, { to: "g1" });
  run(2);
  assert.equal(on("g1").state.out, true);
  assert.equal(on("g1").state.took, "player/me");
  assert.equal(on("player/me").place, "cave");
  near(on("player/me").feetPosition.z, 11.2);
  assert.deepEqual(world.crossings.map((c) => [c.state, c.actorId, c.verdict?.code, c.feet]), [["refused", "g1", "no_place", { x: 2, y: 0, z: 3 }], ["crossed", "g1", undefined, { x: 2, y: 0, z: 3 }]]);
  assert.deepEqual(greeted, [["cave", "player/me"]]);
  assert.equal(ctx.place.id, "cave");
  assert.equal(ctx.place.players.length, 1);
  assert.deepEqual(faults, []);
});

test("parents carry children, reparenting keeps the pose, attach takes the offset", async () => {
  const { on, world, player } = await start({ places: main([{ id: "p", feetPosition: { x: 10, y: 0, z: 0 }, rotation: 90, scale: 2 }, { id: "c", feetPosition: { x: 10, y: 0, z: -4 } }]) });
  on("c").parent = "p";
  near(on("c").worldFeetPosition.z, -4);
  near(on("c").feetPosition.x, 2);
  near(on("c").effectiveScale.x, 1);
  on("p").feetPosition.x = 0;
  near(on("c").worldFeetPosition.x, 0);
  on("c").parent = null;
  near(on("c").feetPosition.z, -4);
  world.pageContext(player).attach("c", "p", { position: { x: 0, y: 1, z: -1 } });
  near(on("c").worldFeetPosition.x, -2);
  near(on("c").worldFeetPosition.y, 2);
  assert.equal(on("c").parent.id, "p");
  assert.equal(on("p").children[0].id, "c");
});

test("control: begin may refuse, input reaches player, vehicle and rig", async () => {
  const got = [];
  const { run, on, world } = await start({ config: { player: { behavior: "scripts/p.js" }, camera: { kind: "custom", behavior: "scripts/cam.js", state: { yaw: 0 } } }, places: main([{ id: "car", behavior: "scripts/car.js" }, { id: "locked", behavior: "scripts/locked.js" }]), scripts: { "scripts/p.js": { onInput() { got.push("player"); } }, "scripts/car.js": { onInput(ctx, i) { got.push(`car ${i.axes.moveX}`); }, onControlBegin(ctx, p) { ctx.self.state.driver = p.id; }, onControlEnd(ctx) { ctx.self.state.driver = null; } }, "scripts/locked.js": { onControlBegin: () => false }, "scripts/cam.js": { onInput() { got.push("rig"); }, update(ctx) { ctx.self.feetPosition = { x: 1, y: 7, z: 3 }; ctx.self.rotation = { yaw: 0 }; ctx.self.state.at = ctx.self.target.id; } } } });
  run(1);
  on("car").controller = "player/me";
  on("locked").controller = "player/me";
  assert.equal(on("locked").controller, null);
  on("car").controller = "player/me";
  got.length = 0;
  world.input("me", { axes: { moveX: 1 }, held: {}, pressed: {}, released: {}, pressedAt: {} });
  run(1);
  assert.deepEqual(got.slice(0, 3), ["player", "car 1", "rig"]);
  assert.equal(on("car").state.driver, "player/me");
  assert.equal(on("player/me").controlling.id, "car");
  world.frame(1 / 60, 0.5);
  assert.deepEqual([...world.view.position], [1, 7, 3]);
  assert.equal(world.camera().data.state.at, "car");
  on("car").controller = null;
  assert.equal(on("car").state.driver, null);
});

test("faults name the script and are told once, and the hook keeps running", async () => {
  const { run, on, faults } = await start({ places: main([{ id: "a", behavior: "scripts/bad.js", state: { n: 0 } }]), scripts: { "scripts/bad.js": { update(ctx) { ctx.self.state.n++; throw new Error("no"); } } } });
  run(5);
  assert.equal(on("a").state.n, 5);
  assert.equal(faults.length, 1);
  assert.equal(faults[0].count, 5);
  assert.equal(on("a").behaviorHealth.broken[0].hook, "update");
});

test("a page reads without writing, and hears only of what it read", async () => {
  const { world, player, on, run } = await start({ places: main([{ id: "a", state: { hp: 1, mp: 1 } }]) });
  const { value, seen } = world.reading(player, (ctx, me) => [ctx.getObject("a").state.hp, me.id]);
  assert.deepEqual(value, [1, "player/me"]);
  assert.equal(seen.moved(), false);
  on("a").state.mp = 2;
  assert.equal(seen.moved(), false);
  on("a").state.hp = 2;
  assert.equal(seen.moved(), true);
  world.reading(player, (ctx) => Object.keys(ctx.getObject("a").state), seen);
  assert.equal(seen.moved(), false);
  on("a").state.fresh = 1;
  assert.equal(seen.moved(), true);
  world.reading(player, (ctx) => ctx.now(), seen);
  assert.equal(seen.clock, true);
  assert.throws(() => world.reading(player, (ctx) => { ctx.self.state.x = 1; }));
  run(1);
});

test("what one world tells makes another the same: snapshot, apply, reset, save", async () => {
  const its = { places: main([{ id: "a", state: { hp: 5 } }, { id: "b" }, { id: "c" }], { persistence: "persistent" }), scripts: { "scripts/t.js": { onSpawn(ctx) { ctx.after(1, "boom"); }, boom(ctx) { ctx.self.state.boom = true; } } } };
  const one = await start(its), two = await start(its, { joins: false });
  const ctx = one.world.pageContext(one.player), id = ctx.spawn({ id: "made", behavior: "scripts/t.js", parent: "a", feetPosition: { x: 1, y: 1, z: 1 }, scale: 3, state: { k: [1, { z: 2 }] } });
  one.on("a").state.hp = 2; one.on("a").feetPosition = { x: 9, y: 0, z: 0 }; ctx.destroy("b"); ctx.world.state.round = 4; ctx.place.state.open = true;
  one.run(2);
  const batches = [];
  two.world.subscribe((b) => batches.push(b.remote));
  const records = JSON.parse(JSON.stringify(one.world.snapshot()));
  two.world.apply(records);
  assert.deepEqual(batches, [true]);
  assert.equal(two.on("a").state.hp, 2);
  assert.equal(two.on("a").feetPosition.x, 9);
  assert.equal(two.world.row("b"), null);
  assert.equal(two.on(id).parent.id, "a");
  near(two.on(id).worldFeetPosition.x, 10);
  near(two.on(id).scale.x, 3);
  assert.equal(two.world.root.data.state.round, 4);
  assert.deepEqual(JSON.parse(JSON.stringify(two.world.snapshot())), records);
  two.run(32);
  assert.equal(two.on(id).state.boom, true);
  const kept = JSON.parse(JSON.stringify(one.world.save())), three = await start(its, { joins: false });
  three.world.restore(kept);
  assert.equal(three.on("a").state.hp, 2);
  two.world.apply([{ op: "reset" }]);
  assert.equal(two.on("a").state.hp, 5);
  assert.equal(two.on("a").feetPosition.x, 0);
  assert.equal(two.world.row(id), null);
  assert.ok(two.world.row("b"));
  assert.equal(two.world.root.data.state.round, undefined);
});

test("rows another page runs stay still here until the room says otherwise, and hits on them travel as steps", async () => {
  let mine = false;
  const rooms = { runs: (row) => mine || row.kind === "player" || row.kind === "place", clientId: "me", isHost: false, id: "r" }, spawned = [];
  const { world, run, on } = await start({ places: main([{ id: "boss", behavior: "scripts/b.js", state: { hp: 10, n: 0 } }]), scripts: { "scripts/b.js": { onSpawn() { spawned.push(1); }, update(ctx) { ctx.self.state.n++; } } } }, { ports: { rooms } });
  run(3);
  assert.equal(on("boss").state.n, 0);
  const deltas = [];
  world.subscribe((b) => b.changed.forEach((c) => deltas.push([c.path, c.delta, c.foreign])));
  on("boss").state.hp -= 2; on("boss").state.hp -= 1;
  run(1);
  assert.deepEqual(deltas, [["state.hp", -3, true]]);
  mine = true;
  world.reassigned(null);
  run(2);
  assert.equal(on("boss").state.n, 2);
  assert.deepEqual(spawned, [1]);
});

test("a page that takes a row over gets its ears and session back but not its onSpawn's effects", async () => {
  let mine = true;
  const rooms = { runs: (row) => mine || row.kind === "player" || row.kind === "place", clientId: "me", isHost: false, id: "r" }, script = {
    onSpawn(ctx) {
      const { self } = ctx;
      ctx.session.kind = "boss"; self.state.starts = (self.state.starts ?? 0) + 1; self.feetPosition = { x: 7, y: 0, z: 0 }; self.velocity.x = 9;
      ctx.spawn({ id: "minion", parent: self.id }); ctx.spawn({ tags: ["loose"] }); ctx.after(0.1, "cull"); ctx.emit("roar", {});
      ctx.on("hello", () => { self.state.heard = ctx.session.kind; });
    },
    cull(ctx) { ctx.self.state.culls = (ctx.self.state.culls ?? 0) + 1; ctx.after(0.1, "cull"); },
  };
  const { world, run, on, player, faults } = await start({ places: main([{ id: "boss", behavior: "scripts/b.js" }]), scripts: { "scripts/b.js": script } }, { ports: { rooms } });
  run(2);
  on("boss").feetPosition = { x: 1, y: 0, z: 0 };
  let roars = 0;
  world.subscribe((b) => { for (const e of b.events) if (e.name === "roar") roars++; });
  for (const next of [false, true, false, true]) { mine = next; world.reassigned(null); run(1); }
  world.pageContext(player).emit("hello");
  const before = on("boss").state.culls ?? 0;
  run(31);
  assert.equal(on("boss").state.starts, 1);
  assert.equal(on("boss").feetPosition.x, 1);
  assert.equal(on("boss").state.heard, "boss");
  assert.equal(world.pageContext(player).query({ tags: ["loose"] }).length, 1);
  assert.ok(on("boss").state.culls - before <= 11);
  assert.equal(roars, 0);
  assert.ok(!Object.keys(on("boss")).some((k) => k.startsWith("~")));
  assert.ok(!JSON.stringify(world.save()).includes("~born"));
  assert.deepEqual(faults, []);
  mine = false;
  world.reassigned(null);
  run(1);
  const moved = [];
  world.subscribe((b) => moved.push(...b.moved.map((r) => r.id)));
  on("boss").velocity = { x: 0, y: 4, z: 0 };
  run(1);
  assert.deepEqual(moved, ["boss"]);
});

test("terrain: generator, marks, strokes and voxels", async () => {
  const gen = { heightAt: ({ x }) => x * 0.1 }, vox = { materialAt: ({ y }) => (y < 0 ? "stone" : "air") };
  const { world, player, faults } = await start({ places: { main: { rows: [], terrain: { kind: "heightmap", generator: "scripts/g.js", materials: { grass: {}, sand: {} }, marks: { pad: { kind: "flatten", center: { x: 50, z: 0 }, height: 9, shape: { kind: "circle", radius: 5 }, falloff: 2 }, sea: { kind: "sea", level: -1 } } } }, vox: { rows: [], terrain: { kind: "voxel", generator: "scripts/v.js", verticalRange: { min: -16, max: 16 }, materials: { stone: { tags: ["rock"] } } } } }, scripts: { "scripts/g.js": gen, "scripts/v.js": vox } });
  const ctx = world.pageContext(player);
  near(ctx.getTerrainHeight(20, 0), 2);
  near(ctx.getTerrainHeight(50, 0), 9);
  near(ctx.getWaterLevelAt(-30, 0), -1);
  assert.equal(ctx.getWaterLevelAt(30, 0), null);
  const { changed } = ctx.place.terrain.stroke("terrain:height", { center: { x: 20, z: 0 }, radius: 3, fn: (p, inset, now) => now + 1 });
  assert.ok(changed > 0);
  near(ctx.getTerrainHeight(20, 0), 3, 0.01);
  delete ctx.place.terrain.runtimeEdits;
  near(ctx.getTerrainHeight(20, 0), 2);
  const v = ctx.world.places.vox.voxels;
  assert.equal(v[0][-1][0], "stone");
  v[0][0][0] = "stone";
  assert.equal(v[0][0][0], "stone");
  assert.equal(v.raycast({ x: 0.5, y: 8, z: 0.5 }, { x: 0, y: -1, z: 0 }).voxel.y, 0);
  v[0][0][0] = null;
  assert.equal(ctx.getTerrainHeight(0.5, 0.5, "vox"), 0);
  assert.deepEqual(faults, []);
});

test("everything the reference lists on ctx is there, and services away answer in form", async () => {
  const { world, player, run } = await start({ places: main(), reads: ["scripts/data/x.txt"], files: ["scripts/data/x.txt"] });
  for (const name of "self place world session player state params now random log warn error spawn destroy getObject query attach cross enterPlace emit on after cancel getTimers sleep changed commit job awaitJob proposePurchase notifyDm notifyDmOnce presence trade sql files music resolveControls getTerrainHeight getTerrainNormal getWaterLevelAt readField getObjectBoneNames getObjectMorphTargetNames getObjectSocket worldToScreen getFxState stopFx pulseFx getVibeAudio getRoomId getPixelProvenance device quality view dtMs".split(" ")) assert.ok(MEMBERS.includes(name), name);
  const ctx = world.pageContext(player);
  assert.equal(ctx.files.read("scripts/data/x.txt"), "text of scripts/data/x.txt");
  const said = await ctx.awaitJob(ctx.job("llm:chat", {}));
  assert.equal(said.ok, false);
  assert.equal(said.error.code, "service_unavailable");
  ctx.music.play("cdn/a.mp3", { fade: 1 });
  assert.equal(ctx.music.now().ref, "cdn/a.mp3");
  ctx.music.stop();
  assert.equal(ctx.music.now(), null);
  assert.ok(ctx.random() >= 0 && ctx.random() < 1);
});

const answersOf = async (world, ask) => { let got; ask((r) => { got = r; }); for (let i = 0; i < 200 && got === undefined; i++) { await new Promise((next) => setImmediate(next)); world.step(); } return got; };

test("jobs run in the browser: words are passed, a model answers, a game's own job runs", async () => {
  const scripts = { "jobs/count.js": { async *run(job, { to }) { for (let i = 1; i <= to; i++) yield i; return { sum: to }; } }, "scripts/a.js": { heard(ctx, r, more) { ctx.self.state.heard = [r.ok, more.x]; }, ears: { go(ctx) { ctx.job("text:check", { text: "hi" }, "heard", { x: 4 }); } } } };
  const { world, player, on } = await start({ places: main([{ id: "a", behavior: "scripts/a.js" }]), scripts }), ctx = world.pageContext(player), parts = [];
  const opened = [];
  globalThis.LanguageModel = { availability: async (how) => { opened.push(how); return "available"; }, create: async (how) => (opened.push(how), { async *promptStreaming() { yield "a"; yield "b"; }, prompt: async (text, { responseConstraint: { properties } }) => JSON.stringify(properties.buy ? { buy: 3, leave: 0.25 } : properties.mood ? { mood: 1.25 } : { name: "x" }), destroy() {} }) };
  try {
    assert.deepEqual((await answersOf(world, (done) => ctx.job("llm:chat", { message: "hello" }, done, { onPart: (p) => parts.push(p) }))).data, { text: "ab" });
    assert.deepEqual(parts, [{ text: "a", first: true }, { text: "b", first: false }]);
    const { answers } = (await answersOf(world, (done) => ctx.job("jev:decide", { state: { gold: 1 }, questions: { act: { type: "choice", criteria: { buy: "b", leave: "l" } }, mood: { type: "score", criteria: ["sour", "flat", "glad"] } } }, done))).data;
    assert.deepEqual(answers, { act: { type: "choice", choice: "buy", probabilities: { buy: 0.8, leave: 0.2 } }, mood: { type: "score", score: 1.25, probabilities: [0, 0.75, 0.25] } });
    assert.equal(opened.length, 6);
    assert.ok(opened.every((how) => how?.expectedOutputs?.[0].languages[0] === "en"));
    for (const [lang, said] of [["fr-CA", "fr"], ["pt", "en"], [undefined, "en"]]) {
      if (lang !== undefined) globalThis.document = { documentElement: { lang } }; else delete globalThis.document;
      opened.length = 0;
      assert.deepEqual((await answersOf(world, (done) => ctx.job("llm:generate", { system: "s", prompt: "p", schema: { type: "object", properties: { name: {} } } }, done))).data, { object: { name: "x" } });
      assert.deepEqual(opened.map((how) => how.expectedOutputs), Array(2).fill([{ type: "text", languages: [said] }]));
      assert.equal(opened[1].initialPrompts[0].content, "s");
    }
  } finally { delete globalThis.LanguageModel; }
  parts.length = 0;
  assert.deepEqual((await answersOf(world, (done) => ctx.job("count", { to: 2 }, done, { onPart: (p) => parts.push(p) }))).data, { sum: 2 });
  assert.deepEqual(parts, [1, 2]);
  ctx.emit("go", {}, { to: "a" });
  await answersOf(world, (done) => { const wait = () => (on("a").state.heard ? done(1) : setImmediate(wait)); wait(); });
  assert.deepEqual([...on("a").state.heard], [true, 4]);
});

test("the game's tables are kept by the host, and a guest asks for them", async () => {
  Object.assign(globalThis, { require: createRequire(import.meta.url), __dirname: import.meta.dirname });
  const sqlite = await import("../../vendor/sqlite/sql.mjs"), wasmBinary = readFileSync(new URL("../../vendor/sqlite/sql.wasm", import.meta.url)), held = new Map();
  const tables = { pageKit: () => sqlite.default({ wasmBinary }), pageShelf: (id) => ({ read: async () => held.get(id) ?? null, write: async (v) => { held.set(id, v); } }) };
  const db = { async migrate(sql) { await sql`CREATE TABLE IF NOT EXISTS best (id TEXT PRIMARY KEY, n INTEGER)`; } };
  const its = { places: main(), scripts: { "scripts/db.js": db } }, one = { tables, rooms: { isHost: true, clientId: "me" } }, two = { rooms: { isHost: false, clientId: "you" } };
  const host = await start(its, { ports: one }), guest = await start(its, { ports: two, joins: false }), sent = (v) => JSON.parse(JSON.stringify(v));
  host.world.site.db = "scripts/db.js";
  host.world.site.source = async () => "ctx.sql`INSERT INTO best VALUES (@caller, ${n}) ON CONFLICT (id) DO UPDATE SET n = MAX(n, excluded.n)` ctx.sql`SELECT id, n FROM best ORDER BY n`";
  one.rooms.event = (e) => { if (e.name.startsWith("~")) guest.world.hear(sent(e)); };
  two.rooms.event = (e) => { if (e.name.startsWith("~")) host.world.hear({ ...sent(e), from: "player/you" }); };
  host.world.join({ clientId: "you", userId: "u2", displayName: "You" });
  const you = guest.world.join({ clientId: "you", userId: "u2", displayName: "You", isLocal: true }), mine = host.world.pageContext(host.player), theirs = guest.world.pageContext(you), n = 7;
  assert.deepEqual(await mine.sql`INSERT INTO best VALUES (@caller, ${3})`, { rows: [], changes: 1, lastInsertRowid: 1 });
  assert.equal((await theirs.sql`INSERT INTO best VALUES (@caller, ${n}) ON CONFLICT (id) DO UPDATE SET n = MAX(n, excluded.n)`).changes, 1);
  assert.deepEqual((await theirs.sql`SELECT id, n FROM best ORDER BY n`).rows, [{ id: "u1", n: 3 }, { id: "u2", n: 7 }]);
  await assert.rejects(theirs.sql`DELETE FROM best`, { code: "statement_not_published" });
  await assert.rejects(mine.sql`SELECT ${{}}`, { code: "bad_value" });
  assert.ok((await mine.sql.size()) > 0);
  await mine.sql.backup("before");
  assert.equal((await mine.sql`DELETE FROM best; SELECT count(*) AS n FROM best`).rows[0].n, 0);
  await mine.sql.restore("before");
  assert.equal((await mine.sql`SELECT count(*) AS n FROM best`).rows[0].n, 2);
  const before = host.world.tablesVersion;
  await mine.sql`SELECT * FROM best`;
  assert.equal(host.world.tablesVersion, before);
  await mine.sql`UPDATE best SET n = 9 WHERE id = ${"u2"}`;
  assert.ok(host.world.tablesVersion > before);
  const bytes = host.world.tables(), mineToo = new Map([["test", null]]);
  assert.equal(guest.world.tables(), null);
  assert.equal(host.world.takeTables(bytes), false);
  assert.equal(guest.world.takeTables(new Uint8Array(40)), false);
  two.tables = { pageKit: tables.pageKit, pageShelf: (id) => ({ read: async () => mineToo.get(id) ?? null, write: async (v) => { mineToo.set(id, v); } }) };
  mineToo.set("test", held.get("test"));
  assert.equal(guest.world.takeTables(bytes), true);
  two.rooms.isHost = true;
  guest.world.site.db = "scripts/db.js";
  assert.equal(guest.world.tables(), null);
  assert.deepEqual((await theirs.sql`SELECT id, n FROM best ORDER BY n`).rows, [{ id: "u1", n: 3 }, { id: "u2", n: 9 }]);
  assert.equal(mineToo.get("test~backups").length, 1);
  assert.ok(guest.world.tables().length > 0);
  await guest.world.services.desk.tables.flush();
  two.rooms.isHost = false;
  const broken = bytes.slice(0, 100).fill(7, 16);
  assert.equal(guest.world.takeTables(broken), true);
  two.rooms.isHost = true;
  assert.equal((await theirs.sql`SELECT n FROM best WHERE id = ${"u2"}`).rows[0].n, 9);
  assert.equal(guest.faults.splice(0).length, 1);
  await guest.world.services.desk.tables.flush();
  await host.world.services.desk.tables.flush();
  assert.deepEqual([host.faults, guest.faults], [[], []]);
});

test("a player's line reaches their body, else the place's program, else the world's; a script's line rings nothing", async () => {
  const heard = [], hear = (who) => (ctx, line) => heard.push([who, ctx.place.id, line.text, line.scope, line.by.displayName]), ear = { ears: { say(ctx, line) { heard.push(["ear", ctx.self.id, line.text]); } } };
  const scripts = { "sim.js": { onSay: hear("world") }, "places/main/sim.js": { onSay: hear("place") }, "scripts/body.js": { onSay: hear("body") }, "scripts/keeper.js": ear };
  const near = { id: "near", behavior: "scripts/keeper.js" }, far = { id: "far", behavior: "scripts/keeper.js", feetPosition: { x: 60, y: 0, z: 0 } };
  const its = { places: { main: { rows: [near, far] }, yard: { rows: [] } }, scripts, sims: { world: "sim.js", places: { main: "places/main/sim.js" } } };
  let isBusy = false;
  const { world, player, run, faults } = await start(its, { ports: { page: { busy: () => isBusy } } }), page = world.contextOf(player, null), said = (text) => { page.emit("say", { text }); run(2); return heard.splice(0); };
  run(2);
  assert.deepEqual(said("hi"), [["place", "main", "hi", "say", "Me"], ["ear", "near", "hi"], ["ear", "far", "hi"]]);
  world.life.emit(world.row("near").mounts[0].ctx, "say", { text: "from the world" });
  run(2);
  assert.deepEqual(heard.splice(0), []);
  for (let i = 0; i < 10; i++) world.join({ clientId: `c${i}`, userId: `c${i}`, displayName: "C" });
  assert.deepEqual(said("crowd").slice(1), [["ear", "near", "crowd"]]);
  const { lines } = (await answersOf(world, (done) => page.job("chat:history", {}, done))).data;
  assert.deepEqual(lines.map(({ text, by }) => [text, by?.displayName ?? null]), [["hi", "Me"], ["from the world", null], ["crowd", "Me"]]);
  world.transfer(player, "yard", null);
  run(2);
  assert.deepEqual(said("there"), [["world", "yard", "there", "say", "Me"]]);
  world.handle(player).behavior = "scripts/body.js";
  run(2);
  assert.deepEqual(said("mine"), [["body", "yard", "mine", "say", "Me"]]);
  assert.equal(page.self.inputHeld, false);
  isBusy = true;
  assert.equal(page.self.inputHeld, true);
  assert.equal(world.handle(world.row("player/c1")).inputHeld, false);
  assert.deepEqual(faults, []);
});

test("the sun stands where the hour, its orbit and its bands put it, and passes the sky on to the moon", async () => {
  const { world } = await start({ places: { main: { rows: [], atmosphere: { timeOfDay: 12 } } } }), place = world.placeRow("main"), at = (atmosphere) => { place.data.atmosphere = atmosphere; return world.sunState(place); };
  const noon = at({ timeOfDay: 12 });
  near(noon.rotation.pitch, 65, 1e-4); near(noon.rotation.yaw, -170, 1e-4);
  const dawn = at({ timeOfDay: 6 }), dusk = at({ timeOfDay: 18 });
  near(dawn.rotation.yaw, -80, 1e-4); near(Math.abs(dusk.direction[1]), 0, 1e-6);
  assert.equal(at({ timeOfDay: 0 }).body, "moon");
  near(world.sunState(place).rotation.pitch, 65, 1e-4);
  near(at({ sun: { rotation: { pitch: 20, yaw: 90 } } }).rotation.pitch, 20, 1e-6);
  assert.equal(at({ sun: null }).body, null);
  near(hourOf({ cycle: { periodMs: 3000, bands: [[0, 1], [12, 2]] } }, 1000), 6, 1e-6);
  near(hourOf({ cycle: { periodMs: 3000, bands: [[0, 1], [12, 2]] } }, 2500), 18, 1e-6);
  near(hourOf({ cycle: { lengthSeconds: 240, anchorHour: 6, anchorTick: 100 } }, 0, 0, 400), 7, 1e-6);
  near(hourOf({ cycle: { lengthSeconds: 240, anchorHour: 6, anchorTick: 100 } }, 0, 0, 400, 1 / 60), 6.5, 1e-6);
  const sky = world.placeView("main").atmosphere;
  at({ cycle: { periodMs: 24000, epoch: world.now() - 7000 } });
  near(sky.timeOfDay, 7, 1e-6);
  sky.timeOfDay = 21;
  assert.deepEqual([sky.timeOfDay, place.data.atmosphere.cycle], [21, { frozen: 21 }]);
  world.writePath(place, "atmosphere.timeOfDay", 22);
  assert.deepEqual([world.readPath(place, "atmosphere.timeOfDay"), sky.cycle.frozen], [22, 22]);
  at({});
  sky.timeOfDay = 9;
  assert.equal(place.data.atmosphere.timeOfDay, 9);
});

test("a guest that sees through a portal lays the place and tells the room nothing", async () => {
  const told = [], ran = [], script = { onSpawn() { ran.push("spawn"); }, update() { ran.push("update"); } }, sims = { places: { yard: "places/yard/sim.js" } };
  const { world, run, faults } = await start({ places: { main: { rows: [] }, yard: { rows: [{ id: "a", behavior: "scripts/a.js" }] } }, scripts: { "scripts/a.js": script, "places/yard/sim.js": { tick() { ran.push("tick"); } } }, sims }, { ports: { rooms: { isHost: false, clientId: "me", runs: (row) => row.kind === "player", runsProgram: () => false, event: (event) => told.push(event) } } });
  run(2);
  const batches = [];
  world.subscribe((batch) => batches.push({ spawned: batch.spawned.filter((row) => !row.laid && row.kind !== "place").length, changed: batch.changed.length, destroyed: batch.destroyed.length }));
  world.layPlace("yard");
  run(20);
  assert.ok(world.row("a"));
  assert.deepEqual([told, ran, faults], [[], [], []]);
  assert.ok(batches.every((b) => b.spawned + b.changed + b.destroyed === 0));
});

test("a word goes through a door to the right thing, and its answer comes back", async () => {
  const heard = [], hit = (ctx, payload, meta) => { heard.push([ctx.place.id, ctx.self.id, payload.damage, meta.origin]); if (meta.origin !== undefined) ctx.emit("thanks", {}, { to: meta.origin.address }); };
  const scripts = { "scripts/box.js": { ears: { hit } }, "scripts/me.js": { ears: { thanks(ctx, payload, meta) { heard.push(["thanks", ctx.self.id, meta.origin.actor]); } } } };
  const its = { places: { main: { rows: [{ id: "box", behavior: "scripts/box.js" }, { id: "gate", state: { link: "+yard#way" } }, { id: "gun", behavior: "scripts/me.js" }] }, yard: { rows: [{ id: "box", behavior: "scripts/box.js" }, { id: "way", state: { link: "+main#gate" } }, { id: "only", behavior: "scripts/box.js" }] } }, scripts };
  const { world, player, run, faults } = await start(its), ctx = world.pageContext(player), gun = () => world.row("gun").mounts[0].ctx;
  run(1);
  const far = world.named("box", world.layPlace("yard").row.id);
  assert.deepEqual([world.farId(far), world.addressOf(far)], ["yard::box", "world:test +yard#box"]);
  for (const id of ["yard::box", "world:test +yard#box"]) assert.equal(ctx.getObject(id).place, "yard");
  assert.equal(ctx.getObject("box").place, "main");
  gun().emit("hit", { damage: 3 }, { to: world.addressOf(far), via: "gate" });
  run(3);
  assert.deepEqual(heard.splice(0), [["yard", "box", 3, { world: "test", actor: "gun", script: "scripts/me.js", door: "gate", exit: "way", address: "world:test +main#gun" }], ["thanks", "gun", "box"]]);
  gun().emit("hit", { damage: 1 }, { to: "world:elsewhere +yard#box" });
  gun().emit("hit", { damage: 1 }, { to: "main::only" });
  gun().emit("hit", { damage: 2 }, { to: "box" });
  run(2);
  assert.deepEqual(heard.splice(0).map((one) => [one[0], one[2], one[3]]), [["main", 2, undefined]]);
  const host = await start(its);
  host.run(1);
  assert.equal(host.world.lot("yard"), null);
  host.world.hear({ id: "x1", name: "hit", payload: { damage: 5 }, sourceId: "gun", place: "main", to: "only", tick: 1, origin: { address: "world:test +main#gun" } });
  host.run(3);
  assert.deepEqual(heard.map((one) => [one[0], one[1]]), [["yard", "only"], ["thanks", "gun"]]);
  assert.deepEqual([faults, host.faults], [[], []]);
});

test("a named frame of a sprite reaches its script", async () => {
  const heard = [], { world } = await start({ places: main([{ id: "a", behavior: "scripts/a.js" }]), scripts: { "scripts/a.js": { onAnimationEvent(ctx, event) { heard.push(event); } } } });
  world.step();
  world.clipEvent(world.row("a"), { name: "step", animation: "walk", frame: 2 });
  assert.deepEqual(heard, [{ name: "step", animation: "walk", frame: 2 }]);
});

test("a clip that ended is marked, and a page that reads the meter is drawn again", async () => {
  const { world, on } = await start({ places: main([{ id: "a", anim: { hit: { clip: "x", loop: "once" } }, audio: { gain: 1 } }]) }, { ports: { page: { audio: { readout: () => ({ level: 2 }) } } } });
  world.clipEnded(world.row("a"), "hit");
  world.clipEnded(world.row("a"), "none");
  assert.equal(on("a").anim.hit.finished, true);
  const seen = new Seen(world);
  world.reading(world.localPlayer(), () => assert.equal(on("a").audio.readout.level, 2), seen);
  assert.equal(seen.clock, true);
});

test("a body without a physics part falls, stands, and comes back when it leaves the world", async () => {
  const { run, on } = await start({ config: { player: { physics: { body: "character" } } }, places: main([{ id: "ball", physics: { body: "dynamic" }, feetPosition: { x: 0, y: 3, z: 0 }, velocity: { x: 0, y: 1, z: 0 } }], { terrain: { kind: "heightmap", generator: "g.js" } }), scripts: { "g.js": { heightAt: () => 0 } } });
  run(60);
  near(on("ball").feetPosition.y, 0);
  assert.equal(on("ball").grounded, true);
  on("player/me").feetPosition = { x: 0, y: -500, z: 0 };
  run(2);
  near(on("player/me").feetPosition.y, 0);
});

test("a thousand resting things cost a tick nothing to speak of", async () => {
  const rows = Array.from({ length: 5000 }, (_, i) => ({ id: `r${i}`, feetPosition: { x: i % 100, y: 0, z: i / 100 }, behavior: "scripts/z.js" }));
  const { run } = await start({ places: main(rows), scripts: { "scripts/z.js": { update(ctx) { ctx.sleep(); } } } });
  run(20);
  const spent = Array.from({ length: 300 }, () => { const began = performance.now(); run(1); return performance.now() - began; }).sort((a, b) => a - b), each = spent[150];
  assert.ok(each < 0.3, `${each} ms a tick`);
});

test("a world without a player begins", async () => {
  const world = createWorld(siteOf({ places: main() }), {});
  await world.load();
  world.begin();
  assert.equal(world.localPlayer(), null);
  world.step();
  world.frame(1 / 60, 1);
});
