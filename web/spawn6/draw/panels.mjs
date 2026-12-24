import * as THREE from "./three.mjs";
import { desk, tell, dropId } from "./desk.mjs";
import { Buffer, Texture, makeProgram, makeGroup, bufferRow, viewRow, plain, mipsOf } from "./gpu.mjs";
import { COMMON } from "./words.mjs";
import { Kind, Look, looked } from "./materials.mjs";
import { Things, SHADES } from "./things.mjs";
import { Mesh } from "./meshes.mjs";
import { Painted } from "./painted.mjs";
import { main, Matrix4, Vector3, Quaternion } from "./view.mjs";
import { maker, makers, where } from "./rows.mjs";

const { TSL } = THREE, { uv, texture } = TSL;
const shrinking = [];
export function canvasTexture(canvas, old = null) {
  const { width: wide, height: high } = canvas;
  let its = old;
  if (!its || its.wide !== wide || its.high !== high) { old?.drop(); its = new Texture({ wide, high, mips: mipsOf(wide, high), format: "rgba8unorm-srgb" }); }
  its.paint(canvas);
  if (!shrinking.includes(its)) shrinking.push(its);
  return its;
}
const shrinkOwed = () => { for (let i = shrinking.length - 1; i >= 0; i--) if (!shrinking[i].id || shrinking[i].shrink(true)) shrinking.splice(i, 1); };

let card = null;
export const cardMesh = () => (card ??= new Mesh({ positions: new Float32Array([-0.5, -0.5, 0, 0.5, -0.5, 0, 0.5, 0.5, 0, -0.5, 0.5, 0, 0.5, -0.5, 0, -0.5, -0.5, 0, -0.5, 0.5, 0, 0.5, 0.5, 0]), normals: new Float32Array([0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1]), uvs: new Float32Array([0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0]), indices: new Uint32Array([0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]) }));
let sheetKind = null;
function kindOf() {
  if (sheetKind) return sheetKind;
  const m = new Painted(), holder = new THREE.Texture();
  holder.wrapS = holder.wrapT = THREE.ClampToEdgeWrapping;
  const got = texture(holder, uv()), base = looked(0, 4);
  got.slot = "texture"; m.unlit = true; m.transparent = true; m.colorNode = got.rgb.mul(base.rgb); m.opacityNode = got.a.mul(base.a);
  return (sheetKind = new Kind("panel", { material: m, phase: "glass", shades: false, blend: "normal", write: false, where: "a panel" }));
}

