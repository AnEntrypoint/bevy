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
const { Field, LEVELS, STEP, WIDE, REACH, BRICK, tileWide, cellAt, gridShape, selectTiles, readBrick, meshBrick, smoothBrick, joinSlots, shapesOf, byteOf, drifted, MOST_SHARED, storeyLayer } = await import("./tiles.mjs");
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

const settle = (site, most = 4000) => { for (let n = 0; n < most && (n < 3 || site.owes); n++) { desk.frame++; site.update(long()); } };
const quiet = (list) => list.filter(({ message }) => !/fetch|URL|not on this site|createImageBitmap|cdn/.test(message));

test("a place left is kept and wakes whole, a new place gets sixty milliseconds until its near ring stands", async () => {
  const one = placeOf(meadow(), meadowModules), two = placeOf(meadow(), meadowModules), grounds = { main: one.ground, cave: two.ground };
  one.world.ground = (place) => grounds[place];
  desk.world = one.world; desk.frame = 1; lookFrom(0, 3, 0);
  const stage = ground.install({}), spent = { has: () => false, renew() {} };
  stage.enter("main");
  const first = ground.siteNow();
  assert.equal(first.isNear, false);
  for (let n = 0; n < 400 && !first.isNear; n++) { desk.frame++; stage.before(0.016, 1, spent); }
  assert.equal(first.isNear, true, "the near ring stands without any time of the frame's own");
  settle(first);
  const { field } = first, { tall } = first.field;
  assert.equal(ground.pictures.tall.userData.gpu, tall);
  stage.enter("cave", "main");
  assert.notEqual(ground.siteNow(), first); assert.notEqual(ground.pictures.tall.userData.gpu, tall); assert.deepEqual(ground.restingSites(), [first]); assert.ok(first.bytes > 1e6);
  stage.enter("main", "cave");
  assert.equal(ground.siteNow(), first); assert.equal(first.field, field); assert.equal(first.field.owes, false); assert.equal(ground.pictures.tall.userData.gpu, tall);
  desk.frame++; stage.before(0.016, 1, spent); assert.equal(first.isNear, true);
  const had = desk.quality; desk.quality = "low"; Object.defineProperty(first, "bytes", { get: () => 1e9 });
  stage.enter("cave", "main"); assert.equal(first.isOver, true); assert.equal(ground.restingSites().includes(first), false);
  desk.quality = had; stage.end(); assert.equal(ground.restingSites().length, 0); assert.equal(ground.siteNow(), null);
});

test("a ground wears hundreds of materials and dozens of covers", () => {
  const ids = Array.from({ length: 300 }, (_, k) => "m" + k), { world, ground: own } = placeOf({ kind: "heightmap", generator: "g.js", materials: ids.map((id) => ({ id, tint: "#808080" })), decorations: { bindings: { m280: ["many"] }, layers: { many: { density: 1, items: Array.from({ length: 40 }, () => ({ kind: "sprite", texture: "/cdn/a.png" })) } } } }, { "g.js": { heightAt: () => 0, materialAt: () => ({ m280: 0.75, m3: 0.25 }) } }), before = faults.length;
  desk.world = world; lookFrom(0, 3, 0);
  const site = new ground.Site("main"), { field } = site;
  assert.ok(ids.length > MOST_SHARED); assert.equal(field.isPicked, true); assert.equal(site.source.covers, 40); assert.equal(site.covers.length, 40);
  field.source.read(1, 1, field.now, true); field.pick(0);
  const [names, weights] = field.scratch.shares, upper = names[3], which = [0, 1].map((c) => names[c] + (((upper >> (2 * c)) & 3) << 8));
  assert.deepEqual(which, [3, 280]); assert.deepEqual([...weights.slice(0, 2)], [64, 191]);
  assert.equal(site.table.high, 300); assert.equal(site.rowSheet.high, 120);
  site.drop();
  assert.deepEqual(quiet(faults.slice(before)), []);
});

