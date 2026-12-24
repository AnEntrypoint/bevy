import test from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { existsSync, readFileSync, readdirSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { fileURLToPath, pathToFileURL } from "node:url";
import { dirname, join, relative } from "node:path";

const HERE = dirname(fileURLToPath(import.meta.url)), WEB = dirname(HERE), WGSL = mkdtempSync(join(tmpdir(), "draw6-")), CHECK = process.env.WGSL_CHECK ?? "/data/workspace/tmp/bevy-scratch/draw6/wgsl-check";
const GAMES = ["/data/workspace/game-25", "/data/workspace/game-28", "/data/workspace/bush-doof", "/workspace/extra/game-16"].filter(existsSync);
const absent = (file) => { const names = new Set(["install"]); for (const one of readdirSync(HERE)) if (one.endsWith(".mjs") && !one.endsWith(".test.mjs")) for (const [, list] of readFileSync(join(HERE, one), "utf8").matchAll(new RegExp("import \\{([^}]*)\\} from \"" + file.replaceAll(".", "\\.") + "\"", "g"))) for (const name of list.split(",")) names.add(name.trim().split(" ")[0]); return "data:text/javascript," + encodeURIComponent([...names].filter(Boolean).map((name) => "export const " + name + " = Object.assign(() => null, { wet: 0, rain: 0 });").join("\n")); };
registerHooks({
  resolve(name, context, next) {
    if (name.startsWith("builtin/")) { const at = join(WEB, "builtin", name.slice(8) + ".mjs"); if (existsSync(at)) return { url: pathToFileURL(at).href, shortCircuit: true }; }
    if (name.startsWith("./") && context.parentURL?.startsWith(pathToFileURL(HERE).href) && !existsSync(join(HERE, name.slice(2)))) return { url: absent(name), shortCircuit: true };
    return next(name, context);
  },
});
const { desk, Budget, faults } = await import("./desk.mjs"), THREE = await import("./three.mjs");
const engine = new Proxy({ draw_program: () => undefined, draw_texture: () => true, draw_image: () => true, draw_group: () => true, draw_program_state: () => 1 }, { get: (its, name) => its[name] ?? (() => undefined) });
Object.assign(desk, { engine, wide: 1600, high: 900, cssWide: 800, cssHigh: 450, ratio: 2, limits: { maxTextureDimension2D: 8192 } });
const shapes = await import("./shapes.mjs"), scripted = await import("./scripted.mjs"), lines = await import("./lines.mjs"), { Mesh } = await import("./meshes.mjs"), { makers } = await import("./rows.mjs"), { settleMeshes, owedMeshes } = await import("./bodies.mjs"), { weave, Weaver, layoutOf } = await import("./weave.mjs"), { takeOver, bends, scriptedKind } = await import("./dress.mjs");
const { shapeOf, KINDS, splineShape, SPLINES, LAMP_STYLES, room, roomBoxes, pathShape, svgPath, turned } = shapes, { buildGeometry, contextOf, lodsOf, slicedLods } = scripted;
Weaver.prototype.getInstanceIndex = function () { return this.geometry.hasAttribute("copy") ? "u32(" + this.getAttribute("copy", "float").name + ")" : "thing_at"; };
Weaver.prototype.getVertexIndex = function () { return this.geometry.hasAttribute("knot") ? "u32(" + this.getAttribute("knot", "vec2").name + (this.context.knot ? ".y" : ".x") + ")" : this.getBuiltin("vertex_index", "vertexIndex", "u32", "attribute"); };

const POINTS = [[0, 0, 0], [6, 1, 2], [12, 0, -3], [20, 2, 0]], FLAT = new Set(["plane", "circle", "ring"]), OPEN = new Set(["plane", "circle", "ring", "line", "points", "lathe", "custom"]);
const GIVEN = {
  tube: { points: POINTS, radius: 0.3 }, lathe: { points: [[0, 0], [1, 0.2], [0.6, 1], [0, 1.4]] }, extrude: { shape: [[-1, 0], [1, 0], [1, 2], [-1, 2]], holes: [[[-0.5, 0.5], [-0.5, 1.5], [0.5, 1.5], [0.5, 0.5]]], depth: 0.5 },
  wall: { width: 6, height: 3, holes: [{ x: 0, bottomY: 0, w: 1.2, h: 2.2 }, { x: 2, bottomY: 1, w: 1, h: 1 }] }, line: { points: POINTS }, points: { count: 5 }, custom: { geometry: { positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], uvs: [0, 0, 1, 0, 0, 1] } },
};
const cornersOf = (shape, i) => [0, 1, 2].map((k) => { const at = 3 * shape.indices[i + k]; return [shape.positions[at], shape.positions[at + 1], shape.positions[at + 2]]; });
function facts(shape) {
  let volume = 0, wrong = 0, many = 0, area = 0, against = 0;
  for (let i = 0; i < shape.indices.length; i += 3) {
    const [a, b, c] = cornersOf(shape, i), u = b.map((v, k) => v - a[k]), v = c.map((w, k) => w - a[k]), n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], big = Math.hypot(...n);
    volume += (a[0] * n[0] + a[1] * n[1] + a[2] * n[2]) / 6; area += big / 2;
    if (big < 1e-7) continue;
    many++;
    let along = 0;
    for (let k = 0; k < 3; k++) for (let j = 0; j < 3; j++) along += n[j] * shape.normals[3 * shape.indices[i + k] + j];
    if (along <= 0) { wrong++; against += big / 2; }
  }
  return { volume, wrong, many, area, against };
}
function sound(shape, name) {
  const corners = shape.positions.length / 3;
  for (const key of ["positions", "normals", "uvs", "colours", "surface", "glow"]) if (shape[key]) assert.ok(shape[key].every(Number.isFinite), name + " " + key);
  assert.equal(shape.normals.length, 3 * corners, name); assert.equal(shape.uvs.length, 2 * corners, name);
  assert.ok(shape.indices.length > 0 && shape.indices.length % 3 === 0 && shape.indices.every((i) => i < corners), name + " indices");
  for (let k = 0; k < 3; k++) assert.ok(shape.box.max[k] >= shape.box.min[k], name + " box");
  new Mesh(shape).drop();
}