const right = new Vector3(), up = new Vector3(), at = new Vector3(), turn = new Quaternion(), size = new Vector3(), UP = new Vector3(0, 1, 0), TILT = new Quaternion();
const FACES = { front: [2, -1, Math.PI, 0], back: [2, 1, 0, 0], left: [0, -1, -Math.PI / 2, 0], right: [0, 1, Math.PI / 2, 0], top: [1, 1, 0, -Math.PI / 2], bottom: [1, -1, 0, Math.PI / 2] };
export class Sheet {
  constructor(shown, order = 0) { this.shown = shown; this.order = order; this.things = new Things(1); this.things.block(0, 0, 1); this.look = new Look(kindOf()); this.matrix = new Matrix4(); this.wide = 1; this.high = 1; this.facing = "none"; this.face = null; this.spot = null; this.offset = 0.01; this.texture = null; this.seen = -1; }
  wear(canvas) { this.texture = canvasTexture(canvas, this.texture); this.look.wear({ texture: this.texture }); this.things.wear(cardMesh(), this.look, { place: this.shown.place, order: this.order }); }
  lay() {
    const { shown, things, wide, high } = this;
    shown.matrix.decompose(at, turn, size);
    const box = this.face || this.facing !== "none" ? shown.box() : null;
    if (box) {
      const { min, max } = box, spots = [0, 1, 2].map((k) => (min[k] + max[k]) / 2);
      if (this.face) {
        const [axis, side, yaw, pitch] = FACES[this.face], u = this.spot ? this.spot[0] - 0.5 : 0, v = this.spot ? 0.5 - this.spot[1] : 0, across = axis === 0 ? 2 : 0, upward = axis === 1 ? 2 : 1;
        spots[axis] = (side > 0 ? max : min)[axis] + (side * this.offset) / (size.getComponent(axis) || 1);
        spots[across] += u * (max[across] - min[across]) * (axis === 1 || (axis === 2) === (side > 0) ? 1 : -1); spots[upward] += v * (max[upward] - min[upward]) * (axis === 1 ? -side : 1);
        turn.multiply(TILT.setFromAxisAngle(UP, yaw)).multiply(TILT.setFromAxisAngle(right.set(1, 0, 0), pitch));
      }
      at.set(...spots).applyMatrix4(shown.matrix);
    } else if (this.face) turn.multiply(TILT.setFromAxisAngle(UP, FACES[this.face][2])).multiply(TILT.setFromAxisAngle(right.set(1, 0, 0), FACES[this.face][3]));
    if (this.facing === "screen" || this.facing === "full") turn.setFromRotationMatrix(main.world);
    else if (this.facing === "player" || this.facing === "yaw") turn.setFromAxisAngle(UP, main.isFlat ? Math.atan2(-main.ahead[0], -main.ahead[2]) : Math.atan2(main.eye[0] - at.x, main.eye[2] - at.z));
    this.matrix.compose(at, turn, size.set(wide, high, 1));
    things.matrix(0, this.matrix.elements); things.ball(0, at.x, at.y, at.z, Math.hypot(wide, high) / 2);
  }
  turnTo() { if (this.facing !== "none" && this.texture && this.seen !== main.version && !this.shown.isHidden) { this.seen = main.version; this.lay(); } }
  dress(shown) { shown.dressThings(this.things); this.things.flag(SHADES, false); }
  hit(o) {
    const m = this.matrix.elements, nx = m[8], ny = m[9], nz = m[10], d = o[3] * nx + o[4] * ny + o[5] * nz;
    if (Math.abs(d) < 1e-9) return null;
    const far = ((m[12] - o[0]) * nx + (m[13] - o[1]) * ny + (m[14] - o[2]) * nz) / d;
    if (far <= 0) return null;
    const x = o[0] + o[3] * far - m[12], y = o[1] + o[4] * far - m[13], z = o[2] + o[5] * far - m[14], u = (x * m[0] + y * m[1] + z * m[2]) / (this.wide * this.wide), v = (x * m[4] + y * m[5] + z * m[6]) / (this.high * this.high);
    if (Math.abs(u) > 0.5 || Math.abs(v) > 0.5) return null;
    return { row: this.shown.row, distance: far, u: d < 0 ? u + 0.5 : 0.5 - u, v: 0.5 - v };
  }
  drop() { this.things.drop(); this.look.drop(); this.texture?.drop(); this.texture = null; }
}

const panels = new Set(), turning = new Set();
const tagOf = (text) => /<[a-z][^>]*>/i.exec(text)?.[0] ?? "", wordOf = (tag, name) => new RegExp("\\s" + name + "=[\"']([^\"']*)[\"']", "i").exec(tag)?.[1] ?? null;
const metresOf = (word) => { const its = /^\s*(-?[\d.]+)\s*(mm|cm|m|px)?\s*$/.exec(word ?? ""); return its ? Number(its[1]) * { mm: 0.001, cm: 0.01, px: 0.001, m: 1 }[its[2] ?? "m"] : null; };
class Panel {
  constructor(shown, text) { this.shown = shown; this.sheet = new Sheet(shown); this.serial = -1; this.read(text); panels.add(this); this.fresh(); }
  read(text) {
    const tag = tagOf(String(text)), { sheet } = this, face = wordOf(tag, "face"), facing = wordOf(tag, "facing"), spot = wordOf(tag, "at");
    if (face && !FACES[face]) tell(new Error("a panel's face is " + Object.keys(FACES).join(", ") + ", not '" + face + "'"), where(this.shown.row, "ui"));
    if (facing && facing !== "player" && facing !== "screen" && facing !== "none") tell(new Error("a panel's facing is player or screen, not '" + facing + "'"), where(this.shown.row, "ui"));
    sheet.facing = facing ?? "none"; sheet.face = sheet.facing === "none" ? (FACES[face] ? face : "front") : null; sheet.spot = spot ? spot.trim().split(/[\s,]+/).map(Number) : null; sheet.offset = metresOf(wordOf(tag, "offset")) ?? 0.01;
    if (sheet.facing === "none") turning.delete(sheet); else turning.add(sheet);
  }
  fresh() {
    const said = desk.page?.panels?.of(this.shown.row.num), { sheet } = this;
    if (!said || said.serial === this.serial || !said.width) return;
    this.serial = said.serial; sheet.wide = said.metres; sheet.high = (said.metres * said.height) / said.width; sheet.wear(said.canvas);
    if (this.shown.isUp) { sheet.lay(); sheet.dress(this.shown); }
  }
  place() { if (this.sheet.texture) this.sheet.lay(); }
  dress(shown) { this.sheet.dress(shown); }
  change(key) { if (key !== "ui") { this.place(); return true; } const text = this.shown.data.ui; if (typeof text !== "string" || !text) return false; this.read(text); this.place(); return true; }
  drop() { panels.delete(this); turning.delete(this.sheet); this.sheet.drop(); }
}