test("paintOffsetAt moves where painted ground is read, two metres at most", () => {
  const modules = (by) => ({ "g.js": { heightAt: () => 0, materialAt: () => ({ grass: 1 }), paintOffsetAt: () => by } }), read = (by, x) => {
    const { world, ground: own } = placeOf({ kind: "heightmap", generator: "g.js", materials: [{ id: "grass" }, { id: "dust" }] }, modules(by), { fields: { "terrain:material:dust": {}, "terrain:natural-mask": {} } });
    own.read = (name, at) => (name.startsWith("terrain:mat") || name === "terrain:natural-mask" ? (at > 10 ? 1 : 0) : 0);
    desk.world = world;
    const source = new ground.GroundSource(own, "main", () => {}), now = { shares: new Float32Array(2), covers: new Float32Array(1), tint: [0, 0, 0] };
    source.read(x, 0, now, false);
    return [...now.shares];
  };
  assert.deepEqual(read({ x: 0, z: 0 }, 9), [1, 0]); assert.deepEqual(read({ x: 1.5, z: 0 }, 9), [0, 1]); assert.deepEqual(read({ x: 50, z: 0 }, 7.5), [1, 0]); assert.deepEqual(read({ x: 50, z: 0 }, 8.5), [0, 1]);
});

test("a budget of instances bounds a meadow", () => {
  for (const [density, near, reach, share] of [[40, 16, 200, 20000], [40, 60, 200, 1e9], [200, 16, 200, 500], [500, 8, 100, 9000]]) { const [n, r] = ground.budgeted(density, near, reach, share); assert.ok(ground.standing(density, n, r) <= share * 1.001, [density, share, n, r].join()); assert.ok(n <= near && r <= reach + 1e-9 && n > 0 && r >= n); }
  assert.deepEqual(ground.budgeted(40, 60, 200, 1e9), [60, 200]);
  const terrain = meadow(); terrain.decorations.settings = { budget: 6000 };
  const { world } = placeOf(terrain, meadowModules);
  desk.world = world; lookFrom(0, 3, 0);
  const site = new ground.Site("main"), shares = site.source.items.map((its) => site.source.shareFor(its));
  assert.ok(Math.abs(shares.reduce((a, b) => a + b) - 6000) < 1e-6); const stands = site.covers.map((cover) => { const row = 3 * cover.k * 24; return ground.standing(cover.its.density, site.rows[row + 2], site.rows[row + 3]); });
  assert.ok(stands.every((many, k) => many <= shares[k] * 1.001), stands.join()); assert.ok(site.rows[2] < 16, "the blades stand whole for " + site.rows[2] + " m");
  site.drop();
});

test("nothing grows under a thing that stands on the ground", async () => {
  const { shown } = await import("./rows.mjs"), { world } = placeOf(meadow(), meadowModules);
  desk.world = world; lookFrom(0, 3, 0);
  const site = new ground.Site("main"); settle(site);
  const grown = (x, z) => { site.source.read(x, z, site.field.now, true); return site.field.now.covers[0]; }, y = hill(5, 5);
  assert.equal(grown(5, 5), 1);
  const solidBox = { positions: new Float32Array([3, y, 3, 7, y, 3, 7, y, 7, 3, y, 7]), indices: new Uint32Array([0, 2, 1, 0, 3, 2]) }, row = { num: 700, id: "deck", place: "main", kind: "object", alive: true, data: { physics: "static" } };
  shown[700] = { row, isUp: true, isHidden: false, matrix: new Matrix4(), parts: new Map([["primitive", { triangles: () => solidBox }]]) };
  site.footing.batch({ spawned: [row], destroyed: [], changed: [], moved: [] }); site.update(long());
  assert.ok(site.field.owes || site.field.version > 0); settle(site);
  assert.equal(grown(5, 5), 0); assert.equal(grown(12, 5), 1);
  row.alive = false; site.footing.batch({ spawned: [], destroyed: [row], changed: [], moved: [] }); shown[700] = undefined; settle(site);
  assert.equal(grown(5, 5), 1); assert.equal(site.footing.marks.size, 0);
  site.drop();
});

