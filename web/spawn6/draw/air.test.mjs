import test from "node:test";
import assert from "node:assert/strict";
import { desk, faults, Budget } from "./desk.mjs";
import * as THREE from "./three.mjs";
import { readyKinds, shared, looks, looked } from "./materials.mjs";
import { settlePrograms } from "./gpu.mjs";
import { sun, air, heaven as more, readyLight, lamps, sizeShades } from "./light.mjs";
import { View, main, Matrix4, Vector3, Quaternion, WIND } from "./view.mjs";
import { shown } from "./rows.mjs";
import { Things } from "./things.mjs";
import { Mesh } from "./meshes.mjs";
import { Look } from "./materials.mjs";
import { weave } from "./weave.mjs";
import { TSL } from "./nodes.mjs";
import { target, paint } from "./frame.mjs";
import * as PORTALS from "./portals.mjs";
import { TURNS, fovOf, CUBE_AT, cube, drawCube } from "./cube.mjs";
import { roomFor } from "./rooms.mjs";
import { moduleOf, engineScripts, pictureOf, settlePictures, shrinkPictures } from "./pictures.mjs";
import * as PAINTED from "./painted.mjs";
import { sheetProgram } from "./fx.mjs";
import { dressOf } from "./dress.mjs";
import { mkdtemp, writeFile, rm } from "node:fs/promises";
import { existsSync } from "node:fs";
import { execFile } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import * as SKY from "./sky.mjs";
import * as WATER from "./water.mjs";
import * as VIEWS from "./views.mjs";
import * as POST from "./post.mjs";
import * as FX from "../builtin/postfx.mjs";
import * as WET from "../builtin/water.mjs";

const passes = [], copies = [], submits = [], states = [], shaders = [];
const READY = await (async () => { const { settlePrograms: settle } = await import("./gpu.mjs"); let found = null; desk.engine = { draw_program: () => undefined, draw_program_state: () => found, draw_program_fault: () => "" }; const { makeProgram } = await import("./gpu.mjs"); const its = makeProgram("probe", "probe", "probe"); for (const state of [0, 1, 2]) { found = state; settle(() => {}); if (its.ready) return state; } throw new Error("no state is ready"); })();
desk.engine = new Proxy({ draw_program: (id, state, words) => { states.push(state); shaders.push(words); return undefined; }, draw_program_state: () => READY, draw_pass: (words) => { passes.push(Array.from(words)); return true; }, draw_copy: (whole, from, to) => { copies.push([from, to]); return true; }, draw_submit: () => { submits.push(desk.frame); return 1; } }, { get: (its, name) => its[name] ?? (() => true) });
Object.assign(desk, { limits: { maxTextureDimension2D: 8192, maxTextureDimension3D: 2048 }, features: new Set(), wide: 800, high: 400, ratio: 1, quality: "high", frame: 1, dt: 0.016, time: 1 });
readyKinds(); readyLight();
const settle = () => settlePrograms((its) => { throw new Error(its.lost); });
const near = (a, b, by = 1e-3, says = "") => [...a].forEach((v, k) => assert.ok(Math.abs(v - b[k]) < by, says + " " + [...a] + " is not " + b));
const told = () => faults.length ?? faults.size ?? 0;
const L = SKY.LIGHT_AT, lum = (c) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2], three = (out, k) => [out[k], out[k + 1], out[k + 2]];
const at = (atmosphere, hour = SKY.hourOf(atmosphere, 0), more = {}) => SKY.solve(atmosphere, { hour, ...more });

test("the hour follows the clock, its bands, its frozen hand and its length", () => {
  assert.equal(SKY.hourOf({}, 0), null);
  assert.equal(SKY.hourOf({ timeOfDay: 17.2 }, 5), 17.2);
  assert.equal(SKY.hourOf({ timeOfDay: 3, cycle: { frozen: 10 } }, 5), 10);
  assert.equal(SKY.hourOf({ cycle: { periodMs: 24000, epoch: 1000 } }, 7000), 6);
  assert.equal(SKY.hourOf({ cycle: { lengthSeconds: 240, startTime: 6 } }, 0, 60), 12);
  assert.equal(SKY.hourOf({ cycle: { lengthSeconds: 240, startTime: 20 } }, 0, 60), 2);
  const bands = { cycle: { periodMs: 1000, bands: [[6, 1], [18, 3]] } }, night = 12 / 3, whole = 12 + night;
  assert.ok(Math.abs(SKY.hourOf(bands, 0) - 0) < 1e-9);
  assert.ok(Math.abs(SKY.hourOf(bands, (1000 * 2) / whole) - 6) < 1e-6);
  assert.ok(Math.abs(SKY.hourOf(bands, (1000 * 14) / whole) - 18) < 1e-6);
  let last = -1;
  for (let k = 0; k < 100; k++) { const hour = SKY.hourOf(bands, k * 10); assert.ok(hour > last && hour < 24); last = hour; }
  assert.ok(SKY.isTurning({ cycle: { periodMs: 5 } }) && !SKY.isTurning({ cycle: { frozen: 3, periodMs: 5 } }));
});

test("the sun stands where the reference says at every hour", () => {
  const up = (hour, its = {}) => (Math.asin(SKY.sunWay(its, hour)[1]) * 180) / Math.PI;
  assert.ok(Math.abs(up(6)) < 1e-6 && Math.abs(up(18)) < 1e-6 && Math.abs(up(12) - 65) < 1e-6);
  assert.ok(Math.abs(up(17) - 14) < 1 && Math.abs(up(17.5) - 7) < 0.6);
  assert.ok(up(0) < -60);
  near(SKY.sunWay({ sun: { rotation: { pitch: 0, yaw: 0 } } }, null), [0, 0, -1]);
  near(SKY.sunWay({ sun: { rotation: { pitch: 0, yaw: 180 } } }, 9), [0, 0, 1]);
  assert.ok(SKY.sunWay({}, 6)[0] > 0.9 && SKY.sunWay({}, 18)[0] < -0.9);
  assert.ok(SKY.sunShare(up(12)) === 1 && Math.abs(SKY.sunShare(up(17.5)) - 0.35) < 0.08 && SKY.sunShare(up(18)) < 1e-9);
  assert.ok(SKY.moonShare(up(18.9)) > 0.98 && SKY.moonShare(up(18.3)) === 0);
});

test("a day is bright and blue, an evening warm, a night dark and lit by the moon", () => {
  const noon = at({ timeOfDay: 12 }), dusk = at({ timeOfDay: 17.6 }), night = at({ timeOfDay: 0 }), dark = at({ timeOfDay: 0, moon: { enabled: false } });
  assert.ok(noon[L.zenith + 2] > noon[L.zenith] * 1.6);
  assert.ok(lum(three(noon, L.zenith)) > 0.08 && lum(three(noon, L.zenith)) < 1.5, "zenith " + three(noon, L.zenith));
  assert.ok(lum(three(noon, L.horizon)) > lum(three(noon, L.zenith)));
  assert.ok(Math.abs(Math.max(...three(noon, L.sun)) - 0.82 * Math.PI) < 0.4 && noon[L.body] === 1 && noon[L.shadow] === 1);
  assert.ok(dusk[L.sun] > dusk[L.sun + 2] * 1.4);
  assert.equal(night[L.body], 2);
  assert.ok(night[L.to + 1] > 0.5 && night[L.sun + 2] > night[L.sun] && lum(three(night, L.sun)) < 0.8);
  assert.ok(lum(three(night, L.zenith)) < 0.02);
  assert.ok(lum(three(dark, L.sun)) === 0 && dark[L.body] === 0);
  for (let hour = 0; hour < 24; hour += 0.5) for (const v of at({ timeOfDay: hour, clouds: { density: 0.5 }, fog: { kind: "linear", near: 1, far: 9 } })) assert.ok(Number.isFinite(v), "hour " + hour);
});