const FAMILIES = { serif: "Georgia, 'Times New Roman', serif", "sans-serif": "system-ui, 'Segoe UI', Roboto, sans-serif", display: "Impact, 'Arial Black', system-ui, sans-serif" };
class Vector {
  constructor(shown, text) { this.shown = shown; this.turn = 0; this.sheet = null; this.read(text); }
  read(text) {
    const { shown } = this, tag = /<svg[^>]*>/i.exec(text)?.[0], said = ++this.turn;
    if (!tag) throw new Error("vector needs an <svg>");
    const box = wordOf(tag, "viewBox")?.trim().split(/[\s,]+/).map(Number) ?? [0, 0, 100, 100], wide = metresOf(wordOf(tag, "width")), high = metresOf(wordOf(tag, "height")), ratio = box[2] / box[3], w = wide ?? (high ? high * ratio : 1), h = wide && high ? high : w / ratio, order = Number(wordOf(tag, "sortingLayer") ?? 0) * 100 + Number(wordOf(tag, "sortingOrder") ?? 0), billboard = wordOf(tag, "billboard") ?? "none";
    if (!(w > 0) || !(h > 0)) throw new Error("this <svg> has no size");
    const most = desk.quality === "low" ? 512 : 1536, scale = Math.min(most, Math.max(256, 220 * Math.max(w, h))) / Math.max(w, h), pw = Math.max(1, Math.round(w * scale)), ph = Math.max(1, Math.round(h * scale));
    const inner = text.slice(text.indexOf(tag) + tag.length), words = tag.replace(/\s(?:width|height|billboard|sortingLayer|sortingOrder|xmlns)=["'][^"']*["']/gi, "").replace(/<svg/i, '<svg xmlns="http://www.w3.org/2000/svg" width="' + pw + '" height="' + ph + '" preserveAspectRatio="none"') + inner.replace(/font-family=(["'])(serif|sans-serif|display)\1/g, (_, mark, name) => 'font-family="' + FAMILIES[name] + '"');
    const image = new Image();
    image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(words);
    image.decode().then(() => {
      if (said !== this.turn) return;
      const canvas = new OffscreenCanvas(pw, ph);
      canvas.getContext("2d").drawImage(image, 0, 0, pw, ph);
      if (this.sheet?.order !== order) { if (this.sheet) { turning.delete(this.sheet); this.sheet.drop(); } this.sheet = new Sheet(shown, order); }
      const { sheet } = this;
      sheet.wide = w * shown.matrix.getMaxScaleOnAxis(); sheet.high = h * shown.matrix.getMaxScaleOnAxis(); this.bare = [w, h]; sheet.facing = billboard;
      if (billboard === "none") turning.delete(sheet); else turning.add(sheet);
      sheet.wear(canvas);
      if (shown.isUp) { sheet.lay(); sheet.dress(shown); }
    }, () => tell(new Error("this <svg> cannot be drawn"), where(shown.row, "vector")));
  }
  place(shown) { const { sheet } = this; if (!sheet) return; const by = shown.matrix.getMaxScaleOnAxis(); sheet.wide = this.bare[0] * by; sheet.high = this.bare[1] * by; sheet.lay(); }
  dress(shown) { this.sheet?.dress(shown); }
  change() { const text = this.shown.data.vector; if (typeof text !== "string") return false; try { this.read(text); } catch (error) { tell(error, where(this.shown.row, "vector")); } return true; }
  drop() { this.turn++; if (this.sheet) { turning.delete(this.sheet); this.sheet.drop(); } }
}

const BOX_WIDE = 0.7, BOX_HIGH = 1;
class BoxArt {
  constructor(shown, spec) {
    this.shown = shown; this.sheet = new Sheet(shown);
    const name = String(spec.game ?? "").split("/").at(-1).replace(/[-_]+/g, " "), canvas = new OffscreenCanvas(448, 640), pen = canvas.getContext("2d"), hue = [...name].reduce((sum, c) => (sum * 31 + c.charCodeAt(0)) % 360, 7), wash = pen.createLinearGradient(0, 0, 448, 640);
    wash.addColorStop(0, "hsl(" + hue + " 62% 46%)"); wash.addColorStop(1, "hsl(" + ((hue + 50) % 360) + " 70% 18%)");
    pen.fillStyle = "#0c0d11"; pen.fillRect(0, 0, 448, 640); pen.fillStyle = wash; pen.fillRect(14, 14, 420, 612); pen.fillStyle = "#fff"; pen.textAlign = "center"; pen.font = "800 52px system-ui, sans-serif";
    const lines = []; let line = "";
    for (const word of name.split(" ")) { const next = line ? line + " " + word : word; if (pen.measureText(next).width > 380 && line) { lines.push(line); line = word; } else line = next; }
    lines.push(line); lines.forEach((words, k) => pen.fillText(words, 224, 340 + (k - (lines.length - 1) / 2) * 62, 392));
    this.sheet.wear(canvas);
  }
  place(shown) { const by = shown.matrix.getMaxScaleOnAxis(), { sheet } = this; sheet.wide = BOX_WIDE * by; sheet.high = BOX_HIGH * by; shown.matrix.decompose(at, turn, size); at.addScaledVector(up.set(0, 1, 0).applyQuaternion(turn), sheet.high / 2); turn.multiply(TILT.setFromAxisAngle(UP, Math.PI)); sheet.matrix.compose(at, turn, size.set(sheet.wide, sheet.high, 1)); sheet.things.matrix(0, sheet.matrix.elements); sheet.things.ball(0, at.x, at.y, at.z, sheet.high); }
  dress(shown) { this.sheet.dress(shown); }
  change() { return false; }
  drop() { this.sheet.drop(); }
}

const GLYPH = 64, SIDE = 1024, GRAIN = 16;
const LETTERS = ["struct Letter { place: vec4f, box: vec4f, rect: vec4f, tint: vec4f }", "@group(1) @binding(10) var<storage, read> letters: array<Letter>;", "@group(1) @binding(11) var glyphs: texture_2d<f32>;", "struct Seen { @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat, either) tint: vec4f }",
  "@vertex fn vertex_(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Seen { let l = letters[n]; let c = vec2f(f32(i == 1u || i == 2u || i == 4u), f32(i == 2u || i == 4u || i == 5u)); let p = l.place.xyz + camera.world[0].xyz * mix(l.box.x, l.box.z, c.x) + camera.world[1].xyz * mix(l.box.y, l.box.w, c.y); var o: Seen; o.clip = camera.clip * vec4f(p, 1.0); o.uv = vec2f(mix(l.rect.x, l.rect.z, c.x), mix(l.rect.w, l.rect.y, c.y)); o.tint = l.tint; return o; }",
  "@fragment fn fragment_(s: Seen) -> @location(0) vec4f { let g = textureSample(glyphs, smooth_clamp, s.uv); let a = max(g.r, g.g) * s.tint.a; if (a < 0.004) { discard; } return vec4f(s.tint.rgb * g.r * s.tint.a, a); }"].join("\n");
export const lettersState = ["bind 1 10 1 read", "bind 1 11 2 texture f32 2d", "target rgba16float 15 add one one-minus-src-alpha add one one-minus-src-alpha", "depth depth32float 0 always 0 0 0", "shape triangle-list 0 ccw none", "vertex vertex_", "fragment fragment_"].join("\n");
export const lettersWords = COMMON + "\n" + LETTERS;
export class Writer {
  constructor() { this.raw = new Float32Array(64 * GRAIN); this.count = 0; this.known = new Map(); this.x = 0; this.y = 0; this.texture = null; this.pen = null; this.buffer = null; this.group = 0; this.sign = -1; }
  clear() { this.count = 0; }
  glyph(letter) {
    let its = this.known.get(letter);
    if (its) return its;
    if (!this.pen) { this.texture = new Texture({ wide: SIDE, high: SIDE }); this.pen = new OffscreenCanvas(GLYPH * 2, GLYPH + 24).getContext("2d", { willReadFrequently: false }); }
    const { pen } = this, { canvas } = pen;
    pen.font = "800 " + GLYPH + "px system-ui, sans-serif";
    const step = pen.measureText(letter).width, wide = Math.min(canvas.width, Math.ceil(step) + 16), high = canvas.height;
    if (this.x + wide > SIDE) { this.x = 0; this.y += high; }
    if (this.y + high > SIDE) { this.known.clear(); this.x = 0; this.y = 0; }
    pen.globalCompositeOperation = "source-over"; pen.fillStyle = "#000"; pen.fillRect(0, 0, canvas.width, high); pen.lineJoin = "round"; pen.lineWidth = 12; pen.strokeStyle = "#0f0"; pen.textBaseline = "alphabetic"; pen.strokeText(letter, 8, GLYPH); pen.fillStyle = "#ff0"; pen.fillText(letter, 8, GLYPH);
    this.texture.paint(canvas, 0, this.x, this.y, canvas.width > SIDE - this.x ? SIDE - this.x : canvas.width, high);
    its = { step: step / GLYPH, wide: wide / GLYPH, high: high / GLYPH, u0: this.x / SIDE, v0: this.y / SIDE, u1: (this.x + wide) / SIDE, v1: (this.y + high) / SIDE };
    this.x += wide; this.known.set(letter, its);
    return its;
  }
  write(text, x, y, z, high, r, g, b, a) {
    let long = 0;
    for (const letter of text) long += this.glyph(letter).step;
    let from = (-long * high) / 2;
    for (const letter of text) {
      const its = this.glyph(letter);
      if ((this.count + 1) * GRAIN > this.raw.length) { const more = new Float32Array(this.raw.length * 2); more.set(this.raw); this.raw = more; }
      const o = this.count++ * GRAIN, { raw } = this, left = from - (8 / GLYPH) * high, low = (-(its.high - 1) - 0) * high;
      raw[o] = x; raw[o + 1] = y; raw[o + 2] = z; raw[o + 3] = high; raw[o + 4] = left; raw[o + 5] = low; raw[o + 6] = left + its.wide * high; raw[o + 7] = low + its.high * high; raw[o + 8] = its.u0; raw[o + 9] = its.v0; raw[o + 10] = its.u1; raw[o + 11] = its.v1; raw[o + 12] = r; raw[o + 13] = g; raw[o + 14] = b; raw[o + 15] = a;
      from += its.step * high;
    }
  }
  item() {
    if (!this.count) return null;
    const program = makeProgram(lettersState, lettersWords, "letters in the world");
    this.buffer ??= new Buffer(this.raw.byteLength); this.buffer.room(this.raw.byteLength); this.buffer.write(0, this.raw.subarray(0, this.count * GRAIN));
    if (!program.ready) return null;
    const sign = this.buffer.gen + this.texture.gen;
    if (this.sign !== sign) { this.sign = sign; this.group = makeGroup(program, [bufferRow(10, this.buffer), viewRow(11, this.texture)], this.group || undefined); }
    return plain(program, this.group, 6, this.count);
  }
  drop() { this.buffer?.drop(); this.texture?.drop(); dropId("group", this.group); }
}

const pickRay = new Float64Array(6);
export function install() {
  maker("ui", (shown, text) => (typeof text === "string" && text ? new Panel(shown, text) : null), ["model", "primitive"]);
  if (!makers.has("vector")) maker("vector", (shown, text) => new Vector(shown, text));
  if (!makers.has("boxart")) maker("boxart", (shown, spec) => new BoxArt(shown, spec));
  desk.onPanel = (shown) => shown?.parts.get("ui")?.fresh();
  return {
    before() { for (const sheet of turning) sheet.turnTo(); },
    compute() { shrinkOwed(); },
    pick(x, y) {
      let best = null;
      main.ray(x / desk.cssWide, y / desk.cssHigh, pickRay);
      for (const { sheet, shown } of panels) { if (!sheet.texture || shown.isHidden || shown.place !== desk.place) continue; const got = sheet.hit(pickRay); if (got && (!best || got.distance < best.distance)) best = got; }
      return best;
    },
    end() { desk.onPanel = null; },
  };
}
