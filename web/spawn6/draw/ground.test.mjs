import test from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { readYaml } from "../../../scripts/spawn/yaml.mjs";

const STANDINS = { "water.mjs": "export const waterKind = () => { throw new Error('no water yet'); };", "views.mjs": "export const viewPicture = () => null;", "sky.mjs": "export const weather = { wet: 0, rain: 0 };", "lines.mjs": "export const makeLines = () => null;", "fx.mjs": "export const fxState = () => null;", "panels.mjs": "export {};", "sprites.mjs": "export {};", "acts.mjs": "export {};" };
registerHooks({ resolve(name, context, next) {
  const file = name.split("/").at(-1);
  if (name.startsWith("./") && context.parentURL?.includes("/draw/") && file in STANDINS && !existsSync(fileURLToPath(new URL(name, context.parentURL)))) return { url: "data:text/javascript," + encodeURIComponent(STANDINS[file]), shortCircuit: true };
  if (name.startsWith("builtin/")) return next(new URL("../" + name + ".mjs", import.meta.url).href, context);
  return next(name, context);
}, load(url, context, next) { return url.endsWith(".yml") ? { format: "module", shortCircuit: true, source: "export default " + JSON.stringify(readYaml(readFileSync(fileURLToPath(url), "utf8"), url).value) } : next(url, context); } });

const { desk, Budget, faults } = await import("./desk.mjs");
const written = [];
desk.engine = { draw_program: () => undefined, draw_program_state: () => 1, draw_buffer() {}, draw_write() {}, draw_drop() {}, draw_texture: () => true, draw_write_texture(id, mip, area) { written.push([id, ...area]); }, draw_group: () => true, draw_batch() {}, draw_pass: () => true };
desk.limits = { maxTextureDimension2D: 8192, maxTextureDimension3D: 2048 };
desk.site = { lines: {}, scripts: {} };
const THREE = await import("./three.mjs"), { readyKinds, Look, Kind } = await import("./materials.mjs");
readyKinds();
const { Field, LEVELS, STEP, WIDE, REACH, BRICK, tileWide, cellAt, gridShape, selectTiles, readBrick, meshBrick, smoothBrick, shapesOf, byteOf, drifted } = await import("./tiles.mjs");
const ground = await import("./ground.mjs"), scatter = await import("./scatter.mjs");
const { Ground } = await import("../world/ground.mjs"), { scatterOf } = await import("../world/scatter.mjs");
const { Mesh } = await import("./meshes.mjs"), { Things, begin, look, rows, tally } = await import("./things.mjs"), { main, Vector3, Quaternion, Matrix4 } = await import("./view.mjs"), { more } = await import("./light.mjs"), { dressOf } = await import("./dress.mjs");

const long = () => ({ has: () => true });
const run = (job) => { let turn = job.next(); while (!turn.done) turn = job.next(); return turn.value; };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const faces = (shape, fn) => { for (let i = 0; i < shape.indices.length; i += 3) { const at = (k) => [0, 1, 2].map((c) => shape.positions[3 * shape.indices[i + k] + c]), [a, b, c] = [0, 1, 2].map(at), way = cross(b.map((v, k) => v - a[k]), c.map((v, k) => v - a[k])); fn(way, [0, 1, 2].map((k) => (a[k] + b[k] + c[k]) / 3), [0, 1, 2].map((k) => shape.normals[3 * shape.indices[i] + k])); } };
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const hill = (x, z) => Math.sin(x * 0.05) * 4 + z * 0.1;
const plainSource = (more = {}) => ({ materials: 2, covers: 0, read(x, z, now) { now.height = hill(x, z); now.hole = false; now.shares.fill(0); now.shares[0] = 1; now.tint[0] = now.tint[1] = now.tint[2] = 0.5; }, ...more });

