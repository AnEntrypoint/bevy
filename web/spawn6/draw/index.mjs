import { desk, tell, faults } from "./desk.mjs";
import { learn } from "./gpu.mjs";
import { readyKinds, shared } from "./materials.mjs";
import { Buffer } from "./gpu.mjs";
import { readyLight, roundStep } from "./light.mjs";
import { rows, tally } from "./things.mjs";
import { looks } from "./materials.mjs";
import { main } from "./view.mjs";
import { tellModel } from "./pose.mjs";
import { draw as drawFrame, stages, stats, target } from "./frame.mjs";
import { onBatch, shown, everyShown } from "./rows.mjs";
import { install } from "./parts.mjs";
import { runTexture, owedPictures } from "./pictures.mjs";
import { owedMeshes } from "./bodies.mjs";
import { owedGround, groundTurn } from "./ground.mjs";
import { owedSpreads } from "./scatter.mjs";
import { owedFields } from "./fields.mjs";
import * as models from "./models.mjs";
import { fxState } from "./fx.mjs";
import { soundsThrough } from "./views.mjs";
import { watchLoss } from "../../spawn/draw/loss.mjs";

const WAIT_MS = 60000, LONGEST_MS = 60000, STILL_MS = 10000, CALM = 3, SHARE = { desktop: 2, tablet: 1.75, mobile: 1.5 };

export class Opening {
  constructor(now) { this.began = this.moved = now; this.owed = this.turn = -1; this.calm = 0; this.isWhole = false; }
  step(now, owed, turn, hasPicture) {
    if (owed !== this.owed || turn !== this.turn) { this.owed = owed; this.turn = turn; this.moved = now; }
    this.calm = owed === 0 && hasPicture ? this.calm + 1 : 0;
    return (this.isWhole ||= this.calm >= CALM || now - this.began > LONGEST_MS || now - this.moved > STILL_MS);
  }
}

export function createDraw(kit) {
  const { world, page, canvas } = kit, site = kit.game ?? kit.site;
  Object.assign(desk, { kit, world, site, page, canvas });
  let stop = null, opening = null, isEnded = false;
  const resize = () => {
    const box = canvas.getBoundingClientRect?.() ?? { width: canvas.width, height: canvas.height }, ratio = Math.min(page?.device?.pixelRatio ?? globalThis.devicePixelRatio ?? 1, SHARE[page?.device?.class] ?? 2) * (desk.quality === "low" ? 0.75 : 1);
    desk.cssWide = box.width; desk.cssHigh = box.height; desk.ratio = ratio;
    const most = desk.limits.maxTextureDimension2D || 8192, wide = Math.max(1, Math.min(most, Math.round(box.width * ratio))), high = Math.max(1, Math.min(most, Math.round(box.height * ratio)));
    if (canvas.width !== wide || canvas.height !== high) { canvas.width = wide; canvas.height = high; }
    desk.wide = wide; desk.high = high;
  };
  desk.onBody = (shown) => { if (!shown.data.model) tellModel(shown.row); };
  const rowOf = (row) => (row ? shown[row.num] ?? null : null), out = new Float64Array(3);
  const ports = {
    bounds: (row) => rowOf(row)?.box() ?? null, triangles: (row, options) => { for (const part of rowOf(row)?.parts.values() ?? []) { const got = part.triangles?.(options); if (got) return got; } return null; },
    skeleton: (row) => models.skeleton(rowOf(row)), boneNames: (row) => models.boneNames(rowOf(row)), morphNames: (row) => models.morphNames(rowOf(row)), clipNames: (row) => models.clipNames(rowOf(row)), clipLength: (row, name) => models.clipLength(rowOf(row), name), gaitOf: (model, refs) => models.gaitOf(model, refs),
    socket: (row, bone, pose) => models.socket(rowOf(row), bone, pose), posed: (row, into) => models.posed(rowOf(row), into), onModel: (fn) => models.onModel(fn),
    worldToScreen: (p) => { const [x, y, z] = Array.isArray(p) ? p : [p.x, p.y, p.z], front = main.project(x, y, z, out); return { x: out[0], y: out[1], visible: front && out[0] >= 0 && out[0] <= 1 && out[1] >= 0 && out[1] <= 1 }; },
    stats: () => stats, fxState: (row) => fxState(rowOf(row)),
  };
  const draw = {
    ...ports, progress: { done: 0, of: 1 }, faults, desk, soundsThrough,
    async ready() {
      if (!globalThis.navigator?.gpu) throw new Error("this browser has no WebGPU, which the picture needs");
      watchLoss();
      const glue = kit.engine ?? await import("../../spawn/engine/spawn.js"), made = kit.engine ? null : await glue.default();
      kit.engine ??= glue; kit.engineMemory ??= made?.memory;
      canvas.id ||= "spawn-canvas";
      if (!glue.draw_ready()) glue.draw_boot("#" + CSS.escape(canvas.id));
      const from = performance.now();
      while (!glue.draw_ready()) { if (performance.now() - from > WAIT_MS) throw new Error("the drawing engine did not begin in " + WAIT_MS / 1000 + " s"); await new Promise((done) => setTimeout(done, 10)); }
      learn(glue);
      desk.quality = page?.quality?.() ?? "high";
      page?.onSettings?.(() => { desk.quality = page.quality(); resize(); });
      readyKinds(); readyLight();
      shared.things = new Buffer(rows.data.byteLength); shared.looks = new Buffer(looks.data.byteLength); shared.seen = new Buffer(16384); shared.bones = new Buffer(65536); shared.gen++;
      resize();
      await install(Object.create(kit, { site: { value: site } }));
      opening = new Opening(performance.now());
      desk.ready = true;
      stop = world.subscribe((batch) => { try { onBatch(batch); for (const stage of stages) stage.batch?.(batch); } catch (error) { tell(error, "the drawing part"); } });
    },
    frame(dt, alpha) { if (isEnded) return; try { drawFrame(dt, alpha); } catch (error) { tell(error, "the drawing part"); } const { progress } = draw; if (!opening || opening.isWhole) return; const owed = stats.pending + owedMeshes() + owedPictures() + owedGround() + owedSpreads(true) + owedFields() + (roundStep ? 1 : 0), isWhole = opening.step(performance.now(), owed, groundTurn() + stats.programs, Boolean(target.hdr)); progress.of = Math.max(progress.of, stats.programs + owed + 1); progress.done = isWhole ? progress.of : Math.max(0, progress.of - owed - 1); },
    resize,
    project(x, y, z, into) { const front = main.project(x, y, z, into); into[0] *= desk.cssWide; into[1] *= desk.cssHigh; return front; },
    ray: (x, y, into) => main.ray(x / desk.cssWide, y / desk.cssHigh, into),
    pick: (x, y) => { for (const stage of stages) { const got = stage.pick?.(x, y); if (got) return got; } return null; },
    async image(path) { const { source } = await runTexture(path), blob = source.convertToBlob ? await source.convertToBlob() : await new Promise((done) => source.toBlob(done)); return URL.createObjectURL(blob); },
    panelChanged(row) { desk.onPanel?.(rowOf(row)); },
    async picture() { await new Promise((done) => requestAnimationFrame(() => done())); return createImageBitmap(canvas); },
    end() { isEnded = true; stop?.(); desk.ready = false; for (const stage of stages) stage.end?.(); },
  };
  if (kit.ports) kit.ports.draw = ports;
  return draw;
}
export { everyShown, target, tally };
