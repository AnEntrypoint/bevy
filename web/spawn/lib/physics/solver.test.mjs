import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import * as layout from "./layout.js";
import { Stage, opens, physicsOf } from "./stage.mjs";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const cache = here("../../../../target/spawn-library"), engine = here("../../engine");
const cached = existsSync(cache) ? readdirSync(cache).find((name) => existsSync(resolve(cache, name, ".names.json"))) : undefined;
const library = process.env.SPAWN_LIBRARY ?? (cached && resolve(cache, cached)), built = process.env.SPAWN_PHYSICS_WASM ?? engine;
const glueName = ["spawn", "jayzee_spawn"].find((name) => existsSync(resolve(built, name + "_bg.wasm")));
const skip = !library || !existsSync(library) ? "no library cache in target/spawn-library and no SPAWN_LIBRARY" : glueName === undefined ? "no engine wasm in web/spawn/engine and no SPAWN_PHYSICS_WASM" : false;

test("the page and the solver lay the room by the same numbers", () => {
  const rust = readFileSync(here("../../../../crates/spawn/src/physics/layout.rs"), "utf8");
  for (const [name, to] of Object.entries(layout)) {
    if (name === "NUMBERS") continue;
    const said = new RegExp("^pub const " + name + ": \\w+ = ([\\d.]+);", "m").exec(rust);
    assert.equal(Number(said?.[1]), to, name);
  }
});

const both = {};
async function stages() {
  if (both.ours === undefined) {
    opens(library);
    const glue = await import(resolve(built, glueName + ".js"));
    const engine = await glue.default({ module_or_path: readFileSync(resolve(built, glueName + "_bg.wasm")) });
    const { setEngine } = await import("data:text/javascript,export let engine = null; export function setEngine(to) { engine = to; }");
    setEngine(engine);
    both.ours = await physicsOf("ours", library);
    both.theirs = await physicsOf("theirs", library);
  }
  return ["ours", "theirs"].map((whose) => new Stage(both[whose]));
}

const near = (is, wants, within, what) => assert.ok(Math.abs(is - wants) <= within, what + ": " + is + " is not " + wants + " within " + within);
const ground = (s, more) => s.body(1, 2, [0, -1, 0], [200, 1, 200], 0, more);

test("a wall of crates settles where the library's solver settles it, and rests", { skip }, async () => {
  for (const s of await stages()) {
    ground(s);
    const all = [];
    for (let row = 0; row < 8; row++) for (let k = 0; k < 8 - row; k++) all.push(s.body(3, 2, [k * 1.02 + row * 0.51, 0.5 + row, 0], [0.5, 0.5, 0.5], 20));
    let rested = false;
    for (let k = 0; k < 300; k++) { s.step(); rested ||= all.every((i) => s.S.rest[i] === 1); }
    near(s.x(all.at(-1))[1], 7.5, 0.06, "the top");
    assert.ok(rested, "it rests");
  }
});

test("shapes of every kind come to lie as the library lays them", { skip }, async () => {
  const lie = (await stages()).map((s) => {
    ground(s);
    const ball = s.body(3, 0, [0, 2, 0], [0.4, 0, 0], 5, { bounce: 0.3, roll: 0.05 });
    const capsule = s.body(3, 1, [4, 2, 0], [0.3, 0.5, 0], 5);
    const box = s.body(3, 2, [8, 2, 0], [0.5, 0.2, 0.7], 5, { v: [1, 0, 0] });
    s.run(300);
    return [ball, capsule, box].map((i) => s.x(i));
  });
  for (let k = 0; k < 3; k++) { near(lie[0][k][1], lie[1][k][1], 0.01, "height of " + k); near(lie[0][k][0], lie[1][k][0], 0.15, "way of " + k); }
});

test("what a crate is struck with is told as the library tells it", { skip }, async () => {
  const told = (await stages()).map((s) => {
    ground(s);
    const box = s.body(3, 2, [0, 0.55, 0], [0.5, 0.5, 0.5], 10, { v: [0, -6, 0] });
    s.step();
    const u = s.core.PS;
    return { blow: s.S.mH[0], other: s.S.mH[1], closes: s.S.pF[15], most: [0, 1, 2, 3].reduce((sum, k) => sum + s.S.pF[k * u + 16], 0), v: s.v(box)[1] };
  });
  for (const k of ["blow", "other", "closes"]) near(told[0][k], told[1][k], 1e-5, k);
  near(told[0].most, told[1].most, told[1].most * 0.15, "most");
});

