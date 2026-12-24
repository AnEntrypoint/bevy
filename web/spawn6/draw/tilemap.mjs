import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Texture } from "./gpu.mjs";
import { Mesh } from "./meshes.mjs";
import { Kind, Look } from "./materials.mjs";
import { Things, SHADES } from "./things.mjs";
import { Painted } from "./painted.mjs";
import { lamps } from "./light.mjs";
import { main } from "./view.mjs";
import { dressOf } from "./dress.mjs";
import { moduleOf, pictureOf } from "./pictures.mjs";
import { scriptPicture } from "./sprites.mjs";
import { noteGrain } from "./grain.mjs";
import { seen } from "./hung.mjs";

const { TSL } = THREE, { wgslFn, wgsl, positionWorld, float } = TSL;
const CHUNK = 32, FACTS = 9, LEAST = 128, MOST = 2048, BEHIND = 0.02;

const TILE = wgsl(`var<private> tile_done: bool; var<private> tile_id: f32; var<private> tile_uv: vec2f; var<private> tile_rect: vec4f; var<private> tile_foot: vec2f;
fn tile_fact(ids: texture_2d<f32>, k: i32) -> f32 { return textureLoad(ids, vec2i(k, i32(textureDimensions(ids).x)), 0).r; }
fn tile_read(p: vec3f, ids: texture_2d<f32>) {
  if (tile_done) { return; }
  tile_done = true;
  let wide = i32(textureDimensions(ids).x); let plane = vec2f(p.x, select(p.z, -p.y, tile_fact(ids, 3) > 0.0)) / tile_fact(ids, 0) + vec2f(tile_fact(ids, 1), tile_fact(ids, 2));
  tile_foot = fwidth(plane); let cell = floor(plane); let own = plane - cell;
  tile_id = textureLoad(ids, vec2i(cell) & vec2i(wide - 1), 0).r; tile_uv = vec2f(own.x, 1.0 - own.y);
  let columns = tile_fact(ids, 4); let rows = tile_fact(ids, 5); let frames = tile_fact(ids, 6); let n = max(tile_id - 1.0, 0.0); let turn = floor(camera.eye.w * tile_fact(ids, 7)); let row = floor(n / columns) + (turn - floor(turn / frames) * frames) * rows / frames;
  tile_rect = vec4f((n - floor(n / columns) * columns) / columns, 1.0 - (row + 1.0) / rows, 1.0 / columns, 1.0 / rows);
}
fn tile_tap(atlas: texture_2d<f32>, own: vec2f) -> vec4f { let texels = tile_rect.zw * vec2f(textureDimensions(atlas)); let inset = min(vec2f(0.5) / texels, vec2f(0.5)); let got = textureSampleLevel(atlas, sharp_clamp, tile_rect.xy + clamp(own, inset, 1.0 - inset) * tile_rect.zw, 0.0); return vec4f(got.rgb * got.a, got.a); }
fn tile_paint(p: vec3f, ids: texture_2d<f32>, atlas: texture_2d<f32>) -> vec4f {
  tile_read(p, ids);
  if (tile_id < 0.5) { return vec4f(0.0); }
  let texels = tile_foot * tile_rect.zw * vec2f(textureDimensions(atlas)); var sum = vec4f(0.0);
  if (max(texels.x, texels.y) > 1.2) { let o = tile_foot * 0.25; sum = 0.25 * (tile_tap(atlas, tile_uv + o) + tile_tap(atlas, tile_uv - o) + tile_tap(atlas, tile_uv + vec2f(o.x, -o.y)) + tile_tap(atlas, tile_uv + vec2f(-o.x, o.y))); } else { sum = tile_tap(atlas, tile_uv); }
  return vec4f(sum.rgb / max(sum.a, 1e-4), sum.a);
}
`);
const read = (name, type, words) => wgslFn("fn " + name + "(p: vec3<f32>, ids: texture_2d<f32>) -> " + type + " { tile_read(p, ids); return " + words + "; }", [TILE]);
const READ = { id: read("tile_id_", "f32", "tile_id"), uv: read("tile_uv_", "vec2<f32>", "tile_uv"), uvRect: read("tile_rect_", "vec4<f32>", "tile_rect"), at: read("tile_at_", "vec2<f32>", "tile_rect.xy + tile_uv * tile_rect.zw") };
const paintTile = wgslFn("fn tile_paint_(p: vec3<f32>, ids: texture_2d<f32>, atlas: texture_2d<f32>) -> vec4<f32> { return tile_paint(p, ids, atlas); }", [TILE]);
const LIT = wgslFn("fn tile_lit(albedo: vec3<f32>, position: vec3<f32>) -> vec3<f32> { let n = select(normalize(camera.eye.xyz - position), -camera.ahead.xyz, camera.flags.w > 0.0); var sum = irradiance(n) + scene.sun.rgb * max(dot(n, scene.sun_to.xyz) * 0.6 + 0.4, 0.0) * 0.3183; let mask = lamp_mask(position); for (var w = 0u; w < 4u; w++) { var bits = mask[w]; while (bits != 0u) { let k = firstTrailingBit(bits); bits &= bits - 1u; let lamp = lamp_of(w * 32u + k, position, n); if (lamp.is_lit) { sum += lamp.radiance * lamp.shadow * max(dot(n, lamp.direction) * 0.7 + 0.3, 0.0) * 0.3183; } } } return albedo * sum; }");
export const tileNodes = () => { const args = [positionWorld, seen("ids")]; return { id: READ.id(...args), uv: READ.uv(...args), uvRect: READ.uvRect(...args) }; };