test("every primitive kind stands on its feet, faces outward and spans its picture once", () => {
  for (const kind of KINDS) {
    const shape = shapeOf({ kind, ...GIVEN[kind] });
    sound(shape, kind);
    if (shape.topology) continue;
    const { volume, wrong, many } = facts(shape);
    assert.ok(wrong <= many * 0.01, kind + ": " + wrong + " of " + many + " triangles face against their normals");
    if (!OPEN.has(kind)) assert.ok(volume > 0, kind + " volume " + volume);
    assert.ok(shape.uvs.every((v) => v >= -0.05 && v <= (/hedron$/.test(kind) ? 1.4 : 1.05)), kind + " uvs " + Math.min(...shape.uvs) + " " + Math.max(...shape.uvs));
    if (!FLAT.has(kind) && kind !== "tube") assert.ok(Math.abs(shape.box.min[1]) < 1e-5, kind + " feet " + shape.box.min[1]);
  }
  assert.throws(() => shapeOf({ kind: "wedge" }), /no primitive of the kind 'wedge'/);
  assert.deepEqual(shapeOf("box").box, { min: [-0.5, 0, -0.5], max: [0.5, 1, 0.5] });
});
test("primitives keep the sizes and options of the reference", () => {
  const size = (spec) => { const { box } = shapeOf(spec); return box.max.map((v, k) => +(v - box.min[k]).toFixed(3)); };
  assert.deepEqual(size({ kind: "capsule" }), [2, 3, 2]);
  assert.deepEqual(size({ kind: "cylinder", radius: 0.5, height: 2 }), [1, 2, 1]);
  assert.deepEqual(size({ kind: "pyramid", width: 4, depth: 2, height: 3 }), [4, 3, 2]);
  assert.deepEqual(size({ kind: "ellipsoid", radiusX: 1, radiusY: 2, radiusZ: 3 }), [2, 4, 6]);
  assert.deepEqual(size({ kind: "archway", width: 2, height: 3, depth: 0.4 }), [2, 3, 0.4]);
  assert.deepEqual(size({ kind: "squareArch" }), [6, 8, 1]);
  assert.deepEqual(size({ kind: "wall", width: 4, height: 3, depth: 0.2, facing: "x" }), [0.2, 3, 4]);
  assert.deepEqual(size({ kind: "wall", width: 4, height: 3, depth: 0.2, facing: "y" }), [4, 0.2, 3]);
  const hole = facts(shapeOf({ kind: "wall", ...GIVEN.wall })).volume;
  assert.ok(Math.abs(hole - (18 - 1.2 * 2.2 - 1) * 0.2) < 1e-6, "wall holes " + hole);
  assert.ok(Math.abs(facts(shapeOf({ kind: "extrude", ...GIVEN.extrude })).volume - 1.5) < 1e-6);
  const nested = facts(shapeOf({ kind: "extrude", depth: 1, shape: "M0 0h10v10h-10z M2 2h6v6h-6z M4 4h2v2h-2z" })).volume;
  assert.ok(Math.abs(nested - 68) < 1e-4, "even-odd " + nested);
  assert.equal(shapeOf({ kind: "extrude", depth: 1, shape: [[0, 0], [1, 0], [1, 1]], holes: [[[5, 5], [6, 5], [6, 6]]] }).notes.length, 1);
  const down = shapeOf({ kind: "hemisphere", direction: "down" });
  assert.ok(Math.abs(down.box.max[1] - 1) < 1e-6);
});
test("a custom geometry keeps its lanes, runs, copies and direction", () => {
  const positions = [0, 0, 0, 1, 0, 0, 0, 1, 0], two = { positions: [...positions, 2, 0, 0, 3, 0, 0, 2, 1, 0], textureRuns: [{ texture: "cdn/a.png", start: 3, count: 3 }] };
  const runs = shapeOf({ kind: "custom", geometry: { ...two, colors: Array(24).fill(0.5), emissive: Array(18).fill(2), roughness: Array(6).fill(0.3), metalness: Array(6).fill(1) } });
  assert.deepEqual(runs.parts, [{ first: 0, count: 3, albedo: null }, { first: 3, count: 3, albedo: "cdn/a.png" }]);
  assert.equal(runs.sways, false); assert.ok(Math.abs(runs.surface[0] - 0.3) < 1e-6 && runs.surface[1] === 1 && runs.glow[0] === 2);
  const many = shapeOf({ kind: "custom", geometry: { positions, instances: { layout: { offset: "float32x3", yaw: "unorm16", scale: "float32", tint: "unorm8x4", kind: "float32" }, data: [5, 0, 0, 0.25, 2, 1, 0, 0, 1, 7, 0, 0, 9, 0, 1, 0, 1, 0, 1, 8], bounds: { min: [-9, -9, -9], max: [9, 9, 9] } } } });
  assert.equal(many.positions.length, 18); assert.deepEqual([...many.extra.kind.data], [7, 7, 7, 8, 8, 8]); assert.deepEqual([...many.extra.copy.data], [0, 0, 0, 1, 1, 1]);
  assert.ok(Math.abs(many.positions[3] - 5) < 1e-6 && Math.abs(many.positions[5] + 2) < 1e-6, "turned by a quarter: " + many.positions.slice(3, 6)); assert.equal(many.colours[4], 1); assert.equal(many.box.max[0], 9);
  const east = shapeOf({ kind: "custom", forward: "+x", geometry: { positions: [0, 0, 0, 1, 0, 0, 0, 1, 0] } });
  assert.deepEqual([...east.positions.slice(3, 6)].map((v) => v + 0), [0, 0, -1]);
  for (const [forward, from] of [["+z", [0, 0, 1]], ["-x", [-1, 0, 0]], ["+x", [1, 0, 0]]]) assert.deepEqual([...turned({ positions: Float32Array.from(from) }, forward).positions].map((v) => v + 0), [0, 0, -1]);
  assert.throws(() => shapeOf({ kind: "custom", geometry: { positions, uvs: [1] } }), /3 corners and 1 numbers in uvs/);
});
test("path data of every command becomes points", () => {
  const [one] = svgPath("M0,0 l10,0 h5 v5 c0,5 5,5 5,0 s5-5 5,0 q5,5 10,0 t10,0 a5,5 0 0110,0 z");
  assert.ok(one.closed && one.points.length > 60 && one.points.flat().every(Number.isFinite));
  assert.deepEqual(one.points.at(-1).map((v) => +v.toFixed(6)), [55, 5]);
  assert.throws(() => svgPath("M0 0 X3"), /no command 'X'/);
});
test("a room clears its inside, opens its walls and lays floor and ceiling apart", () => {
  const spec = { width: 8, depth: 6, height: 3, ceiling: true, openings: [{ side: "south", width: 2, offset: 1 }] }, shape = room(spec), boxes = roomBoxes(spec);
  sound(shape, "room");
  assert.deepEqual(shape.parts.map((part) => part.look), [0, 1, 2]);
  assert.equal(boxes.filter((box) => box.side === "south").length, 2);
  for (const { look, centre, size } of boxes) if (look === 0) assert.ok(Math.abs(centre[0]) + size[0] / 2 > 4 - 1e-9 || Math.abs(centre[2]) + size[2] / 2 > 3 - 1e-9);
  assert.ok(!boxes.some(({ look, centre: [x, , z], size: [w, , d] }) => look === 0 && Math.abs(x - 1) < w / 2 && Math.abs(z - 3.25) < d / 2), "the door is open");
  assert.equal(facts(shape).wrong, 0);
  assert.throws(() => room({ width: 1, depth: 1, openings: [{ side: "up", width: 1 }] }), /no side 'up'/);
});