function placeOf(terrain, modules = {}, extra = {}) {
  const place = { id: "main", num: 0, kind: "place", data: { terrain, ...extra } }, told = [];
  const world = { roomId: "r", tick: 0, place, told, moduleOf: (path) => modules[path] ?? null, fault: (error) => told.push(error.message ?? error), setPath(row, path, value) { const keys = path.split("."); let at = row.data; for (const key of keys.slice(0, -1)) at = at[key] ??= {}; at[keys.at(-1)] = value; its.wrote?.(path); its.cells?.wrote(path); }, players: () => [], columns: { drawnFeet: new Float64Array(30) } };
  const its = new Ground(world, place);
  world.ground = () => its;
  return { world, place, ground: its };
}
const lookFrom = (x, y, z) => main.look(new Vector3(x, y, z), new Quaternion(), { fov: 60, near: 0.1, far: 1000, wide: 1600, high: 900 });

test("the field fills every window evenly, answers heights and follows the eye", () => {
  const field = new Field(plainSource());
  field.aim(0, 0);
  for (let n = 0; n < 40; n++) field.step({ has: ((k) => () => k++ < 200)(0) });
  const halves = field.levels.map((its) => (its.box ? its.box[2] - its.box[0] : 0));
  assert.ok(Math.max(...halves) - Math.min(...halves) <= 2, halves.join());
  while (field.step(long()));
  assert.equal(field.owes, false);
  for (const [x, z] of [[0, 0], [31.3, -40.2], [-90.7, 12.1], [500, -700]]) assert.ok(Math.abs(field.heightAt(x, z) - hill(x, z)) < (Math.abs(x) > 200 ? 1 : 0.05));
  written.length = 0;
  field.aim(10, 0); while (field.step(long()));
  const tiles = written.length / 3;
  assert.ok(tiles > 0 && tiles <= 40, tiles + " tiles for a step of ten metres");
  assert.ok(Math.abs(field.heightAt(60, 3) - hill(60, 3)) < 0.05);
});

test("an edit rebuilds only the tiles it touches", () => {
  const field = new Field(plainSource());
  field.aim(0, 0); while (field.step(long()));
  written.length = 0;
  field.spoil({ minX: 2, maxX: 4, minZ: 2, maxZ: 4 });
  assert.ok(field.owes);
  while (field.step(long()));
  assert.ok(written.length / 3 <= LEVELS * 4 && written.length / 3 >= LEVELS, written.length / 3 + " tiles");
});

test("the chosen tiles cover the ground once and only from what is ready", () => {
  const field = new Field(plainSource()), list = [], eye = { x: 13, z: -7 }, far = 900;
  field.aim(eye.x, eye.z);
  const choose = () => selectTiles({ top: LEVELS - 1, ...eye, far, usable: (level, ix, iz) => field.usable(level, ix, iz) }, list);
  while (field.step(long()));
  choose();
  assert.ok(list.length / 3 < 700, list.length / 3 + " pieces");
  const area = (x, z) => { let many = 0, level = -1; for (let i = 0; i < list.length; i += 3) { const s = tileWide(list[i]); if (x >= list[i + 1] * s && x < (list[i + 1] + 1) * s && z >= list[i + 2] * s && z < (list[i + 2] + 1) * s) { many++; level = list[i]; } } return [many, level]; };
  let before = 0;
  for (let far = 0; far < 850; far += 3.7) { const [many, level] = area(eye.x + far * 0.8, eye.z + far * 0.6); assert.equal(many, 1, "at " + far); assert.ok(level >= before); assert.ok(level - before <= 1); before = level; }
  assert.equal(area(eye.x, eye.z)[1], 0);
  assert.ok(area(eye.x + REACH - 2, eye.z)[1] === 0);
});

test("the piece of ground and its skirt face up and out", () => {
  const shape = gridShape();
  let tops = 0;
  faces(shape, (way, middle) => { if (Math.abs(way[1]) > 1e-9 && shape.positions.length) { if (way[0] === 0 && way[2] === 0) { assert.ok(way[1] > 0); tops++; } } });
  assert.equal(tops, STEP * STEP * 2);
  const under = new Float32Array(shape.positions); for (let i = 1; i < under.length; i += 3) under[i] = -under[i];
  faces({ ...shape, positions: under }, (way, middle) => { if (way[1] !== 0) return; assert.ok(way[0] * (middle[0] - 0.5) + way[2] * (middle[2] - 0.5) > 0, way + " at " + middle); });
});