const kinds = new Map();
export function tileKind(isLit) {
  let kind = kinds.get(isLit);
  if (kind) return kind;
  const m = new Painted(), got = paintTile(positionWorld, seen("ids"), seen("atlas"));
  m.colorNode = got.rgb; m.opacityNode = got.a; m.alphaTest = 0.5; m.cuts = true; m.unlit = !isLit; m.fog = false; m.side = THREE.DoubleSide;
  if (isLit) m.lightingFn = ({ albedo, position }) => LIT({ albedo, position });
  kinds.set(isLit, (kind = new Kind("tiles " + isLit, { material: m, shades: false, where: "terrain" })));
  return kind;
}
export function onTiles(kind) {
  const m = kind.material;
  if (m.isOnTiles) return;
  m.isOnTiles = true;
  const setup = m.setup, args = [positionWorld, seen("ids")], isThere = READ.id(...args).greaterThan(0.5).select(float(1), float(0));
  m.opacityNode = m.opacityNode ? float(m.opacityNode).mul(isThere) : isThere; m.side = THREE.DoubleSide;
  if (!m.transparent) { m.alphaTest = Math.max(m.alphaTest, 0.5); m.cuts = true; }
  m.setup = function (builder) { builder.setHashNode(READ.at(...args), "uv"); return setup.call(this, builder); };
}

let card = null;
const cardMesh = () => (card ??= new Mesh({ positions: new Float32Array([-0.5, -0.5, 0, 0.5, -0.5, 0, 0.5, 0.5, 0, -0.5, 0.5, 0]), normals: new Float32Array([0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1]), uvs: new Float32Array([0, 0, 1, 0, 1, 1, 0, 1]), indices: new Uint32Array([0, 1, 2, 0, 2, 3]) }));

