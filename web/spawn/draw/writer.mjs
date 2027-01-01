import { FORMATS } from "./link.mjs";
import { layoutOf, COPY_BYTES } from "./programs.mjs";

const HALF_F = new Float32Array(1), HALF_U = new Uint32Array(HALF_F.buffer);
export function half(value) {
  HALF_F[0] = value; const x = HALF_U[0], sign = (x >>> 16) & 0x8000, e = ((x >>> 23) & 255) - 112, m = x & 0x7fffff;
  if (e >= 31) return sign | 0x7c00 | (((x >>> 23) & 255) === 255 && m ? 0x200 : 0);
  if (e <= 0) return e < -10 ? sign : sign | (((m | 0x800000) + (1 << (13 - e))) >> (14 - e));
  return sign + (e << 10) + ((m + 0x1000) >> 13);
}
export const halfOf = (h) => { const e = (h >> 10) & 31, m = h & 1023, s = h & 0x8000 ? -1 : 1; return s * (e === 0 ? m / 16777216 : e === 31 ? (m ? NaN : Infinity) : (1 + m / 1024) * 2 ** (e - 15)); };

const LANE = /^([a-z]+)(\d+)(?:x(\d))?(-bgra)?$/;
const VIEWS = { float32: "f32", float16: "u16", uint8: "u8", uint16: "u16", uint32: "u32", sint8: "i8", sint16: "i16", sint32: "i32", unorm8: "u8", unorm16: "u16", snorm8: "i8", snorm16: "i16" };
const SHIFT = { 8: 0, 16: 1, 32: 2 };
const held = (v, least, most) => "(" + v + " > " + most + " ? " + most + " : " + v + " > " + least + " ? " + v + " : " + least + ")";
const INTO = {
  float32: (v) => v, float16: (v) => "half(" + v + ")", uint32: (v) => v, sint32: (v) => v,
  uint8: (v) => held(v, 0, 255), uint16: (v) => held(v, 0, 65535), sint8: (v) => held(v, -128, 127), sint16: (v) => held(v, -32768, 32767),
  unorm8: (v) => held(v, 0, 1) + " * 255 + 0.5", unorm16: (v) => held(v, 0, 1) + " * 65535 + 0.5",
  snorm8: (v) => "Math.round(" + held(v, -1, 1) + " * 127)", snorm16: (v) => "Math.round(" + held(v, -1, 1) + " * 32767)",
};
const FROM = { unorm8: 255, unorm16: 65535, snorm8: 127, snorm16: 32767 };

function lanesOf(attributes, layout) {
  const out = [];
  for (const name in attributes) {
    const format = attributes[name], at = layout.at[name];
    if (format === "unorm10-10-10-2") { out.push({ name, packed: true, at, count: 4 }); continue; }
    const met = LANE.exec(format), kind = met[1] + met[2], count = +(met[3] ?? 1);
    out.push({ name, kind, count, at, view: VIEWS[kind], shift: SHIFT[met[2]], wide: +met[2] / 8, order: met[4] ? [2, 1, 0, 3] : [0, 1, 2, 3] });
  }
  return out;
}

function writes(lanes, given) {
  const lines = []; let k = 0;
  for (const lane of lanes) {
    if (lane.packed) { const [r, g, b, a] = [0, 1, 2, 3].map(() => given + k++); lines.push("w.u32[(o + " + lane.at + ") >> 2] = (" + held(r, 0, 1) + " * 1023 + 0.5 & 1023) | (" + held(g, 0, 1) + " * 1023 + 0.5 & 1023) << 10 | (" + held(b, 0, 1) + " * 1023 + 0.5 & 1023) << 20 | (" + held(a, 0, 1) + " * 3 + 0.5) << 30;"); continue; }
    for (let i = 0; i < lane.count; i++) lines.push("w." + lane.view + "[(o + " + (lane.at + lane.order[i] * lane.wide) + ") >> " + lane.shift + "] = " + INTO[lane.kind](given + k++) + ";");
  }
  return { lines, count: k };
}

function clears(lanes, from, to) {
  const taken = new Set();
  for (const lane of lanes) for (let i = 0; i < (lane.packed ? 4 : lane.count * lane.wide); i++) taken.add(lane.at + i);
  const out = [];
  for (let i = from; i < to; i++) if (!taken.has(i)) out.push("w.u8[o + " + i + "] = 0;");
  return out;
}

