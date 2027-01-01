import { desk, newId, dropId, tell } from "./desk.mjs";
import { FORMATS, sampledAs } from "./link.mjs";
import { mend } from "./mend.mjs";
import { unmixed } from "./unmixed.mjs";
import { rewriting } from "./rewriter.mjs";
import { revealed } from "../device/device.mjs";

const PENDING = 0, READY = 1;
const known = new Map();
const LANES = ["mesh", "row", "copy"];
export const COPY_BYTES = 40;

export function layoutOf(attributes, begins) {
  const at = {}; let offset = begins;
  for (const name in attributes) { const f = FORMATS[attributes[name]]; if (!f) throw new Error("'" + attributes[name] + "' is no vertex format"); offset = (offset + 3) & ~3; at[name] = offset; offset += f[1]; }
  return { at, stride: (offset + 3) & ~3 };
}

const blendWords = (part) => [part?.operation ?? "add", part?.srcFactor ?? "one", part?.dstFactor ?? "zero"].join(" ");
export const OVER = { color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha" }, alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha" } };
export const blendOf = (said) => (typeof said === "object" ? said : said ? OVER : null);
const face = (f) => [f?.compare ?? "always", f?.failOp ?? "keep", f?.depthFailOp ?? "keep", f?.passOp ?? "keep"].join(" ");

function resourceLine(row) {
  const head = "bind " + row.group + " " + row.binding + " " + row.stages + " ";
  if (row.resource === "buffer") return head + (row.access === "uniform" ? "uniform" : row.access === "read_write" ? "write" : "read");
  if (row.resource === "sampler") return head + "sampler " + (/Compare|_comparison|shadow/.test(row.type + row.name) ? "comparison" : row.name === "nearestSampler" ? "nearest" : "filtering");
  if (row.resource === "storage texture") return head + "storage " + row.format + " " + row.dimension;
  const kind = row.sample ?? sampledAs(row.format), loaded = kind === "f32" && /32float$/.test(row.format ?? "") && !desk.features.has("float32-filterable");
  return head + "texture " + (loaded ? "loaded" : kind) + " " + row.dimension;
}

export function stateOf(linked, look) {
  const lines = linked.groups[1].map(resourceLine);
  if (look.compute) return [...lines, "compute compute_"].join("\n");
  if (look.lanes) for (const [slot, name] of LANES.entries()) {
    const list = linked.vertex.filter((v) => v.from === name); if (slot === 2 && list.length === 0) continue;
    const lane = look.lanes[name];
    lines.push("lane " + lane.stride + " " + lane.step + list.map((v) => " " + v.location + ":" + v.format + ":" + (lane.at[v.name] ?? 0)).join(""));
  }
  for (const t of look.targets) lines.push("target " + t.format + " " + (t.mask ?? 15) + (t.blend ? " " + blendWords(t.blend.color) + " " + blendWords(t.blend.alpha) : ""));
  const p = look.pipeline ?? {};
  if (look.depth) {
    lines.push("depth " + look.depth + " " + (p.depthWriteEnabled === false ? 0 : 1) + " " + (p.depthCompare ?? "less-equal") + " " + (p.depthBias ?? 0) + " " + (p.depthBiasSlopeScale ?? 0) + " " + (p.depthBiasClamp ?? 0));
    if (/stencil/.test(look.depth) && (p.stencilFront || p.stencilBack)) lines.push("stencil " + (p.stencilReadMask ?? 0xffffffff) + " " + (p.stencilWriteMask ?? 0xffffffff) + " " + face(p.stencilFront ?? p.stencilBack) + " " + face(p.stencilBack ?? p.stencilFront));
  }
  const shape = p.topology ?? "triangle-list";
  lines.push("shape " + shape + " " + (/strip/.test(shape) ? 1 : 0) + " " + (p.frontFace ?? "ccw") + " " + (p.cullMode ?? "none"), "vertex vertex_");
  if (linked.entries.includes("fragment_")) lines.push("fragment fragment_");
  return lines.join("\n");
}

