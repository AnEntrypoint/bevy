import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Texture, mipsOf } from "./gpu.mjs";
import { Kind, Look, looked, readColour } from "./materials.mjs";
import { Things, SHADES } from "./things.mjs";
import { Mesh } from "./meshes.mjs";
import { Painted } from "./painted.mjs";
import { lamps } from "./light.mjs";
import { noteGrain } from "./grain.mjs";
import { main, Matrix4 } from "./view.mjs";
import { maker, where } from "./rows.mjs";
import { moduleOf, pictureOf, deviceNow, rolls } from "./pictures.mjs";

const { TSL } = THREE, { uv, texture, wgslFn, positionLocal, mix, vec3 } = TSL;
const TRAIL = { interval: 0.05, life: 0.3, count: 6 }, MOST_TRAIL = 32, SIDE_MOST = 4096;
const BLENDS = { alpha: "normal", normal: "normal", add: "additive", additive: "additive", multiply: "multiply", subtract: "subtractive", screen: "screen" };
const PLATES = /(^|\/)(backdrop|strip|floor)-/;

export const PLACE = "fn sprite_at(p: vec3<f32>) -> vec3<f32> { let m = world_of(thing_at); let lay = looks[look_at + 5u]; let how = looks[look_at + 7u]; let big = scale_of(thing_at); let off = (p.xy + 0.5 - lay.zw) * lay.xy * big.xy; var right = m[0].xyz / max(big.x, 1e-6); var up = m[1].xyz / max(big.y, 1e-6); let mode = u32(how.x); if (mode == 1u) { let flat_ = vec3f(camera.world[0].x, 0.0, camera.world[0].z); right = flat_ / max(length(flat_), 1e-5); up = vec3f(0.0, 1.0, 0.0); } else if (mode == 2u) { right = camera.world[0].xyz; up = camera.world[1].xyz; } else if (mode == 3u) { right = vec3f(1.0, 0.0, 0.0); up = vec3f(0.0, 1.0, 0.0); } else if (mode == 4u) { right = vec3f(1.0, 0.0, 0.0); up = vec3f(0.0, 0.0, -1.0); } else if (mode == 5u) { up = -m[2].xyz / max(big.z, 1e-6); } let off_ = select(off, (p.xy + 0.5 - lay.zw) * lay.xy * vec2f(big.x, big.z), mode >= 4u); return (unworld_of(thing_at) * vec4f(m[3].xyz + right * off_.x + up * off_.y, 1.0)).xyz; }";
const LIT = "fn sprite_lit(albedo: vec3<f32>, normal: vec3<f32>, position: vec3<f32>, receives: f32) -> vec3<f32> { let dx = dpdx(position); let dy = dpdy(position); let tall = dot(albedo, vec3f(0.3, 0.59, 0.11)); let hx = dpdx(tall); let hy = dpdy(tall); let how = looks[look_at + 7u]; let to_eye = select(normalize(camera.eye.xyz - position), -camera.ahead.xyz, camera.flags.w > 0.0); var n = normalize(normal); if (how.x == 1.0) { n = normalize(vec3f(to_eye.x, 0.0, to_eye.z) + vec3f(0.0, 1e-4, 0.0)); } else if (how.x >= 2.0) { n = to_eye; } if (dot(n, to_eye) < 0.0) { n = -n; } let bump = looks[look_at + 1u].z; if (bump > 0.0) { let a = cross(dy, n); let b = cross(n, dx); let d = dot(dx, a); n = normalize(abs(d) * n - 0.05 * bump * sign(d) * (hx * a + hy * b)); } var sum = irradiance(n) + scene.sun.rgb * max(dot(n, scene.sun_to.xyz) * 0.6 + 0.4, 0.0) * select(1.0, sun_shade(position, n), receives > 0.0) * 0.3183; let mask = lamp_mask(position); for (var w = 0u; w < 4u; w++) { var bits = mask[w]; while (bits != 0u) { let k = firstTrailingBit(bits); bits &= bits - 1u; let lamp = lamp_of(w * 32u + k, position, n); if (lamp.is_lit) { sum += lamp.radiance * lamp.shadow * max(dot(n, lamp.direction) * 0.7 + 0.3, 0.0) * 0.3183; } } } return albedo * sum; }";
const placed = wgslFn(PLACE), lit = wgslFn(LIT), cellOf = wgslFn("fn sprite_uv(c: vec2<f32>) -> vec2<f32> { let r = looks[look_at + 6u]; return r.xy + c * r.zw; }"), wrapped = wgslFn("fn sprite_wrap(c: vec2<f32>) -> vec2<f32> { return fract(c); }");