const cubes = (fill, facts, id = 1) => { const brick = new Int16Array(34 ** 3); for (let y = 0; y < 32; y++) for (let z = 0; z < 32; z++) for (let x = 0; x < 32; x++) { const v = fill(x, y, z); if (v) brick[((y + 1) * 34 + z + 1) * 34 + x + 1] = v === true ? id : v; } return brick; };
const solid = { slot: 0, isClear: false, isCut: false, isLiquid: false, inset: 0 };
test("cubes join into few faces that look outward, with their corners darkened", () => {
  const one = shapesOf(run(meshBrick(cubes((x, y, z) => x === 3 && y === 4 && z === 5), 1, [null, solid])));
  assert.equal(one.indices.length, 36);
  faces(one, (way, middle, normal) => { assert.ok(dot(way, normal) > 0, way + " against " + normal); assert.ok(dot(way, [middle[0] - 3.5, middle[1] - 4.5, middle[2] - 5.5]) > 0); });
  const floor = shapesOf(run(meshBrick(cubes((x, y) => y < 2), 0.5, [null, solid])));
  assert.equal(floor.indices.length, 36);
  const step = shapesOf(run(meshBrick(cubes((x, y) => y === 0 || (y === 1 && x > 10)), 1, [null, solid])));
  assert.ok([...step.extra.what.data].some((v, i) => i % 2 === 1 && v < 0.9));
  const glass = { ...solid, slot: 2, isClear: true }, panes = shapesOf(run(meshBrick(cubes((x, y, z) => y === 0 && z === 0 && x < 2), 1, [null, glass])));
  assert.equal(panes.indices.length, 36);
  assert.deepEqual(panes.parts.map((part) => part.look), [2]);
  assert.equal(shapesOf(run(meshBrick(cubes(() => false), 1, [null, solid]))), null);
});

test("a smooth ground is closed and looks outward", () => {
  const ball = shapesOf(run(smoothBrick(cubes((x, y, z) => Math.hypot(x - 16, y - 16, z - 16) < 9), 1, [null, solid])));
  let out = 0, many = 0; const edges = new Map();
  faces(ball, (way, middle) => { many++; if (dot(way, [middle[0] - 16.5, middle[1] - 16.5, middle[2] - 16.5]) > 0) out++; });
  for (let i = 0; i < ball.indices.length; i += 3) for (let k = 0; k < 3; k++) { const a = ball.indices[i + k], b = ball.indices[i + ((k + 1) % 3)], key = Math.min(a, b) + "," + Math.max(a, b); edges.set(key, (edges.get(key) ?? 0) + 1); }
  assert.ok(many > 500 && out / many > 0.995, out + " of " + many);
  assert.ok([...edges.values()].every((v) => v === 2));
});

test("a tuft sheet holds fewer tufts for every farther level, spread over the whole", () => {
  const blade = { positions: new Float32Array([-0.1, 0, 0, 0.1, 0, 0, 0, 0.5, 0]), indices: new Uint32Array([0, 1, 2]), colours: new Float32Array(12).fill(0.4) }, levels = ground.tuftShape([blade], 1000, 16);
  assert.equal(levels[0].tufts, 1000);
  for (let l = 1; l < levels.length; l++) { assert.ok(levels[l].tufts < levels[l - 1].tufts); assert.ok(ground.keepAt(16, levels[l - 1].to) * 1.15 <= levels[l].tufts / 1000 + 1e-6); }
  assert.equal(levels[0].extra.bend.data[2], 1); assert.equal(levels[0].extra.bend.data[0], 0);
  const mesh = new Mesh(levels);
  assert.equal(mesh.levels.length, levels.length); assert.equal(mesh.levels.at(-1).to, Infinity);
});

