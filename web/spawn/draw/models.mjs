import { desk, newId, tell, bytesOf } from "./desk.mjs";
import { files } from "../device/device.mjs";
import { ownBuffer } from "./buffers.mjs";
import { buildMips, fly } from "./textures.mjs";
import { shapeOf, Bytes } from "./writer.mjs";
import { PACKED_VIEWS, PACKED_FACES } from "./unpack.mjs";
import { partsOf, pictureUnpacked } from "./unpacking.mjs";
import { isLean } from "./lean.mjs";

const USE = 1 | 2 | 4 | 16, READ_ONLY = 2 | 4, EMPTY = 6;
export const models = new Map();
const LEAN_CAPS = { normal: 1024, colour: 2048 }, UNCAPPED = { normal: Infinity, colour: Infinity }, shared = new Map();
let mapBytes = 0;
export const MODEL = { normal: "float32x3", uv: "float32x2", slot: "uint32", color: "float32x4", weights: "unorm8x4", joints: "uint16x4" };
const KNOWN = new Set(["KHR_materials_emissive_strength", "KHR_mesh_quantization", "KHR_materials_unlit", "KHR_texture_basisu", "KHR_materials_specular", "KHR_materials_ior", "KHR_materials_clearcoat", "KHR_materials_sheen", "KHR_materials_transmission", "KHR_materials_volume", "KHR_materials_pbrSpecularGlossiness", "EXT_texture_webp", PACKED_FACES, ...PACKED_VIEWS]);

export function modelState() {
  const left = [];
  for (const [path, model] of models) if (!model.is) left.push(model.is === false ? path + " (did not load)" : path);
  return { all: models.size, left, mapBytes };
}

let came = () => {};
export const onModel = (fn) => { came = fn; };
export function modelOf(path) {
  let model = models.get(path); if (model) return model;
  model = { path, is: null, forms: new Set(), calls: [], number: undefined }; models.set(path, model);
  fly(files.bytes(path).then((bytes) => { if (!bytes) throw new Error("no such model in this game"); return prepared(path, bytesOf(bytes)); }).then((is) => { upload(is); model.is = is; }, (error) => { model.is = false; tell(error, path); }).then(() => { came(model); for (const call of model.calls.splice(0)) call(); }));
  return model;
}

const KINDS = { 5120: Int8Array, 5121: Uint8Array, 5122: Int16Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array };
const WIDE = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };
const FULL = { 5120: 127, 5121: 255, 5122: 32767, 5123: 65535 };

export async function parse(path, bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength); if (view.getUint32(0, true) !== 0x46546c67) throw new Error("it is no .glb file");
  const long = view.getUint32(12, true), json = JSON.parse(new TextDecoder().decode(bytes.subarray(20, 20 + long))), bin = 20 + long < bytes.length ? bytes.subarray(28 + long, 28 + long + view.getUint32(20 + long, true)) : new Uint8Array(0);
  for (const name of json.extensionsRequired ?? []) if (!KNOWN.has(name)) throw new Error("it needs " + name + ", which is not read here");
  if ((json.buffers ?? []).some((b) => b.uri !== undefined)) throw new Error("it keeps its bytes in another file; a .glb holds them itself");
  const cut = (v) => { if ((v.buffer ?? 0) !== 0) throw new Error("it asks for bytes of a buffer it does not hold"); return bin.subarray(v.byteOffset ?? 0, (v.byteOffset ?? 0) + v.byteLength); }, { part, faces } = await partsOf(json, cut);
  const accessor = (i) => {
    const a = json.accessors[i], Kind = KINDS[a.componentType], wide = WIDE[a.type], out = new Float32Array(a.count * wide), size = Kind.BYTES_PER_ELEMENT, full = a.normalized ? FULL[a.componentType] : 0;
    const fill = (from, base, stride, count, to) => { const cells = new DataView(from.buffer, from.byteOffset, from.byteLength), get = cells["get" + Kind.name.replace("Array", "")].bind(cells); for (let n = 0; n < count; n++) for (let k = 0; k < wide; k++) { const x = get(base + n * stride + k * size, true); out[to(n) * wide + k] = full ? Math.max(-1, x / full) : x; } };
    if (a.bufferView !== undefined) fill(part(a.bufferView), a.byteOffset ?? 0, json.bufferViews[a.bufferView].byteStride ?? wide * size, a.count, (n) => n);
    if (a.sparse) { const { indices, values, count } = a.sparse, at = part(indices.bufferView), cells = new DataView(at.buffer, at.byteOffset, at.byteLength), name = "get" + KINDS[indices.componentType].name.replace("Array", ""), step = KINDS[indices.componentType].BYTES_PER_ELEMENT; fill(part(values.bufferView), values.byteOffset ?? 0, wide * size, count, (n) => cells[name]((indices.byteOffset ?? 0) + n * step, true)); }
    return out;
  };
  return { json, part, accessor, faces };
}

