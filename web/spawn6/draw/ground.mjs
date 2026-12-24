import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Texture } from "./gpu.mjs";
import { Mesh } from "./meshes.mjs";
import { Kind, Look, shared, looked } from "./materials.mjs";
import { Things, HIDDEN, SHADES } from "./things.mjs";
import { Painted } from "./painted.mjs";
import { maker, where } from "./rows.mjs";
import { main, WIND } from "./view.mjs";
import { more } from "./light.mjs";
import { readColour } from "./colour.mjs";
import { dressOf } from "./dress.mjs";
import { moduleOf, pictureLayers, media, runTexture, deviceNow } from "./pictures.mjs";
import { lodsOf } from "./scripted.mjs";
import { simplex2 } from "../builtin/noise.mjs";
import { hashOf, mixed } from "../world/value.mjs";
import { Field, LEVELS, STEP, REACH, BRICK, LOWEST, MOST_MATERIALS, COVER_LEVELS, tileWide, drifted, gridShape, selectTiles, readBrick, meshBrick, smoothBrick, shapesOf } from "./tiles.mjs";

const { TSL } = THREE;
const { wgslFn, wgsl, attribute, varying, positionGeometry, normalGeometry, positionLocal, positionWorld, vec2, vec3, vec4, float } = TSL;
const IDENTITY = new THREE.Matrix4().elements, PLAIN = [1, 1, 1], NO_DRIFT = { scale: 20, hue: 0, value: 0 }, DRIFT = { scale: 20, hue: 10, value: 0.12 };
const EVERYWHERE = { minX: -Infinity, minZ: -Infinity, maxX: Infinity, maxZ: Infinity };
const PRESSES = 8, MOST_COVERS = 16, TABLE = 4, COVER_ROW = 5, BLOCK_ROW = 25, MOST_BLOCKS = 128, SPOTS = 700;

const held = (its, { loose = false } = {}) => { its.minFilter = its.magFilter = loose ? THREE.NearestFilter : THREE.LinearFilter; its.wrapS = its.wrapT = THREE.RepeatWrapping; its.colorSpace = THREE.NoColorSpace; if (loose) its.type = THREE.FloatType; return its; };
const sheet = (options) => held(new THREE.DataArrayTexture(new Uint8Array(4), 1, 1, 1), options), page = () => held(new THREE.DataTexture(new Float32Array(4), 1, 1), { loose: true });
export const pictures = { tall: sheet({ loose: true }), shares: sheet(), tint: sheet(), cover: sheet(), albedo: sheet(), normals: sheet(), roughs: sheet(), table: page(), covers: page(), blocks: page(), faces: sheet() };
const seen = (name) => TSL.texture(pictures[name], vec2(0));
const hang = (name, texture) => { pictures[name].userData.gpu = texture ?? undefined; shared.gen++; };

const FIELD = wgsl(`fn field_level(p: vec2f) -> i32 { for (var k = 0; k < ${LEVELS}; k++) { let b = scene.more[k]; if (p.x >= b.x && p.y >= b.y && p.x <= b.z && p.y <= b.w) { return k; } } return -1; }
fn field_cell(k: i32) -> f32 { return 0.5 * f32(1u << u32(k)); }
fn field_mixed(tall: texture_2d_array<f32>, g: vec2f, k: i32) -> f32 {
  let f = floor(g); let i = vec2i(f); let s = g - f; let m = vec2i(255);
  let a = textureLoad(tall, i & m, k, 0).r; let b = textureLoad(tall, (i + vec2i(1, 0)) & m, k, 0).r; let c = textureLoad(tall, (i + vec2i(0, 1)) & m, k, 0).r; let d = textureLoad(tall, (i + vec2i(1, 1)) & m, k, 0).r;
  return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}
fn field_tall(tall: texture_2d_array<f32>, p: vec2f, k: i32) -> f32 { let g = p / field_cell(k); if (scene.more[7].w > 0.0) { return textureLoad(tall, vec2i(floor(g)) & vec2i(255), k, 0).r; } return field_mixed(tall, g, k); }
fn field_uv(p: vec2f, k: i32) -> vec2f { return (p / field_cell(k) + 0.5 - 0.5 * scene.more[7].w) / 256.0; }
fn field_way(tall: texture_2d_array<f32>, p: vec2f, k: i32) -> vec3f {
  if (k < 0 || scene.more[7].w > 0.0) { return vec3f(0.0, 1.0, 0.0); }
  let c = field_cell(k); let x = vec2f(c, 0.0); let z = vec2f(0.0, c);
  return normalize(vec3f(field_tall(tall, p - x, k) - field_tall(tall, p + x, k), 2.0 * c, field_tall(tall, p - z, k) - field_tall(tall, p + z, k)));
}
fn press_sum(p: vec2f) -> vec2f { var sum = vec2f(0.0); for (var k = 0; k < ${PRESSES}; k++) { let one = scene.more[8 + k]; if (one.w <= 0.0) { continue; } let to = p - one.xy; let far = length(to); sum += to / max(far, 1e-3) * one.w * (1.0 - smoothstep(one.z * 0.3, one.z, far)); } let long = length(sum); return select(sum, sum / long, long > 1.0); }
fn gust_grain(i: vec2f) -> f32 { let q = fract(i * vec2f(0.1031, 0.1137)); let r = q + dot(q, q.yx + 33.33); return fract((r.x + r.y) * r.x); }
fn gust_at(p: vec2f) -> f32 { let i = floor(p); let f = fract(p); let s = f * f * (3.0 - 2.0 * f); return mix(mix(gust_grain(i), gust_grain(i + vec2f(1.0, 0.0)), s.x), mix(gust_grain(i + vec2f(0.0, 1.0)), gust_grain(i + vec2f(1.0, 1.0)), s.x), s.y); }
fn wind_lean(feet: vec2f, force: f32, size: f32, speed: f32) -> vec2f {
  if (force <= 0.0 || camera.wind.z <= 0.0) { return vec2f(0.0); }
  let t = camera.eye.w; let along = camera.wind.xy; let gust = smoothstep(0.35, 0.8, gust_at((feet - along * t * camera.wind.z * speed) / (14.0 * max(size, 0.05))));
  let lean = min(1.0, force * camera.wind.z * 0.5) * (0.32 + 0.68 * gust); let flutter = sin(t * 3.1 * speed + feet.x * 2.3 + feet.y * 1.7) * 0.12 * lean;
  return along * lean + vec2f(-along.y, along.x) * flutter;
}
`);
const inView = wgslFn("fn way_in_view(n: vec3<f32>) -> vec3<f32> { return (camera.view * vec4f(n, 0.0)).xyz; }");
const heightNode = wgslFn("fn field_height(tall: texture_2d_array<f32>, p: vec2<f32>, other: f32) -> f32 { let k = field_level(p); if (k < 0) { return other; } let h = field_tall(tall, p, k); return select(h, other, h < -1e5); }", [FIELD]);
const normalNode = wgslFn("fn field_normal(tall: texture_2d_array<f32>, p: vec2<f32>) -> vec3<f32> { return field_way(tall, p, field_level(p)); }", [FIELD]);
const tintNode = wgslFn("fn field_tint(tint: texture_2d_array<f32>, p: vec2<f32>) -> vec3<f32> { let k = field_level(p); if (k < 0) { return vec3f(1.0); } return textureSampleLevel(tint, smooth_repeat, field_uv(p, k), k, 0.0).rgb; }", [FIELD]);
const pressNode = wgslFn("fn press_at(p: vec2<f32>) -> vec2<f32> { return press_sum(p); }", [FIELD]);
export const leanNode = wgslFn("fn lean_at(p: vec2<f32>, force: f32, size: f32, speed: f32) -> vec2<f32> { return wind_lean(p, force, size, speed) + press_sum(p) * 0.4; }", [FIELD]);
export const groundTintAt = (xz) => tintNode(seen("tint"), xz);

let asked = false;
export function terrainNodes() {
  asked = true;
  const xz = positionWorld.xz;
  return {
    heightAt: (at, orElse = 0) => heightNode(seen("tall"), vec2(at), float(orElse)), pressAt: (at) => pressNode(vec2(at)),
    ground: { color: groundTintAt(xz), normal: normalNode(seen("tall"), xz), roughness: float(1), metalness: float(0), emissive: vec3(0) },
  };
}

const PATCH = wgsl(`fn patch_spot(at: vec3f) -> vec4f {
  let own = things[thing_at].tint; let k = i32(own.w); let c = field_cell(k); let g = own.xy + round(at.xz * ${STEP}.0);
  let far = distance(g * c, scene.more[7].xz) / (${REACH}.0 * f32(1u << u32(k)));
  return vec4f(g, select(0.0, clamp((far - 0.7) / 0.25, 0.0, 1.0), k < ${LEVELS - 1}), own.w);
}`, [FIELD]);
const patchPoint = wgslFn("fn patch_point(tall: texture_2d_array<f32>, at: vec3<f32>) -> vec3<f32> { let s = patch_spot(at); let k = i32(s.w); let c = field_cell(k); let g = mix(s.xy, floor(s.xy * 0.5) * 2.0, s.z); return vec3f(g.x * c, field_mixed(tall, g, k) - at.y * c * 2.0, g.y * c); }", [PATCH]);
const patchWay = wgslFn("fn patch_way(tall: texture_2d_array<f32>, at: vec3<f32>) -> vec3<f32> { let s = patch_spot(at); let k = i32(s.w); let fine = field_way(tall, s.xy * field_cell(k), k); if (s.z <= 0.0 || field_level(floor(s.xy * 0.5) * 2.0 * field_cell(k)) < 0) { return fine; } return normalize(mix(fine, field_way(tall, floor(s.xy * 0.5) * 2.0 * field_cell(k), min(k + 1, 6)), s.z)); }", [PATCH]);

