import { desk, tell } from "./desk.mjs";
import { Registry } from "./parts.mjs";
import { addBuffers, dropBuffers, buffers } from "./buffers.mjs";
import { addPart, dropPart, parts } from "./meshes.mjs";
import { draw, capture } from "./frame.mjs";
import { learn, score, settleGpu } from "./gpu.mjs";
import * as memory from "../core/memory.mjs";
import * as world from "../core/world.mjs";
import { glass } from "../device/device.mjs";
import { watchLoss } from "./loss.mjs";
import { hearsShort } from "./short.mjs";
import { opensShelf, takeLinks, settleShelf } from "./keep.mjs";

const WAIT_MS = 60000;
let isTold = false;

export async function boot(element) {
  if (!navigator.gpu) throw new Error("this browser has no WebGPU, which the picture needs");
  if (!(await navigator.gpu.requestAdapter())) throw new Error("this browser gives no WebGPU adapter: its graphics may be blocked or its driver too old");
  opensShelf(); watchLoss(hearsShort); const glue = await import("../engine/spawn.js"), made = await glue.default(); element.id ||= "spawn-canvas"; glue.draw_boot("#" + CSS.escape(element.id));
  const from = performance.now(); while (!glue.draw_ready()) { if (performance.now() - from > WAIT_MS) throw new Error("the drawing engine did not begin in " + WAIT_MS / 1000 + " s"); await new Promise((done) => setTimeout(done, 10)); }
  desk.engine = glue; learn(glue);
  desk.registry = new Registry({ accessor: world.wgslOf, isHaving: world.isHaving, filters32: desk.features.has("float32-filterable") }); desk.registry.uniforms = desk.limits.maxUniformBuffersPerShaderStage; desk.registry.stored = new Set(); desk.registry.clips = false; await takeLinks(desk.registry.world);
  memory.state.onHide = (row, isHidden) => glue.draw_hide(row, isHidden); glass.capture = capture; desk.part = part; desk.ready = true;
  score().catch((error) => { desk.benchmark = 0; tell(error, "the score of this device"); });
  return { ...glue, memory: made.memory };
}

let asked = null, named = null;
const nameOf = (path) => { const { given } = world.world; if (asked !== given) { asked = given; named = new Map(Object.entries(given?.properties ?? {}).map(([name, its]) => [its.path, { name, isProperty: its.schema !== undefined }])); } const its = named.get(path); return its?.isProperty ? its.name : null; };
export const drawnPath = (path, facts) => (facts?.game || path.startsWith("lib/") ? path : "lib/" + path);

export function part(path, exports, facts = {}) {
  const { registry } = desk, at = facts.at ?? drawnPath(path, facts), own = { ...facts, at, module: facts.module ?? path, property: facts.property ?? nameOf(path) }, had = registry.files.get(at);
  const isSaid = typeof exports.shader === "string" || Array.isArray(exports.passes) || exports.buffers || exports.textures || exports.surfaces || typeof exports.mesh === "function" || exports.model !== undefined || exports.vertexCount !== undefined || Object.keys(exports).some((name) => /_(mesh|model|vertexCount)$/.test(name) || world.isHaving(exports[name]));
  if (!isSaid && !had) return;
  try {
    if (had) for (const old of [at, ...had.prefixes]) if (parts.has(old)) dropPart(old);
    if (had) for (const name in had.exports.buffers ?? {}) if (!(name in (exports.buffers ?? {})) && buffers.get(name)?.path === at) { dropBuffers(at); break; }
    addBuffers(at, exports.buffers); const file = registry.add(at, exports, own);
    for (const one of [at, ...file.prefixes]) { const source = registry.parts.get(one); if (source) addPart(source, exports); }
  } catch (error) { tell(error, path); }
}

export function frame(seconds, dt) {
  if (!desk.ready) return;
  if (!isTold) { isTold = true; world.emit("gpu"); }
  draw(seconds, dt); settleGpu(); if (desk.frame % 16 === 0) settleShelf(desk.registry.world);
}