const ONE = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const times = (a, b) => { const o = new Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[4 * c + r] = a[r] * b[4 * c] + a[4 + r] * b[4 * c + 1] + a[8 + r] * b[4 * c + 2] + a[12 + r] * b[4 * c + 3]; return o; };
const local = (n) => {
  if (n.matrix) return n.matrix; const [x, y, z, w] = n.rotation ?? [0, 0, 0, 1], [a, b, c] = n.scale ?? [1, 1, 1], [p, q, r] = n.translation ?? [0, 0, 0];
  return [(1 - 2 * (y * y + z * z)) * a, 2 * (x * y + z * w) * a, 2 * (x * z - y * w) * a, 0, 2 * (x * y - z * w) * b, (1 - 2 * (x * x + z * z)) * b, 2 * (y * z + x * w) * b, 0, 2 * (x * z + y * w) * c, 2 * (y * z - x * w) * c, (1 - 2 * (x * x + y * y)) * c, 0, p, q, r, 1];
};

export async function prepared(path, bytes) {
  const { json, part, accessor, faces } = await parse(path, bytes), nodes = json.nodes ?? [], worlds = nodes.map(() => null);
  const scene = json.scenes?.[json.scene ?? 0]?.nodes ?? nodes.map((_, i) => i).filter((i) => !nodes.some((n) => n.children?.includes(i)));
  const walk = (i, above) => { worlds[i] = times(above, local(nodes[i])); for (const child of nodes[i].children ?? []) walk(child, worlds[i]); };
  for (const i of scene) walk(i, ONE);
  const shape = shapeOf(MODEL), out = new Bytes(1 << 16), vertex = shape.make(out), ranges = new Map(), stride = shape.layout.stride, bySlot = [];
  nodes.forEach((node, i) => {
    if (node.mesh === undefined || !worlds[i]) return; const skin = node.skin === undefined ? null : json.skins[node.skin], inverse = skin?.inverseBindMatrices === undefined ? null : accessor(skin.inverseBindMatrices);
    const bones = skin?.joints.map((j, k) => times(worlds[j] ?? ONE, inverse ? inverse.subarray(16 * k, 16 * k + 16) : ONE));
    for (const p of json.meshes[node.mesh].primitives) {
      const mode = p.mode ?? 4; if (mode < 4) continue; const packed = faces(p), read = (name) => (p.attributes[name] === undefined ? null : packed?.attributes[name] ?? accessor(p.attributes[name]));
      const at = read("POSITION"), n = at.length / 3, index = packed ? packed.index : p.indices === undefined ? Float32Array.from({ length: n }, (_, k) => k) : accessor(p.indices);
      let corners = index; if (packed === null && mode === 5) { corners = []; for (let k = 2; k < index.length; k++) corners.push(index[k - 2 + (k & 1)], index[k - 1 - (k & 1)], index[k]); } else if (packed === null && mode === 6) { corners = []; for (let k = 2; k < index.length; k++) corners.push(index[0], index[k - 1], index[k]); }
      const normal = read("NORMAL"), uv = read("TEXCOORD_0"), color = read("COLOR_0"), wide = color ? color.length / n : 0;
      const joints = skin ? read("JOINTS_0") : null, weights = joints ? read("WEIGHTS_0") : null, places = new Float32Array(3 * n), ways = new Float32Array(3 * n);
      for (let v = 0; v < n; v++) {
        let m = worlds[i]; if (weights) { m = new Array(16).fill(0); let sum = 0; for (let k = 0; k < 4; k++) { const w = weights[4 * v + k]; if (w === 0) continue; sum += w; const bone = bones[joints[4 * v + k]]; for (let e = 0; e < 16; e++) m[e] += w * bone[e]; } if (sum > 0) for (let e = 0; e < 16; e++) m[e] /= sum; }
        const x = at[3 * v], y = at[3 * v + 1], z = at[3 * v + 2]; for (let k = 0; k < 3; k++) places[3 * v + k] = m[k] * x + m[4 + k] * y + m[8 + k] * z + m[12 + k];
        if (normal) { const p0 = normal[3 * v], q0 = normal[3 * v + 1], r0 = normal[3 * v + 2], c = [m[5] * m[10] - m[6] * m[9], m[6] * m[8] - m[4] * m[10], m[4] * m[9] - m[5] * m[8], m[9] * m[2] - m[10] * m[1], m[10] * m[0] - m[8] * m[2], m[8] * m[1] - m[9] * m[0], m[1] * m[6] - m[2] * m[5], m[2] * m[4] - m[0] * m[6], m[0] * m[5] - m[1] * m[4]]; const way = [0, 1, 2].map((k) => c[k] * p0 + c[3 + k] * q0 + c[6 + k] * r0), long = Math.hypot(...way) || 1; for (let k = 0; k < 3; k++) ways[3 * v + k] = way[k] / long; }
      }
      const slot = p.material ?? -1; let list = bySlot.find((s) => s.slot === slot); if (!list) bySlot.push((list = { slot, runs: [] })); list.runs.push({ corners, places, ways, normal, uv, color, wide, joints, weights });
    }
  });
  if (bySlot.length === 0) throw new Error("it holds no triangles"); const least = [Infinity, Infinity, Infinity], most = [-Infinity, -Infinity, -Infinity];
  for (const { runs } of bySlot) for (const { places } of runs) for (let i = 0; i < places.length; i++) { const k = i % 3; if (places[i] < least[k]) least[k] = places[i]; if (places[i] > most[k]) most[k] = places[i]; }
  const high = most[1] - least[1] || 1, mid = [(least[0] + most[0]) / 2, least[1], (least[2] + most[2]) / 2], reach = [0, 0, 0];
  bySlot.sort((a, b) => a.slot - b.slot);
  bySlot.forEach(({ slot, runs }, nth) => {
    const from = out.top; const flat = [0, 0, 0];
    for (const { corners, places, ways, normal, uv, color, wide, joints, weights } of runs) for (let k = 0; k + 2 < corners.length; k += 3) {
      if (!normal) { const [a, b, c] = [corners[k], corners[k + 1], corners[k + 2]].map((v) => 3 * v), p = [0, 1, 2].map((e) => places[b + e] - places[a + e]), q = [0, 1, 2].map((e) => places[c + e] - places[a + e]), way = [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]], long = Math.hypot(...way) || 1; for (let e = 0; e < 3; e++) flat[e] = way[e] / long; }
      for (let j = 0; j < 3; j++) {
        const v = corners[k + j], x = (places[3 * v] - mid[0]) / high, y = (places[3 * v + 1] - mid[1]) / high, z = (places[3 * v + 2] - mid[2]) / high; reach[0] = Math.max(reach[0], Math.abs(x)); reach[1] = Math.max(reach[1], Math.abs(y)); reach[2] = Math.max(reach[2], Math.abs(z));
        vertex(x, y, z, normal ? ways[3 * v] : flat[0], normal ? ways[3 * v + 1] : flat[1], normal ? ways[3 * v + 2] : flat[2], uv ? uv[2 * v] : 0, uv ? uv[2 * v + 1] : 0, nth, color ? color[wide * v] : 1, color ? color[wide * v + 1] : 1, color ? color[wide * v + 2] : 1, wide === 4 ? color[4 * v + 3] : 1, weights ? weights[4 * v] : 1, weights ? weights[4 * v + 1] : 0, weights ? weights[4 * v + 2] : 0, weights ? weights[4 * v + 3] : 0, joints ? joints[4 * v] : 0, joints ? joints[4 * v + 1] : 0, joints ? joints[4 * v + 2] : 0, joints ? joints[4 * v + 3] : 0);
      }
    }
    ranges.set(slot, { offset: from, count: (out.top - from) / stride });
  });
  const caps = isLean() ? LEAN_CAPS : UNCAPPED, uses = new Map(), sourceOf = (info) => { const texture = json.textures[info.index]; return texture.extensions?.KHR_texture_basisu?.source ?? texture.extensions?.EXT_texture_webp?.source ?? texture.source; };
  for (const m of json.materials ?? []) for (const [use, info] of [["colour", m.pbrMetallicRoughness?.baseColorTexture], ["colour", m.emissiveTexture], ["normal", m.normalTexture], ["data", m.pbrMetallicRoughness?.metallicRoughnessTexture]]) if (info) uses.set(sourceOf(info), (uses.get(sourceOf(info)) ?? new Set()).add(use));
  const capOf = (source) => (uses.get(source).has("data") ? Infinity : uses.get(source).has("colour") ? caps.colour : caps.normal);
  const pictures = new Map(), pictureOf = (info, isColor) => { if (!info) return null; const source = sourceOf(info), key = source + (isColor ? "c" : ""); if (!pictures.has(key)) pictures.set(key, sharedPicture(json.images[source], part, isColor, capOf(source))); return key; };
  const looks = bySlot.map(({ slot }) => {
    const m = json.materials?.[slot] ?? {}, r = m.pbrMetallicRoughness ?? {}, strong = m.extensions?.KHR_materials_emissive_strength?.emissiveStrength ?? 1;
    return { ...ranges.get(slot), name: m.name ?? "", blend: m.alphaMode === "BLEND", color: r.baseColorFactor ?? [1, 1, 1, 1], glow: (m.emissiveFactor ?? [0, 0, 0]).map((x) => x * strong), cut: m.alphaMode === "MASK" ? m.alphaCutoff ?? 0.5 : 0, rough: r.roughnessFactor ?? 1, metal: r.metallicFactor ?? 1, relief: m.normalTexture ? m.normalTexture.scale ?? 1 : 0, modelColor_: pictureOf(r.baseColorTexture, true), modelRelief_: pictureOf(m.normalTexture, false), modelRough_: pictureOf(r.metallicRoughnessTexture, false), modelGlow_: pictureOf(m.emissiveTexture, true) };
  });
  const got = new Map(); await Promise.all([...pictures].map(async ([key, one]) => got.set(key, await one)));
  return { path, bytes: out.taken(), count: out.top / stride, reach, looks, pictures: got };
}