let card = null;
export const spriteMesh = () => (card ??= new Mesh({ positions: new Float32Array([-0.5, -0.5, 0, 0.5, -0.5, 0, 0.5, 0.5, 0, -0.5, 0.5, 0]), normals: new Float32Array([0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1]), uvs: new Float32Array([0, 0, 1, 0, 1, 1, 0, 1]), indices: new Uint32Array([0, 1, 2, 0, 2, 3]) }));
const hitOf = wgslFn("fn sprite_hit(c: vec3<f32>) -> vec3<f32> { let how = looks[look_at + 7u]; return mix(c, vec3f(floor(how.y / 65536.0), floor(how.y / 256.0) % 256.0, how.y % 256.0) / 255.0, how.z); }");
const mixedBy = (blend, rgb, alpha) => (blend === "multiply" ? mix(vec3(1), rgb, alpha) : blend === "subtractive" || blend === "screen" ? rgb.mul(alpha) : rgb);
export const faceOf = ({ blend, isCut, isFlat }) => ({
  blend, isCut, kind: { shades: blend === "normal", write: isCut, test: !isFlat },
  finish(m, made) {
    const base = looked(0, 4), own = TSL.vec4(m.colorNode), alpha = own.a.mul(made.opacityNode ? m.opacityNode.mul(base.a) : m.opacityNode), rgb = hitOf(made.colorNode ? own.rgb.mul(base.rgb) : own.rgb);
    m.bendNode = placed(positionLocal); m.side = THREE.DoubleSide; m.colorNode = TSL.vec4(mixedBy(blend, rgb, alpha), 1); m.opacityNode = alpha;
    if (isCut) m.alphaTestNode = looked(1, 4).w; else { m.alphaTest = 0; m.alphaTestNode = null; if (blend === "normal") m.maskShadowNode = alpha.greaterThan(0.5); }
  },
});
const kinds = new Map();
export function sampler(isPixel, repeats) { const holder = new THREE.Texture(); holder.wrapS = holder.wrapT = repeats && !isPixel ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping; if (isPixel) holder.minFilter = holder.magFilter = THREE.NearestFilter; return holder; }
function sampled(isPixel, repeats, at) { let its = texture(sampler(isPixel, repeats), repeats && isPixel ? wrapped(at) : at); if (isPixel) its = its.level(0); its.slot = "texture"; return its; }
export function spriteKind({ blend, isCut, isLit, isPixel, repeats, isFlat }) {
  const key = [blend, isCut, isLit, isPixel, repeats, isFlat].join();
  let its = kinds.get(key);
  if (its) return its;
  const m = new Painted(), base = looked(0, 4), got = sampled(isPixel, repeats, cellOf(uv())), alpha = got.a.mul(base.a), hit = looked(2, 4), rgb = mix(got.rgb.mul(base.rgb), hit.rgb, hit.a);
  m.bendNode = placed(positionLocal); m.side = THREE.DoubleSide; m.unlit = !isLit; m.additive = blend === "additive"; m.transparent = !isCut;
  m.colorNode = mixedBy(blend, rgb, alpha);
  m.opacityNode = alpha; m.fog = blend !== "multiply" && !isFlat;
  if (isLit) m.lightingFn = (facts) => lit({ albedo: facts.albedo, normal: facts.normal, position: facts.position, receives: facts.receives });
  const glow = looked(7, 4).w;
  m.emissiveNode = blend === "multiply" ? null : rgb.mul(glow);
  if (isCut) { m.cuts = true; m.alphaTestNode = looked(1, 4).w; } else if (blend === "normal") { m.cuts = true; m.maskShadowNode = alpha.greaterThan(0.5); }
  kinds.set(key, (its = new Kind("sprite " + key, { material: m, phase: isCut ? "solid" : "glass", shades: isCut || blend === "normal", blend: isCut ? "" : blend, write: isCut, test: !isFlat, where: "a sprite" })));
  return its;
}

