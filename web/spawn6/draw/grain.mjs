import { desk } from "./desk.mjs";
import { Texture, screenProgram, makeGroup, viewRow, drawPass, plain } from "./gpu.mjs";
import { Vector3 } from "./three.mjs";

const places = new Map();
let isStale = true, grain = 0, seenPlace = null;
export function noteGrain(place, owner, texels) {
  let its = places.get(place);
  if (!its) places.set(place, (its = new Map()));
  if (its.get(owner) === texels) return;
  if (texels > 0) its.set(owner, texels); else its.delete(owner);
  isStale = true;
}
export function grainOf(place) {
  if (!isStale && seenPlace === place) return grain;
  const counts = new Map();
  for (const texels of places.get(place)?.values() ?? []) { const key = Math.round(texels * 100) / 100; counts.set(key, (counts.get(key) ?? 0) + 1); }
  let most = 0; grain = 0;
  for (const [texels, count] of counts) if (count > most || (count === most && texels > grain)) { most = count; grain = texels; }
  isStale = false; seenPlace = place;
  return grain;
}

export function gridOf(wide, high, size, texels) {
  if (!(texels > 0)) return null;
  const block = Math.max(1, Math.round(high / (size * texels)));
  if (block === 1) return null;
  const rows = Math.ceil(high / block);
  return { block, wide: Math.ceil(wide / block), high: rows, size: rows / texels, step: 1 / texels };
}
const right = new Vector3(), up = new Vector3();
export function snap(eye, turn, step, squeeze = 1) {
  right.set(1, 0, 0).applyQuaternion(turn); up.set(0, 1, 0).applyQuaternion(turn);
  for (const [way, by] of [[right, step], [up, step * squeeze]]) { const at = eye.dot(way); eye.addScaledVector(way, Math.round(at / by) * by - at); }
  return eye;
}

let whole = null, held = null;
const programs = new Map();
export function blowUp(from, block, wide, high) {
  if (!whole) whole = new Texture({ wide, high }); else whole.fit(wide, high);
  let program = programs.get(block);
  if (!program) programs.set(block, (program = screenProgram("bind 1 0 2 texture f32 2d\ntarget rgba8unorm 15", "@group(1) @binding(0) var source_: texture_2d<f32>;\n@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { return textureLoad(source_, vec2i(p.xy) / " + block + ", 0); }", "the pixel art's grid")));
  if (!program.ready) return from;
  if (!held || held.gen !== from.gen || held.program !== program) held = { gen: from.gen, program, id: makeGroup(program, [viewRow(0, from)], held?.id) };
  drawPass({ colours: [{ id: whole.id }], items: [plain(program, held.id)] });
  return whole;
}
export const graphicsNow = () => desk.world?.root?.data?.engine?.graphics ?? {};
