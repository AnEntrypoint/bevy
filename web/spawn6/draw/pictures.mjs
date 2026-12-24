import { desk, tell } from "./desk.mjs";
import { Texture, mipsOf } from "./gpu.mjs";
import { scriptPath, cdnName } from "../read/shape.mjs";
import { bringsBlob } from "../../spawn/device/lasting.mjs";

const held = new Map(), waiting = [], playing = new Set();
let loading = 0;
const MOST = { low: 1024, medium: 2048, high: 4096, ultra: 4096 }, TEXELS = 3 << 20;
export const media = (name) => { const { site } = desk, key = cdnName(name) ?? name, from = site?.media; if (typeof from === "function") return from(key) ?? from("/" + key); return from?.[key] ?? from?.["/" + key] ?? null; };
export const engineScripts = new Map();
export const scriptOf = (path) => { const known = engineScripts.get(path); if (known) return known; const { site } = desk, table = site?.scripts ?? site?.load ?? {}, key = scriptPath(path); const load = table[key] ?? table["/" + key]; if (!load) throw new Error("there is no script '" + path + "'"); return load; };
const loaded = new Map();
export function moduleOf(path) { const key = scriptPath(path.split("?")[0]).split("#")[0]; let its = loaded.get(key); if (!its) loaded.set(key, (its = { module: null, ready: null })), loading++, (its.ready = Promise.resolve().then(scriptOf(key)).then((module) => { its.module = module; return module; }).finally(() => loading--)); return its; }
export function rolls(seed) { let s = typeof seed === "number" ? seed | 0 : [...String(seed)].reduce((h, c) => Math.imul(h ^ c.charCodeAt(0), 16777619), 2166136261); return () => { s = (s + 0x6d2b79f5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; }

class Picture {
  constructor(key, name, facts) { Object.assign(this, { key, name, facts, texture: null, wide: 0, high: 0, users: 0, fns: new Set(), source: null, error: null, meta: null, end: 0 }); this.ready = new Promise((done, fail) => { this.done = done; this.fail = fail; }); this.ready.catch(() => {}); }
  onReady(fn) { if (this.texture) fn(this); else this.fns.add(fn); return () => this.fns.delete(fn); }
  land(texture) { this.texture = texture; this.wide ||= texture.wide; this.high ||= texture.high; this.done(this); for (const fn of this.fns) fn(this); this.fns.clear(); }
  drop() { if (--this.users <= 0) this.end = desk.frame + 600; }
}

async function bitmapOf(name, { flip }) {
  const address = media(name) ?? (/^(https?:|blob:|data:|\.)/.test(name) ? name : desk.site?.fileUrl?.(name) ?? null);
  if (!address) throw new Error("the picture '" + name + "' is not on this site");
  const { answer, blob } = await bringsBlob(address);
  if (blob === null) throw new Error("the picture '" + name + "' did not come: " + answer.status);
  const options = { premultiplyAlpha: "none", colorSpaceConversion: "none", imageOrientation: flip ? "flipY" : "from-image" };
  if (/svg/.test(blob.type) || /\.svg($|\?)/.test(address)) { const image = new Image(); image.src = URL.createObjectURL(blob); await image.decode(); const canvas = new OffscreenCanvas(image.naturalWidth || 512, image.naturalHeight || 512); canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height); URL.revokeObjectURL(image.src); return createImageBitmap(canvas, options); }
  let bitmap = await createImageBitmap(blob, options);
  const most = Math.min(MOST[desk.quality] ?? 4096, desk.limits.maxTextureDimension2D || 8192), long = Math.max(bitmap.width, bitmap.height);
  if (long > most) { const small = await createImageBitmap(bitmap, { resizeWidth: Math.round((bitmap.width * most) / long), resizeHeight: Math.round((bitmap.height * most) / long), resizeQuality: "high", premultiplyAlpha: "none" }); bitmap.close(); bitmap = small; }
  return bitmap;
}

export async function runTexture(path, params = {}) {
  const [file, query = ""] = path.split("?"), [script, name = "texture"] = file.split("#"), its = moduleOf(script), module = its.module ?? await its.ready, given = { ...params };
  for (const [key, value] of new URLSearchParams(query)) given[key] = value !== "" && !Number.isNaN(Number(value)) ? Number(value) : value === "true" ? true : value === "false" ? false : value;
  const make = module[name] ?? module.default;
  if (typeof make !== "function") throw new Error(script + " exports no " + name + "(ctx)");
  const random = rolls(path);
  let first = null;
  const ctx = { params: given, random, quality: desk.quality, device: deviceNow(), param: (key, value) => given[key] ?? value, canvas(wide, high) { const pen = new OffscreenCanvas(wide, high ?? wide).getContext("2d"); first ??= pen.canvas; return pen; } };
  const made = await make(ctx), canvas = made?.canvas ?? made ?? first;
  if (!canvas?.width) throw new Error(script + ": texture(ctx) gave back no canvas");
  return { source: canvas, meta: module.meta ?? {} };
}

export const deviceNow = () => ({ class: desk.page?.device?.class ?? "desktop", coarse: desk.page?.device?.coarse ?? false, maxTextures: 16, quality: desk.quality, hold: desk.quality === "low" ? 0.35 : desk.quality === "medium" ? 0.7 : 1 });

async function bring(picture) {
  const { name, facts } = picture;
  if (/\.(mp4|webm|m3u8)($|\?)/.test(name)) return film(picture);
  if (/\.m?js($|[?#])/.test(name)) { const { source, meta } = await runTexture(name, facts.params); picture.meta = meta; picture.source = facts.flip === false ? source : await createImageBitmap(source, { imageOrientation: "flipY", premultiplyAlpha: "none" }); }
  else picture.source = await bitmapOf(name, { flip: facts.flip !== false });
  picture.wide = picture.source.width; picture.high = picture.source.height;
  waiting.push(picture);
}
function film(picture) {
  const video = document.createElement("video");
  Object.assign(video, { crossOrigin: "anonymous", muted: true, loop: true, playsInline: true, autoplay: true, src: media(picture.name) ?? picture.name });
  picture.video = video;
  video.addEventListener("loadeddata", () => { picture.wide = video.videoWidth; picture.high = video.videoHeight; const texture = new Texture({ wide: video.videoWidth, high: video.videoHeight, format: picture.facts.srgb === false ? "rgba8unorm" : "rgba8unorm-srgb" }); texture.paint(video); playing.add(picture); picture.land(texture); });
  video.addEventListener("error", () => { const error = new Error("the film '" + picture.name + "' does not play"); picture.error = error; picture.fail(error); tell(error, picture.name); });
  video.play().catch(() => addEventListener("pointerdown", () => video.play(), { once: true }));
}

export function pictureOf(name, facts = {}) {
  const key = name + "|" + (facts.srgb === false ? "plain" : "colour") + "|" + (facts.flip === false ? "" : "flip") + "|" + (facts.mips === false ? "flat" : "") + "|" + (facts.params ? JSON.stringify(facts.params) : "");
  let its = held.get(key);
  if (!its) { held.set(key, (its = new Picture(key, name, facts))); bring(its).catch((error) => { its.error = error; its.fail(error); tell(error, facts.where ?? name); }); }
  its.users++; its.end = 0;
  return its;
}

export function settlePictures(budget) {
  let texels = 0;
  while (waiting.length && texels < TEXELS && budget.has()) {
    const picture = waiting.shift(), { source, facts } = picture, wide = source.width, high = source.height;
    try {
      const texture = new Texture({ wide, high, mips: facts.mips === false ? 1 : mipsOf(wide, high), format: facts.srgb === false ? "rgba8unorm" : "rgba8unorm-srgb" });
      texture.paint(source); source.close?.(); picture.source = null; shrinking.push([picture, texture]);
    } catch (error) { picture.error = error; picture.fail(error); tell(error, picture.name); }
    texels += wide * high;
  }
  if (desk.frame % 300 === 0) for (const [key, picture] of held) if (picture.end && picture.end < desk.frame) { held.delete(key); playing.delete(picture); picture.video?.pause(); picture.texture?.drop(); }
  for (const picture of playing) if (picture.users > 0 && picture.video.readyState >= 2 && !picture.video.paused) picture.texture.paint(picture.video);
}
const shrinking = [];
export function shrinkPictures() { for (let i = shrinking.length - 1; i >= 0; i--) { const [picture, texture] = shrinking[i]; if (texture.mips > 1 && !texture.shrink(picture.facts.srgb !== false)) continue; shrinking.splice(i, 1); picture.land(texture); } }
export const owedPictures = () => waiting.length + shrinking.length + loading;

export async function pictureLayers(names, { size = 1024, srgb = true, flip = true } = {}) {
  const side = Math.min(size, desk.quality === "low" ? 512 : size), texture = new Texture({ wide: side, high: side, layers: Math.max(2, names.length), mips: mipsOf(side, side), format: srgb ? "rgba8unorm-srgb" : "rgba8unorm" });
  loading++;
  try { await Promise.all(names.map(async (name, layer) => {
    if (!name) return;
    const from = /\.m?js($|[?#])/.test(name) ? (await runTexture(name)).source : await bitmapOf(name, { flip: false });
    const fit = await createImageBitmap(from, { resizeWidth: side, resizeHeight: side, resizeQuality: "high", premultiplyAlpha: "none", imageOrientation: flip ? "flipY" : "from-image" });
    texture.paint(fit, layer); fit.close();
  })); } finally { loading--; }
  await new Promise((done) => shrinking.push([{ facts: { srgb }, land: done }, texture]));
  return texture;
}
