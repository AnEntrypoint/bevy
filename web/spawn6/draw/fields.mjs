import * as THREE from "./three.mjs";
import { desk } from "./desk.mjs";
import { main } from "./view.mjs";
import { Field, WIDE } from "./tiles.mjs";
import { sheet, hangOn } from "./hung.mjs";

const { TSL } = THREE, { wgslFn, vec2, positionWorld } = TSL;
const FAR = 5;
const named = new Map(), windows = new Float32Array(WIDE);

const sampled = wgslFn(`fn named_field_at(sheet: texture_2d_array<f32>, p: vec2<f32>) -> f32 {
  for (var k = 0; k < ${FAR}; k++) {
    let low = vec2f(textureLoad(sheet, vec2i(4 * k, 0), ${FAR}, 0).r, textureLoad(sheet, vec2i(4 * k + 1, 0), ${FAR}, 0).r); let high = vec2f(textureLoad(sheet, vec2i(4 * k + 2, 0), ${FAR}, 0).r, textureLoad(sheet, vec2i(4 * k + 3, 0), ${FAR}, 0).r);
    if (any(p < low) || any(p > high)) { continue; }
    let g = p / (0.5 * f32(1u << u32(k))) - 0.5; let f = floor(g); let i = vec2i(f); let s = g - f; let m = vec2i(${WIDE - 1});
    let a = textureLoad(sheet, i & m, k, 0).r; let b = textureLoad(sheet, (i + vec2i(1, 0)) & m, k, 0).r; let c = textureLoad(sheet, (i + vec2i(0, 1)) & m, k, 0).r; let d = textureLoad(sheet, (i + vec2i(1, 1)) & m, k, 0).r;
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
  }
  return 0.0;
}`);

class Named {
  constructor(name) { this.name = name; this.holder = sheet({ loose: true }); this.field = null; this.ground = null; this.cursor = 0; this.version = -1; }
  settle(ground) {
    if (this.ground === ground) return;
    this.field?.drop();
    this.ground = ground; this.cursor = ground.changed.length; this.version = -1;
    const { name } = this;
    this.field = new Field({ isBare: true, materials: 0, covers: 0, levels: FAR, layers: FAR + 1, first: 0.5, read(x, z, now) { now.height = ground.read(name, x, z); now.hole = false; } });
    hangOn(this.holder, this.field.tall);
  }
  update(ground, budget) {
    this.settle(ground);
    const { field } = this, { changed } = ground;
    for (; this.cursor < changed.length; this.cursor++) field.spoil(changed[this.cursor]);
    field.aim(main.eye[0], main.eye[2]);
    field.step(budget);
    if (this.version === field.version) return;
    this.version = field.version;
    field.windows(windows, 0);
    field.tall.write(windows, { z: FAR, wide: WIDE, high: 1, row: WIDE * 4, rows: 1 });
  }
  drop() { this.field?.drop(); this.field = this.ground = null; hangOn(this.holder, null); }
}

export function fieldNodes(name, home = () => positionWorld.xz) {
  if (typeof name !== "string" || !name) throw new Error("ctx.field wants the name of a field");
  let its = named.get(name);
  if (!its) named.set(name, (its = new Named(name)));
  return { name, sampleWorld: (at = home()) => sampled(TSL.texture(its.holder, vec2(0)), at.isNode && at.getNodeType && !at.isVector2 ? vec2(at) : vec2(at.x, at.z ?? at.y)) };
}
export const fieldOf = (name) => named.get(name) ?? null;
export function stepFields(place, budget) {
  if (!named.size || !place) return;
  const ground = desk.world.ground(place);
  if (ground) for (const its of named.values()) its.update(ground, budget);
}
export const owedFields = () => { let many = 0; for (const { field } of named.values()) if (field?.owes) many++; return many; };
export function dropFields() { for (const its of named.values()) its.drop(); }
