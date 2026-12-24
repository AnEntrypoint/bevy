import { desk, tell, Budget } from "./desk.mjs";
import { Texture, PASSES, PASS_STRIDE, drawPass, settlePrograms, pendingPrograms, held as held_ } from "./gpu.mjs";
import { shared, DEEP_FORMAT, MAIN_FORMAT, counts } from "./materials.mjs";
import { begin, look, send, sendLines, items, freshen, moved, tally, used, turnOf } from "./things.mjs";
import { light, cascades, casts, spotCount, roundStep, gatherRound, sizeShades, CASCADES } from "./light.mjs";
import { placeRows, layerBit, shown } from "./rows.mjs";
import { runPasses } from "./compute.mjs";
import { gridOf, grainOf, snap, blowUp, graphicsNow } from "./grain.mjs";
import { main, WIND, Vector3, Quaternion } from "./view.mjs";
import { isBehind, LONGEST_HOLD } from "../../spawn/draw/pace.mjs";

export const stages = [];
export const QUALITY = { low: { shades: 1024, cascades: 2, build: 5, small: 0.0022, scale: 0.8 }, medium: { shades: 1536, cascades: 3, build: 6, small: 0.0014, scale: 1 }, high: { shades: 2048, cascades: 4, build: 7, small: 0.0008, scale: 1 } };
export const target = { hdr: null, depth: null, shown: null, bed: null };
export const paint = { clear: [0, 0, 0, 1], reads: 0, extras: new Map(), turn: 0 };

const block = new Float32Array(12);
let slot = 0, held = 0;
export function slotOf(values) { slot = (slot % 510) + 1; block.fill(0); block.set(values); desk.engine.draw_write(PASSES, slot * PASS_STRIDE, new Uint8Array(block.buffer)); return slot; }

function fit() {
  const wide = Math.max(1, desk.wide), high = Math.max(1, desk.high);
  if (!target.hdr) {
    target.hdr = new Texture({ wide, high, format: MAIN_FORMAT }); target.depth = new Texture({ wide, high, format: DEEP_FORMAT }); target.shown = new Texture({ wide, high });
    shared.behind = new Texture({ wide, high, format: MAIN_FORMAT }); shared.deep = new Texture({ wide, high, format: DEEP_FORMAT }); shared.gen++;
  } else if (target.hdr.fit(wide, high)) { target.depth.fit(wide, high); target.shown.fit(wide, high); shared.behind.fit(wide, high); shared.deep.fit(wide, high); shared.gen++; }
}

const eye = new Vector3(), turn = new Quaternion(), hiddenNow = { sign: "", rows: new Set() };
function isInside(view, row) {
  if (!row || row.place !== view.place) return false;
  const { drawnFeet, size } = desk.world.columns, k = 3 * row.num, tall = size[k + 1] || 1, up = view.position[1] - drawnFeet[k + 1];
  return Math.hypot(view.position[0] - drawnFeet[k], view.position[2] - drawnFeet[k + 2]) < 0.45 * tall && up > 0 && up < 2.3 * tall;
}
function hide(view) {
  const mine = desk.world.localPlayer?.() ?? null, me = view.hidePlayer ? mine : null;
  desk.insideSelf = me !== null || isInside(view, mine);
  const sign = (me?.num ?? -1) + "|" + (desk.insideSelf ? mine.num : -1) + "|" + (view.hidden ? JSON.stringify(view.hidden) : "");
  if (sign === hiddenNow.sign) return;
  const next = new Set(), old = hiddenNow.rows;
  if (me) next.add(me.num);
  for (const id of Array.isArray(view.hidden) ? view.hidden : view.hidden ? Object.keys(view.hidden).filter((key) => view.hidden[key]) : []) { const row = desk.world.named(id, view.place); if (row) next.add(row.num); }
  hiddenNow.sign = sign; hiddenNow.rows = next; desk.hiddenRows = next;
  for (const num of new Set([...old, ...next, ...(mine ? [mine.num] : [])])) shown[num]?.see();
}

const lists = { main: null, shades: [], spots: [], extras: new Map() };
const sawShade = [], sawCast = [], SEEN_AT_TEXEL = 870, LAMP_COARSER = 2, SWAYS = [1, 2, 4, 4], HEALS = 7, before = { main: "", owed: 0 };
const run = (name, ...given) => { for (const stage of stages) if (stage[name]) try { stage[name](...given); } catch (error) { tell(error, "the drawing part"); } };
const lost = (program) => tell(new Error(program.lost), program.where);

