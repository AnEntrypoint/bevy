import * as THREE from "./three.mjs";
import { desk, tell, dropId } from "./desk.mjs";
import { graphicsNow } from "./grain.mjs";
import { Texture, Buffer, drawPass, screenProgram, makeProgram, makeGroup, viewRow, bufferRow, plain, mipsOf } from "./gpu.mjs";
import { COMMON, SCENE, LIGHTS } from "./words.mjs";
import { Weaver, wires, layoutOf } from "./weave.mjs";
import { shared, refresh, wired, MAIN_FORMAT, DEEP_FORMAT } from "./materials.mjs";
import { slotOf, target } from "./frame.mjs";
import { isColour, readColour } from "./colour.mjs";
import { moduleOf, pictureOf, deviceNow } from "./pictures.mjs";
import { watchers, shown } from "./rows.mjs";
import { TSL, passes, sceneDepthAt, hearing } from "./nodes.mjs";
import { main } from "./view.mjs";
import { under } from "./water.mjs";
import { fieldNodes } from "./fields.mjs";
import { Things, begin, look as choose, send, sendLines, items as itemsOf, freshen, moved, UNCULLED } from "./things.mjs";
import { Kind, Look as Wear } from "./materials.mjs";
import { Painted } from "./painted.mjs";
import { RAYS, dropRooms } from "./rooms.mjs";
import { cube, cubeAt, drawCube, dropCube } from "./cube.mjs";
import { paint } from "./frame.mjs";
import { allPrograms } from "./gpu.mjs";
import { batches } from "./fx.mjs";

const { wgslFn, vec2, vec3, vec4, float, uniform, screenUV, texture, texture3D } = TSL;
export { RAYS };

const ENCODE = `fn encoded(c: vec3f) -> vec3f { return select(1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308)); }
fn grained(c: vec3f, p: vec2f) -> vec3f { let n = fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))); return clamp(encoded(c) + (n - 0.5) / 255.0, vec3f(0.0), vec3f(1.0)); }
`;
export const TONES = { aces: 0, neutral: 1, none: 2, linear: 3, reinhard: 4, cineon: 5, agx: 6 };
const TONE = `fn tone_aces(c: vec3f) -> vec3f { let m = mat3x3f(0.59719, 0.076, 0.0284, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777); let n = mat3x3f(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602); let v = m * (c / 0.6); let a = v * (v + 0.0245786) - 0.000090537; let b = v * (0.983729 * v + 0.432951) + 0.238081; return clamp(n * (a / b), vec3f(0.0), vec3f(1.0)); }
fn tone_neutral(given: vec3f) -> vec3f { var c = given; let x = min(c.r, min(c.g, c.b)); let offset = select(0.04, x - 6.25 * x * x, x < 0.08); c -= offset; let peak = max(c.r, max(c.g, c.b)); if (peak < 0.76) { return c; } let d = 0.24; let top = 1.0 - d * d / (peak + d - 0.76); c *= top / peak; return mix(c, vec3f(top), 1.0 - 1.0 / (0.15 * (peak - top) + 1.0)); }
fn tone_cineon(c: vec3f) -> vec3f { let x = max(vec3f(0.0), c - 0.004); return pow((x * (6.2 * x + 0.5)) / (x * (6.2 * x + 1.7) + 0.06), vec3f(2.2)); }
fn tone_agx(given: vec3f) -> vec3f {
  let wide = mat3x3f(0.6274, 0.0691, 0.0164, 0.3293, 0.9195, 0.0880, 0.0433, 0.0113, 0.8956); let narrow = mat3x3f(1.6605, -0.1246, -0.0182, -0.5876, 1.1329, -0.1006, -0.0728, -0.0083, 1.1187);
  let inset = mat3x3f(0.856627153315983, 0.137318972929847, 0.11189821299995, 0.0951212405381588, 0.761241990602591, 0.0767994186031903, 0.0482516061458583, 0.101439036467562, 0.811302368396859); let outset = mat3x3f(1.1271005818144368, -0.1413297634984383, -0.14132976349843826, -0.11060664309660323, 1.157823702216272, -0.11060664309660294, -0.016493938717834573, -0.016493938717834257, 1.2519364065950405);
  var c = inset * (wide * given); c = clamp((log2(max(c, vec3f(1e-10))) + 12.47393) / 16.5, vec3f(0.0), vec3f(1.0)); let c2 = c * c; let c4 = c2 * c2;
  c = 15.5 * c4 * c2 - 40.14 * c4 * c + 31.96 * c4 - 6.868 * c2 * c + 0.4298 * c2 + 0.1191 * c - 0.00232; return clamp(narrow * pow(max(outset * c, vec3f(0.0)), vec3f(2.2)), vec3f(0.0), vec3f(1.0));
}
fn toned(c: vec3f, kind: i32) -> vec3f { switch (kind) { case 0: { return tone_aces(c); } case 1: { return tone_neutral(c); } case 4: { return clamp(c / (1.0 + c), vec3f(0.0), vec3f(1.0)); } case 5: { return tone_cineon(c); } case 6: { return tone_agx(c); } default: { return clamp(c, vec3f(0.0), vec3f(1.0)); } } }
`;
const UNDER = `fn under_water(uv: vec2f) -> vec3f {
  let visibility = pass_.b.w; let t = camera.eye.w; let deep_at = vec2i(uv * vec2f(textureDimensions(deep_))); let near = view_metres(textureLoad(deep_, deep_at, 0)); let ray = view_ray(uv);
  let push = vec2f(sin(uv.y * 23.0 + t * 1.7) + 0.5 * sin(uv.y * 51.0 - t * 2.3), cos(uv.x * 19.0 + t * 1.4) + 0.5 * cos(uv.x * 43.0 + t * 2.1)) * 0.0022 * pass_.c.z * smoothstep(0.5, 6.0, near);
  let at = clamp(uv + push, vec2f(0.0), vec2f(1.0)); let c = textureSampleLevel(hdr, smooth_clamp, at, 0.0).rgb; let d = textureLoad(deep_, min(vec2i(at * vec2f(textureDimensions(deep_))), vec2i(textureDimensions(deep_)) - 1), 0);
  var away = view_metres(d) / max(dot(ray, camera.ahead.xyz), 1e-4); if (ray.y > 1e-4) { away = min(away, max(pass_.c.x - camera.eye.y, 0.0) / ray.y); }
  let tint = pass_.b.rgb; let loss = 3.0 / max(visibility, 0.1) * (1.35 - 0.6 * tint / max(max(tint.r, max(tint.g, tint.b)), 1e-3)); let through = exp(-loss * away); let light = pass_.c.w * exp(-0.06 * max(pass_.c.x - camera.eye.y, 0.0)) * (0.55 + 0.45 * smoothstep(-0.6, 0.9, ray.y));
  return c * through + tint * light * pass_.c.y * (1.0 - through);
}
`;
export const FINAL = COMMON + RAYS + ENCODE + TONE + `@group(1) @binding(0) var hdr: texture_2d<f32>;
@group(1) @binding(1) var bloom_: texture_2d<f32>;
@group(1) @binding(2) var deep_: texture_depth_2d;
` + UNDER + `@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let uv = p.xy * camera.size.zw; var c = textureLoad(hdr, vec2i(p.xy), 0).rgb; if (pass_.b.w > 0.0) { c = under_water(uv); }
  if (pass_.a.x > 0.0) { c += textureSampleLevel(bloom_, smooth_clamp, uv, 0.0).rgb * pass_.a.x; }
  let told = i32(pass_.a.z); c = toned(clamp(c * pass_.a.y, vec3f(0.0), vec3f(1000.0)), told & 15); let faded = f32(told >> 4u) / 64.0; if (faded > 0.0) { let grey = dot(c, vec3f(0.2126, 0.7152, 0.0722)); c = mix(c, mix(vec3f(grey), c, 0.35) * vec3f(0.97, 1.0, 1.04), faded); } if (pass_.a.w > 0.0) { return vec4f(grained(c, p.xy), 1.0); } return vec4f(c, 1.0);
}`;
const FROM = "@group(1) @binding(0) var from_: texture_2d<f32>;\n";
export const BRIGHT = COMMON + FROM + `fn bright(uv: vec2f) -> vec4f { let c = clamp(textureSampleLevel(from_, smooth_clamp, uv, 0.0).rgb, vec3f(0.0), vec3f(64.0)); let l = max(c.r, max(c.g, c.b)); let knee = clamp(l - pass_.a.z * 0.9, 0.0, 0.2 * pass_.a.z); let over = max(l - pass_.a.z, knee * knee / (0.4 * pass_.a.z + 1e-4)); let k = c * max(over, 0.0) / max(l, 1e-4); return vec4f(k, 1.0) / (1.0 + max(k.r, max(k.g, k.b))); }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let t = pass_.a.xy; let uv = p.xy * 2.0 * t; let s = bright(uv + t * vec2f(-1.0, -1.0)) + bright(uv + t * vec2f(1.0, -1.0)) + bright(uv + t * vec2f(-1.0, 1.0)) + bright(uv + t) + bright(uv) * 2.0; return vec4f(s.rgb / max(s.a, 1e-4), 1.0); }`;
export const DOWN = COMMON + FROM + `fn tap(uv: vec2f) -> vec3f { return textureSampleLevel(from_, smooth_clamp, uv, 0.0).rgb; }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let t = pass_.a.xy; let uv = p.xy * 2.0 * t; let near = tap(uv + t * vec2f(-1.0, -1.0)) + tap(uv + t * vec2f(1.0, -1.0)) + tap(uv + t * vec2f(-1.0, 1.0)) + tap(uv + t); let far = tap(uv + t * vec2f(-2.0, -2.0)) + tap(uv + t * vec2f(2.0, -2.0)) + tap(uv + t * vec2f(-2.0, 2.0)) + tap(uv + t * 2.0); let cross_ = tap(uv + t * vec2f(-2.0, 0.0)) + tap(uv + t * vec2f(2.0, 0.0)) + tap(uv + t * vec2f(0.0, -2.0)) + tap(uv + t * vec2f(0.0, 2.0)); return vec4f(near * 0.125 + far * 0.03125 + cross_ * 0.0625 + tap(uv) * 0.125, 1.0); }`;
export const UP = COMMON + FROM + `fn tap(uv: vec2f) -> vec3f { return textureSampleLevel(from_, smooth_clamp, uv, 0.0).rgb; }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let t = pass_.a.xy; let uv = p.xy * 0.5 * t; var s = tap(uv) * 4.0; s += (tap(uv + t * vec2f(1.0, 0.0)) + tap(uv - t * vec2f(1.0, 0.0)) + tap(uv + t * vec2f(0.0, 1.0)) + tap(uv - t * vec2f(0.0, 1.0))) * 2.0; s += tap(uv + t) + tap(uv - t) + tap(uv + t * vec2f(1.0, -1.0)) + tap(uv + t * vec2f(-1.0, 1.0)); return vec4f(s / 16.0, pass_.a.z); }`;
export const SMOOTH = COMMON + FROM + `fn tap(uv: vec2f) -> vec3f { return textureSampleLevel(from_, smooth_clamp, uv, 0.0).rgb; }
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.299, 0.587, 0.114)); }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let t = pass_.a.xy; let uv = p.xy * t; let c = tap(uv); let m = luma(c); let nw = luma(tap(uv + t * vec2f(-0.5, -0.5))); let ne = luma(tap(uv + t * vec2f(0.5, -0.5))); let sw = luma(tap(uv + t * vec2f(-0.5, 0.5))); let se = luma(tap(uv + t * 0.5));
  let low = min(m, min(min(nw, ne), min(sw, se))); let high = max(m, max(max(nw, ne), max(sw, se))); if (high - low < max(0.04, high * 0.12)) { return vec4f(c, 1.0); }
  var way = vec2f((sw + se) - (nw + ne), (nw + sw) - (ne + se)); let least = max((nw + ne + sw + se) * 0.03125, 0.0078125); way = clamp(way / (min(abs(way.x), abs(way.y)) + least), vec2f(-8.0), vec2f(8.0)) * t;
  let a = 0.5 * (tap(uv - way / 6.0) + tap(uv + way / 6.0)); let b = a * 0.5 + 0.25 * (tap(uv - way * 0.5) + tap(uv + way * 0.5)); let l = luma(b); return vec4f(select(b, a, l < low || l > high), 1.0);
}`;

