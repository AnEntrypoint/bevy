import { desk, tell, Budget } from "./desk.mjs";
import { Texture, PASSES, PASS_STRIDE, drawPass, settlePrograms, pendingPrograms } from "./gpu.mjs";
import { shared, DEEP_FORMAT, MAIN_FORMAT, counts } from "./materials.mjs";
import { begin, look, send, sendLines, items, freshen, moved, tally, used } from "./things.mjs";
import { light, cascades, spots, spotCount, roundStep, gatherRound, sizeShades, CASCADES } from "./light.mjs";
import { placeRows, layerBit, shown } from "./rows.mjs";
import { main, WIND, Vector3, Quaternion } from "./view.mjs";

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

const eye = new Vector3(), turn = new Quaternion(), hiddenNow = { sign: "", rows: new Set() };
function hide(view) {
  const me = view.hidePlayer ? desk.world.localPlayer?.() : null, sign = (me?.num ?? -1) + "|" + (view.hidden ? JSON.stringify(view.hidden) : "");
  if (sign === hiddenNow.sign) return;
  const next = new Set(), old = hiddenNow.rows;
  if (me) next.add(me.num);
  for (const id of Array.isArray(view.hidden) ? view.hidden : view.hidden ? Object.keys(view.hidden).filter((key) => view.hidden[key]) : []) { const row = desk.world.named(id, view.place); if (row) next.add(row.num); }
  hiddenNow.sign = sign; hiddenNow.rows = next; desk.hiddenRows = next;
  for (const num of new Set([...old, ...next])) shown[num]?.see();
}

const lists = { main: null, shades: [], spots: [] };
const sawShade = [], before = { main: "", owed: 0 };
const run = (name, ...given) => { for (const stage of stages) if (stage[name]) try { stage[name](...given); } catch (error) { tell(error, "the drawing part"); } };
const lost = (program) => tell(new Error(program.lost), program.where);

export function draw(dt, alpha) {
  const { world, engine } = desk, grade = QUALITY[desk.quality] ?? QUALITY.high;
  if (!engine || !desk.ready) return;
  const from = performance.now(), { view } = world;
  desk.frame++; desk.dt = dt; desk.time = (world.now?.() ?? performance.now()) / 1000 % 3600;
  const news = settlePrograms(lost), budget = new Budget(desk.kit?.drawn === false ? 60 : grade.build);
  counts.owed = 0;
  if (view?.place) {
    if (desk.place !== view.place) { const old = desk.place; desk.place = view.place; run("enter", view.place, old); }
    const isFlat = view.projection === "orthographic", size = (view.orthoSize ?? 12) * 2;
    main.look(eye.fromArray(view.position), turn.fromArray(view.quaternion), { fov: view.fov ?? 60, near: view.near ?? 0.1, far: view.far ?? 2000, flat: isFlat, size, squeeze: view.orthoSqueeze ?? 1, wide: desk.wide, high: desk.high });
    main.place = view.place; main.layers = view.layers ? view.layers.reduce((mask, name) => mask | layerBit(name), 1) : 0xffffffff; main.small = grade.small / main.detail;
    hide(view);
  }
  placeRows();
  run("before", dt, alpha, budget);
  budget.renew(desk.kit?.drawn === false ? 60 : grade.build);
  main.write();
  sizeShades(grade.shades);
  fit();
  const many = light(main, desk.place, grade.cascades), sign = [moved.main, moved.shade, main.version, shared.gen, many, spotCount, desk.place, counts.built].join();
  const list = () => {
    begin();
    lists.main = look(main, { isFlat: main.isFlat, budget });
    for (let k = 0; k < many; k++) { const its = cascades[k]; its.small = k * 0.0004; lists.shades[k] = look(its, { variant: "shade", isFlat: true, budget }).shade; }
    for (let k = 0; k < spotCount; k++) lists.spots[k] = look(spots[k], { variant: "shade", budget }).shade;
    sendLines();
    before.owed = counts.owed; before.main = sign;
  };
  if (news || before.owed || before.main !== sign) list();
  for (let turn = 0; turn < 3; turn++) { const { gen } = shared; send(); freshen(); if (shared.gen === gen) break; list(); }
  if (!engine.draw_begin(true)) return;
  if (roundStep) { let isDrawn = true; for (const stage of stages) if (stage.round) isDrawn = stage.round(slotOf) && isDrawn; if (isDrawn) gatherRound(slotOf); }
  run("compute");
  const shadeSign = moved.shade + "," + pendingPrograms() + "," + counts.built + "," + shared.gen + "," + (desk.swaying ? desk.frame : 0);
  for (let k = 0; k < many; k++) {
    const its = cascades[k], now = shadeSign + "," + its.version;
    if (sawShade[k] === now || (k > 1 && (desk.frame + k) % 2 && sawShade[k])) continue;
    sawShade[k] = now;
    drawPass({ camera: its.slot, depth: { id: shared.shades.id, layer: k, clear: 1 }, items: items(lists.shades[k]) });
  }
  for (let k = 0; k < spotCount; k++) drawPass({ camera: spots[k].slot, depth: { id: shared.shades.id, layer: CASCADES + k, clear: 1 }, items: items(lists.spots[k]) });
  const solid = items(lists.main.solid), glass = items(lists.main.glass);
  run("solid", solid, main);
  drawPass({ camera: main.slot, colours: [{ id: target.hdr.id, clear: paint.clear }], depth: { id: target.depth.id, clear: 0 }, items: solid });
  run("glass", glass, main);
  if (glass.length) {
    if (paint.reads) { engine.draw_copy(false, target.hdr.id, shared.behind.id); engine.draw_copy(false, target.depth.id, shared.deep.id); }
    drawPass({ camera: main.slot, colours: [{ id: target.hdr.id, load: true }], depth: { id: target.depth.id, load: true }, items: glass });
  }
  run("after", target, main);
  engine.draw_show(target.shown.id);
  stats.drawCalls = engine.draw_submit();
  stats.triangles = tally.triangles; stats.instances = tally.instances; stats.gpuMs = engine.draw_lag(); stats.cpuMs += (performance.now() - from - stats.cpuMs) * 0.1; stats.programs = counts.built; stats.pending = pendingPrograms() + counts.owed;
  stats.fps += (1 / Math.max(dt, 1e-3) - stats.fps) * 0.05;
}
export const stats = { fps: 60, drawCalls: 0, triangles: 0, instances: 0, gpuMs: 0, cpuMs: 0, programs: 0, pending: 0 };
export { WIND, used };