const PAINT = wgsl(`var<private> paint_done: bool; var<private> paint_colour: vec4f; var<private> paint_way: vec3f; var<private> paint_rough: f32; var<private> paint_metal: f32;
struct Coat { colour: vec3f, lift: f32, way: vec2f, rough: f32, metal: f32 }
fn coat_grain(p: vec2f) -> vec2f { let q = vec2u(vec2i(p)) * vec2u(1597334677u, 3812015801u); let n = (q.x ^ q.y) * 1597334677u; return vec2f(f32(n & 65535u), f32(n >> 16u)) / 65535.0; }
fn coat_pick(sheets: texture_2d_array<f32>, uv: vec2f, dx: vec2f, dy: vec2f, layer: i32, flags: u32) -> vec4f {
  if ((flags & 4u) != 0u) { let size = vec2f(textureDimensions(sheets)); return textureSampleGrad(sheets, smooth_repeat, (floor(uv * size) + 0.5) / size, layer, dx, dy); }
  if ((flags & 2u) == 0u) { return textureSampleGrad(sheets, smooth_repeat, uv, layer, dx, dy); }
  let k = gust_at(uv * 0.37) * 8.0; let i = floor(k); let f = smoothstep(0.2, 0.8, fract(k));
  return mix(textureSampleGrad(sheets, smooth_repeat, uv + coat_grain(vec2f(i, 3.0)), layer, dx, dy), textureSampleGrad(sheets, smooth_repeat, uv + coat_grain(vec2f(i + 1.0, 3.0)), layer, dx, dy), f);
}
fn coat_of(m: i32, uv: vec2f, dx: vec2f, dy: vec2f, table: texture_2d<f32>, albedo: texture_2d_array<f32>, normals: texture_2d_array<f32>, roughs: texture_2d_array<f32>) -> Coat {
  let a = textureLoad(table, vec2i(0, m), 0); let b = textureLoad(table, vec2i(1, m), 0); let d = textureLoad(table, vec2i(3, m), 0); let flags = u32(d.w); let layer = i32(a.w);
  var out: Coat; out.colour = a.rgb; out.lift = 0.5; out.way = vec2f(0.0); out.rough = b.y; out.metal = b.z;
  let at = uv / b.x; let tx = dx / b.x; let ty = dy / b.x;
  if (layer >= 0) {
    let got = coat_pick(albedo, at, tx, ty, layer, flags).rgb; out.colour *= got; out.lift = dot(got, vec3f(0.3, 0.6, 0.1));
    if ((flags & 1u) != 0u) {
      let e = 1.0 / 512.0; let x = dot(coat_pick(albedo, at + vec2f(e, 0.0), tx, ty, layer, flags).rgb, vec3f(0.3, 0.6, 0.1)); let y = dot(coat_pick(albedo, at + vec2f(0.0, e), tx, ty, layer, flags).rgb, vec3f(0.3, 0.6, 0.1));
      out.way = vec2f(out.lift - x, out.lift - y) * 3.0 * b.w; out.rough = clamp(b.y * (1.12 - 0.35 * out.lift), 0.05, 1.0);
    }
  }
  if (d.x >= 0.0) { let n = coat_pick(normals, at, tx, ty, i32(d.x), flags).xy * 2.0 - 1.0; out.way = n * b.w; }
  if (d.y >= 0.0) { out.rough = mix(1.0, coat_pick(roughs, at, tx, ty, i32(d.y), flags).g, d.z) * b.y; }
  return out;
}
fn paint_ground(p: vec3f, up: vec3f, dx: vec3f, dy: vec3f, shares: texture_2d_array<f32>, tint: texture_2d_array<f32>, table: texture_2d<f32>, albedo: texture_2d_array<f32>, normals: texture_2d_array<f32>, roughs: texture_2d_array<f32>) {
  if (paint_done) { return; }
  paint_done = true;
  let k = max(field_level(p.xz), 0); let uv = field_uv(p.xz, k); let many = i32(textureDimensions(table).y); let groups = (many + 3) / 4; let n = normalize(up);
  var best = vec3i(-1); var most = vec3f(0.0);
  for (var g = 0; g < groups; g++) {
    let w = textureSampleLevel(shares, smooth_repeat, uv, k * groups + g, 0.0);
    for (var c = 0; c < 4; c++) { let v = w[c]; let m = g * 4 + c; if (v > most.x) { best = vec3i(m, best.xy); most = vec3f(v, most.xy); } else if (v > most.y) { best = vec3i(best.x, m, best.y); most = vec3f(most.x, v, most.y); } else if (v > most.z) { best.z = m; most.z = v; } }
  }
  let steep = 1.0 - smoothstep(0.7, 0.82, n.y); let isX = abs(n.x) > abs(n.z);
  let side = select(p.xy, p.zy, isX); let sx = select(dx.xy, dx.zy, isX); let sy = select(dy.xy, dy.zy, isX); let along = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), isX);
  var sum = 0.0; var colour = vec3f(0.0); var way = vec3f(0.0); var rough = 0.0; var metal = 0.0; var mean = vec3f(0.0); var whole = 0.0;
  for (var i = 0; i < 3; i++) {
    let m = best[i]; let share = most[i]; if (m < 0 || share < 0.004 || m >= many) { continue; }
    var got: Coat; got.colour = vec3f(0.0);
    var tilt = vec3f(0.0);
    if (steep < 0.99) { got = coat_of(m, vec2f(p.x, -p.z), vec2f(dx.x, -dx.z), vec2f(dy.x, -dy.z), table, albedo, normals, roughs); tilt = vec3f(got.way.x, 0.0, -got.way.y); }
    if (steep > 0.01) { let wall = coat_of(m, side, sx, sy, table, albedo, normals, roughs); let lean = along * wall.way.x + vec3f(0.0, wall.way.y, 0.0); if (steep >= 0.99) { got = wall; tilt = lean; } else { got.colour = mix(got.colour, wall.colour, steep); got.lift = mix(got.lift, wall.lift, steep); got.rough = mix(got.rough, wall.rough, steep); tilt = mix(tilt, lean, steep); } }
    let w = share * pow(0.25 + got.lift, 2.0 * (1.0 - abs(2.0 * share - 1.0)) + 0.001);
    sum += w; colour += got.colour * w; way += tilt * w; rough += got.rough * w; metal += got.metal * w; mean += textureLoad(table, vec2i(2, m), 0).rgb * share; whole += share;
  }
  let near = textureSampleLevel(tint, smooth_repeat, uv, k, 0.0); let inverse = 1.0 / max(sum, 1e-4);
  let drift = clamp(near.rgb / max(mean / max(whole, 1e-4), vec3f(0.004)), vec3f(0.4), vec3f(2.5));
  paint_colour = select(vec4f(near.rgb, near.a), vec4f(colour * inverse * drift, near.a), sum > 0.0); paint_way = normalize(n + way * inverse); paint_rough = select(1.0, rough * inverse, sum > 0.0); paint_metal = metal * inverse;
}
`, [FIELD]);
const PAINT_ARGS = "p: vec3<f32>, up: vec3<f32>, shares: texture_2d_array<f32>, tint: texture_2d_array<f32>, table: texture_2d<f32>, albedo: texture_2d_array<f32>, normals: texture_2d_array<f32>, roughs: texture_2d_array<f32>";
const painter = (name, type, words) => wgslFn("fn " + name + "(" + PAINT_ARGS + ") -> " + type + " { let dx = dpdx(p); let dy = dpdy(p); paint_ground(p, up, dx, dy, shares, tint, table, albedo, normals, roughs); return " + words + "; }", [PAINT]);
const paintColour = painter("paint_colour_", "vec4<f32>", "paint_colour"), paintWay = painter("paint_way_", "vec3<f32>", "paint_way"), paintRough = painter("paint_rough_", "f32", "paint_rough"), paintMetal = painter("paint_metal_", "f32", "paint_metal");

const patchNodes = () => { const at = positionGeometry, up = varying(patchWay(seen("tall"), at)), args = [positionWorld, up, seen("shares"), seen("tint"), seen("table"), seen("albedo"), seen("normals"), seen("roughs")]; return { point: patchPoint(seen("tall"), at), up, colour: paintColour(...args), way: paintWay(...args), rough: paintRough(...args), metal: paintMetal(...args) }; };
const groundKinds = new Map();
export function groundKind(hasHoles = false) {
  let kind = groundKinds.get(hasHoles);
  if (kind) return kind;
  const m = new Painted(), its = patchNodes();
  m.positionNode = its.point; m.colorNode = its.colour.rgb; m.normalNode = inView(its.way); m.roughnessNode = its.rough; m.metalnessNode = its.metal;
  if (hasHoles) { m.opacityNode = its.colour.a; m.alphaTest = 0.5; m.cuts = true; }
  groundKinds.set(hasHoles, (kind = new Kind("ground", { material: m, where: "terrain" })));
  return kind;
}
export function onGround(kind) {
  const m = kind.material;
  if (m.isOnGround) return;
  m.isOnGround = true;
  const its = patchNodes(), setup = m.setup;
  m.positionNode = its.point; m.normalNode ??= inView(its.way); m.sways = false;
  m.setup = function (builder) { builder.setHashNode(positionWorld.xz, "uv"); builder.setHashNode(its.colour, "color"); return setup.call(this, builder); };
}
export const scriptedGround = () => { const its = patchNodes(); return { ...terrainNodes(), ground: { color: its.colour.rgb, normal: its.way, roughness: its.rough, metalness: its.metal, emissive: vec3(0) } }; };