const ONE = "bind 1 0 2 texture f32 2d\ntarget ", FULL_TARGET = MAIN_FORMAT + " 15";
export const STATES = { final: (format) => "bind 1 0 2 texture f32 2d\nbind 1 1 2 texture f32 2d\nbind 1 2 2 texture depth 2d\ntarget " + format + " 15", one: ONE + FULL_TARGET, up: ONE + FULL_TARGET + " add src-alpha one-minus-src-alpha add zero one", smooth: ONE + "rgba8unorm 15" };

const corner = wired("vec4", "corner_at");
const FACES = { uv: "corner_uv", position: "vec3f(corner_uv * 2.0 - 1.0, 0.0)", normal: "vec3f(0.0, 0.0, 1.0)", color: "vec4f(1.0)" };
const FLAT = layoutOf([["position", "float32x3"], ["normal", "float32x3"], ["uv", "float32x2"]]);
const READS_VIEW = /\b(camera\.|scene\.|scene_|behind|deep\b|lamps|surround|shades|things)/;
export class ScreenWeaver extends Weaver {
  getUniformFromNode(...given) { const its = super.getUniformFromNode(...given); if (its.words === "camera.size.xy") its.words = "pass_.a.xy"; else if (its.words === "vec4f(0.0, 0.0, camera.size.xy)") its.words = "vec4f(0.0, 0.0, pass_.a.xy)"; return its; }
  getAttributes(stage) { return stage === "vertex" ? "@builtin(vertex_index) corner_index: u32" : super.getAttributes(stage); }
  getVaryings(stage) { return THREE.WGSLNodeBuilder.prototype.getVaryings.call(this, stage); }
  compose() {
    const { vertex, fragment } = this.parts, rows = [COMMON, SCENE, LIGHTS, RAYS, ENCODE, ...this.libraries, this.ownWords(), this.pictureWords(), this.storeWords()];
    const locals = this.getAttributesArray().map((one) => { if (!FACES[one.name]) throw new Error("a screen has no attribute '" + one.name + "'"); return "let " + one.name + " = " + FACES[one.name] + ";"; }).join(" ");
    rows.push([vertex.structs, vertex.varyings, "var<private> varyings : VaryingsStruct;\nvar<private> corner_at: vec4f;", vertex.vars, vertex.codes, "@vertex fn vertex_( " + vertex.attributes + " ) -> VaryingsStruct {\n let corner_uv = vec2f(f32(corner_index & 1u) * 2.0, 1.0 - f32(corner_index >> 1u) * 2.0); corner_at = vec4f(corner_uv.x * 2.0 - 1.0, 1.0 - corner_uv.y * 2.0, 0.0, 1.0); " + locals + "\n" + vertex.flow + "\n return varyings;\n}\n"].join("\n"));
    const own = [fragment.structs, fragment.vars, fragment.codes].join("\n"), F = own + "\n@fragment fn fragment_( " + fragment.varyings + " ) -> " + fragment.returnType + " {\n" + fragment.flow + "\n}\n";
    const names = new Set([...own.matchAll(/^\s*(?:fn|struct|const|alias|var(?:<[^>]*>)?)\s+(\w+)/gm)].map((m) => m[1]));
    rows.push(names.size ? F.replace(/(\.?)\b([A-Za-z_]\w*)\b/g, (whole, dot, name) => (dot === "" && names.has(name) ? name + "_f" : whole)) : F);
    this.readsView = READS_VIEW.test(F); this.hears = /scene\.(sound\.x|spectrum)/.test(F);
    let words = rows.join("\n");
    for (const row of this.pictures) words = words.replaceAll(new RegExp("\\b" + row.name + "_sampler(?:_f)?\\b", "g"), row.sampler);
    return (this.words = words);
  }
  stateWords(targets, depth) {
    const binds = ["0 3 read", "1 1 read", "2 3 read", "3 1 read", "4 3 uniform", "5 2 read", "6 2 texture depth 2d-array", "7 2 texture f32 2d-array", "8 2 texture f32 2d", "9 2 texture depth 2d"];
    if (this.owns.length) binds.push("10 3 uniform");
    for (const row of this.pictures) binds.push(row.binding + " 3 texture " + row.sample + " " + row.dimension);
    for (const row of this.stores) binds.push(row.binding + " 3 " + (row.isUniform ? "uniform" : "read"));
    return [...binds.map((bind) => "bind 1 " + bind), ...targets, ...(depth ? [depth] : []), "shape triangle-list 0 ccw none", "vertex vertex_", "fragment fragment_"].join("\n");
  }
}
export function weaveScreen(node, { format = MAIN_FORMAT, blend = "", depth = "", where = "a look" } = {}) {
  const material = new THREE.NodeMaterial();
  material.fragmentNode = node; material.vertexNode = corner; material.fog = false; material.lights = false;
  const weaver = new ScreenWeaver({ material, geometry: FLAT, isMesh: true, matrixWorld: new THREE.Matrix4() });
  weaver.build();
  const words = weaver.compose(), state = weaver.stateWords(["target " + format + " 15" + (blend ? " " + blend : "")], depth), before = weaver.updateBeforeNodes[0];
  if (before) throw new Error(where + ": '" + before.constructor.type + "' needs three's own renderer; use ctx.target and ctx.pass");
  const its = { program: makeProgram(state, words, where), words, state, owns: weaver.owns, ownBytes: weaver.ownBytes, pictures: weaver.pictures, stores: weaver.stores, updates: weaver.updateNodes.filter((one) => !(one instanceof THREE.Object3DNode) && !wires.has(one) && !(one.isUniformNode && /^camera/.test(one.name))), readsView: weaver.readsView, hears: weaver.hears, groups: new Map(), own: null, seen: -1, kind: { material } };
  for (const row of its.pictures) row.slot = row.node.slot ?? null;
  if (its.owns.length) { its.data = new Float32Array(its.ownBytes / 4); its.whole = new Uint32Array(its.data.buffer); its.signed = new Int32Array(its.data.buffer); its.last = new Float32Array(its.data.length).fill(NaN); its.own = new Buffer(its.ownBytes); }
  for (const row of its.stores) { row.buffer = new Buffer(Math.max(16, (row.node.value.array ?? row.node.value).byteLength)); row.version = -1; }
  if (its.hears) hearing.users++;
  return its;
}
export function screenGroup(its, behind, deep, extra = null, round = shared.surround) {
  let key = behind.id + " " + deep.id + " " + round.id, gen = shared.gen + behind.gen + deep.gen + round.gen;
  const pictures = its.pictures.map((row) => { const picture = (row.slot ? extra?.[row.slot] : row.node.value.userData?.gpu) ?? shared.blank; key += " " + picture.id; gen += picture.gen; return picture; });
  const had = its.groups.get(key);
  if (had?.gen === gen) return had.id;
  const rows = [bufferRow(0, shared.things), bufferRow(1, shared.seen), bufferRow(2, shared.looks), bufferRow(3, shared.bones), bufferRow(4, shared.scene), bufferRow(5, shared.lamps), viewRow(6, shared.shades, "2d-array"), viewRow(7, round, "2d-array"), viewRow(8, behind), viewRow(9, deep)];
  if (its.own) rows.push(bufferRow(10, its.own));
  its.pictures.forEach((row, i) => rows.push(viewRow(row.binding, pictures[i], row.dimension)));
  for (const row of its.stores) rows.push(bufferRow(row.binding, row.buffer));
  const id = makeGroup(its.program, rows, had?.id);
  its.groups.set(key, { id, gen });
  return id;
}
export function dropScreen(its) { if (its.hears) hearing.users--; for (const group of its.groups.values()) dropId("group", group.id); its.groups.clear(); its.own?.drop(); for (const row of its.stores) row.buffer.drop(); }

