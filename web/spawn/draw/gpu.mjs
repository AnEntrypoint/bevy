import { desk, isView } from "./desk.mjs";
import { writeBuffer, readBuffer } from "./buffers.mjs";
import { writeTexture, readTexture, tellList } from "./textures.mjs";
import { meshNumber, readMesh, reachOf, partsOf } from "./meshes.mjs";
import { compileGate, slowness } from "./pace.mjs";
import { glass } from "../device/glass.mjs";
import { makeProgram, makeGroup, bufferRow, settlePrograms, pendingPrograms } from "./programs.mjs";
import { newId } from "./desk.mjs";
import { live } from "./frame.mjs";
import { described } from "./parts.mjs";

const LIMITS = ["maxTextureDimension2D", "maxTextureDimension3D", "maxTextureArrayLayers", "maxSampledTexturesPerShaderStage", "maxStorageBuffersPerShaderStage", "maxStorageTexturesPerShaderStage", "maxUniformBuffersPerShaderStage", "maxStorageBufferBindingSize", "maxBufferSize", "maxColorAttachments", "maxColorAttachmentBytesPerSample", "maxComputeWorkgroupsPerDimension", "maxComputeInvocationsPerWorkgroup", "maxBindingsPerBindGroup"];
const SHADER_ROOM = 65536, SCORE_RUNS = 4, SCORE_TRIES = 24, SCORE_CLOSE = 0.97, METER_TURNS = 8, SCORE_LONG = 24, SCORE_MOST = 256, SCORE_STEPS = 2384;
const steady = compileGate(), judge = slowness(), judgeGpu = slowness();
const ASKS_GPU_TIME = new URLSearchParams(globalThis.location?.search ?? "").get("budget") !== "frame";
let isSlow = false, isBuilt = false;

export let mainCamera = null;
export let detail = 1;
export const parts = (thing) => partsOf(thing);

const weigh = (text) => String(text).replace(/\/\/[^\n]*/g, "").replace(/\s+/g, " ").length / SHADER_ROOM;
export const gpu = {
  eye: null,
  get cameras() { return live.cameras; },
  get benchmark() { return desk.benchmark; },
  get overBudget() { return isSlow; },
  get features() { return desk.features; },
  get limits() { return desk.limits; },
  get most() { return desk.limits.maxStorageBufferBindingSize ?? 0; },
  get covered() { return live.covered; },
  set covered(is) { live.covered = !!is; },
  writeBuffer: (array, offset, count) => (Array.isArray(array) ? tellList(array) : writeBuffer(array, offset, count)),
  readBuffer,
  writeTexture,
  readTexture,
  mesh: meshNumber,
  renderScale: 1,
  layered: (given) => !!given && described(given).asked === "2d-array",
  readMesh: (n) => Promise.resolve(n).then(readMesh),
  reach: reachOf,
  dirty(array) { if (!isView(array)) throw new TypeError("gpu.dirty takes a typed array of a file's buffers"); },
  shaderWeight(texts, helpers = []) { const shared = (Array.isArray(helpers) ? helpers : [helpers]).reduce((sum, text) => sum + weigh(text), 0); return Array.isArray(texts) ? texts.map(weigh) : weigh(texts) + shared; },
};

export function settleGpu() {
  mainCamera = live.mainCamera; detail = desk.detail;
  isBuilt ||= glass.drawn && !glass.making; desk.isSteady = steady(pendingPrograms() > 0 || !isBuilt, desk.dt); if (!desk.isSteady) return;
  const isLate = judge(desk.dt), isGpuLate = !ASKS_GPU_TIME || judgeGpu(desk.engine.draw_lag() / 1000);
  isSlow = isLate && isGpuLate;
}

export function learn(engine) { const said = engine.draw_limits(); LIMITS.forEach((name, i) => { desk.limits[name] = said[i]; }); desk.features = new Set(engine.draw_features()); }

const SCORE = "@group(1) @binding(0) var<storage, read_write> out_: array<vec4f>;\n@compute @workgroup_size(64) fn compute_(@builtin(global_invocation_id) g: vec3u) { var v = vec4f(vec3f(g), 1.0) * 1e-4; for (var i = 0u; i < STEPSu; i++) { v = fma(v, vec4f(0.999, 0.998, 0.997, 0.996), v.yzwx * 1e-3); } out_[g.x & 255u] = v; }\n";
export async function score() {
  const { engine } = desk, programs = [SCORE_STEPS, 1].map((steps) => makeProgram("bind 1 0 4 write\ncompute compute_", SCORE.replace("STEPS", () => String(steps)), "the drawing part's own score"));
  const wait = () => new Promise((done) => setTimeout(done, 8)); for (const p of programs) p.generic = true;
  for (let i = 0; i < 2000 && programs.some((p) => !p.done); i++) { await wait(); settlePrograms(); } if (programs.some((p) => !p.isReady)) { desk.benchmark = 0; return; }
  const held = newId("buffer"); engine.draw_buffer(held, 4096, 508); const groups = programs.map((p) => { const id = newId("group"); makeGroup(id, p, [bufferRow(0, held)]); return id; });
  const meter = () => { if (!desk.features.has("timestamp-query")) return false; for (let i = 0; i < METER_TURNS; i++) if (engine.draw_begin(true) === true) return true; return false; };
  const timed = (k, many) => new Promise((done) => { const isMetered = meter(), from = performance.now(); for (let i = 0; i < many; i++) engine.draw_count(0, 0, programs[k].id, groups[k], 1024, 1, 1, 0, 0); engine.draw_read_buffer(held, 0, 16, () => { const wall = performance.now() - from, gpu = isMetered ? engine.draw_lag() : 0; done(gpu > 0 ? [gpu, true] : [wall, false]); }); engine.draw_submit(); });
  let idle = Infinity; for (let i = 0; i < SCORE_RUNS; i++) idle = Math.min(idle, (await timed(1, 1))[0]);
  const cost = ([ms, isExact], many) => Math.max(0, isExact ? ms : ms - idle) / many; let many = 1, best = cost(await timed(0, many), many); while (many < SCORE_MOST && best * many < SCORE_LONG) { many *= 2; best = Math.min(best, cost(await timed(0, many), many)); }
  for (let still = 0, runs = 0; still < SCORE_RUNS && runs < SCORE_TRIES; runs++) { const now = cost(await timed(0, many), many); still = now < best * SCORE_CLOSE ? 0 : still + 1; best = Math.min(best, now); }
  desk.benchmark = best;
}