test("light, fog, wind and clouds are as written, with the reference's defaults", () => {
  const bare = at({ sky: { kind: "color", color: "#808080" } });
  assert.ok(bare[L.shadow] === 0 && bare[L.ambient] > 0 && lum(three(bare, L.sun)) > 0);
  const hall = at({ sky: { kind: "gradient", horizon: "#ff0000", zenith: "#0000ff" }, cycle: { frozen: 10 }, sun: { rotation: { pitch: 48, yaw: 150 }, light: { intensity: 1.6, shadow: { softness: 0.6 } } }, hemisphere: { skyColor: "#ffffff", groundColor: "#000000", intensity: 0.7 }, fog: { kind: "linear", near: 70, far: 220, color: "#ffffff" } });
  near(three(hall, L.sun), [1.6 * Math.PI, 1.6 * Math.PI, 1.6 * Math.PI]); near(three(hall, L.sky), [0.7, 0.7, 0.7]); near(three(hall, L.ground), [0, 0, 0]);
  assert.ok(hall[L.surround] === 0 && hall[L.near] === 70 && hall[L.far] === 220 && hall[L.kind] === 1 && hall[L.follows] === 0);
  assert.ok(Math.abs(hall[L.soft] - 2.8) < 1e-5);
  near(three(hall, L.fog), [1, 1, 1], 0.05);
  const free = at({ timeOfDay: 12, fog: { kind: "exponential", density: 0.01, height: { falloff: 20 } } });
  assert.ok(free[L.kind] === 2 && free[L.follows] === 1 && free[L.falloff] === 20 && free[L.surround] > 0);
  near(three(free, L.fog), three(free, L.horizon));
  assert.ok(lum(three(at({ timeOfDay: 0, fog: { kind: "linear", color: "#ffffff" } }), L.fog)) < 0.4);
  const blown = at({ wind: { direction: 90, speed: 2 } });
  near([blown[L.wind], blown[L.wind + 1], blown[L.blow]], [-1, 0, 2]);
  const cloudy = at({ timeOfDay: 12, clouds: { density: 0.2, opacity: 0.7, altitude: 600, thickness: 900 } });
  near(cloudy.subarray(48, 52), [1, 0.2, 600, 900]); assert.equal(cloudy[L.shade], 1);
  assert.equal(at({ timeOfDay: 12, clouds: { enabled: false } })[48], 0);
  assert.throws(() => at({ sky: { kind: "wallpaper" } }), /no sky of the kind/);
});

const row = (id, data, extra = {}) => ({ id, name: id, num: extra.num ?? 1, kind: "object", alive: true, place: "yard", parent: null, children: [], data, ...extra });
const PLACE = row("yard", { atmosphere: { timeOfDay: 12, clouds: { density: 0.4 }, wind: { direction: 0, speed: 2 }, wet: 0.5 } }, { num: 0, kind: "place" }), DEN = row("den", { atmosphere: { timeOfDay: 0 } }, { num: 9, kind: "place" });
const poses = new Map(), ground = { kind: "off" };
const lots = new Map([["yard", { row: PLACE, rows: [], ground }], ["den", { row: DEN, rows: [], ground }]]);
const player = row("player/me", {}, { num: 3, kind: "player" });
desk.site = { config: {}, lines: {} };
desk.world = {
  lots, columns: { drawnFeet: new Float64Array(64), drawnTurn: new Float64Array(64) }, view: { hidePlayer: false }, placeRow: (name) => lots.get(name)?.row ?? null, localPlayer: () => player, now: () => 0, timeOf: () => 0,
  layPlace: (name) => lots.get(name), named: (id, place) => lots.get(place)?.rows.find((one) => one.id === id) ?? null, poseOf: (its, out) => { out.set(poses.get(its.id) ?? [0, 0, 0, 0, 0, 0, 1]); return out; }, scaleOf: () => ({ x: 1, y: 1, z: 1 }), travel: { spawnPoint: () => ({ feet: { x: 0, y: 0, z: 0 }, turn: null }) },
};

test("no star is cut off at the edge of its cell, and a dark sky shows thousands, not tens of thousands", () => {
  const { SKY: words } = SKY, [, first, more] = /let many = ([\d.]+) \+ ([\d.]+) \* f32\(layer\)/.exec(words).map(Number), share = Number(/sky\.stars\.x \* ([\d.]+)/.exec(words)[1]), layers = Number(/layer < (\d+)/.exec(words)[1]);
  const part = (v) => v - Math.floor(v), dice = (x, y, z) => { const q = [part(x * 0.1031), part(y * 0.103), part(z * 0.0973), part(x * 0.1099)], sum = q[0] * (q[3] + 33.33) + q[1] * (q[2] + 33.33) + q[2] * (q[0] + 33.33) + q[3] * (q[1] + 33.33), [a, b, c, d] = q.map((v) => part(v + sum)); return [part((a + b) * c), part((a + c) * d), part((b + c) * b), part((c + d) * a)]; };
  let count = 0;
  for (let layer = 0; layer < layers; layer++) {
    const many = first + more * layer, end = Math.ceil(many) + 1, rim = Math.min(2.35 * 0.0012 * 0.62 * 1.5 * many, 0.3);
    for (let x = -end; x < end; x++) for (let y = -end; y < end; y++) for (let z = -end; z < end; z++) {
      const cell = [x, y, z], d = dice(...cell.map((v) => v + layer * 71));
      if (d[3] > share) continue;
      const star = cell.map((v, k) => v + 0.2 + 0.6 * d[k]), long = many / Math.hypot(...star), seat = star.map((v, k) => v * long - cell[k]);
      if (seat.every((v) => v >= rim && v <= 1 - rim)) count++;
    }
  }
  assert.ok(count > 5000 && count < 14000, "a whole sky holds " + count);
  assert.match(words, /if \(any\(seat < vec3f\(rim\)\) \|\| any\(seat > vec3f\(1\.0 - rim\)\)\) \{ continue; \}/);
});

test("the clouds start at nine even offsets in every block of nine points, so their mean shows no pattern", () => {
  const [, a, b, many] = /seat\.x \* (\d+) \+ seat\.y \* (\d+)\) % (\d+)/.exec(SKY.CLOUDS).map(Number);
  for (let left = 0; left < 3; left++) for (let top = 0; top < 3; top++) { const seen = new Set(); for (let k = 0; k < 9; k++) seen.add((((left + (k % 3)) % 3) * a + ((top + Math.floor(k / 3)) % 3) * b) % many); assert.equal(seen.size, 9); }
  assert.match(SKY.EVEN, /i < 9/); assert.doesNotMatch(SKY.CLOUDS, /52\.98/);
});

test("the picture opens when nothing is owed, waits while the ground still grows, and gives up only at a standstill", async () => {
  const { Opening } = await import("./index.mjs"), calm = new Opening(0);
  assert.deepEqual([calm.step(10, 1, 0, true), calm.step(20, 0, 0, false), calm.step(30, 0, 0, true), calm.step(40, 0, 0, true), calm.step(50, 0, 0, true)], [false, false, false, false, true]);
  const slow = new Opening(0); let now = 0;
  for (let turn = 0; now < 55000; now += 5000) assert.equal(slow.step(now, 1, turn++, true), false, "at " + now);
  assert.equal(slow.step(60001, 1, 99, true), true);
  const still = new Opening(0); still.step(0, 2, 5, true); assert.equal(still.step(9000, 2, 5, true), false); assert.equal(still.step(10001, 2, 5, true), true);
});