const rawDepth = wgslFn("fn raw_depth(at_uv: vec2<f32>) -> f32 { let size = vec2f(textureDimensions(deep)); return textureLoad(deep, vec2i(clamp(at_uv, vec2f(0.0), vec2f(0.99999)) * size), 0); }");
const pointAt = wgslFn("fn world_point(at_uv: vec2<f32>) -> vec3<f32> { let size = vec2f(textureDimensions(deep)); return view_point(at_uv, view_metres(textureLoad(deep, vec2i(clamp(at_uv, vec2f(0.0), vec2f(0.99999)) * size), 0))); }");
const facetAt = wgslFn("fn facet_at(at_uv: vec2<f32>) -> vec3<f32> { let most = vec2i(textureDimensions(deep)) - 1; let size = vec2f(most + 1); let at = clamp(vec2i(at_uv * size), vec2i(0), most); let c = textureLoad(deep, at, 0); if (c <= 0.0) { return -view_ray(at_uv); } let l = textureLoad(deep, max(at - vec2i(1, 0), vec2i(0)), 0); let r = textureLoad(deep, min(at + vec2i(1, 0), most), 0); let u = textureLoad(deep, max(at - vec2i(0, 1), vec2i(0)), 0); let d = textureLoad(deep, min(at + vec2i(0, 1), most), 0); let mid = (vec2f(at) + 0.5) / size; let step_ = 1.0 / size; let p = view_point(mid, view_metres(c)); var x = view_point(mid + vec2f(step_.x, 0.0), view_metres(r)) - p; if (abs(l - c) < abs(r - c)) { x = p - view_point(mid - vec2f(step_.x, 0.0), view_metres(l)); } var y = view_point(mid + vec2f(0.0, step_.y), view_metres(d)) - p; if (abs(u - c) < abs(d - c)) { y = p - view_point(mid - vec2f(0.0, step_.y), view_metres(u)); } let n = cross(y, x); return n / max(length(n), 1e-9); }");
const LIQUID = "at_uv: vec2<f32>, from_: texture_depth_2d", LIQUID_AT = "textureLoad(from_, vec2i(clamp(at_uv, vec2f(0.0), vec2f(0.99999)) * vec2f(textureDimensions(from_))), 0)";
const liquidMetres = wgslFn("fn liquid_metres(" + LIQUID + ") -> f32 { return view_metres(" + LIQUID_AT + "); }"), liquidPoint = wgslFn("fn liquid_point(" + LIQUID + ") -> vec3<f32> { return view_point(at_uv, view_metres(" + LIQUID_AT + ")); }");
const liquidFacet = wgslFn("fn liquid_facet(at_uv: vec2<f32>, from_: texture_depth_2d) -> vec3<f32> { let most = vec2i(textureDimensions(from_)) - 1; let size = vec2f(most + 1); let at = clamp(vec2i(at_uv * size), vec2i(0), most); let c = textureLoad(from_, at, 0); if (c <= 0.0) { return -view_ray(at_uv); } let l = textureLoad(from_, max(at - vec2i(1, 0), vec2i(0)), 0); let r = textureLoad(from_, min(at + vec2i(1, 0), most), 0); let u = textureLoad(from_, max(at - vec2i(0, 1), vec2i(0)), 0); let d = textureLoad(from_, min(at + vec2i(0, 1), most), 0); let mid = (vec2f(at) + 0.5) / size; let step_ = 1.0 / size; let p = view_point(mid, view_metres(c)); var x = view_point(mid + vec2f(step_.x, 0.0), view_metres(r)) - p; if (abs(l - c) < abs(r - c)) { x = p - view_point(mid - vec2f(step_.x, 0.0), view_metres(l)); } var y = view_point(mid + vec2f(0.0, step_.y), view_metres(d)) - p; if (abs(u - c) < abs(d - c)) { y = p - view_point(mid - vec2f(0.0, step_.y), view_metres(u)); } let n = cross(y, x); return n / max(length(n), 1e-9); }");
const blended = wgslFn("fn seen_in(at_uv: vec2<f32>, from_: texture_2d<f32>) -> vec4<f32> { return textureSampleLevel(from_, smooth_clamp, at_uv, 0.0); }"), exact = wgslFn("fn texel_in(at_uv: vec2<f32>, from_: texture_2d<f32>) -> vec4<f32> { return textureLoad(from_, vec2i(clamp(at_uv, vec2f(0.0), vec2f(0.99999)) * vec2f(textureDimensions(from_))), 0); }"), shareIn = wgslFn("fn share_in(at_uv: vec2<f32>, from_: texture_2d<f32>) -> vec4<f32> { return vec4f(textureSampleLevel(from_, smooth_clamp, at_uv, 0.0).a); }");
const rayAt = wgslFn("fn ray_at(at_uv: vec2<f32>) -> vec3<f32> { return view_ray(at_uv); }"), frameSize = wired("vec2", "vec2f(textureDimensions(behind))");
const HELD = Object.fromEntries(Object.entries({ cover: THREE.Texture, data: THREE.Texture, normal: THREE.Texture, additive: THREE.Texture, liquid: THREE.DepthTexture, cube: THREE.DataArrayTexture }).map(([name, Type]) => { const its = Type === THREE.DataArrayTexture ? new Type(null, 1, 1, 6) : Type === THREE.DepthTexture ? new Type(1, 1) : new Type(); Object.assign(its, { colorSpace: THREE.NoColorSpace, wrapS: THREE.ClampToEdgeWrapping, wrapT: THREE.ClampToEdgeWrapping, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter, compareFunction: null }); const node = texture(its, screenUV); node.slot = name; return [name, node]; }));
const LAYERS = { cover: null, data: { variant: "data", only: (kind) => Boolean(kind.material.dataNode) }, normal: { variant: "normal", only: (kind) => kind.phase === "solid" }, additive: { only: (kind) => kind.blend === "additive" && !kind.write } };
const asks = { cover: 0, data: 0, normal: 0, additive: 0, cube: 0 }, given = { cover: null, data: null, normal: null, additive: null, liquid: null, cube: null };
function ask(name, by) { asks[name] += by; if (!LAYERS[name]) return; if (asks[name] > 0) paint.extras.set(name, LAYERS[name]); else paint.extras.delete(name); paint.turn++; }
export const layersAsked = asks;
const beforeAt = wgslFn("fn uv_before(p: vec3<f32>, clip: mat4x4<f32>) -> vec2<f32> { let q = clip * vec4f(p, 1.0); if (q.w <= 0.0) { return vec2f(-1.0); } return vec2f(q.x, -q.y) / q.w * 0.5 + 0.5; }");
const sceneSeen = wgslFn("fn scene_seen(at_uv: vec2<f32>) -> vec3<f32> { return textureSampleLevel(behind, smooth_clamp, at_uv, 0.0).rgb; }");
const finished = wgslFn("fn look_out(c: vec4<f32>, share: f32, at: vec2<f32>) -> vec4<f32> { return vec4f(grained(clamp(c.rgb, vec3f(0.0), vec3f(1.0)), at), share); }");
const layerAt = wired("float", "pass_.a.z");
const skyMap = wgslFn("fn sky_open(p: vec3<f32>, n: vec3<f32>, tops: texture_2d<f32>, middle: vec3<f32>) -> f32 { let size = vec2f(textureDimensions(tops)); let from_ = p + n * 0.3; var open = 0.0; for (var i = 0u; i < 9u; i++) { let turn = f32(i) * 2.399963; let r = sqrt(f32(i) / 9.0) * 2.5; let at = (from_.xz + vec2f(cos(turn), sin(turn)) * r - middle.xy) + size * 0.5; if (any(at < vec2f(0.0)) || any(at >= size)) { open += 1.0; continue; } open += smoothstep(-0.6, 0.1, from_.y + r * 0.8 - textureLoad(tops, vec2i(at), 0).r); } return open / 9.0; }");