export function draw(dt, alpha) {
  const { world, engine } = desk, grade = QUALITY[desk.quality] ?? QUALITY.high;
  if (!engine || !desk.ready) return;
  if (target.hdr && held + dt < LONGEST_HOLD && isBehind(engine.draw_open(), engine.draw_lag(), desk.features.has("timestamp-query"))) { held += dt; return; }
  dt += held; held = 0;
  const from = performance.now(), { view } = world;
  const full = [desk.wide, desk.high]; let grid = null;
  desk.frame++; desk.dt = dt; desk.time = (world.now?.() ?? performance.now()) / 1000 % 3600;
  const news = settlePrograms(lost), budget = new Budget(desk.kit?.drawn === false ? 60 : grade.build);
  counts.owed = 0;
  if (view?.place) {
    if (desk.place !== view.place) { const old = desk.place; desk.place = view.place; run("enter", view.place, old); }
    const isFlat = view.projection === "orthographic", { perfectPixelArt: art } = graphicsNow();
    let size = (view.orthoSize ?? 12) * 2;
    eye.fromArray(view.position); turn.fromArray(view.quaternion);
    if (isFlat && art) grid = gridOf(full[0], full[1], size, art === true ? grainOf(view.place) : art);
    desk.isGrid = grid !== null;
    if (grid) { desk.wide = grid.wide; desk.high = grid.high; size = grid.size; snap(eye, turn, grid.step, view.orthoSqueeze ?? 1); }
    main.look(eye, turn, { fov: view.fov ?? 60, near: view.near ?? 0.1, far: view.far ?? 2000, flat: isFlat, size, squeeze: view.orthoSqueeze ?? 1, wide: desk.wide, high: desk.high });
    main.place = view.place; main.layers = view.layers ? view.layers.reduce((mask, name) => mask | layerBit(name), 1) : 0xffffffff; main.small = grade.small / main.detail;
    hide(view);
  }
  placeRows();
  run("before", dt, alpha, budget);
  budget.renew(desk.kit?.drawn === false ? 60 : grade.build);
  main.write();
  sizeShades(grade.shades);
  fit();
  const many = light(main, desk.place, grade.cascades), sign = [moved.main, moved.shade, main.version, shared.gen, many, spotCount, casts.reduce((sum, one) => sum + one.view.version, 0), desk.place, counts.built, paint.turn].join();
  const list = () => {
    begin();
    lists.main = look(main, { isFlat: main.isFlat, budget });
    lists.extras.clear();
    for (const [name, asked] of paint.extras) lists.extras.set(name, look(main, { isFlat: main.isFlat, budget, ...asked }));
    for (let k = 0; k < many; k++) { const its = cascades[k]; its.small = k * 0.0004; lists.shades[k] = look(its, { variant: "shade", isFlat: true, budget, least: its.texel * SEEN_AT_TEXEL }); }
    for (let k = 0; k < casts.length; k++) lists.spots[k] = look(casts[k].view, { variant: "shade", budget, coarser: LAMP_COARSER });
    sendLines();
    before.owed = counts.owed; before.main = sign;
  };
  if (news || before.owed || before.main !== sign) list();
  for (let turn = 0; turn < 3; turn++) { const { gen } = shared; send(); freshen(); if (shared.gen === gen) break; list(); }
  engine.draw_begin(true);
  if (roundStep) { let isDrawn = true; for (const stage of stages) if (stage.round) isDrawn = stage.round(slotOf) && isDrawn; if (isDrawn) gatherRound(slotOf); }
  runPasses(used, main.slot);
  run("compute");
  const whole = moved.all + "," + counts.built + "," + shared.gen;
  const signOf = (its, list, k) => whole + "," + its.slot + "v" + its.version + "," + list.word + "," + turnOf(list.made) + "," + (list.isSkinned ? moved.bones : 0) + "," + ((desk.frame + 37 * k) >> HEALS);
  const isKept = (saw, sign, isAlive, turns, k) => saw?.sign === sign && (!isAlive || saw.shade === moved.shade || (desk.frame + k) % turns !== 0);
  stats.shades = 0;
  for (let k = 0; k < many; k++) {
    const its = cascades[k], list = lists.shades[k], sign = signOf(its, list, k);
    if (isKept(sawShade[k], sign, list.isAlive, SWAYS[k] ?? 4, k) || (k > 1 && (desk.frame + k) % 2 && sawShade[k])) continue;
    sawShade[k] = { sign, shade: moved.shade }; stats.shades++;
    drawPass({ camera: its.slot, depth: { id: shared.shades.id, layer: k, clear: 1 }, items: items(list.shade) });
  }
  for (let k = 0, begun = 0, sign = "", isAlive = false; k < casts.length; k++) {
    const { view: its, layer, begins, ends } = casts[k], list = lists.spots[k];
    if (begins) { begun = k; sign = ""; isAlive = false; }
    sign += signOf(its, list, layer) + ";"; isAlive ||= list.isAlive;
    if (!ends || isKept(sawCast[layer], sign, isAlive, 2, layer)) continue;
    sawCast[layer] = { sign, shade: moved.shade }; stats.shades++;
    for (let n = begun; n <= k; n++) drawPass({ camera: casts[n].view.slot, viewport: casts[n].box ?? undefined, depth: { id: shared.shades.id, layer, clear: 1, load: n > begun }, items: items(lists.spots[n].shade) });
  }
  const solid = items(lists.main.solid), glass = items(lists.main.glass);
  run("solid", solid, main);
  drawPass({ camera: main.slot, colours: [{ id: target.hdr.id, clear: paint.clear }], depth: { id: target.depth.id, clear: 0 }, items: solid });
  run("glass", glass, main);
  target.bed = target.depth;
  if (glass.length) {
    if (paint.reads) { target.bed = shared.deep; engine.draw_copy(false, target.hdr.id, shared.behind.id); engine.draw_copy(false, target.depth.id, shared.deep.id); }
    drawPass({ camera: main.slot, colours: [{ id: target.hdr.id, load: true }], depth: { id: target.depth.id, load: true }, items: glass });
  }
  run("after", target, main, lists.extras, glass);
  engine.draw_show((grid ? blowUp(target.shown, grid.block, full[0], full[1]) : target.shown).id);
  desk.wide = full[0]; desk.high = full[1];
  stats.drawCalls = engine.draw_submit();
  stats.gpuMemoryMB = Math.round(held_.bytes / 1048576); stats.triangles = tally.triangles; stats.instances = tally.instances; stats.gpuMs = engine.draw_lag(); stats.cpuMs += (performance.now() - from - stats.cpuMs) * 0.1; stats.programs = counts.built; stats.pending = pendingPrograms() + counts.owed;
  stats.fps += (1 / Math.max(dt, 1e-3) - stats.fps) * 0.05;
}
export const stats = { fps: 60, gpuMemoryMB: 0, drawCalls: 0, triangles: 0, instances: 0, shades: 0, gpuMs: 0, cpuMs: 0, programs: 0, pending: 0 };
export { WIND, used };
