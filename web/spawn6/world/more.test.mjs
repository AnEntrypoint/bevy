import test from "node:test";
import assert from "node:assert/strict";
import { start, main } from "./test/site.mjs";
import { roomsOf } from "./rooms.mjs";

const near = (a, b, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);
const quiet = console.error, warned = console.warn;
test.before(() => { console.error = () => {}; console.warn = () => {}; });
test.after(() => { console.error = quiet; console.warn = warned; });
const shelf = () => { const all = new Map(); return { all, getItem: (k) => all.get(k) ?? null, setItem: (k, v) => all.set(k, v) }; };

async function pair(its) {
  const made = [], names = ["ann", "bob"];
  for (const [i, name] of names.entries()) {
    const told = [], rooms = { id: "r", clientId: name, isHost: i === 0, runs: (row) => row.kind === "player" ? row.id === `player/${name}` : i === 0, runsProgram: () => i === 0, event: (event) => made[1 - i].world.hear({ ...JSON.parse(JSON.stringify(event)), from: `player/${name}` }) };
    const its2 = await start(its, { joins: false, ports: { rooms, store: shelf(), page: { toast: (text) => told.push(text) } } });
    made.push({ ...its2, told, rooms, name });
  }
  for (const [i, one] of made.entries()) for (const name of names) one.world.join({ clientId: name, userId: `u-${name}`, displayName: name, isLocal: name === names[i] });
  const post = [], share = () => { for (const [i, one] of made.entries()) one.world.subscribe((b) => { if (b.remote) return; const other = made[1 - i].world, sets = b.changed.filter((c) => (i === 0 ? c.row.kind !== "player" : true) || c.row.id === `player/${names[i]}`).filter((c) => c.path !== undefined).map((c) => ({ op: "set", id: c.row.id, path: c.path, value: c.value })); if (sets.length) post.push([other, JSON.parse(JSON.stringify(sets))]); }); };
  for (const one of made) one.run(1);
  share();
  const turn = (n = 3) => { for (let i = 0; i < n; i++) { for (const one of made) one.run(1); for (const [to, sets] of post.splice(0)) to.apply(sets); } };
  const [ann, bob] = made;
  return { ann, bob, turn, ctxOf: (one) => one.world.pageContext(one.world.localPlayer()), row: (one, name) => one.world.handle(one.world.row(`player/${name}`)) };
}

test("a party is asked, joined with a yes, led on, and gathers", async () => {
  const { ann, bob, turn, ctxOf, row } = await pair({ places: main() });
  ctxOf(bob).emit("partyJoin", { player: "player/ann" });
  turn();
  assert.equal(row(bob, "bob").party, null);
  ctxOf(ann).emit("partyAdd", { player: "player/bob" });
  turn();
  assert.match(bob.told.at(-1), /ann asks you/);
  ctxOf(bob).emit("partyJoin", { player: "player/ann" });
  turn(4);
  assert.deepEqual([row(ann, "ann").party.leader, row(bob, "bob").party.leader, row(bob, "ann").party.size], [true, false, 2]);
  row(bob, "bob").feetPosition = { x: 40, y: 0, z: 0 };
  ctxOf(ann).emit("partyPortal", {});
  turn();
  assert.match(bob.told.at(-1), /asks the party to come/);
  ctxOf(ann).emit("partyLeave", {});
  turn();
  assert.equal(row(bob, "bob").party, null);
  ctxOf(ann).emit("partyAdd", { player: "player/bob" });
  turn();
  ctxOf(ann).emit("partyCancel", { player: "player/bob" });
  turn();
  ctxOf(bob).emit("partyJoin", { player: "player/ann" });
  turn();
  assert.equal(row(ann, "ann").party, null);
  assert.deepEqual([...ann.faults, ...bob.faults], []);
});

test("a guild is founded, ranks are the leader's word, and it lasts in the browser", async () => {
  const { ann, bob, turn, ctxOf, row } = await pair({ places: main() });
  ctxOf(ann).emit("guildAdd", { player: "player/bob" });
  turn();
  assert.deepEqual([row(ann, "ann").guild.rank, row(bob, "bob").guild.rank], ["leader", "member"]);
  ctxOf(bob).emit("guildKick", { player: "player/ann" });
  ctxOf(ann).emit("guildRank", { player: "player/bob", rank: "officer" });
  turn();
  assert.equal(row(ann, "ann").guild.rank, "leader");
  assert.equal(row(ann, "bob").guild.rank, "officer");
  assert.equal(JSON.parse(bob.world.ports.store.getItem("spawn6:guild")).rank, "officer");
  ctxOf(ann).emit("guildKick", { player: "player/bob" });
  turn();
  assert.equal(row(bob, "bob").guild, null);
});