const SCREENS = { rgba16float: 1, rgba8unorm: 1 };
class Target {
  constructor(look, name, { scale = 1, width = 0, height = 0, depth = 0, format = MAIN_FORMAT, wrap = "clamp" } = {}) {
    if (!SCREENS[format]) throw new Error("ctx.target('" + name + "'): no format '" + format + "'");
    Object.assign(this, { look, name, scale, width, height, depth, format, wrap, pictures: [], keeps: false, turn: 0, its: null, seen: -1, isFilled: false });
    this.size = uniform(depth ? new THREE.Vector3() : new THREE.Vector2());
    this.now = this.hold(); this.then = null; this.read = this.nodeOf(this.now);
  }
  hold() { const its = this.depth ? new THREE.Data3DTexture() : new THREE.Texture(); its.colorSpace = THREE.NoColorSpace; its.wrapS = its.wrapT = this.wrap === "repeat" ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping; its.minFilter = its.magFilter = THREE.LinearFilter; its.userData = { gpu: null }; return its; }
  nodeOf(its) { const node = this.depth ? texture3D(its, vec3(screenUV, 0)) : texture(its, screenUV); return withSize(node, this.size); }
  get previous() { if (!this.then) { this.then = this.hold(); this.old = this.nodeOf(this.then); this.keeps = true; } return this.old; }
  sample(uv) { return this.read.sample(uv); }
  fit() {
    const wide = Math.max(1, Math.round(this.width || desk.wide * this.scale)), high = Math.max(1, Math.round(this.height || desk.high * this.scale)), want = this.keeps ? 2 : 1;
    while (this.pictures.length < want) this.pictures.push(new Texture({ wide, high, layers: this.depth || 1, solid: this.depth > 0, format: this.format }));
    for (const picture of this.pictures) if (picture.fit(wide, high)) this.isFilled = false;
    this.size.value.x = wide; this.size.value.y = high; if (this.depth) this.size.value.z = this.depth;
    if (this.keeps) { this.turn ^= 1; this.then.userData.gpu = this.pictures[this.turn ^ 1]; }
    this.now.userData.gpu = this.pictures[this.turn];
    return this.pictures[this.turn];
  }
  drop() { for (const picture of this.pictures) picture.drop(); if (this.its) dropScreen(this.its); }
}
const withSize = (node, size) => { const sample = node.sample.bind(node); node.sample = (uv) => sample(uv); Object.defineProperty(node, "size", { value: size, configurable: true }); return node; };