const meadow = () => ({ kind: "heightmap", seed: 3, generator: "g.js", materials: [{ id: "grass", tint: "#406020" }, { id: "rock", tint: "#808080", macro: { hue: 0, value: 0 } }, { id: "dust", tint: "#a09060" }], marks: { way: { kind: "path", points: [[-50, 20], [50, 20]], width: 4, material: "dust" }, pit: { kind: "hole", points: [[-30, -30], [-26, -30], [-26, -26], [-30, -26]] } }, decorations: { bindings: { grass: ["blades", "stones"] }, layers: { blades: { density: 40, items: [{ kind: "sprite", texture: "/cdn/blade.png", height: [0.3, 0.6], width: [0.1, 0.2], wind: { force: 0.06 }, scale: [0.6, 1], colorJitter: { hue: 10, value: 0.1 } }], constraints: { slopeRange: [0, 40] } }, stones: { density: 0.5, items: [{ kind: "sprite", texture: "/cdn/stone.png", weight: 1 }, { kind: "sprite", texture: "/cdn/other.png", weight: 3 }], noise: { scale: 8, threshold: 0.4 } } } } });
const meadowModules = { "g.js": { heightAt: (ctx, x, z) => hill(x, z), materialAt: (ctx, x) => (x > 40 ? { rock: 1 } : { grass: 1 }) } };

test("the ground's materials, holes, colours and covers are read from the world's own ground", () => {
  const { world, ground: own } = placeOf(meadow(), meadowModules);
  desk.world = world;
  own.ready();
  const source = new ground.GroundSource(own, "main", () => {}), now = { height: 0, hole: false, shares: new Float32Array(4), covers: new Float32Array(4), tint: [0, 0, 0] };
  assert.equal(source.covers, 3); assert.equal(source.items[2].density, 0.375);
  source.read(0, 0, now, true); assert.deepEqual([...now.shares.slice(0, 3)], [1, 0, 0]); assert.equal(now.covers[0], 1); assert.ok(now.tint[1] > now.tint[2]);
  source.read(60, 0, now, true); assert.deepEqual([...now.shares.slice(0, 3)], [0, 1, 0]); assert.equal(now.covers[0], 0);
  source.read(0, 20, now, true); assert.equal(now.shares[2], 1); assert.equal(now.covers[0], 0);
  source.read(-28, -28, now, true); assert.equal(now.hole, true); assert.ok(Math.abs(now.height - hill(-28, -28)) < 1e-6); assert.equal(source.hasHoles, true);
  assert.deepEqual(world.told, []);
});

test("a place lays its ground and meadow, moves with the eye and rests when nothing changes", async () => {
  const { world, place, ground: own } = placeOf(meadow(), meadowModules);
  desk.world = world; desk.place = "main"; desk.frame = 1; lookFrom(0, 3, 0);
  const stage = ground.install({}), before = faults.length;
  stage.enter("main");
  for (let n = 0; n < 400 && (n < 20 || ground.siteNow().owes); n++) { desk.frame++; stage.before(0.016, 1, new Budget(50)); }
  const site = ground.siteNow();
  assert.equal(site.owes, false);
  desk.frame += 8 - (desk.frame % 8); stage.before(0.016, 1, new Budget(5));
  assert.ok(site.patches.seats.size > 100, site.patches.seats.size + " pieces");
  assert.equal(site.covers.length, 3); assert.ok(site.covers[0].rings.length >= 1);
  const drawn = () => { begin(); look(main, {}); return tally.instances; };
  drawn();
  let from = performance.now();
  for (let n = 0; n < 200; n++) { desk.frame++; stage.before(0.016, 1, new Budget(5)); }
  const rest = (performance.now() - from) / 200;
  console.log("a resting ground costs " + rest.toFixed(3) + " ms a frame");
  assert.ok(rest < 1);
  lookFrom(30, 3, 5); desk.frame++; stage.before(0.016, 1, new Budget(50));
  const ring = site.covers[0].rings[0];
  assert.equal(ring.cx, Math.floor(30 / ring.size));
  assert.equal(more[28], 30);
  own.marks; place.data.terrain = { ...place.data.terrain, materials: place.data.terrain.materials.map((its) => ({ ...its, tint: "#ff0000" })) }; own.wrote("terrain.materials");
  const kept = site.field; stage.before(0.016, 1, new Budget(5));
  assert.equal(ground.siteNow().field, kept); assert.ok(kept.owes);
  stage.end();
  assert.deepEqual(faults.slice(before).filter(({ message }) => !/blade|stone|other|fetch|URL|not on this site/.test(message)), []);
});

