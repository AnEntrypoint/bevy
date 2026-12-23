import { desk, isView } from "./desk.mjs";
import { writeBuffer, readBuffer } from "./buffers.mjs";
import { writeTexture, readTexture } from "./textures.mjs";
import { meshNumber, readMesh, reachOf, partsOf } from "./meshes.mjs";
import { makeProgram, makeGroup, bufferRow, settlePrograms } from "./programs.mjs";
import { newId } from "./desk.mjs";
import { live } from "./frame.mjs";

const LIMITS = ["maxTextureDimension2D", "maxTextureDimension3D", "maxTextureArrayLayers", "maxSampledTexturesPerShaderStage", "maxStorageBuffersPerShaderStage", "maxStorageTexturesPerShaderStage", "maxUniformBuffersPerShaderStage", "maxStorageBufferBindingSize", "maxBufferSize", "maxColorAttachments", "maxColorAttachmentBytesPerSample", "maxComputeWorkgroupsPerDimension", "maxComputeInvocationsPerWorkgroup", "maxBindingsPerBindGroup"];
const SHADER_ROOM = 65536, SCORE_RUNS = 4, SCORE_LONG = 24, SCORE_MOST = 256, SCORE_STEPS = 2384;

export let mainCamera = null;
export let detail = 1;
export const parts = (thing) => partsOf(thing);

const weigh = (text) => String(text).replace(/\/\/[^\n]*/g, "").replace(/\s+/g, " ").length / SHADER_ROOM;
export const gpu = {
  eye: null,
  get cameras() { return live.cameras; },
  get benchmark() { return desk.benchmark; },
  get features() { return desk.features; },
  get limits() { return desk.limits; },
  get most() { return desk.limits.maxStorageBufferBindingSize ?? 0; },
  get covered() { return live.covered; },
  set covered(is) { live.covered = !!is; },
  writeBuffer,
  readBuffer,
  writeTexture,
  readTexture,
  mesh: meshNumber,
  readMesh: (n) => Promise.resolve(n).then(readMesh),
  reach: reachOf,
  dirty(array) { if (!isView(array)) throw new TypeError("gpu.dirty takes a typed array of a file's buffers"); },
  shaderWeight(texts, helpers = []) { const shared = (Array.isArray(helpers) ? helpers : [helpers]).reduce((sum, text) => sum + weigh(text), 0); return Array.isArray(texts) ? texts.map(weigh) : weigh(texts) + shared; },
};

export function settleGpu() { mainCamera = live.mainCamera; detail = desk.detail; }

export function learn(engine) { const said = engine.draw_limits(); LIMITS.forEach((name, i) => { desk.limits[name] = said[i]; }); desk.features = new Set(engine.draw_features()); }

const SCORE = "@group(1) @binding(0) var<storage, read_write> out_: array<vec4f>;\n@compute @workgroup_size(64) fn compute_(@builtin(global_invocation_id) g: vec3u) { var v = vec4f(vec3f(g), 1.0) * 1e-4; for (var i = 0u; i < STEPSu; i++) { v = fma(v, vec4f(0.999, 0.998, 0.997, 0.996), v.yzwx * 1e-3); } out_[g.x & 255u] = v; }\n";
export async function score() {
  const { engine } = desk, programs = [SCORE_STEPS, 1].map((steps) => makeProgram("bind 1 0 4 write\ncompute compute_", SCORE.replace("STEPS", () => String(steps)), "the drawing part's own score"));
  const wait = () => new Promise((done) => setTimeout(done, 8)); for (const p of programs) p.generic = true;
  for (let i = 0; i < 2000 && programs.some((p) => !p.done); i++) { await wait(); settlePrograms(); } if (programs.some((p) => !p.isReady)) { desk.benchmark = 0; return; }
  const held = newId("buffer"); engine.draw_buffer(held, 4096, 508); const groups = programs.map((p) => { const id = newId("group"); makeGroup(id, p, [bufferRow(0, held)]); return id; });
  const timed = (k, many) => new Promise((done) => { const from = performance.now(); for (let i = 0; i < many; i++) engine.draw_count(0, 0, programs[k].id, groups[k], 1024, 1, 1, 0, 0); engine.draw_read_buffer(held, 0, 16, () => done(performance.now() - from)); engine.draw_submit(); });
  const least = async (k, many) => { let ms = Infinity; for (let i = 0; i < SCORE_RUNS; i++) ms = Math.min(ms, await timed(k, many)); return ms; };
  const idle = await least(1, 1); let many = 1; while (many < SCORE_MOST && (await timed(0, many)) - idle < SCORE_LONG) many *= 2;
  desk.benchmark = Math.max(0, (await least(0, many)) - idle) / many;
}