test("the sky stage draws its clouds, its surroundings and itself, and eases a change", async () => {
  desk.place = "yard";
  main.look(new Vector3(0, 2, 0), new Quaternion(), { fov: 60, near: 0.1, far: 500, wide: 800, high: 400 });
  const stage = await SKY.install({}), before = told();
  stage.enter("yard");
  for (let k = 0; k < 40; k++) { desk.frame++; desk.time += 0.05; stage.before(0.05, 1, new Budget(5)); settle(); stage.compute(); stage.round(); }
  assert.ok(SKY.cloudMaps.sweeps > 0 && SKY.cloudMaps.isShaded && SKY.cloudMaps.noised === 64); assert.equal(new Set(["old", "fresh", "next", "rough"].map((name) => SKY.cloudMaps[name].id)).size, 4);
  const items = []; stage.solid(items); assert.equal(items.length, 1); assert.equal(stage.round(), true);
  near([WIND[0], WIND[1]], [0, -1]); assert.equal(SKY.weather.wet, 0.5); assert.ok(more[11] > 0.9 && sun.shadow === 1 && air.surround > 0);
  const was = sun.to[0]; PLACE.data.atmosphere = { ...PLACE.data.atmosphere, timeOfDay: 9 };
  const { watchers } = await import("./rows.mjs"); for (const fn of watchers) fn(PLACE, "atmosphere.timeOfDay", 9);
  stage.before(0.016, 1, new Budget(5)); const now = sun.to[0]; for (let k = 0; k < 60; k++) stage.before(0.05, 1, new Budget(5));
  assert.ok(now > was && sun.to[0] > now, "eased from " + was + " over " + now + " to " + sun.to[0]);
  player.data.atmosphere = { timeOfDay: 0, clouds: null }; for (const fn of watchers) fn(player, "atmosphere.timeOfDay", 0);
  stage.before(0.05, 1, new Budget(5)); for (let k = 0; k < 90; k++) stage.before(0.05, 1, new Budget(5));
  assert.ok(more[21] === 2 && more[10] < 0.01, "the player's own night");
  delete player.data.atmosphere; for (const fn of watchers) fn(player, "atmosphere", undefined);
  assert.equal(told(), before);
});

test("a sky script reads its ray, its live parameters, lists, grids and clouds", () => {
  const its = new SKY.SkyScript((ray, world) => TSL.mix(world.param("low", "#ff0000"), world.param("high", [0, 0, 1]), ray.direction.y.clamp(0, 1)).add(world.param("stops", [[1, 2, 3], [4, 5, 6]]).element(1)).add(world.param("grid", { size: [2, 1], data: [0, 1] }).sample(TSL.vec2(0.5))).add(world.clouds().rgb).add(world.sun.disc()), "sky.js", { low: "#00ff00" });
  near(its.seats.get("low").node.value.toArray(), [0, 1, 0]);
  its.write({ low: [0.5, 0, 0], stops: [[1, 2, 3], [7, 8, 9]] });
  near(its.seats.get("low").node.value.toArray(), [0.5, 0, 0]); near(its.tables.get("stops").list[1].toArray(), [7, 8, 9]);
  assert.ok(its.usesClouds && /equal/.test(its.main.state) && !/depth depth32float/.test(its.round.state));
  assert.throws(() => new SKY.SkyScript(() => 3, "bad.js", {}), /no colour/);
});

const lifted = (x, z, t, given) => { const { intensity = 0.5, frequency = 7.3728, span = 1e4 } = given, by = frequency / 7.3728; let y = 0; for (const w of WATER.WAVES) { const s = Math.min(1, Math.max(0, w.long / by / span - 0.5) * 2); y += (w.high / by) * intensity * (1 - s * s * (3 - 2 * s)) * Math.sin(((w.x * x + w.z * z) * w.k * by) - w.pace * Math.sqrt(by) * t + w.phase); } return y; };
test("the water's heights are one table on the processor and in the shader", () => {
  for (const [x, z, t] of [[0, 0, 0], [3, -7, 2.5], [120, 44, 90]]) assert.ok(Math.abs(WATER.heightAt(x, z, t, { intensity: 0.8 }) - lifted(x, z, t, { intensity: 0.8 })) < 1e-9);
  const rows = [.../WAVE_WAYS = array<vec4f, \d+>\((.*)\);/.exec(WATER.WATER)[1].matchAll(/vec4f\(([^)]*)\)/g)].map((m) => m[1].split(",").map(Number));
  WATER.WAVES.forEach((w, k) => near(rows[k], [w.x, w.z, w.k, w.high], 1e-6));
  assert.equal(WATER.heightAt(1, 1, 1, { span: 0.5 }), 0);
  assert.ok(Math.abs(WATER.heightAt(0, 0, 0, { intensity: 0, swell: 1 })) <= 1);
});

