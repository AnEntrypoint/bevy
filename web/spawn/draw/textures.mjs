import { desk, detailOf, broken, newId, dropId, bytesOf, isView, isCanvas, isVideo, isBitmap, tell, joinPath } from "./desk.mjs";
import { buffers, ownBuffer } from "./buffers.mjs";
import { generic, makeGroup, bufferRow, viewRow, drawPass, drawCorners } from "./programs.mjs";
import { sampledAs } from "./link.mjs";
import { files } from "../device/device.mjs";
import { goLean, isLean, isWorth, leanPicture } from "./lean.mjs";
import { bitmapFrom } from "../device/vector.mjs";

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
export function pictureState() {
  let all = 0; const left = [];
  for (const [name, t] of textures) {
    if (t.own || !t.id || ![t.asked].flat().some(isFile)) continue;
    all++; if (t.isFailed || t.isLost) left.push(name + " (did not load)"); else if (t.isFull !== true || t.waiting || t.sizing > 0) left.push(name);
  }
  return { all, left };
}
export function isComing(name, isWhole) {
  const t = textures.get(name); if (!t?.id || t.own || !(isFile(t.asked) || (Array.isArray(t.asked) && t.asked.some(isFile)))) return false;
  if (t.isLost || (t.waiting && isBesideLost(t))) return false; return Boolean(t.waiting) || (isWhole ? t.isFull !== true || t.mipDue || t.sizing > 0 : t.isFull !== true && !t.isLaid);
}
const sizes = (t, promise) => { t.sizing = (t.sizing ?? 0) + 1; return fly(promise.finally(() => t.sizing--)); };

export function fly(promise) { const one = promise.finally(() => flying.delete(one)); flying.add(one); return one; }