const numbersOf = (value) => (typeof value === "string" ? readColour(value).slice(0, 3) : typeof value === "boolean" ? [value ? 1 : 0] : typeof value === "number" ? [value] : Array.isArray(value) ? value : value?.isColor ? [value.r, value.g, value.b] : null);
export function seatOf(seats, given, name, fallback) {
  const had = seats.get(name);
  if (had) return had.node;
  const value = given()[name] ?? fallback ?? 0;
  if (value?.isNode || (typeof value === "string" && !isColour(value))) return value;
  const numbers = numbersOf(value);
  if (!numbers || numbers.length > 4) throw new Error("the parameter '" + name + "' is no number, colour or vector");
  const node = uniform(numbers.length === 1 ? numbers[0] : new THREE["Vector" + numbers.length](...numbers), numbers.length === 1 ? "float" : "vec" + numbers.length);
  seats.set(name, { node, fallback, count: numbers.length });
  return node;
}
export function writeSeats(seats, given) { for (const [name, { node, fallback, count }] of seats) { const numbers = numbersOf(given[name] ?? fallback ?? 0); if (!numbers) continue; if (count === 1) node.value = numbers[0]; else node.value.fromArray(count === numbers.length ? numbers : [...numbers, 0, 0, 0, 0]); } }

const clipBefore = uniform(new THREE.Matrix4());
let clipSeen = false;
class Look {
  constructor(module, path, spec) { Object.assign(this, { module, path, spec, seats: new Map(), reads: new Map(), targets: new Map(), order: [], held: [], share: uniform(1), final: null, error: null, wants: new Set(), version: 1, quality: desk.quality }); this.make(); }
  get given() { return this.spec.params ?? {}; }
  make() {
    const look = this.module.look ?? this.module.default;
    if (typeof look !== "function") throw new Error(this.path + " exports no look(ctx)");
    const old = passes.sampled;
    passes.sampled = (node) => this.sampled(node);
    try {
      const out = look(this.ctx());
      if (!out?.isNode) throw new Error(this.path + ": look(ctx) gave back no colour");
      const four = vec4(vec3(out.rgb ?? out), 1);
      this.final = weaveScreen(finished(four, this.share, TSL.screenCoordinate.xy), { format: "rgba8unorm", blend: "add src-alpha one-minus-src-alpha add one one-minus-src-alpha", where: this.path });
    } catch (error) { this.drop(); throw error; } finally { passes.sampled = old; }
  }
  want(name) { if (!this.wants.has(name)) { this.wants.add(name); ask(name, 1); } }
  layer(name, read) { this.want(name); const from = HELD[name], its = read(screenUV, from); its.sample = (uv) => read(vec2(uv), from); its.size = () => frameSize; return its; }
  read(name) { const value = this.given[name]; this.reads.set(name, JSON.stringify(value)); return value; }
  fits(spec) { const given = spec.params ?? {}; if (this.quality !== desk.quality) return false; for (const [name, had] of this.reads) if (JSON.stringify(given[name]) !== had) return false; return true; }
  write(spec) { this.spec = spec; this.version++; writeSeats(this.seats, this.given); }
  sampled(node) {
    if (node === this.scene) return node;
    this.hidden ??= new Map();
    let its = this.hidden.get(node);
    if (!its) { const into = new Target(this, "hidden " + this.hidden.size, {}); this.targets.set(into.name, into); its = this.pass(into, () => node); this.hidden.set(node, its); }
    return its;
  }
  pass(into, fn) {
    if (!(into instanceof Target)) throw new Error("ctx.pass wants what ctx.target gave");
    const at = into.depth ? vec3(screenUV, layerAt) : screenUV, out = fn(at);
    if (!out?.isNode) throw new Error("the pass of '" + into.name + "' gave back no colour");
    const its = weaveScreen(vec4(out), { format: into.format, where: this.path + " " + into.name });
    if (into.its) throw new Error("the target '" + into.name + "' is drawn by two passes");
    into.its = its; this.order.push(into);
    return into.read;
  }
  ctx() {
    const look = this, scene = (this.scene = sceneSeen(screenUV)), depth = rawDepth(screenUV), { liquid } = HELD;
    scene.sample = (uv) => sceneSeen(uv); depth.sample = (uv) => rawDepth(uv);
    const facing = (uv, options) => (options?.liquid ? liquidFacet(uv, liquid) : facetAt(uv));
    const ctx = {
      scene, depth, viewZ: sceneDepthAt(screenUV).negate(), viewZAt: (uv = screenUV, options) => (options?.liquid ? liquidMetres(uv, liquid) : sceneDepthAt(uv)).negate(), worldPosition: (uv = screenUV, options) => (options?.liquid ? liquidPoint(uv, liquid) : pointAt(uv)),
      normal: (uv = screenUV, options) => { if (!options?.shading) return facing(uv, options); look.want("normal"); const its = exact(uv, HELD.normal).toVar(); return its.w.greaterThan(0.5).select(its.xyz.normalize(), facing(uv, options)); },
      previousUv: (p) => beforeAt(vec3(p), clipBefore), skyVisibility: skyOpen,
      param: (name, fallback) => { const value = look.given[name] ?? fallback; if (value?.isNode) return value; if (typeof value === "string" && !isColour(value)) return look.read(name) ?? fallback; return seatOf(look.seats, () => look.given, name, fallback); },
      params: new Proxy({}, { get: (_, name) => (typeof name === "string" ? look.read(name) : undefined), has: (_, name) => look.read(name) !== undefined, ownKeys: () => { for (const name in look.given) look.read(name); return Reflect.ownKeys(look.given); }, getOwnPropertyDescriptor: (_, name) => (name in look.given ? { value: look.read(name), enumerable: true, configurable: true } : undefined) }),
      texture: (name, { wrap = "clamp" } = {}) => {
        const its = new THREE.Texture(); its.colorSpace = THREE.NoColorSpace; its.wrapS = its.wrapT = wrap === "repeat" ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping; its.minFilter = its.magFilter = THREE.LinearFilter; its.userData = { gpu: null };
        const size = uniform(new THREE.Vector2(1, 1)), picture = pictureOf(name, { flip: false, mips: false, where: look.path }), node = texture(its, screenUV), sample = node.sample.bind(node);
        look.held.push(picture, { drop: picture.onReady(({ texture: gpu }) => { its.userData.gpu = gpu; size.value.set(gpu.wide, gpu.high); }) });
        node.sample = (uv) => sample(wrap === "mirror" ? vec2(uv).mul(0.5).fract().mul(2).sub(1).abs().oneMinus() : uv);
        Object.defineProperty(node, "size", { value: size, configurable: true });
        return node;
      },
      target: (name, options) => { let its = look.targets.get(name); if (!its) look.targets.set(name, (its = new Target(look, name, options))); return its; },
      pass: (into, fn) => look.pass(into, fn), device: deviceNow(), quality: desk.quality, field: (name) => fieldNodes(name, () => pointAt(screenUV).xz),
    };
    Object.defineProperties(ctx, {
      velocity: { get: () => screenUV.sub(beforeAt(pointAt(screenUV), clipBefore)) },
      cube: { get: () => { look.want("cube"); const its = cubeAt(HELD.cube, rayAt(screenUV)); its.sample = (way) => cubeAt(HELD.cube, vec3(way)); return its; } },
      cover: { get: () => look.layer("cover", shareIn) }, data: { get: () => look.layer("data", exact) }, additive: { get: () => look.layer("additive", blended) },
    });
    return ctx;
  }
  get ready() { return this.final.program.ready && this.order.every(({ its }) => its.program.ready); }
  draw(behind, into, share) {
    this.share.value = share;
    for (const target of this.order) {
      const { its, depth } = target, picture = target.fit(), sign = this.version;
      if (depth && target.isFilled === sign && !its.readsView && !its.updates.length) continue;
      refresh(its, its.kind);
      const group = screenGroup(its, behind, targetDeep(), given);
      for (let layer = 0; layer < (depth || 1); layer++) drawPass({ camera: main.slot, own: slotOf([picture.wide, picture.high, depth ? (layer + 0.5) / depth : 0, 0]), colours: [{ id: picture.id, layer }], items: [plain(its.program, group)] });
      target.isFilled = sign;
    }
    refresh(this.final, this.final.kind);
    drawPass({ camera: main.slot, own: slotOf([desk.wide, desk.high, 0, 0]), colours: [{ id: into.id, load: share < 1 }], items: [plain(this.final.program, screenGroup(this.final, behind, targetDeep(), given))] });
  }
  drop() { for (const name of this.wants) ask(name, -1); this.wants.clear(); for (const target of this.targets.values()) target.drop(); if (this.final) dropScreen(this.final); for (const one of this.held) (typeof one === "function" ? one : one.drop)?.call?.(one); this.targets.clear(); this.order.length = 0; }
}
const targetDeep = () => target.bed ?? target.depth;