export class Bytes {
  constructor(size = 65536) { this.top = 0; this.lay(new ArrayBuffer(size)); }
  lay(buffer) {
    this.room = buffer.byteLength; this.u8 = new Uint8Array(buffer); this.i8 = new Int8Array(buffer); this.u16 = new Uint16Array(buffer); this.i16 = new Int16Array(buffer);
    this.u32 = new Uint32Array(buffer); this.i32 = new Int32Array(buffer); this.f32 = new Float32Array(buffer);
  }
  need(size) { if (this.top + size <= this.room) return; let room = this.room; while (room < this.top + size) room *= 2; const was = this.u8; this.lay(new ArrayBuffer(room)); this.u8.set(was.subarray(0, this.top)); }
  taken() { return this.u8.slice(0, this.top); }
}

const shapes = new Map();
export function shapeOf(attributes = {}, instanceAttributes = {}) {
  const key = JSON.stringify([attributes, instanceAttributes]); let one = shapes.get(key); if (one) return one;
  for (const table of [attributes, instanceAttributes]) for (const name in table) if (!FORMATS[table[name]]) throw new Error("attributes." + name + ": '" + table[name] + "' is no vertex format");
  const layout = layoutOf(attributes, 12), copy = layoutOf(instanceAttributes, COPY_BYTES), lanes = lanesOf(attributes, layout), more = lanesOf(instanceAttributes, copy);
  const { lines, count } = writes(lanes, "a"), names = Array.from({ length: count }, (_, i) => "a" + i);
  const make = Function("half", "return (w) => function vertex(x, y, z" + names.map((n) => ", " + n + " = 0").join("") + ") { let o = w.top; if (o + " + layout.stride + " > w.room) w.need(" + layout.stride + "); w.f32[o >> 2] = x; w.f32[(o + 4) >> 2] = y; w.f32[(o + 8) >> 2] = z; " + [...lines, ...clears(lanes, 12, layout.stride)].join(" ") + " w.top = o + " + layout.stride + "; };")(half);
  const own = writes(more, "a"), copyNames = Array.from({ length: own.count }, (_, i) => "a" + i);
  const copies = Function("half", "return (w, o, given) => { const [" + copyNames.map((n) => n + " = 0").join(", ") + "] = given; " + [...own.lines, ...clears(more, COPY_BYTES, copy.stride)].join(" ") + " };")(half);
  one = { attributes, instanceAttributes, layout, copy, lanes, make, copies }; shapes.set(key, one); return one;
}

export function read(shape, bytes, name, solid = Infinity) {
  const stride = shape.layout.stride, count = Math.min(solid, bytes.length / stride), views = new Bytes(4); views.lay(bytes.buffer.byteLength % 4 ? bytes.slice().buffer : bytes.buffer);
  if (name === "at") { const out = new Float32Array(3 * count); for (let i = 0; i < count; i++) for (let k = 0; k < 3; k++) out[3 * i + k] = views.f32[(i * stride) / 4 + k]; return out; }
  const lane = shape.lanes.find((l) => l.name === name); if (!lane || lane.packed) return undefined;
  const whole = /^[us]int/.test(lane.kind), out = whole ? new Uint32Array(lane.count * count) : new Float32Array(lane.count * count), from = views[lane.view], over = FROM[lane.kind];
  for (let i = 0; i < count; i++) for (let k = 0; k < lane.count; k++) { const v = from[(i * stride + lane.at + lane.order[k] * lane.wide) >> lane.shift]; out[lane.count * i + k] = over ? Math.max(-1, v / over) : lane.kind === "float16" ? halfOf(v) : v; }
  return out;
}

export function turned(c, o, x, y, z, out, at) {
  const qx = c[o + 3], qy = c[o + 4], qz = c[o + 5], qw = c[o + 6], tx = 2 * (qy * z - qz * y), ty = 2 * (qz * x - qx * z), tz = 2 * (qx * y - qy * x);
  out[at] = x + qw * tx + qy * tz - qz * ty; out[at + 1] = y + qw * ty + qz * tx - qx * tz; out[at + 2] = z + qw * tz + qx * ty - qy * tx;
}
export function place(c, o, x, y, z, out, at) { turned(c, o, x * c[o + 7], y * c[o + 8], z * c[o + 9], out, at); out[at] += c[o]; out[at + 1] += c[o + 1]; out[at + 2] += c[o + 2]; }