test("a tilemap fills its window nearest first, follows edits and stands where its cells stand", () => {
  const cells = { kind: "tilemap", generator: "t.js", tileset: "/cdn/tiles.png", tileSize: 2, tilesetColumns: 8, tilesetFrames: 2 }, { world, place, ground: own } = placeOf(cells, { "t.js": { tileAt: ({ x, y }) => (x === 3 && y === -2 ? 5 : y > 4 ? 1 : 0) } }, { mode: "2d-side" });
  world.root = { data: {} }; world.modeOf = () => "2d-side"; desk.world = world; main.look(new Vector3(0, 0, 50), new Quaternion(), { fov: 60, near: 0.1, far: 1000, wide: 1600, high: 900 });
  const before = faults.length, site = new ground.Site("main"), map = site.tilemap, puts = [];
  const put = map.put.bind(map); map.put = (i, j, data) => { puts.push([i, j, data.slice()]); put(i, j, data); };
  settle(site);
  assert.equal(site.owes, false); assert.ok(map.wide >= 128); assert.equal(puts.length, (map.wide / 32) ** 2);
  assert.ok(Math.abs(puts[0][0] + 0.5) <= 1 && Math.abs(puts[0][1] + 0.5) <= 1, puts[0].slice(0, 2).join());
  const own_ = puts.find(([i, j]) => i === 0 && j === -1); assert.equal(own_[2][(32 - 2) * 32 + 3], 5);
  assert.deepEqual([...map.facts.slice(0, 8)], [2, 0, 0, 1, 8, 8, 2, 12]);
  puts.length = 0; place.data["~tiles"] = { "3,-2": 7 }; own.tiles.wrote("~tiles.3,-2"); settle(site);
  assert.equal(puts.length, 1); assert.equal(puts[0][2][30 * 32 + 3], 7);
  puts.length = 0; main.look(new Vector3(64, 0, 50), new Quaternion(), { fov: 60, near: 0.1, far: 1000, wide: 1600, high: 900 }); settle(site);
  assert.ok(puts.length > 0 && puts.length <= 2 * (map.wide / 32) * 2, puts.length + " chunks for one step");
  site.drop(); assert.equal(ground.pictures.ids.userData.gpu, undefined);
  assert.deepEqual(quiet(faults.slice(before)), []);
});

test("rooms are laid as objects, so their ground says nothing", () => {
  const { world } = placeOf({ kind: "3d-rooms", rooms: [] }), before = faults.length;
  desk.world = world; const site = new ground.Site("main"); settle(site); assert.equal(site.kind, "3d-rooms"); assert.equal(site.owes, false); site.drop();
  assert.deepEqual(faults.slice(before), []);
});

test("a field of the place is sampled wherever a material asks, on any ground", async () => {
  const { fieldNodes, fieldOf, stepFields, owedFields, dropFields } = await import("./fields.mjs"), { world, ground: own } = placeOf({ kind: "off" });
  own.read = (name, x, z) => (name === "snow" ? x * 0.1 + z : 0);
  desk.world = world; lookFrom(0, 3, 0);
  assert.ok(fieldNodes("snow").sampleWorld().isNode); assert.throws(() => fieldNodes(""), /name of a field/);
  for (let n = 0; n < 60 && (n < 2 || owedFields()); n++) stepFields("main", long());
  assert.equal(owedFields(), 0);
  const { field } = fieldOf("snow"), its = field.levels[0]; assert.ok(Math.abs(its.heights[(10 & 255) * 256 + 20] - (10.25 * 0.1 + 5.25)) < 1e-5);
  own.changed.push({ minX: 0, minZ: 0, maxX: 1, maxZ: 1 }); own.read = () => 9; stepFields("main", long()); while (owedFields()) stepFields("main", long());
  assert.equal(field.levels[0].heights[256 + 1], 9); dropFields();
});