const LAYOUT = new Mesh(WATER.discShape(3)).layout, kept = (made) => { shaders.push(made.words); return made; }, woven = (material) => kept(weave(material, LAYOUT, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" }));
test("water dresses a sheet with every key of its spec and bends with the waves", () => {
  const made = WATER.waterKind({ kind: "water" }, { field: { lifts: true, span: 40, level: 2 } }), look = new Look(made.kind);
  made.write(look, { kind: "water", color: "#204060", opacity: 0.8, waveIntensity: 0.7, waveHeightScale: 2, flowDirection: [0, 2], flowSpeed: 0.3, causticsEnabled: false, crestFoamStrength: 0.9, depthColorDistance: 11 });
  const w = (k) => looks.data[look.at * looks.wide + 4 * 8 + k];
  near([w(3), w(4), w(5), w(6), w(8), w(9), w(10), w(21), w(22), w(24)], [0.8, 1.4, 1, 40, 0, 1, 0.3, 0.9, 0, 11]);
  assert.match(woven(made.kind.material).words, /water_lift/);
  assert.equal(made.kind.phase, "glass");
  assert.notEqual(WATER.waterKind({ kind: "water" }, {}).kind, made.kind);
  assert.deepEqual(WATER.liquidOf("water"), { kind: "water" }); assert.equal(WATER.liquidOf({ material: "scripts/slime.js" }).script, "scripts/slime.js"); assert.ok(WATER.liquidOf("lava").emissive);
});

test("lakes, rivers and painted water have the ground's own shape", () => {
  const up = ({ positions: p, indices }) => { for (let k = 0; k < indices.length; k += 3) { const [a, b, c] = [indices[k], indices[k + 1], indices[k + 2]].map((i) => [p[3 * i], p[3 * i + 2]]), area = (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1]); assert.ok(area > -1e-6, "a face looks down"); } };
  const disc = WATER.discShape(10); up(disc); assert.ok(Math.max(...disc.positions) <= 10.001);
  const river = WATER.riverShape([[0, 2, 0], [20, 1, 0], [40, 0, 0]], 3, false); up(river); near([river.uvs[6], river.uvs[7]], [1.25, 0], 0.1); assert.ok(river.positions[1] > river.positions.at(-2));
  const pond = WATER.pondShape({ read: (_, x, z) => (Math.hypot(x - 8, z - 8) < 3 ? 0.5 : 0), heightAt: () => 4 }, "terrain:water", "0,0"); up(pond);
  for (let k = 1; k < pond.positions.length; k += 3) assert.ok(Math.abs(pond.positions[k] - 4.5) < 1e-6);
  assert.equal(WATER.pondShape({ read: () => 0, heightAt: () => 0 }, "terrain:water", "0,0"), null);
});

const seen = (words) => words.length > 200;
const asLook = (fn, params = {}) => new POST.LookOf({ look: fn }, "look.js", { params });
test("every effect of builtin/postfx and every export of builtin/water weaves", () => {
  const effects = { grade: (x) => FX.grade(x.scene, { exposure: 1.1, saturation: x.param("s", 0.9), contrast: 1.1, lift: [0.01, 0, 0], gamma: 1.1, gain: 1.1, temperature: 0.1, tint: 0.1, haze: 0.1 }), vignette: (x) => FX.vignette(x.scene, 0.4), grain: (x) => FX.grain(x.scene), film: (x) => FX.film(x.scene), tint: (x) => FX.tint(x.scene, "oklch(0.7 0.1 200)"), scanlines: (x) => FX.scanlines(x.scene), dotScreen: (x) => FX.dotScreen(x.scene), chromaticAberration: (x) => FX.chromaticAberration(x.scene), pixelate: (x) => FX.pixelate(x.scene), blur: (x) => FX.blur(x.scene), dof: (x) => FX.dof(x.scene, x.viewZ), bloom: (x) => FX.bloom(x.scene) };
  assert.deepEqual(Object.keys(FX).sort(), Object.keys(effects).sort());
  for (const name in effects) { const its = asLook(effects[name]); assert.ok(seen(its.final.words), name); assert.equal(new Set(its.final.pictures.map((one) => one.node.value)).size, its.final.pictures.length, name + " binds a picture twice"); its.drop(); }
  assert.equal(asLook(effects.blur).order.length, 1);
  assert.equal(asLook((x) => FX.chromaticAberration(FX.grade(x.scene, { exposure: 2 }))).order.length, 1);
  const p = TSL.screenUV, t = TSL.time, v = TSL.vec3(0, 1, 0), calls = { waterRippleSlope: [p, t], waterFoam: [p, t], waterFoamField: [p, t], waterFoamFieldLod: [p, t, p, 1, 0.1], waterFoamCoverage: [0.5, 0.5], waterTransmittance: [v, 2, 1], waterMedium: [v, v, v], waterUnderwaterDistortion: [p, t, 3, 9], waterRayBoxDistance: [v, v, v, v, 4], waterCaustics: [p, t], waterCausticsAt: [v, 2, v, t], waterCausticsRefracted: [v, 2, v, t], waterFresnel: [0.5] };
  assert.deepEqual(Object.keys(WET).sort(), Object.keys(calls).sort());
  for (const name in calls) assert.ok(seen(POST.weaveScreen(TSL.vec4(TSL.vec3(TSL.float(WET[name](...calls[name]).x ?? WET[name](...calls[name]))), 1)).words), name);
});

test("a look keeps its parameters live, asks again for structure, and says what it lacks", () => {
  const its = asLook((x) => FX.grade(x.scene, { exposure: x.param("push", 1) }).mul(x.params.loud ? 2 : 1), { push: 1.5 });
  assert.equal(its.seats.get("push").node.value, 1.5);
  its.write({ params: { push: 3 } }); assert.equal(its.seats.get("push").node.value, 3);
  assert.ok(its.fits({ params: { push: 9 } }) && !its.fits({ params: { push: 9, loud: true } }));
  assert.throws(() => asLook(() => 4), /no colour/);
  assert.throws(() => asLook((x) => { const a = x.target("a"); x.pass(a, () => x.scene); x.pass(a, () => x.scene); return x.scene; }), /two passes/);
  const before = told(), all = asLook((x) => { const p = TSL.screenUV; return x.scene.mul(x.cover.sample(p).r.oneMinus()).add(x.data.sample(p).xyz).add(x.data.size().x).add(x.additive.rgb).add(x.normal(p, { shading: true })).add(x.normal(p, { liquid: true })).add(x.viewZAt(p, { liquid: true })).add(x.worldPosition(p, { liquid: true })).add(x.cube.sample(TSL.vec3(0, 1, 0)).rgb).add(x.cube.rgb); });
  assert.equal(told(), before); assert.deepEqual([...all.wants].sort(), ["additive", "cover", "cube", "data", "normal"]); assert.deepEqual([...paint.extras.keys()].sort(), ["additive", "data", "normal"]);
  assert.ok(all.final.words.includes("texture_depth_2d") && all.final.words.includes("texture_2d_array"));
  all.drop(); assert.equal(paint.extras.size, 0); assert.ok(Object.values(POST.layersAsked).every((count) => count === 0));
});

const clipOf = (view, p) => { const m = view.clip.elements, q = [0, 1, 2, 3].map((k) => m[k] * p[0] + m[4 + k] * p[1] + m[8 + k] * p[2] + m[12 + k]); return [q[0] / q[3], q[1] / q[3], q[2] / q[3], q[3]]; };
test("a mirror shows a thing where its image stands, and nothing from behind the glass", () => {
  main.look(new Vector3(1, 2, 6), new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), 0.2), { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 });
  const view = new View(), eye = new Vector3(), turn = new Quaternion(), on = new Vector3(0, 1, 0), out = new Vector3(0, 0, 1);
  VIEWS.mirrored(main.world, on, out, eye, turn); near(eye.toArray(), [1, 2, -6]);
  view.look(eye, turn, { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 }); assert.ok(VIEWS.cutAt(view, on, out));
  for (const p of [[0.5, 1, 3], [-1, 2, 1], [0, 0, 5]]) { const real = clipOf(view, p), image = clipOf(main, [p[0], p[1], -p[2]]); near([-real[0], real[1]], [image[0], image[1]], 1e-5); assert.ok(real[2] < 1 && real[2] > 0); }
  assert.ok(clipOf(view, [0, 1, -0.5])[2] > 1); assert.ok(Math.abs(clipOf(view, [0.3, 1.2, 0])[2] - 1) < 1e-5);
});

test("a door shows the far place as it stands beyond the exit", () => {
  const from = new Matrix4().makeRotationY(0.4).setPosition(3, 0, 1), to = new Matrix4().makeRotationY(-1.1).setPosition(-20, 5, 8), eye = new Vector3(), turn = new Quaternion(), view = new View();
  main.look(new Vector3(2, 1.7, -4), new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), Math.PI), { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 });
  VIEWS.through(main.world, from, to, eye, turn); view.look(eye, turn, { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 });
  for (const p of [[0.5, 1, 0], [-0.4, 2, 0]]) { const here = new Vector3(...p).applyMatrix4(from), there = new Vector3(-p[0], p[1], -p[2]).applyMatrix4(to); near(clipOf(view, there.toArray()).slice(0, 2), clipOf(main, here.toArray()).slice(0, 2), 1e-5); }
});

test("a camera through three corners fills its picture with them, and cadences read", () => {
  const eye = new Vector3(0.5, 1, 3), its = VIEWS.windowed(eye, [[-1, 0, 0], [1, 0, 0], [-1, 1.5, 0]]), view = new View();
  view.look(eye, its.turn, { fov: its.fov, near: 0.05, far: 100, wide: 400, high: 300, shift: its.shift });
  near(clipOf(view, [-1, 0, 0]).slice(0, 2), [-1, -1], 1e-4); near(clipOf(view, [1, 0, 0]).slice(0, 2), [1, -1], 1e-4); near(clipOf(view, [-1, 1.5, 0]).slice(0, 2), [-1, 1], 1e-4);
  assert.deepEqual(["1s", "250ms", 500, undefined].map(VIEWS.secondsOf), [1, 0.25, 0.5, 0]); assert.throws(() => VIEWS.secondsOf("often"), /no cadence/);
  const turn = VIEWS.facing(new Vector3(0, 9, 0), new Vector3(0, 0, 0), new Quaternion()); near(new Vector3(0, 0, -1).applyQuaternion(turn).toArray(), [0, -1, 0]); near(new Vector3(0, 1, 0).applyQuaternion(turn).toArray(), [0, 0, -1]);
});