test("a letter reaches a player here, is marked read, and a note is said once", async () => {
  const { ann, bob, turn, ctxOf, row } = await pair({ places: main() }), said = [];
  ctxOf(ann).job("mail:send", { to: "@bob", topic: "hi", text: "come over" }, (r) => said.push(r));
  ctxOf(ann).job("mail:send", { to: "@nobody", topic: "hi", text: "x" }, (r) => said.push(r));
  await new Promise((go) => setTimeout(go, 5));
  turn();
  assert.equal(said[0].ok, true);
  assert.equal(said[1].ok, false);
  const [letter] = row(bob, "bob").mail;
  assert.deepEqual([letter.topic, letter.text, letter.from.displayName, letter.read], ["hi", "come over", "ann", false]);
  letter.read = true;
  assert.equal(JSON.parse(bob.world.ports.store.getItem("spawn6:mail"))[0].read, true);
  assert.equal(row(bob, "ann").mail.length, 0);
  const before = bob.told.length;
  ctxOf(ann).notifyDmOnce("won", "you won", { to: "u-bob" });
  ctxOf(ann).notifyDmOnce("won", "you won", { to: "u-bob" });
  turn();
  assert.deepEqual(bob.told.slice(before), ["you won"]);
  ctxOf(ann).notifyDm("to myself");
  assert.equal(ann.told.at(-1), "to myself");
});

test("two players swap what they hold in one tick, once both have said so", async () => {
  const { ann, bob, turn, ctxOf, row } = await pair({ places: main() });
  for (const one of [ann, bob]) for (const [id, who] of [["sword", "ann"], ["gem", "bob"]]) one.world.spawn({ id, parent: `player/${who}` });
  const sword = "player/ann/sword", gem = "player/bob/gem";
  assert.equal(ctxOf(ann).trade(gem, { with: "player/bob", for: gem }).refused, "not-mine");
  assert.equal(ctxOf(ann).trade(sword, { with: "player/ann", for: gem }).refused, "same-party");
  assert.equal(ctxOf(ann).trade(sword, { with: "player/bob", for: gem }).offered, true);
  turn();
  assert.equal(ann.world.row(sword).parent.id, "player/ann");
  assert.equal(ctxOf(ann).trade(sword, null).refused, "withdrawn");
  ann.world.setPath(ann.world.row(gem), "state.__trade", { by: "player/bob", to: "player/ann", for: sword, verdict: "offered" });
  assert.equal(ann.world.row(sword).parent.id, "player/ann");
  ctxOf(ann).trade(sword, { with: "player/bob", for: gem });
  assert.deepEqual([ann.world.row(sword).parent.id, ann.world.row(gem).parent.id], ["player/bob", "player/ann"]);
  assert.equal(ann.world.row(sword).data.state.__trade, undefined);
});

test("milestones count once, stats add up and split, and an achievement is told", async () => {
  const store = shelf(), told = [];
  const { world, player } = await start({ config: { achievements: { boss: { name: "Giant down", description: "Beat the giant" } } }, places: main() }, { ports: { store, page: { toast: (text) => told.push(text) } } });
  const ctx = world.pageContext(player);
  for (let i = 0; i < 2; i++) ctx.emit("milestone", { step: 3, name: "boss" });
  ctx.emit("stat", { name: "coins", value: 50, by: "chest" });
  ctx.emit("stat", { name: "coins", value: -20, by: "skins" });
  ctx.emit("stat", { name: "wins", by: "red", vs: "blue" });
  ctx.emit("stat", { name: "falls" });
  world.step();
  const { milestones, stats } = JSON.parse(store.getItem("spawn6:marks:test"));
  assert.deepEqual(told, ["Giant down: Beat the giant"]);
  assert.deepEqual(milestones, { boss: 3 });
  assert.deepEqual(stats, { coins: { total: 30, parts: { chest: 50, skins: -20 } }, wins: { total: 1, parts: { "red > blue": 1 } }, falls: { total: 1, parts: {} } });
  assert.throws(() => ctx.emit("stat", { name: "x".repeat(41) }), /40/);
});

async function mover(speed = 1) {
  const its = await start({ places: main([{ id: "a", behavior: "scripts/a.js" }, { id: "still", feetPosition: { x: 5, y: 0, z: 5 } }]), scripts: { "scripts/a.js": { update(ctx) { ctx.self.feetPosition.x += speed; } } } });
  its.world.view.fov = 60;
  its.x = () => its.world.columns.drawnFeet[its.world.row("a").num * 3];
  return its;
}