test("a belt, a carrier and a slope act as the library has them", { skip }, async () => {
  for (const s of await stages()) {
    const belt = s.body(1, 2, [0, -1, 0], [20, 1, 20]);
    s.S.surf.set([2, 0, 0], belt * 3); s.S.belts = true;
    const box = s.body(3, 2, [0, 0.5, 0], [0.5, 0.5, 0.5], 10);
    const lift = s.body(2, 2, [50, -1, 0], [2, 1, 2], 0, { v: [1, 0.5, 0] });
    const load = s.body(3, 2, [50, 0.5, 0], [0.5, 0.5, 0.5], 10);
    s.run(120);
    near(s.v(box)[0], 2, 0.02, "belt");
    near(s.v(load)[0], 1, 0.02, "carried along");
    near(s.v(load)[1], 0.5, 0.02, "carried up");
    near(s.x(lift)[0], 52, 1e-6, "the carrier");
    s.S.belts = false; s.S.surf.fill(0);
  }
});

test("joints hold as the library's do", { skip }, async () => {
  const ends = (await stages()).map((s) => {
    const { joints: k } = s, post = s.body(1, 2, [0, 10, 0], [0.1, 0.1, 0.1]);
    let from = post;
    for (let n = 0; n < 6; n++) { const link = s.body(3, 2, [0.5 + n, 10, 0], [0.45, 0.1, 0.1], 2); s.joint(n % 2 ? k.HINGE : k.BALL, from, link, [n, 10, 0], [0, 0, 1], [1, 0, 0]); from = link; }
    const arm = s.body(3, 2, [20, 10, 0], [0.5, 0.1, 0.1], 5);
    s.joint(k.HINGE, post, arm, [20, 10, 0], [0, 0, 1], [1, 0, 0], { 22: -0.5, 23: 0.5, 24: 1, 25: 50 });
    const hung = s.body(3, 2, [30, 8, 0], [0.2, 0.2, 0.2], 5);
    s.joint(k.ROPE, post, hung, [30, 10, 0], [0, 1, 0], [1, 0, 0], { 5: 0, 4: 0, 3: 0, 22: 0, 23: 2 });
    s.run(400);
    const apart = (k) => { const o = k * 40, to = [0, 0, 0], at = (i, from) => { s.core.turnedBy(s.S.q, i * 4, s.J.f[from], s.J.f[from + 1], s.J.f[from + 2], false, to, 0); return s.x(i).map((c, n) => c + to[n]); }, a = at(s.J.a[k], o), b = at(s.J.b[k], o + 3); return Math.hypot(...a.map((c, n) => c - b[n])); };
    return { chain: Math.max(...[0, 1, 2, 3, 4, 5].map(apart)), arm: s.S.q[arm * 4 + 2], rope: s.x(hung)[1] };
  });
  assert.ok(ends[0].chain < Math.max(5e-3, ends[1].chain), "chain apart " + ends[0].chain + ", library " + ends[1].chain);
  near(ends[0].arm, ends[1].arm, 0.01, "arm");
  near(ends[0].rope, 8, 0.03, "rope");
  near(ends[1].rope, 8, 0.03, "rope of theirs");
});

test("what is told, pushed, flat, bounced or thrown goes as the library has it go", { skip }, async () => {
  const went = (await stages()).map((s) => {
    ground(s);
    const told = s.body(3, 2, [0, 5, 0], [0.5, 0.5, 0.5], 10, { lock: 4, v: [1, 0, 0] });
    s.S.tv.set([1, 0, 0, 0, 0, 0], told * 6);
    const pushed = s.body(3, 0, [20, 5, 0], [0.5, 0, 0], 10);
    s.S.push.set([0, 9.8, 0, 0, 3, 0], pushed * 6); s.S.pushed = true;
    s.S.damp[pushed * 2 + 1] = 0.5;
    const flat = s.body(3, 2, [40, 3, 1], [0.5, 0.5, 0.5], 10, { lock: 1, v: [0, 0, 2], w: [1, 1, 0] });
    const bounced = s.body(3, 0, [60, 3, 0], [0.5, 0, 0], 10, { bounce: 0.8 });
    const thrown = s.body(3, 2, [80, 0.6, 0], [0.5, 0.5, 0.5], 10, { v: [6, 0, 0] });
    let high = 0, fell = false;
    for (let k = 0; k < 180; k++) { s.step(); const y = s.x(bounced)[1]; fell ||= y < 0.6; if (fell) high = Math.max(high, y); }
    s.S.pushed = false;
    return { told: s.x(told)[0], held: s.x(told)[1], pushed: s.x(pushed)[1], spun: s.S.w[pushed * 3 + 1], flat: s.x(flat)[1], flatZ: s.x(flat)[2], high, thrown: s.x(thrown)[0] };
  });
  for (const [k, within] of Object.entries({ told: 1e-3, held: 1e-2, pushed: 1e-3, spun: 0.02, flat: 0.01, flatZ: 1e-12, high: 0.15, thrown: 0.15 })) near(went[0][k], went[1][k], within, k);
});

