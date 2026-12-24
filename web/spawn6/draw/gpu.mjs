import { desk, newId, dropId, bytesOf } from "./desk.mjs";

const USAGE = 508, FROM = 1, TO = 2, READ = 4, STORE = 8, DRAW = 16;
export const CAMERAS = 1, PASSES = 3, CAMERA_STRIDE = 512, PASS_STRIDE = 256;
const LIMITS = ["maxTextureDimension2D", "maxTextureDimension3D", "maxTextureArrayLayers", "maxSampledTexturesPerShaderStage", "maxStorageBuffersPerShaderStage", "maxStorageTexturesPerShaderStage", "maxUniformBuffersPerShaderStage", "maxStorageBufferBindingSize", "maxBufferSize", "maxColorAttachments", "maxColorAttachmentBytesPerSample", "maxComputeWorkgroupsPerDimension", "maxComputeInvocationsPerWorkgroup", "maxBindingsPerBindGroup"];

export function learn(engine) {
  desk.engine = engine;
  const said = engine.draw_limits();
  LIMITS.forEach((name, i) => { desk.limits[name] = said[i]; });
  desk.features = new Set(engine.draw_features());
}

let gens = 1;
export const held = { bytes: 0 };
const BLOCKS = [[/^bc[14]|^etc2-rgb8|^eac-r11/, 4], [/^bc|^etc2|^eac|^astc-4x4/, 8], [/^astc/, 4], [/^depth24|^depth32float$|^rgb10|^rg11|^rgb9/, 32], [/^depth32float-/, 40], [/^depth16/, 16]], LANES = { r: 1, rg: 2, rgba: 4, bgra: 4 };
export function bitsOf(format) { for (const [is, bits] of BLOCKS) if (is.test(format)) return bits; const [, lanes, wide] = /^(rgba|bgra|rg|r)(\d+)/.exec(format) ?? [, "rgba", "8"]; return LANES[lanes] * wide; }
const bytesFor = ({ wide, high, layers, mips, format, solid }) => { let sum = 0; for (let mip = 0; mip < mips; mip++) sum += Math.max(1, wide >> mip) * Math.max(1, high >> mip) * (solid ? Math.max(1, layers >> mip) : layers); return sum * bitsOf(format) / 8; };
export class Buffer {
  constructor(bytes, given = null) { this.id = newId("buffer"); this.size = 0; this.gen = 0; this.turn = 0; this.room(bytes); if (given) this.write(0, given); }
  room(bytes) {
    if (bytes <= this.size) return false;
    held.bytes -= this.size;
    this.size = Math.ceil(Math.max(16, bytes) / 16) * 16;
    held.bytes += this.size;
    desk.engine.draw_buffer(this.id, this.size, USAGE);
    this.gen = gens++;
    return true;
  }
  write(offset, view) {
    let bytes = bytesOf(view);
    if (bytes.length & 3) { const whole = new Uint8Array((bytes.length + 3) & ~3); whole.set(bytes); bytes = whole; }
    if (bytes.length) { this.turn++; desk.engine.draw_write(this.id, offset, bytes); }
  }
  sync(list) {
    const { data, wide } = list, one = wide * data.BYTES_PER_ELEMENT;
    if (this.room(data.byteLength) || list.grew) this.write(0, data.subarray(0, Math.max(1, list.count) * wide));
    else if (list.high > list.low) this.write(list.low * one, data.subarray(list.low * wide, list.high * wide));
    else return false;
    list.sent();
    return true;
  }
  drop() { if (this.id) held.bytes -= this.size; dropId("buffer", this.id); this.id = 0; }
}

const NO_TARGET = /snorm|rgb9e5|^bc|^etc|^astc|^r16unorm|^rg16unorm/;
export const mipsOf = (wide, high) => 1 + Math.floor(Math.log2(Math.max(wide, high, 1)));
export class Texture {
  constructor({ wide, high, layers = 1, mips = 1, format = "rgba8unorm", solid = false, stores = false }) {
    this.id = newId("texture");
    this.make({ wide, high, layers, mips, format, solid, stores });
  }
  make(want) {
    Object.assign(this, want);
    const { wide, high, layers, mips, format, solid, stores } = this, most = solid ? desk.limits.maxTextureDimension3D : desk.limits.maxTextureDimension2D;
    if (wide > most || high > most) throw new Error("a picture of " + wide + " x " + high + " is larger than this device's " + most);
    const usage = FROM | TO | READ | (NO_TARGET.test(format) ? 0 : DRAW) | (stores ? STORE : 0);
    if (!desk.engine.draw_texture(this.id, new Uint32Array([wide, high, layers]), mips, format, solid, usage)) throw new Error("'" + format + "' is no picture format of this device");
    held.bytes -= this.bytes ?? 0; held.bytes += this.bytes = bytesFor(this);
    this.gen = gens++;
    return this;
  }
  fit(wide, high) { if (wide === this.wide && high === this.high) return false; this.make({ wide, high }); return true; }
  write(bytes, { mip = 0, x = 0, y = 0, z = 0, wide = Math.max(1, this.wide >> mip), high = Math.max(1, this.high >> mip), layers = 1, row, rows = high }) { desk.engine.draw_write_texture(this.id, mip, new Uint32Array([x, y, z, wide, high, layers]), row, rows, bytesOf(bytes)); }
  paint(source, layer = 0, x = 0, y = 0, wide = this.wide, high = this.high) { if (!desk.engine.draw_image(this.id, layer, source, x, y, wide, high)) throw new Error("this source is no picture"); }
  shrink(weighed = false) {
    if (this.mips < 2) return true;
    const program = own(MIP.replace("WEIGHED", String(weighed)), "bind 1 0 2 texture f32 2d\ntarget " + this.format + " 15");
    if (!program.ready) return false;
    const groups = [];
    for (let layer = 0; layer < this.layers; layer++) for (let mip = 1; mip < this.mips; mip++) {
      const group = makeGroup(program, [viewRow(0, this, "2d", mip - 1, 1, layer, 1)]);
      groups.push(group);
      drawPass({ colours: [{ id: this.id, layer, mip }], items: [plain(program, group)] });
    }
    for (const group of groups) dropId("group", group);
    return true;
  }
  drop() { held.bytes -= this.bytes; this.bytes = 0; dropId("texture", this.id); this.id = 0; }
}

