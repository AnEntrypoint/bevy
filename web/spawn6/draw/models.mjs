import { desk, tell } from "./desk.mjs";
import * as THREE from "./three.mjs";
import { Matrix4 } from "./view.mjs";
import { Texture, mipsOf } from "./gpu.mjs";
import { Mesh, normalsOf, boxOf } from "./meshes.mjs";
import { Things, SHADES, moved } from "./things.mjs";
import { Kind, Look, looked, wired } from "./materials.mjs";
import { Painted } from "./painted.mjs";
import { maker, where, watchers, shown as rowsShown } from "./rows.mjs";
import { dressOf, makeSampled, isSee } from "./dress.mjs";
import { inkOf, inkBend, flatInk, writeInk } from "./ink.mjs";
import { media, rolls } from "./pictures.mjs";
import { readColour } from "./colour.mjs";
import { kitOf, packedView, unpackView, unpackFaces, unpackPicture, PACKED_FACES, PACKED_VIEWS } from "../../spawn/draw/unpack.mjs";
import { Skeleton, Clip, library, joined, undone, paceOf, nearest, warnOnce } from "./clips.mjs";
import { Rig, rests, runRigs, sendBones, onChange, attach, settleChildren, tellModel, skinned, sizeOf, socket, bodyOf, skeleton, boneNames, morphNames, clipNames, clipLength, posed, onModel } from "./pose.mjs";

const { TSL } = THREE, { uv, vec2, vec3, float, attribute, normalMap, positionLocal, normalLocal } = TSL;
export { socket, bodyOf, skeleton, boneNames, morphNames, clipNames, clipLength, posed, onModel };
export const fetching = { async bytes(address) { const got = await fetch(address); if (!got.ok) throw new Error("HTTP " + got.status); return new Uint8Array(await got.arrayBuffer()); } };

const KNOWN = new Set(["KHR_mesh_quantization", "KHR_texture_basisu", "KHR_texture_transform", "KHR_materials_unlit", "KHR_materials_emissive_strength", "KHR_materials_specular", "KHR_materials_ior", "KHR_materials_clearcoat", "KHR_materials_sheen", "KHR_materials_transmission", "KHR_materials_volume", "KHR_materials_iridescence", "KHR_materials_anisotropy", "KHR_materials_dispersion", "KHR_materials_diffuse_transmission", "KHR_materials_pbrSpecularGlossiness", "KHR_materials_variants", "KHR_lights_punctual", "KHR_node_visibility", "EXT_texture_webp", "EXT_mesh_gpu_instancing", PACKED_FACES, ...PACKED_VIEWS]);
const KINDS = { 5120: Int8Array, 5121: Uint8Array, 5122: Int16Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array }, WIDE = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 }, FULL = { 5120: 127, 5121: 255, 5122: 32767, 5123: 65535 };

export async function opened(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (bytes.length < 20 || view.getUint32(0, true) !== 0x46546c67) throw new Error("it is no .glb file");
  if (view.getUint32(4, true) !== 2) throw new Error("it is a glTF of version " + view.getUint32(4, true) + "; version 2 is read");
  const long = view.getUint32(12, true), json = JSON.parse(new TextDecoder().decode(bytes.subarray(20, 20 + long))), bin = 28 + long <= bytes.length ? bytes.subarray(28 + long, 28 + long + view.getUint32(20 + long, true)) : new Uint8Array(0);
  for (const name of json.extensionsRequired ?? []) if (!KNOWN.has(name)) throw new Error("it needs " + name + ", which is not read here");
  if ((json.buffers ?? []).some((buffer) => buffer.uri !== undefined)) throw new Error("it keeps its bytes in another file; a .glb holds them itself");
  const kit = await kitOf(json), taken = new Map(), cut = (v) => bin.subarray(v.byteOffset ?? 0, (v.byteOffset ?? 0) + v.byteLength);
  const part = (i) => { const v = json.bufferViews[i], its = packedView(v); if (!its) return cut(v); if (!taken.has(i)) taken.set(i, unpackView(kit.meshopt, its, cut(its))); return taken.get(i); };
  const cellsOf = (from, offset, Type, count) => { const at = from.byteOffset + offset, size = Type.BYTES_PER_ELEMENT; return at % size ? new Type(from.slice(offset, offset + count * size).buffer) : new Type(from.buffer, at, count); };
  const accessor = (i) => {
    const a = json.accessors[i], Type = KINDS[a.componentType], wide = WIDE[a.type], size = Type.BYTES_PER_ELEMENT, full = a.normalized ? FULL[a.componentType] : 0, out = new Float32Array(a.count * wide);
    if (!wide) throw new Error("it holds numbers of the kind " + a.type + ", which is not read here");
    const put = (value) => (full ? Math.max(-1, value / full) : value);
    if (a.bufferView !== undefined && a.count) { const stride = (json.bufferViews[a.bufferView].byteStride ?? wide * size) / size, cells = cellsOf(part(a.bufferView), a.byteOffset ?? 0, Type, (a.count - 1) * stride + wide); for (let n = 0; n < a.count; n++) for (let k = 0; k < wide; k++) out[n * wide + k] = put(cells[n * stride + k]); }
    if (a.sparse) { const { indices, values, count } = a.sparse, seats = cellsOf(part(indices.bufferView), indices.byteOffset ?? 0, KINDS[indices.componentType], count), cells = cellsOf(part(values.bufferView), values.byteOffset ?? 0, Type, count * wide); for (let n = 0; n < count; n++) for (let k = 0; k < wide; k++) out[seats[n] * wide + k] = put(cells[n * wide + k]); }
    return out;
  };
  const faces = (p) => { const its = p.extensions?.[PACKED_FACES]; if (!its) return null; const wanted = {}; for (const [name, id] of Object.entries(its.attributes)) { const a = json.accessors[p.attributes[name]]; wanted[name] = { id, full: a?.normalized ? FULL[a.componentType] : 0 }; } return unpackFaces(kit.draco, part(its.bufferView), wanted); };
  return { json, part, accessor, faces };
}

const decomposed = new Matrix4(), feet3 = new THREE.Vector3(), turn4 = new THREE.Quaternion(), size3 = new THREE.Vector3();
function nodesOf(json) {
  const nodes = json.nodes ?? [], parents = new Int32Array(nodes.length).fill(-1), order = [], seat = new Map(), names = new Set();
  nodes.forEach((node, i) => { for (const child of node.children ?? []) parents[child] = i; });
  const roots = json.scenes?.[json.scene ?? 0]?.nodes ?? nodes.map((_, i) => i).filter((i) => parents[i] < 0), stack = [...roots].reverse();
  while (stack.length) { const i = stack.pop(); if (seat.has(i)) continue; seat.set(i, order.length); order.push(i); stack.push(...[...(nodes[i].children ?? [])].reverse()); }
  const list = order.map((i) => {
    const node = nodes[i];
    let feet = node.translation, turn = node.rotation, size = node.scale, name = node.name ?? "node " + i;
    if (node.matrix) { decomposed.fromArray(node.matrix).decompose(feet3, turn4, size3); feet = feet3.toArray(); turn = turn4.toArray(); size = size3.toArray(); }
    while (names.has(name)) name += "_";
    names.add(name);
    return { name, parent: parents[i] < 0 || !seat.has(parents[i]) ? -1 : seat.get(parents[i]), feet, turn, size };
  });
  return { list, order, seat };
}