const voxels = (materials, materialAt, more = {}) => placeOf({ kind: "voxel", cellSize: 1, verticalRange: { min: -16, max: 32 }, generator: "v.js", materials, meshing: { lodRanges: [40, 80] }, ...more }, { "v.js": { materialAt } });
test("a voxel ground holds any number of materials, wind, inset tops and growth", () => {
  const materials = Object.fromEntries(Array.from({ length: 200 }, (_, k) => ["m" + k, { color: "#777777" }]));
  Object.assign(materials, { turf: { tones: ["#113311", "#226622", "#44aa44"], growth: [{ on: "top", tones: ["#33aa33"], height: [1, 3], density: 0.4 }, { on: "side", density: 0.1, head: 1 }] }, leaf: { cutout: true, wind: { force: 0.2 } }, lake: { transparent: true, opacity: 0.6, liquidKind: "water", surfaceInset: 0.1 } });
  const { world, ground: own } = voxels(materials, (ctx) => (ctx.y < 0 ? "m199" : ctx.y < 1 ? (ctx.x > 0 ? "turf" : "lake") : ctx.y < 2 && ctx.x > 4 && ctx.x < 6 && ctx.z > 4 && ctx.z < 6 ? "leaf" : "air")), before = faults.length;
  desk.world = world; desk.place = "main"; lookFrom(0, 6, 0);
  const site = new ground.Site("main"); settle(site);
  const { bricks } = site, brick = bricks.columns.get("0,0,0").bricks.get(0), id = own.cells.idOf("turf");
  assert.ok(bricks.room >= 2 * 203); assert.equal(ground.pictures.blocks.userData.gpu.high, bricks.room);
  assert.deepEqual(brick.slots, [0, 4]); assert.equal(brick.growth.length, 1); assert.ok(brick.growth[0].count >= 32 * 32 - 1);
  assert.equal(bricks.facts[id].plan.covers[0], 0.4); assert.equal(bricks.facts[own.cells.idOf("leaf")].force, 0.2);
  assert.ok(bricks.bytes > 0); site.drop(); assert.equal(bricks.bytes, 0);
  assert.deepEqual(faults.slice(before), []);
});

test("the look of a voxel keeps every accent, both joints, the cap and its own relief", () => {
  const out = new Float32Array(4 * 91);
  ground.blockWords({ texture: "/a.png", pbr: true }, 3, 0, out, 0); assert.equal(out[3], 3); assert.equal(out[7] & 8, 8);
  ground.blockWords({ tones: ["#000", "#fff"], pattern: { blocks: { course: 3, run: 5, joint: "both" }, accents: [{ tone: 1, share: 0.1 }, { tone: 0, share: 0.2 }, { tone: 1, share: 0.3 }] } }, -1, 1, out, 0);
  assert.deepEqual([...out.slice(96, 106)].map((v) => Math.round(v * 100) / 100), [1, 1, 3, 0, 1, 0.1, 0, 0.2, 1, 0.3]);
});

test("an inset block lowers its whole top, and a smooth ground still draws its water and leaves", () => {
  const low = { ...solid, inset: 0.25 }, one = shapesOf(run(meshBrick(cubes((x, y, z) => x === 3 && y === 4 && z === 5), 1, [null, low]))), tops = [...one.positions].filter((v, i) => i % 3 === 1);
  assert.equal(Math.max(...tops), 4.75); assert.equal(one.indices.length, 36);
  const both = cubes((x, y) => (y < 4 ? 1 : y < 6 ? 2 : 0)), facts = [null, solid, { ...solid, slot: 2, isClear: true }], joined = shapesOf(joinSlots(run(smoothBrick(both, 1, facts)), run(meshBrick(both, 1, facts, { only: (its) => its.isClear }))));
  assert.deepEqual(joined.parts.map((part) => part.look), [0, 2]);
});

