import test from "node:test";
import assert from "node:assert/strict";
import { desk, faults, Budget } from "./desk.mjs";
import * as THREE from "./three.mjs";
import { readyKinds, shared, looks, looked } from "./materials.mjs";
import { settlePrograms } from "./gpu.mjs";
import { sun, air, heaven as more, readyLight, lamps } from "./light.mjs";
import { View, main, Matrix4, Vector3, Quaternion, WIND } from "./view.mjs";
import { shown } from "./rows.mjs";
import { Things } from "./things.mjs";
import { Mesh } from "./meshes.mjs";
import { Look } from "./materials.mjs";
import { weave } from "./weave.mjs";
import { TSL } from "./nodes.mjs";
import { target } from "./frame.mjs";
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
  assert.ok(Math.abs(Math.max(...three(noon, L.sun)) - Math.PI) < 0.4 && noon[L.body] === 1 && noon[L.shadow] === 1);
  assert.ok(dusk[L.sun] > dusk[L.sun + 2] * 1.4);
  assert.equal(night[L.body], 2);
  assert.ok(night[L.to + 1] > 0.5 && night[L.sun + 2] > night[L.sun] && lum(three(night, L.sun)) < 0.3);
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

test("the sky stage draws its clouds, its surroundings and itself, and eases a change", async () => {
  desk.place = "yard";
  main.look(new Vector3(0, 2, 0), new Quaternion(), { fov: 60, near: 0.1, far: 500, wide: 800, high: 400 });
  const stage = await SKY.install({}), before = told();
  stage.enter("yard");
  for (let k = 0; k < 40; k++) { desk.frame++; desk.time += 0.05; stage.before(0.05, 1, new Budget(5)); settle(); stage.compute(); stage.round(); }
  assert.ok(SKY.cloudMaps.sweeps > 0 && SKY.cloudMaps.isShaded && SKY.cloudMaps.noised === 64);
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

const LAYOUT = new Mesh(WATER.discShape(3)).layout, woven = (material) => weave(material, LAYOUT, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0" });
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
  const before = told(); asLook((x) => x.scene.add(x.cover.rgb)); assert.ok(told() > before);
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
  submits.length = 0; copies.length = 0;
  for (let k = 0; k < 12; k++) { desk.frame++; desk.time += 0.02; stage.before(0.02); }
  assert.equal(submits.length, 12); assert.ok(a.picture.texture && b.picture.texture && c.picture.texture && !d.picture.texture);
  assert.deepEqual([b.picture.texture.wide, b.picture.texture.high], [200, 150]);
  assert.equal(copies.filter(([, to]) => to === b.picture.texture.id).length, 1);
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
  assert.equal(looked(8, 4).words, "looks[look_at + 8u]"); assert.ok(THREE.TSL && shared.blank);
});