export function clipsIn(file) {
  const { json, accessor, seat, skeleton: source, morphsOf } = file, reads = new Map(), read = (i) => { if (!reads.has(i)) reads.set(i, accessor(i)); return reads.get(i); };
  return (json.animations ?? []).map((animation, k) => {
    const tracks = [];
    let duration = 0;
    for (const { sampler, target } of animation.channels) {
      const at = seat.get(target.node), kind = { rotation: "turn", translation: "feet", scale: "size", weights: "morph" }[target.path], { input, output, interpolation = "LINEAR" } = animation.samplers[sampler];
      if (at === undefined || !kind) continue;
      let times = read(input), values = read(output);
      const wide = kind === "turn" ? 4 : kind === "morph" ? values.length / times.length / (interpolation === "CUBICSPLINE" ? 3 : 1) : 3;
      if (!times.length) continue;
      duration = Math.max(duration, times[times.length - 1]);
      if (interpolation === "CUBICSPLINE") [times, values] = straightened(times, values, wide);
      if (kind !== "morph") { tracks.push({ at, bone: source.names[at], kind, times, values: Float32Array.from(values), step: interpolation === "STEP" }); continue; }
      (morphsOf.get(at) ?? []).forEach((name, m) => { const own = new Float32Array(times.length); for (let n = 0; n < own.length; n++) own[n] = values[n * wide + m]; tracks.push({ at, bone: name, kind, times, values: own, step: interpolation === "STEP" }); });
    }
    return new Clip({ name: animation.name ?? "clip " + k, duration, tracks, source });
  });
}
function straightened(times, values, wide) {
  const end = times[times.length - 1], start = times[0], many = Math.max(2, Math.ceil((end - start) * 30) + 1), at = Float32Array.from({ length: many }, (_, k) => start + ((end - start) * k) / (many - 1)), out = new Float32Array(many * wide);
  let i = 0;
  for (let k = 0; k < many; k++) {
    while (i < times.length - 2 && times[i + 1] <= at[k]) i++;
    const j = Math.min(i + 1, times.length - 1), gap = times[j] - times[i] || 1, s = Math.min(1, (at[k] - times[i]) / gap), s2 = s * s, s3 = s2 * s;
    for (let e = 0; e < wide; e++) out[k * wide + e] = (2 * s3 - 3 * s2 + 1) * values[(3 * i + 1) * wide + e] + (s3 - 2 * s2 + s) * gap * values[(3 * i + 2) * wide + e] + (3 * s2 - 2 * s3) * values[(3 * j + 1) * wide + e] + (s3 - s2) * gap * values[3 * j * wide + e];
    if (wide === 4) { const long = Math.hypot(...out.subarray(4 * k, 4 * k + 4)) || 1; for (let e = 0; e < 4; e++) out[4 * k + e] /= long; }
  }
  return [at, out];
}

const WHOLE = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
const detOf = (m, i = 0) => m[i] * (m[i + 5] * m[i + 10] - m[i + 6] * m[i + 9]) - m[i + 1] * (m[i + 4] * m[i + 10] - m[i + 6] * m[i + 8]) + m[i + 2] * (m[i + 4] * m[i + 9] - m[i + 5] * m[i + 8]);
const rowsOf = (m, i) => { const out = new Float32Array(12); for (let r = 0; r < 3; r++) for (let c = 0; c < 4; c++) out[4 * r + c] = m[i + 4 * c + r]; return out; };
const moveAll = (m, points, isWay) => { const under = isWay ? undone(m) : null; for (let i = 0; i < points.length; i += 3) { const x = points[i], y = points[i + 1], z = points[i + 2]; if (isWay) { const a = under[0] * x + under[4] * y + under[8] * z, b = under[1] * x + under[5] * y + under[9] * z, c = under[2] * x + under[6] * y + under[10] * z, long = Math.hypot(a, b, c) || 1; points[i] = a / long; points[i + 1] = b / long; points[i + 2] = c / long; } else { points[i] = m[0] * x + m[1] * y + m[2] * z + m[3]; points[i + 1] = m[4] * x + m[5] * y + m[6] * z + m[7]; points[i + 2] = m[8] * x + m[9] * y + m[10] * z + m[11]; } } return points; };
const turnAll = (m, ways) => { for (let i = 0; i < ways.length; i += 3) { const x = ways[i], y = ways[i + 1], z = ways[i + 2]; ways[i] = m[0] * x + m[1] * y + m[2] * z; ways[i + 1] = m[4] * x + m[5] * y + m[6] * z; ways[i + 2] = m[8] * x + m[9] * y + m[10] * z; } return ways; };
const spread = (values, index, wide) => { const out = new Float32Array(index.length * wide); for (let i = 0; i < index.length; i++) for (let k = 0; k < wide; k++) out[i * wide + k] = values[index[i] * wide + k]; return out; };
const cornersOf = (index, mode) => { if (mode === 4) return Uint32Array.from(index); const out = []; for (let k = 2; k < index.length; k++) if (mode === 5) out.push(index[k - 2 + (k & 1)], index[k - 1 - (k & 1)], index[k]); else out.push(index[0], index[k - 1], index[k]); return Uint32Array.from(out); };

function* sectionsOf(file) {
  const { json, accessor, faces, order, skeleton: its, isRigged } = file, entries = new Map(), nodes = [], inverses = [], sections = [];
  const entry = (key, node, inverse) => { let at = entries.get(key); if (at === undefined) { at = nodes.length; entries.set(key, at); nodes.push(node); inverses.push(inverse); } return at; };
  for (let at = 0; at < order.length; at++) {
    const node = json.nodes[order[at]];
    if (node.mesh === undefined || node.extensions?.KHR_node_visibility?.visible === false) continue;
    const mesh = json.meshes[node.mesh], skin = node.skin === undefined ? null : json.skins[node.skin], bound = skin && skin.inverseBindMatrices !== undefined ? accessor(skin.inverseBindMatrices) : null;
    const seats = skin?.joints.map((joint, k) => entry("s" + node.skin + "," + k, file.seat.get(joint) ?? 0, bound ? rowsOf(bound, 16 * k) : Float32Array.from(WHOLE)));
    const many = node.extensions?.EXT_mesh_gpu_instancing?.attributes, copies = many ? copiesOf(many, accessor) : [null];
    for (let k = 0; k < mesh.primitives.length; k++) {
      const p = mesh.primitives[k], mode = p.mode ?? 4;
      if (mode < 4) { tell(new Error("the points or lines in '" + (mesh.name ?? node.name) + "' are not drawn"), file.name); continue; }
      const packed = faces(p), read = (name) => (p.attributes[name] === undefined ? null : packed?.attributes[name] ?? accessor(p.attributes[name])), positions = read("POSITION");
      if (!positions) continue;
      const count = positions.length / 3, colours = read("COLOR_0"), across = colours ? colours.length / count : 0;
      const one = { positions, normals: read("NORMAL"), uvs: read("TEXCOORD_0"), uvs1: read("TEXCOORD_1"), colours: colours && (across === 4 ? colours : Float32Array.from({ length: 4 * count }, (_, i) => (i % 4 === 3 ? 1 : colours[(i >> 2) * across + (i % 4)]))), joints: skin ? read("JOINTS_0") : null, weights: skin ? read("WEIGHTS_0") : null, indices: packed ? packed.index : cornersOf(p.indices === undefined ? Uint32Array.from({ length: count }, (_, i) => i) : accessor(p.indices), mode), targets: (p.targets ?? []).map((target) => ({ positions: target.POSITION === undefined ? null : accessor(target.POSITION), normals: target.NORMAL === undefined ? null : accessor(target.NORMAL) })) };
      if (!one.normals) { const { indices } = one; for (const [name, wide] of [["positions", 3], ["uvs", 2], ["uvs1", 2], ["colours", 4], ["joints", 4], ["weights", 4]]) if (one[name]) one[name] = spread(one[name], indices, wide); for (const target of one.targets) { if (target.positions) target.positions = spread(target.positions, indices, 3); target.normals = null; } one.indices = Uint32Array.from(indices, (_, i) => i); one.normals = normalsOf(one.positions, null); }
      const has = one.positions.length / 3;
      if (one.weights) { const own = new Uint16Array(4 * has); for (let v = 0; v < has; v++) { let sum = 0; for (let e = 0; e < 4; e++) sum += one.weights[4 * v + e]; for (let e = 0; e < 4; e++) { own[4 * v + e] = seats[one.joints[4 * v + e]] ?? 0; one.weights[4 * v + e] = sum > 0 ? one.weights[4 * v + e] / sum : e ? 0 : 1; } } one.joints = own; } else if (isRigged) { const seatOf = entry("n" + at, at, Float32Array.from(WHOLE)); one.joints = new Uint16Array(4 * has); one.weights = new Float32Array(4 * has); for (let v = 0; v < has; v++) { one.joints[4 * v] = seatOf; one.weights[4 * v] = 1; } }
      for (const copy of copies) {
        const its1 = copies.length > 1 || copy ? { ...one, positions: Float32Array.from(one.positions), normals: Float32Array.from(one.normals), indices: Uint32Array.from(one.indices) } : one, own = joined(new Float32Array(12), 0, its.world, 12 * at, copy ?? WHOLE, 0);
        if (!isRigged) { moveAll(own, its1.positions, false); moveAll(own, its1.normals, true); for (const target of its1.targets) { if (target.positions) turnAll(own, target.positions); if (target.normals) turnAll(own, target.normals); } } else if (copy) { moveAll(copy, its1.positions, false); moveAll(copy, its1.normals, true); }
        if (!skin && detOf(own) < 0) for (let i = 0; i < its1.indices.length; i += 3) { const b = its1.indices[i + 1]; its1.indices[i + 1] = its1.indices[i + 2]; its1.indices[i + 2] = b; }
        sections.push({ ...its1, material: p.material ?? -1, node: file.skeleton.names[at], mesh: mesh.name ?? "", names: file.morphsOf.get(at) ?? [] });
      }
      yield;
    }
  }
  const inverse = new Float32Array(12 * inverses.length);
  inverses.forEach((one, k) => inverse.set(one, 12 * k));
  file.entries = { nodes: Uint16Array.from(nodes), inverse };
  return sections;
}
function copiesOf(attributes, accessor) {
  const feet = attributes.TRANSLATION === undefined ? null : accessor(attributes.TRANSLATION), turn = attributes.ROTATION === undefined ? null : accessor(attributes.ROTATION), size = attributes.SCALE === undefined ? null : accessor(attributes.SCALE), count = feet ? feet.length / 3 : turn ? turn.length / 4 : size ? size.length / 3 : 0;
  return Array.from({ length: count }, (_, k) => rowsOf(decomposed.compose(feet ? feet3.fromArray(feet, 3 * k) : feet3.set(0, 0, 0), turn ? turn4.fromArray(turn, 4 * k) : turn4.identity(), size ? size3.fromArray(size, 3 * k) : size3.set(1, 1, 1)).elements, 0));
}