const KTX = [0xab, 0x4b, 0x54, 0x58];
async function sharedPicture(image, part, isColor, cap) {
  if (image.bufferView === undefined) throw new Error("one of its pictures lies in another file; a .glb holds them itself");
  const bytes = part(image.bufferView), subtle = globalThis.crypto?.subtle;
  if (!subtle) return readPicture(image, bytes, isColor, cap);
  const key = [...new Uint8Array(await subtle.digest("SHA-1", bytes))].join(".") + (isColor ? "c" : "") + cap + (desk.features.has("texture-compression-bc") ? "b" : "");
  let got = shared.get(key); if (!got) shared.set(key, (got = readPicture(image, bytes, isColor, cap))); return got;
}

export function withoutTopLevels(p, cap) {
  let k = 0;
  while (k < p.levels.length - 1 && Math.max(p.w >> k, p.h >> k) > cap && (!p.isBlocks || ((p.w >> (k + 1)) % 4 === 0 && (p.h >> (k + 1)) % 4 === 0))) k++;
  return k === 0 ? p : { ...p, w: Math.max(1, p.w >> k), h: Math.max(1, p.h >> k), levels: p.levels.slice(k) };
}

async function fitted(bitmap, cap) {
  const long = Math.max(bitmap.width, bitmap.height); if (long <= cap) return bitmap;
  const small = await createImageBitmap(bitmap, { resizeWidth: Math.max(1, Math.round((bitmap.width * cap) / long)), resizeHeight: Math.max(1, Math.round((bitmap.height * cap) / long)), resizeQuality: "high", premultiplyAlpha: "none", colorSpaceConversion: "none" });
  bitmap.close(); return small;
}