const hang = (id, num, view, z = -5) => { const its = row(id, { material: { view } }, { num }), matrix = new Matrix4().makeTranslation(0, 1, z), box = { min: [-1, -0.75, -0.05], max: [1, 0.75, 0.05] }; lots.get("yard").rows.push(its); poses.set(id, [0, 1, z, 0, 0, 0, 1]); shown[num] = { row: its, matrix, isHidden: false, parts: new Map(), box: () => box, see() {} }; return its; };
test("views are drawn one a frame, at their cadence, only while their face is seen", async () => {
  main.look(new Vector3(0, 1, 2), new Quaternion(), { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 });
  const stage = await VIEWS.install({}), before = told(), dress = (its, view) => { const made = VIEWS.viewKind({ kind: "standard", view }, { row: its }), look = new Look(made.kind); made.write(look, { view }); return { made, look, picture: made.pictures.view?.held }; };
  const far = row("back", { state: { link: "+yard#gate" } }, { num: 30, place: "den" }); lots.get("den").rows.push(far);
  const a = dress(hang("mirror", 20, null), { camera: "mirror" }), b = dress(hang("tv", 21, null), { camera: { eye: [3, 3, 3], aim: [0, 0, 0] }, cadence: "1s", size: 200 }), c = dress(hang("gate", 22, null), { link: "+den#back", spill: 2 }), d = dress(hang("behind", 23, null, 40), { camera: "mirror" }), abroad = dress(hang("abroad", 24, null), { link: "@someone/castle" });
  stage.before(0.02); settle();
  submits.length = 0; passes.length = 0;
  for (let k = 0; k < 12; k++) { desk.frame++; desk.time += 0.02; stage.before(0.02); }
  assert.equal(submits.length, 12); assert.ok(a.picture.texture && b.picture.texture && c.picture.texture && !d.picture.texture);
  assert.deepEqual([b.picture.texture.wide, b.picture.texture.high], [200, 150]);
  const heard = []; VIEWS.soundsThrough((one) => heard.push(one)); assert.equal(heard.length, 1); assert.deepEqual([heard[0].place, heard[0].share, heard[0].row.name], ["den", 1, "gate"]);
  assert.equal(looks.data[a.look.at * looks.wide + 32], 1); assert.equal(looks.data[d.look.at * looks.wide + 32], 0);
  assert.equal(c.picture.view.place, "den"); assert.ok([...lamps].some((lamp) => lamp.place === "yard" && lamp.range > 4));
  assert.equal(abroad.picture, undefined); assert.ok(looks.data[abroad.look.at * looks.wide] < 0.2);
  assert.equal(told(), before);
  const lost = dress(hang("lost", 25, null), { camera: { eye: [0, 0, 0], aim: "nobody" } }); for (let k = 0; k < 8; k++) { desk.time += 0.02; stage.before(0.02); }
  assert.equal(told(), before + 1); assert.ok(lost.picture.fault);
  assert.throws(() => VIEWS.viewKind({ view: {} }, { row: far }), /neither a link nor a camera/);
  for (const one of [a, b, c, d, lost]) one.picture.drop(); assert.equal([...lamps].length, 0); stage.end();
});

test("the picture is finished with bloom, tone, smoothing and marks", async () => {
  const { Texture, Buffer } = await import("./gpu.mjs"), size = { wide: 800, high: 400 };
  shared.bones ??= new Buffer(64);
  target.hdr = new Texture({ ...size, format: "rgba16float" }); target.depth = new Texture({ ...size, format: "depth32float" }); target.shown = new Texture(size);
  POST.post.enter("yard"); const before = told();
  for (let k = 0; k < 4; k++) { desk.frame++; POST.post.before(0.016, 1, new Budget(5)); passes.length = 0; POST.post.after(target, main); settle(); }
  assert.ok(passes.length > 8, passes.length + " passes");
  const quad = new Mesh({ positions: new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]), indices: new Uint32Array([0, 1, 2]) }), things = new Things(1); things.block(0, 0, 1); things.wear(quad, new Look(VIEWS.viewKind({ view: { link: "@a/b" } }, {}).kind), { place: "yard" });
  const marked = row("chest", {}, { num: 26 }); shown[26] = { row: marked, parts: new Map([["primitive", { things }]]), isHidden: false };
  POST.highlightSet(marked, { target: "chest", color: "#ffcc00", style: "pulse", duration: 0.05 }); assert.equal(POST.highlighted.size, 1);
  POST.post.before(0.016, 1, new Budget(5)); POST.post.after(target, main); settle(); POST.post.before(0.016, 1, new Budget(5)); POST.post.after(target, main);
  POST.post.before(0.1, 1, new Budget(5)); assert.equal(POST.highlighted.size, 0); assert.equal(told(), before);
  POST.highlightSet(marked, { style: "sparkle" }); assert.equal(told(), before + 1);
  for (const [name, count] of [["cover", 1], ["additive", 1]]) assert.equal(POST.layersAsked[name], 0, name + count);
  assert.equal(looked(8, 4).words, "looks[look_at + 8u]"); assert.ok(THREE.TSL && shared.blank);
});

const wearing = async (script, id, num, more = {}, data = {}) => { const its = hang(id, num, null); Object.assign(its.data, data); await moduleOf(script).ready; const dress = dressOf({ kind: "scripted", script, ...more }, { row: its, where: id }); await Promise.resolve(); return { its, dress }; };
test("a scripted glass reads its portal: state, sides, edge, ripples of who crosses", async () => {
  main.look(new Vector3(0, 1, 2), new Quaternion(), { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 });
  const { watchers } = await import("./rows.mjs"), stage = await VIEWS.install({}), before = told(), { its, dress } = await wearing("engine/portal-water", "pool", 40, {}, { state: { link: "+den" }, physics: { trigger: true } });
  desk.world.crossings = []; shown[40].parts.set("primitive", { pieces: [{ dress }] });
  assert.ok(dress.picture && dress.picture.seat > 0); const at = dress.picture.seat * PORTALS.ROOM, { cells } = PORTALS;
  assert.equal(looks.data[dress.look.at * looks.wide + PORTALS.SEAT], dress.picture.seat);
  let sawWaking = false;
  for (let k = 0; k < 60; k++) { desk.frame++; desk.time += 0.02; desk.dt = 0.02; stage.before(0.02); settle(); sawWaking ||= cells[at].x === PORTALS.WAKING; }
  assert.ok(sawWaking); assert.deepEqual([cells[at].x, cells[at].y, cells[at].w], [PORTALS.OPEN, 1, 1]);
  near([cells[at + 1].x, cells[at + 1].y], [2, 1.5]); near([cells[at + 2].x, cells[at + 2].y, cells[at + 2].z], [0, 0, 7]);
  near([cells[at + 3].x, cells[at + 3].y, cells[at + 3].z], [-1, -0.75, 0.5]);
  desk.world.crossings.push({ id: "one", actorId: "pool", entityId: "me", state: "crossed" }); stage.before(0.02);
  assert.ok(cells[at + 4].w === 1); for (let k = 0; k < 250; k++) stage.before(0.02); assert.equal(cells[at + 4].w, 0);
  its.data.state = { link: "@far/world" }; for (const fn of watchers) fn(its, "state.link");
  stage.before(0.02); assert.equal(cells[dress.picture.seat * PORTALS.ROOM].x, PORTALS.CLOSED);
  assert.equal(told(), before); dress.drop(); assert.equal(cells[at].x, PORTALS.CLOSED); stage.end();
});

test("a gate's link wears the far place by itself, null leaves it plain, a flat glass is a hole", async () => {
  const its = hang("gateway", 41, null); its.data.state = { link: "+den" }; its.data.physics = { trigger: true };
  assert.equal(PORTALS.doorSpec({ kind: "standard" }, its).view.link, "+den"); assert.equal(PORTALS.doorSpec({ view: null }, its).view, null);
  assert.equal(PORTALS.doorSpec({ view: { spill: 0 } }, its).view.link, "+den"); its.data.physics = {}; assert.equal(PORTALS.doorSpec({ kind: "standard" }, its).view, undefined);
  its.data.physics = { trigger: true };
  shown[41].matrix = new Matrix4().makeTranslation(0, 0, -5); const box = { min: [-2, -0.05, -2], max: [2, 0.05, 2] }; shown[41].box = () => box;
  main.look(new Vector3(0, 6, 0), new Quaternion().setFromAxisAngle(new Vector3(1, 0, 0), -0.8), { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 });
  const stage = await VIEWS.install({}), dress = dressOf({ kind: "standard" }, { row: its, where: "gateway" }), picture = dress.held.get("view");
  for (let k = 0; k < 4; k++) { desk.frame++; desk.time += 0.02; stage.before(0.02); settle(); }
  assert.ok(picture.texture && !picture.fault); near(picture.view.eye, [0, 1.8 + 6, 5], 1e-6); near(picture.view.ahead, main.ahead, 1e-6);
  dress.drop(); stage.end();
});

