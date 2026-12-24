import { Buffer } from "./gpu.mjs";
import { layoutOf, FORMATS } from "./weave.mjs";

let next = 1;
const BUILT = { joints: "uint8x4", weights: "unorm8x4" };
const snorm = (v) => Math.round(Math.max(-1, Math.min(1, v)) * 32767), unorm = (v) => Math.round(Math.max(0, Math.min(1, v)) * 65535), byte = (v) => Math.round(Math.max(0, Math.min(1, v)) * 255);

export function normalsOf(positions, indices) {
  const out = new Float32Array(positions.length), many = indices ? indices.length : positions.length / 3;
  for (let i = 0; i < many; i += 3) {
    const a = 3 * (indices ? indices[i] : i), b = 3 * (indices ? indices[i + 1] : i + 1), c = 3 * (indices ? indices[i + 2] : i + 2);
    const ux = positions[b] - positions[a], uy = positions[b + 1] - positions[a + 1], uz = positions[b + 2] - positions[a + 2], vx = positions[c] - positions[a], vy = positions[c + 1] - positions[a + 1], vz = positions[c + 2] - positions[a + 2];
    const x = uy * vz - uz * vy, y = uz * vx - ux * vz, z = ux * vy - uy * vx;
    for (const k of [a, b, c]) { out[k] += x; out[k + 1] += y; out[k + 2] += z; }
  }
  for (let i = 0; i < out.length; i += 3) { const long = Math.hypot(out[i], out[i + 1], out[i + 2]) || 1; out[i] /= long; out[i + 1] /= long; out[i + 2] /= long; }
  return out;
}

export function boxOf(positions) {
  const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < positions.length; i += 3) for (let k = 0; k < 3; k++) { const v = positions[i + k]; if (v < min[k]) min[k] = v; if (v > max[k]) max[k] = v; }
  return positions.length ? { min, max } : { min: [0, 0, 0], max: [0, 0, 0] };
}

const wants = (levels, name) => levels.some((shape) => shape[name]);
function listOf(levels) {
  const list = [["position", "float32x3"], ["normal", "snorm16x4"]];
  if (wants(levels, "uvs")) list.push(["uv", "float32x2"]);
  if (wants(levels, "uvs1")) list.push(["uv1", "float32x2"]);
  if (wants(levels, "tangents")) list.push(["tangent", "snorm16x4"]);
  if (wants(levels, "colours")) list.push(["color", "unorm16x4"]);
  if (wants(levels, "surface")) list.push(["surface", "unorm8x4"]);
  if (wants(levels, "glow")) list.push(["glow", "float32x3"]);
  if (wants(levels, "joints")) list.push(["joints", levels.some((shape) => shape.joints instanceof Uint16Array) ? "uint16x4" : BUILT.joints], ["weights", BUILT.weights]);
  const own = new Map();
  for (const { extra } of levels) for (const name in extra ?? {}) own.set(name, extra[name].size);
  for (const [name, size] of own) list.push([name, size === 1 ? "float32" : "float32x" + size]);
  return list;
}

function fill(view, layout, start, name, count, values, size, encode, fallback) {
  const its = layout.at[name];
  if (!its) return;
  const [, Type] = FORMATS[its.format], wide = Type.BYTES_PER_ELEMENT, out = new Type(view.buffer), step = layout.stride / wide, first = (start * layout.stride + its.offset) / wide, across = FORMATS[its.format][2];
  if (values && size === across) {
    if (encode === snorm) { for (let i = 0, from = 0, to = first; i < count; i++, to += step) for (let k = 0; k < across; k++) { const v = values[from++]; out[to + k] = Math.round((v < -1 ? -1 : v > 1 ? 1 : v) * 32767); } }
    else if (encode === unorm) { for (let i = 0, from = 0, to = first; i < count; i++, to += step) for (let k = 0; k < across; k++) { const v = values[from++]; out[to + k] = Math.round((v < 0 ? 0 : v > 1 ? 1 : v) * 65535); } }
    else if (encode === null || encode === same) { for (let i = 0, from = 0, to = first; i < count; i++, to += step) for (let k = 0; k < across; k++) out[to + k] = values[from++]; }
    else for (let i = 0, from = 0, to = first; i < count; i++, to += step) for (let k = 0; k < across; k++) out[to + k] = encode(values[from++]);
    return;
  }
  if (values && size === 3 && encode === snorm) { for (let i = 0, from = 0, to = first; i < count; i++, to += step) { for (let k = 0; k < 3; k++) { const v = values[from++]; out[to + k] = Math.round((v < -1 ? -1 : v > 1 ? 1 : v) * 32767); } out[to + 3] = encode(fallback[3]); } return; }
  for (let i = 0; i < count; i++) for (let k = 0; k < across; k++) { const v = values && k < size ? values[i * size + k] : fallback[k]; out[first + i * step + k] = encode ? encode(v) : v; }
}