test("a replay shows the recorded picture while the game runs on", async () => {
  const { world, run, x, player, on } = await mover(), ctx = world.pageContext(player);
  run(30);
  const now = ctx.now(), at = on("a").feetPosition.x;
  assert.equal(world.replaying, null);
  ctx.emit("replay", { from: now - 500, to: now - 100, scale: 1 });
  assert.deepEqual(world.replaying, { cue: true, hud: false });
  world.frame(0, 1);
  near(x(), at - 15, 1.01);
  for (let i = 0; i < 6; i++) { run(1); world.frame(1 / 30, 1); }
  near(x(), at - 9, 1.01);
  assert.equal(on("a").feetPosition.x, at + 6);
  for (let i = 0; i < 8; i++) { run(1); world.frame(1 / 30, 1); }
  assert.equal(world.replaying, null);
  world.frame(0, 1);
  assert.equal(x(), at + 14);
  ctx.emit("replay", { from: now - 100, to: now + 60000, scale: 0, cue: false, hud: true, camera: { eye: { x: 0, y: 9, z: 1 }, aim: { x: 0, y: 0, z: 0 } } });
  assert.deepEqual(world.replaying, { cue: false, hud: true });
  world.frame(1, 1);
  const held = x();
  world.frame(1, 1);
  assert.equal(x(), held);
  near(world.view.position[1], 9);
  assert.throws(() => ctx.emit("replay", { from: 5, to: 4 }), /from before to/);
});

test("slowMo slows only the picture and catches up, hitstop holds the eye", async () => {
  const { world, run, x, player, on } = await mover(), ctx = world.pageContext(player);
  run(10);
  world.frame(0, 1);
  const from = x(), clock = world.timeOf("main");
  ctx.emit("slowMo", { scale: 0, duration: 0.2 });
  assert.deepEqual(world.slowed, { grade: true });
  assert.equal(world.replaying, null);
  for (let i = 0; i < 5; i++) { run(1); world.frame(1 / 30, 1); }
  assert.ok(x() - from < 1.5);
  assert.equal(on("a").feetPosition.x, from + 5);
  near(world.timeOf("main") - clock, 5 / 30, 1e-3);
  for (let i = 0; i < 12; i++) { run(1); world.frame(1 / 30, 1); }
  assert.equal(world.slowed, null);
  world.frame(0, 1);
  assert.equal(x(), on("a").feetPosition.x);
  assert.throws(() => ctx.emit("slowMo", { scale: 2, duration: 1 }), /0 to 1/);
  world.view.position.set([1, 2, 3]);
  world.rig.hold(0.1);
  world.view.position.set([9, 9, 9]);
  world.rig.lead(0.05);
  assert.deepEqual([...world.view.position], [1, 2, 3]);
  world.rig.lead(0.06);
  world.view.position.set([9, 9, 9]);
  world.rig.lead(0.05);
  assert.deepEqual([...world.view.position], [9, 9, 9]);
});

test("zoomTo goes to a thing, holds and gives the view back", async () => {
  const { world, player } = await start({ places: main([{ id: "a", feetPosition: { x: 20, y: 0, z: 0 } }]) }), ctx = world.pageContext(player), eye = [0, 1, 0];
  const frame = (dt) => { world.view.position.set(eye); world.view.quaternion.set([0, 0, 0, 1]); world.rig.lead(dt); };
  ctx.emit("zoomTo", { target: "a", duration: 0.5, hold: 1 });
  frame(0.25);
  const half = world.view.position[0];
  assert.ok(half > 0 && half < 16);
  frame(0.5);
  near(world.view.position[0], 16, 1e-3);
  near(world.view.quaternion[1], -Math.SQRT1_2, 1e-3);
  frame(0.8);
  frame(0.6);
  assert.deepEqual([...world.view.position], eye);
  assert.throws(() => ctx.emit("zoomTo", { target: "nothing" }), /zoomTo needs/);
});