const sheets = new Map(), shrinking = [], queue = [];
const watched = (row, reads) => { const data = row.data; const state = new Proxy({}, { get(_, name) { if (typeof name !== "string") return undefined; const value = data.state?.[name]; reads.set(name, JSON.stringify(value)); return value; }, has: (_, name) => { reads.set(name, JSON.stringify(data.state?.[name])); return name in (data.state ?? {}); } }); return new Proxy({}, { get: (_, name) => (name === "state" ? state : name === "id" ? row.id : data[name]) }); };
export function paintSheet(module, path, row, name = "texture") {
  const [, query = ""] = path.split("?"), params = {}, reads = new Map(), make = module[name] ?? module.default;
  for (const [key, value] of new URLSearchParams(query)) params[key] = value !== "" && !Number.isNaN(Number(value)) ? Number(value) : value === "true" ? true : value === "false" ? false : value;
  if (typeof make !== "function") throw new Error(path + " exports no " + name + "(ctx)");
  let first = null, clips = null;
  const ctx = { params, random: rolls(path), quality: desk.quality, device: deviceNow(), param: (key, value) => params[key] ?? value, self: watched(row, reads), canvas(wide, high = wide) { const pen = new OffscreenCanvas(wide, high).getContext("2d"); first ??= pen.canvas; return pen; } };
  ctx.atlas = ({ frameSize, animations, fps = 8, draw }) => {
    const [w, h] = Array.isArray(frameSize) ? frameSize : [frameSize, frameSize], names = Object.keys(animations ?? { idle: 1 }), counts = names.map((one) => { const its = animations?.[one] ?? 1; return Math.max(1, typeof its === "number" ? its : its.frames ?? 1); }), wide = Math.max(...counts) * w, high = names.length * h;
    if (wide > SIDE_MOST || high > SIDE_MOST) throw new Error(path + ": an atlas of " + wide + " x " + high + " is too large");
    const pen = ctx.canvas(wide, high), canvas = pen.canvas;
    clips = { w, h, wide, high, byName: Object.fromEntries(names.map((one, row_) => [one, { row: row_, count: counts[row_], fps: animations?.[one]?.fps ?? fps, isLoop: animations?.[one]?.loop !== false }])) };
    names.forEach((animation, line) => { for (let frame = 0; frame < counts[line]; frame++) { pen.save(); pen.beginPath(); pen.rect(frame * w, line * h, w, h); pen.clip(); pen.translate(frame * w, line * h); draw(pen, { animation, frame, count: counts[line], width: w, height: h }); pen.restore(); } });
    return canvas;
  };
  const made = make(ctx), done = (got) => { const canvas = first ?? got?.canvas ?? got; if (!canvas?.width) throw new Error(path + ": texture(ctx) painted no canvas"); return { canvas, clips, reads, meta: module.meta ?? {} }; };
  return made?.then ? made.then(done) : done(made);
}
class SheetPicture {
  constructor(key, path) { Object.assign(this, { key, path, texture: null, wide: 0, high: 0, clips: null, reads: null, fns: new Set(), users: 0, end: 0, meta: null }); }
  land({ canvas, clips, reads, meta }) {
    const { width: wide, height: high } = canvas, isSame = this.texture && this.texture.wide === wide && this.texture.high === high;
    if (!isSame) { this.texture?.drop(); this.texture = new Texture({ wide, high, mips: clips ? 1 : mipsOf(wide, high), format: "rgba8unorm-srgb" }); }
    this.texture.paint(flipped(canvas));
    if (this.texture.mips > 1) shrinking.push(this.texture);
    this.wide = clips?.w ?? wide; this.high = clips?.h ?? high; this.clips = clips; this.reads = reads; this.meta = meta;
    for (const fn of [...this.fns]) fn(this);
  }
  onReady(fn) { this.fns.add(fn); if (this.texture) fn(this); return () => this.fns.delete(fn); }
  drop() { if (--this.users <= 0) this.end = desk.frame + 600; }
}
let turned = null;
function flipped(canvas) { turned ??= new OffscreenCanvas(1, 1); turned.width = canvas.width; turned.height = canvas.height; const pen = turned.getContext("2d"); pen.setTransform(1, 0, 0, -1, 0, canvas.height); pen.imageSmoothingEnabled = false; pen.drawImage(canvas, 0, 0); return turned; }
function sheetFor(path, row, said) {
  const own = path + "|" + row.num, had = sheets.get(own) ?? sheets.get(path);
  if (had) { had.users++; had.end = 0; return had; }
  const its = new SheetPicture(path, path);
  its.users = 1; sheets.set(path, its);
  queue.push({ its, path, row, said });
  return its;
}
const NOBODY = { num: "shared", id: null, data: {} };
export const scriptPicture = (path, said) => sheetFor(path, NOBODY, said);
function paintNext({ its, path, row, said }) {
  const [file] = path.split("?"), [script, name] = file.split("#"), held = moduleOf(script);
  const run = async () => {
    const made = await paintSheet(held.module ?? await held.ready, path, row, name);
    if (made.reads.size && its.key === path) {
      sheets.delete(path); its.key = path + "|" + row.num; sheets.set(its.key, its);
      for (const sprite of sprites) if (sprite.picture === its && sprite.shown.row !== row) sprite.repicture();
    }
    its.land(made);
  };
  run().catch((error) => tell(error, said));
}