test("an arch of glass fills the opening it stands in", async () => {
  const { shapeOf } = await import("./shapes.mjs"), its = shapeOf(PORTALS.filledArch({ width: 2, height: 3, depth: 0.1 })), { positions: p, indices } = its;
  let area = 0; for (let k = 0; k < indices.length; k += 3) { const [a, b, c] = [0, 1, 2].map((i) => 3 * indices[k + i]), z = ((p[b] - p[a]) * (p[c + 1] - p[a + 1]) - (p[c] - p[a]) * (p[b + 1] - p[a + 1])) / 2; if (z > 0) area += z; }
  assert.ok(Math.abs(area - (4 + Math.PI / 2)) < 0.02, "area " + area);
});

test("every portal preset weaves and is one of the reference's names", async () => {
  assert.deepEqual(Object.keys(PORTALS.STYLES).sort(), ["aurora", "ember", "glass", "honeycomb", "ink", "mirror-break", "oil-slick", "pixel", "rift", "stained-glass", "starfield", "static", "veil", "water"]);
  const before = told(); let num = 42;
  for (const name in PORTALS.STYLES) { const { dress } = await wearing("engine/portal-" + name, "p" + num, num++, { params: { warp: 0.5 } }); const made = woven(dress.kind.material); assert.ok(made.words.includes("portal_ripples"), name); dress.drop(); }
  assert.equal(told(), before);
});

test("a material writes data and its own attribute, and shows its normals to a look", () => {
  const { Painted } = PAINTED, m = new Painted(); m.colorNode = TSL.vec3(0.5); m.dataNode = TSL.vec4(1, 2, 3, 4); m.attributeNode = TSL.float(6); let read = null; m.lightingFn = (facts) => { read = facts.attribute; return facts.albedo; };
  const words = (variant) => kept(weave(m, LAYOUT, { variant, targets: ["target rgba16float 15"], depth: "depth depth32float 0 greater-equal 4 1 0" })).words;
  assert.match(words("data"), /vec4<f32>\( 1\.0, 2\.0, 3\.0, 4\.0 \)/); assert.ok(words("normal").includes("normal")); words("main"); assert.equal(read, m.attributeNode); assert.equal(m.outputNode, null);
});

test("the six turns of a cube look where its shader reads them", () => {
  const side = 256, view = new View(); assert.match(CUBE_AT, /textureSampleLevel/);
  for (const way of [[1, 0.2, 0.3], [-1, 0.4, -0.2], [0.1, 1, 0.3], [0.2, -1, -0.4], [0.3, 0.1, 1], [-0.2, 0.3, -1]]) {
    const a = way.map(Math.abs), [face, ahead, up] = a[1] >= a[0] && a[1] >= a[2] ? [way[1] >= 0 ? 2 : 3, [0, Math.sign(way[1]), 0], [0, 0, Math.sign(way[1])]] : a[0] >= a[2] ? [way[0] >= 0 ? 0 : 1, [Math.sign(way[0]), 0, 0], [0, 1, 0]] : [way[2] >= 0 ? 4 : 5, [0, 0, Math.sign(way[2])], [0, 1, 0]];
    const to = new Vector3(...way), right = new Vector3(...ahead).cross(new Vector3(...up)), deep = to.dot(new Vector3(...ahead)), at = [to.dot(right) / deep, -to.dot(new Vector3(...up)) / deep].map((v) => v * ((side - 2) / side) * 0.5 + 0.5), out = [];
    view.look(new Vector3(), TURNS[face], { fov: fovOf(side), near: 0.1, far: 100, wide: side, high: side }); view.project(...way, out); near(out.slice(0, 2), at, 1e-6);
  }
});

test("a look's layers, the cube and slow motion are drawn into the picture", () => {
  const before = told(); POST.post.enter("yard");
  PLACE.data.atmosphere = { ...PLACE.data.atmosphere, look: { params: {} } }; const look = asLook((x) => x.scene.mul(x.cover.r).add(x.additive.rgb).add(x.cube.rgb));
  shared.behind = target.hdr; shared.deep = target.depth;
  desk.world.slowed = { grade: true }; submits.length = 0;
  for (let k = 0; k < 6; k++) { desk.frame++; POST.post.before(0.1, 1, new Budget(5)); settle(); passes.length = 0; POST.post.after(target, main, new Map(), []); }
  assert.ok(submits.length >= 5, "the cube was drawn " + submits.length); assert.equal(told(), before); look.drop(); desk.world.slowed = null;
  POST.post.before(0.1, 1, new Budget(5)); assert.throws(() => POST.onlyAdding("fn x() {}"), /add light/);
  sheetProgram("grain", "over", true, false); const adds = POST.onlyAdding(shaders.find((words) => words.includes("struct Grain"))); shaders.push(adds); assert.ok(adds.includes("blend != 1u"));
});

test("a sky script reads the day, the night, the shine and the clouds of the world; the place's own stands first", async () => {
  const its = new SKY.SkyScript((ray, world) => world.atmosphere.add(world.night).add(world.sun.radiance.mul(world.sun.disc())).add(world.moon.radiance.mul(world.moon.disc(2))).mul(world.clouds().a.oneMinus()).add(world.clouds().rgb), "sky.js", {});
  assert.ok(its.main.words.includes("sky_stars_at") && its.main.words.includes("texture_3d<f32>")); its.step(new Float32Array(200)); its.drop();
});

test("a painted cloud cover is read, and water ends at a floor, in air and at its depth", async () => {
  assert.ok(SKY.CLOUDS.includes("painted_"));
  const stage = await WATER.install(), pool = hang("tank", 70, null), box = { min: [-5, -3, -5], max: [5, 3, 5] }; shown[70].box = () => box; shown[70].matrix = new Matrix4(); pool.data.material = { kind: "scripted", script: "x.js", underwater: { visibility: 7, color: "#ff0000" } };
  const look = (y) => { main.look(new Vector3(0, y, 0), new Quaternion(), { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 }); stage.before(0.016, 1, new Budget(5)); return WATER.under.on; };
  WATER.noteSheet(pool, pool.data.material); assert.equal(look(0), true); assert.equal(WATER.under.visibility, 7); assert.equal(look(4), false);
  desk.world.ports = { physics: { raycast: () => ({ distance: 1 }) } }; assert.equal(look(-0.5), false); pool.data.material.underwater.depth = 100; assert.equal(look(-0.5), true); desk.world.ports = null;
  pool.data.material.underwater.depth = 1; assert.equal(look(-0.5), false); pool.data.material.underwater.depth = 100;
  const bell = hang("bell", 71, null); bell.data.air = true; shown[71].matrix = new Matrix4(); const small = { min: [-1, -1, -1], max: [1, 1, 1] }; shown[71].box = () => small; stage.batch({ moved: [], spawned: [bell] }); assert.equal(look(0), false); assert.equal(look(-2), true);
  assert.equal(WATER.inHull(new Float32Array([1, 0, 0, -1, 0, 0, 0, 1, 0, 0, -1, 0, 0, 0, 1, 0, 0, -1]), small, { x: 0.8, y: 0.8, z: 0.8 }), false);
  stage.end();
});

const recorded = (name, fn) => { const { engine } = desk; engine[name] = (...given) => { fn(...given); return true; }; return () => delete engine[name]; };
const passOf = (words) => { const colours = words[19], at = 20 + 8 * colours; return { depth: words[15], layer: words[16], colours: Array.from({ length: colours }, (_, k) => words[20 + 8 * k]), items: Array.from({ length: words[at] }, (_, k) => words.slice(at + 1 + 5 * k, at + 6 + 5 * k)) }; };
const turnFrames = (stage, count) => { for (let k = 0; k < count; k++) { desk.frame++; desk.time += 0.02; desk.dt = 0.02; stage.before(0.02); settle(); } };
const atGate = (z = 2, yaw = 0) => main.look(new Vector3(0, 1, z), new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), yaw), { fov: 60, near: 0.1, far: 200, wide: 800, high: 400 });