function* merged(file, sections) {
  const materials = [...new Set(sections.map((one) => one.material))].sort((a, b) => a - b);
  sections.sort((a, b) => a.material - b.material);
  let vertices = 0, corners = 0;
  for (const one of sections) { one.from = vertices; one.first = corners; vertices += one.positions.length / 3; corners += one.indices.length; }
  if (!corners) throw new Error(file.json.meshes?.length ? "it holds no triangles" : file.clips.length ? "it holds clips only, no mesh; name it in anim, not in model" : "it holds no mesh; an empty file is what the converter leaves until the pages workflow has fetched the real one");
  const has = (name) => sections.some((one) => one[name]), make = (name, wide, Type = Float32Array) => (has(name) ? new Type(vertices * wide) : undefined);
  const shape = { positions: new Float32Array(3 * vertices), normals: new Float32Array(3 * vertices), uvs: make("uvs", 2), uvs1: make("uvs1", 2), colours: make("colours", 4), joints: file.isRigged ? (file.entries.nodes.length > 256 ? new Uint16Array(4 * vertices) : new Uint8Array(4 * vertices)) : undefined, weights: file.isRigged ? new Float32Array(4 * vertices) : undefined, indices: new Uint32Array(corners) };
  shape.colours?.fill(1);
  const names = [], morphs = [];
  for (const one of sections) {
    const { from, first } = one;
    for (const [name, wide] of [["positions", 3], ["normals", 3], ["uvs", 2], ["uvs1", 2], ["colours", 4], ["joints", 4], ["weights", 4]]) if (one[name] && shape[name]) shape[name].set(one[name], wide * from);
    for (let i = 0; i < one.indices.length; i++) shape.indices[first + i] = one.indices[i] + from;
    one.targets.forEach((target, k) => { const name = one.names[k] ?? "target " + k; let at = names.indexOf(name); if (at < 0) at = names.push(name) - 1; if (target.positions) morphs.push({ at, from, count: one.positions.length / 3, positions: target.positions, normals: target.normals }); });
    yield;
  }
  shape.parts = materials.map((material, slot) => { const own = sections.filter((one) => one.material === material); return { first: own[0].first, count: own.reduce((sum, one) => sum + one.indices.length, 0), look: slot }; });
  file.pieces = sections.map((one) => ({ first: one.first, count: one.indices.length, slot: materials.indexOf(one.material), node: one.node, mesh: one.mesh }));
  file.materials = materials; file.morphNames = names; file.morphs = morphs; file.shape = shape;
  yield;
  const { skeleton: its, entries } = file, palette = new Float32Array(12 * entries.nodes.length);
  entries.nodes.forEach((node, k) => joined(palette, 12 * k, its.world, 12 * node, entries.inverse, 12 * k));
  file.rest = file.isRigged ? skinned(shape, palette, null) : shape.positions;
  file.box = boxOf(file.rest);
  yield;
}

export const slotFacts = (json, at) => {
  const m = json.materials?.[at] ?? {}, more = m.extensions ?? {}, old = more.KHR_materials_pbrSpecularGlossiness, r = old ? { baseColorFactor: old.diffuseFactor, baseColorTexture: old.diffuseTexture, metallicFactor: 0, roughnessFactor: 1 - (old.glossinessFactor ?? 1) } : m.pbrMetallicRoughness ?? {}, coat = more.KHR_materials_clearcoat?.clearcoatFactor ?? 0, clear = more.KHR_materials_transmission?.transmissionFactor ?? 0, strong = more.KHR_materials_emissive_strength?.emissiveStrength ?? 1;
  const base = [...(r.baseColorFactor ?? [1, 1, 1, 1])], rough = r.roughnessFactor ?? 1;
  if (clear > 0 && m.alphaMode !== "BLEND") base[3] *= 1 - 0.8 * clear;
  return { name: m.name ?? "", base, rough: rough + ((more.KHR_materials_clearcoat?.clearcoatRoughnessFactor ?? 0) - rough) * 0.5 * coat, metal: r.metallicFactor ?? 1, glow: (m.emissiveFactor ?? [0, 0, 0]).map((v) => v * strong), relief: m.normalTexture?.scale ?? 1, shade: m.occlusionTexture?.strength ?? 1, cut: m.alphaMode === "MASK" ? m.alphaCutoff ?? 0.5 : 0, isGlass: m.alphaMode === "BLEND" || clear > 0, side: m.doubleSided ? "double" : "front", unlit: more.KHR_materials_unlit !== undefined, maps: { base: r.baseColorTexture, orm: r.metallicRoughnessTexture, normal: m.normalTexture, glow: m.emissiveTexture, shade: m.occlusionTexture } };
};
const COLOURED = new Set(["base", "glow"]), WRAPS = { 33071: "clamp", 33648: "repeat" };