test("a job is asked again when its failure may pass, and a later one with its key drops it", async (t) => {
  let asked = 0;
  const jobs = { "jobs/shaky.js": { async run(job) { asked++; if (job.attempt < 3) throw Object.assign(new Error("busy"), { retriable: true, retryAfterMs: 1, code: "busy" }); return job.attempt; } }, "jobs/bad.js": { async run() { asked++; throw Object.assign(new Error("no"), { details: { why: 1 } }); } }, "jobs/slow.js": { run: async (job, { n }) => { await new Promise((go) => setTimeout(go, 5)); return n; } } };
  const { world, player } = await start({ places: main(), scripts: jobs }), ctx = world.pageContext(player), ask = (kind, args, options) => new Promise((go) => ctx.job(kind, args, go, options)), beat = setInterval(() => world.step(), 2);
  t.after(() => clearInterval(beat));
  const good = await ask("shaky", {}, { retries: 2 });
  assert.deepEqual([good.ok, good.data, asked], [true, 3, 3]);
  const tired = await ask("shaky", {}, { retries: 1 });
  assert.deepEqual([tired.ok, tired.error.code, tired.error.retriable, tired.error.attempts, tired.error.retryAfterMs], [false, "busy", true, 2, 1]);
  asked = 0;
  const bad = await ask("bad", {}, { retries: 5 });
  assert.deepEqual([bad.error.retriable, bad.error.details, asked], [false, { why: 1 }, 1]);
  const heard = [];
  ctx.job("slow", { n: 1 }, (r) => heard.push(r.data), { dedupeKey: "k" });
  heard.push((await ask("slow", { n: 2 }, { dedupeKey: "k" })).data);
  assert.deepEqual(heard, [2]);
  assert.equal((await ask("slow", { n: 1 }, { count: 4 })).error.code, "gpu.none");
});

test("the view counts the network, and a model's gait is measured by the drawing", async () => {
  const stats = { netInBytes: 5, netOutBytes: 6, netInMessages: 7, netOutMessages: 8 }, asks = [];
  const { world, player } = await start({ assets: { "cdn/a.glb": { bounds: { min: [0, 0, 0], max: [1, 1, 1] }, tris: 12, groundOffsetY: 0.5, uploadedAt: 3 } }, places: main([{ id: "a", anim: { go: { clip: "cdn/w.glb" } }, behavior: "scripts/a.js" }]), scripts: { "scripts/a.js": { onSpawn(ctx) { ctx.self.state.pace = ctx.world.assets["cdn/a.glb"].gait.Walk; ctx.self.state.other = ctx.world.assets["cdn/b.glb"].gait?.Walk ?? null; } } } }, { ports: { rooms: { id: "r", clientId: "me", isHost: true, runs: () => true, stats: () => stats }, draw: { stats: () => ({ gpuMemoryMB: 12 }), gaitOf: (name, refs) => { asks.push([name, refs]); return name === "cdn/a.glb" ? { Walk: 1.4 } : null; } } } });
  world.step();
  const { view } = world.pageContext(player);
  assert.deepEqual([view.netInBytes, view.netOutBytes, view.netInMessages, view.netOutMessages, view.gpuMemoryMB, view.memoryMB], [5, 6, 7, 8, 12, null]);
  assert.deepEqual(asks, [["cdn/a.glb", ["cdn/w.glb"]], ["cdn/b.glb", ["cdn/w.glb"]]]);
  const { pace, other } = world.row("a").data.state, meta = world.pageContext(player).world.assets["cdn/a.glb"];
  assert.deepEqual([pace, other, meta.tris, meta.groundOffsetY, meta.uploadedAt], [1.4, null, 12, 0.5, 3]);
});

test("easing between ticks keeps to the row's own word", async () => {
  const { world, run, on } = await start({ places: main([{ id: "far", interpolation: { teleportThreshold: 100 } }, { id: "none", interpolation: null }, { id: "plain" }, { id: "short", interpolation: { teleportThreshold: 0.5 } }]) });
  run(1);
  for (const id of ["far", "none", "plain", "short"]) on(id).feetPosition = { x: id === "far" ? 50 : 1, y: 0, z: 0 };
  world.frame(1 / 60, 0.5);
  assert.deepEqual(["far", "none", "plain", "short"].map((id) => world.columns.drawnFeet[world.row(id).num * 3]), [25, 1, 0.5, 1]);
});

test("the editor's tools are data with a form, and what editors alone see has no body", async () => {
  const brush = { paintScript: "scripts/paint.js", label: "Moss", icon: "leaf", defaultRadius: 3, defaultStrength: 1, field: "terrain:material:moss" };
  const { world, player, on } = await start({ config: { godMode: { brushes: { moss: brush } } }, places: main([{ id: "mark", visibleTo: "editors", physics: "static", children: [{ id: "arm", physics: "static" }] }]) }), ctx = world.pageContext(player);
  assert.equal(ctx.world.godMode.brushes.moss.label, "Moss");
  assert.throws(() => { ctx.world.godMode.brushes.moss = { ...brush, defaultRadius: "big" }; }, /moss\.defaultRadius/);
  assert.equal(ctx.world.godMode.brushes.moss.defaultRadius, 3);
  assert.throws(() => { ctx.world.creatorTabs = [{ id: "a", title: "A", icon: "x" }]; }, /creatorTabs\[0\]\.script/);
  assert.deepEqual([on("mark").physics, on("mark/arm").visibleTo, on("mark/arm").physics], ["none", "editors", "none"]);
});