const hills = (x, z) => 0.6 * Math.sin(x / 5) + 0.4 * Math.cos(z / 4), KEPT = { fence: ["picket", "privacy", "post-and-rail", "split-rail", "iron", "chain-link"], hedge: ["trimmed", "wild"], powerline: ["wood-distribution", "steel-transmission"], handrail: ["metal", "old-wood"], streetlight: LAMP_STYLES };
test("every spline kind and style is laid, on the flat, on hills, closed and round hard corners", () => {
  let count = 0;
  const bad = [];
  for (const kind of SPLINES) for (const style of [undefined, ...(KEPT[kind] ?? [])]) {
    if (kind === "data-only") { assert.equal(splineShape({ kind }), null); continue; }
    const script = kind === "scripted" ? () => ({ points: [[-1, 0], [1, 0], [1, 1], [-1, 1]], edges: [null, { color: "#ff0000", emissive: "#00ff00" }, null, null] }) : null;
    for (const [name, spec, ground] of [["flat", { points: POINTS }, () => 0], ["hills", { points: POINTS, snapToTerrain: true }, hills], ["closed", { points: [[0, 0, 0], [20, 0, 0], [20, 0, 20], [0, 0, 20]], closed: true, cornerMode: "hard" }, hills], ["rectangle", { shape: { kind: "rectangle", center: [0, 0, 0], width: 12, depth: 8, yaw: 30 }, snapToTerrain: true }, hills]]) {
      const label = kind + " " + (style ?? "") + " " + name, shape = splineShape({ kind, style, ...spec }, { ground, script });
      sound(shape, label); count++;
      const { against, area } = facts(shape);
      if (against > area * 0.01) bad.push(label + ": " + against + " of " + area + " square metres face inward");
      assert.ok(shape.box.max[1] < 16 && shape.box.min[1] > -9, label + " height " + shape.box.min[1] + " " + shape.box.max[1]);
      assert.deepEqual(shape.positions, splineShape({ kind, style, ...spec }, { ground, script }).positions, label + " twice");
    }
  }
  console.log("splines laid: " + count);
  assert.deepEqual(bad, []);
  assert.throws(() => splineShape({ kind: "fence", style: "wild", points: POINTS }), /has no style 'wild'; it has picket/);
  assert.throws(() => splineShape({ kind: "river", points: POINTS }), /no spline of the kind 'river'/);
});
test("a road lies on the ground, tapers and wears its roadside; posts reach the ground", () => {
  const road = splineShape({ kind: "road", points: [[0, 5, 0], [30, 5, 0]], width: [4, 8], snapToTerrain: true, roadside: { sidewalks: true, hedges: { style: "wild" }, lampPosts: { sides: "left" }, markings: true } }, { ground: hills });
  const top = road.parts.find((part) => part.look === 0);
  let seen = 0;
  for (let i = top.first; i < top.first + top.count; i++) { const at = 3 * road.indices[i], over = road.positions[at + 1] - hills(road.positions[at], road.positions[at + 2]); assert.ok(Math.abs(over - 0.04) < 1e-4 || Math.abs(over + 0.2) < 1e-4, "road over ground " + over); seen++; }
  assert.ok(seen > 100 && road.glow && road.parts.length === 2);
  const wide = (x) => { let w = 0; for (let i = top.first; i < top.first + top.count; i++) { const at = 3 * road.indices[i]; if (Math.abs(road.positions[at] - x) < 0.01) w = Math.max(w, Math.abs(road.positions[at + 2])); } return w; };
  assert.ok(Math.abs(wide(0) - 2) < 0.01 && Math.abs(wide(30) - 4) < 0.01, "taper " + wide(0) + " " + wide(30));
  const fence = splineShape({ kind: "fence", points: [{ x: 0, z: 0, y: { terrain: 2 } }, { x: 10, z: 0, y: { terrain: 2 } }], snapToTerrain: true }, { ground: () => 1 });
  assert.ok(fence.box.min[1] < 1 && fence.box.max[1] > 4, "lifted fence " + fence.box.min[1] + " " + fence.box.max[1]);
  const wire = splineShape({ kind: "powerline", points: [[0, 0, 0], [50, 0, 0]] }, { ground: () => 0 });
  assert.ok(wire.box.max[1] > 7.8 && wire.box.min[1] <= 0);
  sound(pathShape({ points: POINTS, radius: 0.2 }), "path"); sound(pathShape({ beziers: [{ from: [0, 0, 0], c1: [1, 2, 0], c2: [3, 2, 0], to: [4, 0, 0] }] }), "bezier path");
});