test("blocks are built nearest first, and an edit rebuilds its own brick", () => {
  const { world, ground: own } = placeOf({ kind: "voxel", cellSize: 1, verticalRange: { min: -16, max: 32 }, generator: "v.js", materials: { stone: { color: "#777777" }, leaf: { cutout: true, color: "#336633" }, lake: { transparent: true, opacity: 0.6, liquidKind: "water", surfaceInset: 0.1 }, brick: { tones: ["#331111", "#773333", "#cccccc"], pattern: { blocks: { course: 3, run: 5, slide: 2, joint: "both" }, joint: 2, cap: { tones: ["#ffffff"] } } } }, meshing: { lodRanges: [40, 80] } }, { "v.js": { materialAt: (ctx) => (ctx.y < 2 + Math.sin(ctx.x * 0.1) * 2 ? (ctx.x > 8 ? "brick" : "stone") : "air") } });
  desk.world = world; desk.place = "main"; lookFrom(0, 6, 0);
  const site = new ground.Site("main");
  for (let n = 0; n < 4000 && (n < 3 || site.owes); n++) { desk.frame++; site.update(long()); }
  const { bricks } = site, shown = [...bricks.columns.values()].filter((column) => column.isShown);
  assert.ok(shown.length > 4, shown.length + " columns"); assert.ok(new Set(shown.map((column) => column.level)).size >= 2);
  const near = bricks.columns.get("0,0,0"), other = near.bricks.get(0).mesh, away = shown.find((column) => column.level === 0 && (Math.abs(column.ix) > 1 || Math.abs(column.iz) > 1 || column.ix === 1 || column.iz === 1) && column.bricks.has(0)), far = away.bricks.get(0).mesh;
  own.cells.put(5, 3, 5, "leaf");
  for (let n = 0; n < 200 && (n < 2 || site.owes); n++) { desk.frame++; site.update(long()); }
  assert.notEqual(near.bricks.get(0).mesh, other); assert.equal(away.bricks.get(0).mesh, far);
  assert.deepEqual(near.bricks.get(0).slots, [0, 1]);
  site.drop();
});

test("scattered things lie in parcels, and ten thousand cost nothing at rest", () => {
  const { world, ground: own } = placeOf({ kind: "off" });
  desk.world = world; desk.frame = 1000; lookFrom(0, 3, 40);
  const stage = scatter.install({}), row = { num: 1, id: "field", place: "main", kind: "object", alive: true, data: {}, children: [] };
  const spec = { count: 10000, bounds: { shape: "circle", radius: 60 }, templates: [{ primitive: { kind: "box", width: 0.2, height: 0.4, depth: 0.2 }, wind: { force: 0.05 } }, { weight: 1, primitive: { kind: "sphere", radius: 0.3 }, material: { color: "#884422" }, visibleRange: { min: 0, max: 60 } }], instanceOverrides: { 3: { hidden: true } } };
  row.data.scatter = spec;
  const made = scatterOf(spec, own, { x: 0, y: 0, z: 0, yaw: 0 });
  assert.equal(made.count, 10000);
  const [{ order, blocks }] = scatter.parcels(made.pose, made.which, 0, 1);
  assert.equal(order.length, blocks.reduce((sum, [, count]) => sum + count, 0)); assert.equal(new Set(order).size, order.length); assert.ok(blocks.every(([, count]) => count <= 128));
  return import("./rows.mjs").then(({ makers }) => {
    const shown = { row, data: row.data, place: "main", matrix: new Matrix4(), mask: 1, isHidden: false, isUp: true }, part = makers.get("scatter")(shown, spec);
    part.place(shown);
    for (let n = 0; n < 4000 && (n < 3 || part.owes); n++) stage.before(0.016, 1, new Budget(4));
    assert.equal(part.owes, false); assert.equal(part.count, 10000); assert.equal(part.runs.reduce((sum, run) => sum + run.things.count, 0), 10000);
    const from = performance.now();
    for (let n = 0; n < 500; n++) stage.before(0.016, 1, new Budget(4));
    const rest = (performance.now() - from) / 500;
    begin(); const at = performance.now(); look(main, {}); const culled = performance.now() - at;
    console.log("ten thousand scattered things: " + rest.toFixed(4) + " ms a resting frame, " + culled.toFixed(2) + " ms to cull after the camera moved");
    assert.ok(rest < 0.3);
    part.drop();
  });
});

