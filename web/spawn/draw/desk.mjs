import * as world from "../core/world.mjs";

export const desk = {
  engine: null, registry: null, limits: {}, features: new Set(), benchmark: NaN, detail: 1, frame: 0, seconds: 0, dt: 0, clock: 0,
  wide: 0, high: 0, glassWide: 0, glassHigh: 0, screenWide: 0, screenHigh: 0, alpha: true, stirred: 0, forms: 0, meshMs: 0, density: 1, squares: false, dirty: true, gen: 1, eyes: [], eye: null, clear: [0, 0, 0], making: 0, afterFrame: [], capturing: null, formats: {}, formatsKey: "", version: -1, part: null, ready: false, bare: false,
};

const kinds = { buffer: [], texture: [], program: [], group: [], table: [], part: [], form: [] };
const next = { buffer: 16, texture: 16, program: 16, group: 16, table: 1, part: 1, form: 1 };
export const newId = (kind) => kinds[kind].pop() ?? next[kind]++;
const DROPS = { buffer: 0, texture: 1, program: 2, group: 3 };
export function dropId(kind, id) {
  if (!id) return;
  if (kind in DROPS) desk.engine.draw_drop(DROPS[kind], id);
  else if (kind === "part") desk.engine.draw_part_drop(id);
  else if (kind === "form") desk.engine.draw_form_drop(id);
  kinds[kind].push(id);
}

export function detailOf(path) { const range = desk.registry.files.get(path)?.exports.detailRange; return range ? Math.min(Math.max(desk.detail, range[0]), range[1] ?? Infinity) : desk.detail; }

const told = new Set();
export const broken = [];

export function tell(error, where) {
  const key = where + "\n" + (error?.message ?? error);
  if (told.has(key)) return;
  told.add(key);
  if (broken.length < 50) broken.push(where + ": " + (error?.message ?? error));
  const whole = error instanceof Error ? error : new Error(String(error));
  try { world.world.fault(whole, where); } catch (thrown) { console.error(where, thrown); }
}

const NOTHING = new Uint8Array(0);
export const bytesOf = (view) => (view.buffer.detached ? NOTHING : view instanceof Uint8Array ? view : new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
export const isView = (value) => ArrayBuffer.isView(value) && !(value instanceof DataView);
export const isCanvas = (value) => (typeof OffscreenCanvas !== "undefined" && value instanceof OffscreenCanvas) || (typeof HTMLCanvasElement !== "undefined" && value instanceof HTMLCanvasElement);
export const isVideo = (value) => typeof HTMLVideoElement !== "undefined" && value instanceof HTMLVideoElement;
export const isBitmap = (value) => typeof ImageBitmap !== "undefined" && value instanceof ImageBitmap;
export const numberOf = (value, ...given) => { const got = typeof value === "function" ? value(...given) : value; return typeof got === "boolean" ? +got : got; };

export const folderOf = (path) => path.slice(0, path.lastIndexOf("/") + 1);
export function joinPath(from, path) {
  if (!path.startsWith(".")) return path;
  const out = folderOf(from).split("/").filter(Boolean);
  for (const word of path.split("/")) { if (word === "..") out.pop(); else if (word !== "." && word !== "") out.push(word); }
  return out.join("/");
}

export class Budget {
  constructor(ms) { this.end = performance.now() + ms; this.used = 0; }
  has() { return this.used++ === 0 || performance.now() < this.end; }
}