const decoded = (bytes, path, more = {}) => bitmapFrom(bytes, { premultiplyAlpha: "none", colorSpaceConversion: "none", ...more });
export const comings = new Map();
export const pauses = [5000, 15000, 45000, 120000, 300000, 600000];
const laters = new Set(); let hears = false;
function asksAgain(turn, act) {
  const one = { go() { if (!laters.delete(one)) return; clearTimeout(one.timer); act(turn + 1); } }; laters.add(one);
  one.timer = setTimeout(one.go, pauses[Math.min(turn, pauses.length - 1)]); one.timer.unref?.();
  if (!hears && globalThis.addEventListener) { hears = true; globalThis.addEventListener("online", asksNow); }
}
export function asksNow() { for (const one of [...laters]) one.go(); }
function keepsAsking(turn, reads, isWanted, comes) {
  asksAgain(turn, async (next) => { if (!isWanted()) return; let got = null; try { got = await reads(); } catch { keepsAsking(next, reads, isWanted, comes); return; } if (isWanted()) comes(got); else got.close?.(); });
}
const always = () => true;
const sizedTo = (small, isValues) => ({ resizeWidth: small.wide, resizeHeight: small.high, resizeQuality: isValues || small.cells ? "pixelated" : "high" });
async function lateOf(path) {
  const bytes = await files.late(path); if (!bytes) throw new Error(path + ": no such picture in this game"); return decoded(bytes, path);
}
async function wholeAlone(path, isValues, name) {
  if (files.isLate(path)) return lateOf(path);
  if (isPreviewed(path)) { const small = files.preview(path); return wholeOf(path, small, sizedTo(small, isValues), name); }
  return bitmapOf(path, null, isValues, name);
}
export async function bitmapOf(path, swaps = null, isValues = false, name = null, isWanted = always) {
  const small = swaps ? files.preview(path) : null; if (!small) { const bytes = await files.bytes(path); if (!bytes) throw new Error(path + ": no such picture in this game"); return decoded(bytes, path); }
  const sized = sizedTo(small, isValues), bytes = await files.bytes(small.path); if (!bytes) throw new Error(path + ": its preview is missing");
  const first = await decoded(bytes, small.path, sized); if (!isPreviewed(path)) return first;
  wholeOf(path, small, sized, name).then(swaps, (error) => { tell(error, path); swaps(null); keepsAsking(0, () => wholeOf(path, small, sized, name), isWanted, swaps); });
  return first;
}
const tintOf = (source) => { const word = /#([^#]+)$/.exec(source)?.[1]; if (!word) return null; if (/^[0-9a-f]{6}$/i.test(word)) return [0, 2, 4].map((k) => parseInt(word.slice(k, k + 2), 16)).concat(255); if (!/^[A-Za-z0-9+/]{10}==$/.test(word)) return null; return [...atob(word)].slice(3).map((c) => c.charCodeAt(0)); };
const flat = (tint, w = 1, h = 1) => createImageBitmap(new ImageData(new Uint8ClampedArray(4 * w * h).map((_, i) => tint[i & 3]), w, h), { premultiplyAlpha: "none", colorSpaceConversion: "none" });
const isNormal = (t, source) => !/srgb/.test(t.said.format) && /normal|nrm|bump/i.test(t.name + " " + source);
async function layerOf(t, source, swaps, isValues, isWanted, comes) {
  const tint = tintOf(source); if (tint && source.startsWith("#")) return flat(tint);
  const path = joinPath(t.path, source);
  try { return await bitmapOf(path, swaps, isValues, t.name, isWanted); } catch (error) {
    tell(error, t.path + ": textures." + t.name); swaps(null); keepsAsking(0, () => wholeAlone(path, isValues, t.name), isWanted, comes);
    const plain = await flat(tint ?? FLAT[isNormal(t, source) ? "normal" : "color"], ...(t.said.cell ?? [1, 1])); (t.plains ??= new Set()).add(plain); return plain;
  }
}
const isStandIn = (path) => { const small = files.preview(path); return small !== null && small !== undefined && files.url(path) === files.url(small.path); };
const isPreviewed = (path) => { const small = files.preview(path); return small !== null && small !== undefined && files.url(path) !== files.url(small.path); };
const orderFor = (distance, bytes) => (4 + distance) * bytes;
async function wholeOf(path, small, sized, name) {
  const coming = { path, name, bytes: small.bytes ?? 1e6, order: 0 }; coming.order = orderFor(name === null ? 0 : 1, coming.bytes); comings.set(coming, coming);
  try {
    const whole = await files.full(path, coming.order); if (!whole) throw new Error(path + ": no such picture in this game"); const full = await decoded(whole, path); if (full.width === small.wide && full.height === small.high) return full;
    full.close(); return await decoded(whole, path, sized);
  } finally { comings.delete(coming); }
}
export const blankPictures = () => [...textures.values()].filter((t) => t.id && !t.own && t.w <= 1 && t.h <= 1 && [t.said.source].flat().some((one) => typeof one === "string" && isFile(one) && isPreviewed(joinPath(t.path, one)))).map((t) => t.name);
export function orderComings(orderOf) { for (const one of comings.keys()) { const order = orderFor(one.name === null ? 0 : orderOf(one.name), one.bytes); if (order !== one.order) { one.order = order; files.nears(one.path, order); } } }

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
const SLACK_FRAMES = 600;
export function widen(t, w, h) {
  const most = desk.limits.maxTextureDimension2D; if (w > most || h > most) { if (!t.isOver) tell(new Error("textures." + t.name + ": its cameras need " + w + " x " + h + " and this device ends at " + most + ", so some of them are not drawn"), t.path); t.isOver = true; w = Math.min(w, most); h = Math.min(h, most); }
  const isFirst = t.widened !== desk.frame, need = (t.need ??= { w: 0, h: 0, from: desk.frame }); t.widened = desk.frame; need.w = Math.max(need.w, w); need.h = Math.max(need.h, h);
  let room = null; if (w > t.w || h > t.h) room = [w, h].map((n, k) => (n > [t.w, t.h][k] ? Math.min(most, 64 * Math.ceil(n / 64)) : [t.w, t.h][k]));
  else if (isFirst && desk.frame - need.from > SLACK_FRAMES) { const [bw, bh] = t.tile; if (2 * Math.max(need.w, bw) * Math.max(need.h, bh) < t.w * t.h) room = [need.w, need.h]; t.need = { w, h, from: desk.frame }; }
  if (room === null) return; t.room = room; const [wide, high, d] = sizeNow(t); make(t, wide, high, d, mipped(t, wide, high, false));
}
export function fitTiles(views, most) {
  let packed = null;
  for (let step = 16; step > 0; step--) {
    const k = step / 16, cuts = k === 1 ? views.map((v) => v.cut) : views.map((v) => [Math.floor(v.cut[0] * k), Math.floor(v.cut[1] * k), Math.max(1, Math.floor(v.cut[2] * k)), Math.max(1, Math.floor(v.cut[3] * k))]), sizes = cuts.map((c, i) => (views[i].isShut ? [0, 0] : [c[2], c[3]]));
    for (const width of [1, most]) { packed = { ...pack(sizes, width), cuts, k }; if (packed.w <= most && packed.h <= most) return packed; }
  }
  return packed;
}
export function pack(sizes, width = 1) {
  const order = sizes.map((_, i) => i).sort((a, b) => sizes[b][1] - sizes[a][1] || sizes[b][0] - sizes[a][0] || a - b), area = sizes.reduce((sum, [w, h]) => sum + w * h, 0); let wide = width; for (const [w] of sizes) wide = Math.max(wide, w); while (wide * wide < area && width === 1) wide *= 2;
  const at = new Array(sizes.length); let x = 0, y = 0, row = 0; for (const i of order) { const [w, h] = sizes[i]; if (x + w > wide) { x = 0; y += row; row = 0; } at[i] = [x, y]; x += w; row = Math.max(row, h); }
  return { w: wide, h: y + row, at };
}
function askedSize(t) {
  let size = t.said.size; if (typeof size === "function") size = size(detailOf(t.path));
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
  t.gen = ++desk.gen; t.isNew = true; t.born = desk.frame;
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
  const beside = desk.registry.readBeside(t.name); if (beside) for (const name of beside) { const other = textures.get(name); if (other?.id && !other.own && isFile(other.said.source) && ((other.isFull !== true && !other.isLaid && !other.isLate) || other.isLost)) return; }
  const { id, w, h, d, mips, format, packed, cut, mipDue, solid, stores } = t.waiting; t.waiting = null; if (t.id) dropId("texture", t.id); if (t.copy) { dropId("texture", t.copy.id); t.copy = null; }
  Object.assign(t, { id, w, h, d, mips, format, packed, cut, mipDue, solid, stores, mipGroups: undefined, isLaid: true, isNew: true, sent: desk.frame, gen: ++desk.gen });
}

function isBesideLost(t) { for (const name of desk.registry.readBeside(t.name) ?? []) if (textures.get(name)?.isLost) return true; return false; }
function comesLate(t, list, k, full) {
  if (list.length === 1) { lay(t, [full]); full.close(); return; }
  if (t.w === 1 && t.h === 1 && t.alone && wideOf(full) * highOf(full) > 1) { t.alone[k] = full; lay(t, t.alone); t.alone = null; return; }
  swapPicture(t, k, full);
}
function begin(t) {
  shed(t); t.isFull = false; t.isFailed = false; t.isLate = false; t.isLost = false; t.alone = null; t.plains = null; const turn = (t.turn = (t.turn ?? 0) + 1); const source = t.said.source; t.asked = source; t.paint = paintOf(source); t.packed = null;
  if (source === undefined) { const [w, h, d] = sizeNow(t); make(t, w, h, d, mipped(t, w, h, false)); return; }
  if (isView(source)) { const [w, h, d] = sizeNow(t); make(t, w, h, d, mipped(t, w, h, false)); sendArray(t, source); return; }
  if (typeof source === "string" && /\.(mp4|webm|mov|m4v)(\?|$)/i.test(source)) { hold(t); film(t, source); return; }
  if (isVideo(source)) { hold(t); t.video = source; return; }
  if (isCanvas(source) || isBitmap(source)) { lay(t, [source]); return; }
  const list = Array.isArray(source) ? source : [source];
  t.count = list.length; t.isTold = false;
  if (list.every((one) => isCanvas(one) || isBitmap(one))) { list.length ? lay(t, list.slice()) : hold(t); return; }
  if (t.isLaid && list.length > 1 === t.d > 1 && Array.isArray(source)) t.isLaid = false; else hold(t);
  if (isFile(source) && desk.registry.readBeside(t.name) && isStandIn(joinPath(t.path, source))) tell(new Error(source + ": only a stand-in of this picture is here, so what is cut from it has not its own shape"), t.path + ": textures." + t.name);
  if (isFile(source) && files.isLate(joinPath(t.path, source))) {
    const path = joinPath(t.path, source), isMine = () => textures.get(t.name) === t && t.turn === turn, reads = () => lateOf(path), lays = (full) => { if (isMine()) { t.isLost = false; arrive(t, (to) => lay(to, [full])); } full.close(); };
    t.isLate = true; reads().then(lays, (error) => { tell(error, t.path + ": textures." + t.name); if (isMine()) { t.isLost = true; keepsAsking(0, reads, isMine, lays); } }); return;
  }
  if (!t.isWhole && isLean() && isPlain(t, list) && !isPreviewed(joinPath(t.path, list[0]))) { t.isDeep = isReadDeep(t); const name = joinPath(t.path, list[0]), isMine = () => textures.get(t.name) === t && t.turn === turn; fly(leanPicture(name, t.isDeep).then((its) => { if (!isMine()) return; if (its) arrive(t, (to) => layPacked(to, its)); else { t.isWhole = true; begin(t); } }, (error) => { tell(error, t.path + ": textures." + t.name); if (isMine()) { t.isWhole = true; begin(t); } })); return; }
  const isValues = !/srgb/.test(t.format), early = new Map(), isMine = () => textures.get(t.name) === t && t.turn === turn, fails = (error) => { if (isMine()) t.isFull = t.isFailed = true; tell(error, t.path + ": textures." + t.name); };
  if (isFile(source) && desk.registry.readBeside(t.name) && !isPreviewed(joinPath(t.path, source))) {
    const path = joinPath(t.path, source), small = files.preview(path), lays = (full) => { if (isMine()) { t.isLost = false; arrive(t, (to) => lay(to, [full])); } full.close(); }, reads = () => bitmapOf(path, small ? () => {} : null, isValues, t.name);
    fly(reads().then(lays, (error) => { fails(error); if (isMine()) { t.isLost = true; keepsAsking(0, reads, isMine, lays); } }).catch(fails)); return;
  }
  const due = new Set(list.keys().filter((k) => typeof list[k] === "string" && isPreviewed(joinPath(t.path, list[k])))), settles = (k, full) => { if (full) comesLate(t, list, k, full); if (due.delete(k) && due.size === 0) t.isFull = true; };
  const swaps = (k) => (full) => { if (!isMine()) { full?.close(); return; } if (!t.isLaid) { if (full || !early.has(k)) early.set(k, full); return; } settles(k, full); };
  fly(Promise.all(list.map((one, k) => (typeof one === "string" ? layerOf(t, one, swaps(k), isValues, isMine, (full) => (t.isLaid ? comesLate(t, list, k, full) : swaps(k)(full))) : one))).then((all) => { const isKept = isMine() && t.plains !== null && list.length > 1 && t.plains.size === all.length; if (isMine()) { lay(t, all.filter(Boolean)); t.isLaid = true; if (isKept) t.alone = all; if (due.size === 0) t.isFull = true; for (const [k, full] of early) settles(k, full); early.clear(); } if (!isKept) for (const one of all) if (isBitmap(one) && !list.includes(one)) one.close(); }).catch(fails));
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
  else list.forEach((one, k) => { if (wideOf(one) === w && highOf(one) === h) copy(t, k, one, 0, 0, w, h); else if (wideOf(one) > 0) resized(t, k, one, "high"); });
  t.mipDue = t.mips > 1;
}
function resized(t, layer, from, resizeQuality, done = () => {}) {
  const { w, h } = t, laid = (t.laid ??= [])[layer] = ((t.laid?.[layer] ?? 0) + 1);
  sizes(t, createImageBitmap(from, { resizeWidth: w, resizeHeight: h, resizeQuality, premultiplyAlpha: "none" }).then((sized) => { if (t.id && t.laid[layer] === laid && t.w === w && t.h === h) { copy(t, layer, sized, 0, 0, w, h); t.mipDue = t.mips > 1; } sized.close(); }, (error) => tell(error, t.path + ": textures." + t.name)).finally(done));
}
function swapPicture(t, layer, full) {
  if (t.cut) { const { w, h, across } = t.cut; if (layer === 0) for (let k = 0; k < t.d; k++) copy(t, k, full, (k % across) * w, Math.floor(k / across) * h, w, h); }
  else if (full.width === t.w && full.height === t.h) copy(t, layer, full, 0, 0, t.w, t.h);
  else { resized(t, layer, full, /srgb/.test(t.format) ? "high" : "pixelated", () => full.close()); t.mipDue = t.mips > 1; return; }
  t.mipDue = t.mips > 1; full.close();
}
function copy(t, layer, from, x, y, w, h) { t.sent = desk.frame; if (t.laid?.[layer]) t.laid[layer]++; if (w > 0 && h > 0 && !desk.engine.draw_image(t.id, layer, from, x, y, w, h)) tell(new Error("textures." + t.name + ": this source is no picture"), t.path); }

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

const PRESS_WAITS = 240;
let pressing = null;
const pressable = () => [...textures.values()].filter((t) => t.id && !t.own && !t.packed && !t.isWhole && t.isFull === true && t.asked === t.said.source && typeof t.asked === "string" && isPlain(t, [t.asked]) && isWorth(t.w, t.h)).sort((a, b) => b.w * b.h - a.w * a.h);
async function pressAll() {
  for (let still = 0; still < PRESS_WAITS; ) {
    const t = pressable()[0]; if (!t) { if (pendingPictures() === 0) return; still++; await new Promise((done) => setTimeout(done, 500)); continue; }
    const turn = t.turn, isMine = () => textures.get(t.name) === t && t.turn === turn && t.id;
    try { const its = await leanPicture(joinPath(t.path, t.asked), (t.isDeep = isReadDeep(t))); if (!isMine()) continue; if (its) layPacked(t, its); else t.isWhole = true; } catch (error) { t.isWhole = true; tell(error, t.path + ": textures." + t.name); }
  }
}
export function pressTextures() { if (pressing || !goLean()) return pressing !== null; if (pressable().length === 0 && pendingPictures() === 0) return false; pressing = pressAll().finally(() => { pressing = null; }); return true; }
export function remakeTextures(since) {
  for (const t of textures.values()) {
    if (!t.id || !(t.born >= since)) continue;
    if (t.own) { t.w = 0; if (t.name.startsWith("surfaces_")) surfaces.done.clear(); } else if (t.said.source === undefined) t.w = 0; else if (t.said.source === t.asked) begin(t);
  }
}
export function settleTextures() {
  for (const t of textures.values()) if (t.id && !t.own) { try { settleOne(t, desk.registry.stored); } catch (error) { tell(error, t.path + ": textures." + t.name); } }
  settleSurfaces();
  for (const t of textures.values()) if (t.mipDue && t.id) t.mipDue = !buildMips(t);
}
function settleOne(t, stored) {
  {
    if (t.waiting && t.said.source === t.asked) reveal(t);
    const source = t.said.source;
    if (t.isDeep === false && t.deepAt !== desk.registry.version) { t.deepAt = desk.registry.version; if (isReadDeep(t)) { t.isDeep = true; begin(t); return; } }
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

const holds = (said, source) => said === source || (Array.isArray(said) && said.includes(source));

function layNew(source) {
  if ([...textures.values()].some((t) => holds(t.said.source, source))) return;
  const { world } = desk.registry; world.table();
  if ([...world.textures.values()].some((said) => holds(said.source, source))) addTextures();
}

export function writeTexture(source, origin, size, data) {
  if (!desk.engine) return;
  let met = false;
  layNew(source);
  for (const t of textures.values()) {
    const said = t.said.source; if (data === undefined && t.said.size === source) { met = true; if (t.id && said !== undefined) renew(t); continue; } if (!holds(said, source)) continue;
    met = true; if (!t.id && data !== undefined) begin(t); if (!t.id) continue; if (isView(said)) renew(t);
    if (data !== undefined) { if (isView(data)) sendArray(t, data, origin, size, true); else { const [x = 0, y = 0, z = 0] = origin ?? []; tell(new Error("gpu.writeTexture: its data is a typed array, at " + [x, y, z].join(", ")), t.path); } }
    else if (isView(source)) sendArray(t, source, origin, size);
    else if (Array.isArray(said)) lay(t, said.filter(Boolean)); else lay(t, [source]);
  }
  if (!met) { const refused = new Error("gpu.writeTexture: that source is in no file's textures"); broken.push(refused.message); throw refused; }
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

let surfaces = { version: -1, done: new Set(), side: 0, maps: new Map(), shut: new WeakSet() };
const KEYS = { color: ["basecolor", "color", "albedo"], normal: ["normal"], rough: ["roughness"], metal: ["metalness", "metallic"], height: ["height", "displacement"] };
const FLAT = { color: [186, 186, 186, 255], normal: [128, 128, 255, 255], rough: [204, 204, 204, 255], metal: [0, 0, 0, 255], height: [128, 128, 128, 255] };

export function surfacesNeeded() { if (surfaces.side === 0) { surfaces.side = 1024; surfaces.wanted = true; settleSurfaces(); } }
function settleSurfaces() {
  if (!surfaces.wanted) return;
  const registry = desk.registry, layers = Math.max(1, registry.surfaceLayers()), side = surfaces.side, mips = mipsFor(side, side);
  const color = textures.get("surfaces_color"); let isNew = false;
  if (!color || color.d !== layers || color.w === 0 || textures.get("surfaces_normal")?.w === 0) { surfaces.done.clear(); isNew = true; }
  const c = ownTexture("surfaces_color", side, side, layers, "rgba8unorm-srgb", mips, "2d-array"), n = ownTexture("surfaces_normal", side, side, layers, "rgba8unorm", mips, "2d-array");
  if (isNew) for (let layer = 0; layer < layers; layer++) paint(c, n, layer, null);
  for (const { source, layer } of registry.surfaceList) {
    if (surfaces.done.has(layer)) continue;
    const had = surfaces.maps.get(source);
    if (had === undefined) { surfaces.maps.set(source, null); const again = () => { for (const one of desk.registry.surfaceList) if (one.source === source) surfaces.done.delete(one.layer); }; fly(readMaps(source, again).then((maps) => surfaces.maps.set(source, maps), (error) => { surfaces.maps.set(source, false); tell(error, "surfaces"); })); }
    else if (had === false) surfaces.done.add(layer);
    else if (had && surfaces.shut.has(had)) surfaces.maps.delete(source);
    else if (had) { let isDone = true; try { isDone = paint(c, n, layer, had); } catch (error) { tell(error, source); } if (isDone) surfaces.done.add(layer); }
  }
  surfaces.held = surfaces.held?.filter((again) => !again()) ?? [];
}
const keptMaps = new WeakSet(), closes = (maps) => { for (const part in maps) maps[part]?.close?.(); };
async function pathsOf(source, brought) {
  if (typeof source !== "string") throw new Error("a surface is the path of its .pbr.json or of a picture");
  if (!/\.json(\?|$)/.test(source)) return { color: source };
  const bytes = brought?.get(source) ?? await files.bytes(source); if (!bytes) throw Object.assign(new Error(source + ": no such surface in this game"), { isAway: true });
  const said = JSON.parse(new TextDecoder().decode(bytes)).maps ?? {}, low = Object.fromEntries(Object.entries(said).map(([k, v]) => [k.toLowerCase(), v])), paths = {};
  for (const part in KEYS) { const key = KEYS[part].find((k) => low[k]); if (key) paths[part] = low[key]; }
  if (!paths.color) throw Object.assign(new Error(source + ": it holds no basecolor map (" + Object.keys(said).join(", ") + ")"), { isWrong: true });
  return paths;
}
async function readMaps(source, again) {
  const maps = {}, late = {}, lost = new Set(); let isRead = false, awaited = 0, paths;
  const ends = () => { if (lost.size > 0) mapsAgain(0, source, lost, again); };
  const swaps = (part) => { awaited++; return (full) => { if (full) late[part] = full; else lost.add(paths[part]); awaited--; if (isRead && awaited === 0) { lateMaps(source, maps, late, again); ends(); } }; };
  try { paths = await pathsOf(source); } catch (error) { if (error.isWrong || typeof source !== "string") throw error; tell(error, "surfaces"); lost.add(source); ends(); return maps; }
  await Promise.all(Object.keys(paths).map(async (part) => {
    const path = paths[part], whole = isPreviewed(path) ? swaps(part) : null; let isAsked = false;
    try { maps[part] = await bitmapOf(path, whole && ((full) => { if (!isAsked) { isAsked = true; whole(full); } else full?.close(); }), false, null, () => false); } catch (error) { tell(error, source); if (whole) whole(null); else lost.add(path); }
  }));
  isRead = true; if (awaited > 0) keptMaps.add(maps); else { if (Object.keys(late).length) lateMaps(source, maps, late, again); ends(); } return maps;
}
function mapsAgain(turn, source, lost, again) {
  const isWanted = () => desk.registry.surfaceList.some((one) => one.source === source);
  asksAgain(turn, async (next) => {
    if (!isWanted()) return; const brought = new Map(), still = new Set();
    await Promise.all([...lost].map(async (path) => { let bytes = null; try { bytes = await files.full(path, 0); } catch { bytes = null; } if (bytes) brought.set(path, bytes); else still.add(path); }));
    if (brought.size === 0) { mapsAgain(next, source, still, again); return; }
    const maps = {};
    try {
      const paths = await pathsOf(source, brought);
      await Promise.all(Object.keys(paths).map(async (part) => { const path = paths[part]; try { maps[part] = await mapOf(path, brought.get(path), still.has(path)); } catch { still.add(path); } }));
    } catch (error) { closes(maps); tell(error, "surfaces"); mapsAgain(next, source, lost, again); return; }
    const had = surfaces.maps.get(source); surfaces.maps.set(source, maps); if (had && had !== maps) closes(had); again(); if (still.size > 0) mapsAgain(next, source, still, again);
  });
}
async function mapOf(path, bytes, isLost) {
  const small = files.preview(path), sized = small ? sizedTo(small, false) : {};
  if (bytes) return decoded(bytes, path, sized);
  if (!isLost) return wholeAlone(path, false, null);
  const first = small ? await files.bytes(small.path) : null; if (!first) throw new Error(path + ": it is not there"); return decoded(first, small.path, sized);
}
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
  if (maps && !keptMaps.has(maps)) { closes(maps); surfaces.shut.add(maps); }
  return true;
}

const boxes = new Map();
export function blit(from, to, x, y, w, h, kind = "lay") {
  const program = generic(kind, to.format); if (!program.isReady) return false;
  const key = [from.id, from.gen, x, y, w, h, kind].join(" ") + to.format; let one = boxes.get(key);
  if (!one) { if (boxes.size > 32) { for (const old of boxes.values()) { dropId("group", old.group); dropId("buffer", old.box); } boxes.clear(); } one = { box: ownBuffer(new Float32Array([x, y, w, h])), group: newId("group") }; makeGroup(one.group, program, [viewRow(0, from.id, "2d", 0, 1, 0, 1), bufferRow(1, one.box)]); boxes.set(key, one); }
  return drawPass({ viewport: [x, y, w, h], colours: [{ id: to.id, load: true }], items: [drawCorners(program, one.group)] });
}

export const heightAsked = () => {
  const size = desk.registry.world.textures.get("surface")?.size ?? desk.registry.pictureSize; if (size === undefined) return null;
  if (typeof size === "string") { const b = buffers.get(size), array = b && (isView(b.given) ? b.given : b.array); const high = array ? +array[0] : 0; return high > 0 ? [0, high] : null; }
  const now = typeof size === "function" ? size() : size; return typeof now === "number" ? (now === 1 ? null : [0, Math.max(1, Math.round(now * desk.glassHigh))]) : Array.isArray(now) ? now : null;
};