const same = (v) => v, FULL = [1, 1, 1, 1], NONE = [0, 0, 0, 0];
export class Mesh {
  constructor(given, isKept = false) {
    this.id = next++; this.source = null; this.dots = null;
    const levels = Array.isArray(given) ? given : [given];
    if (isKept) this.source = levels[0];
    this.lay(levels);
  }
  lay(levels) {
    const layout = (this.layout = layoutOf(listOf(levels))), whole = (shape) => (shape.within === undefined ? shape.positions.length / 3 : 0), longOf = (shape) => (shape.within !== undefined ? 0 : shape.indices ? shape.indices.length : whole(shape));
    const vertices = levels.reduce((sum, shape) => sum + whole(shape), 0), count = levels.reduce((sum, shape) => sum + longOf(shape), 0), laid = [];
    const bytes = new Uint8Array(Math.max(4, vertices * layout.stride)), index = new Uint32Array(count);
    let v = 0, n = 0;
    this.levels = levels.map((shape) => {
      if (shape.within !== undefined) { const { base, first } = laid[shape.within], level = { base, first, count: shape.count, parts: [{ first, count: shape.count }], to: shape.to ?? Infinity }; laid.push(level); return level; }
      const many = whole(shape), normals = shape.normals ?? normalsOf(shape.positions, shape.indices), long = shape.indices ? shape.indices.length : many;
      fill(bytes, layout, v, "position", many, shape.positions, 3, null, NONE);
      fill(bytes, layout, v, "normal", many, normals, 3, snorm, NONE);
      fill(bytes, layout, v, "uv", many, shape.uvs, 2, null, NONE);
      fill(bytes, layout, v, "uv1", many, shape.uvs1, 2, null, NONE);
      fill(bytes, layout, v, "tangent", many, shape.tangents, 4, snorm, [1, 0, 0, 1]);
      fill(bytes, layout, v, "color", many, shape.colours, shape.colours && shape.colours.length === 3 * many ? 3 : 4, unorm, FULL);
      fill(bytes, layout, v, "surface", many, shape.surface, 4, byte, [1, 0, 1, 0]);
      fill(bytes, layout, v, "glow", many, shape.glow, 3, null, NONE);
      fill(bytes, layout, v, "joints", many, shape.joints, 4, same, NONE);
      fill(bytes, layout, v, "weights", many, shape.weights, 4, byte, [1, 0, 0, 0]);
      for (const name in layout.at) if (!KNOWN.has(name)) { const its = shape.extra?.[name], size = its?.size ?? 1; fill(bytes, layout, v, name, many, its?.data, size, null, NONE); }
      if (shape.indices) index.set(shape.indices, n); else for (let i = 0; i < long; i++) index[n + i] = i;
      const level = { base: v, first: n, count: long, parts: shape.parts?.length ? shape.parts.map((part) => ({ ...part, first: n + part.first })) : [{ first: n, count: long }], to: shape.to ?? Infinity };
      v += many; n += long; laid.push(level);
      return level;
    });
    this.vertices = this.vertices ? (this.vertices.room(bytes.length), this.vertices.write(0, bytes), this.vertices) : new Buffer(bytes.length, bytes);
    this.index = this.index ? (this.index.room(index.byteLength), this.index.write(0, index), this.index) : new Buffer(Math.max(4, index.byteLength), index);
    this.box = levels[0].box ?? boxOf(levels[0].positions);
    const { min, max } = this.box;
    this.centre = [0, 1, 2].map((k) => (min[k] + max[k]) / 2);
    this.radius = levels[0].radius ?? Math.hypot(...[0, 1, 2].map((k) => (max[k] - min[k]) / 2));
    this.parts = this.levels[0].parts.length;
    this.triangles = this.levels[0].count / 3;
    this.gen = (this.gen ?? 0) + 1;
  }
  drop() { this.dots?.drop(); this.dots = null; this.vertices.drop(); this.index.drop(); this.vertices = this.index = null; }
}
const KNOWN = new Set(["position", "normal", "uv", "uv1", "tangent", "color", "surface", "glow", "joints", "weights"]);