test("a place seen from the side draws only the slice of its voxels", () => {
  const { world, ground: own } = placeOf({ kind: "voxel", cellSize: 1, verticalRange: { min: -16, max: 32 }, generator: "v.js", materials: { stone: {} } }, { "v.js": { materialAt: (ctx) => (ctx.y < 0 ? "stone" : "air") } }, { mode: "2d-side" });
  world.modeOf = () => "2d-side"; own.ready(); assert.equal(own.cells.slice.axis, 2); desk.world = world; desk.place = "main"; lookFrom(0, 0, 50);
  const site = new ground.Site("main"); settle(site);
  const columns = [...site.bricks.columns.values()].filter((column) => column.isShown);
  assert.ok(columns.length > 1); assert.ok(columns.every((column) => column.level === 0 && column.iz === Math.floor(own.cells.slice.cell / BRICK)));
  const { box } = columns[0].bricks.get(-1).mesh; assert.ok(box.max[2] - box.min[2] <= 1.001, "it is " + (box.max[2] - box.min[2]) + " m thick"); assert.equal(site.isNear, true);
  site.drop();
});

test("the ground cover grows on the floors of caves too", () => {
  const { world, ground: own } = voxels({ moss: { color: "#335533" } }, (ctx) => (ctx.y < 8 && !(ctx.y > 0 && ctx.y < 4) ? "moss" : "air"), { decorations: { bindings: { moss: ["tufts"] }, layers: { tufts: { density: 4, items: [{ kind: "sprite", texture: "/cdn/a.png" }] } } } });
  desk.world = world; desk.place = "main"; lookFrom(0, 2, 0);
  const site = new ground.Site("main"); settle(site);
  const out = [0, 0]; assert.equal(site.field.reaches(0, 0, 0, out), true); assert.deepEqual(out, [8, 8]); assert.equal(site.field.reaches(0, 0, 0, out, 1), true); assert.deepEqual(out, [0, 0]);
  assert.equal(site.field.grows(0, 0, 0, 0, 1), true); assert.equal(site.field.reaches(0, 0, 0, out, 2), false);
  assert.equal(site.covers[0].rings.filter((ring) => ring.storey > 0).length, 2); assert.equal(storeyLayer(1, 2), 6);
  site.drop();
});