export function makeProgram(state, wgsl, where, isLight = false, plain = undefined, clean = undefined) {
  const key = state + "\n\n" + wgsl; let one = known.get(key);
  if (one) { one.used = desk.frame; return one; }
  one = { id: newId("program"), done: false, isReady: false, isLost: false, where, key, used: desk.frame, groups: 0 };
  known.set(key, one);
  one.isLight = isLight; one.state = state; one.wgsl = clean ?? unmixed(wgsl); one.plain = plain;
  if (mayBegin(one)) begin(one); else queued.push(one);
  return one;
}

const parses = (wgsl) => { parsedBy = performance.now() + wgsl.length / 1024 * PARSE_MS_PER_KB / PARSE_SHARE; };
const isParsing = (now) => revealed() && now < parsedBy;
const mayBegin = (one) => hasRoom(one) && (one.wgsl.length <= SHORT_WGSL || !isParsing(performance.now()));

function begin(one) {
  one.from = performance.now(); if (one.wgsl.length > SHORT_WGSL) parses(one.wgsl);
  const fault = desk.engine.draw_program(one.id, one.state, one.wgsl);
  if (fault !== undefined && fault !== null && !again(one)) { one.done = true; one.isLost = true; one.fault = fault; tell(new Error(fault), one.where); }
  else waiting.add(one);
}

function again(one) {
  if (one.isMended) return false; one.isMended = true;
  const wgsl = mend(one.wgsl); if (wgsl === one.wgsl) return false; const fault = desk.engine.draw_program(one.id, one.state, wgsl); if (fault !== undefined && fault !== null) return false; waiting.add(one); return true;
}
export const isHeavy = (one) => !one.isLight && one.wgsl.length > HEAVY_WGSL;
const hasRoom = (one) => !isHeavy(one) || [...waiting].filter((other) => isHeavy(other) && !other.isShelved).length < heavyAtOnce(globalThis.navigator?.deviceMemory);
export const heavyAtOnce = (gigabytes) => Math.max(1, Math.min(HEAVY_MOST, Math.floor((gigabytes ?? Infinity) / GIGABYTES_EACH)));
const SHORT_WGSL = 16384, PARSE_MS_PER_KB = 0.7, PARSE_SHARE = 0.25;
let parsedBy = 0;
const HEAVY_WGSL = 65536, HEAVY_MOST = 4, GIGABYTES_EACH = 2, STUCK_MS = 30000, waiting = new Set(), queued = [];
export const pendingPrograms = () => [...waiting].filter((one) => !one.isShelved).length + queued.length + rewriting();
export const isStuck = (one) => !one.done && waiting.has(one) && performance.now() - one.from > STUCK_MS;
export function shelve(programs) {
  for (const one of programs) {
    if (one.done) continue;
    if (waiting.has(one)) one.isShelved = true;
    else { queued.splice(queued.indexOf(one), 1); known.delete(one.key); dropId("program", one.id); }
  }
}
export const allPrograms = () => known;
export function settlePrograms() {
  for (const one of waiting) {
    const is = desk.engine.draw_program_state(one.id); if (is === PENDING) continue;
    if (is !== READY && again(one)) continue;
    waiting.delete(one); one.done = true; one.isReady = is === READY; one.isLost = !one.isReady; desk.gen++;
    if (one.isLost) { one.fault = desk.engine.draw_program_fault(one.id) || "the device refused this program"; tell(new Error(one.fault), one.where); }
  }
  while (queued.length > 0 && mayBegin(queued[0])) begin(queued.shift());
  refine(performance.now());
}
const QUIET_MS = 5000;
let refining = null, busyAt = 0;
export function refine(now) {
  if (refining) {
    const { one, id } = refining, is = desk.engine.draw_program_state(id); if (is === PENDING) return;
    refining = null;
    if (is === READY && known.get(one.key) === one) { one.spare = one.id; one.id = id; desk.gen++; } else dropId("program", id);
  }
  if (waiting.size > 0 || queued.length > 0) { busyAt = now; return; }
  if (now - busyAt < QUIET_MS || heavyAtOnce(globalThis.navigator?.deviceMemory) < HEAVY_MOST) return;
  if (isParsing(performance.now())) return;
  const one = [...known.values()].find((other) => other.plain !== undefined && other.isReady); if (!one) return;
  parses(one.plain);
  const id = newId("program"), fault = desk.engine.draw_program(id, one.state, unmixed(one.plain)); one.plain = undefined;
  if (fault !== undefined && fault !== null) dropId("program", id); else refining = { one, id };
}
export function sweepPrograms(inUse) { for (const [key, one] of known) if (one.done && !one.generic && !inUse.has(one) && desk.frame - one.used > 1800) { known.delete(key); dropId("program", one.id); dropId("program", one.spare); } }