test("an outfit comes with the account, a tune's parameter is told, commit runs what it is given", async () => {
  const { world, on } = await start({ places: main([{ id: "a", audio: { kind: "vibe", script: "scripts/s.vibe.js", params: { energy: 0 } } }]) }, { joins: false }), told = [];
  const player = world.join({ clientId: "z", userId: "u", displayName: "Z", isLocal: true, outfit: { shirt: "red" } }), ctx = world.pageContext(player);
  world.step();
  assert.deepEqual({ ...world.handle(player).outfit }, { shirt: "red" });
  world.subscribe((b) => told.push(...b.changed.map((c) => [c.path, c.value])));
  on("a").audio.params.energy = 0.7;
  assert.equal(ctx.commit("harder", (c) => { c.world.state.level = 2; return 5; }), 5);
  world.step();
  assert.deepEqual(told.filter(([path]) => path.startsWith("audio")), [["audio.params.energy", 0.7]]);
  assert.equal(world.root.data.state.level, 2);
  ctx.music.crossfade("a.mp3", 1500);
  assert.equal(world.root.data.music.layers.main.fade, 1.5);
});

test("a field of the session is not saved, a place may be built at load", async () => {
  const built = [], its = { places: { main: { rows: [], terrain: { kind: "heightmap" }, fieldConfig: { "zone:heat": { retention: "session" } } }, cave: { rows: [], pregenerate: true, terrain: { kind: "heightmap", generator: "scripts/g.js" } } }, scripts: { "scripts/g.js": { heightAt: () => 3 } } };
  const { world, player } = await start(its), ctx = world.pageContext(player);
  assert.ok(world.lots.has("cave"));
  for (const name of ["zone:heat", "zone:gold"]) ctx.place.terrain.stroke(name, { center: { x: 0, z: 0 }, radius: 1, fn: () => 1 });
  const kept = world.save().records.map((r) => r.path).filter((p) => p?.startsWith("fields"));
  assert.ok(kept.length > 0 && kept.every((p) => p.startsWith("fields.zone:gold")));
  assert.ok(world.snapshot().some((r) => r.path?.startsWith("fields.zone:heat")));
  assert.deepEqual(built, []);
});

test("an orthographic rig gives its size and squeeze", async () => {
  const { world, run } = await start({ config: { camera: { kind: "custom", projection: "orthographic", behavior: "scripts/cam.js" } }, places: main([], { mode: "2d-top" }), scripts: { "scripts/cam.js": { lateUpdate(ctx) { ctx.self.state.orthoSize = 7; ctx.self.state.orthoSqueeze = 0.5; } } } });
  run(2);
  world.frame(1 / 60, 1);
  assert.deepEqual([world.view.projection, world.view.orthoSize, world.view.orthoSqueeze], ["orthographic", 7, 0.5]);
});

test("a tilemap answers its script, takes paint, asks again when the room's state moves, and merges what is solid", async () => {
  const gen = { tileAt: ({ x, y, world }) => (y === 0 ? 2 : x === (world.state.wall ?? 3) ? 1 : 0) };
  const { world, player, faults } = await start({ places: { main: { rows: [], mode: "2d-side", terrain: { kind: "tilemap", tileSize: 0.5, width: 8, height: 4, tileset: "t.png", solidTiles: [1, 2], generator: "scripts/m.js" } } }, scripts: { "scripts/m.js": gen } }), ctx = world.pageContext(player), { ground } = { ground: world.ground("main") };
  assert.deepEqual([ctx.place.tiles[0][0], ctx.place.tiles[3][2], ctx.place.tiles[4][2], ctx.place.tiles[9][0]], [2, 1, 0, 0]);
  const { tiles } = ground;
  assert.deepEqual(tiles.solids(0, 0), [{ min: [-2, 0.5, 0], max: [2, 1, 0] }, { min: [-0.5, -1, 0], max: [0, 0.5, 0] }]);
  assert.deepEqual(tiles.cellAt({ x: 0.1, y: 0.9, z: 0 }), { x: 4, y: 0 });
  ctx.place.tiles[4][2] = 1; ctx.place.tiles[0][0] = 0;
  assert.deepEqual([ctx.place.tiles[4][2], ctx.place.tiles[0][0]], [1, 0]);
  delete ctx.place.tiles[0][0];
  assert.equal(ctx.place.tiles[0][0], 2);
  const { version } = tiles;
  ctx.world.state.score = 1;
  assert.equal(tiles.version, version);
  ctx.world.state.wall = 5;
  assert.deepEqual([tiles.version, ctx.place.tiles[5][2], ctx.place.tiles[3][2]], [version + 1, 1, 0]);
  const id = ctx.spawn({ feetPosition: { tile: [0, 0] } });
  assert.deepEqual({ ...world.handle(world.row(id)).feetPosition }, { x: -1.75, y: 0.75, z: 0 });
  assert.deepEqual(faults, []);
});