test("a geometry script's verbs reach the mesh", () => {
  const module = {
    params: { size: 2, tone: { default: "#ff0000" } },
    skeleton: () => ({ tail: { parent: "body", pivot: [0, 1, 0] }, body: { pivot: { x: 0, y: 0, z: 0 } } }),
    geometry(ctx) {
      const its = { __proto__: ctx }, s = ctx.param("size", 1);
      ctx.color(ctx.params.tone).roughness(0.4); its.quad(0, 0, 0, s, 0, 0, s, s, 0, 0, s, 0);
      ctx.color(null); ctx.albedo("cdn/a.png"); ctx.bone("tail"); ctx.emissive(4, 2, 1); ctx.attribute("part", 3); ctx.sway(0.5); ctx.tri(0, 0, 1, 1, 0, 1, 0, 1, 1);
      ctx.albedo(null); ctx.bone(null); ctx.emissive(null); ctx.sway(0); ctx.metalness(1); ctx.quad(0, 0, 2, 1, 0, 2, 1, 1, 2, 0, 1, 2);
      return { uvs: Array.from({ length: 30 }, (_, i) => i) };
    },
  };
  const shape = buildGeometry(module, "scripts/a.js", { seed: 3 });
  sound(shape, "verbs");
  assert.deepEqual(shape.parts.map(({ first, count, albedo }) => [first, count, albedo]), [[0, 12, null], [12, 3, "cdn/a.png"]]);
  assert.deepEqual(shape.skeleton.map((bone) => [bone.name, bone.parent]), [["body", null], ["tail", "body"], ["", null]]);
  const last = shape.indices[12];
  assert.equal(shape.joints[4 * last], 1); assert.equal(shape.joints[4 * shape.indices[0]], 2); assert.equal(shape.extra.part.data[last], 3); assert.equal(shape.extra.attribute.data[shape.indices[0]], 0);
  assert.deepEqual([...shape.glow.slice(3 * last, 3 * last + 3)], [4, 2, 1]); assert.equal(shape.surface[4 * last + 3], 0.5); assert.deepEqual([...shape.uvs.slice(2 * last, 2 * last + 2)], [12, 13]);
  assert.deepEqual(shape.wears, { roughness: true, metalness: true }); assert.equal(shape.sways, true);
  assert.equal(shape.positions.length / 3, 15);
});
test("smooth welds one form, flat keeps edges, and the same seed gives the same mesh", () => {
  const cube = (isSmooth) => ({ geometry(ctx) { if (isSmooth) ctx.smooth(); const p = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]; for (const f of [[4, 5, 6, 7], [1, 0, 3, 2], [5, 1, 2, 6], [0, 4, 7, 3], [7, 6, 2, 3], [0, 1, 5, 4]]) ctx.quad(...f.flatMap((i) => p[i])); return { uvs: Array(72).fill(0) }; } });
  const round = buildGeometry(cube(true), "a.js"), hard = buildGeometry(cube(false), "a.js");
  assert.equal(round.positions.length / 3, 8); assert.equal(hard.positions.length / 3, 24); assert.equal(facts(round).wrong + facts(hard).wrong, 0);
  const wild = { geometry(ctx) { for (let i = 0; i < 9; i++) ctx.tri(ctx.random(), i, 0, 1, ctx.noise(i, 0.5), 0, 0, 1, ctx.random()); } }, a = buildGeometry(wild, "w.js", { seed: 5 }), b = buildGeometry(wild, "w.js", { seed: 5 }), c = buildGeometry(wild, "w.js", { seed: 6 });
  assert.deepEqual(a.positions, b.positions); assert.notDeepEqual(a.positions, c.positions);
  const ctx = contextOf(wild, "w.js", { seed: 5 }); wild.geometry(ctx);
  assert.equal(scripted.emittedBy(ctx).positions.length, 81);
});
test("levels switch by size, share one mesh when the script has none, and can be built one a frame", () => {
  const module = { geometry(ctx) { const n = Math.max(1, 600 >> (2 * ctx.lod)); for (let i = 0; i <= n; i++) ctx.tri(i / n, 0, 0, 1, 1, 0, 0, 1, i); } }, levels = lodsOf(module, "l.js");
  assert.ok(levels.length >= 4 && levels.every((level, k) => k === 0 || level.indices.length < levels[k - 1].indices.length) && levels.slice(0, -1).every((level, k) => level.to >= 8 && (k === 0 || level.to > levels[k - 1].to)) && levels.at(-1).to === undefined);
  assert.equal(lodsOf({ geometry: (ctx) => ctx.tri(0, 0, 0, 1, 0, 0, 0, 1, 0) }, "o.js").length, 1);
  const next = slicedLods(module, "l.js"); let frames = 1, got; while (!(got = next())) frames++;
  assert.equal(frames, 11); assert.equal(got.length, levels.length);
  let landed = null;
  const waits = { geometry: (ctx) => { landed = ctx.params.map; ctx.tri(0, 0, 0, 1, 0, 0, 0, 1, 0); } }, store = { data: null };
  assert.equal(lodsOf(waits, "s.js", { params: { map: { samples: "/cdn/x.png" } }, samples: () => store }), null);
  store.data = { width: 1, height: 1, data: new Uint8Array(4) };
  assert.equal(lodsOf(waits, "s.js", { params: { map: { samples: "/cdn/x.png" } }, samples: () => store }).length, 1); assert.equal(landed, store.data);
});
const CASES = new Map();
for (const body of ["export function geometry(ctx) { ctx.wedge(1); }", "export function geometry() {}\n", "export const nothing = 1;", "export function geometry(ctx) { ctx.tri(0,0,0,1,0,0,0,1,0); return { uvs: [1, 2] }; }", "export const skeleton = () => ({ a: { pivot: [0, 0, 0] } }); export function geometry(ctx) { ctx.bone('b'); }"]) CASES.set(body, await import("data:text/javascript," + encodeURIComponent(body)));
test("a script that fails is named with its line", async () => {
  mkdirSync(WGSL, { recursive: true });
  const at = join(WGSL, "bad-geo.mjs"), build = async (body) => { writeFileSync(at, body); return import(pathToFileURL(at).href + "?" + body.length); };
  const nan = await build("export function geometry(ctx) {\n  ctx.color('#fff');\n  ctx.tri(0, 0, NaN, 1, 0, 0, 0, 1, 0);\n}\n");
  assert.throws(() => buildGeometry(nan, "bad-geo.mjs"), (error) => error.line === 3 && /bad-geo.mjs:3: ctx.tri was given NaN as number 3/.test(error.message) && /bad-geo/.test(error.stack));
  const cases = [["export function geometry(ctx) { ctx.wedge(1); }", /wedge is not a function/], ["export function geometry() {}\n", /emits no face/], ["export const nothing = 1;", /exports no geometry/], ["export function geometry(ctx) { ctx.tri(0,0,0,1,0,0,0,1,0); return { uvs: [1, 2] }; }", /3 corners and returns 2 numbers in uvs/], ["export const skeleton = () => ({ a: { pivot: [0, 0, 0] } }); export function geometry(ctx) { ctx.bone('b'); }", /no bone 'b'/]];
  for (const [body, said] of cases) assert.throws(() => 0 || buildGeometry(CASES.get(body), "bad-geo.mjs"), said);
});