const CORNER = "@vertex fn vertex_(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0); }\n";
const TEXT = {
  mip: "@group(1) @binding(0) var source_: texture_2d<f32>;\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let most = vec2i(textureDimensions(source_)) - 1; let at = 2 * vec2i(p.xy); var sum = vec4f(0.0); var plain = vec4f(0.0); for (var k = 0; k < 4; k++) { let c = textureLoad(source_, min(at + vec2i(k & 1, k >> 1), most), 0); sum += vec4f(c.rgb * c.a, c.a); plain += c; } if (WEIGHED && sum.a > 0.0) { return vec4f(sum.rgb / sum.a, sum.a * 0.25); } return plain * 0.25; }",
  grow: "@group(0) @binding(4) var smooth_: sampler;\n@group(1) @binding(0) var source_: texture_2d<f32>;\n@group(1) @binding(1) var<uniform> box: vec4f;\nfn at_(p: vec2f, n: vec2f) -> vec4f { return textureSampleLevel(source_, smooth_, p / n, 0.0); }\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let n = vec2f(textureDimensions(source_)); let s = clamp((p.xy - box.xy) / box.zw, vec2f(0.0), vec2f(1.0)) * n; let t = floor(s - 0.5) + 0.5; let f = s - t; let w0 = f * (-0.5 + f * (1.0 - 0.5 * f)); let w1 = 1.0 + f * f * (-2.5 + 1.5 * f); let w2 = f * (0.5 + f * (2.0 - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f); let w12 = w1 + w2; let m = t + w2 / w12; let low = t - 1.0; let high = t + 2.0; let sum = at_(vec2f(m.x, low.y), n) * (w12.x * w0.y) + at_(vec2f(low.x, m.y), n) * (w0.x * w12.y) + at_(m, n) * (w12.x * w12.y) + at_(vec2f(high.x, m.y), n) * (w3.x * w12.y) + at_(vec2f(m.x, high.y), n) * (w12.x * w3.y); let smoothed = sum / (w12.x * (w0.y + w12.y + w3.y) + w12.y * (w0.x + w3.x)); let a = at_(t, n); let b = at_(t + vec2f(1.0, 0.0), n); let c = at_(t + vec2f(0.0, 1.0), n); let d = at_(t + 1.0, n); let sharpened = smoothed + 0.25 * (smoothed - 0.25 * (a + b + c + d)); return clamp(sharpened, min(a, min(b, min(c, d))), max(a, max(b, max(c, d)))); }",
  lay: "@group(0) @binding(4) var smooth_: sampler;\n@group(1) @binding(0) var source_: texture_2d<f32>;\n@group(1) @binding(1) var<uniform> box: vec4f;\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let n = vec2f(textureDimensions(source_)); let at = clamp((p.xy - box.xy) / box.zw, vec2f(0.0), vec2f(1.0)) * n; let wide = max(n / box.zw, vec2f(1e-5)); let mid = floor(at - 0.5) + 0.5; let sharp = mid + clamp((at - mid - 0.5) / min(wide, vec2f(1.0)) + 0.5, vec2f(0.0), vec2f(1.0)); return textureSampleLevel(source_, smooth_, sharp / n, 0.0); }",
  surfaceColor: "@group(0) @binding(4) var smooth_: sampler;\n@group(1) @binding(0) var color: texture_2d<f32>;\n@group(1) @binding(1) var height: texture_2d<f32>;\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let uv = p.xy / SIDE; return vec4f(textureSampleLevel(color, smooth_, uv, 0.0).rgb, textureSampleLevel(height, smooth_, uv, 0.0).r); }",
  surfaceNormal: "@group(0) @binding(4) var smooth_: sampler;\n@group(1) @binding(0) var normal: texture_2d<f32>;\n@group(1) @binding(1) var rough: texture_2d<f32>;\n@group(1) @binding(2) var metal: texture_2d<f32>;\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { let uv = p.xy / SIDE; return vec4f(textureSampleLevel(normal, smooth_, uv, 0.0).xy, textureSampleLevel(rough, smooth_, uv, 0.0).r, 1.0 - textureSampleLevel(metal, smooth_, uv, 0.0).r); }",
};
const BINDS = { mip: ["texture f32 2d"], lay: ["texture f32 2d", "uniform"], grow: ["texture f32 2d", "uniform"], surfaceColor: ["texture f32 2d", "texture f32 2d"], surfaceNormal: ["texture f32 2d", "texture f32 2d", "texture f32 2d"] };