const kinds = new Map();
export function slotKind(facts, has, isInk = false) {
  const { maps } = facts, laid = {}, signs = [];
  for (const name in maps) if (maps[name]) { const { texCoord = 0, extensions } = maps[name], lay = extensions?.KHR_texture_transform; laid[name] = { set: lay?.texCoord ?? texCoord, lay: lay ? [lay.offset?.[0] ?? 0, lay.offset?.[1] ?? 0, lay.scale?.[0] ?? 1, lay.scale?.[1] ?? 1, lay.rotation ?? 0] : null, wrap: maps[name].wrap ?? "repeat", filter: maps[name].filter ?? "linear" }; signs.push(name + JSON.stringify(laid[name])); }
  const isCut = facts.cut > 0 && !facts.isGlass, sign = [signs.join(), isCut, facts.isGlass, facts.side, facts.unlit, has.colours, has.uvs, has.uvs1, isInk ? "ink" : ""].join("|");
  let kind = kinds.get(sign);
  if (kind) return kind;
  const m = new Painted(), base = looked(0, 4), more = looked(1, 4), glow = looked(2, 4);
  const at = (name) => { const { set, lay } = laid[name], from = uv(set && has.uvs1 ? 1 : 0); if (!lay) return from; const [x, y, across, up, turn] = lay, c = Math.cos(turn), s = Math.sin(turn), wide = from.mul(vec2(across, up)); return vec2(wide.x.mul(c).add(wide.y.mul(s)).add(x), wide.y.mul(c).sub(wide.x.mul(s)).add(y)); }, sampled = (name) => (laid[name] && has.uvs ? makeSampled(name, laid[name])(at(name)) : null);
  const picture = sampled("base"), orm = sampled("orm"), normal = sampled("normal"), light = sampled("glow"), shade = sampled("shade");
  let colour = base.rgb, alpha = base.a;
  if (picture) { colour = colour.mul(picture.rgb); alpha = alpha.mul(picture.a); }
  if (has.colours) { const own = attribute("color", "vec4"); colour = colour.mul(own.rgb); alpha = alpha.mul(own.a); }
  m.colorNode = colour; m.opacityNode = isCut || facts.isGlass ? alpha : float(1);
  m.roughnessNode = orm ? more.x.mul(orm.g) : more.x; m.metalnessNode = orm ? more.y.mul(orm.b) : more.y;
  if (normal) m.normalNode = normalMap(normal, vec2(more.z, more.z.negate()));
  if (shade) m.occlusionNode = shade.r.sub(1).mul(glow.w).add(1);
  m.emissiveNode = light ? glow.rgb.mul(light.rgb) : glow.rgb;
  m.cuts = isCut; if (isCut) m.alphaTestNode = wired("float", "looks[look_at + 1u].w");
  m.unlit = facts.unlit; m.transparent = facts.isGlass; m.side = facts.side === "double" ? THREE.DoubleSide : facts.side === "back" ? THREE.BackSide : THREE.FrontSide;
  if (isInk) inkBend(m);
  kind = new Kind("model " + sign, { material: m, phase: facts.isGlass ? "glass" : "solid", shades: !facts.isGlass && !isInk, blend: facts.isGlass ? "normal" : "", write: !facts.isGlass, where: "a model's material" });
  kinds.set(sign, kind);
  return kind;
}
const writeSlot = (look, facts) => look.write(0, [...facts.base, facts.rough, facts.metal, facts.relief, facts.cut, ...facts.glow, facts.shade]);


const MOST = { low: 1024, medium: 2048, high: 4096, ultra: 4096 }, isKtx = (bytes) => bytes[0] === 0xab && bytes[1] === 0x4b && bytes[2] === 0x54 && bytes[3] === 0x58, AS_IS = { premultiplyAlpha: "none", colorSpaceConversion: "none" };
async function pictureFrom(bytes, mime, isColoured) {
  if (!isKtx(bytes)) {
    const bitmap = await createImageBitmap(new Blob([bytes], { type: mime ?? "" }), AS_IS), most = Math.min(MOST[desk.quality] ?? 4096, desk.limits.maxTextureDimension2D || 8192), long = Math.max(bitmap.width, bitmap.height);
    if (long <= most) return { bitmap, wide: bitmap.width, high: bitmap.height };
    const small = await createImageBitmap(bitmap, { ...AS_IS, resizeWidth: Math.max(1, Math.round((bitmap.width * most) / long)), resizeHeight: Math.max(1, Math.round((bitmap.height * most) / long)), resizeQuality: "high" });
    bitmap.close();
    return { bitmap: small, wide: small.width, high: small.height };
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), format = view.getUint32(12, true), wide = view.getUint32(20, true), high = view.getUint32(24, true), packed = view.getUint32(44, true);
  if (format === 0) { const got = await unpackPicture(bytes, isColoured, desk.features.has("texture-compression-bc")); return { levels: got.levels, format: got.format, isBlocks: got.isBlocks, wide: got.w, high: got.h }; }
  if ((format !== 37 && format !== 43) || packed !== 0) throw new Error("one of its pictures is KTX2 of format " + format + (packed ? " packed by scheme " + packed : "") + "; plain rgba8 and basis are read here");
  return { wide, high, format: isColoured ? "rgba8unorm-srgb" : "rgba8unorm", isBlocks: false, levels: Array.from({ length: Math.max(1, view.getUint32(40, true)) }, (_, k) => { const from = Number(view.getBigUint64(80 + 24 * k, true)); return bytes.slice(from, from + Number(view.getBigUint64(88 + 24 * k, true))); }) };
}
const uploads = [], shrinking = [];
function upload({ got, isColoured, done }) {
  const { wide, high, levels, bitmap, isBlocks } = got, format = got.format ?? (isColoured ? "rgba8unorm-srgb" : "rgba8unorm"), isWhole = Boolean(levels && (isBlocks || levels.length > 1)), texture = new Texture({ wide, high, mips: isWhole ? levels.length : mipsOf(wide, high), format });
  if (bitmap) { texture.paint(bitmap); bitmap.close?.(); } else for (let mip = 0; mip < (isWhole ? levels.length : 1); mip++) { const w = Math.max(1, wide >> mip), h = Math.max(1, high >> mip); texture.write(levels[mip], isBlocks ? { mip, wide: Math.ceil(w / 4) * 4, high: Math.ceil(h / 4) * 4, row: Math.ceil(w / 4) * 16, rows: Math.ceil(h / 4) } : { mip, wide: w, high: h, row: 4 * w, rows: h }); }
  if (isWhole || texture.mips < 2) done(texture); else shrinking.push({ texture, isColoured, done });
}
const shrinkAll = () => { for (let i = shrinking.length - 1; i >= 0; i--) if (shrinking[i].texture.shrink(shrinking[i].isColoured)) { const [{ texture, done }] = shrinking.splice(i, 1); done(texture); } };