const failed = (kind) => { for (const its of kind.programs.values()) if (its.fault || its.program?.lost) return true; return false; };
const sprites = new Set(), moving = new Set(), scripted = new Set();
let dressing = null, lampCount = -1, clock = 0;
const packed = (r, g, b) => [r, g, b].reduce((sum, c) => sum * 256 + Math.round(255 * Math.max(0, Math.min(1, c))), 0);
export function measureOf(meta, wide, high) {
  if (meta?.kind !== "sprite") return { size: null, anchor: [0.5, 0] };
  const isTop = meta.view === "topdown", box = meta.content_box, [x, y, w, h] = box?.[2] > 0 && box[3] > 0 ? box : [0, 0, 1, 1], tall = meta.world_height > 0 ? meta.world_height / h : 0;
  return { size: tall ? [(tall * wide) / high, tall] : null, anchor: meta.anchor_uv ? [meta.anchor_uv[0], 1 - meta.anchor_uv[1]] : isTop ? [x + w / 2, 1 - y - h / 2] : [x + w / 2, 1 - y - h] };
}
const metaOf = (name) => { const its = desk.world?.asset?.(name); return its?.sprite2d?.meta ?? its?.metadata?.["2d"] ?? null; };
const isRider = (row) => { for (let up = row.parent; up; up = up.parent) if (up.kind === "camera") return true; return row.data?.feetPosition?.attach === "camera"; };
const shift = new Matrix4();
export const frameRect = (clips, clip, frame) => [(frame * clips.w) / clips.wide, 1 - ((clip.row + 1) * clips.h) / clips.high, clips.w / clips.wide, clips.h / clips.high];
export class Sprite {
  constructor(shown, spec) { Object.assign(this, { shown, spec, things: new Things(1), look: null, kind: null, picture: null, off: null, dress_: null, clip: null, clipName: "", began: 0, frame: -1, rect: [0, 0, 1, 1], size: [1, 1], anchor: [0.5, 0], trail: null, seen: -1, drawn: null, isOver: false }); this.things.block(0, 0, 1); this.things.tint(0, 1, 1, 1, 1); sprites.add(this); this.repicture(); }
  repicture() {
    const { spec, shown } = this, { row } = shown, name = spec.texture, said = where(row, "sprite");
    this.off?.(); this.picture?.drop(); this.off = null; this.picture = null; this.name = name;
    if (!name) { tell(new Error("a sprite needs a texture"), said); return; }
    this.isScript = /\.m?js($|[?#])/.test(name);
    this.picture = this.isScript ? sheetFor(name, row, said) : pictureOf(name, { srgb: true, where: said });
    this.off = this.picture.onReady(() => { if (!this.isOver) this.build(); });
  }
  build() {
    const { spec, shown, picture, isScript, name } = this, { row } = shown, meta = metaOf(name), mode = desk.world.modeOf?.(row.place) ?? "3d", isFlat = mode === "2d-side" || mode === "2d-top", wide = picture.wide || picture.texture.wide, high = picture.high || picture.texture.high;
    const isPixel = (spec.filter ?? (isScript || meta?.style === "pixel" || /(^|\/)pixel-|[?&]animated=/.test(name) ? "pixel" : "linear")) === "pixel", isCut = (spec.cutout ?? (isScript || /(^|\/)pixel-|[?&]animated=/.test(name))) && !isFlat && !(spec.opacity < 1) && (spec.blend ?? "alpha") === "alpha", blend = BLENDS[spec.blend ?? "alpha"];
    if (!blend) { tell(new Error("a sprite's blend is alpha, add, multiply, subtract or screen, not '" + spec.blend + "'"), where(row, "sprite.blend")); return; }
    if (spec.uvRect && (spec.uvRect.width === 0 || spec.uvRect.height === 0)) tell(new Error("a sprite's uvRect has a width and a height that are not zero"), where(row, "sprite.uvRect"));
    const rect = spec.uvRect && spec.uvRect.width !== 0 && spec.uvRect.height !== 0 ? spec.uvRect : null, { x = 0, y = 0, width = 1, height = 1 } = rect ?? {}, said = measureOf(meta, wide, high), tall = said.size && !spec.pixelsPerUnit ? said.size : [wide / (spec.pixelsPerUnit ?? 64), high / (spec.pixelsPerUnit ?? 64)];
    this.size = spec.size ? [spec.size[0], spec.size[1]] : rect ? [tall[0] * Math.min(1, Math.abs(width)), tall[1] * Math.min(1, Math.abs(height))] : tall;
    noteGrain(row.place, this, isPixel ? (high * Math.abs(height)) / this.size[1] : 0);
    this.anchor = spec.anchor ?? said.anchor;
    this.uv = [spec.flipX ? x + width : x, spec.flipY ? y + height : y, spec.flipX ? -width : width, spec.flipY ? -height : height];
    const repeats = spec.repeatX === true || Math.min(x, x + width, y, y + height) < -1e-6 || Math.max(x, x + width, y, y + height) > 1 + 1e-6, isLit = blend === "normal" && (spec.lit ?? (isFlat && !spec.parallax && !PLATES.test(name) && lamps.size > 0));
    this.isAuto = spec.lit === undefined && isFlat;
    this.mode = isFlat ? (mode === "2d-top" ? (spec.upright ? 4 : 5) : spec.upright ? 3 : 0) : { none: 0, yaw: 1, full: 2 }[spec.billboard ?? "yaw"] ?? 1;
    this.isFlat = isFlat; this.isTop = mode === "2d-top";
    this.order = (spec.sortingLayer ?? 0) * 100 + (spec.sortingOrder ?? 0);
    const asked = { blend, isCut, isLit, isPixel, repeats, isFlat };
    this.asked = asked; this.isBand = spec.repeatX === true && isRider(row); this.isHeld = isFlat && /(^|\/)backdrop-/.test(name) && (spec.parallax?.[1] ?? 1) !== 1;
    if (spec.material?.script) this.dressUp(spec.material, asked);
    else {
      this.undress();
      const kind = spriteKind(asked);
      if (this.kind !== kind) { const old = this.look; this.kind = kind; this.look = new Look(kind); this.wear({ texture: picture.texture }); old?.drop(); } else this.wear({ texture: picture.texture });
    }
    this.clips = picture.clips; this.clipName = ""; this.frame = -1;
    this.pick();
    this.write();
    if (spec.trail) { const { tint } = spec.trail, one = tint ?? spec.tint ?? null; this.tints = (Array.isArray(tint) && tint.length === 2 && typeof tint[0] !== "number" ? tint : [one, one]).map((its) => readColour(its)); }
    if (spec.trail) this.trail ??= { ghosts: [], next: 0, since: 0, last: [Infinity, 0, 0] }; else this.untrail();
    this.rides = isRider(row);
    const isBusy = this.rides || this.clips || spec.trail || spec.parallax;
    if (isBusy) moving.add(this); else moving.delete(this);
    if (shown.isUp) { this.place(shown); this.dress(shown); }
  }
  wear(pictures) { this.look.wear(pictures); this.things.wear(spriteMesh(), this.look, { place: this.shown.place, order: this.order }); }
  dressUp(material, asked) {
    const { isPixel, repeats } = asked, sign = JSON.stringify([asked.blend, asked.isCut, isPixel, repeats, asked.isFlat, this.order]);
    if (!dressing) { tell(new Error("the part that reads materials is not there"), where(this.shown.row, "sprite.material")); return; }
    if (this.dress_ && this.script === material.script && this.sign === sign && !this.isBroken) this.dress_.change("params", null, { kind: "scripted", ...material });
    else {
      if (this.dress_) this.undress(); else this.look?.drop();
      this.script = material.script; this.sign = sign;
      const at = cellOf(uv()), node = sampled(isPixel, repeats, at);
      this.dress_ = dressing.dressOf({ kind: "scripted", ...material }, { row: this.shown.row, where: where(this.shown.row, "sprite.material"), sprite: "sprite " + sign, face: faceOf(asked), spriteNodes: { texture: node, uv: at } });
      this.dress_.wear(this.things, spriteMesh(), { place: this.shown.place, order: this.order });
      scripted.add(this); this.look = null; this.kind = null;
    }
  }
  undress() { if (!this.dress_) return; if (this.isBroken) this.look?.drop(); this.dress_.drop(); this.dress_ = null; this.isBroken = false; scripted.delete(this); this.look = null; this.kind = null; }
  follow() {
    const { dress_ } = this, { look } = dress_;
    if (this.isBroken) return;
    if (dress_.hasFailed || (desk.frame % 8 === 0 && dress_.kind && failed(dress_.kind))) { this.plain(); return; }
    if (!look) return;
    if (dress_.view?.texture !== this.picture.texture) { dress_.view = { texture: this.picture.texture, onReady(fn) { fn(this); return () => {}; }, drop() {} }; dress_.resolve(); if (dress_.look === this.look) this.write(); }
    if (dress_.look === this.look) return;
    this.look = dress_.look;
    this.write();
  }
  plain() { this.isBroken = true; this.dress_.unwear(this.things); this.kind = spriteKind(this.asked); this.look = new Look(this.kind); this.wear({ texture: this.picture.texture }); this.write(); }
  write() {
    const { look, spec, size, anchor, mode } = this;
    if (!look) return;
    const [r, g, b, a] = readColour(spec.tint ?? null);
    look.write(0, [r, g, b, a * (spec.opacity ?? 1)]);
    if (this.dress_ && !this.isBroken) look.put(7, spec.alphaCutoff ?? 0.5); else look.write(1, [1, 0, spec.normalStrength ?? 1, spec.alphaCutoff ?? 0.5]);
    look.write(5, [size[0], size[1], anchor[0], anchor[1]]); look.write(7, [mode, 0, 0, spec.emissive ?? 0]);
    this.cut();
  }
  flash(r, g, b, share) { if (!this.look) return; if (this.dress_ && !this.isBroken) { this.look.put(29, packed(r, g, b)); this.look.put(30, share); } else this.look.write(2, [r, g, b, share]); }
  cut() { const [x, y, w, h] = this.rect, [u, v, a, b] = this.uv; this.look?.write(6, [x + u * w, y + v * h, a * w, b * h]); }
  pick() {
    const { clips } = this;
    if (!clips) { this.rect = [0, 0, 1, 1]; return; }
    const { anim } = this.shown.data; let name = null, most = -Infinity, speed = 1, isLoop = null;
    for (const key in anim ?? {}) { const its = anim[key]; if (!its) continue; const clip = typeof its === "string" ? its : its.clip, weight = its.weight ?? 1; if (clips.byName[clip] && weight > 0 && weight >= most) { name = clip; most = weight; speed = its.speed ?? 1; isLoop = its.loop ?? null; } }
    name ??= clips.byName.idle ? "idle" : Object.keys(clips.byName)[0];
    this.speed = speed; this.isLoop = isLoop;
    if (name === this.clipName) return;
    this.clipName = name; this.clip = clips.byName[name]; this.began = clock; this.frame = -1; this.step();
  }
  step() {
    const { clip, clips, spec, shown } = this;
    if (!clip) return;
    const count = Math.floor((clock - this.began) * clip.fps * this.speed), frame = this.isLoop ?? clip.isLoop ? ((count % clip.count) + clip.count) % clip.count : Math.max(0, Math.min(clip.count - 1, count));
    if (frame === this.frame) return;
    this.frame = frame; this.rect = frameRect(clips, clip, frame); this.cut();
    const name = spec.events?.[this.clipName]?.[frame];
    if (name) desk.world.clipEvent?.(shown.row, { name, animation: this.clipName, frame });
  }
  drift(shown) {
    const { spec, look, size } = this, { parallax } = spec, m = shift.copy(shown.matrix), e = m.elements, up = this.isTop ? 14 : 13, isRiding = this.rides, [cx, cz] = [main.eye[0], main.eye[this.isTop ? 2 : 1]], fx = parallax?.[0] ?? 1, fy = parallax?.[1] ?? 1, home = e[12];
    if (isRiding) { e[12] += cx; e[up] += cz; } else { e[12] += (1 - fx) * cx; e[up] += (1 - fy) * cz; }
    if (this.isHeld) { const way = this.isTop ? -1 : 1, tall = size[1] * ((this.isTop ? Math.hypot(e[8], e[9], e[10]) : Math.hypot(e[4], e[5], e[6])) || 1), half = 1 / main.projection.elements[5], low = way * cz - half, top = way * cz + half - tall, foot = way * e[up] - this.anchor[1] * tall; e[up] = way * (Math.max(Math.min(low, top), Math.min(Math.max(low, top), foot)) + this.anchor[1] * tall); }
    if (this.isBand) {
      const wide = (main.isFlat ? 2 / main.projection.elements[0] : (2 / main.projection.elements[0]) * Math.max(1, Math.abs(main.eye[2] - e[14]))) + 2, big = Math.hypot(e[0], e[1], e[2]) || 1, tile = size[0] * big, start = home + (1 - fx) * cx - this.anchor[0] * tile;
      e[12] = cx;
      const u = (cx - wide / 2 - start) / tile;
      look?.write(5, [wide / big, size[1], 0.5, this.anchor[1]]);
      look?.write(6, [this.rect[0] + (u - Math.floor(u)) + this.uv[0], this.rect[1] + this.uv[1] * this.rect[3], (wide / tile) * this.uv[2], this.uv[3] * this.rect[3]]);
      this.reach = wide;
    }
    return m;
  }
  place(shown) {
    if (!this.picture?.texture) return;
    const { spec, things, size, anchor } = this, m = spec.parallax || this.rides ? this.drift(shown) : shown.matrix, e = m.elements, big = m.getMaxScaleOnAxis(), far = Math.max(this.reach ?? 0, Math.hypot(size[0] * Math.max(anchor[0], 1 - anchor[0]), size[1] * Math.max(anchor[1], 1 - anchor[1])) * big);
    things.matrix(0, e);
    const lean = spec.ySort ? (this.isTop ? e[14] : -e[13]) * 0.01 : 0, a = main.ahead;
    things.ball(0, e[12] - a[0] * lean, e[13] - a[1] * lean, e[14] - a[2] * lean, far + Math.abs(lean));
    this.drawn = e;
  }
  dress(shown) { shown.dressThings(this.things); this.things.flag(SHADES, shown.data.castShadow === true); }
  change(key, rest) {
    if (key === "anim") { this.pick(); return true; }
    if (key === "state") { const { reads } = this.picture ?? {}; if (reads?.size && !this.isAsked) for (const [name, had] of reads) if (JSON.stringify(this.shown.data.state?.[name]) !== had) { this.isAsked = true; queue.push({ its: this.picture, path: this.name, row: this.shown.row, said: where(this.shown.row, "sprite") }); this.picture.fns.add(this.settled ??= () => { this.isAsked = false; }); break; } return true; }
    const spec = this.shown.data.sprite;
    if (!spec) return false;
    this.spec = spec;
    if (spec.texture !== this.name) { const { frame, clipName, began } = this; this.repicture(); if (this.clipName === clipName && this.clips) { this.began = began; this.frame = frame - 1; this.step(); } return true; }
    if (!this.picture?.texture) return true;
    if (rest === "tint" || rest === "opacity" || rest === "emissive") { const isThin = spec.opacity < 1; if (!(this.kind?.phase === "solid" && isThin)) { this.write(); return true; } }
    const { clipName, began } = this;
    this.build();
    if (this.clipName === clipName) { this.began = began; this.step(); }
    return true;
  }
  haunt(dt) {
    const { trail, spec, shown } = this, its = spec.trail, interval = its.interval ?? TRAIL.interval, life = its.life ?? TRAIL.life, count = Math.min(MOST_TRAIL, its.count ?? TRAIL.count), fade = its.fade ?? "alpha", [head, tail] = this.tints, e = this.drawn;
    if (!e || !this.look) return;
    trail.since += dt;
    const [x, y, z] = trail.last, isFar = Math.hypot(e[12] - x, e[13] - y, e[14] - z) > 0.01;
    if (trail.since >= interval && isFar && !shown.isHidden) {
      trail.since = 0; trail.last = [e[12], e[13], e[14]];
      const kind = spriteKind({ blend: BLENDS[its.blend ?? "alpha"] ?? "normal", isCut: false, isLit: false, isPixel: true, repeats: false, isFlat: this.isFlat }), k = trail.next++ % count;
      let ghost = trail.ghosts[k];
      if (!ghost) { ghost = trail.ghosts[k] = { things: new Things(1), look: new Look(kind), age: 0 }; ghost.things.block(0, 0, 1); ghost.things.tint(0, 1, 1, 1, 1); }
      if (ghost.look.kind !== kind) { ghost.look.drop(); ghost.look = new Look(kind); }
      ghost.look.wear({ texture: this.picture.texture }); ghost.things.wear(spriteMesh(), ghost.look, { place: shown.place, order: this.order - 0.5 });
      ghost.things.matrix(0, e); ghost.things.ball(0, e[12], e[13], e[14], Math.hypot(...this.size) * shown.matrix.getMaxScaleOnAxis());
      for (const word of [5, 6, 7]) for (let j = 0; j < 4; j++) ghost.look.put(4 * word + j, this.look.get(4 * word + j));
      shown.dressThings(ghost.things); ghost.things.flag(SHADES, false); ghost.age = 0;
    }
    for (const ghost of trail.ghosts) {
      if (!ghost || ghost.age > life) continue;
      ghost.age += dt;
      const t = Math.min(1, ghost.age / life), left = 1 - t;
      ghost.look.write(0, [head[0] + (tail[0] - head[0]) * t, head[1] + (tail[1] - head[1]) * t, head[2] + (tail[2] - head[2]) * t, (head[3] + (tail[3] - head[3]) * t) * (spec.opacity ?? 1) * (fade === "shrink" ? 1 : left) * (t >= 1 ? 0 : 0.7)]);
      if (fade !== "alpha") ghost.look.write(5, [this.size[0] * left, this.size[1] * left]);
      ghost.things.flag(2, t >= 1);
    }
  }
  untrail() { for (const ghost of this.trail?.ghosts ?? []) if (ghost) { ghost.things.drop(); ghost.look.drop(); } this.trail = null; }
  move(dt) {
    if (this.isOver || !this.picture?.texture) return;
    if (this.clip) this.step();
    if ((this.rides || this.spec.parallax) && this.seen !== main.version && this.shown.isUp) { this.seen = main.version; this.place(this.shown); }
    if (this.trail) this.haunt(dt);
  }
  box() { const [w, h] = this.size, [x, y] = this.anchor; return this.isTop ? { min: [-w * x, 0, -h * (1 - y)], max: [w * (1 - x), 0.05, h * y] } : { min: [-w * x, -h * y, -0.02], max: [w * (1 - x), h * (1 - y), 0.02] }; }
  drop() { this.isOver = true; noteGrain(this.shown.row.place, this, 0); sprites.delete(this); moving.delete(this); this.off?.(); if (this.settled) this.picture?.fns.delete(this.settled); this.picture?.drop(); this.untrail(); if (this.dress_) this.undress(); else this.look?.drop(); this.things.drop(); }
}

export async function install() {
  dressing = await import("./dress.mjs");
  maker("sprite", (shown, spec) => new Sprite(shown, spec), ["anim", "state"]);
  return {
    before(dt, alpha, budget) {
      clock += dt * (desk.world.lot?.(desk.place)?.pace ?? 1);
      while (queue.length && budget.has()) paintNext(queue.shift());
      if (lampCount !== lamps.size) { const news = (lampCount > 0) !== (lamps.size > 0); lampCount = lamps.size; if (news) for (const its of sprites) if (its.isAuto && its.picture?.texture) its.build(); }
      for (const its of scripted) its.follow();
      for (const its of moving) if (its.shown.place === desk.place) its.move(dt);
      if (desk.frame % 300 === 0) for (const [key, its] of sheets) if (its.end && its.end < desk.frame) { sheets.delete(key); its.texture?.drop(); }
    },
    compute() { for (let i = shrinking.length - 1; i >= 0; i--) if (!shrinking[i].id || shrinking[i].shrink(true)) shrinking.splice(i, 1); },
  };
}