export function generic(kind, format, more = {}) {
  let text = CORNER + TEXT[kind]; for (const name in more) text = text.replaceAll(name, () => String(more[name]));
  const state = [...BINDS[kind].map((b, i) => "bind 1 " + i + " 2 " + b), "target " + format + " 15", "shape triangle-list 0 ccw none", "vertex vertex_", "fragment fragment_"].join("\n");
  const one = makeProgram(state, text, "the drawing part's own '" + kind + "'"); one.generic = true; return one;
}

export function wipe(formats, depth) {
  const integer = formats.map((f) => ({ f32: "vec4f", u32: "vec4u", i32: "vec4i" })[sampledAs(f)]);
  const text = "@vertex fn vertex_(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 1.0, 1.0); }\n" + (formats.length ? "struct Out { " + integer.map((t, i) => "@location(" + i + ") c" + i + ": " + t).join(", ") + " }\n@fragment fn fragment_() -> Out { return Out(" + integer.map((t) => t + "()").join(", ") + "); }" : "@fragment fn fragment_() {}");
  const state = [...formats.map((f) => "target " + f + " 15"), ...(depth ? ["depth " + depth + " 1 always 0 0 0"] : []), "shape triangle-list 0 ccw none", "vertex vertex_", "fragment fragment_"].join("\n");
  const one = makeProgram(state, text, "the drawing part's own 'wipe'"); one.generic = true; return one;
}

export function makeGroup(id, program, rows) {
  const flat = new Uint32Array(rows.length * 8); rows.forEach((row, i) => flat.set(row, i * 8));
  return desk.engine.draw_group(id, program.id, flat);
}
const NO_BOX = [0, 0, 0, 0], NO_BLEND = [0, 0, 0, 0];
let passWords = new Float64Array(256);
function putAll(w, at, list) { for (let k = 0; k < list.length; k++) w[at++] = list[k]; return at; }
export function drawPass({ camera = 0, own = 0, stencil = 0, blend = NO_BLEND, viewport = NO_BOX, scissor = viewport, depth = null, colours, items }) {
  let need = 21 + 8 * colours.length; for (let k = 0; k < items.length; k++) need += items[k].length;
  need += blend.length + viewport.length + scissor.length; if (passWords.length < need) passWords = new Float64Array(2 * need);
  const w = passWords; w[0] = camera; w[1] = own; w[2] = stencil;
  let at = putAll(w, putAll(w, putAll(w, 3, blend), viewport), scissor);
  if (depth) { w[at++] = depth.id; w[at++] = depth.layer ?? 0; w[at++] = depth.load ? 1 : 0; w[at++] = depth.clear ?? 1; } else { w[at++] = 0; w[at++] = 0; w[at++] = 0; w[at++] = 0; }
  w[at++] = colours.length; for (let k = 0; k < colours.length; k++) { const c = colours[k]; w[at++] = c.id; w[at++] = c.layer ?? 0; w[at++] = c.mip ?? 0; w[at++] = c.load ? 1 : 0; at = putAll(w, at, c.clear ?? NO_BLEND); }
  w[at++] = items.length; for (let k = 0; k < items.length; k++) at = putAll(w, at, items[k]);
  return desk.engine.draw_pass(w.subarray(0, at));
}
export const drawList = (table, begin, count) => [1, table, begin, count, 0];
export const drawCorners = (program, group, corners = 3, instances = 1) => [2, program.id, group, corners, instances];
export const drawCounted = (program, group, buffer, offset = 0) => [3, program.id, group, buffer, offset];
export const bufferRow = (binding, id) => [binding, 0, id, 0, 0, 0, 0, 0];
const DIMS = { "2d": 0, "2d-array": 1, "3d": 2 };
export const viewRow = (binding, id, dimension = "2d", mip = 0, mips = 0, layer = 0, layers = 0) => [binding, 1, id, DIMS[dimension], mip, mips, layer, layers];