const TUFT = wgsl(`var<private> tuft_done: bool; var<private> tuft_point: vec3f; var<private> tuft_feet: vec3f; var<private> tuft_way: vec3f; var<private> tuft_tint: vec3f; var<private> tuft_random: f32; var<private> tuft_far: f32; var<private> tuft_high: f32; var<private> tuft_wind: vec2f; var<private> tuft_coat: vec4f;
fn tuft_hash(a: i32, b: i32, c: i32, d: i32) -> vec4f { var v = vec4u(bitcast<u32>(a), bitcast<u32>(b), bitcast<u32>(c), bitcast<u32>(d)) * 1664525u + 1013904223u; v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z; v ^= v >> vec4u(16u); v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z; return vec4f(v >> vec4u(8u)) / 16777216.0; }
fn tuft_lay(at: vec3f, n: vec3f, tuft: vec2f, bend: f32, own: f32, tall: texture_2d_array<f32>, tint: texture_2d_array<f32>, cover: texture_2d_array<f32>, table: texture_2d<f32>) {
  if (tuft_done) { return; }
  tuft_done = true;
  let row = i32(things[thing_at].facts.z); let cell = vec2i(things[thing_at].tint.xy);
  let a = textureLoad(table, vec2i(0, row), 0); let b = textureLoad(table, vec2i(1, row), 0); let c = textureLoad(table, vec2i(2, row), 0); let d = textureLoad(table, vec2i(3, row), 0); let e = textureLoad(table, vec2i(4, row), 0);
  let index = i32(tuft.x); let flags = u32(c.w); let seed = i32(e.y);
  let shift = tuft_hash(cell.x, cell.y, -1, seed); let r = tuft_hash(cell.x, cell.y, index, seed); let r2 = tuft_hash(cell.x, cell.y, index, seed + 7919);
  let spot = fract(vec2f(0.7548776662, 0.5698402910) * (tuft.x + 1.0) + shift.xy + (r.xy - 0.5) * e.z);
  let feet = (vec2f(cell) + spot) * a.y; let k = field_level(feet);
  tuft_feet = vec3f(feet.x, 0.0, feet.y); tuft_point = tuft_feet; tuft_way = vec3f(0.0, 1.0, 0.0); tuft_random = r.z; tuft_high = clamp(at.y / max(e.x, 1e-3), 0.0, 1.0); tuft_tint = vec3f(1.0); tuft_coat = vec4f(1.0);
  if (k < 0 || k >= ${COVER_LEVELS}) { return; }
  let high = field_tall(tall, feet, k); if (high < -1e5) { return; }
  tuft_feet.y = high; tuft_point = tuft_feet;
  let uv = field_uv(feet, k); let channel = i32(a.x); let sheets = i32(textureNumLayers(cover)) / ${COVER_LEVELS};
  let share = textureSampleLevel(cover, smooth_repeat, uv, k * sheets + channel / 4, 0.0)[channel % 4];
  if (share <= r.w) { return; }
  let eye = distance(tuft_feet, scene.more[7].xyz); let away = eye * camera.ahead.w; let near = a.z / max(away, 1e-3); let keep = min(1.0, near * near);
  var size = clamp((keep * 1.15 - tuft.y) / (0.15 * keep), 0.0, 1.0) * (1.0 - smoothstep(max(a.w - b.w, 0.0), a.w, eye));
  if (d.z > 0.0) { size *= smoothstep(d.z * 0.8, d.z, away); }
  if (d.w > 0.0) { size *= 1.0 - smoothstep(d.w * 0.8, d.w, away); }
  if (size <= 0.0) { return; }
  let lean_far = min(1.0, e.w * near * near); tuft_far = 1.0 - lean_far;
  let up = field_way(tall, feet, k); let big = mix(b.x, b.y, r2.x) * size; let wide = min(2.6, 1.0 / sqrt(max(lean_far, 1e-3)));
  var q = at * big; var w = n;
  if (own < 0.5) { q.x *= wide; q.z *= wide; }
  if (own < 0.5 && (flags & 1u) != 0u) { let turn = r2.y * 6.2831853; let co = cos(turn); let si = sin(turn); q = vec3f(q.x * co + q.z * si, q.y, q.z * co - q.x * si); w = vec3f(w.x * co + w.z * si, w.y, w.z * co - w.x * si); }
  if ((flags & 2u) != 0u) { let x = normalize(vec3f(up.y, -up.x, 0.0)); let z = cross(x, up); q = x * q.x + up * q.y + z * q.z; w = x * w.x + up * w.y + z * w.z; }
  tuft_wind = wind_lean(feet, c.x, c.y, c.z);
  let tip = max(e.x * big, 1e-3); let pushed = tuft_wind + press_sum(feet) * tip * 0.95; let long = length(pushed); let most = select(pushed, pushed * (tip * 0.97 / max(long, 1e-4)), long > tip * 0.97);
  q.x += most.x * bend; q.z += most.y * bend; q.y -= (tip - sqrt(max(tip * tip - dot(most, most), 0.0))) * bend;
  tuft_point = tuft_feet + q - vec3f(0.0, b.z, 0.0); tuft_way = select(up, normalize(w), (flags & 16u) != 0u);
  tuft_tint = textureSampleLevel(tint, smooth_repeat, uv, k, 0.0).rgb;
  let turn = (r2.z * 2.0 - 1.0) * d.x; tuft_coat = vec4f(vec3f(1.0 + (r2.w * 2.0 - 1.0) * d.y), turn);
}
`, [FIELD]);
const TUFT_ARGS = "at: vec3<f32>, n: vec3<f32>, tuft: vec2<f32>, bend: f32, own: f32, tall: texture_2d_array<f32>, tint: texture_2d_array<f32>, cover: texture_2d_array<f32>, table: texture_2d<f32>";
const tufted = (name, type, words) => wgslFn("fn " + name + "(" + TUFT_ARGS + ") -> " + type + " { tuft_lay(at, n, tuft, bend, own, tall, tint, cover, table); return " + words + "; }", [TUFT]);
const TUFTS = { point: tufted("tuft_point_", "vec3<f32>", "tuft_point"), position: tufted("tuft_feet_", "vec3<f32>", "tuft_feet"), way: tufted("tuft_way_", "vec3<f32>", "tuft_way"), groundTint: tufted("tuft_tint_", "vec3<f32>", "tuft_tint"), random: tufted("tuft_random_", "f32", "tuft_random"), far: tufted("tuft_far_", "f32", "tuft_far"), heightFraction: tufted("tuft_high_", "f32", "tuft_high"), wind: tufted("tuft_wind_", "vec2<f32>", "tuft_wind"), coat: tufted("tuft_coat_", "vec4<f32>", "tuft_coat"), row: wgslFn("fn tuft_flags_(table: texture_2d<f32>) -> vec2<f32> { let row = i32(things[thing_at].facts.z); return vec2f(textureLoad(table, vec2i(2, row), 0).w, textureLoad(table, vec2i(1, row), 0).w); }") };
const coated = wgslFn("fn tuft_coated(c: vec4<f32>, coat: vec4<f32>, ground: vec3<f32>, flags: vec2<f32>) -> vec4<f32> { var out = c.rgb; if ((u32(flags.x) & 4u) != 0u) { out = ground * clamp(dot(out, vec3f(0.3, 0.6, 0.1)) * 1.8, 0.35, 1.7); } let co = cos(coat.w); let si = sin(coat.w); let axis = vec3f(0.57735); out = out * co + cross(axis, out) * si + axis * dot(axis, out) * (1.0 - co); return vec4f(max(out * coat.rgb, vec3f(0.0)), c.a); }");
const tuftArgs = (at, own) => [at, normalGeometry, attribute("tuft", "vec2"), attribute("bend", "float"), float(own), seen("tall"), seen("tint"), seen("cover"), seen("covers")];
export const coverNodes = (() => { let its = null; return () => { if (its) return its; its = { id: "cover" }; for (const name of ["random", "position", "groundTint", "heightFraction", "far", "wind"]) its[name] = varying(TUFTS[name](...tuftArgs(positionGeometry, 0))); return its; }; })();
export function onCover(kind, isPlain) {
  const m = kind.material;
  if (m.isCover) return;
  m.isCover = true; m.sways = false; m.bendNode = null; m.side = THREE.DoubleSide;
  const own = m.positionNode ? 1 : 0, nodes = tuftArgs(m.positionNode ? vec3(m.positionNode) : positionGeometry, own), plainNodes = tuftArgs(positionGeometry, own);
  m.positionNode = TUFTS.point(...nodes);
  m.normalNode ??= inView(varying(TUFTS.way(...plainNodes)));
  const tint = coverNodes().groundTint;
  m.colorNode = coated(vec4(m.colorNode ?? vec3(1)), varying(TUFTS.coat(...plainNodes)), tint, isPlain ? TUFTS.row(seen("covers")) : vec2(0));
}
function dressWith(spec, facts, fix) {
  const dress = dressOf(spec, facts), take = dress.take;
  if (dress.kind) fix(dress.kind);
  dress.take = function (kind) { fix(kind); return take.call(this, kind); };
  return dress;
}
export { dressWith };

