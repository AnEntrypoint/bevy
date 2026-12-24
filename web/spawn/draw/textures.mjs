import { desk, newId, dropId, bytesOf, isView, isCanvas, isVideo, isBitmap, tell, joinPath } from "./desk.mjs";
import { buffers, ownBuffer } from "./buffers.mjs";
import { generic, makeGroup, bufferRow, viewRow, drawPass, drawCorners } from "./programs.mjs";
import { sampledAs } from "./link.mjs";
import { files } from "../device/device.mjs";
import { isLean, leanPicture } from "./lean.mjs";

export const textures = new Map();
const USE = { from: 1, to: 2, read: 4, store: 8, draw: 16 };
const PLAIN = new Set(["r8unorm", "rg8unorm", "rgba8unorm", "rgba8unorm-srgb", "bgra8unorm", "bgra8unorm-srgb", "r16float", "rg16float", "rgba16float", "rg11b10ufloat", "rgb10a2unorm"]);
const NO_TARGET = /snorm|rgb9e5|^bc|^etc|^astc|^r16unorm|^rg16unorm/;
const WIDE = { r8: 1, rg8: 2, rgba8: 4, bgra8: 4, r16: 2, rg16: 4, rgba16: 8, r32: 4, rg32: 8, rgba32: 16, rgb9e5: 4, rgb10a2: 4, rg11b10: 4, depth16: 2, depth24: 4, depth32: 4 };
export const texelBytes = (format) => WIDE[/^[a-z]+\d+(?:[a-z]\d+)?/.exec(format)?.[0]] ?? 4;
export const isFiltered = (format) => PLAIN.has(format);
const canDraw = (format) => !NO_TARGET.test(format) && (format !== "rg11b10ufloat" || desk.features.has("rg11b10ufloat-renderable"));
const mipsFor = (w, h) => 1 + Math.floor(Math.log2(Math.max(w, h, 1)));
const flying = new Set();
export const pendingPictures = () => flying.size;
export function isComing(name, isWhole) {
  const t = textures.get(name); if (!t?.id || t.own || !(isFile(t.asked) || (Array.isArray(t.asked) && t.asked.some(isFile)))) return false;
  return Boolean(t.waiting) || (isWhole ? t.isFull !== true || t.mipDue || t.sizing > 0 : t.isFull !== true && !t.isLaid);
}
const sizes = (t, promise) => { t.sizing = (t.sizing ?? 0) + 1; return fly(promise.finally(() => t.sizing--)); };

export function fly(promise) { const one = promise.finally(() => flying.delete(one)); flying.add(one); return one; }