test("a view of another place draws its shadows, its solid things, its glass over a copy, and keeps its metres", async () => {
  const before = told(), hall = row("hall", { atmosphere: { timeOfDay: 12 } }, { num: 80, kind: "place" }); lots.set("hall", { row: hall, rows: [], ground });
  const back = row("hallgate", { state: { link: "+yard#hallway" } }, { num: 81, place: "hall" }); lots.get("hall").rows.push(back);
  atGate(); sizeShades(64); paint.reads++;
  const mesh = new Mesh(WATER.discShape(3)), stage = await VIEWS.install({}), dress = dressOf({ kind: "standard", view: { link: "+hall#hallgate" } }, { row: hang("hallway", 82, null), where: "hallway" }), picture = dress.held.get("view");
  const worn = [{ kind: "standard" }, { kind: "standard", opacity: 0.4 }].map((spec) => { const its = dressOf(spec, { row: back, where: "hallgate" }), things = new Things(1); things.block(0, 0, 1); things.ball(0, 0, 0, -3, 1); things.flag(4, true); things.wear(mesh, its.look, { place: "hall" }); return { its, things }; });
  const lamp = { position: [0, 3, 0], direction: [0, -1, 0], colour: [1, 1, 1], range: 20, kind: 1, a: 0.15, b: 0.9, decay: 2, specular: 0, shades: true, place: "hall", hidden: false }; lamps.add(lamp);
  const groups = new Map(); let lines = null; const stops = [recorded("draw_group", (id, program, rows) => groups.set(id, Array.from(rows))), recorded("draw_batch", (batch, words) => { lines = Array.from(words); })];
  turnFrames(stage, 4); passes.length = copies.length = 0; turnFrames(stage, 1); for (const stop of stops) stop();
  assert.ok(picture.texture && !picture.fault); const room = roomFor(picture.view.wide, picture.view.high), drawn = passes.map(passOf), shades = drawn.filter((one) => one.depth === shared.shades.id && !one.colours.length);
  assert.deepEqual(shades.map((one) => one.layer), [0, 1, 4]); for (const one of shades) assert.equal(one.items.length, 1);
  const own = drawn.filter((one) => one.colours[0] === room.hdr.id); assert.deepEqual(own.map((one) => one.items.length), [1, 1]);
  assert.deepEqual(copies, [[room.hdr.id, room.behind.id], [room.depth.id, room.deep.id]]); assert.notEqual(room.behind.id, shared.behind.id);
  const texturesOf = ([, , begin]) => { const rows = groups.get(lines[10 * begin + 1]), out = {}; for (let k = 0; k < rows.length; k += 8) out[rows[k]] = rows[k + 2]; return out; }, glass = texturesOf(own[1].items[0]), solid = texturesOf(own[0].items[0]);
  assert.deepEqual([glass[8], glass[9], glass[6]], [room.behind.id, room.deep.id, shared.shades.id]); assert.equal(solid[8], shared.blank.id);
  assert.equal(drawn.at(-1).colours[0], picture.texture.id); assert.match(VIEWS.METRES, /-q\.z \/ q\.w/);
  const { view } = picture, on = new Vector3(...view.eye).addScaledVector(new Vector3(...view.ahead), 7).applyMatrix4(view.clip), seen = on.applyMatrix4(view.under); assert.ok(Math.abs(-seen.z - 7) < 1e-4, "metres " + -seen.z);
  engineScripts.set("engine/test-depth", () => ({ material(ctx) { const m = new THREE.MeshBasicNodeMaterial(); m.colorNode = TSL.vec3(ctx.view.depth().mul(0.1)); return m; } }));
  const deep = await wearing("engine/test-depth", "deep", 83); assert.match(woven(deep.dress.kind.material).words, /pane_at\([^;]*\)\.w|\.w/); assert.ok(deep.dress.isGlass !== false); deep.dress.drop();
  lamps.delete(lamp); paint.reads--; for (const { its, things } of worn) { things.drop(); its.drop(); } dress.drop(); stage.end(); assert.equal(told(), before);
});

test("a door is tinted by its colour and wears a veil from its shut side", async () => {
  const before = told(), stage = await VIEWS.install({}), dress = dressOf({ kind: "standard", color: "#ff8000", view: { link: "+den", oneWay: true } }, { row: hang("oneway", 84, null), where: "oneway" }), picture = dress.held.get("view"), words = () => Array.from(looks.data.subarray(dress.look.at * looks.wide + 32, dress.look.at * looks.wide + 34));
  atGate(-12, Math.PI); turnFrames(stage, 4); assert.ok(picture.texture); assert.deepEqual(words(), [1, 0]);
  near(looks.data.subarray(dress.look.at * looks.wide, dress.look.at * looks.wide + 3), [1, 0.2159, 0], 2e-3);
  atGate(); turnFrames(stage, 1); assert.equal(picture.isShut, true); assert.deepEqual(words(), [0, 1]);
  atGate(-12, Math.PI); turnFrames(stage, 1); assert.deepEqual(words(), [1, 0]);
  const made = woven(dress.look.kind.material).words; assert.ok(made.includes("looks[look_at + 8u]") && made.includes("pane_at")); assert.match(made, /0\.3\b/); assert.match(made, /0\.03\b/);
  dress.drop(); stage.end(); assert.equal(told(), before);
});

test("a camera view without size or cadence has the pixels its face covers", async () => {
  const before = told(), stage = await VIEWS.install({}), camera = { eye: [3, 3, 3], aim: [0, 0, 0] }, worn = (id, num, view) => { const dress = dressOf({ kind: "standard", view }, { row: hang(id, num, null), where: id }); return { dress, picture: dress.held.get("view") }; };
  const fitted = worn("fitted", 85, { camera }), slow = worn("slow", 86, { camera, cadence: "20ms" }), sizeOf = ({ picture }) => [picture.texture.wide, picture.texture.high];
  atGate(); turnFrames(stage, 8); assert.deepEqual(sizeOf(fitted), [128, 96]); assert.deepEqual(sizeOf(slow), [768, 576]);
  atGate(-3); turnFrames(stage, 8); assert.deepEqual(sizeOf(fitted), [384, 288]); assert.deepEqual(sizeOf(slow), [768, 576]);
  for (const { dress } of [fitted, slow]) dress.drop(); stage.end(); assert.equal(told(), before);
});

test("a ripple starts where one steps through and stays there from the other side", async () => {
  const before = told(), stage = await VIEWS.install({}), { dress } = await wearing("engine/portal-water", "ford", 87, {}, { state: { link: "+den" }, physics: { trigger: true } }), at = dress.picture.seat * PORTALS.ROOM, { cells } = PORTALS, hit = (k) => [cells[at + 4 + k].x, cells[at + 4 + k].y];
  desk.world.crossings = []; atGate(); turnFrames(stage, 3);
  desk.world.crossings.push({ id: "wade", actorId: "ford", entityId: "me", state: "crossed", feet: { x: 0.5, y: -0.25, z: -5 } }, { id: "stop", actorId: "ford", entityId: "me", state: "refused", feet: null }); turnFrames(stage, 1);
  near(hit(0), [0.75, 1 / 3]); near(hit(1), [0.5, 0.35]); assert.deepEqual([cells[at + 4].w, cells[at + 5].w], [1, 0.5]);
  atGate(-12, Math.PI); turnFrames(stage, 1); near(hit(0), [0.25, 1 / 3]);
  desk.world.crossings.push({ id: "far", actorId: "ford", entityId: "me", state: "crossed", feet: { x: 40, y: 40, z: -5 } }); turnFrames(stage, 1); near(hit(2), [0, 1]);
  dress.drop(); stage.end(); assert.equal(told(), before);
});