export class Tilemap {
  constructor(site, line, dressWith) {
    Object.assign(this, { site, line, dressWith, things: new Things(1), ids: null, wide: 0, seats: [], queue: [], cx: NaN, cy: NaN, look: null, dress: null, picture: null, off: null, cursor: 0, scratch: new Float32Array(CHUNK * CHUNK), none: new Float32Array(CHUNK * CHUNK), facts: null, sign: "" });
    this.things.block(0, 0, 1); this.things.flag(SHADES, false);
    this.read();
  }
  get tiles() { this.site.ground.ready(); return this.site.ground.tiles; }
  get spec() { return this.site.ground.place.data.terrain; }
  read() {
    const { spec, site, line } = this, { tileset, material } = spec, sign = JSON.stringify([tileset, material, spec.tilesetColumns, spec.tilesetFrames, spec.tilesetFps, spec.tileSize, spec.width, spec.height]);
    if (sign === this.sign) return;
    this.sign = sign; this.cx = NaN;
    if (tileset !== this.tileset) {
      this.off?.(); this.picture?.drop(); this.off = this.picture = null; this.tileset = tileset;
      if (tileset) { this.picture = /\.m?js($|[?#])/.test(tileset) ? scriptPicture(tileset, line("terrain.tileset")) : pictureOf(tileset, { srgb: true, mips: false, where: line("terrain.tileset") }); this.off = this.picture.onReady(() => { if (this.isOver) return; site.hang("atlas", this.picture.texture); this.measure(); this.wear(); }); } else site.hang("atlas", null);
    }
    if (!tileset && !material) tell(new Error("a tilemap needs a tileset or a material"), line("terrain"));
    this.dress?.drop(); this.dress = null;
    if (material?.kind === "scripted" || material?.script) moduleOf(material.script).ready.then(() => { if (this.isOver || this.sign !== sign) return; this.dress = this.dressWith({ kind: "scripted", ...material }, { where: material.script, sprite: "tile", colours: false, surface: false, tile: tileNodes() }, onTiles); this.wear(); }, (error) => tell(error, material.script));
    else if (material) tell(new Error("a tilemap's material is scripted, not '" + material.kind + "'"), line("terrain.material"));
    this.measure(); this.wear();
  }
  measure() {
    const { spec, tiles, picture } = this, columns = Math.max(1, spec.tilesetColumns ?? 4), frames = Math.max(1, Math.round(spec.tilesetFrames ?? 1)), sheet = picture?.texture, rows = Math.max(frames, sheet ? Math.round((sheet.high * columns) / sheet.wide) : 4 * frames);
    this.facts = new Float32Array([tiles.size, tiles.isBounded ? spec.width / 2 : 0, tiles.isBounded ? spec.height / 2 : 0, tiles.isSide ? 1 : 0, columns, rows, frames, frames > 1 ? spec.tilesetFps ?? 12 : 0, 0]);
    noteGrain(this.site.place, this, sheet ? sheet.wide / columns / tiles.size : 0);
    this.write();
  }
  write() { if (this.ids && this.facts) this.ids.write(this.facts, { y: this.wide, wide: FACTS, high: 1, row: FACTS * 4 }); }
  wear() {
    const isLit = lamps.size > 0, options = { place: this.site.place, order: -1e4 };
    if (this.dress?.look) { this.dress.wear(this.things, cardMesh(), options); return; }
    if (!this.look || this.isLit !== isLit) { const old = this.look; this.isLit = isLit; this.look = new Look(tileKind(isLit)); this.things.wear(cardMesh(), this.look, options); old?.drop(); } else this.things.wear(cardMesh(), this.look, options);
  }
  span(size) { const p = main.projection.elements, far = main.isFlat ? 1 : Math.max(1, this.tiles.isSide ? Math.abs(main.eye[2]) : Math.abs(main.eye[1])); return (2 * far * Math.max(1 / Math.abs(p[0] || 1), 1 / Math.abs(p[5] || 1))) / size; }
  aim() {
    const { tiles, spec } = this, size = tiles.size, need = this.span(size) + 2 * CHUNK;
    let wide = LEAST;
    while (wide < need && wide < MOST) wide *= 2;
    if (wide > this.wide || wide * 4 <= this.wide) { this.ids?.drop(); this.wide = wide; this.ids = new Texture({ wide, high: wide + 1, format: "r32float" }); this.site.hang("ids", this.ids); this.seats = new Array((wide / CHUNK) ** 2).fill(null); this.cx = NaN; this.write(); }
    const half = this.wide / CHUNK / 2, x = main.eye[0] / size + (tiles.isBounded ? spec.width / 2 : 0), y = (tiles.isSide ? -main.eye[1] : main.eye[2]) / size + (tiles.isBounded ? spec.height / 2 : 0), cx = Math.round(x / CHUNK), cy = Math.round(y / CHUNK);
    if (cx === this.cx && cy === this.cy) return;
    this.cx = cx; this.cy = cy; this.queue.length = 0;
    const side = 2 * half, low = tiles.corner((cx - half) * CHUNK, (cy - half) * CHUNK, {}), high = tiles.corner((cx + half) * CHUNK, (cy + half) * CHUNK, {}), long = this.wide * size;
    this.things.matrix(0, tiles.isSide ? [long, 0, 0, 0, 0, long, 0, 0, 0, 0, 1, 0, (low.x + high.x) / 2, (low.y + high.y) / 2, -BEHIND, 1] : [long, 0, 0, 0, 0, 0, -long, 0, 0, 1, 0, 0, (low.x + high.x) / 2, -BEHIND, (low.z + high.z) / 2, 1]);
    this.things.ball(0, (low.x + high.x) / 2, tiles.isSide ? (low.y + high.y) / 2 : 0, tiles.isSide ? 0 : (low.z + high.z) / 2, long);
    for (let j = cy - half; j < cy + half; j++) for (let i = cx - half; i < cx + half; i++) {
      const seat = (((j % side) + side) % side) * side + (((i % side) + side) % side), key = i + "," + j, had = this.seats[seat];
      if (had?.key === key) { if (!had.isFull) this.queue.push(had); continue; }
      if (had) this.put(had.i, had.j, this.none);
      const its = (this.seats[seat] = { key, i, j, isFull: false });
      this.queue.push(its);
    }
    this.queue.sort((a, b) => Math.hypot(b.i + 0.5 - cx, b.j + 0.5 - cy) - Math.hypot(a.i + 0.5 - cx, a.j + 0.5 - cy));
  }
  put(i, j, data) { const side = this.wide / CHUNK; this.ids.write(data, { x: (((i % side) + side) % side) * CHUNK, y: (((j % side) + side) % side) * CHUNK, wide: CHUNK, high: CHUNK, row: CHUNK * 4 }); }
  follow() {
    const { tiles } = this, { changed } = tiles;
    if (tiles !== this.held) { this.held = tiles; this.cursor = changed.length; for (const its of this.seats) if (its?.isFull) { its.isFull = false; this.queue.push(its); } }
    for (; this.cursor < changed.length; this.cursor++) for (const its of this.seats) if (its?.isFull && (changed[this.cursor] === null || changed[this.cursor] === its.key)) { its.isFull = false; this.queue.push(its); }
  }
  update(budget) {
    const { tiles } = this;
    if (!tiles) return;
    if (!this.dress?.look && this.isLit !== lamps.size > 0) this.wear();
    this.aim(); this.follow();
    while (this.queue.length && budget.has()) {
      const its = this.queue.pop();
      try { this.scratch.set(tiles.chunk(its.i, its.j)); } catch (error) { tell(error, this.spec.generator ?? this.line("terrain")); this.scratch.fill(0); }
      its.isFull = true; this.put(its.i, its.j, this.scratch);
    }
  }
  get owes() { return this.queue.length > 0; }
  drop() { this.isOver = true; noteGrain(this.site.place, this, 0); this.off?.(); this.picture?.drop(); this.dress?.drop(); this.things.drop(); this.look?.drop(); this.ids?.drop(); }
}