async function readPicture(image, bytes, isColor, cap) {
  const format = isColor ? "rgba8unorm-srgb" : "rgba8unorm";
  if (!KTX.every((b, i) => bytes[i] === b)) { const bitmap = await fitted(await createImageBitmap(new Blob([bytes], { type: image.mimeType ?? "" }), { premultiplyAlpha: "none", colorSpaceConversion: "none" }), cap); return { format, w: bitmap.width, h: bitmap.height, bitmap }; }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), kind = view.getUint32(12, true), w = view.getUint32(20, true), h = view.getUint32(24, true), count = Math.max(1, view.getUint32(40, true)), packed = view.getUint32(44, true);
  if (kind === 0) { const got = await pictureUnpacked(bytes, isColor, desk.features.has("texture-compression-bc")); if (got.levels.length > 1 || (w === 1 && h === 1)) return withoutTopLevels(got, cap); const bitmap = await fitted(await createImageBitmap(new ImageData(new Uint8ClampedArray(got.levels[0].buffer), w, h), { premultiplyAlpha: "none", colorSpaceConversion: "none" }), cap); return { format, w: bitmap.width, h: bitmap.height, bitmap }; }
  if ((kind !== 37 && kind !== 43) || packed !== 0) throw new Error("its picture '" + (image.name ?? "") + "' is KTX2 of format " + kind + (packed ? " packed by scheme " + packed : "") + "; plain rgba8 and basis are read here");
  const levels = []; for (let k = 0; k < count; k++) { const from = Number(view.getBigUint64(80 + 24 * k, true)); levels.push(bytes.slice(from, from + Number(view.getBigUint64(88 + 24 * k, true)))); }
  return withoutTopLevels({ format, w, h, levels }, cap);
}