const SPAN = 128;
const heights = { users: false, node: null, middle: uniform(new THREE.Vector3()), data: null, texture: null, at: 0, x: NaN, z: NaN, next: [0, 0], version: -1, place: null };
heights.hold = new THREE.Texture(); heights.hold.type = THREE.FloatType; heights.hold.minFilter = heights.hold.magFilter = THREE.NearestFilter; heights.hold.userData = { gpu: null }; heights.node = texture(heights.hold);
export const skyOpen = (p, n = vec3(0)) => { heights.users = true; return skyMap(vec3(p), vec3(n), heights.node, heights.middle); };
function stepHeights(budget) {
  const ground = desk.world.lots?.get(desk.place)?.ground, x = Math.round(main.eye[0] / 16) * 16, z = Math.round(main.eye[2] / 16) * 16, version = ground?.version ?? 0;
  if (!heights.texture) { heights.data = new Float32Array(4 * SPAN * SPAN).fill(-1e9); heights.texture = new Texture({ wide: SPAN, high: SPAN, format: "rgba32float" }); heights.texture.write(heights.data, { row: 16 * SPAN }); heights.hold.userData.gpu = heights.texture; heights.at = SPAN * SPAN; }
  if (!ground || ground.kind === "off") return;
  if (heights.at >= SPAN * SPAN) { if (heights.x === x && heights.z === z && heights.version === version && heights.place === desk.place) return; heights.at = 0; heights.next = [x, z]; heights.version = version; heights.place = desk.place; }
  do { for (let k = 0; k < SPAN && heights.at < SPAN * SPAN; k++, heights.at++) heights.data[4 * heights.at] = ground.heightAt(heights.next[0] + (heights.at % SPAN) - SPAN / 2 + 0.5, heights.next[1] + Math.floor(heights.at / SPAN) - SPAN / 2 + 0.5) ?? -1e9; } while (heights.at < SPAN * SPAN && budget.has());
  if (heights.at < SPAN * SPAN) return;
  [heights.x, heights.z] = heights.next; heights.middle.value.set(heights.x, heights.z, 0); heights.texture.write(heights.data, { row: 16 * SPAN });
}

class Slot {
  constructor() { this.look = null; this.path = ""; this.asked = 0; this.share = 0; this.want = 0; this.fade = 0; }
  put(spec, whole = 1, fade = 0) {
    const path = spec?.script ?? "";
    this.want = path ? whole : 0; this.fade = fade;
    if (!path) { if (!fade) this.clear(); return; }
    if (this.path === path && this.look && this.look.fits(spec)) { this.look.write(spec); return; }
    const asked = ++this.asked, its = moduleOf(path), make = (module) => { if (asked !== this.asked) return; try { const made = new Look(module, path, spec); this.look?.drop(); this.look = made; if (!fade) this.share = whole; } catch (error) { tell(error, path); } };
    this.path = path;
    if (its.module) make(its.module); else its.ready.then(make, (error) => tell(error, path));
  }
  step(dt) { if (this.share !== this.want) { const by = this.fade > 0 ? dt / this.fade : 1; this.share = this.want > this.share ? Math.min(this.want, this.share + by) : Math.max(this.want, this.share - by); } if (this.want === 0 && this.share === 0 && this.look) this.clear(); }
  clear() { this.asked++; this.look?.drop(); this.look = null; this.path = ""; this.share = this.want = 0; }
}
const ofPlace = new Slot(), ofPlayer = new Slot(), ends = new Map();
let isStale = true, spec = null, own = null;
const atmosphereOf = () => desk.world?.placeRow?.(desk.place)?.data.atmosphere ?? null;
const scriptIn = (entry) => (typeof entry === "string" ? { script: entry } : typeof entry?.look === "string" ? { ...entry, script: entry.look } : entry?.look?.script ? { ...entry, ...entry.look } : entry?.script ? entry : null);
function ownLook() {
  const list = desk.world?.localPlayer?.()?.data.look, now = performance.now() / 1000;
  let best = null;
  if (Array.isArray(list)) for (const entry of list) {
    if (!entry) continue;
    const key = entry.id ?? entry;
    if (entry.duration > 0) { if (!ends.has(key)) ends.set(key, now + entry.duration); if (ends.get(key) <= now) continue; }
    if (!best || (entry.priority ?? 0) >= (best.priority ?? 0)) best = entry;
  } else if (list) best = list;
  return best;
}
function resolve() {
  isStale = false;
  spec = atmosphereOf()?.look ?? null;
  ofPlace.put(spec);
  const entry = (own = ownLook()), its = entry ? scriptIn(entry) : null;
  if (its) ofPlayer.put(its, Math.min(1, entry.intensity ?? 1), entry.fade ?? 0); else ofPlayer.put(null, 0, ofPlayer.fade);
  if (desk.canvas?.style) desk.canvas.style.imageRendering = spec?.filter === "pixel" ? "pixelated" : "";
}
watchers.push((row, path) => { if ((row.kind === "place" && row.id === desk.place && path.startsWith("atmosphere")) || (row.kind === "player" && path.startsWith("look"))) isStale = true; });

const MOST_MIPS = 6;
const held = { bloom: null, toned: null, last: null, groups: new Map() };
const programs = {};
const programOf = (name, state, words) => (programs[name] ??= screenProgram(state, words, "the picture's " + name + " pass"));
const groupFor = (name, program, rows, gen) => { const had = held.groups.get(name); if (had?.gen === gen && had.program === program) return had.id; const id = makeGroup(program, rows, had?.id); held.groups.set(name, { id, gen, program }); return id; };
const fitted = (key, format) => { if (!held[key]) held[key] = new Texture({ wide: desk.wide, high: desk.high, format }); else held[key].fit(desk.wide, desk.high); return held[key]; };