const BLOCK = wgsl(`var<private> block_done: bool; var<private> block_colour: vec4f; var<private> block_facts: vec4f; var<private> block_glow: vec3f; var<private> block_way: vec3f;
fn block_hash(p: vec2i, s: i32) -> f32 { var h = bitcast<u32>(p.x) * 374761393u + bitcast<u32>(p.y) * 668265263u + bitcast<u32>(s) * 2246822519u; h = (h ^ (h >> 13u)) * 1274126177u; return f32((h ^ (h >> 16u)) >> 8u) / 16777216.0; }
fn block_blob(p: vec2i, size: f32, s: i32) -> f32 { let q = vec2f(p) / max(size, 1.0); let i = vec2i(floor(q)); let f = fract(q); let e = f * f * (3.0 - 2.0 * f); return mix(mix(block_hash(i, s), block_hash(i + vec2i(1, 0), s), e.x), mix(block_hash(i + vec2i(0, 1), s), block_hash(i + vec2i(1, 1), s), e.x), e.y); }
fn block_walk(v: f32, up: f32, down: f32) -> f32 { return select(0.0, 1.0, v > 1.0 - up) - select(0.0, 1.0, v < down); }
fn block_tone(u: vec2f, up: f32, m: i32, blocks: texture_2d<f32>) -> f32 {
  let a = textureLoad(blocks, vec2i(3, m), 0); let b = textureLoad(blocks, vec2i(4, m), 0); let c = textureLoad(blocks, vec2i(5, m), 0); let d = textureLoad(blocks, vec2i(6, m), 0); let e = textureLoad(blocks, vec2i(7, m), 0); let f = textureLoad(blocks, vec2i(8, m), 0); let g = textureLoad(blocks, vec2i(9, m), 0); let h = textureLoad(blocks, vec2i(10, m), 0);
  let p = vec2i(floor(u / a.x)); var unit = vec2i(0); var isJoint = false;
  if (a.y == 1.0) {
    let row = i32(floor(f32(p.y) / a.z)); let slide = select(f32(row & 1) * b.x, floor(block_hash(vec2i(row, 0), 5) * a.w), b.x < 0.0); let x = f32(p.x) + slide; unit = vec2i(i32(floor(x / a.w)), row);
    isJoint = b.y >= 0.0 && (f32(p.y) - f32(row) * a.z < 1.0 || x - f32(unit.x) * a.w < 1.0);
  } else if (a.y == 2.0) {
    let q = (vec2f(p) + 0.5) / a.z; let i = vec2i(floor(q)); var first = 9.0; var second = 9.0;
    for (var k = 0; k < 9; k++) { let o = i + vec2i(k % 3 - 1, k / 3 - 1); let far = distance(q, vec2f(o) + 0.5 + (vec2f(block_hash(o, 1), block_hash(o, 2)) - 0.5) * a.w); if (far < first) { second = first; first = far; unit = o; } else if (far < second) { second = far; } }
    isJoint = b.y >= 0.0 && second - first < e.z && block_hash(unit, 8) < e.w;
  }
  if (isJoint) { return select(b.y, b.z, b.w > 0.0 && block_hash(p, 9) < b.w); }
  var tone = c.x + floor(block_hash(unit, 3) * (c.y - c.x + 0.999)) + block_walk(block_hash(p, 11), d.x, d.y);
  if (d.z + d.w > 0.0) { let long = select(vec2f(e.y, 1.0), vec2f(1.0, e.y), e.x > 0.5); tone += block_walk(block_hash(vec2i(floor(vec2f(p) / long)), 13), d.z, d.w); }
  if (f.x > 0.0) { tone += block_walk(block_blob(p, f.x, 17), f.y, f.z); }
  if (f.w > 0.0) { tone += block_walk(block_blob(p, f.w, 19), g.x, g.y); }
  if (g.w > 0.0 && block_hash(p, 23) < g.w) { return g.z; }
  tone += select(select(h.y, h.z, up < -0.5), h.x, up > 0.5);
  return clamp(tone, c.z, c.w);
}
fn block_paint(p: vec3f, up: vec3f, what: vec2f, dx: vec3f, dy: vec3f, size: f32, blocks: texture_2d<f32>, faces: texture_2d_array<f32>) {
  if (block_done) { return; }
  block_done = true;
  let n = normalize(up); var m = i32(round(what.x)); let cap = i32(textureLoad(blocks, vec2i(24, m), 0).x); if (cap > 0 && n.y > 0.5) { m = cap; }
  let a = textureLoad(blocks, vec2i(0, m), 0); let b = textureLoad(blocks, vec2i(1, m), 0); let c = textureLoad(blocks, vec2i(2, m), 0); let l = textureLoad(blocks, vec2i(11, m), 0); let flags = u32(b.w); let t = abs(n);
  var u = p.xy; var ux = dx.xy; var uy = dy.xy; if (t.y > t.x && t.y > t.z) { u = p.xz; ux = dx.xz; uy = dy.xz; } else if (t.x > t.z) { u = p.zy; ux = dx.zy; uy = dy.zy; }
  if (l.y != 0.0 || l.z != 0.0) { let run = camera.eye.w * 12.0; if (t.y > 0.5) { u -= l.yz * run; } else { u.y += length(l.yz) * run; } }
  var colour = vec4f(a.rgb, b.z);
  if ((flags & 1u) != 0u) { let tone = block_tone(u, n.y, m, blocks); colour = vec4f(textureLoad(blocks, vec2i(12 + clamp(i32(round(tone)), 0, i32(l.w) - 1), m), 0).rgb, b.z); }
  else if (a.w >= 0.0) { colour *= textureSampleGrad(faces, smooth_repeat, u / size, i32(a.w), ux / size, uy / size); }
  let h = textureLoad(blocks, vec2i(10, m), 0).w; if (h != 0.0) { let q = fract(u / size); if (min(min(q.x, 1.0 - q.x), min(q.y, 1.0 - q.y)) < l.x) { colour = vec4f(colour.rgb * (1.0 + h), colour.a); } }
  block_way = n; if ((flags & 4u) != 0u && n.y > 0.5) { let s = camera.eye.w; block_way = normalize(n + vec3f(sin(p.x * 1.7 + s * 1.3) + sin(p.z * 3.1 - s * 1.9), 0.0, cos(p.z * 1.9 + s * 1.1) + sin(p.x * 2.7 + s * 2.1)) * 0.2 * c.w); }
  block_colour = colour; block_facts = vec4f(b.x, b.y, mix(0.35, 1.0, clamp(what.y, 0.0, 1.0)), f32(flags)); block_glow = c.rgb * select(vec3f(1.0), colour.rgb, a.w >= 0.0 || (flags & 1u) != 0u);
}
`, [FIELD]);
const blocked = (name, type, words) => wgslFn("fn " + name + "(p: vec3<f32>, up: vec3<f32>, what: vec2<f32>, size: f32, blocks: texture_2d<f32>, faces: texture_2d_array<f32>) -> " + type + " { let dx = dpdx(p); let dy = dpdy(p); block_paint(p, up, what, dx, dy, size, blocks, faces); return " + words + "; }", [BLOCK]);
const BLOCKS = { colour: blocked("block_colour_", "vec4<f32>", "block_colour"), facts: blocked("block_facts_", "vec4<f32>", "block_facts"), glow: blocked("block_glow_", "vec3<f32>", "block_glow"), way: blocked("block_way_", "vec3<f32>", "block_way") };
const SOLID = 0, CUT = 1, CLEAR = 2, OWN = 3;
const blockKinds = new Map();
export function blockKind(slot) {
  let kind = blockKinds.get(slot);
  if (kind) return kind;
  const m = new Painted(), args = [positionWorld, TSL.normalWorldGeometry, attribute("what", "vec2"), looked(4, 1), seen("blocks"), seen("faces")], colour = BLOCKS.colour(...args), facts = BLOCKS.facts(...args);
  m.colorNode = colour.rgb; m.roughnessNode = facts.x; m.metalnessNode = facts.y; m.occlusionNode = facts.z; m.emissiveNode = BLOCKS.glow(...args); m.normalNode = inView(BLOCKS.way(...args));
  if (slot !== SOLID) m.opacityNode = colour.a;
  if (slot === CUT) { m.alphaTest = 0.5; m.cuts = true; m.side = THREE.DoubleSide; }
  if (slot === CLEAR) m.transparent = true;
  blockKinds.set(slot, (kind = new Kind("blocks " + slot, { material: m, phase: slot === CLEAR ? "glass" : "solid", blend: slot === CLEAR ? "normal" : "", where: "terrain" })));
  return kind;
}