const files = new Map(), building = [], KEEP = 900;
class File {
  constructor(name) { Object.assign(this, { name, error: null, isRead: false, isWhole: false, users: 0, end: 0, fns: [], clips: [], looks: [], meshes: {}, textures: new Map(), slots: [], materials: [], box: null }); }
  when(fn) { if (this.isWhole || this.error) fn(this); else this.fns.push(fn); return this; }
  async open() {
    const address = media(this.name) ?? media(this.name.split("?")[0]);
    if (!address) throw new Error("it is not on this site");
    await this.read(await fetching.bytes(address));
  }
  async read(bytes) {
    Object.assign(this, await opened(bytes));
    const { json } = this, { list, order, seat } = nodesOf(json);
    this.order = order; this.seat = seat; this.skeleton = new Skeleton(list);
    this.morphsOf = new Map(); this.usual = new Map();
    order.forEach((i, at) => { const mesh = json.meshes?.[json.nodes[i].mesh], many = mesh?.primitives[0]?.targets?.length ?? 0; if (!many) return; const names = Array.from({ length: many }, (_, k) => mesh.extras?.targetNames?.[k] ?? "target " + k); this.morphsOf.set(at, names); names.forEach((name, k) => { const weight = json.nodes[i].weights?.[k] ?? mesh.weights?.[k] ?? 0; if (weight) this.usual.set(name, weight); }); });
    this.isRigged = Boolean(json.skins?.length || json.animations?.length);
    this.clips = clipsIn(this);
    this.isStandIn = !json.meshes?.length && !json.animations?.length;
    this.isRead = true;
  }
  pace(key, clip) { this.gait ??= {}; if (this.gait[key] === undefined) { const pace = paceOf(this.skeleton, clip); if (pace > 0) { this.gait[key] = pace; desk.world?.gaitKnown?.(this.name, this.gait); } else (this.still ??= new Set()).add(key); } }
  paces(refs = []) {
    if (!this.isRead) return null;
    if (!this.gait) { this.gait = {}; for (const clip of this.clips) this.pace(clip.name, clip); const names = this.clips.map((clip) => clip.name); for (const rung of RUNGS) { const at = nearest(names, rung); if (at >= 0) this.pace(rung, this.clips[at]); } }
    if (this.skeleton.isHuman) for (const rung of RUNGS) this.paceFrom(rung, "cdn/clip-" + rung.toLowerCase() + "-loop.glb");
    for (const ref of refs) if (typeof ref === "string" && /\.glb($|\?)/.test(ref)) this.paceFrom(ref, ref);
    return this.gait;
  }
  paceFrom(key, address) { if (this.gait[key] !== undefined || this.still?.has(key) || !library.has(nameOf(address))) return; const from = fileOf(address, false); if (from.isRead && from.clips.length) this.pace(key, from.clips[0]); else if (from.isRead) (this.still ??= new Set()).add(key); }
  *build() {
    const sections = yield* sectionsOf(this);
    yield* merged(this, sections);
    this.has = { colours: Boolean(this.shape.colours), uvs: Boolean(this.shape.uvs), uvs1: Boolean(this.shape.uvs1) };
    this.slots = this.materials.map((at) => { const facts = slotFacts(this.json, at); for (const name in facts.maps) if (facts.maps[name]) facts.maps[name] = this.sampledBy(facts.maps[name]); return facts; });
    this.mesh();
    yield;
    this.pictures();
  }
  sampledBy(info) { const texture = this.json.textures[info.index], sampler = this.json.samplers?.[texture.sampler] ?? {}; return { ...info, source: texture.extensions?.KHR_texture_basisu?.source ?? texture.extensions?.EXT_texture_webp?.source ?? texture.source, wrap: WRAPS[sampler.wrapS] ?? "repeat", filter: sampler.magFilter === 9728 ? "nearest" : "linear" }; }
  mesh(isSplit = false) { const key = isSplit ? "split" : "whole"; return (this.meshes[key] ??= new Mesh(isSplit ? { ...this.shape, box: this.box, parts: this.pieces.map(({ first, count }, look) => ({ first, count, look })) } : { ...this.shape, box: this.box }, true)); }
  pictures() {
    const wants = new Map();
    for (const { maps } of this.slots) for (const name in maps) if (maps[name]) wants.set(maps[name].source + (COLOURED.has(name) ? "c" : ""), { source: maps[name].source, isColoured: COLOURED.has(name) });
    Promise.all([...wants].map(async ([key, { source, isColoured }]) => {
      try {
        const image = this.json.images[source];
        if (image.bufferView === undefined) throw new Error("one of its pictures lies in another file; a .glb holds them itself");
        const got = await pictureFrom(this.part(image.bufferView), image.mimeType, isColoured);
        this.textures.set(key, await new Promise((done) => uploads.push({ got, isColoured, done })));
      } catch (error) { tell(error, this.name); }
    })).then(() => { this.isWhole = true; this.settle(); });
  }
  settle() { for (const fn of this.fns.splice(0)) { try { fn(this); } catch (error) { tell(error, this.name); } } }
  worn({ maps }) { const out = {}; for (const name in maps) { const texture = maps[name] && this.textures.get(maps[name].source + (COLOURED.has(name) ? "c" : "")); if (texture) out[name] = texture; } return out; }
  look(slot) { let look = this.looks[slot]; if (!look) { const facts = this.slots[slot]; look = this.looks[slot] = new Look(slotKind(facts, this.has), this.worn(facts)); writeSlot(look, facts); } return look; }
  drop() { for (const look of this.looks) look?.drop(); for (const mesh of Object.values(this.meshes)) mesh.drop(); for (const texture of this.textures.values()) texture.drop(); }
}
export const nameOf = (text) => String(text).replace(/^\//, "");
export function fileOf(text, isDrawn = true) {
  const name = nameOf(text);
  let file = files.get(name);
  if (!file) { files.set(name, (file = new File(name))); file.opening = file.open().catch((error) => { file.error = error; }); }
  if (isDrawn && !file.isAsked) { file.isAsked = true; file.opening.then(() => { if (file.error) { tell(new Error("the model '" + name + "' is not drawn: " + file.error.message), name); file.settle(); } else building.push([file, file.build()]); }); }
  return file;
}
export const modelOf = (text) => { const file = fileOf(text); return { name: file.name, get ready() { return file.isWhole; }, get error() { return file.error; }, get mesh() { return file.isWhole ? file.mesh() : null; }, get looks() { return file.isWhole ? file.slots.map((_, k) => file.look(k)) : []; }, get box() { return file.box; }, when: (fn) => { file.when(fn); }, hold() { file.users++; file.end = 0; }, let: () => letFile(file) }; };
const letFile = (file) => { if (--file.users <= 0) file.end = desk.frame + KEEP; };
const RUNGS = ["Walk", "Run", "Sprint"];
export const gaitOf = (text, refs) => fileOf(text, false).paces(refs);
export async function gaitIn(bytes) { const file = new File("a body"); await file.read(bytes); return file.paces(); }
library.file = (ref) => fileOf(ref, false);
library.has = (name) => Boolean(media(name));

export function settleFiles(budget) {
  while (building.length && budget.has()) {
    const [file, work] = building[0];
    try { if (!work.next().done) continue; } catch (error) { file.error = error; const words = "the model '" + file.name + "' is not drawn: " + error.message; if (file.isStandIn) warnOnce(file.name, words); else tell(new Error(words), file.name); file.settle(); }
    building.shift();
  }
  while (uploads.length && budget.has()) { const one = uploads.shift(); try { upload(one); } catch (error) { tell(error, "a model's picture"); one.done(null); } }
  if (desk.frame % 300 === 0) for (const [name, file] of files) if (file.end && file.end < desk.frame && file.isWhole) { files.delete(name); file.drop(); }
}
export const owedModels = () => building.length + uploads.length + shrinking.length;

export class Shaped {
  constructor(file, isSplit) {
    this.file = file;
    const source = file.mesh(isSplit), onPaper = Object.create(Mesh.prototype);
    onPaper.vertices = { room() {}, write: (_, bytes) => { this.bytes = bytes; } }; onPaper.index = { room() {}, write() {} };
    onPaper.lay([{ ...file.shape, box: file.box }]);
    this.layout = onPaper.layout;
    this.mesh = new Mesh({ ...file.shape, box: file.box, parts: source.levels[0].parts.map((part) => ({ ...part })) });
    this.positions = Float32Array.from(file.shape.positions); this.normals = Float32Array.from(file.shape.normals); this.last = null;
    this.low = Math.min(...file.morphs.map((one) => one.from)); this.high = Math.max(...file.morphs.map((one) => one.from + one.count));
    this.floats = new Float32Array(this.bytes.buffer, this.bytes.byteOffset, this.bytes.length >> 2); this.shorts = new Int16Array(this.bytes.buffer, this.bytes.byteOffset, this.bytes.length >> 1);
  }
  lay(weights) {
    if (this.last && weights.every((v, k) => Math.abs(v - this.last[k]) < 1e-4)) return false;
    this.last = Float32Array.from(weights);
    const { positions, normals, file, low, high, layout, floats, shorts } = this, { shape, morphs } = file;
    positions.set(shape.positions.subarray(3 * low, 3 * high), 3 * low); normals.set(shape.normals.subarray(3 * low, 3 * high), 3 * low);
    for (const { at, from, count, positions: by, normals: ways } of morphs) { const w = weights[at]; if (Math.abs(w) < 1e-4) continue; for (let i = 0, o = 3 * from; i < 3 * count; i++, o++) { positions[o] += w * by[i]; if (ways) normals[o] += w * ways[i]; } }
    const { stride } = layout, p = layout.at.position.offset, q = layout.at.normal.offset;
    for (let v = low; v < high; v++) {
      const o = (v * stride + p) >> 2, s = (v * stride + q) >> 1, x = normals[3 * v], y = normals[3 * v + 1], z = normals[3 * v + 2], by = 32767 / (Math.hypot(x, y, z) || 1);
      floats[o] = positions[3 * v]; floats[o + 1] = positions[3 * v + 1]; floats[o + 2] = positions[3 * v + 2]; shorts[s] = x * by; shorts[s + 1] = y * by; shorts[s + 2] = z * by;
    }
    this.mesh.vertices.write(low * stride, this.bytes.subarray(low * stride, high * stride));
    moved.shade++; moved.main++;
    return true;
  }
  drop() { this.mesh.drop(); }
}

const FORWARD = { "+z": Math.PI, z: Math.PI, "+x": Math.PI / 2, x: Math.PI / 2, "-x": -Math.PI / 2, "-z": 0 }, spin = new Matrix4(), step = new Matrix4();
const numbers = (p, fallback) => (p === undefined || p === null ? fallback : Array.isArray(p) ? p : [p.x ?? fallback[0], p.y ?? fallback[1], p.z ?? fallback[2]]);
export function boxAfter(box, matrix) { const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity], e = matrix.elements; for (let k = 0; k < 8; k++) { const x = k & 1 ? box.max[0] : box.min[0], y = k & 2 ? box.max[1] : box.min[1], z = k & 4 ? box.max[2] : box.min[2]; for (let r = 0; r < 3; r++) { const v = e[r] * x + e[4 + r] * y + e[8 + r] * z + e[12 + r]; if (v < min[r]) min[r] = v; if (v > max[r]) max[r] = v; } } return { min, max }; }
export function fitOf(spec, layout, box, out = new Matrix4()) {
  const turn = FORWARD[spec?.forward ?? "-z"];
  if (turn === undefined) throw new Error("a model's forward is '+z', '+x' or '-x', not '" + spec.forward + "'");
  spin.makeRotationY(turn); out.copy(spin);
  const want = layout?.box;
  if (want) {
    const at = boxAfter(box, out), given = [0, 1, 2].map((k) => { const name = "xyz"[k], low = Array.isArray(want.min) ? want.min[k] : want.min?.[name], high = Array.isArray(want.max) ? want.max[k] : want.max?.[name]; return low === undefined && high === undefined ? null : [low ?? (k === 1 ? 0 : -high), high ?? (k === 1 ? undefined : -low)]; });
    let scale = Infinity;
    given.forEach((side, k) => { if (side && side[1] !== undefined && at.max[k] - at.min[k] > 1e-9) scale = Math.min(scale, (side[1] - side[0]) / (at.max[k] - at.min[k])); });
    if (!Number.isFinite(scale) || scale <= 0) scale = 1;
    const by = given.map((side, k) => (!side ? 0 : k === 1 ? side[0] - at.min[1] * scale : (side[0] + side[1]) / 2 - ((at.min[k] + at.max[k]) / 2) * scale));
    out.premultiply(step.makeScale(scale, scale, scale)).premultiply(step.makeTranslation(by[0], by[1], by[2]));
  }
  const [x, y, z] = numbers(spec?.offset, [0, 0, 0]);
  return x || y || z ? out.premultiply(step.makeTranslation(x, y, z)) : out;
}