test("rooms drawn in letters stand as floors, walls, trims, a ceiling and a light a hall", async () => {
  const terrain = { kind: "3d-rooms", tileSize: 2, wallHeight: 3, wallThickness: 0.2, origin: { x: 0, y: 0, z: 0 }, ceiling: { enabled: true, albedo: "roof.png" }, layout: "aab\n#.#\ncc.", legend: { a: { floor: { albedo: "wood.png" }, wall: { albedo: "brick.png" }, trim: { height: 0.2, depth: 0.05, albedo: "oak.png" } }, b: { floor: { albedo: "tile.png" } }, c: {}, "#": "void", ".": "void" } };
  const { world, player, faults } = await start({ places: { main: { rows: [], terrain } } }), ctx = world.pageContext(player), of = (tag) => ctx.query({ tags: [tag] });
  assert.deepEqual(faults, []);
  assert.deepEqual([of("floor").length, of("ceiling").length, of("light").length], [3, 3, 2]);
  const wood = of("floor").find((o) => o.material.texture === "wood.png");
  assert.deepEqual([wood.primitive.width, wood.primitive.depth, wood.feetPosition.x, wood.feetPosition.z], [4, 2, 2, 1]);
  near(wood.feetPosition.y + wood.primitive.height, 0);
  assert.ok(of("wall").every((o) => o.primitive.height === 3 && o.physics === "static"));
  assert.equal(of("wall").length, 10);
  assert.ok(of("trim").length > 0);
  const ids = of("floor").map((o) => o.id);
  ctx.place.terrain.wallHeight = 4;
  assert.ok(of("wall").every((o) => o.primitive.height === 4));
  assert.ok(ids.every((id) => ctx.getObject(id) === null));
  ctx.place.terrain.layout = "aX";
  assert.match(faults.at(-1).message, /"X" is not in the legend/);
});

const flat = { materialAt: ({ y }) => (y < 0 ? "stone" : "air") }, box = (name) => ({ version: 1, bounds: {}, palette: [name], voxels: [[0, 0, 0, 0], [0, 1, 0, 0]] });
const voxel = (more, scripts = {}, place = {}) => start({ places: { main: { rows: [], ...place, terrain: { kind: "voxel", generator: "scripts/v.js", verticalRange: { min: -16, max: 16 }, materials: { stone: {}, wood: {}, dirt: {}, water: { liquidKind: "water", solid: false, collision: "none" } }, ...more } } }, scripts: { "scripts/v.js": flat, ...scripts } });

test("trees and ores are strewn by scatter, grid and cluster, the same from any side", async () => {
  const structures = [
    { id: "tree", placement: { kind: "scatter", density: 0.01, minSpacing: 5 }, template: { kind: "serialized", data: box("wood") } },
    { id: "post", priority: 1, placement: { kind: "grid", spacing: 16, validSurfaceMaterials: ["stone"] }, template: { kind: "serialized", data: box("dirt") } },
    { id: "none", placement: { kind: "cluster", clusterRadius: 4, clustersPerRegion: 2, itemsPerCluster: [2, 3], validSurfaceMaterials: ["dirt"] }, template: { kind: "serialized", data: box("water") } },
  ];
  const found = async (way) => {
    const { world, faults } = await voxel({ structures }), { cells } = world.ground("main").ready() && world.ground("main"), out = [], at = [];
    for (let x = 0; x < 64; x++) for (let z = 0; z < 64; z++) at.push([x, z]);
    if (way < 0) at.reverse();
    for (const [x, z] of at) { const id = cells.get(x, 0, z); if (id !== null) { out.push(`${x},${z},${id}`); assert.equal(cells.get(x, 1, z), id); } }
    assert.deepEqual(faults, []);
    return out.sort();
  };
  const one = await found(1), trees = one.filter((s) => s.endsWith("wood")).map((s) => s.split(",").map(Number));
  assert.deepEqual(await found(-1), one);
  assert.equal(one.filter((s) => s.endsWith("dirt")).length, 16);
  assert.ok(trees.length > 8 && trees.length < 45);
  for (const a of trees) for (const b of trees) assert.ok(a === b || Math.hypot(a[0] - b[0], a[1] - b[1]) >= 5);
  assert.ok(!one.some((s) => s.endsWith("water")));
});