const pause = () => new Promise((done) => setTimeout(done, 2));
const OUT = mkdtempSync(join(tmpdir(), "draw6-")) + "/b", CHECK = process.env.WGSL_CHECK ?? "/data/workspace/tmp/bevy-scratch/draw6/wgsl-check";
const checked = (folder, many) => { if (!existsSync(CHECK)) return; let said; try { said = execFileSync(CHECK, [folder]).toString(); } catch (error) { said = error.stdout?.toString() ?? String(error); } assert.match(said, new RegExp("CHECKED " + many + " WRONG 0"), said.slice(0, 6000)); };

test("a scattered template draws its model, its scripted shape and its children where they stand", async () => {
  const { world } = placeOf({ kind: "off" }), { fetching, settleFiles } = await import("./models.mjs"), { makers } = await import("./rows.mjs"), before = faults.length;
  const numbers = new Uint8Array(new Float32Array([0, 0, 0, 1, 0, 0, 0, 2, 0]).buffer), json = new TextEncoder().encode(JSON.stringify({ asset: { version: "2.0" }, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }], meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }], accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: "VEC3", min: [0, 0, 0], max: [1, 2, 0] }], bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: 36 }], buffers: [{ byteLength: 36 }] }).padEnd(600)), glb = new Uint8Array(28 + json.length + 36), view = new DataView(glb.buffer);
  view.setUint32(0, 0x46546c67, true); view.setUint32(4, 2, true); view.setUint32(8, glb.length, true); view.setUint32(12, json.length, true); view.setUint32(16, 0x4e4f534a, true); glb.set(json, 20); view.setUint32(20 + json.length, 36, true); view.setUint32(24 + json.length, 0x004e4942, true); glb.set(numbers, 28 + json.length);
  fetching.bytes = async () => glb;
  desk.world = world; desk.site.media = { "tree.glb": "/tree.glb" }; desk.site.scripts = { "scripts/fern.js": async () => ({ geometry(ctx) { ctx.sway(1); ctx.tri(0, 0, 0, 0.1, 0, 0, 0, 0.5 + ctx.random() * 0.1, 0); } }) };
  const stage = scatter.install({}), row = { num: 2, id: "wood", place: "main", kind: "object", alive: true, data: {}, children: [] }, spec = { count: 60, variation: { yaw: [0, 0] }, bounds: { shape: "circle", radius: 20 }, templates: [{ rotation: { yaw: 90 }, model: { source: "tree.glb" }, children: { crown: { feetPosition: { x: 2, y: 3, z: 0 }, primitive: { kind: "sphere", radius: 1 } } } }, { primitive: { kind: "scripted", script: "scripts/fern.js" } }] };
  row.data.scatter = spec;
  const shown = { row, data: row.data, place: "main", matrix: new Matrix4(), mask: 1, isHidden: false, isUp: true }, part = makers.get("scatter")(shown, spec);
  part.place(shown);
  for (let n = 0; n < 200 && (n < 20 || part.owes); n++) { await pause(); desk.frame++; settleFiles(long()); stage.before(0.016, 1, long()); }
  assert.deepEqual(faults.slice(before), []);
  assert.equal(part.kinds[1].length, 6); assert.equal(new Set(part.kinds[1].map((its) => its.tall)).size, 6);
  const total = (kind) => part.runs.filter((run) => kind.some((its) => its.meshes.some((one) => one.mesh === run.mesh))).reduce((sum, run) => sum + run.things.count, 0), [model, crown] = part.kinds[0];
  assert.equal(total([model]), total([crown])); assert.equal(total([model]) + total(part.kinds[1]), 60);
  const p = new Vector3(0, 0, 0).applyMatrix4(crown.matrix); assert.ok(Math.abs(p.x) < 1e-6 && Math.abs(p.y - 3) < 1e-6 && Math.abs(p.z + 2) < 1e-6, [p.x, p.y, p.z].join());
  assert.equal(model.tall, 2);
  part.drop();
});