const listOf = (materials) => (Array.isArray(materials) ? materials : Object.entries(materials ?? {}).map(([id, its]) => ({ ...its, id })));
const lineOf = (place, key) => "places/" + place + "/config.yaml " + key;
const averages = new Map();
async function averageOf(name) {
  const source = /\.m?js($|[?#])/.test(name) ? (await runTexture(name)).source : await createImageBitmap(await (await fetch(media(name) ?? desk.site?.fileUrl?.(name) ?? name)).blob());
  const canvas = new OffscreenCanvas(16, 16), pen = canvas.getContext("2d", { willReadFrequently: true });
  pen.imageSmoothingQuality = "high"; pen.drawImage(source, 0, 0, 16, 16);
  const { data } = pen.getImageData(0, 0, 16, 16), sum = [0, 0, 0];
  for (let i = 0; i < data.length; i += 4) for (let c = 0; c < 3; c++) { const v = data[i + c] / 255; sum[c] += v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }
  return sum.map((v) => v / 256);
}
const averageNow = (name, news, where) => { let its = averages.get(name); if (!its) { averages.set(name, (its = { value: null, fns: new Set() })); averageOf(name).then((value) => { its.value = value; for (const fn of its.fns) fn(); its.fns.clear(); }, (error) => tell(error, where)); } if (!its.value) its.fns.add(news); return its.value; };

const smooth = (t) => { const c = t <= 0 ? 0 : t >= 1 ? 1 : t; return c * c * (3 - 2 * c); };
function middlesNear({ clusters, radius, seed = 0 }, x, z, fn) {
  const wide = 64, reach = Math.ceil(radius / wide), cx = Math.floor(x / wide), cz = Math.floor(z / wide), from = typeof seed === "string" ? hashOf(seed) : seed | 0;
  for (let i = cx - reach; i <= cx + reach; i++) for (let k = cz - reach; k <= cz + reach; k++) for (let n = 0; n < clusters; n++) { const h = mixed(mixed(from, i, k), n, 0x51f); fn((i + (h & 65535) / 65536) * wide, (k + (h >>> 16) / 65536) * wide); }
}

export class GroundSource {
  constructor(ground, place, news) {
    this.ground = ground; this.place = place; this.news = news; this.list = []; this.items = []; this.isVoxel = ground.kind === "voxel"; this.first = this.isVoxel ? 0.5 : 0;
    this.reread();
  }
  reread() {
    const { ground, place } = this, { terrain } = ground.place.data, own = listOf(terrain.materials);
    this.seed = typeof terrain.seed === "string" ? hashOf(terrain.seed) : (terrain.seed ?? 0) | 0;
    if (!this.isVoxel && own.length > MOST_MATERIALS) tell(new Error("a heightmap draws " + MOST_MATERIALS + " materials, this one has " + own.length), lineOf(place, "terrain.materials"));
    this.list = this.isVoxel ? own : own.slice(0, MOST_MATERIALS);
    this.index = new Map(this.list.map((its, i) => [its.id, i]));
    this.facts = this.list.map((its) => { const name = its.albedo ?? its.texture, tint = readColour(its.tint ?? its.color ?? null), mean = name ? averageNow(name, this.news, lineOf(place, "terrain.materials." + its.id)) ?? [0.5, 0.5, 0.5] : PLAIN; return { colour: [0, 1, 2].map((c) => tint[c] * mean[c]), drift: { ...(its.macro ? DRIFT : this.isVoxel ? NO_DRIFT : DRIFT), ...its.macro } }; });
    const { decorations } = terrain, layers = decorations?.layers ?? {}, bindings = decorations?.bindings ?? {}, settings = decorations?.settings ?? {};
    this.settings = settings; this.items = [];
    if (decorations && settings.enabled !== false) for (const name in layers) {
      const layer = layers[name];
      if (!layer) continue;
      const bound = new Set(Object.keys(bindings).filter((id) => bindings[id]?.includes(name))), items = layer.items ?? [], whole = items.reduce((sum, its) => sum + (its.weight ?? 1), 0);
      if (!bound.size && !layer.paint) continue;
      items.forEach((item, k) => { if (this.items.length >= MOST_COVERS) { tell(new Error("a place draws " + MOST_COVERS + " kinds of ground cover, '" + name + "' is past them"), lineOf(place, "terrain.decorations")); return; } this.items.push({ name, layer, item, bound, key: name + "." + k, density: ((layer.density ?? 1) * (item.weight ?? 1)) / whole }); });
    }
    const marks = Object.values(terrain.marks ?? {});
    this.hasHoles = marks.some((mark) => mark?.kind === "hole");
    this.isEven = !this.isVoxel && !ground.ready().module?.materialAt && !ground.place.data.fields && !marks.some((mark) => mark && (mark.material || mark.edgeMaterial || mark.bedMaterial || mark.floorMaterial));
    if (terrain.kind === "heightmap" && ground.ready().module?.paintOffsetAt) tell(new Error("paintOffsetAt is not read: the pictures of the ground lie by world metres"), terrain.generator);
  }
  get materials() { return this.isVoxel ? 1 : Math.max(1, this.list.length); }
  get covers() { return this.items.length; }
  get sign() { return [this.ground.kind, this.isVoxel ? 0 : this.materials, JSON.stringify(this.items.map((its) => [its.item, its.density, its.layer.material, its.name])), JSON.stringify(this.settings), JSON.stringify(this.ground.place.data.terrain.material ?? null), this.hasHoles, this.ground.place.data.terrain.meshing?.style, this.ground.place.data.terrain.cellSize].join("|"); }

  read(x, z, now, hasCovers) {
    const { ground, list, items } = this;
    now.shares.fill(0); now.covers.fill(0); now.hole = false;
    let h = ground.heightAt(x, z), most = -1;
    if (h === null) { now.hole = true; h = this.isVoxel ? LOWEST : ground.shaped(x, z); }
    now.height = h;
    now.tint[0] = now.tint[1] = now.tint[2] = 0;
    if (this.isVoxel) { most = this.index.get(ground.dominantAt(x, z)) ?? -1; now.shares[0] = 1; } else if (list.length) {
      let sum = 0;
      if (this.isEven) { now.shares[0] = 1; sum = 1; } else {
        const weights = now.hole ? null : ground.materialAt(x, z);
        for (const id in weights) { const w = weights[id], m = this.index.get(id); if (m === undefined) { if (w > 0) tell(new Error("the ground asks for the material '" + id + "', which terrain.materials does not have"), lineOf(this.place, "terrain.materials")); continue; } if (w > 0) { now.shares[m] = w; sum += w; } }
      }
      let a = -1, b = -1, c = -1;
      for (let m = 0; m < list.length; m++) { const w = now.shares[m]; if (w <= 0) continue; if (a < 0 || w > now.shares[a]) { c = b; b = a; a = m; } else if (b < 0 || w > now.shares[b]) { c = b; b = m; } else if (c < 0 || w > now.shares[c]) c = m; }
      sum = (a < 0 ? 0 : now.shares[a]) + (b < 0 ? 0 : now.shares[b]) + (c < 0 ? 0 : now.shares[c]);
      if (sum <= 0) { now.shares[0] = 1; sum = 1; a = 0; }
      for (let m = 0; m < list.length; m++) now.shares[m] = m === a || m === b || m === c ? now.shares[m] / sum : 0;
      most = a;
    }
    const { spare } = this;
    if (this.isVoxel) { if (most >= 0) { const { colour } = this.facts[most]; for (let c = 0; c < 3; c++) now.tint[c] = colour[c]; } }
    else if (!list.length) now.tint[0] = now.tint[1] = now.tint[2] = 0.5;
    else for (let m = 0; m < list.length; m++) { const w = now.shares[m]; if (w <= 0) continue; const { colour, drift } = this.facts[m]; drifted(colour, x, z, drift, this.seed, spare); for (let c = 0; c < 3; c++) now.tint[c] += spare[c] * w; }
    if (!hasCovers || now.hole || !items.length) return;
    const id = most < 0 ? null : list[most].id;
    let last = null, share = 0, cleared = null, water;
    for (let k = 0; k < items.length; k++) {
      const { layer, bound, item } = items[k];
      if (layer !== last) { last = layer; cleared ??= !this.isVoxel && ground.clearsScatter(x, z); share = this.shareOf(layer, bound.has(id) && !cleared, x, z, h); }
      let own = share;
      if (own > 0 && (item.avoidWater || item.maxWaterDepth !== undefined)) { water ??= ground.waterAt(x, z) ?? -Infinity; if (water - h > (item.maxWaterDepth ?? 0)) own = 0; }
      now.covers[k] = own;
    }
  }
  shareOf(layer, isBound, x, z, h) {
    const { constraints, noise, cluster, paint } = layer, painted = paint ? Math.min(1, Math.max(0, this.ground.read(paint, x, z))) : 0;
    let share = layer.paintedOnly ? 0 : isBound ? 1 : 0;
    if (share > 0 && noise) { const at = noise.threshold ?? 0.5, n = simplex2({ x, z, frequency: 1 / (noise.scale ?? 10), seed: (noise.seed ?? 0) + this.seed }) * 0.5 + 0.5; share *= smooth((n - at + 0.08) / 0.16); }
    if (share > 0 && cluster) { let best = 0; const soft = Math.max(0.01, cluster.falloff ?? 0.5); middlesNear(cluster, x, z, (cx, cz) => { const d = Math.hypot(x - cx, z - cz) / cluster.radius; best = Math.max(best, 1 - smooth((d - 1 + soft) / soft)); }); share *= best; }
    share = Math.max(share, painted);
    if (share > 0 && constraints?.heightRange && (h < constraints.heightRange[0] || h > constraints.heightRange[1])) return 0;
    if (share > 0 && constraints?.slopeRange) { const up = this.ground.normalAt(x, z, this.way)?.y ?? 1, [low, high] = constraints.slopeRange, slope = high <= 1 ? 1 - up : (Math.acos(Math.min(1, up)) * 180) / Math.PI; if (slope < low || slope > high) return 0; }
    return share;
  }
  way = { x: 0, y: 1, z: 0 };
  spare = [0, 0, 0];
}

export const keepAt = (near, away) => Math.min(1, (near / Math.max(away, 1e-3)) ** 2);
export const PREFIXES = [1, 0.42, 0.17, 0.07, 0.03, 0.012];
export function tuftShape(shapes, many, near) {
  const wide = shapes.map((shape) => shape.positions.length / 3), tall = Math.max(1e-3, ...shapes.map((shape) => { let top = 0; for (let i = 1; i < shape.positions.length; i += 3) top = Math.max(top, shape.positions[i]); return top; }));
  const levels = [];
  PREFIXES.forEach((share, l) => {
    const count = l === 0 ? many : Math.max(1, Math.ceil(many * share)), next = PREFIXES[l + 1];
    if (l > 0 && count === levels.at(-1).tufts) return;
    let vertices = 0, corners = 0;
    for (let t = 0; t < count; t++) { const shape = shapes[t % shapes.length]; vertices += wide[t % shapes.length]; corners += shape.indices ? shape.indices.length : wide[t % shapes.length]; }
    const has = (name) => shapes.some((shape) => shape[name]), out = { positions: new Float32Array(3 * vertices), normals: new Float32Array(3 * vertices), uvs: has("uvs") ? new Float32Array(2 * vertices) : undefined, colours: has("colours") ? new Float32Array(4 * vertices).fill(1) : undefined, surface: has("surface") ? new Float32Array(4 * vertices) : undefined, glow: has("glow") ? new Float32Array(3 * vertices) : undefined, extra: { tuft: { data: new Float32Array(2 * vertices), size: 2 }, bend: { data: new Float32Array(vertices), size: 1 } }, indices: new Uint32Array(corners), tufts: count, to: next === undefined ? Infinity : near / Math.sqrt(next / 1.15) };
    let v = 0, n = 0;
    for (let t = 0; t < count; t++) {
      const shape = shapes[t % shapes.length], here = wide[t % shapes.length], across = shape.colours ? shape.colours.length / here : 0;
      out.positions.set(shape.positions, 3 * v); if (shape.normals) out.normals.set(shape.normals, 3 * v); else for (let i = 0; i < here; i++) out.normals[3 * (v + i) + 1] = 1;
      if (shape.uvs) out.uvs.set(shape.uvs, 2 * v); if (shape.surface) out.surface.set(shape.surface, 4 * v); else if (out.surface) for (let i = 0; i < here; i++) { out.surface[4 * (v + i)] = 1; out.surface[4 * (v + i) + 2] = 1; } if (shape.glow) out.glow.set(shape.glow, 3 * v);
      for (let i = 0; i < here; i++) {
        for (let c = 0; c < across; c++) out.colours[4 * (v + i) + c] = shape.colours[across * i + c];
        out.extra.tuft.data[2 * (v + i)] = t; out.extra.tuft.data[2 * (v + i) + 1] = (t + 0.5) / many;
        out.extra.bend.data[v + i] = shape.surface && shape.sways !== false ? shape.surface[4 * i + 3] : Math.max(0, shape.positions[3 * i + 1] / tall) ** 1.5;
      }
      if (shape.indices) for (let i = 0; i < shape.indices.length; i++) out.indices[n + i] = shape.indices[i] + v; else for (let i = 0; i < here; i++) out.indices[n + i] = v + i;
      n += shape.indices ? shape.indices.length : here; v += here;
    }
    levels.push(out);
  });
  levels.at(-1).to = Infinity;
  levels[0].tall = tall;
  return levels;
}
export function cardShape({ uvRect, anchor = [0.5, 0], width = [1, 1], height = [1, 1] }, random) {
  const pick = (range, r) => (Array.isArray(range) ? range[0] + (range[1] - range[0]) * r : range), r = random(), high = pick(height, r), wide = pick(width, Array.isArray(width) ? r : 0), { x = 0, y = 0, width: w = 1, height: h = 1 } = uvRect ?? {}, x0 = -anchor[0] * wide, y0 = -anchor[1] * high, positions = [], uvs = [], indices = [];
  for (let side = 0; side < 2; side++) { for (const [s, t] of [[0, 0], [1, 0], [1, 1], [0, 1]]) { const at = x0 + s * wide; positions.push(side ? 0 : at, y0 + t * high, side ? at : 0); uvs.push(x + s * w, 1 - y - h + t * h); } const n = 4 * side; indices.push(n, n + 1, n + 2, n, n + 2, n + 3); }
  return { positions: new Float32Array(positions), uvs: new Float32Array(uvs), indices: new Uint32Array(indices) };
}

const SHARE = { low: 0.35, medium: 0.65, high: 1, ultra: 1.4 };
const table = { covers: null, data: new Float32Array(64 * COVER_ROW * 4) };
class Cover {
  constructor(site, its, k) {
    this.site = site; this.its = its; this.k = k; this.rings = []; this.dress = null; this.isOver = false;
    const { item } = its, at = lineOf(site.place, "terrain.decorations.layers." + its.name);
    this.at = at;
    if (item.kind === "sprite") { let s = 1; this.make([...Array(8)].map(() => cardShape(item, () => (s = (s * 16807) % 2147483647) / 2147483647))); return; }
    if (item.kind !== "scripted") { tell(new Error("no ground cover of kind '" + item.kind + "'"), at); return; }
    const from = moduleOf(item.script);
    from.ready.catch((error) => tell(error, item.script));
    const many = item.seed === undefined ? 6 : 1, shapes = [], coarse = [];
    this.owed = () => {
      if (!from.module) return false;
      const levels = lodsOf(from.module, item.script, { params: item.params ?? {}, seed: item.seed ?? shapes.length + 1, quality: desk.quality, device: deviceNow() });
      if (levels === null) return false;
      shapes.push(levels[0]); coarse.push(levels.at(-1));
      if (shapes.length < many) return false;
      this.coarse = coarse; this.make(shapes);
      return true;
    };
  }
  make(shapes) {
    const { its, site, k } = this, { item, layer, density } = its, { settings } = site.source, share = SHARE[desk.quality] ?? 1, triangles = shapes[0].indices ? shapes[0].indices.length / 3 : shapes[0].positions.length / 9;
    shapes = shapes.filter((shape) => shape.positions.length);
    if (!shapes.length) return;
    const tall = Math.max(...shapes.map((shape) => shape.positions.reduce((top, v, i) => (i % 3 === 1 ? Math.max(top, v) : top), 0.01))), most = Array.isArray(item.scale) ? Math.max(...item.scale) : item.scale ?? 1;
    const reach = Math.min(item.maxDistance ?? settings.maxDistance ?? 200, settings.maxDistance ?? 200, Math.max(12, tall * most * 460), tileWide(COVER_LEVELS - 1) * 6) * (desk.quality === "low" ? 0.6 : desk.quality === "medium" ? 0.8 : 1);
    const near = Math.min(reach, Math.max(8, Math.sqrt((320000 * share) / (Math.max(density, 1e-4) * triangles * Math.PI)))), isOwn = shapes[0].isShaped === true;
    const spec = layer.material ?? (item.kind === "sprite" ? { texture: item.texture, alphaTest: item.alphaTest ?? 0.5, side: "double" } : { color: item.color ?? "#ffffff", side: "double" });
    this.dress = dressWith(spec, { where: this.at, scatter: coverNodes(), shows: "cover", colours: Boolean(shapes[0].colours), surface: Boolean(shapes[0].surface), glow: Boolean(shapes[0].glow), sways: false, ...(item.kind === "sprite" && layer.material ? { picture: "clamp", pictureName: item.texture } : {}) }, (kind) => onCover(kind, !layer.material));
    let size = density >= 16 ? 4 : density >= 2 ? 8 : 16, start = 0, base = density, from = near, using = shapes;
    const vertices = shapes[0].positions.length / 3;
    while (size > 2 && size * size * base * vertices > 90000) size /= 2;
    for (let ring = 0; ring < 3 && start < reach; ring++) {
      const many = Math.max(1, Math.round(size * size * base)), end = ring === 2 || from * 4 >= reach ? 0 : from * 4, far = end ? Math.min(reach, end) : reach, row = 3 * k + ring;
      const mesh = new Mesh(tuftShape(using, many, from));
      this.write(row, { size, near: from, reach, start, end, many, tall, isOwn, far: density / base });
      this.rings.push(new Ring(this, { row, size, start: start * 0.8, far, mesh, high: tall * most * 1.5 }));
      if (!end) break;
      start = end; size *= 4; base /= 16; from *= 4; using = this.coarse ?? shapes;
    }
    site.isStirred = true;
  }
  write(row, { size, near, reach, start, end, many, tall, isOwn, far }) {
    const { item } = this.its, { settings } = this.site.source, wind = item.wind ?? {}, scale = Array.isArray(item.scale) ? item.scale : [item.scale ?? 1, item.scale ?? 1], jitter = item.colorJitter ?? {}, seed = hashOf(this.its.key) % 100000;
    const flags = (item.randomRotation !== false ? 1 : 0) | (item.up === "local" ? 2 : 0) | (item.useTerrainColor ? 4 : 0) | (isOwn ? 16 : 0);
    table.data.set([this.k, size, near, reach, scale[0], scale[1], item.sink ?? 0, Math.min(reach, settings.fadeDistance ?? reach * 0.2), wind.force ?? 0, wind.scale ?? 1, wind.speed ?? 1, flags, ((jitter.hue ?? 0) * Math.PI) / 180, jitter.value ?? 0, start, end, tall, seed, Math.min(1, 1.2 / Math.sqrt(many)), 1 / far], row * COVER_ROW * 4);
    table.isNews = true;
  }
  settle() { if (!this.owed) return; try { if (this.owed()) this.owed = null; } catch (error) { this.owed = null; tell(error, this.its.item.script); } }
  update(isAll) { for (const ring of this.rings) ring.update(isAll); }
  drop() { this.isOver = true; for (const ring of this.rings) ring.drop(); this.rings.length = 0; this.dress?.drop(); }
}
class Ring {
  constructor(cover, { row, size, start, far, mesh, high }) {
    Object.assign(this, { cover, size, start, far, mesh, high, half: Math.ceil(far / size) + 1, cx: NaN, cz: NaN, detail: 0 });
    this.side = 2 * this.half + 1; this.cells = new Int32Array(2 * this.side * this.side).fill(0x7fffffff); this.things = new Things(this.side * this.side);
    this.level = 0;
    while (this.level < COVER_LEVELS - 1 && (tileWide(this.level) < size || tileWide(this.level) * 6 < far)) this.level++;
    for (let n = 0; n < this.side * this.side; n++) { this.things.matrix(n, IDENTITY); this.things.fact(n, 2, row); this.things.block(n, n, 1); this.things.span(n, 1e9, 1e9); }
    cover.dress.wear(this.things, mesh, { place: cover.site.place });
    this.things.flag(SHADES, false);
  }
  update(isAll) {
    const { size, side, half, things, cells } = this, { eye } = main, cx = Math.floor(eye[0] / size), cz = Math.floor(eye[2] / size);
    if (!isAll && cx === this.cx && cz === this.cz && this.detail === main.detail) return;
    const { field } = this.cover.site, wide = tileWide(this.level), isWide = this.detail !== main.detail;
    this.cx = cx; this.cz = cz; this.detail = main.detail;
    for (let z = cz - half; z <= cz + half; z++) for (let x = cx - half; x <= cx + half; x++) {
      const n = (((z % side) + side) % side) * side + (((x % side) + side) % side);
      if (!isAll && !isWide && cells[2 * n] === x && cells[2 * n + 1] === z) continue;
      if (cells[2 * n] !== x || cells[2 * n + 1] !== z) { cells[2 * n] = x; cells[2 * n + 1] = z; things.tint(n, x, z, 0, 1); }
      const ix = Math.floor(((x + 0.5) * size) / wide), iz = Math.floor(((z + 0.5) * size) / wide);
      if (!field.grows(this.level, ix, iz, this.cover.k) || !field.reaches(this.level, ix, iz, heights)) { things.span(n, 1e9, 1e9); continue; }
      const low = heights[0] - 1, high = heights[1] + this.high;
      things.ball(n, (x + 0.5) * size, (low + high) / 2, (z + 0.5) * size, Math.hypot(size * 0.75, (high - low) / 2));
      things.span(n, this.start / main.detail, this.far / (this.far < this.cover.site.reachOf(this) ? main.detail : 1));
    }
    things.stir();
  }
  drop() { this.things.drop(); this.mesh.drop(); }
}
const heights = [0, 0];

class Patches {
  constructor(site) { this.site = site; this.mesh = new Mesh(gridShape()); this.things = new Things(SPOTS); this.free = []; this.seats = new Map(); this.list = []; this.x = NaN; this.z = NaN; this.version = -1; for (let n = SPOTS - 1; n >= 0; n--) { this.things.matrix(n, IDENTITY); this.things.block(n, n, 1); this.things.span(n, 1e9, 1e9); this.free.push(n); } this.wear(); }
  wear() {
    const { site } = this, spec = site.ground.place.data.terrain.material, sign = JSON.stringify(spec ?? null) + site.source.hasHoles;
    if (sign === this.sign) return;
    this.sign = sign;
    this.dress?.drop(); this.dress = null;
    this.look ??= new Look(groundKind(site.source.hasHoles));
    if (this.look.kind !== groundKind(site.source.hasHoles)) { const old = this.look; this.look = new Look(groundKind(site.source.hasHoles)); this.things.wear(this.mesh, this.look, { place: site.place }); old.drop(); }
    this.things.wear(this.mesh, this.look, { place: site.place });
    if (!spec) return;
    if (spec.kind !== "scripted") { tell(new Error("terrain.material is a scripted material, not '" + spec.kind + "'"), lineOf(site.place, "terrain.material")); return; }
    moduleOf(spec.script).ready.then(() => { if (this.isOver || this.sign !== sign) return; this.dress = dressWith(spec, { where: spec.script, colours: true, shows: "ground", scatter: { id: "ground" }, terrain: scriptedGround() }, onGround); if (this.dress.look) this.dress.wear(this.things, this.mesh, { place: site.place }); }, (error) => tell(error, spec.script));
  }
  update() {
    const { field } = this.site, { eye } = main;
    if (this.version === field.version && Math.hypot(eye[0] - this.x, eye[2] - this.z) < 1) return;
    this.version = field.version; this.x = eye[0]; this.z = eye[2];
    const top = field.many - 1, far = Math.min(main.far, REACH * 1.35 * 2 ** top), { list, seats, things, free } = this;
    selectTiles({ top, x: eye[0], z: eye[2], far, usable: (level, ix, iz) => field.usable(level, ix, iz) }, list);
    const now = new Set();
    for (let i = 0; i < list.length; i += 3) now.add(list[i] + "," + list[i + 1] + "," + list[i + 2]);
    for (const [key, seat] of seats) if (!now.has(key)) { things.span(seat, 1e9, 1e9); free.push(seat); seats.delete(key); }
    for (let i = 0; i < list.length; i += 3) {
      const level = list[i], ix = list[i + 1], iz = list[i + 2], key = level + "," + ix + "," + iz, wide = tileWide(level);
      let seat = seats.get(key);
      if (seat === undefined) { seat = free.pop(); if (seat === undefined) { tell(new Error("more than " + SPOTS + " pieces of ground are in reach"), lineOf(this.site.place, "terrain")); break; } seats.set(key, seat); things.tint(seat, ix * STEP, iz * STEP, 0, level); things.span(seat, 0, Infinity); }
      field.reaches(level, ix, iz, heights);
      let [low, high] = heights;
      for (const [dx, dz] of [[1, 0], [0, 1], [1, 1]]) if (field.reaches(level, ix + dx, iz + dz, heights)) { low = Math.min(low, heights[0]); high = Math.max(high, heights[1]); }
      low -= wide / STEP * 2;
      things.ball(seat, (ix + 0.5) * wide, (low + high) / 2, (iz + 0.5) * wide, Math.hypot(wide * 0.7072, (high - low) / 2));
    }
    things.stir();
  }
  drop() { this.isOver = true; this.things.drop(); this.mesh.drop(); this.dress?.drop(); this.look.drop(); }
}

const FACES = ["top", "side", "bottom"];
export function blockWords(its, layer, cap, out, at) {
  const colour = readColour(its.color ?? (its.texture ? "#ffffff" : "#888888")), glow = readColour(its.emissive ?? [0, 0, 0]), power = its.emissive ? its.emissiveIntensity ?? 1 : 0, tones = its.tones ?? [], p = its.pattern ?? (tones.length ? { blobs: { size: 4, up: 0.3, down: 0.3 } } : {}), pair = (v, one, two = one) => (Array.isArray(v) ? v : v === undefined ? [one, two] : [v, v]);
  const { blocks, cells, speck = {}, grain = {}, blobs = {}, drift = {}, edge = {} } = p, last = Math.max(0, tones.length - 1), base = pair(p.base, Math.floor(last / 2)), clamps = p.clamp ?? [0, last], joint = pair(p.joint, blocks || cells?.cracks ? 0 : -1), accent = p.accents?.[0] ?? {}, cell = 2 ** Math.round(Math.log2(Math.min(2, Math.max(1 / 64, p.cell ?? 0.0625)))), flow = p.flowDirection ?? [0, 1], speed = p.flowSpeed ?? 0;
  const flags = (tones.length ? 1 : 0) | (its.cutout ? 2 : 0) | (its.liquidKind ? 4 : 0);
  out.fill(0, at, at + BLOCK_ROW * 4);
  out.set([
    colour[0], colour[1], colour[2], tones.length ? -1 : layer, its.roughness ?? 1, its.metalness ?? 0, its.opacity ?? 1, flags, glow[0] * power, glow[1] * power, glow[2] * power, its.waveIntensity ?? 0.15,
    cell, blocks ? 1 : cells ? 2 : 0, blocks ? blocks.course ?? 4 : cells?.size ?? 8, blocks ? blocks.run ?? 8 : cells?.radius ?? 1, blocks?.slide === "own" ? -1 : blocks?.slide ?? 0, joint[0], joint[1], Array.isArray(p.joint) ? p.joint[2] ?? 0.5 : 0,
    base[0], base[1], clamps[0], clamps[1], speck.up ?? 0, speck.down ?? 0, grain.up ?? 0, grain.down ?? 0, grain.axis === "y" ? 1 : 0, grain.length ?? 4, cells?.cracks?.[0] ?? 0, cells?.cracks?.[1] ?? 0,
    blobs.up || blobs.down ? blobs.size ?? 4 : 0, blobs.up ?? 0, blobs.down ?? 0, drift.up || drift.down ? drift.size ?? 16 : 0, drift.up ?? 0, drift.down ?? 0, accent.tone ?? 0, accent.share ?? 0,
    ...FACES.map((name) => p.face?.[name] ?? 0), edge.strength ?? 0, edge.width ?? 0.06, flow[0] * speed, flow[1] * speed, tones.length,
  ], at);
  tones.slice(0, 12).forEach((tone, i) => { const [r, g, b] = readColour(tone); out.set([r, g, b, 1], at + (12 + i) * 4); });
  out[at + 96] = cap;
}

class Bricks {
  constructor(site) {
    this.site = site; this.cells = site.ground.cells; this.columns = new Map(); this.jobs = []; this.now = null; this.list = []; this.x = NaN; this.z = NaN; this.isStirred = true; this.cursor = this.cells.changed.length; this.facts = [null]; this.known = 0; this.looks = new Map(); this.names = [];
    this.table = new Texture({ wide: BLOCK_ROW, high: MOST_BLOCKS, format: "rgba32float" }); this.data = new Float32Array(BLOCK_ROW * 4 * MOST_BLOCKS); hang("blocks", this.table);
    const { terrain } = site.ground.place.data, ranges = terrain.meshing?.lodRanges ?? terrain.lodRanges ?? [96, 288];
    this.ranges = ranges; this.top = ranges.length; this.isSmooth = terrain.meshing?.style === "smooth";
    this.learn(true);
  }
  wide(level) { return BRICK * this.cells.size * 2 ** level; }
  learn(isAll = false) {
    const { cells, facts, data } = this, { palette } = cells, list = listOf(this.site.ground.place.data.terrain.materials);
    if (isAll) { this.known = 0; for (const its of list) cells.idOf(its.id); this.names = list.map((its) => (its.tones?.length ? null : its.texture ?? null)); const { names } = this; if (names.some(Boolean)) pictureLayers(names, { size: 256 }).then((texture) => { if (this.isOver || names !== this.names) { texture.drop(); return; } this.faces?.drop(); this.faces = texture; hang("faces", texture); }, (error) => tell(error, lineOf(this.site.place, "terrain.materials"))); this.capAt = MOST_BLOCKS; }
    if (this.known === palette.length) return;
    for (let id = Math.max(1, this.known); id < palette.length; id++) {
      const its = cells.material(palette[id]) ?? {}, isClear = !its.cutout && (its.transparent === true || (its.opacity ?? 1) < 1), own = its.material?.kind === "scripted";
      if (id >= this.capAt - 1) { tell(new Error("a voxel ground draws " + MOST_BLOCKS + " materials"), lineOf(this.site.place, "terrain.materials")); facts[id] = facts[1]; continue; }
      if (its.growth?.length) tell(new Error("the growth of the material '" + palette[id] + "' is not drawn"), lineOf(this.site.place, "terrain.materials." + palette[id]));
      if (its.material && !own) tell(new Error("the material of a voxel is scripted, not '" + its.material.kind + "'"), lineOf(this.site.place, "terrain.materials." + palette[id]));
      let cap = 0;
      if (its.pattern?.cap) { cap = --this.capAt; blockWords({ ...its, ...its.pattern.cap, texture: undefined }, -1, 0, data, cap * BLOCK_ROW * 4); }
      blockWords(its, its.texture ? list.findIndex((one) => one.id === palette[id]) : -1, cap, data, id * BLOCK_ROW * 4);
      facts[id] = { slot: own ? OWN + id : its.cutout ? CUT : isClear ? CLEAR : SOLID, isClear: isClear || its.cutout === true, isCut: its.cutout === true, isLiquid: Boolean(its.liquidKind), inset: its.surfaceInset ?? 0, spec: its.material };
    }
    this.known = palette.length;
    this.table.write(data, { row: BLOCK_ROW * 16 });
  }
  wearing(slot) {
    let its = this.looks.get(slot);
    if (its) return its;
    if (slot < OWN) { const look = new Look(blockKind(slot)); look.put(16, this.cells.size); its = { wear: (things, mesh, options) => things.wear(mesh, look, options), unwear() {}, drop: () => look.drop() }; }
    else its = dressOf(this.facts[slot - OWN].spec, { where: this.facts[slot - OWN].spec.script });
    this.looks.set(slot, its);
    return its;
  }
  *build(column, only = null) {
    const { cells, isSmooth, facts } = this, { level, ix, iz } = column, step = 2 ** level, { min, max } = cells.range, tall = this.wide(level), size = cells.size * step;
    const from = Math.floor(min / tall), to = Math.ceil(max / tall);
    for (let iy = from; iy < to; iy++) {
      if (only && !only.has(iy)) continue;
      const brick = yield* readBrick(cells, ix, iy, iz, step);
      this.learn();
      const shape = brick ? shapesOf(yield* (isSmooth ? smoothBrick : meshBrick)(brick, size, facts)) : null, old = column.bricks.get(iy);
      if (shape) {
        const mesh = new Mesh(shape), things = shape.parts.map((part) => { const its = new Things(1); its.matrix(0, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, ix * tall, iy * tall, iz * tall, 1]); its.block(0, 0, 1); its.ball(0, ix * tall + mesh.centre[0], iy * tall + mesh.centre[1], iz * tall + mesh.centre[2], mesh.radius); its.flag(HIDDEN, !column.isShown); this.wearing(part.look).wear(its, mesh, { place: this.site.place, slot: part.look }); return its; });
        column.bricks.set(iy, { mesh, things, slots: shape.parts.map((part) => part.look) });
      } else column.bricks.delete(iy);
      if (old) this.dropBrick(old);
      yield;
    }
    if (!column.isReady) { column.isReady = true; this.isStirred = true; }
  }
  dropBrick({ mesh, things, slots }) { things.forEach((its, k) => { this.looks.get(slots[k])?.unwear(its); its.drop(); }); mesh.drop(); }
  ask(level, ix, iz) {
    const key = level + "," + ix + "," + iz;
    let its = this.columns.get(key);
    if (!its) { this.columns.set(key, (its = { key, level, ix, iz, bricks: new Map(), isReady: false, isShown: false, frame: 0 })); this.jobs.push({ column: its, only: null }); }
    its.frame = desk.frame;
    return its.isReady;
  }
  spoilAll() { this.spoilBox(null); }
  spoil() {
    const { changed, size } = this.cells;
    for (; this.cursor < changed.length; this.cursor++) {
      const box = changed[this.cursor];
      this.site.field?.spoil(box ? { minX: (box.min[0] - 1) * size, maxX: (box.max[0] + 2) * size, minZ: (box.min[2] - 1) * size, maxZ: (box.max[2] + 2) * size } : EVERYWHERE);
      this.spoilBox(box);
    }
  }
  spoilBox(box) {
    for (const column of this.columns.values()) {
      const wide = BRICK * 2 ** column.level, isIn = (at, low, high) => at * wide - 1 <= high && (at + 1) * wide >= low;
      if (box && !(isIn(column.ix, box.min[0], box.max[0]) && isIn(column.iz, box.min[2], box.max[2]))) continue;
      if (!column.isReady) { if (this.now?.column === column) { this.now = null; this.jobs.unshift({ column, only: null }); } continue; }
      let its = this.jobs.find((job) => job.column === column);
      if (!its) this.jobs.unshift((its = { column, only: box ? new Set() : null }));
      if (!box) its.only = null; else if (its.only) for (let iy = Math.floor((box.min[1] - 1) / wide); iy <= Math.floor((box.max[1] + 1) / wide); iy++) its.only.add(iy);
    }
  }
  update(budget) {
    this.spoil();
    const { eye } = main, far = Math.min(main.far, this.ranges.at(-1) * 4);
    if (this.isStirred || Math.hypot(eye[0] - this.x, eye[2] - this.z) > 4) {
      this.isStirred = false; this.x = eye[0]; this.z = eye[2];
      selectTiles({ top: this.top, x: eye[0], z: eye[2], far, near: (level) => this.ranges[level], size: (level) => this.wide(level), usable: (level, ix, iz) => this.ask(level, ix, iz) }, this.list);
      const now = new Set();
      for (let i = 0; i < this.list.length; i += 3) now.add(this.list[i] + "," + this.list[i + 1] + "," + this.list[i + 2]);
      for (const [key, column] of this.columns) {
        const isShown = now.has(key);
        if (isShown !== column.isShown) { column.isShown = isShown; for (const { things } of column.bricks.values()) for (const its of things) its.flag(HIDDEN, !isShown); }
        if (!isShown && column.frame < desk.frame - 600) { for (const brick of column.bricks.values()) this.dropBrick(brick); this.columns.delete(key); if (this.now?.column === column) this.now = null; this.jobs = this.jobs.filter((job) => job.column !== column); }
      }
      this.jobs.sort((a, b) => (b.column.isReady ? 1 : 0) - (a.column.isReady ? 1 : 0) || this.awayOf(a.column) - this.awayOf(b.column));
    }
    while ((this.now || this.jobs.length) && budget.has()) {
      if (!this.now) { const job = this.jobs.shift(); this.now = { column: job.column, turn: this.build(job.column, job.only) }; }
      if (this.now.turn.next().done) this.now = null;
    }
  }
  awayOf({ level, ix, iz }) { const wide = this.wide(level); return Math.hypot((ix + 0.5) * wide - main.eye[0], (iz + 0.5) * wide - main.eye[2]) - level * 24; }
  get owes() { return this.now !== null || this.jobs.length > 0; }
  drop() { this.isOver = true; for (const column of this.columns.values()) for (const brick of column.bricks.values()) this.dropBrick(brick); this.columns.clear(); for (const its of this.looks.values()) its.drop(); this.looks.clear(); this.table.drop(); this.faces?.drop(); hang("blocks", null); hang("faces", null); }
}

export class Site {
  constructor(place) { this.place = place; this.ground = desk.world.ground(place); this.cursor = this.ground.changed.length; this.field = null; this.patches = null; this.bricks = null; this.covers = []; this.version = -1; this.pictureTurn = 0; this.lay(); }
  lay() {
    const { ground, place } = this, { kind } = ground, terrain = ground.place.data.terrain ?? {};
    this.clear();
    this.kind = kind;
    if (kind === "off") { if (Object.keys(terrain.decorations?.layers ?? {}).length) tell(new Error("ground cover needs a heightmap or voxel ground: the beds of a mesh are not drawn"), lineOf(place, "terrain.decorations")); this.sign = "off"; return; }
    if (kind !== "heightmap" && kind !== "voxel") { tell(new Error("a ground of the kind '" + kind + "' is not drawn"), lineOf(place, "terrain")); this.sign = kind; return; }
    ground.ready();
    this.source = new GroundSource(ground, place, () => { this.isRecoloured = true; });
    this.sign = this.source.sign;
    if (kind === "voxel") { this.bricks = new Bricks(this); if (!this.source.covers && !asked) return; }
    this.source.levels = kind === "voxel" ? 3 : LEVELS;
    this.field = new Field(this.source);
    hang("tall", this.field.tall); hang("shares", this.field.shares); hang("tint", this.field.tint); hang("cover", this.field.cover);
    if (kind === "heightmap") { this.dressGround(); this.patches = new Patches(this); }
    if (this.source.covers) { table.covers ??= new Texture({ wide: COVER_ROW, high: 3 * MOST_COVERS, format: "rgba32float" }); hang("covers", table.covers); this.covers = this.source.items.map((its, k) => new Cover(this, its, k)); }
  }
  dressGround() {
    const { list, facts } = this.source, many = Math.max(1, list.length), data = new Float32Array(TABLE * 4 * many), names = (key) => list.map((its) => its[key] ?? null), turn = ++this.pictureTurn, at = lineOf(this.place, "terrain.materials");
    const bring = (slot, all, srgb) => { const sign = JSON.stringify(all); this.brought ??= {}; if (this.brought[slot] === sign) return; this.brought[slot] = sign; if (!all.some(Boolean)) return; pictureLayers(all, { size: 1024, srgb }).then((texture) => { if (this.isOver || this.brought[slot] !== sign) { texture.drop(); return; } this.sheets ??= {}; this.sheets[slot]?.drop(); this.sheets[slot] = texture; hang(slot, texture); this.write(); }, (error) => tell(error, at)); };
    this.write = () => {
      if (turn !== this.pictureTurn) return;
      const has = (slot) => Boolean(this.sheets?.[slot]);
      list.forEach((its, m) => {
        const tint = readColour(its.tint ?? its.color ?? null), isPictured = Boolean(its.albedo), mean = facts[m].colour, flags = (isPictured && its.pbr !== false && !its.normal ? 1 : 0) | (its.antiTiling === "stochastic" ? 2 : 0) | (its.filter === "pixel" ? 4 : 0);
        const rgb = isPictured && !has("albedo") ? mean : tint;
        data.set([rgb[0], rgb[1], rgb[2], isPictured && has("albedo") ? m : -1, its.textureScale ?? 2.5, typeof its.roughness === "number" ? its.roughness : 1, its.metalness ?? 0, its.normalStrength ?? 1, mean[0], mean[1], mean[2], 1, its.normal && has("normals") ? m : -1, typeof its.roughness === "string" && has("roughs") ? m : -1, its.roughnessIntensity ?? 1, flags], m * TABLE * 4);
      });
      if (!list.length) data.set([0.5, 0.5, 0.5, -1, 2.5, 1, 0, 1, 0.5, 0.5, 0.5, 1, -1, -1, 1, 0]);
      if (!this.table || this.table.high !== many) { this.table?.drop(); this.table = new Texture({ wide: TABLE, high: many, format: "rgba32float" }); hang("table", this.table); }
      this.table.write(data, { row: TABLE * 16 });
    };
    bring("albedo", names("albedo"), true); bring("normals", names("normal"), false); bring("roughs", list.map((its) => (typeof its.roughness === "string" ? its.roughness : null)), false);
    this.write();
  }
  follow() {
    const { changed } = this.ground;
    if (this.cursor === changed.length) return;
    let isAll = false;
    const boxes = changed.slice(this.cursor);
    this.cursor = changed.length;
    for (const box of boxes) if (box.minX === -Infinity) isAll = true;
    if (isAll) {
      if (this.kind !== this.ground.kind || !this.source) { this.lay(); return; }
      this.ground.ready(); this.source.reread();
      if (this.source.sign !== this.sign) { this.lay(); return; }
      if (this.patches) { this.dressGround(); this.patches.wear(); }
      if (this.bricks) { this.bricks.learn(true); this.bricks.spoilAll(); }
      this.field?.spoil(changed.at(-1));
    } else for (const box of boxes) this.field?.spoil(box);
  }
  update(budget) {
    this.follow();
    if (this.isRecoloured) { this.isRecoloured = false; this.source.reread(); if (this.patches) this.dressGround(); this.field?.spoil(EVERYWHERE); }
    if (this.kind === "voxel" && !this.field && asked && this.bricks) { this.lay(); return; }
    this.bricks?.update(budget);
    const { field } = this;
    if (!field) { for (let k = 0; k < LEVELS; k++) { more[4 * k] = more[4 * k + 1] = 1; more[4 * k + 2] = more[4 * k + 3] = 0; } more[31] = 0; return; }
    field.aim(main.eye[0], main.eye[2]);
    field.step(budget);
    field.windows(more, 0);
    more[28] = main.eye[0]; more[29] = main.eye[1]; more[30] = main.eye[2]; more[31] = this.source.first > 0 ? 1 : 0;
    this.patches?.update();
    const isAll = this.isStirred || (this.version !== field.version && (desk.frame % 8 === 0 || !field.owes));
    for (const cover of this.covers) { if (cover.owed && budget.has()) cover.settle(); cover.update(isAll || this.isStirred); }
    if (isAll) this.version = field.version;
    this.isStirred = false;
    if (table.isNews && this.covers.length) { table.isNews = false; table.covers.write(table.data.subarray(0, 3 * MOST_COVERS * COVER_ROW * 4), { row: COVER_ROW * 16 }); }
  }
  reachOf(ring) { return ring.cover.rings.at(-1) === ring ? ring.far : Infinity; }
  get owes() { return Boolean(this.field?.owes || this.bricks?.owes || this.covers.some((cover) => cover.owed)); }
  clear() {
    for (const cover of this.covers) cover.drop();
    this.covers = []; this.patches?.drop(); this.bricks?.drop(); this.patches = this.bricks = null;
    if (this.field) { this.field.drop(); this.field = null; for (const name of ["tall", "shares", "tint", "cover"]) hang(name, null); }
    if (this.table) { this.table.drop(); this.table = null; hang("table", null); }
    for (const slot in this.sheets ?? {}) { this.sheets[slot].drop(); hang(slot, null); }
    this.sheets = {}; this.brought = {}; this.source = null; this.pictureTurn++;
  }
  drop() { this.isOver = true; this.clear(); }
}

let site = null;
export const siteNow = () => site;
export const groundHeight = (x, z) => site?.field?.heightAt(x, z) ?? (site && site.kind !== "off" ? site.ground.heightAt(x, z) : null);

class Press {
  constructor(shown, spec) { this.shown = shown; this.read(spec); presses.add(this); }
  read(spec) { this.list = (Array.isArray(spec) ? spec : [spec]).map(({ radius = 0.5, strength = 1, at = [0, 0, 0], below = 0.5 }) => ({ radius, strength, below, at: Array.isArray(at) ? at : [at.x ?? 0, at.y ?? 0, at.z ?? 0] })); }
  change(key, rest, value) { this.read(this.shown.data.press); return true; }
  drop() { presses.delete(this); }
}
const presses = new Set(), near = [], STEPPED = { radius: 0.55, strength: 0.9, below: 0.5, at: [0, 0, 0] };
let wasPressed = 0;
function push(x, y, z, { radius, strength, below }) {
  const high = groundHeight(x, z);
  if (high === null || y - high > below || y - high < -2) return;
  near.push([x, z, radius, strength, Math.hypot(x - main.eye[0], z - main.eye[2])]);
}
function gatherPresses() {
  near.length = 0;
  if (site?.covers.length) {
    for (const { shown, list } of presses) if (shown.isUp && shown.place === site.place && !shown.isHidden) { const e = shown.matrix.elements; for (const one of list) { const [x, y, z] = one.at; push(e[0] * x + e[4] * y + e[8] * z + e[12], e[1] * x + e[5] * y + e[9] * z + e[13], e[2] * x + e[6] * y + e[10] * z + e[14], one); } }
    const feet = desk.world.columns?.drawnFeet;
    for (const row of desk.world.players?.(site.place) ?? []) if (row.data.press === undefined && feet) push(feet[3 * row.num], feet[3 * row.num + 1], feet[3 * row.num + 2], STEPPED);
    desk.pressing?.(site.place, push);
    if (near.length > PRESSES) near.sort((a, b) => a[4] - b[4]);
  }
  const many = Math.min(PRESSES, near.length);
  for (let k = 0; k < Math.max(many, wasPressed); k++) for (let c = 0; c < 4; c++) more[32 + 4 * k + c] = k < many ? near[k][c] : 0;
  wasPressed = many;
}

export function install() {
  maker("press", (shown, spec) => new Press(shown, spec));
  const enter = (place) => { site?.drop(); site = null; if (place) try { site = new Site(place); } catch (error) { tell(error, lineOf(place, "terrain")); } };
  return {
    enter,
    before(dt, alpha, budget) { if (!site) return; try { site.update(budget); gatherPresses(); } catch (error) { tell(error, lineOf(site.place, "terrain")); } },
    end() { site?.drop(); site = null; },
  };
}
export { WIND, where, positionLocal };