function drawBloom(hdr, radius, threshold) {
  const wide = Math.max(1, desk.wide >> 1), high = Math.max(1, desk.high >> 1), mips = Math.max(1, Math.min(MOST_MIPS, mipsOf(wide, high) - 2));
  if (!held.bloom) held.bloom = new Texture({ wide, high, mips, format: MAIN_FORMAT }); else if (held.bloom.wide !== wide || held.bloom.high !== high) held.bloom.make({ wide, high, mips });
  const { bloom } = held, first = programOf("bright", STATES.one, BRIGHT), down = programOf("down", STATES.one, DOWN), up = programOf("up", STATES.up, UP);
  if (!first.ready || !down.ready || !up.ready) return false;
  const at = (mip) => [1 / Math.max(1, wide >> mip), 1 / Math.max(1, high >> mip)];
  drawPass({ own: slotOf([1 / desk.wide, 1 / desk.high, threshold]), colours: [{ id: bloom.id, mip: 0 }], items: [plain(first, groupFor("bright", first, [viewRow(0, hdr)], hdr.gen))] });
  for (let mip = 1; mip < bloom.mips; mip++) drawPass({ own: slotOf(at(mip - 1)), colours: [{ id: bloom.id, mip }], items: [plain(down, groupFor("down" + mip, down, [viewRow(0, bloom, "2d", mip - 1, 1)], bloom.gen))] });
  for (let mip = bloom.mips - 2; mip >= 0; mip--) drawPass({ own: slotOf([...at(mip + 1), radius]), colours: [{ id: bloom.id, mip, load: true }], items: [plain(up, groupFor("up" + mip, up, [viewRow(0, bloom, "2d", mip + 1, 1)], bloom.gen))] });
  return true;
}

const MARKS = " marks", MOST_MARKS = 8, STYLES = { outline: [2, 0, 0], glow: [16, 1, 8], pulse: [16, 2, 8], xray: [1.5, 3, 4] };
export const RINGS = COMMON + RAYS + ENCODE + `struct Style { colour: vec4f, facts: vec4f }
@group(1) @binding(0) var marks_: texture_2d<f32>;
@group(1) @binding(1) var deep_: texture_depth_2d;
@group(1) @binding(2) var<uniform> styles: array<Style, 8>;
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let most = vec2i(textureDimensions(marks_)) - 1; let here = i32(textureLoad(marks_, vec2i(p.xy), 0).r + 0.5); var out_ = vec4f(0.0);
  for (var g = 0; g < i32(pass_.a.x); g++) {
    if (here == g + 1) { continue; } let its = styles[g]; let wide = max(its.facts.x * camera.size.y / 1080.0, 1.0); var strong = 0.0;
    for (var ring = 1; ring <= 3; ring++) { let r = wide * f32(ring) / 3.0; for (var k = 0; k < 16; k++) { let turn = (f32(k) + 0.5 * f32(ring)) * 0.39269908; let at = clamp(vec2i(p.xy + vec2f(cos(turn), sin(turn)) * r), vec2i(0), most); let mark = textureLoad(marks_, at, 0); if (i32(mark.r + 0.5) != g + 1) { continue; } let d = view_metres(textureLoad(deep_, at, 0)); let is_seen = mark.g <= d * 1.01 + 0.05; if (is_seen == (its.facts.y == 3.0)) { continue; } let fall = 1.0 - (f32(ring) - 1.0) / 3.0; strong = max(strong, select(1.0, fall * fall, its.facts.y == 1.0 || its.facts.y == 2.0)); } }
    if (its.facts.y == 2.0) { strong *= 0.6 + 0.4 * sin(camera.eye.w * 5.0); } if (its.facts.y == 3.0) { strong *= 0.5; }
    let share = strong * its.colour.a; let c = its.colour.rgb * (1.0 + its.facts.z * 0.05); out_ = vec4f(mix(out_.rgb, c, share), out_.a + share * (1.0 - out_.a)); }
  if (out_.a <= 0.0) { discard; } let c = clamp(out_.rgb, vec3f(0.0), vec3f(1.0)); return vec4f(select(c, encoded(c), pass_.a.y > 0.0), out_.a);
}`;
export const RING_STATE = (format) => "bind 1 0 2 texture f32 2d\nbind 1 1 2 texture depth 2d\nbind 1 2 2 uniform\ntarget " + format + " 15 add src-alpha one-minus-src-alpha add zero one";
const marks = new Map(), markWears = [], styles = new Float32Array(MOST_MARKS * 8);
const marked = { styles: [], buffer: null, mask: null, view: null };
const aheadOf = wgslFn("fn mark_metres(p: vec3<f32>) -> f32 { return dot(p - camera.eye.xyz, camera.ahead.xyz); }");
export function markMaterial(k) { const m = new Painted(); m.unlit = true; m.fog = false; m.side = THREE.DoubleSide; m.colorNode = vec3(k + 1, aheadOf(TSL.positionWorld), 0); return m; }
const wearOf = (k) => (markWears[k] ??= new Wear(new Kind("mark " + k, { material: markMaterial(k), shades: false, write: false, test: false, where: "a highlight" })));
const thingsOf = (shown) => { const out = []; for (const part of shown?.parts.values() ?? []) { if (part.things instanceof Things) out.push(part.things); for (const piece of part.pieces ?? []) if (piece.things instanceof Things) out.push(piece.things); } return out; };
class Twin {
  constructor(from, wear) { this.from = from; this.wear = wear; this.things = new Things(1); this.at = -1; this.many = 0; this.mesh = null; this.follow(); }
  follow() {
    const { from, things } = this, mesh = from.set?.mesh ?? null;
    if (this.at === from.at && this.many === from.count && this.mesh === mesh) return;
    this.at = from.at; this.many = from.count; this.mesh = mesh;
    things.block(0, from.at - things.at, from.count); things.flag(UNCULLED, true); things.wear(mesh, this.wear, { place: MARKS });
  }
  drop() { this.things.drop(); }
}
export function highlightSet(row, { color = "#ffffff", style = "outline", duration = 0, width, intensity } = {}) {
  const its = STYLES[style];
  if (!its) { tell(new Error("no highlight style '" + style + "'"), "highlightSet"); return; }
  highlightClear(row);
  const [r, g, b, a = 1] = readColour(color);
  marks.set(row.num, { row, style: [r, g, b, a, width ?? its[0], its[1], intensity ?? its[2], 0], left: duration > 0 ? duration : Infinity, twins: null, group: -1 });
}
export function highlightClear(row) { const its = marks.get(row.num); if (!its) return; for (const twin of its.twins ?? []) twin.drop(); marks.delete(row.num); }
export const highlighted = marks;
function stepMarks(dt) {
  if (!marks.size) return;
  marked.styles.length = 0;
  for (const [num, its] of marks) {
    its.left -= dt;
    if (its.left <= 0 || !its.row.alive) { highlightClear(its.row); continue; }
    let group = marked.styles.findIndex((one) => one.every((value, k) => value === its.style[k]));
    if (group < 0) { if (marked.styles.length === MOST_MARKS) { tell(new Error("more than " + MOST_MARKS + " kinds of highlight at once"), "highlightSet"); group = 0; } else group = marked.styles.push(its.style) - 1; }
    const sources = thingsOf(shown[num]);
    if (its.group !== group || its.twins?.length !== sources.length || its.twins.some((twin, k) => twin.from !== sources[k])) { for (const twin of its.twins ?? []) twin.drop(); its.group = group; its.twins = sources.map((from) => new Twin(from, wearOf(group))); } else for (const twin of its.twins) twin.follow();
  }
  marked.styles.forEach((one, k) => styles.set(one, 8 * k));
}
function drawMarks(into, depth, encodes) {
  if (!marks.size || !marked.styles.length) return;
  const { engine } = desk, program = programOf("rings " + into.format, RING_STATE(into.format), RINGS);
  engine.draw_submit();
  begin();
  const lists = choose({ __proto__: main, place: MARKS, small: 0 }, { isFlat: main.isFlat });
  sendLines(); send(); freshen(); moved.main++;
  marked.buffer ??= new Buffer(styles.byteLength); marked.buffer.write(0, styles);
  const mask = fitted("mask", MAIN_FORMAT);
  engine.draw_begin(false);
  drawPass({ camera: main.slot, colours: [{ id: mask.id }], depth: { id: depth.id, load: true }, items: itemsOf(lists.solid) });
  if (program.ready) drawPass({ camera: main.slot, own: slotOf([marked.styles.length, encodes ? 1 : 0]), colours: [{ id: into.id, load: true }], items: [plain(program, groupFor("rings" + into.format, program, [viewRow(0, mask), viewRow(1, depth), bufferRow(2, marked.buffer)], mask.gen + "," + depth.gen + "," + marked.buffer.gen))] });
}