let plain = null;
const solid = (bytes, format) => { const id = newId("texture"); desk.engine.draw_texture(id, new Uint32Array([1, 1, 1]), 1, format, false, USE); desk.engine.draw_write_texture(id, 0, new Uint32Array([0, 0, 0, 1, 1, 1]), 4, 1, new Uint8Array(bytes)); return { id, gen: 1 }; };
function upload(is) {
  plain ??= { modelColor_: solid([255, 255, 255, 255], "rgba8unorm-srgb"), modelRelief_: solid([128, 128, 255, 255], "rgba8unorm"), modelRough_: solid([255, 255, 255, 255], "rgba8unorm"), modelGlow_: solid([255, 255, 255, 255], "rgba8unorm-srgb") };
  is.buffer = ownBuffer(is.bytes); is.none = EMPTY; const laid = new Map(), means = new Map();
  for (const [key, p] of is.pictures) {
    if (p.laid) { laid.set(key, p.laid); if (p.its) means.set(key, p.its); continue; }
    const mips = p.levels ? p.levels.length : 1 + Math.floor(Math.log2(Math.max(p.w, p.h))), t = { name: is.path, path: is.path, said: { source: p }, id: newId("texture"), gen: ++desk.gen, d: 1, mips, format: p.format }; laid.set(key, t);
    desk.engine.draw_texture(t.id, new Uint32Array([p.w, p.h, 1]), mips, p.format, false, p.isBlocks ? READ_ONLY : USE);
    if (p.levels) { p.levels.forEach((bytes, k) => { const w = Math.max(1, p.w >> k), h = Math.max(1, p.h >> k), across = Math.ceil(w / 4), down = Math.ceil(h / 4); if (p.isBlocks) desk.engine.draw_write_texture(t.id, k, new Uint32Array([0, 0, 0, 4 * across, 4 * down, 1]), 16 * across, down, bytes); else desk.engine.draw_write_texture(t.id, k, new Uint32Array([0, 0, 0, w, h, 1]), 4 * w, h, bytes); }); means.set(key, (p.its = p.mean ?? p.levels.at(-1))); mapBytes += p.levels.reduce((sum, level) => sum + level.byteLength, 0); }
    else { desk.engine.draw_image(t.id, 0, p.bitmap, 0, 0, p.w, p.h); p.bitmap.close(); owed.push(t); mapBytes += Math.round((p.w * p.h * 16) / 3); }
    p.laid = t; p.levels = p.bitmap = p.mean = null;
  }
  is.pictures = null;
  is.subs = is.looks.map((look, i) => {
    const form = newId("form"), at = {}; for (const name in plain) at[name] = laid.get(look[name]) ?? plain[name];
    desk.forms++; desk.engine.draw_form(form, new Float32Array(is.reach), new Uint32Array([is.buffer, look.offset, look.count]), new Uint32Array(0));
    return { key: is.path + "#" + i, form, look: { ...at, blend: look.blend, modelLook_: ownBuffer(new Float32Array([...look.color, ...look.glow, look.cut, look.rough, look.metal, look.relief, 0])) } };
  });
  is.slots = is.looks.map((look) => { const mean = means.get(look.modelColor_) ?? [255, 255, 255], c = [0, 1, 2].map((k) => Math.round(255 * Math.min(1, (mean[k] / 255) * Math.max(0, look.color[k]) ** (1 / 2.2)))); return { mini: btoa(String.fromCharCode(0, 0, 0, ...c, 0)), cut: look.cut > 0, gloss: [0, 0, look.rough, 1 - look.metal / 2], glow: look.glow.some((x) => x > 0) ? look.glow : undefined }; });
}
const owed = [];
export function settleModels() { for (let i = owed.length - 1; i >= 0; i--) if (buildMips(owed[i], null, false)) owed.splice(i, 1); }