const SIMPLE = new Set(["kind", "color", "opacity", "transparent", "roughness", "metalness", "emissive", "emissiveIntensity", "alphaTest", "side", "unlit", "normalScale", "outline", "visible"]);
const isSimple = (spec) => (spec.kind === undefined || spec.kind === "standard") && Object.keys(spec).every((key) => SIMPLE.has(key));
export function overlaid(facts, spec) {
  const out = { ...facts, base: [...facts.base], glow: [...facts.glow] };
  if (spec.color !== undefined) { const [r, g, b, a] = readColour(spec.color); out.base = [r, g, b, facts.base[3] * (a ?? 1)]; }
  if (spec.opacity !== undefined) { out.base[3] *= spec.opacity; if (spec.opacity < 1) out.isGlass = true; }
  if (spec.transparent !== undefined) out.isGlass = spec.transparent || out.base[3] < 1;
  if (spec.roughness !== undefined) out.rough = spec.roughness;
  if (spec.metalness !== undefined) out.metal = spec.metalness;
  if (spec.emissive !== undefined) { out.glow = [...readColour(spec.emissive).slice(0, 3)]; }
  if (spec.emissiveIntensity !== undefined) out.glow = out.glow.map((v) => v * spec.emissiveIntensity);
  if (spec.alphaTest !== undefined) out.cut = spec.alphaTest;
  if (spec.normalScale !== undefined) out.relief = spec.normalScale;
  if (spec.side !== undefined) out.side = spec.side;
  if (spec.unlit !== undefined) out.unlit = spec.unlit;
  return out;
}