const adders = new Map(), added = [];
export const onlyAdding = (words) => { const its = words.replace("if (blend == 1u) {", "if (blend != 1u) { discard; } if (blend == 1u) {"); if (its === words) throw new Error("the particles' shader says nowhere which of them add light"); return its; };
function adderOf(program) {
  let its = adders.get(program);
  if (!its) for (const [key, known] of allPrograms()) if (known === program) { adders.set(program, (its = makeProgram(key.slice(0, -program.words.length - 2), onlyAdding(program.words), "the light that particles add"))); break; }
  return its;
}
function addedParticles(items) {
  for (const batch of batches.values()) { if (batch.way !== "over") continue; const item = batch.item(), program = item ? adderOf(batch.program) : null; if (program?.ready) { item[1] = program.id; items.push(item); } }
}
function drawLayers(lists, glass, view) {
  const depth = { id: target.depth.id, load: true };
  for (const name in LAYERS) {
    if (!asks[name]) continue;
    const into = (given[name] = fitted(name, MAIN_FORMAT));
    added.length = 0;
    const list = lists?.get(name);
    if (list) added.push(...itemsOf(list.solid), ...itemsOf(list.glass));
    if (name === "cover") added.push(...(glass ?? []));
    if (name === "additive") { if (view.isFlat) added.length = 0; else addedParticles(added); }
    drawPass({ camera: view.slot, colours: [{ id: into.id }], depth, items: added });
  }
  given.liquid = target.depth; given.cube = cube.texture ?? shared.blankRound;
}
const fault = { cube: "" }, slow = { share: 0 }, SLOWS_IN = 0.25;
function stepCube() {
  if (!asks.cube) { if (cube.texture) dropCube(); return; }
  const program = programOf("final 16", STATES.final(MAIN_FORMAT), FINAL), tone = TONES[spec?.toneMapping ?? "aces"] ?? 0;
  if (!program.ready || !shared.scene) return;
  try {
    drawCube((ofPlace.look?.wants.has("cube") ? ofPlace : ofPlayer).look?.spec.cube ?? null, (eye, { hdr, depth }, into, layer) => drawPass({ camera: eye.slot, own: slotOf([0, 1, tone]), colours: [{ id: into.id, layer }], items: [plain(program, groupFor("cube", program, [viewRow(0, hdr), viewRow(1, shared.blank, "2d", 0, 1), viewRow(2, depth)], hdr.id + "," + hdr.gen + "," + depth.gen))] }));
    fault.cube = "";
  } catch (error) { if (fault.cube !== error.message) { fault.cube = error.message; tell(error, "atmosphere.look.cube"); } }
}
export const wantsSmooth = () => spec?.filter !== "pixel" && desk.quality !== "low" && desk.page?.settings?.jaggies !== true && graphicsNow().antialias !== false && !desk.isGrid;
export const post = {
  before(dt, alpha, budget) {
    if (isStale || own?.duration > 0) resolve();
    ofPlayer.step(dt);
    if (ofPlace.look && ofPlace.look.quality !== desk.quality) isStale = true;
    if (heights.users) stepHeights(budget);
    stepMarks(dt);
    stepCube();
    slow.share = desk.world?.slowed?.grade === true ? Math.min(1, slow.share + dt / SLOWS_IN) : Math.max(0, slow.share - dt / SLOWS_IN);
  },
  enter() { isStale = true; clipSeen = false; ofPlace.clear(); },
  after(frame, view, lists, glass) {
    const { hdr, depth, shown: screen } = frame, params = spec?.params ?? {}, strength = +(params.bloomStrength ?? (desk.quality === "low" ? 0 : 0.15)), first = programOf("final 8", STATES.final("rgba8unorm"), FINAL), wide = programOf("final 16", STATES.final(MAIN_FORMAT), FINAL);
    if (!first.ready || !wide.ready) return;
    const glows = strength > 0 && drawBloom(hdr, Math.min(0.95, +(params.bloomRadius ?? 0.6)), Math.max(0.01, +(params.bloomThreshold ?? 1)));
    const place = ofPlace.look?.ready ? ofPlace.look : null, player = ofPlayer.look?.ready && ofPlayer.share > 0 ? ofPlayer.look : null, looks = place || player, smooth = wantsSmooth() ? programOf("smooth", STATES.smooth, SMOOTH) : null, isSmooth = smooth?.ready === true;
    const into = isSmooth ? fitted("last", "rgba8unorm") : screen, toned = looks ? fitted("toned", MAIN_FORMAT) : into, program = looks ? wide : first, tone = TONES[spec?.toneMapping ?? "aces"];
    if (tone === undefined) tell(new Error("no tone mapping '" + spec.toneMapping + "'"), "atmosphere.look.toneMapping");
    const bloom = held.bloom ?? shared.blank, group = groupFor(looks ? "final 16" : "final 8", program, [viewRow(0, hdr), viewRow(1, bloom, "2d", 0, 1), viewRow(2, depth)], hdr.gen + "," + bloom.gen + "," + bloom.id + "," + depth.gen);
    drawPass({ camera: view.slot, own: slotOf([glows ? strength : 0, 1, (tone ?? 0) + 16 * Math.round(64 * slow.share), looks ? 0 : 1, under.colour[0], under.colour[1], under.colour[2], under.on ? under.visibility : 0, under.level, under.scatter, under.distortion, under.light]), colours: [{ id: toned.id }], items: [plain(program, group)] });
    drawMarks(toned, depth, !looks);
    if (looks) {
      drawLayers(lists, glass, view);
      if (!clipSeen) clipBefore.value.copy(view.clip);
      if (place && !(player && ofPlayer.share >= 1)) place.draw(toned, into, 1); else if (player && ofPlayer.share < 1) copyInto(toned, into);
      if (player) player.draw(toned, into, ofPlayer.share);
    }
    if (isSmooth) drawPass({ own: slotOf([1 / desk.wide, 1 / desk.high]), colours: [{ id: screen.id }], items: [plain(smooth, groupFor("smooth", smooth, [viewRow(0, into)], into.gen))] });
    clipBefore.value.copy(view.clip); clipSeen = true;
  },
  end() { ofPlace.clear(); ofPlayer.clear(); dropCube(); dropRooms(); },
};
export const COPY = COMMON + ENCODE + FROM + "@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { return vec4f(grained(textureLoad(from_, vec2i(p.xy), 0).rgb, p.xy), 1.0); }";
function copyInto(from, into) { const program = programOf("copy", STATES.smooth, COPY); if (program.ready) drawPass({ own: slotOf([0]), colours: [{ id: into.id }], items: [plain(program, groupFor("copy", program, [viewRow(0, from)], from.gen))] }); }
export { Look as LookOf, clipBefore };