test("a car on wheels goes as the library's does", { skip }, async () => {
  const cars = (await stages()).map((s) => {
    const { WHEEL } = s.joints;
    ground(s, { friction: 1 });
    const car = s.body(3, 2, [0, 1, 0], [1, 0.3, 2], 1000), wheels = [];
    for (const [x, z] of [[-1.3, -1.5], [1.3, -1.5], [1.3, 1.5], [-1.3, 1.5]]) {
      const wheel = s.body(3, 0, [x, 0.4, z], [0.4, 0, 0], 20, { friction: 1 });
      s.joint(WHEEL, car, wheel, [x, 0.4, z], [0, 1, 0], [1, 0, 0], { 22: -0.2, 23: 0.2, 24: 10, 25: 200, 26: 30000, 27: 3000, 29: z < 0 ? 0.1 : 0 });
      wheels.push(wheel);
    }
    s.run(240);
    return { x: s.x(car)[0], y: s.x(car)[1], z: s.x(car)[2], speed: Math.hypot(...s.v(car)) };
  });
  near(cars[0].y, cars[1].y, 0.01, "height"); near(cars[0].speed, cars[1].speed, 0.2, "speed");
  near(cars[0].x, cars[1].x, 1, "x"); near(cars[0].z, cars[1].z, 1, "z");
});

test("who is set down deep in a row of crates parts it without a throw", { skip }, async () => {
  for (const s of await stages()) {
    ground(s);
    const row = [];
    for (let k = 0; k < 4; k++) row.push(s.body(3, 2, [0.8 + k * 1.001, 0.5, 0], [0.5, 0.5, 0.5], 20));
    s.body(2, 1, [0, 0.9, 0], [0.4, 0.5, 0], 0, { lock: 2 });
    s.run(240);
    assert.ok(s.x(row[3])[0] < 5.5, "the last went to " + s.x(row[3])[0]);
  }
});

test("a middle that went through a face stands before it", { skip }, async () => {
  const [s] = await stages(), { S } = s;
  const wall = s.body(1, 2, [0, 0, 0], [5, 0.1, 5]), shot = s.body(3, 0, [0, -1, 0], [0.1, 0, 0], 1, { v: [0, -60, 0] });
  s.core.begin(); s.core.active(wall, false); s.core.active(shot, true); s.core.turned(wall);
  S.dp.set([0, -2, 0], shot * 3); S.pa[0] = wall; S.pb[0] = shot; S.th[shot] = 1; S.tn[0] = 0; S.clear[shot] = 0;
  const { keepsOut } = await import(new URL("./rest.js", import.meta.url).href + "?whose=ours"), land = S.land;
  S.land = {}; keepsOut(); S.land = land;
  near(s.x(shot)[1], 0.101, 1e-6, "place"); near(s.v(shot)[1], 0, 1e-6, "speed");
});

test("two thousand crates awake are solved in a small multiple of the library's time", { skip }, async () => {
  const took = (await stages()).map((s) => {
    ground(s);
    for (let x = 0; x < 20; x++) for (let z = 0; z < 20; z++) for (let y = 0; y < 5; y++) s.body(3, 2, [x * 1.5, 0.5 + y, z * 1.5], [0.5, 0.5, 0.5], 20);
    let spent = 0;
    const solve = s.core.solve;
    s.run(20);
    for (let k = 0; k < 60; k++) {
      s.core.begin();
      for (const i of s.list) s.core.active(i, s.S.kind[i] !== 1);
      s.core.sweep(s.list, s.list.length, 1 / 60); s.core.collide(1 / 60);
      const at = performance.now();
      solve(1 / 60, 2);
      spent += performance.now() - at;
    }
    return spent / 60;
  });
  console.log("solve of 2000 crates, ms a step: avian " + took[0].toFixed(2) + ", library " + took[1].toFixed(2));
  assert.ok(took[0] < took[1] * 5);
});