for (const [root, script] of [["/data/workspace/game-25"], ["/data/workspace/game-28"], ["/data/workspace/bush-doof", "scripts/stage/serpents-mat.js"]]) test("the ground and the meadow of " + root.split("/").at(-1) + " are drawn", { skip: !existsSync(root + "/places/main/config.yaml") }, async () => {
  const place = readYaml(readFileSync(root + "/places/main/config.yaml", "utf8")).value, load = (path) => import(pathToFileURL(root + "/" + path).href), generator = await load(place.terrain.generator), { scriptedKind } = await import("./dress.mjs"), before = faults.length;
  const { world, ground: own } = placeOf(place.terrain, { [place.terrain.generator]: generator });
  desk.world = world; desk.site.scripts = new Proxy({}, { get: (_, path) => () => load(path) }); lookFrom(3, 2, 30);
  const { redress } = await import("./dress.mjs");
  redress();
  const site = new ground.Site("main");
  for (let n = 0; n < 900 && (n < 20 || site.owes); n++) { await pause(); desk.frame++; site.update(long()); }
  const isReal = (text) => !/not on this site|createImageBitmap/.test(text);
  assert.deepEqual(world.told.filter(isReal), []); assert.equal(site.owes, false);
  const { bindings, layers } = place.terrain.decorations;
  assert.equal(site.covers.length, [...new Set(Object.values(bindings).flat())].reduce((sum, name) => sum + layers[name].items.length, 0));
  const folder = OUT + "-" + root.split("/").at(-1); rmSync(folder, { recursive: true, force: true }); mkdirSync(folder, { recursive: true });
  let many = 0;
  const put = (name, kind, mesh) => { for (const variant of ["main", "shade"]) { const its = kind.entry(mesh.layout, variant, variant === "shade", null); assert.equal(its.fault, null, name + ": " + its.fault?.stack); writeFileSync(folder + "/" + name + "-" + variant + ".wgsl", its.words); many++; } };
  for (const cover of site.covers) { assert.ok(cover.rings.length, cover.at); assert.ok(cover.dress.kind, cover.at); put("cover-" + cover.k + "-" + cover.its.name, cover.dress.kind, cover.rings[0].mesh); }
  put("ground", ground.groundKind(site.source.hasHoles), site.patches.mesh);
  if (script) put("terrain-node", scriptedKind(await load(script), script, {}, { colours: false }).kind, new Mesh({ positions: new Float32Array(9), normals: new Float32Array(9).fill(1), uvs: new Float32Array(6), indices: new Uint32Array([0, 1, 2]) }));
  checked(folder, many);
  const from = performance.now(); for (let n = 0; n < 200; n++) { desk.frame++; site.update(new Budget(4)); }
  console.log(root.split("/").at(-1) + ": " + site.covers.map((cover) => cover.its.name + " " + cover.rings.map((ring) => Math.round(ring.far) + " m").join("/")).join(", ") + ", " + ((performance.now() - from) / 200).toFixed(3) + " ms a resting frame");
  assert.deepEqual(faults.slice(before).filter(({ message }) => isReal(message)), []);
  site.drop();
});