test("things are scattered on the model named as their ground, as far as asked, with lights and signs of their own", async () => {
  const { shown: rows_, makers, maker } = await import("./rows.mjs"), { MeshGround, bedOf, countOf } = await import("./beds.mjs"), { world, place } = placeOf({ kind: "off", decorations: { layers: { "scatter:bed": { material: { color: "#00ff00" }, maxDistance: 77 } } } });
  const deck = { num: 800, id: "deck", place: "main", kind: "object", alive: true, data: {} }, roof = { positions: new Float32Array([-10, 5, -10, 10, 5, -10, 10, 5, 10, -10, 5, 10]), indices: new Uint32Array([0, 2, 1, 0, 3, 2]), version: 1 };
  world.named = (id) => (id === "deck" ? deck : null); desk.world = world; desk.frame++; lookFrom(0, 8, 20);
  rows_[800] = { row: deck, isUp: true, matrix: new Matrix4(), parts: new Map([["primitive", { triangles: () => roof }]]) };
  const bed = new MeshGround("main", ["deck"], "x"); assert.equal(bed.heightAt(3, 4), 5); assert.equal(bed.heightAt(30, 4), null); assert.deepEqual(bed.normalAt(0, 0), { x: 0, y: 1, z: 0 });
  rows_[800].matrix.makeTranslation(0, 2, 0); assert.equal(bed.follow(), true); assert.equal(bed.heightAt(3, 4), 7); assert.equal(bed.follow(), false);
  assert.equal(countOf({ bounds: { shape: "field", field: "f", density: 0.01 } }, { read: (name, x) => (x > 0 ? 1 : 0) }, 0, 0), 200);
  const kept = [], hadLight = makers.get("light"); maker("light", (its, spec) => { const part = { spec, place(at) { part.y = at.matrix.elements[13]; }, dress() {}, drop() { part.isGone = true; } }; kept.push(part); return part; });
  const stage = scatter.install({}), row = { num: 801, id: "bed", place: "main", kind: "object", alive: true, data: {}, children: [] }, spec = { count: 12, surface: { mesh: "deck" }, bounds: { shape: "circle", radius: 5 }, templates: [{ primitive: { kind: "box", width: 1, height: 3, depth: 1 }, light: { kind: "point", intensity: 3 } }] };
  row.data.scatter = spec;
  assert.equal(bedOf(row, spec).maxDistance, 77); assert.deepEqual(bedOf(row, spec).templates[0].material, { color: "#00ff00" });
  const host = { row, data: row.data, place: "main", matrix: new Matrix4(), mask: 1, isHidden: false, isUp: true }, part = makers.get("scatter")(host, spec); part.place(host);
  for (let n = 0; n < 50 && (n < 3 || part.owes); n++) stage.before(0.016, 1, long());
  assert.equal(part.count, 12); assert.equal(part.runs[0].far, 77); assert.equal(part.strays.length, 12); assert.equal(kept.length, 12); assert.ok(kept.every((its) => Math.abs(its.y - 7) < 1e-5));
  part.drop(); assert.ok(kept.every((its) => its.isGone)); if (hadLight) maker("light", hadLight); else makers.delete("light"); rows_[800] = undefined;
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
  return Promise.all([import("./dress.mjs"), import("./growth.mjs"), import("./tilemap.mjs")]).then(([{ scriptedKind }, growth, tilemap]) => {
    const extra = { growth, tilemap }, { MeshStandardNodeMaterial, MeshBasicNodeMaterial } = THREE, { mix, vec3, vec2, hash, positionLocal, uv, vertexColor, positionWorld, cameraPosition } = TSL;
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
    for (const slot of [0, 1, 2, 3, 4, 5]) put("blocks-" + slot, ground.blockKind(slot), cube, slot % 3 === 2 ? ["main"] : ["main", "shade"]);
    const swaying = scriptedKind({ material() { return new MeshStandardNodeMaterial(); } }, "sway.js", {}, { colours: true, sprite: "sway" }), coloured = new Mesh(shapesOf(run(meshBrick(cubes((x, y) => y === 0), 1, [null, solid])), () => [1, 1, 1, 1]));
    ground.onWind(swaying.kind); put("blocks-own", swaying.kind, coloured);
    const { growKind, stackMesh, planOf } = extra.growth, { tileKind, tileNodes, onTiles } = extra.tilemap;
    put("growth", growKind(), stackMesh(planOf({ tones: ["#000", "#fff"], growth: [{ on: "top", step: 0.5, head: 1, density: 0.5 }] }, 1)), ["main"]);
    const tile = new Mesh({ positions: new Float32Array(9), normals: new Float32Array(9).fill(1), uvs: new Float32Array(6), indices: new Uint32Array([0, 1, 2]) });
    put("tiles", tileKind(false), tile, ["main"]); put("tiles-lit", tileKind(true), tile, ["main"]);
    const own = scriptedKind({ material(ctx) { const m = new MeshBasicNodeMaterial(); m.colorNode = vec3(ctx.tile.uv, ctx.tile.id).mul(ctx.tile.uvRect.z).add(uv().x); return m; } }, "tile.js", {}, { sprite: "tile", tile: tileNodes() });
    onTiles(own.kind); put("tiles-own", own.kind, tile, ["main"]);
    const snow = scriptedKind({ material(ctx) { const m = new MeshStandardNodeMaterial(); m.colorNode = vec3(ctx.field("snow").sampleWorld()).add(ctx.field("mud").sampleWorld(vec2(1, 2))); return m; } }, "snow.js", {}, {});
    put("field", snow.kind, tile, ["main"]);
    checked(out, many);
  });
});