const plainName = (text) => text.toLowerCase().replace(/[^a-z0-9]/g, "");
const inked = (look, ink) => { writeInk(look, ink); return look; };
class ModelBody {
  constructor(shown, spec) {
    this.shown = shown; this.isOver = false; this.pieces = []; this.fit = new Matrix4(); this.all = new Matrix4(); this.rig = null; this.shaped = null; this.edges = []; this.isBuilt = false; this.sized = null; this.version = 0;
    this.spec = typeof spec === "string" ? { id: spec } : { ...spec, id: spec.id ?? spec.url };
    if (typeof this.spec.id !== "string") throw new Error("a model needs the name of its file");
    const [path, query = ""] = this.spec.id.split("?"), only = new URLSearchParams(query).get("parts") ?? new URLSearchParams(query).get("extract");
    this.only = only ? only.split(",").map(plainName) : null;
    this.file = fileOf(media(nameOf(this.spec.id)) ? this.spec.id : path);
    this.file.users++; this.file.end = 0;
    this.file.when(() => { if (!this.isOver && !this.file.error) this.build(); });
  }
  get at() { return where(this.shown.row, "model"); }
  partOf(piece) { const { parts } = this.spec; if (!parts) return null; for (const name in parts) { const wanted = plainName(name); if ([piece.node, piece.mesh, this.file.slots[piece.slot].name].some((one) => plainName(one) === wanted)) return parts[name]; } return null; }
  slotOf(slot) { const { materials } = this.spec; if (!materials) return null; const { name } = this.file.slots[slot]; for (const key in materials) if (plainName(key) === plainName(name) || this.file.pieces.some((piece) => piece.slot === slot && plainName(piece.node) === plainName(key))) return materials[key]; return null; }
  build() {
    const { shown, file, spec } = this, { row } = shown;
    this.isBuilt = true;
    this.refit();
    for (const key in spec.materials ?? {}) if (!file.slots.some((slot) => plainName(slot.name) === plainName(key)) && !file.pieces.some((piece) => plainName(piece.node) === plainName(key))) tell(new Error("this model has no material '" + key + "'; it has " + file.slots.map((slot) => slot.name || "(no name)").join(", ")), this.at);
    for (const key in spec.parts ?? {}) if (!file.pieces.some((piece) => [piece.node, piece.mesh, file.slots[piece.slot].name].some((one) => plainName(one) === plainName(key)))) tell(new Error("this model has no part '" + key + "'; it has " + [...new Set(file.pieces.map((piece) => piece.node))].join(", ")), this.at);
    rests.set(shown, { skeleton: file.skeleton, fit: this.fit, shape: file.shape });
    if (file.isRigged || file.morphNames.length) {
      const { box } = file, radius = Math.hypot(...[0, 1, 2].map((k) => box.max[k] - box.min[k])) / 2;
      this.rig = new Rig(shown, file.skeleton, file.entries, { clips: file.clips, morphs: file.morphNames, fit: this.fit, radius: radius * sizeOf(this.fit.elements), where: this.at });
      if (file.morphNames.length) this.rig.onMorph = (weights) => this.morph(weights);
      this.rig.locate();
    }
    this.lay();
    attach(shown);
    this.rig?.grip();
    if (shown.isUp) { if (shown.data.pivot && shown.data.pivot !== "feet") shown.settle(); else { this.place(shown); } this.dress(shown); }
    settleChildren(shown);
    if (this.rig?.leader) this.rig.wake();
    tellModel(row);
    desk.onBody?.(shown);
  }
  mesh() { return this.shaped?.mesh ?? this.file.mesh(this.isSplit); }
  morph(weights) {
    const { file } = this;
    for (const [name, weight] of file.usual) { const at = file.morphNames.indexOf(name); if (at >= 0 && this.shown.data.morph?.[name] === undefined && !weights[at]) weights[at] = weight; }
    if (!this.shaped) { if (weights.every((v) => Math.abs(v) < 1e-4)) return; this.shaped = new Shaped(file, this.isSplit); for (const piece of this.pieces) this.wearPiece(piece); }
    this.shaped.lay(weights);
  }
  refit() { fitOf(this.spec, this.shown.data.layout, this.file.box, this.fit); this.sized = boxAfter(this.file.box, this.fit); this.version++; this.whole = this.source = null; if (this.rig) { this.rig.locate(); this.rig.wake(); } }
  lay() {
    const { shown, file, spec } = this;
    this.clear();
    this.isSplit = Boolean(spec.parts || this.only);
    const list = this.isSplit ? file.pieces.map((piece, k) => ({ slot: k, material: piece.slot, part: this.partOf(piece), isOut: Boolean(this.only) && ![piece.node, piece.mesh].some((one) => this.only.includes(plainName(one))) })) : file.slots.map((_, k) => ({ slot: k, material: k, part: null, isOut: false }));
    for (const { slot, material, part, isOut } of list) {
      if (isOut || part?.visible === false || part === false) continue;
      const over = { ...(shown.data.material ?? {}), ...(this.slotOf(material) ?? {}), ...(part ?? {}) };
      delete over.visible;
      const piece = { slot, things: new Things(1), look: null, own: false, dress: null, facts: file.slots[material], over: null };
      piece.things.block(0, 0, 1); piece.things.tint(0, 1, 1, 1);
      if (this.rig) piece.things.fact(0, 1, this.rig.offset);
      if (!Object.keys(over).length) piece.look = file.look(material);
      else if (isSimple(over)) { const facts = overlaid(file.slots[material], over); piece.facts = facts; piece.look = new Look(slotKind(facts, file.has), file.worn(facts)); piece.own = true; writeSlot(piece.look, facts); }
      else { const facts = file.slots[material]; piece.over = over.kind === "scripted" ? over : { roughness: facts.rough, metalness: over.metalness ?? 0, side: facts.side, ...over }; piece.dress = dressOf(piece.over, { row: shown.row, where: this.at, colours: file.has.colours, flip: false }); }
      this.wearPiece(piece);
      this.pieces.push(piece);
    }
    this.outline();
  }
  wearPiece(piece) { const options = { place: this.shown.place, slot: piece.slot }; if (piece.dress) piece.dress.wear(piece.things, this.mesh(), options); else piece.things.wear(this.mesh(), piece.look, options); for (const edge of this.edges) this.wearEdge(edge); }
  wearEdge({ things, look, dress, slot }) { const options = { place: this.shown.place, slot }; if (dress) dress.wear(things, this.mesh(), options); else things.wear(this.mesh(), look, options); }
  unedge() { for (const { things, look, dress } of this.edges) { things.drop(); look?.drop(); dress?.drop(); } this.edges.length = 0; }
  outline() {
    this.unedge();
    const { shown, file } = this, ink = inkOf(shown.data.material?.outline);
    if (!ink) return;
    const add = (edge) => { edge.things.block(0, 0, 1); edge.things.tint(0, 1, 1, 1); if (this.rig) edge.things.fact(0, 1, this.rig.offset); this.edges.push(edge); this.wearEdge(edge); };
    for (const { slot, facts, over } of this.pieces) {
      if (facts.isGlass) continue;
      if (over) { if (!isSee(over)) add({ slot, things: new Things(1), dress: ink.colour ? null : dressOf(over, { row: shown.row, where: this.at, colours: file.has.colours, flip: false, bend: inkBend, ink }), look: ink.colour ? inked(new Look(flatInk()), ink) : null }); continue; }
      const look = ink.colour ? new Look(flatInk()) : new Look(slotKind(facts, file.has, true), file.worn(facts));
      if (!ink.colour) writeSlot(look, facts);
      add({ slot, things: new Things(1), look: inked(look, ink) });
    }
  }
  clear() { for (const { things, look, own, dress } of this.pieces) { things.drop(); if (own) look.drop(); dress?.drop(); } this.pieces.length = 0; }
  place(shown) {
    if (!this.isBuilt) return;
    const { rig } = this, lead = rig?.leader;
    if (lead) this.all.multiplyMatrices(lead.shown.matrix, lead.fit); else this.all.multiplyMatrices(shown.matrix, this.fit);
    const e = this.all.elements, { min, max } = this.file.box, x = (min[0] + max[0]) / 2, y = (min[1] + max[1]) / 2, z = (min[2] + max[2]) / 2, r = (Math.hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]) / 2) * Math.max(Math.hypot(e[0], e[1], e[2]), Math.hypot(e[4], e[5], e[6]), Math.hypot(e[8], e[9], e[10])) * (rig ? 1.35 : 1);
    const one = (things) => { things.matrix(0, e); things.ball(0, e[0] * x + e[4] * y + e[8] * z + e[12], e[1] * x + e[5] * y + e[9] * z + e[13], e[2] * x + e[6] * y + e[10] * z + e[14], r); };
    for (const { things } of this.pieces) one(things);
    for (const { things } of this.edges) one(things);
    if (rig) { rig.locate(); if (feelsMoves(rig)) rig.wake(); }
  }
  dress(shown) { for (const { things } of this.pieces) shown.dressThings(things); for (const { things } of this.edges) { shown.dressThings(things); things.flag(SHADES, false); } }
  again() { this.lay(); if (this.shown.isUp) { this.place(this.shown); this.dress(this.shown); } }
  change(key, rest) {
    const { shown } = this;
    if (key === "model") {
      const root = rest.split(".")[0], now = shown.data.model;
      if (!["materials", "parts", "offset", "forward"].includes(root) || typeof now === "string") return false;
      this.spec = { ...now, id: now.id ?? now.url };
      if (!this.isBuilt) return true;
      if (root === "offset" || root === "forward") { this.refit(); if (shown.isUp) shown.settle(); tellModel(shown.row); return true; }
      if (this.shaped && Boolean(this.spec.parts) !== this.isSplit) { this.shaped.drop(); this.shaped = null; }
      this.again();
      return true;
    }
    if (!this.isBuilt) return true;
    if (key === "layout") { this.refit(); if (shown.isUp) shown.settle(); tellModel(shown.row); return true; }
    if (rest && rest !== "kind" && rest !== "script" && this.pieces.length && this.pieces.every((piece) => piece.dress) && !this.spec.materials && !this.spec.parts) { const spec = shown.data.material ?? {}; for (const { dress } of this.pieces) dress.change(rest, undefined, spec.kind === "scripted" ? spec : { ...dress.spec, ...spec }); return true; }
    this.again();
    return true;
  }
  box() { return this.sized; }
  triangles(options) {
    if (!this.isBuilt) return null;
    const key = options?.source ? "source" : "whole", { file } = this;
    if (!this[key]) { const matrix = options?.source ? fitOf(this.spec, null, file.box) : this.fit; this[key] = { positions: skinned({ positions: file.rest }, null, matrix), indices: file.shape.indices, version: this.version }; }
    return this[key];
  }
  drop() { this.isOver = true; this.clear(); this.unedge(); this.rig?.drop(); this.shaped?.drop(); rests.delete(this.shown); letFile(this.file); if (this.isBuilt) for (const child of this.shown.row.children) if (child.alive) rowsShown[child.num]?.settle(); }
}
const feelsMoves = (rig) => rig.springs !== null || rig.skeleton.isHuman || rig.asks.size > 0;