test("marks shape a ground of cells, and scattered things keep off what is built", async () => {
  const marks = {
    pad: { kind: "flatten", center: { x: 0, z: 0 }, radius: 4, material: "wood" }, bubble: { kind: "clear", center: { x: 20, y: -4, z: 0 }, shape: "sphere", radius: 2 },
    pool: { kind: "pond", center: { x: -20, z: 0 }, radius: 5, depth: 3 }, way: { kind: "path", points: [[-10, 20], [10, 20]], width: 3, material: "dirt" }, creek: { kind: "river", points: [[-10, -20], [10, -20]], width: 5, depth: 2 },
    hut: { kind: "structure", feetPosition: { x: 40.5, y: 0, z: 0.5 }, template: { kind: "serialized", data: box("wood") } },
  };
  const { world, player, faults } = await voxel({ marks }), ctx = world.pageContext(player), v = ctx.place.voxels;
  assert.deepEqual(faults, []);
  assert.deepEqual([v[0][-1][0], v[0][0][0], v[20][-4][0], v[20][-8][0]], ["wood", null, null, "stone"]);
  assert.deepEqual([v[-20][-1][0], v[-20][-5][0], v[0][-1][20], v[0][0][20], v[0][-1][-20], v[0][-6][-20]], ["water", "stone", "dirt", null, "water", "stone"]);
  assert.deepEqual([v[40][0][0], v[40][1][0], v[40][2][0]], ["wood", "wood", null]);
  const ground = world.ground("main");
  assert.deepEqual([ground.isBuilt(40.5, 0.5), ground.isBuilt(44, 0)], [true, false]);
  const bed = { bounds: { shape: "circle", radius: 0.4 }, count: 5, seed: 1, templates: [{}] };
  const a = ctx.spawn({ feetPosition: { x: 40.5, y: 0, z: 0.5 }, scatter: bed }), b = ctx.spawn({ feetPosition: { x: 40.5, y: 0, z: 0.5 }, scatter: { ...bed, filter: { avoidStructures: false } } });
  assert.deepEqual([world.scatterOf(world.row(a)).count, world.scatterOf(world.row(b)).count], [0, 5]);
  ctx.place.terrain.marks.hut = { kind: "tower" };
  assert.equal(v[40][0][0], null);
  assert.match(faults.at(-1).message, /no voxel mark of kind tower/);
});

test("blocks act by themselves: random ticks near players, scheduled ones up to a limit, and the place hears what changed", async () => {
  const rang = [], sched = [], random = new Set(), script = { onRandomTick(block) { random.add(`${block.x},${block.y},${block.z}`); assert.equal(block.materialId, "stone"); }, onScheduledTick(block) { sched.push(block.x); }, onInteract(block) { block.schedule(1); } };
  const its = { places: { main: { rows: [], terrain: { kind: "voxel", generator: "scripts/v.js", verticalRange: { min: -16, max: 16 }, blockTicks: { randomTicksPerChunk: 4, maxScheduledTicksPerTick: 2 }, materials: { stone: { blockBehavior: { script: "scripts/b.js", randomTick: true, scheduledTick: true } }, wood: { blockBehavior: { script: "scripts/b.js" } } } } } }, sims: { places: { main: "places/main/sim.js" } }, scripts: { "scripts/v.js": flat, "scripts/b.js": script, "places/main/sim.js": { onVoxelsChanged(ctx, boxes) { rang.push(boxes.length); } } } };
  const { world, player, run, faults } = await start(its), ctx = world.pageContext(player), v = ctx.place.voxels;
  assert.equal(v[0][-1][0], "stone");
  run(20);
  assert.ok(random.size > 20 && random.size <= 80);
  for (let x = 0; x < 5; x++) v.interact(x, -1, 0);
  run(1);
  assert.deepEqual(sched, [0, 1]);
  run(4);
  assert.deepEqual(sched, [0, 1, 2, 3, 4]);
  v[3][3][3] = "wood";
  run(2);
  assert.deepEqual(rang, [1]);
  v.interact(3, 3, 3);
  run(3);
  assert.equal(sched.length, 5);
  assert.deepEqual(faults, []);
});

test("a flat place of cells plays one slice, and a stamp lands in one write a chunk", async () => {
  const { world, player } = await voxel({ defaultSlices: { sideZ: 4 }, structures: [{ id: "post", placement: { kind: "at", positions: [[9, 0, 4]] }, template: { kind: "serialized", data: box("wood") } }] }, {}, { mode: "2d-side" }), ctx = world.pageContext(player), v = ctx.place.voxels, { cells } = world.ground("main");
  assert.deepEqual([v[9][0][4], v[9][0][-30], v[9][0][0]], ["wood", "wood", "wood"]);
  v[2][0][50] = "dirt";
  assert.deepEqual([v[2][0][4], v[2][0][0], cells.state(2, 0, 7)], ["dirt", "dirt", 0]);
  const at = cells.version;
  assert.equal(v.stamp("post", { x: 5, y: 0, z: 4 }), true);
  assert.deepEqual([v[5][0][0], v[5][1][0], cells.version], ["wood", "wood", at + 1]);
  assert.deepEqual(Object.keys(ctx.place.terrain.runtimeEdits), ["0,0"]);
  delete ctx.place.terrain.runtimeEdits["0,0"];
  assert.equal(v[5][0][0], null);
  v.stamp("post", { x: 12, y: 0, z: 4 }, { author: true, id: "more" });
  assert.equal(v[12][1][0], "wood");
  assert.equal(world.lots.get("main").row.data.terrain.structures.length, 2);
});