const decoded = (bytes, path, more = {}) => createImageBitmap(new Blob([bytes], { type: /\.svg/.test(path) ? "image/svg+xml" : "" }), { premultiplyAlpha: "none", colorSpaceConversion: "none", ...more });
export const comings = new Map();
export async function bitmapOf(path, swaps = null, isValues = false, name = null) {
  const small = swaps ? files.preview(path) : null; if (!small) { const bytes = await files.bytes(path); if (!bytes) throw new Error(path + ": no such picture in this game"); return decoded(bytes, path); }
  const sized = { resizeWidth: small.wide, resizeHeight: small.high, resizeQuality: isValues ? "pixelated" : "high" }, bytes = await files.bytes(small.path); if (!bytes) throw new Error(path + ": its preview is missing");
  const first = await decoded(bytes, small.path, sized); if (!isPreviewed(path)) return first;
  wholeOf(path, small, sized, name).then(swaps, (error) => { tell(error, path); swaps(null); });
  return first;
}
const tintOf = (source) => { const word = /#([^#]+)$/.exec(source)?.[1]; if (!word) return null; if (/^[0-9a-f]{6}$/i.test(word)) return [0, 2, 4].map((k) => parseInt(word.slice(k, k + 2), 16)).concat(255); if (!/^[A-Za-z0-9+/]{10}==$/.test(word)) return null; return [...atob(word)].slice(3).map((c) => c.charCodeAt(0)); };
const flat = (tint) => createImageBitmap(new ImageData(new Uint8ClampedArray(tint), 1, 1), { premultiplyAlpha: "none", colorSpaceConversion: "none" });
async function layerOf(t, source, swaps, isValues) {
  const tint = tintOf(source); if (tint && source.startsWith("#")) return flat(tint);
  try { return await bitmapOf(joinPath(t.path, source), swaps, isValues, t.name); } catch (error) { if (!tint) throw error; tell(error, t.path + ": textures." + t.name); return flat(tint); }
}
const isStandIn = (path) => { const small = files.preview(path); return small !== null && small !== undefined && files.url(path) === files.url(small.path); };
const isPreviewed = (path) => { const small = files.preview(path); return small !== null && small !== undefined && files.url(path) !== files.url(small.path); };
async function wholeOf(path, small, sized, name) {
  const coming = { path, name, order: 0 }; comings.set(coming, coming);
  try {
    const whole = await files.full(path, 0); if (!whole) throw new Error(path + ": no such picture in this game"); const full = await decoded(whole, path); if (full.width === small.wide && full.height === small.high) return full;
    full.close(); return await decoded(whole, path, sized);
  } finally { comings.delete(coming); }
}
export function orderComings(orderOf) { for (const one of comings.keys()) { const order = one.name === null ? 1 : orderOf(one.name); if (order !== one.order) { one.order = order; files.nears(one.path, order); } } }

const isAlike = (a, b) => { if (a.dimension !== b.dimension) return false; if (a.given === b.given) return true; for (const k of new Set([...Object.keys(a.given), ...Object.keys(b.given)])) if (a.given[k] !== b.given[k]) return false; return true; };
export function addTextures(path) {
  const table = desk.registry.world.textures;
  for (const [name, said] of table) {
    if (said.model !== undefined || name === "surface" || name === "display") continue;
    const had = textures.get(name); if (had && isAlike(had.said, said)) { had.said = said; continue; }
    if (had) forget(had);
    textures.set(name, { name, path: said.file?.path ?? path, said, id: 0, w: 0, h: 0, d: 0, mips: 1, format: "", gen: 0, stores: false, asked: undefined, layers: null, cut: null, video: null, copy: null, wants: false, mipDue: false });
  }
  for (const [name, t] of textures) if (!table.has(name) && !t.own) { forget(t); textures.delete(name); }
}
function forget(t) { shed(t); if (t.id) dropId("texture", t.id); if (t.copy) dropId("texture", t.copy.id); t.id = 0; t.copy = null; t.video?.pause?.(); desk.gen++; }

export function formatOf(t) {
  if (t.packed) return t.packed; const said = t.said.format;
  if (said === "rg11b10ufloat" && (!canDraw(said) || (desk.alpha && t.said.through))) return t.said.through ?? "rgba16float";
  return said;
}

function sizeNow(t) { const size = askedSize(t); t.tile = size; return t.said.tiled && t.room ? [Math.max(size[0], t.room[0]), Math.max(size[1], t.room[1]), size[2]] : size; }
export function widen(t, w, h) { if (w <= t.w && h <= t.h) return; t.room = [Math.max(w, t.w), Math.max(h, t.h)]; const [wide, high, d] = sizeNow(t); make(t, wide, high, d, mipped(t, wide, high, false)); }
export function pack(sizes) {
  const order = sizes.map((_, i) => i).sort((a, b) => sizes[b][1] - sizes[a][1] || sizes[b][0] - sizes[a][0] || a - b), area = sizes.reduce((sum, [w, h]) => sum + w * h, 0); let wide = 1; for (const [w] of sizes) wide = Math.max(wide, w); while (wide * wide < area) wide *= 2;
  const at = new Array(sizes.length); let x = 0, y = 0, row = 0; for (const i of order) { const [w, h] = sizes[i]; if (x + w > wide) { x = 0; y += row; row = 0; } at[i] = [x, y]; x += w; row = Math.max(row, h); }
  return { w: wide, h: y + row, at };
}
function askedSize(t) {
  let size = t.said.size; if (typeof size === "function") size = size(desk.detail);
  if (size === undefined) size = 1;
  if (typeof size === "number") return [Math.max(1, Math.ceil(size * desk.wide)), Math.max(1, Math.ceil(size * desk.high)), 1];
  const [w = 1, h = 1, d = 1] = size; return [w, h, d].map((n) => Math.max(1, Math.round(typeof n === "function" ? n() : n)));
}

function make(t, w, h, d, mips, carries = false) {
  const format = formatOf(t), solid = t.said.dimension === "3d";
  const most = solid ? desk.limits.maxTextureDimension3D : desk.limits.maxTextureDimension2D;
  if (w > most || h > most || d > (solid ? most : desk.limits.maxTextureArrayLayers)) { tell(new Error("textures." + t.name + " is " + [w, h, d].join(" x ") + " and this device's end at " + most), t.path); w = Math.min(w, most); h = Math.min(h, most); d = Math.min(d, most); }
  t.stores = desk.registry.stored?.has(t.name) ?? false;
  const usage = USE.from | USE.to | USE.read | (canDraw(format) ? USE.draw : 0) | (t.stores ? USE.store : 0);
  const old = carries ? t.id : 0; if (old) t.id = 0;
  t.id ||= newId("texture"); t.w = w; t.h = h; t.d = d; t.mips = mips; t.format = format; t.solid = solid;
  if (!desk.engine.draw_texture(t.id, new Uint32Array([w, h, d]), mips, format, solid, usage)) tell(new Error("textures." + t.name + ": '" + format + "' is no format of this device"), t.path);
  if (old) { desk.engine.draw_submit(); desk.engine.draw_copy(false, old, t.id); desk.engine.draw_submit(); dropId("texture", old); }
  t.gen = ++desk.gen; t.isNew = true;
  if (t.copy) { dropId("texture", t.copy.id); t.copy = null; }
}

const mipped = (t, w, h, given) => { const asked = t.said.mipLevelCount; const format = formatOf(t); if (asked !== undefined) return Math.min(asked, mipsFor(w, h)); return given && isFiltered(format) && t.said.dimension !== "3d" && (t.isDeep = isReadDeep(t)) ? mipsFor(w, h) : 1; };
const isReadDeep = (t) => typeof t.said.source !== "string" || desk.registry.isDeep(t.name);
const isPlain = (t, list) => list.length === 1 && typeof list[0] === "string" && !list[0].includes("#") && !t.said.cell && t.said.mipLevelCount === undefined && /^rgba8unorm(-srgb)?$/.test(t.said.format) && !desk.registry.stored?.has(t.name) && !desk.registry.passes.some((p) => p.targets.includes(t.name));
function layPacked(t, its) {
  t.packed = "bc7-rgba-unorm" + (/srgb/.test(t.said.format) ? "-srgb" : ""); make(t, its.w, its.h, 1, its.levels.length); t.sent = desk.frame; t.mipDue = false;
  its.levels.forEach((bytes, k) => { const across = Math.ceil(Math.max(1, its.w >> k) / 4), down = Math.ceil(Math.max(1, its.h >> k) / 4); desk.engine.draw_write_texture(t.id, k, new Uint32Array([0, 0, 0, 4 * across, 4 * down, 1]), 16 * across, down, bytes); });
}

const PAINTS = ["fillRect", "strokeRect", "clearRect", "fill", "stroke", "fillText", "strokeText", "drawImage", "putImageData", "reset", "transferFromImageBitmap"], strokes = new WeakMap();
function watch(canvas) {
  if (strokes.has(canvas)) return; const said = { count: 0 }; strokes.set(canvas, said);
  const pen = canvas.getContext?.("2d") ?? canvas.getContext?.("bitmaprenderer"); if (!pen) return;
  for (const name of PAINTS) { const paint = pen[name]; if (typeof paint === "function") pen[name] = function (...given) { said.count = (said.count + 1) % 1048576; return paint.apply(this, given); }; }
}
const stampOf = (canvas) => (strokes.get(canvas).count * 65536 + canvas.width) * 65536 + canvas.height;
function paintOf(source) {
  if (isCanvas(source)) { watch(source); return stampOf(source); }
  if (!Array.isArray(source)) return 0; let sum = 0; for (const one of source) if (isCanvas(one)) { watch(one); sum = (sum * 31 + stampOf(one)) % 9007199254740881; } return sum;
}

const isFile = (source) => typeof source === "string" && !/\.(mp4|webm|mov|m4v)(\?|$)/i.test(source);
function shed(t) { if (t.waiting?.id) dropId("texture", t.waiting.id); t.waiting = null; }
function arrive(t, put) {
  if (!desk.registry.readBeside(t.name)) { put(t); t.isFull = true; return; }
  shed(t); const hidden = { ...t, id: 0, copy: null, mipGroups: undefined }; put(hidden); t.waiting = hidden; t.isFull = true;
}
function reveal(t) {
  const beside = desk.registry.readBeside(t.name); if (beside) for (const name of beside) { const other = textures.get(name); if (other?.id && !other.own && isFile(other.said.source) && other.isFull !== true) return; }
  const { id, w, h, d, mips, format, packed, cut, mipDue, solid, stores } = t.waiting; t.waiting = null; if (t.id) dropId("texture", t.id); if (t.copy) { dropId("texture", t.copy.id); t.copy = null; }
  Object.assign(t, { id, w, h, d, mips, format, packed, cut, mipDue, solid, stores, mipGroups: undefined, isLaid: true, isNew: true, sent: desk.frame, gen: ++desk.gen });
}

function begin(t) {
  shed(t); t.isFull = false; const source = t.said.source; t.asked = source; t.paint = paintOf(source); t.packed = null;
  if (source === undefined) { const [w, h, d] = sizeNow(t); make(t, w, h, d, mipped(t, w, h, false)); return; }
  if (isView(source)) { const [w, h, d] = sizeNow(t); make(t, w, h, d, mipped(t, w, h, false)); sendArray(t, source); return; }
  if (typeof source === "string" && /\.(mp4|webm|mov|m4v)(\?|$)/i.test(source)) { hold(t); film(t, source); return; }
  if (isVideo(source)) { hold(t); t.video = source; return; }
  if (isCanvas(source) || isBitmap(source)) { lay(t, [source]); return; }
  const list = Array.isArray(source) ? source : [source];
  t.count = list.length; t.isTold = false;
  if (list.every((one) => isCanvas(one) || isBitmap(one))) { list.length ? lay(t, list.slice()) : hold(t); return; }
  if (t.isLaid && list.length > 1 === t.d > 1 && Array.isArray(source)) t.isLaid = false; else hold(t);
  if (isFile(source) && desk.registry.readBeside(t.name) && isStandIn(joinPath(t.path, source))) { t.isFull = true; tell(new Error(source + ": only a stand-in of this picture is here, so what is cut from it is not drawn"), t.path + ": textures." + t.name); return; }
  if (!t.isWhole && isLean() && isPlain(t, list)) { t.isDeep = isReadDeep(t); const name = joinPath(t.path, list[0]), isMine = () => textures.get(t.name) === t && t.asked === source; fly(leanPicture(name, t.isDeep).then((its) => { if (!isMine()) return; if (its) arrive(t, (to) => layPacked(to, its)); else { t.isWhole = true; begin(t); } }, (error) => { t.isFull = true; tell(error, t.path + ": textures." + t.name); })); return; }
  const isValues = !/srgb/.test(t.format), early = new Map(), isMine = () => textures.get(t.name) === t && t.asked === source, fails = (error) => { if (isMine()) t.isFull = true; tell(error, t.path + ": textures." + t.name); };
  if (isFile(source) && desk.registry.readBeside(t.name)) {
    const path = joinPath(t.path, source), small = files.preview(path);    const lays = (full) => { if (isMine()) arrive(t, (to) => lay(to, [full])); full.close(); };
    if (isPreviewed(path)) { const sized = { resizeWidth: small.wide, resizeHeight: small.high, resizeQuality: isValues ? "pixelated" : "high" }; fly(wholeOf(path, small, sized, t.name).then(lays).catch(fails)); } else fly(bitmapOf(path, small ? () => {} : null, isValues, t.name).then(lays).catch(fails)); return;
  }
  let due = list.filter((one) => typeof one === "string" && isPreviewed(joinPath(t.path, one))).length; const settles = (k, full) => { if (full) swapPicture(t, k, full); if (--due === 0) t.isFull = true; };
  const swaps = (k) => (full) => { if (!isMine()) { full?.close(); return; } if (!t.isLaid) { early.set(k, full); return; } settles(k, full); };
  fly(Promise.all(list.map((one, k) => (typeof one === "string" ? layerOf(t, one, swaps(k), isValues) : one))).then((all) => { if (textures.get(t.name) === t) { lay(t, all.filter(Boolean)); t.isLaid = true; if (due === 0) t.isFull = true; for (const [k, full] of early) settles(k, full); early.clear(); for (const one of all) if (isBitmap(one) && !list.includes(one)) one.close(); } }, fails));
}

function hold(t) {
  t.isLaid = false;
  const layers = t.said.dimension === "2d-array" ? Math.max(1, t.count ?? 1) : 1; make(t, 1, 1, layers, 1);
  if (/^(rgba8|bgra8)/.test(t.format)) desk.engine.draw_write_texture(t.id, 0, new Uint32Array([0, 0, 0, 1, 1, layers]), 4, 1, new Uint8Array(4 * layers));
}

function film(t, path) {
  const video = document.createElement("video"); video.muted = video.loop = video.playsInline = true; video.crossOrigin = "anonymous"; video.src = files.url(joinPath(t.path, path));
  const plays = () => video.play().catch(() => globalThis.addEventListener("pointerdown", plays, { once: true }));
  video.addEventListener("error", () => tell(new Error(path + ": the video could not be read"), t.path)); plays(); t.video = video;
}

const wideOf = (s) => s.videoWidth || s.displayWidth || s.width, highOf = (s) => s.videoHeight || s.displayHeight || s.height;
function lay(t, list) {
  if (list.every((one) => !(wideOf(one) > 0 && highOf(one) > 0))) { hold(t); return; }
  const cell = t.said.cell; let w = 1, h = 1, across = 1, d = list.length;
  if (cell) { [w, h] = cell; across = Math.max(1, Math.floor(wideOf(list[0]) / w)); d = across * Math.max(1, Math.floor(highOf(list[0]) / h)); }
  else for (const one of list) { w = Math.max(w, wideOf(one)); h = Math.max(h, highOf(one)); }
  const mips = mipped(t, w, h, true);
  if (!t.id || t.w !== w || t.h !== h || t.d !== d || t.mips !== mips || t.format !== formatOf(t)) make(t, w, h, d, mips);
  t.cut = cell ? { w, h, across } : null;
  if (!canDraw(t.format)) { tell(new Error("textures." + t.name + ": a picture cannot be copied into '" + t.format + "'"), t.path); return; }
  if (cell) for (let k = 0; k < d; k++) copy(t, k, list[0], (k % across) * w, Math.floor(k / across) * h, w, h);
  else list.forEach((one, k) => { if (wideOf(one) === w && highOf(one) === h) copy(t, k, one, 0, 0, w, h); else if (wideOf(one) > 0) sizes(t, createImageBitmap(one, { resizeWidth: w, resizeHeight: h, resizeQuality: "high", premultiplyAlpha: "none" }).then((sized) => { copy(t, k, sized, 0, 0, w, h); sized.close(); t.mipDue = true; })); });
  t.mipDue = t.mips > 1;
}
function swapPicture(t, layer, full) {
  if (t.cut) { const { w, h, across } = t.cut; if (layer === 0) for (let k = 0; k < t.d; k++) copy(t, k, full, (k % across) * w, Math.floor(k / across) * h, w, h); }
  else if (full.width === t.w && full.height === t.h) copy(t, layer, full, 0, 0, t.w, t.h);
  else { sizes(t, createImageBitmap(full, { resizeWidth: t.w, resizeHeight: t.h, resizeQuality: /srgb/.test(t.format) ? "high" : "pixelated", premultiplyAlpha: "none" }).then((sized) => { if (textures.get(t.name) === t && t.id) { copy(t, layer, sized, 0, 0, t.w, t.h); t.mipDue = t.mips > 1; } sized.close(); })); }
  t.mipDue = t.mips > 1; full.close();
}
function copy(t, layer, from, x, y, w, h) { t.sent = desk.frame; if (w > 0 && h > 0 && !desk.engine.draw_image(t.id, layer, from, x, y, w, h)) tell(new Error("textures." + t.name + ": this source is no picture"), t.path); }

function sendArray(t, array, origin = [0, 0, 0], size = [t.w, t.h, t.d], packed = false) {
  const wide = texelBytes(t.format), [x = 0, y = 0, z = 0] = origin, [w = t.w, h = 1, d = 1] = size; if (w <= 0 || h <= 0 || d <= 0) return;
  const all = bytesOf(array), row = packed ? w * wide : t.w * wide, rows = packed ? h : t.h, start = packed ? 0 : (z * t.h + y) * row + x * wide, end = start + ((d - 1) * rows + h - 1) * row + w * wide;
  if (end > all.length) { if (all.length > 0) tell(new Error("textures." + t.name + ": its array holds " + all.length + " bytes and " + end + " were to be sent"), t.path); return; }
  desk.engine.draw_write_texture(t.id, 0, new Uint32Array([x, y, z, w, h, d]), row, rows, all.subarray(start, end)); t.sent = desk.frame; t.mipDue = t.mips > 1;
}

export function textureOf(name) { const t = textures.get(name); if (!t) return null; if (!t.id) begin(t); return t; }
export function copyOf(t) {
  if (!t.copy) { t.copy = { id: newId("texture"), gen: 0 }; desk.engine.draw_texture(t.copy.id, new Uint32Array([t.w, t.h, t.d]), 1, t.format, t.solid, USE.to | USE.read); t.copy.gen = ++desk.gen; }
  return t.copy;
}

const isPainted = (name) => desk.registry.stored.has(name) || desk.registry.passes.some((p) => p.targets.includes(name));
function renew(t) {
  const source = t.said.source, isFresh = source !== t.asked, [w, h, d] = sizeNow(t), high = t.h, isMoved = w !== t.w || h !== t.h || d !== t.d || t.format !== formatOf(t); if (!isFresh && !isMoved) return;
  const begins = isFresh ? source.begins ?? 0 : 0, isCarried = isMoved && t.id !== 0 && t.format === formatOf(t) && d === t.d && !t.solid && (source.length === 0 || (begins > 0 && w === t.w && isPainted(t.name))); t.asked = source;
  if (isMoved) make(t, w, h, d, mipped(t, w, h, false), isCarried);
  if (!isCarried) { sendArray(t, source); return; }
  const row = Math.min(high, Math.floor((begins * source.BYTES_PER_ELEMENT) / (w * texelBytes(t.format)))); if (source.length > 0 && row < h) sendArray(t, source, [0, row, 0], [w, h - row, 1]);
}

export function tellList(list) { if (list.some((one) => typeof one === "number")) throw new TypeError("gpu.writeBuffer takes a typed array of a file's buffers"); for (const t of textures.values()) if (t.said.source === list) t.isTold = true; }

export function settleTextures() {
  const stored = desk.registry.stored;
  for (const t of textures.values()) {
    if (!t.id || t.own) continue;
    if (t.waiting && t.said.source === t.asked) reveal(t);
    const source = t.said.source;
    if (t.isDeep === false && t.deepAt !== desk.registry.version) { t.deepAt = desk.registry.version; if (isReadDeep(t)) { t.isDeep = true; begin(t); continue; } }
    if (isView(source) && (t.asked === undefined || isView(t.asked))) renew(t);
    else if (source !== t.asked) begin(t);
    else if (source === undefined) {
      if (typeof t.said.size === "function" || typeof t.said.size === "number" || t.said.size === undefined || Array.isArray(t.said.size)) {
        const [w, h, d] = sizeNow(t); if (w !== t.w || h !== t.h || d !== t.d || t.format !== formatOf(t)) { make(t, w, h, d, mipped(t, w, h, false)); }
      }
    } else if (t.video) { const v = t.video; if (wideOf(v) > 0 && v.readyState >= 2 && t.at !== v.currentTime) { t.at = v.currentTime; lay(t, [v]); } }
    else if (Array.isArray(source) && (t.isTold || source.length !== t.count)) begin(t);
    else if ((isCanvas(source) || Array.isArray(source)) && paintOf(source) !== t.paint) begin(t);
    if (stored?.has(t.name) && !t.stores) { make(t, t.w, t.h, t.d, t.mips); if (isView(source)) sendArray(t, source); }
  }
  settleSurfaces();
  for (const t of textures.values()) if (t.mipDue && t.id) t.mipDue = !buildMips(t);
}

const loose = [];
export function dropLoose() { for (const [kind, id] of loose.splice(0)) dropId(kind, id); }

export function buildMips(t, layers = null, weighed = /srgb/.test(t.format) && t.name !== "surfaces_color") {
  if (t.mips < 2) return true;
  if (!isFiltered(t.format) || !canDraw(t.format)) { tell(new Error("textures." + t.name + ": smaller copies of '" + t.format + "' cannot be made here"), t.path); return true; }
  const program = generic("mip", t.format, { WEIGHED: weighed }); if (!program.isReady) return program.isLost;
  t.mipGroups = t.mipGroups?.gen === t.gen ? t.mipGroups : { gen: t.gen, of: new Map() };
  for (const layer of layers ?? Array.from({ length: t.d }, (_, i) => i)) for (let mip = 1; mip < t.mips; mip++) {
    const key = layer * 32 + mip; let group = t.mipGroups.of.get(key);
    if (!group) { group = newId("group"); makeGroup(group, program, [viewRow(0, t.id, "2d", mip - 1, 1, layer, 1)]); if (t.said.source === undefined) t.mipGroups.of.set(key, group); else loose.push(["group", group]); }
    drawPass({ colours: [{ id: t.id, layer, mip }], items: [drawCorners(program, group)] });
  }
  return true;
}

export function writeTexture(source, origin, size, data) {
  if (!desk.engine) return;
  let met = false;
  for (const t of textures.values()) {
    const said = t.said.source; if (said !== source && !(Array.isArray(said) && said.includes(source))) continue;
    met = true; if (!t.id) continue; if (isView(said)) renew(t);
    if (data !== undefined) { if (isView(data)) sendArray(t, data, origin, size, true); else { const [x = 0, y = 0, z = 0] = origin ?? []; tell(new Error("gpu.writeTexture: its data is a typed array, at " + [x, y, z].join(", ")), t.path); } }
    else if (isView(source)) sendArray(t, source, origin, size);
    else if (Array.isArray(said)) lay(t, said.filter(Boolean)); else lay(t, [source]);
  }
  if (!met) throw new Error("gpu.writeTexture: that source is in no file's textures");
}

export function readTexture(source) {
  return new Promise((done, fails) => {
    const t = [...textures.values()].find((one) => one.said.source === source || one.name === source); if (!t) return fails(new Error("gpu.readTexture: that array is in no file's textures"));
    textureOf(t.name);
    const wide = texelBytes(t.format), row = t.w * wide, laid = Math.ceil(row / 256) * 256, into = isView(source) ? source : new Uint8Array(row * t.h * t.d);
    const asked = desk.engine.draw_read_texture(t.id, 0, new Uint32Array([0, 0, 0, t.w, t.h, t.d]), laid, (bytes) => {
      if (bytes === null) return fails(new Error("gpu.readTexture: this device answered nothing"));
      const out = bytesOf(into); for (let r = 0; r < t.h * t.d; r++) out.set(bytes.subarray(r * laid, r * laid + row), r * row); done(into);
    });
    if (!asked) fails(new Error("gpu.readTexture: textures." + t.name + " is not on this device"));
  });
}

export function ownTexture(name, w, h, d, format, mips = 1, dimension = "2d") {
  let t = textures.get(name);
  if (t && t.id && t.w === w && t.h === h && t.d === d && t.format === format) return t;
  if (!t) { t = { name, own: true, path: "the drawing part", said: { format, dimension }, id: 0, gen: 0, copy: null }; textures.set(name, t); }
  t.said.format = format; make(t, w, h, d, mips); return t;
}

let surfaces = { version: -1, done: new Set(), side: 0, maps: new Map() };
const KEYS = { color: ["basecolor", "color", "albedo"], normal: ["normal"], rough: ["roughness"], metal: ["metalness", "metallic"], height: ["height", "displacement"] };
const FLAT = { color: [186, 186, 186, 255], normal: [128, 128, 255, 255], rough: [204, 204, 204, 255], metal: [0, 0, 0, 255], height: [128, 128, 128, 255] };

export function surfacesNeeded() { if (surfaces.side === 0) { surfaces.side = 1024; surfaces.wanted = true; settleSurfaces(); } }
function settleSurfaces() {
  if (!surfaces.wanted) return;
  const registry = desk.registry, layers = Math.max(1, registry.surfaceLayers()), side = surfaces.side, mips = mipsFor(side, side);
  const color = textures.get("surfaces_color"); let isNew = false;
  if (!color || color.d !== layers) { surfaces.done.clear(); isNew = true; }
  const c = ownTexture("surfaces_color", side, side, layers, "rgba8unorm-srgb", mips, "2d-array"), n = ownTexture("surfaces_normal", side, side, layers, "rgba8unorm", mips, "2d-array");
  if (isNew) for (let layer = 0; layer < layers; layer++) paint(c, n, layer, null);
  for (const { source, layer } of registry.surfaceList) {
    if (surfaces.done.has(layer)) continue;
    const had = surfaces.maps.get(source);
    if (had === undefined) { surfaces.maps.set(source, null); fly(readMaps(source, () => surfaces.done.delete(layer)).then((maps) => surfaces.maps.set(source, maps), (error) => { surfaces.maps.set(source, false); tell(error, "surfaces"); })); }
    else if (had && paint(c, n, layer, had)) surfaces.done.add(layer); else if (had === false) surfaces.done.add(layer);
  }
  surfaces.held = surfaces.held?.filter((again) => !again()) ?? [];
}
async function readMaps(source, again) {
  const maps = {}, late = {}; let isRead = false, awaited = 0;
  const swaps = (part) => { awaited++; return (full) => { late[part] = full; awaited--; if (isRead && awaited === 0) lateMaps(source, maps, late, again); }; };
  if (typeof source !== "string") throw new Error("a surface is the path of its .pbr.json or of a picture");
  if (/\.json(\?|$)/.test(source)) {
    const bytes = await files.bytes(source); if (!bytes) throw new Error(source + ": no such surface in this game");
    const said = JSON.parse(new TextDecoder().decode(bytes)).maps ?? {}, low = Object.fromEntries(Object.entries(said).map(([k, v]) => [k.toLowerCase(), v]));
    await Promise.all(Object.keys(KEYS).map(async (part) => { const key = KEYS[part].find((k) => low[k]); if (!key) return; maps[part] = await bitmapOf(low[key], files.preview(low[key]) ? swaps(part) : null); }));
    if (!maps.color) throw new Error(source + ": it holds no basecolor map (" + Object.keys(said).join(", ") + ")");
  } else maps.color = await bitmapOf(source, files.preview(source) ? swaps("color") : null);
  isRead = true; if (awaited > 0) keptMaps.add(maps); else if (Object.keys(late).length) lateMaps(source, maps, late, again); return maps;
}
const keptMaps = new WeakSet();
function lateMaps(source, maps, late, again) {
  for (const part in late) { maps[part]?.close?.(); maps[part] = late[part]; delete late[part]; } keptMaps.delete(maps); surfaces.maps.set(source, maps); again();
}
function paint(c, n, layer, maps) {
  const a = generic("surfaceColor", "rgba8unorm-srgb", { SIDE: surfaces.side + ".0" }), b = generic("surfaceNormal", "rgba8unorm", { SIDE: surfaces.side + ".0" });
  if (!a.isReady || !b.isReady) { if (maps === null) (surfaces.held ??= []).push(() => surfaces.done.has(layer) || paint(c, n, layer, null)); return false; }
  const made = {};
  for (const part in KEYS) {
    const id = newId("texture"), map = maps?.[part], w = map?.width ?? 1, h = map?.height ?? 1; made[part] = id; loose.push(["texture", id]);
    desk.engine.draw_texture(id, new Uint32Array([w, h, 1]), 1, part === "color" ? "rgba8unorm-srgb" : "rgba8unorm", false, USE.to | USE.read | USE.draw);
    if (map) desk.engine.draw_image(id, 0, map, 0, 0, w, h); else desk.engine.draw_write_texture(id, 0, new Uint32Array([0, 0, 0, 1, 1, 1]), 4, 1, new Uint8Array(FLAT[part]));
  }
  for (const [t, program, parts] of [[c, a, ["color", "height"]], [n, b, ["normal", "rough", "metal"]]]) {
    const group = newId("group"); makeGroup(group, program, parts.map((part, i) => viewRow(i, made[part]))); loose.push(["group", group]);
    drawPass({ colours: [{ id: t.id, layer }], items: [drawCorners(program, group)] });
    buildMips(t, [layer]) || (t.mipDue = true);
  }
  if (maps && !keptMaps.has(maps)) for (const part in maps) maps[part].close?.();
  return true;
}

const boxes = new Map();
export function blit(from, to, x, y, w, h) {
  const program = generic("lay", to.format); if (!program.isReady) return false;
  const key = [from.id, from.gen, x, y, w, h].join(" ") + to.format; let one = boxes.get(key);
  if (!one) { if (boxes.size > 32) { for (const old of boxes.values()) { dropId("group", old.group); dropId("buffer", old.box); } boxes.clear(); } one = { box: ownBuffer(new Float32Array([x, y, w, h])), group: newId("group") }; makeGroup(one.group, program, [viewRow(0, from.id, "2d", 0, 1, 0, 1), bufferRow(1, one.box)]); boxes.set(key, one); }
  return drawPass({ viewport: [x, y, w, h], colours: [{ id: to.id, load: true }], items: [drawCorners(program, one.group)] });
}

export const heightAsked = () => {
  const size = desk.registry.world.textures.get("surface")?.size ?? desk.registry.pictureSize; if (size === undefined) return null;
  if (typeof size === "string") { const b = buffers.get(size), array = b && (isView(b.given) ? b.given : b.array); const high = array ? +array[0] : 0; return high > 0 ? [0, high] : null; }
  const now = typeof size === "function" ? size() : size; return typeof now === "number" ? (now === 1 ? null : [0, Math.max(1, Math.round(now * desk.glassHigh))]) : Array.isArray(now) ? now : null;
};