const SHAPES = { classic: [[0, 0.02], [0.12, 0.3], [0.3, 0.44], [0.5, 0.4], [0.72, 0.24], [0.88, 0.1], [1, 0]], slender: [[0, 0.02], [0.12, 0.2], [0.3, 0.29], [0.5, 0.27], [0.72, 0.17], [0.88, 0.07], [1, 0]] };
function flameOf(shape, seed) {
  const profile = SHAPES[shape === "twin" ? "slender" : shape] ?? SHAPES.classic, around = 20, roll = rolls(seed), lean = roll() * 6.28, positions = [], colours = [], glow = [], indices = [];
  for (const side of shape === "twin" ? [-1, 1] : [0]) {
    const from = positions.length / 3, high = side === 1 ? 0.78 : 1;
    profile.forEach(([up, wide], k) => { for (let a = 0; a < around; a++) { const turn = (a / around) * Math.PI * 2, bend = up * up * 0.12; positions.push(side * 0.2 + Math.cos(turn) * wide * 0.5 * high + Math.cos(lean) * bend, up * high, Math.sin(turn) * wide * 0.5 * high + Math.sin(lean) * bend); colours.push(1, 1, 1, 1); const hot = 1.5 - 1.1 * up; glow.push(hot, hot, hot); if (k && a < around) { const b = (a + 1) % around, low = from + (k - 1) * around, top = from + k * around; indices.push(low + a, top + a, low + b, low + b, top + a, top + b); } } });
  }
  const flame = { positions: new Float32Array(positions), colours: new Float32Array(colours), indices: new Uint32Array(indices) }, eyes = [], round = [];
  for (const side of [-1, 1]) { const from = eyes.length / 3; for (let i = 0; i <= 6; i++) for (let j = 0; j < 10; j++) { const a = (i / 6) * Math.PI, b = (j / 10) * Math.PI * 2; eyes.push(side * 0.085 + Math.sin(a) * Math.cos(b) * 0.032, Math.cos(a) * 0.055, Math.sin(a) * Math.sin(b) * 0.02); if (i < 6) { const c = (j + 1) % 10, low = from + 10 * i, next = low + 10; round.push(low + j, low + c, next + j, low + c, next + c, next + j); } } }
  return { flame, eyes: { positions: new Float32Array(eyes), indices: new Uint32Array(round) } };
}
const wisps = new Set(), wispMeshes = new Map(), MOODS = { unlit: [0, 0.55, 0], idle: [1, 1, 1], weaving: [1.5, 1.08, 2.2], settling: [0.7, 0.9, 0.6], guttering: [0.45, 0.7, 3], sleeping: [0.3, 0.72, 0.35] }, BURNS = { calm: 1, crackle: 2.4, pulse: 1.4, wave: 0.8 }, body = new Matrix4(), face = new Matrix4();
class Wisp {
  constructor(shown, spec) { this.shown = shown; this.parts = null; this.read(spec); wisps.add(this); }
  read(spec) {
    this.spec = spec;
    const key = (spec.shape ?? "classic") + "|" + (spec.seed ?? 0), [r, g, b] = readColour(spec.color ?? "#ffb35c"), at = where(this.shown.row, "wisp"), lit = (MOODS[spec.state ?? "idle"] ?? MOODS.idle)[0];
    let meshes = wispMeshes.get(key);
    if (!meshes) { const made = flameOf(spec.shape ?? "classic", spec.seed ?? 0); wispMeshes.set(key, (meshes = [new Mesh(made.flame), new Mesh(made.eyes)])); }
    this.meshes = meshes;
    const wants = [{ color: [r * 0.6, g * 0.6, b * 0.6], emissive: [r, g, b], emissiveIntensity: 2.2 * lit, roughness: 1 }, { color: "#171018", roughness: 0.25 }];
    if (!this.parts) this.parts = wants.map((want) => { const things = new Things(1), dress = dressOf(want, { row: this.shown.row, where: at }); things.block(0, 0, 1); things.tint(0, 1, 1, 1); return { things, dress }; });
    this.parts.forEach(({ things, dress }, k) => { dress.change("color", null, wants[k]); dress.wear(things, meshes[k], { place: this.shown.place }); });
  }
  sway(time) {
    const { shown, spec } = this, [, tall, quick] = MOODS[spec.state ?? "idle"] ?? MOODS.idle, burn = BURNS[spec.burnStyle ?? "calm"] ?? 1, size = spec.size ?? 0.5, t = time * quick * burn + (spec.seed ?? 0) * 1.7, breath = tall * (1 + 0.05 * Math.sin(t * 2.6) + (spec.burnStyle === "crackle" ? 0.035 * Math.sin(t * 13.7) : 0)), wide = 1 / Math.sqrt(breath);
    body.makeScale(size * wide, size * breath, size * wide); body.elements[4] = size * 0.07 * Math.sin(t * 1.3); body.premultiply(shown.matrix);
    const blink = Math.sin(t * 0.9 + 4) > 0.985 ? 0.12 : 1, open = spec.state === "sleeping" || spec.expression === "sleepy" ? 0.18 : spec.expression === "happy" ? 0.55 : spec.expression === "curious" ? 1.2 : 1;
    face.makeScale(size, size * open * blink, size); face.setPosition(size * 0.02 * Math.sin(t * 1.3), size * 0.4 * breath, -size * (spec.shape === "slender" || spec.shape === "twin" ? 0.13 : 0.2) * wide); face.premultiply(shown.matrix);
    [body, face].forEach((matrix, k) => { const { things } = this.parts[k], e = matrix.elements, mid = shown.matrix.elements, scale = sizeOf(mid) * size; things.matrix(0, e); things.ball(0, mid[12] + mid[4] * size * 0.5, mid[13] + mid[5] * size * 0.5, mid[14] + mid[6] * size * 0.5, scale); });
  }
  place() { this.sway(desk.time); }
  dress(shown) { this.parts.forEach(({ things }, k) => { shown.dressThings(things); if (k === 0) things.flag(SHADES, false); }); }
  change() { this.read(this.shown.data.wisp); if (this.shown.isUp) { this.place(); this.dress(this.shown); } return true; }
  box() { const size = this.spec.size ?? 0.5; return { min: [-size / 4, 0, -size / 4], max: [size / 4, size, size / 4] }; }
  drop() { wisps.delete(this); for (const { things, dress } of this.parts) { things.drop(); dress.drop(); } }
}

export function install() {
  maker("model", (shown, spec) => new ModelBody(shown, spec), ["material", "layout"]);
  maker("wisp", (shown, spec) => new Wisp(shown, spec));
  watchers.push(onChange);
  const before = desk.onAttach;
  desk.onAttach = (shown) => { before?.(shown); attach(shown); };
  return {
    before(dt, alpha, budget) {
      settleFiles(budget);
      runRigs(dt, budget);
      for (const wisp of wisps) if (wisp.shown.isUp && !wisp.shown.isHidden) wisp.sway(desk.time);
      sendBones();
    },
    compute() { shrinkAll(); },
  };
}