test("a picture drawn in words fades into the next one, a made shape has its sockets, a line its axis", async () => {
  const one = "<svg>1</svg>", two = "<svg>2</svg>", points = [[0, 0, 0], [10, 0, 0]];
  const { world, player, run, on, faults } = await start({ places: main([{ id: "sign", vector: one }, { id: "gun", feetPosition: { x: 2, y: 0, z: 0 }, rotation: 90, primitive: { kind: "box", sockets: { tip: [0, 1, -2], side: { position: { x: 1, y: 0, z: 0 }, direction: [1, 0, 0] } } } }, { id: "along", spline: { kind: "wall", points } }, { id: "across", spline: { kind: "wall", points, tangentAxis: "x" } }]) }), ctx = world.pageContext(player);
  world.animate(ctx, "sign", { vector: two }, { duration: 1, easing: "linear" });
  run(15);
  const mid = world.row("sign").data.vector;
  assert.deepEqual([mid.svg, mid.from, on("sign").vector], [two, one, two]);
  near(mid.mix, 0.5, 0.05);
  run(20);
  assert.equal(world.row("sign").data.vector, two);
  const tip = ctx.getObjectSocket("gun", "tip"), side = ctx.getObjectSocket("gun", "side");
  near(tip.position.x, 0); near(tip.position.y, 1); near(side.direction.z, -1);
  assert.equal(ctx.getObjectSocket("gun", "none"), null);
  for (const [primitive, size] of [[{ kind: "sphere" }, [2, 2, 2]], [{ kind: "box" }, [1, 1, 1]], [{ kind: "torus" }, null]]) { const { size: s } = on(ctx.spawn({ primitive })).bounds; if (size !== null) [s.x, s.y, s.z].forEach((v, i) => near(v, size[i], 0.01)); else near(Math.max(s.x, s.y, s.z), 2.8, 0.05); }
  const yaw = (id) => { const { rotation: r } = world.lineOf(id).sample(5); return JSON.stringify(r); };
  assert.notEqual(yaw("along"), yaw("across"));
  assert.deepEqual(faults, []);
});

test("joined rooms share one light unless perRoom is false; past 256 the largest keep theirs and a warning says so", async (t) => {
  const legend = { a: {}, b: {} }, plan = (layout, lighting) => ({ kind: "3d-rooms", tileSize: 2, wallHeight: 3, origin: { x: 0, y: 0, z: 0 }, layout, legend, lighting }), lights = (def) => roomsOf(def).filter((one) => one.light);
  const { world, player, faults } = await start({ places: { main: { rows: [], terrain: plan("aab\n   \nbb ", { perRoom: true, intensity: 2 }) } } }), ctx = world.pageContext(player), lit = () => ctx.query({ tags: ["light"] });
  assert.deepEqual(lit().map((o) => [o.feetPosition.x, o.feetPosition.z, o.light.kind, o.light.intensity]), [[3, 1, "spot", 2], [1, 5, "spot", 2]]);
  assert.equal(lights(plan("aab\n   \nbb ")).length, 2);
  ctx.place.terrain.lighting.perRoom = false;
  assert.deepEqual(lit().map((o) => [o.feetPosition.x, o.feetPosition.z]), [[1, 1], [3, 1], [5, 1], [1, 5], [3, 5]]);
  ctx.place.terrain.lighting = { enabled: false };
  assert.equal(lit().length, 0);
  assert.deepEqual(faults, []);
  const warned = t.mock.method(console, "warn", () => {}), row = "a ".repeat(20), many = Array(15).fill(row).join("\n\n") + "\n\naaa";
  const kept = lights(plan(many));
  assert.equal(kept.length, 256);
  assert.deepEqual([kept[0].feetPosition.x, kept[0].feetPosition.z], [3, 61]);
  assert.equal(warned.mock.callCount(), 1);
  assert.match(warned.mock.calls[0].arguments[0], /301 rooms: the 256 largest/);
  assert.equal(lights(plan("a a")).length, 2);
  assert.equal(warned.mock.callCount(), 1);
});