const BY_CODE = { "scripts/shop/parts-geo.js": { parts: [{ c: "#aa8866", at: [0, 0, 0], size: [1, 1, 1], solid: true }, { k: "ring", c: "#fff", e: [4, 2, 1], at: [0, 2, 0], R: 0.5, t: 0.1 }, { k: "bar", c: "#fff", e: "#f00", a: [0, 0], b: [1, 1], w: 0.1, z0: 0, z1: 0.1 }, { k: "cyl", c: "#fff", at: [2, 0, 0], h: 1, r0: 0.5, r1: 0.3, solid: true }] }, "scripts/hall-plinths.js": { slots: [[0, 0, 1], [3, 1, 0]] } };
const walk = (folder, out = []) => { for (const entry of readdirSync(folder, { withFileTypes: true })) { if (entry.name === "node_modules" || entry.name === ".git" || entry.name === "dist") continue; const at = join(folder, entry.name); if (entry.isDirectory()) walk(at, out); else out.push(at); } return out; };
test("every geometry script of the games builds, with each set of parameters its places give", { skip: !GAMES.length, timeout: 900000 }, async () => {
  const rows = [], broken = [];
  for (const game of GAMES) {
    const files = walk(game), asked = new Map();
    for (const file of files) if (/\.(ya?ml|js|mjs)$/.test(file)) {
      const text = readFileSync(file, "utf8");
      for (const m of text.matchAll(/\{\s*"?kind"?:\s*["']?scripted["']?/g)) { let depth = 0, end = m.index; for (; end < text.length; end++) { if (text[end] === "{") depth++; else if (text[end] === "}" && --depth === 0) break; } try { const spec = lines.flowOf(text.slice(m.index, end + 1)), script = String(spec.script).replace(/^\//, ""); if (!asked.has(script)) asked.set(script, new Map()); asked.get(script).set(JSON.stringify(spec), spec); } catch {} }
    }
    for (const file of files.filter((one) => /\.m?js$/.test(one) && /export\s+(async\s+)?(function|const)\s+geometry\b/.test(readFileSync(one, "utf8")))) {
      const name = relative(game, file), module = await import(pathToFileURL(file).href), sets = [...(asked.get(name)?.values() ?? [])];
      if (typeof module.geometry !== "function") continue;
      if (!sets.length) sets.push({ params: BY_CODE[name] });
      const began = performance.now();
      let corners = 0, levels = 0, wrong = 0, many = 0;
      for (const spec of sets.slice(0, 12)) try {
        const got = lodsOf(module, name, { params: spec.params ?? {}, seed: spec.seed ?? 0, forward: spec.forward });
        for (const shape of got) { sound(shape, name); const its = facts(shape); wrong += its.wrong; many += its.many; }
        corners = Math.max(corners, got[0].positions.length / 3); levels = Math.max(levels, got.length);
        if (typeof module.collider === "function") module.collider(contextOf(module, name, { params: spec.params ?? {}, seed: spec.seed ?? 0 }));
      } catch (error) { broken.push(name + " " + JSON.stringify(spec.params ?? {}) + ": " + error.message); }
      rows.push([game.split("/").at(-1), name, sets.length, corners, levels, (100 * wrong / Math.max(1, many)).toFixed(1) + "%", Math.round(performance.now() - began) + "ms"].join(" | "));
    }
  }
  console.log(rows.length + " geometry scripts\n" + rows.join("\n"));
  assert.deepEqual(broken, []);
});

const written = [];
function woven(name, material, layout, more = {}) { const made = weave(material, layout, { targets: ["target rgba16float 15"], depth: "depth depth32float 1 greater-equal 0 0 0", where: name, ...more }); writeFileSync(join(WGSL, name + ".wgsl"), made.words); written.push(name); return made; }
test("the shaders of lines, points and drawings are right", { skip: !existsSync(CHECK) }, () => {
  rmSync(WGSL, { recursive: true, force: true }); mkdirSync(WGSL, { recursive: true });
  const { TSL } = THREE, meshOf = (shape) => new Mesh(shape).layout, line = meshOf(shapeOf({ kind: "line", points: POINTS })), dots = meshOf(shapeOf({ kind: "points", count: 9 })), quad = layoutOf([["position", "float32x3"], ["normal", "snorm16x4"], ["uv", "float32x2"]]), told = { where: "a test" };
  for (const spec of [{}, { worldUnits: true, opacity: 0.5 }, { blending: "additive" }]) woven("line-" + JSON.stringify(spec).replace(/\W/g, ""), lines.strokeKind(spec).material, line);
  woven("line-flat", lines.strokeKind({}).material, line, { isFlat: true });
  const bent = (made, bend) => { const m = takeOver(made, told); bend(m, made); return m; }, placed = new THREE.Line2NodeMaterial({ linewidth: 3 });
  placed.positionNode = TSL.vec3(TSL.float(TSL.vertexIndex).mul(0.1), TSL.sin(TSL.time.add(TSL.float(TSL.vertexIndex))), 0); placed.colorNode = TSL.vec3(TSL.float(TSL.instanceIndex).div(9), 0, 1);
  const { words } = woven("line-placed", bent(placed, lines.lineBend), line);
  assert.ok(/knot\s*\.x/.test(words) && /knot\s*\.y/.test(words), "both ends of a segment are placed");
  const stars = new THREE.PointsNodeMaterial(); stars.positionNode = TSL.vec3(TSL.hash(TSL.instanceIndex), TSL.hash(TSL.float(TSL.instanceIndex).add(7)), 0).mul(5); stars.sizeNode = TSL.float(4).add(TSL.hash(TSL.instanceIndex)); stars.opacityNode = TSL.uv().x; stars.transparent = true;
  assert.ok(/copy/.test(woven("points", bent(stars, lines.pointBend), dots).words), "a point knows its number");
  for (const billboard of ["none", "yaw", "full"]) woven("vector-" + billboard, lines.signKind(billboard).material, quad);
  const belt = meshOf(splineShape({ kind: "conveyor", points: [[0, 0, 0], [6, 0, 0]], beltSpeed: 1.5 })), lit = takeOver(new THREE.MeshStandardNodeMaterial(), told);
  lit.colorNode = TSL.vec3(TSL.uv(), 0);
  const ran = woven("belt", lit, belt).words;
  assert.ok(/belt_run\s*\* camera\.eye\.w/.test(ran) && /mix\(\s*position, belt_next/.test(ran), "the belt runs in the shader");
  woven("belt-shade", takeOver(new THREE.MeshStandardNodeMaterial(), told), belt, { variant: "shade", targets: [], depth: "depth depth32float 1 less-equal 2 2.5 0" });
  for (const [name, spec] of [["box", { kind: "box" }], ["ball", { kind: "sphere", radius: 2 }], ["wire", { kind: "line", points: POINTS }]]) { const made = new THREE.PointsNodeMaterial(); made.sizeNode = TSL.float(3).add(TSL.hash(TSL.vertexIndex)); made.positionNode = TSL.positionLocal.add(TSL.vec3(0, TSL.sin(TSL.time), 0)); made.sizeAttenuation = name !== "ball"; const { words } = woven("dots-" + name, bent(made, bends.points), meshOf(shapes.dotShape(shapeOf(spec)))); assert.ok(/knot/.test(words) && /corner/.test(words), name + " is drawn as dots"); }
  for (const spec of [{ size: 5 }, { size: 2, sizeAttenuation: false, blending: "additive" }]) woven("plain-dots-" + spec.size, lines.strokeKind(spec, true).material, dots);
  const said = execFileSync(CHECK, [WGSL]).toString();
  console.log(said.trim().split("\n").slice(-6).join("\n"));
  assert.match(said, new RegExp("CHECKED " + written.length + " WRONG 0"));
});

class Pen { constructor() { this.said = []; return new Proxy(this, { get: (its, name) => (name in its ? its[name] : name === "measureText" ? (text) => ({ width: 8 * text.length }) : name === "getTransform" ? () => ({ a: 1, b: 0 }) : /Gradient$/.test(name) ? (...n) => { its.said.push([name, ...n]); return { stops: [], addColorStop(at, ink) { this.stops.push([at, ink]); } }; } : (...n) => { its.said.push([name, ...n]); }), set: (its, name, value) => { its[name] = value; its.said.push(["=" + name, value]); return true; } }); } }
globalThis.OffscreenCanvas = class { constructor(width, height) { this.width = width; this.height = height; this.pen = new Pen(); } getContext() { return this.pen; } };
test("a drawing is read and painted, and what lies outside is told", () => {
  const text = "<svg viewBox='0 0 320 180' width='9m'><defs><linearGradient id='g'><stop offset='0%' stop-color='red'/><stop offset='1' stop-color='#00f' stop-opacity='0.5'/></linearGradient></defs><g transform='translate(4 5) rotate(10)' opacity='0.5'><rect x='1' y='2' width='30' height='20' rx='4' fill='url(#g)' filter='drop-shadow(0 0 4 oklch(0.7 0.1 20))'/></g><text x='16' y='30' font-family='display' font-size='20' fill='#f8fafc'>Tom &amp; Kit → on</text><line x1='0' y1='0' x2='9' y2='9' stroke='#ffd9a0' stroke-dasharray='4 3'/><path d='M0 0L5 5' stroke='red'/><image href='x'/></svg>";
  const svg = lines.svgTree(text), pen = new Pen(), odd = [];
  assert.deepEqual(lines.svgFacts(svg), { x: 0, y: 0, w: 320, h: 180, order: null, wide: 9, high: 5.0625, billboard: "none" });
  lines.paintSvg(pen, svg, (error) => odd.push(error.message));
  const names = pen.said.map(([name]) => name), told = (name) => pen.said.find((one) => one[0] === name);
  assert.deepEqual(odd, ["<image> is outside what a vector draws"]);
  assert.deepEqual(told("fillText").slice(1), ["Tom & Kit → on", 16, 30]); assert.ok(names.includes("createLinearGradient") && names.includes("stroke")); assert.equal(told("=shadowColor")[1], "oklch(0.7 0.1 20)"); assert.deepEqual(told("setLineDash")[1], [4, 3]);
  assert.throws(() => lines.svgTree("<svg><g></svg>"), /closes <svg> inside <g>/);
});
test("flow yaml of a spline is read", () => {
  assert.deepEqual(lines.flowOf('{ kind: road, points: [[0, 0, 0], {x: 1, z: -2.5, y: {terrain: 2}}], closed: true, style: "a, b", w: null }'), { kind: "road", points: [[0, 0, 0], { x: 1, z: -2.5, y: { terrain: 2 } }], closed: true, style: "a, b", w: null });
  assert.throws(() => lines.flowOf("{ a: [1, 2"), /no flow yaml/);
});
test("paths, rooms, splines, lines and drawings live, change, follow the ground and go", async () => {
  const stage = await lines.install({}), ground = { heightAt: () => ground.high, high: 1, changed: [] };
  desk.world = { ground: () => ground, fault: (fault) => { throw fault.error; } }; desk.site = null;
  let num = 0;
  const shownOf = (data) => { const shown = { row: { num: num++, id: "r" + num, place: "main", data }, get data() { return data; }, place: "main", matrix: new THREE.Matrix4().makeTranslation(3, 0, 0), isUp: true, isHidden: false, dressThings() {}, settle() {} }; return shown; }, turn = () => { for (let k = 0; k < 3 || (owedMeshes() && k < 4000); k++) { stage.before(0.016, 1, new Budget(1000)); settleMeshes(new Budget(1000)); desk.frame++; } };
  const path = makers.get("path")(shownOf({ path: { points: POINTS } })), hall = shownOf({ room: { width: 5, depth: 5 }, material: { color: "#ff0000" } }), walls = makers.get("room")(hall);
  const street = shownOf({ spline: "{ kind: road, points: [[0,0,0],[10,0,0]], snapToTerrain: true }" }), road = makers.get("spline")(street, street.data.spline);
  const long = shownOf({ spline: { kind: "road", points: Array.from({ length: 40 }, (_, i) => [i * 25, 0, 30 * Math.sin(i)]), roadside: { hedges: true, sidewalks: true } } }), far = makers.get("spline")(long, long.data.spline);
  settleMeshes(new Budget(1)); assert.equal(far.box(), null, "a long road is laid over several frames");
  for (let k = 0; k < 4000 && !far.box(); k++) { stage.before(0.016, 1, new Budget(4)); settleMeshes(new Budget(4)); desk.frame++; }
  assert.ok(far.box(), "a long road is laid in the end"); far.drop();
  const strokes = shownOf({ primitive: { kind: "line", points: POINTS }, material: { color: "#00ff00", linewidth: 4 } }), line = lines.makeLines(strokes, strokes.data.primitive), signs = shownOf({ vector: "<svg viewBox='0 0 2 1' width='4m'><rect width='2' height='1'/></svg>" }), sign = makers.get("vector")(signs);
  assert.equal(makers.get("spline")(shownOf({}), { id: "road", at: 0.5 }), undefined);
  turn();
  for (const [name, part] of Object.entries({ path, walls, road, line, sign })) assert.ok(part.box(), name + " has its mesh");
  assert.equal(path.slots.size, 1); assert.equal(walls.slots.size, 2); assert.equal(road.slots.size, 1); assert.deepEqual(sign.box().max.map((v) => +v.toFixed(3)), [2, 1, 0]);
  assert.ok(Math.abs(road.box().max[1] - 1.04) < 1e-5);
  const before = road.held; ground.high = 2; ground.changed.push({ minX: 500, minZ: 500, maxX: 600, maxZ: 600 }); turn(); assert.equal(road.held, before, "far ground leaves it alone");
  ground.changed.push({ minX: 0, minZ: -1, maxX: 9, maxZ: 1 }); stage.before(0, 1, new Budget(1)); assert.equal(road.held, before, "the old road stays until the new one is there"); turn(); assert.ok(Math.abs(road.box().max[1] - 2.04) < 1e-5);
  street.matrix = new THREE.Matrix4().makeTranslation(3, 1, 0); road.place(street); turn(); assert.ok(Math.abs(road.box().max[1] - 1.04) < 1e-5, "a moved road is laid again");
  street.data.spline = { kind: "road", points: [[0, 0, 0], [30, 0, 0]], snapToTerrain: true }; assert.equal(road.change("spline", "points", null), true); turn(); assert.ok(road.box().max[0] > 29);
  street.data.spline = { id: "x", at: 0 }; assert.equal(road.change("spline", "", null), false);
  hall.data.room = { width: 9, depth: 5, floorMaterial: { color: "#0000ff" } }; walls.change("room", "width", 9); turn(); assert.equal(walls.box().max[0], 5);
  const kind = line.slots.get(0).dress.look.kind; strokes.data.material = { opacity: 0.5 }; line.change("material", "", null); assert.notEqual(line.slots.get(0).dress.look.kind, kind);
  assert.deepEqual(faults, []);
  for (const part of [path, walls, road, line, sign]) part.drop();
});

test("a running belt carries its speed in its mesh and a still one does not", () => {
  const still = splineShape({ kind: "conveyor", points: [[0, 0, 0], [6, 0, 0]] }), runs = splineShape({ kind: "conveyor", points: [[0, 0, 0], [6, 0, 0]], beltSpeed: 2 }), back = splineShape({ kind: "conveyor", points: [[0, 0, 0], [6, 0, 0]], beltSpeed: -2 });
  assert.equal(still.extra, undefined);
  const { belt_run: run, belt_next: next, belt_beat: beat } = runs.extra;
  sound(runs, "belt");
  let tops = 0, moved = 0;
  for (let i = 0; i < runs.positions.length / 3; i++) {
    if (run.data[i] < 0 && runs.normals[3 * i + 1] > 0.9) { tops++; assert.ok(Math.abs(run.data[i] + 2 / 2.24) < 1e-5); }
    if (run.data[i] > 0) assert.ok(runs.normals[3 * i + 1] < -0.9, "only the belly runs back");
    const step = Math.hypot(...[0, 1, 2].map((k) => next.data[3 * i + k] - runs.positions[3 * i + k]));
    if (beat.data[i]) { moved++; assert.ok(Math.abs(beat.data[i] - 4) < 1e-6 && step <= 0.5 + 1e-5 && next.data[3 * i] >= runs.positions[3 * i] - 1e-6); } else assert.equal(step, 0);
  }
  assert.ok(tops > 0); assert.equal(moved, 48); assert.ok(back.extra.belt_beat.data.some((v) => v === -4));
});
test("any shape is drawn as dots, one a vertex and part by part", () => {
  const cube = shapeOf({ kind: "cube" }), dots = shapes.dotShape({ ...cube, colours: new Float32Array(4 * cube.positions.length / 3).fill(0.5), parts: [{ first: 0, count: 6, look: 0 }, { first: 6, count: cube.indices.length - 6, look: 1 }] });
  assert.equal(dots.topology, "points"); assert.equal(dots.indices.length, (6 * cube.positions.length) / 3); assert.deepEqual(dots.parts.map((part) => part.count), [24, dots.indices.length - 24]);
  for (let s = 0; s < dots.positions.length / 12; s++) { const from = dots.extra.knot.data[8 * s]; for (let c = 0; c < 4; c++) for (let k = 0; k < 3; k++) assert.equal(dots.positions[12 * s + 3 * c + k], cube.positions[3 * from + k]); }
  assert.equal(shapes.dotShape(shapeOf({ kind: "line", points: POINTS })).positions.length, 12 * POINTS.length);
  new Mesh(dots).drop();
  const made = scriptedKind({ material: () => new THREE.PointsNodeMaterial({ size: 4 }) }, "dots.js", {}, { colours: false, surface: false, glow: false, where: "a test" });
  assert.ok((made.kind ?? made).isDots && !(made.kind ?? made).shades);
});
test("the numbers and colours a geometry script asks for are there", () => {
  const ctx = contextOf({}, "n.js", { seed: 4 }), again = contextOf({}, "n.js", { seed: 4 });
  assert.equal(ctx.noise2d(0.3, 1.7), again.noise2d(0.3, 1.7)); assert.notEqual(ctx.noise2d(0.3, 1.7), contextOf({}, "n.js", { seed: 5 }).noise2d(0.3, 1.7)); assert.ok(Math.abs(ctx.noise3d(0.3, 1.7, 2)) <= 1);
  const { colours } = buildGeometry({ geometry(c) { c.color("#ff0000", 0.25); c.tri(0, 0, 0, 1, 0, 0, 0, 1, 0); } }, "c.js");
  assert.deepEqual([...colours.slice(0, 4)], [1, 0, 0, 0.25]);
});
test("a spline's panels reach over each other and its caps wear the last strip's look", () => {
  const spec = { kind: "wall", points: [[0, 0, 0], [8, 0, 0]] };
  sound(splineShape({ ...spec, overlap: 0.2 }), "overlap");
  const ring = [[0, 0], [1, 0], [1, 1], [0, 1]], edges = ["#ff0000", "#00ff00", "#0000ff", "#ffffff"].map((color) => ({ color })), of = (points, list) => splineShape({ kind: "scripted", points: [[0, 0, 0], [4, 0, 0]] }, { script: () => ({ points, edges: list }) });
  for (const [points, list, want] of [[ring, edges, [1, 1, 1]], [[...ring].reverse(), [edges[3], edges[2], edges[1], edges[0]], [1, 0, 0]]]) { const { colours } = of(points, list), last = colours.length - 4; assert.deepEqual([...colours.slice(last, last + 3)], want); }
});
test("pieces of a collider become triangles around their centre", () => {
  const box = shapes.solidOf({ kind: "box", width: 2, height: 4, depth: 2, center: [1, 5, 0] }), { min, max } = shapeBox(box);
  assert.deepEqual([min, max], [[0, 3, -1], [2, 7, 1]]);
  const tilted = shapeBox(shapes.solidOf({ kind: "box", width: 2, height: 4, depth: 2, rotation: { yaw: 0, pitch: 0, roll: 90 } })); assert.ok(Math.abs(tilted.max[0] - 2) < 1e-5 && Math.abs(tilted.max[1] - 1) < 1e-5);
  const cloud = []; for (const x of [-1, 0, 1]) for (const y of [-1, 0, 1]) for (const z of [-1, 0, 1]) cloud.push([x, y, z]);
  const hull = shapes.solidOf([{ kind: "hull", points: cloud }]); let volume = 0;
  for (let i = 0; i < hull.indices.length; i += 3) { const [a, b, c] = cornersOf(hull, i); volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6; }
  assert.ok(Math.abs(volume - 8) < 1e-6, "hull volume " + volume);
  const field = shapes.solidOf({ kind: "heightfield", heights: [[0, 1, 0], [0, null, 0], [0, 0, 0]], cellSize: 2 }); assert.equal(field.positions.length, 27); assert.equal(field.indices.length, 0);
  assert.equal(shapes.solidOf({ kind: "heightfield", heights: [[0, 1], [2, 0]] }).indices.length, 6);
  assert.equal(shapes.solidOf(null).isEmpty, true); assert.throws(() => shapes.solidOf({ kind: "hull", points: [[0, 0, 0], [1, 0, 0], [0, 1, 0]] }), /one plane/);
});
const shapeBox = ({ positions }) => { const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity]; positions.forEach((v, i) => { min[i % 3] = Math.min(min[i % 3], v); max[i % 3] = Math.max(max[i % 3], v); }); return { min, max }; };
test("a scripted spline has its children and its own collider, and a new revision lays it again", async () => {
  const stage = await lines.install({}), made = [], gone = [], told = [], module = { profile: () => ({ points: [[0, 0], [1, 0], [1, 1], [0, 1]] }), children: (ctx) => [{ id: "lamp", feetPosition: ctx.sample(ctx.length / 2).position, light: { kind: "point" } }, { primitive: { kind: "box" } }], collider: () => ({ kind: "box", width: 1, height: 2, depth: 3 }) };
  desk.site = { scripts: { "scripts/rail.js": async () => module } }; desk.onBody = (shown) => told.push(shown.row.id);
  desk.world = { ground: () => null, scripts: { need: () => ({}) }, lotOf: () => "lot", make: (spec, lot, options) => { const row = { ...spec, options, alive: true }; made.push(row); return row; }, destroy: (id) => { gone.push(id); made.find((row) => row.id === id && row.alive).alive = false; }, fault: (fault) => { throw fault.error; } };
  const data = { spline: { kind: "scripted", script: "scripts/rail.js", points: [[0, 0, 0], [10, 0, 0]] } }, shown = { row: { num: 900, id: "rail", place: "main", data }, data, place: "main", matrix: new THREE.Matrix4(), isUp: true, dressThings() {}, settle() {} }, part = makers.get("spline")(shown, data.spline);
  const turn = async () => { for (let k = 0; k < 8; k++) { await new Promise((done) => setTimeout(done, 1)); stage.before(0.016, 1, new Budget(1000)); settleMeshes(new Budget(1000)); desk.frame++; } };
  await turn();
  assert.deepEqual(made.map((row) => [row.id, row.parent, row.options.local]), [["rail/lamp", "rail", true], ["rail/1", "rail", true]]); assert.equal(made[0].feetPosition.x ?? made[0].feetPosition[0], 5);
  const solid = part.triangles(); assert.equal(solid.indices.length, 36); assert.equal(part.triangles(), solid); assert.ok(told.includes("rail"));
  data.spline = { ...data.spline, revision: 2 }; part.change("spline", "revision", 2); await turn();
  assert.ok(part.triangles().version > solid.version, "Physics sees another shape"); assert.equal(gone.length, 0, "the same children stay");
  module.children = () => []; module.collider = () => null; data.spline = { ...data.spline, revision: 3 }; part.change("spline", "revision", 3); await turn();
  assert.deepEqual(gone, ["rail/lamp", "rail/1"]); assert.equal(part.triangles().isEmpty, true);
  part.drop(); desk.onBody = undefined; desk.site = null;
});
test("the lanes a spline lacks are not asked for, plain points are dots, a vector keeps its order and turns into another", async () => {
  const stage = await lines.install({}), notes = []; desk.world = { ground: () => null, fault: (fault) => notes.push(fault.message) };
  const shownOf = (data) => ({ row: { num: 950, id: "v", place: "main", data }, data, place: "main", matrix: new THREE.Matrix4(), isUp: true, dressThings() {}, settle() {} }), turn = () => { for (let k = 0; k < 200; k++) { stage.before(0.016, 1, new Budget(1000)); settleMeshes(new Budget(1000)); desk.frame++; } };
  const road = makers.get("spline")(shownOf({ spline: { kind: "road", points: [[0, 0, 0], [5, 0, 0]] } }), {}), dots = lines.makeLines(shownOf({ primitive: { kind: "points", count: 4 }, material: { color: "#ff0000", size: 9 } }), { kind: "points", count: 4 });
  turn();
  assert.equal(road.dressing(1).facts.glow, Boolean(road.held.facts.glow)); assert.equal(road.dressing(1).facts.glow, false);
  assert.ok(dots.box() && dots.slots.get(0).dress.isDots && notes.some((note) => /PointsNodeMaterial/.test(note)));
  const facts = (at) => lines.svgFacts(lines.svgTree("<svg viewBox='0 0 2 2' " + at + "><rect width='2' height='2'/></svg>"));
  assert.equal(facts("sortingLayer='2' sortingOrder='-3'").order, 197); assert.equal(facts("").order, null); assert.throws(() => facts("sortingLayer='front'"), /are numbers/);
  const odd = []; lines.paintSvg(new Pen(), lines.svgTree("<svg viewBox='0 0 2 2'><rect width='2' height='2' mask='url(#m)'/></svg>"), (error) => odd.push(error.message)); assert.deepEqual(odd, ["a vector does not draw the attribute mask of <rect>"]);
  const from = lines.svgTree("<svg viewBox='0 0 2 2'><circle r='1' fill='#000000'/><g/></svg>"), to = lines.svgTree("<svg viewBox='0 0 4 2'><circle r='3' fill='#ffffff'/><rect width='1' height='1'/></svg>"), half = lines.svgBetween(from, to, 0.5);
  assert.equal(half.at.viewBox, "0 0 3 2"); assert.equal(half.kids[0].at.r, "2"); assert.match(half.kids[0].at.fill, /^rgba\((\d+),\1,\1,1\)$/); assert.deepEqual(half.kids.slice(1).map((kid) => [kid.tag, kid.at.opacity]), [["g", "0.5"], ["rect", "0.5"]]); assert.equal(lines.svgBetween(from, to, 1), to);
  road.drop(); dots.drop(); faults.length = 0;
});
test("overrides win over the material, a materialKey splits no mesh, a revision builds again, dots stand in for a shape", async () => {
  const stage = await (await import("./bodies.mjs")).install({}), module = { material: () => new THREE.PointsNodeMaterial({ size: 4 }) };
  desk.site = { scripts: { "scripts/dots.js": async () => module } }; desk.world = { ground: () => null, fault: (fault) => { throw fault.error; } };
  const shownOf = (data) => ({ row: { num: 960, id: "b", place: "main", data }, data, place: "main", matrix: new THREE.Matrix4(), isUp: true, dressThings() {}, settle() {} }), make = (data) => makers.get("primitive")(shownOf(data), data.primitive), turn = async () => { for (let k = 0; k < 12; k++) { await new Promise((done) => setTimeout(done, 1)); stage.before(0.016, 1, new Budget(1000)); desk.frame++; } };
  const kind = "torus", plain = make({ primitive: { kind }, material: { color: "#ff0000" } }), keyed = make({ primitive: { kind, materialKey: "a", overrides: { color: "#0000ff" } }, material: { color: "#ff0000" } }), later = make({ primitive: { kind, revision: 2 } }), dotted = make({ primitive: { kind }, material: { kind: "scripted", script: "scripts/dots.js" } });
  await turn();
  assert.equal(plain.held, keyed.held); assert.notEqual(plain.held, later.held);
  assert.deepEqual([keyed.pieces[0].dress.look.get(0), keyed.pieces[0].dress.look.get(2)], [0, 1]); assert.deepEqual([plain.pieces[0].dress.look.get(0), plain.pieces[0].dress.look.get(2)], [1, 0]);
  assert.ok(plain.held.mesh.dots, "the dots of the shape are made once and kept with it"); assert.equal(dotted.held, plain.held);
  for (const part of [plain, keyed, later, dotted]) part.drop();
  desk.site = null;
});