const CORNERS = "@vertex fn vertex_(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0); }\n";
const MIP = "@group(1) @binding(0) var source_: texture_2d<f32>;\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let most = vec2i(textureDimensions(source_)) - 1; let at = 2 * vec2i(p.xy); var sum = vec4f(0.0); var plain = vec4f(0.0); for (var k = 0; k < 4; k++) { let c = textureLoad(source_, min(at + vec2i(k & 1, k >> 1), most), 0); sum += vec4f(c.rgb * c.a, c.a); plain += c; } if (WEIGHED && sum.a > 0.0) { return vec4f(sum.rgb / sum.a, sum.a * 0.25); } return plain * 0.25; }";
const owns = new Map();
function own(words, state) {
  const key = state + words;
  let program = owns.get(key);
  if (!program) owns.set(key, (program = screenProgram(state, words, "the drawing part's own shader")));
  return program;
}
export const screenProgram = (state, words, where) => makeProgram(state + "\nshape triangle-list 0 ccw none\nvertex vertex_\nfragment fragment_", CORNERS + words, where);

const PENDING = 0, READY = 1;
const known = new Map(), waiting = new Set();
export class Program {
  constructor(id, where) { this.id = id; this.where = where; this.ready = false; this.lost = null; this.users = 0; }
  get done() { return this.ready || this.lost !== null; }
}
export function makeProgram(state, words, where) {
  const key = state + "\n\n" + words;
  let program = known.get(key);
  if (program) return program;
  program = new Program(newId("program"), where);
  program.words = words;
  known.set(key, program);
  const fault = desk.engine.draw_program(program.id, state, words);
  if (fault) { program.lost = fault; throw new Error(where + ": " + fault); }
  waiting.add(program);
  return program;
}
export function settlePrograms(onLost) {
  let news = false;
  for (const program of waiting) {
    const state = desk.engine.draw_program_state(program.id);
    if (state === PENDING) continue;
    waiting.delete(program);
    news = true;
    if (state === READY) program.ready = true;
    else { program.lost = desk.engine.draw_program_fault(program.id) || "the shader was refused"; onLost(program); }
  }
  return news;
}
export const pendingPrograms = () => waiting.size;
export const allPrograms = () => known;

const DIMS = { "2d": 0, "2d-array": 1, "3d": 2 };
export const bufferRow = (binding, buffer) => [binding, 0, buffer.id, 0, 0, 0, 0, 0];
export const viewRow = (binding, texture, dimension = "2d", mip = 0, mips = 0, layer = 0, layers = dimension === "2d" ? 1 : 0) => [binding, 1, texture.id, DIMS[dimension], mip, mips, layer, layers];
export function makeGroup(program, rows, id = newId("group")) {
  const flat = new Uint32Array(rows.length * 8);
  rows.forEach((row, i) => flat.set(row, i * 8));
  if (!desk.engine.draw_group(id, program.id, flat)) throw new Error(program.where + ": one of its bindings is not there");
  return id;
}

const NO_BOX = [0, 0, 0, 0], NO_BLEND = [0, 0, 0, 0];
let words = new Float64Array(256), at = 0;
const push = (value) => { if (at === words.length) { const more = new Float64Array(words.length * 2); more.set(words); words = more; } words[at++] = value; };
export function drawPass({ camera = 0, own = 0, stencil = 0, blend = NO_BLEND, viewport = NO_BOX, scissor = viewport, depth = null, colours = [], items }) {
  at = 0;
  push(camera); push(own); push(stencil);
  for (const value of blend) push(value);
  for (const value of viewport) push(value);
  for (const value of scissor) push(value);
  push(depth ? depth.id : 0); push(depth?.layer ?? 0); push(depth?.load ? 1 : 0); push(depth?.clear ?? 0);
  push(colours.length);
  for (const colour of colours) { push(colour.id); push(colour.layer ?? 0); push(colour.mip ?? 0); push(colour.load ? 1 : 0); for (const value of colour.clear ?? NO_BLEND) push(value); }
  push(items.length);
  for (const item of items) for (let k = 0; k < 5; k++) push(item[k] ?? 0);
  return desk.engine.draw_pass(words.subarray(0, at));
}
export const plain = (program, group, corners = 3, instances = 1) => [2, program.id, group, corners, instances];
export const counted = (program, group, buffer, offset = 0) => [3, program.id, group, buffer.id, offset];
export const batched = (batch, begin, count) => [4, batch, begin, count, 0];
export function compute(program, group, x, y = 1, z = 1, camera = 0, own = 0) { return program.ready && desk.engine.draw_count(camera, own, program.id, group, x, y, z, 0, 0); }