test("every shader of the ground is good WGSL", () => {
  const out = OUT, { TSL } = THREE;
  rmSync(out, { recursive: true, force: true }); mkdirSync(out, { recursive: true });
  let many = 0;
  const put = (name, kind, mesh, variants = ["main", "shade"]) => { for (const variant of variants) { const its = kind.entry(mesh.layout, variant, variant === "shade", null); assert.equal(its.fault, null, name + ": " + its.fault?.stack); writeFileSync(out + "/" + name + "-" + variant + ".wgsl", its.words); many++; } };
  const patch = new Mesh(gridShape());
  put("ground", ground.groundKind(false), patch); put("ground-holes", ground.groundKind(true), patch);
  desk.site.scripts = {};
  const blade = { positions: new Float32Array([-0.1, 0, 0, 0.1, 0, 0, 0, 0.5, 0]), uvs: new Float32Array([0, 0, 1, 0, 0.5, 1]), colours: new Float32Array(12).fill(0.4), indices: new Uint32Array([0, 1, 2]) }, sheet = new Mesh(ground.tuftShape([blade], 100, 16));
  const facts = { scatter: ground.coverNodes(), shows: "cover", colours: true, sways: false }, plain = dressOf({ color: "#ffffff", side: "double" }, facts), card = dressOf({ texture: "/cdn/x.png", alphaTest: 0.5 }, facts);
  ground.onCover(plain.kind, true); ground.onCover(card.kind, true);
  put("cover-plain", plain.kind, sheet); put("cover-card", card.kind, sheet);
  return import("./dress.mjs").then(({ scriptedKind }) => {
    const { MeshStandardNodeMaterial, MeshBasicNodeMaterial } = THREE, { mix, vec3, vec2, hash, positionLocal, uv, vertexColor, positionWorld, cameraPosition } = TSL;
    const grass = scriptedKind({ material(ctx) { const m = new MeshStandardNodeMaterial(), { groundTint, position, heightFraction: h, random, far, wind } = ctx.scatter; m.colorNode = mix(groundTint.mul(hash(position.x.floor())), vec3(random), h.pow(1.3)).mul(far.oneMinus()).add(wind.x); m.roughnessNode = mix(0.9, 0.4, h); m.emissiveNode = cameraPosition.sub(positionWorld).normalize().mul(0.01); return m; } }, "grass.js", {}, facts);
    ground.onCover(grass.kind, false); put("cover-scripted", grass.kind, sheet);
    const moved = scriptedKind({ material(ctx) { const m = new MeshStandardNodeMaterial(); m.positionNode = positionLocal.mul(2).add(vec3(ctx.scatter.random, 0, 0)); return m; } }, "moved.js", {}, facts);
    ground.onCover(moved.kind, false); put("cover-moved", moved.kind, sheet);
    const whole = scriptedKind({ material(ctx) { const m = new MeshStandardNodeMaterial(); m.colorNode = ctx.terrain.ground.color.mul(vertexColor()).mul(uv().x.sin().abs()).add(ctx.terrain.heightAt(uv(), 0).mul(0.01)); m.roughnessNode = ctx.terrain.ground.roughness; return m; } }, "whole.js", {}, { colours: true, scatter: { id: "ground" }, terrain: ground.scriptedGround() });
    ground.onGround(whole.kind); put("ground-scripted", whole.kind, patch);
    const bare = scriptedKind({ material() { return new MeshStandardNodeMaterial(); } }, "bare.js", {}, { colours: true, scatter: { id: "ground" }, terrain: ground.scriptedGround() });
    ground.onGround(bare.kind); put("ground-bare", bare.kind, patch);
    const tree = new Mesh(scatter.windy(blade, { force: 0.05 })), leaf = scriptedKind({ material(ctx) { const m = new MeshBasicNodeMaterial(), s = ctx.scatter, p = ctx.terrain.pressAt(s.position.xz); m.colorNode = s.groundTint.mul(s.random).mul(s.heightFraction).add(vec3(s.wind, 0)).add(vec3(p, 0)); m.positionNode = positionLocal.add(vec3(0, ctx.terrain.heightAt(positionWorld.xz), 0)); return m; } }, "leaf.js", {}, { colours: true, surface: true, sways: true, scatter: scatter.scatterNodes() });
    put("scatter", leaf.kind, tree);
    const cube = new Mesh(shapesOf(run(meshBrick(cubes((x, y) => y === 0), 1, [null, solid]))));
    for (const slot of [0, 1, 2]) put("blocks-" + slot, ground.blockKind(slot), cube, slot === 2 ? ["main"] : ["main", "shade"]);
    checked(out, many);
  });
});
