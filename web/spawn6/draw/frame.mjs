import { desk, tell, Budget } from "./desk.mjs";
import { Texture, PASSES, PASS_STRIDE, drawPass, settlePrograms, pendingPrograms } from "./gpu.mjs";
import { shared, DEEP_FORMAT, MAIN_FORMAT, counts } from "./materials.mjs";
import { begin, look, send, sendLines, items, freshen, moved, tally, used } from "./things.mjs";
import { light, cascades, spots, spotCount, roundStep, gatherRound, sizeShades, CASCADES } from "./light.mjs";
import { placeRows } from "./rows.mjs";
import { main } from "./view.mjs";
import { WIND } from "./view.mjs";

export const stages = [];
export const QUALITY = { low: { shades: 1024, cascades: 2, build: 5, small: 0.0022, scale: 0.8 }, medium: { shades: 1536, cascades: 3, build: 6, small: 0.0014, scale: 1 }, high: { shades: 2048, cascades: 4, build: 7, small: 0.0008, scale: 1 } };
export const target = { hdr: null, depth: null, shown: null };
export const paint = { clear: [0, 0, 0, 1], reads: 0 };

const block = new Float32Array(12);
let slot = 0;
export function slotOf(values) { slot = (slot % 510) + 1; block.fill(0); block.set(values); desk.engine.draw_write(PASSES, slot * PASS_STRIDE, new Uint8Array(block.buffer)); return slot; }

function fit() {
  const wide = Math.max(1, desk.wide), high = Math.max(1, desk.high);
  if (!target.hdr) {
    target.hdr = new Texture({ wide, high, format: MAIN_FORMAT }); target.depth = new Texture({ wide, high, format: DEEP_FORMAT }); target.shown = new Texture({ wide, high });
    shared.behind = new Texture({ wide, high, format: MAIN_FORMAT }); shared.deep = new Texture({ wide, high, format: DEEP_FORMAT }); shared.gen++;
  } else if (target.hdr.fit(wide, high)) { target.depth.fit(wide, high); target.shown.fit(wide, high); shared.behind.fit(wide, high); shared.deep.fit(wide, high); shared.gen++; }
}

const lists = { main: null, shades: [], spots: [] };
const sawShade = [], before = { main: "", owed: 0 };
const lost = (program) => tell(new Error(program.lost), program.where);

export function draw(dt, alpha) {
  const { world, engine } = desk, grade = QUALITY[desk.quality] ?? QUALITY.high;
  if (!engine || !desk.ready) return;
  const from = performance.now(), { view } = world;
  desk.frame++; desk.dt = dt; desk.time = (world.now?.() ?? performance.now()) / 1000 % 36000;
  const news = settlePrograms(lost), budget = new Budget(grade.build);
  counts.owed = 0;
  if (view) {
    if (desk.place !== view.place) { const old = desk.place; desk.place = view.place; for (const stage of stages) stage.enter?.(view.place, old); }
    main.look(view.position, view.quaternion, { fov: view.fov ?? 60, near: view.near ?? 0.1, far: view.far ?? 1000, flat: view.projection === "orthographic", size: (view.orthoSize ?? 10) * 2, wide: desk.wide, high: desk.high, shift: view.shift });
    main.place = view.place; main.layers = view.layers ? view.mask ?? 0xffffffff : 0xffffffff; main.small = grade.small / main.detail;
  }
  placeRows();
  for (const stage of stages) stage.before?.(dt, alpha, budget);
  main.write();
  sizeShades(grade.shades);
  const many = light(main, desk.place, grade.cascades), sign = [moved.main, moved.shade, main.version, shared.gen, many, spotCount, desk.place, counts.built].join();
  if (news || before.owed || before.main !== sign) {
    begin();
    lists.main = look(main, { isFlat: main.isFlat, budget });
    for (let k = 0; k < many; k++) { const its = cascades[k]; its.small = k * 0.0004; lists.shades[k] = look(its, { variant: "shade", isFlat: true, budget }).shade; }
    for (let k = 0; k < spotCount; k++) lists.spots[k] = look(spots[k], { variant: "shade", budget }).shade;
    sendLines();
    before.owed = counts.owed; before.main = sign;
  }
  send();
  freshen();
  if (!engine.draw_begin(true)) return;
  if (roundStep) { let isDrawn = true; for (const stage of stages) if (stage.round) isDrawn = stage.round(slotOf) && isDrawn; if (isDrawn) gatherRound(slotOf); }
  for (const stage of stages) stage.compute?.();
  const shadeSign = moved.shade + "," + pendingPrograms() + "," + counts.built + "," + shared.gen + "," + (desk.swaying ? desk.frame : 0);
  for (let k = 0; k < many; k++) {
    const its = cascades[k], now = shadeSign + "," + its.version;
    if (sawShade[k] === now || (k > 1 && (desk.frame + k) % 2 && sawShade[k])) continue;
    sawShade[k] = now;
    drawPass({ camera: its.slot, depth: { id: shared.shades.id, layer: k, clear: 1 }, items: items(lists.shades[k]) });
  }
  for (let k = 0; k < spotCount; k++) drawPass({ camera: spots[k].slot, depth: { id: shared.shades.id, layer: CASCADES + k, clear: 1 }, items: items(lists.spots[k]) });
  fit();
  const solid = items(lists.main.solid), glass = items(lists.main.glass);
  for (const stage of stages) stage.solid?.(solid, main);
  drawPass({ camera: main.slot, colours: [{ id: target.hdr.id, clear: paint.clear }], depth: { id: target.depth.id, clear: 0 }, items: solid });
  for (const stage of stages) stage.glass?.(glass, main);
  if (glass.length) {
    if (paint.reads) { engine.draw_copy(false, target.hdr.id, shared.behind.id); engine.draw_copy(false, target.depth.id, shared.deep.id); }
    drawPass({ camera: main.slot, colours: [{ id: target.hdr.id, load: true }], depth: { id: target.depth.id, load: true }, items: glass });
  }
  for (const stage of stages) stage.after?.(target, main);
  engine.draw_show(target.shown.id);
  stats.drawCalls = engine.draw_submit();
  stats.triangles = tally.triangles; stats.instances = tally.instances; stats.gpuMs = engine.draw_lag(); stats.cpuMs += (performance.now() - from - stats.cpuMs) * 0.1; stats.programs = counts.built; stats.pending = pendingPrograms() + counts.owed;
  stats.fps += (1 / Math.max(dt, 1e-3) - stats.fps) * 0.05;
}
export const stats = { fps: 60, drawCalls: 0, triangles: 0, instances: 0, gpuMs: 0, cpuMs: 0, programs: 0, pending: 0 };
export { WIND, used };