test("a cube rides its thing without seeing it, and at low quality draws two faces a frame", () => {
  const its = hang("boat", 88, null), sees = []; poses.set("boat", [4, 5, 6, 0, Math.SQRT1_2, 0, Math.SQRT1_2]); shown[88].see = () => sees.push(desk.hiddenRows?.has(88) === true); atGate(); desk.hiddenRows = null;
  const drawn = [], draw = (asked) => { drawn.length = 0; assert.equal(drawCube(asked, (view, room, into, layer) => { assert.equal(into, cube.texture); drawn.push({ layer, eye: [...view.eye], ahead: [...view.ahead], isHidden: desk.hiddenRows?.has(88) === true }); }), true); return drawn.map((one) => one.layer); };
  assert.deepEqual(draw({ parent: "boat", eye: [1, 2, 0] }), [0, 1, 2, 3, 4, 5]); for (const one of drawn) { near(one.eye, [4, 7, 5]); assert.ok(one.isHidden); }
  assert.deepEqual(sees, [true, false]); assert.equal(desk.hiddenRows, null); assert.throws(() => draw({ parent: "nobody" }), /look\.cube rides 'nobody'/);
  assert.deepEqual(draw(null), [0, 1, 2, 3, 4, 5]); near(drawn[0].eye, main.eye); assert.ok(!drawn[0].isHidden);
  desk.quality = "low"; try {
    assert.deepEqual(draw(null), [0, 1, 2, 3, 4, 5]); assert.equal(cube.texture.wide, 128);
    assert.deepEqual([draw(null), draw(null), draw(null), draw(null)], [[0, 1], [2, 3], [4, 5], [0, 1]]); near(drawn[1].ahead, [-1, 0, 0]);
    assert.deepEqual(draw({ parent: "boat" }), [0, 1, 2, 3, 4, 5]); assert.deepEqual(draw({ parent: "boat" }), [0, 1]);
  } finally { desk.quality = "high"; }
  assert.equal(its.alive, true);
});

test("a cube that rides a missing thing is told once", async () => {
  engineScripts.set("engine/test-look", () => ({ look: (x) => x.scene.add(x.cube.rgb) })); await moduleOf("engine/test-look").ready;
  const was = PLACE.data.atmosphere, before = told(); PLACE.data.atmosphere = { ...was, look: { script: "engine/test-look", cube: { parent: "nobody" } } }; POST.post.enter("yard");
  for (let k = 0; k < 5; k++) { desk.frame++; POST.post.before(0.016, 1, new Budget(5)); settle(); }
  assert.equal(told(), before + 1); PLACE.data.atmosphere = was; POST.post.enter("yard"); POST.post.before(0.016, 1, new Budget(5)); assert.equal(cube.texture, null);
});

test("clouds.texture is painted into the clouds and leaves with its name", async () => {
  const before = told(), was = PLACE.data.atmosphere, stage = await SKY.install({}), name = "engine/test-clouds.js"; engineScripts.set(name, () => ({ texture: () => ({ width: 4, height: 4 }) }));
  let sky = null; const groups = new Map(), bound = () => groups.get(passes.map(passOf).findLast((one) => groups.has(one.items[0]?.[2])).items[0][2]), stops = [recorded("draw_write", (id, offset, bytes) => { if (bytes.length === 304) sky = new Float32Array(bytes.slice().buffer); }), recorded("draw_group", (id, program, rows) => { if (rows.length === 40 && rows[32] === 4) groups.set(id, rows[34]); })];
  const turns = (count) => { for (let k = 0; k < count; k++) { desk.frame++; desk.time += 0.05; stage.before(0.05, 1, new Budget(5)); settle(); stage.compute(); } };
  try {
    PLACE.data.atmosphere = { ...was, clouds: { density: 0.4, texture: name } }; stage.enter("yard"); turns(2); assert.equal(sky[73], 0);
    await moduleOf(name).ready; await new Promise(setImmediate); settlePictures(new Budget(5)); shrinkPictures(); settle(); shrinkPictures();
    const picture = pictureOf(name, { flip: false }); picture.drop(); assert.ok(picture.texture, "the picture is there"); turns(3); assert.equal(sky[73], 1); assert.equal(bound(), picture.texture.id);
    PLACE.data.atmosphere = { ...was, clouds: { density: 0.4 } }; stage.enter("yard"); turns(3); assert.equal(sky[73], 0); assert.equal(bound(), shared.blank.id);
  } finally { for (const stop of stops) stop(); PLACE.data.atmosphere = was; stage.end(); }
  assert.equal(told(), before);
});

test("the sky script of a place stands before the one of the world", async () => {
  const before = told(), stage = await SKY.install({}), made = [], skyOf = (name) => () => ({ sky: (ray) => { made.push(name); return TSL.vec3(ray.direction.y); } }); engineScripts.set("engine/test-sky-world", skyOf("world")); engineScripts.set("engine/test-sky-yard", skyOf("yard"));
  const { config } = desk.site; config.sky = "engine/test-sky-world"; PLACE.data.sky = "engine/test-sky-yard"; const names = () => [...new Set(made)], turn = async () => { stage.before(0.02, 1, new Budget(5)); settle(); await moduleOf("engine/test-sky-yard").ready; await new Promise(setImmediate); stage.before(0.02, 1, new Budget(5)); settle(); const items = []; stage.solid(items); return items[0]?.[1]; };
  try {
    stage.enter("yard"); const own = await turn(); assert.deepEqual(names(), ["yard"]);
    delete PLACE.data.sky; await turn(); const world = await turn(); assert.deepEqual(names(), ["yard", "world"]); assert.ok(own && world);
    delete config.sky; const plain = await turn(); assert.notEqual(plain, own); assert.notEqual(plain, world);
  } finally { delete PLACE.data.sky; delete config.sky; stage.end(); }
  assert.equal(told(), before);
});

test("slow motion eases a cooler, greyer grade into the picture and out again", () => {
  let tones = []; const stop = recorded("draw_write", (id, offset, bytes) => { if (id === 3) { const [, one, tone, last] = new Float32Array(bytes.slice().buffer); if (one === 1 && (last === 0 || last === 1)) tones.push(tone); } });
  const shareAfter = (dt) => { tones = []; desk.frame++; POST.post.before(dt, 1, new Budget(5)); settle(); POST.post.after(target, main, new Map(), []); assert.ok(tones.length > 0); return Math.floor(tones[0] / 16) / 64; };
  try {
    POST.post.enter("yard"); desk.world.slowed = null; assert.equal(shareAfter(1), 0); desk.world.slowed = { grade: true }; assert.equal(shareAfter(0.125), 0.5); assert.equal(tones[0] % 16, 0); assert.equal(shareAfter(0.2), 1);
    desk.world.slowed = { grade: false }; assert.equal(shareAfter(0.0625), 0.75); assert.equal(shareAfter(1), 0);
  } finally { stop(); desk.world.slowed = null; }
  assert.ok(POST.FINAL.includes("told & 15") && POST.FINAL.includes("f32(told >> 4u) / 64.0") && POST.FINAL.includes("mix(c, mix(vec3f(grey), c, 0.35) * vec3f(0.97, 1.0, 1.04), faded)"));
});

test("the drawing hands the sounds behind doors to the page", async () => {
  const { createDraw } = await import("./index.mjs"); assert.equal(createDraw({ world: desk.world, site: desk.site, canvas: {} }).soundsThrough, VIEWS.soundsThrough);
});

const CHECK = process.env.WGSL_CHECK ?? "/data/workspace/tmp/bevy-scratch/draw6/wgsl-check";
test("every shader made here is sound", { skip: !existsSync(CHECK) }, async () => {
  const folder = await mkdtemp(join(tmpdir(), "air-")), all = [...new Set(shaders)].filter((one) => one.length > 300);
  try { for (const [k, words] of all.entries()) await writeFile(join(folder, k + ".wgsl"), words);
    const said = await new Promise((done) => execFile(CHECK, [folder], { maxBuffer: 1 << 26 }, (error, out, err) => done(out + err))); assert.match(said, new RegExp("CHECKED " + all.length + " WRONG 0"), said.slice(0, 6000)); } finally { await rm(folder, { recursive: true, force: true }); }
});
