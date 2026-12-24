import * as THREE from "./three.mjs";
import { Mesh } from "./meshes.mjs";
import { Kind, Look } from "./materials.mjs";
import { Things, SHADES } from "./things.mjs";
import { Painted } from "./painted.mjs";
import { readColour } from "./colour.mjs";
import { seen } from "./hung.mjs";

const { TSL } = THREE, { wgslFn, wgsl, attribute, varying, positionGeometry, normalGeometry } = TSL;
export const GROW_AT = 30, MOST_RULES = 6, RULE_WIDE = 10, GROW_WIDE = 1 + MOST_RULES * RULE_WIDE;
const SIDES = { top: 0, side: 1, under: 2 }, NEAR = 12, REACH = 72, PARCEL = 8, SHARES = [1, 0.45, 0.2, 0.08];
const pair = (v, one, two = one) => (Array.isArray(v) ? v : v === undefined ? [one, two] : [v, v]), within = (v, low, high) => Math.min(high, Math.max(low, v));
const cellOf = (its) => 2 ** Math.round(Math.log2(within(its.pattern?.cell ?? 0.0625, 1 / 64, 2)));

export function planOf(its, size) {
  const rules = (its.tones?.length ? its.growth ?? [] : []).slice(0, MOST_RULES);
  if (!rules.length) return null;
  const across = Math.max(1, Math.round(size / cellOf(its))), split = Math.ceil(across / 16), side = Math.ceil(across / split);
  const covers = [0, 1, 2].map((on) => 1 - rules.reduce((left, rule) => (SIDES[rule.on ?? "top"] === on ? left * (1 - within(rule.density ?? 0.3, 0, 1)) : left), 1));
  return { rules, split, side, covers, most: Math.max(...covers), isStepped: rules.some((rule) => rule.step > 0), isHeaded: rules.some((rule) => rule.head > 0), high: Math.max(...rules.map((rule) => pair(rule.height, 1, 4)[1] + (rule.head ?? 0))) * (size / split / side), on: [covers[1] > 0, covers[1] > 0, covers[0] > 0, covers[2] > 0, covers[1] > 0, covers[1] > 0] };
}
export function growWords(its, size, out, at) {
  const plan = planOf(its, size);
  out.fill(0, at, at + GROW_WIDE * 4);
  if (!plan) return null;
  out.set([plan.rules.length, plan.side, size / plan.split, plan.split], at);
  plan.rules.forEach((rule, r) => {
    const from = at + 4 + r * RULE_WIDE * 4, [least, most] = pair(rule.height, 1, 4), [root, tip] = rule.ramp ?? [0.2, 0.9], tones = (rule.tones ?? []).slice(0, 4), heads = (rule.headTones ?? []).slice(0, 2);
    if (SIDES[rule.on ?? "top"] === undefined) throw new Error("growth grows on top, side or under, not '" + rule.on + "'");
    out.set([SIDES[rule.on ?? "top"], within(2 ** Math.round(Math.log2(rule.clump ?? 16)), 2, 64), within(rule.cover ?? 1, 0, 1), within(rule.density ?? 0.3, 0, 1), within(least, 1, 16), within(most, 1, 16), within(rule.width ?? 1, 1, 4), within(rule.step ?? 0, 0, 1), within(rule.head ?? 0, 0, 4), within(rule.shade ?? 0, -1, 1), root, tip, tones.length, heads.length, 0, 0], from);
    [...tones, ...Array(4 - tones.length).fill(null), ...heads].forEach((tone, i) => { if (tone) out.set(readColour(tone).slice(0, 3), from + 16 + 4 * i); });
  });
  return plan;
}

const boxes = new Map();
export function stackMesh({ side, most, isStepped, isHeaded, high }) {
  const key = [side, Math.ceil(most * 20), isStepped, isHeaded].join();
  let mesh = boxes.get(key);
  if (mesh) return mesh;
  const cells = Array.from({ length: side * side }, (_, i) => i);
  let s = 48271;
  for (let i = cells.length - 1; i > 0; i--) { s = (s * 16807) % 2147483647; const k = s % (i + 1), held = cells[i]; cells[i] = cells[k]; cells[k] = held; }
  const whole = Math.max(1, Math.ceil((Math.ceil(most * 20) / 20) * cells.length)), kinds = [0, ...(isStepped ? [1] : []), ...(isHeaded ? [2] : [])], levels = [];
  SHARES.forEach((share, l) => {
    const many = Math.max(1, Math.ceil(whole * share));
    if (l && many === levels.at(-1).stacks) return;
    const positions = [], normals = [], stack = [], indices = [];
    for (let i = 0; i < many; i++) for (const part of kinds) for (const [axis, sign] of [[0, 1], [0, -1], [2, 1], [2, -1], [1, 1], ...(part ? [[1, -1]] : [])]) {
      const base = positions.length / 3, u = (axis + 1) % 3, v = (axis + 2) % 3;
      for (const [a, b] of sign > 0 ? [[0, 0], [1, 0], [1, 1], [0, 1]] : [[0, 0], [0, 1], [1, 1], [1, 0]]) { const p = [0, 0, 0], n = [0, 0, 0]; p[axis] = sign > 0 ? 1 : 0; p[u] = a; p[v] = b; n[axis] = sign; positions.push(...p); normals.push(...n); stack.push(cells[i] % side, Math.floor(cells[i] / side), (i + 0.5) / cells.length, part); }
      indices.push(base, base + 1, base + 2, base, base + 2, base + 3);
    }
    const next = SHARES[l + 1];
    levels.push({ positions: new Float32Array(positions), normals: new Float32Array(normals), indices: new Uint32Array(indices), extra: { stack: { data: new Float32Array(stack), size: 4 } }, stacks: many, to: next === undefined ? Infinity : NEAR / Math.sqrt(next / 1.15), box: { min: [0, 0, 0], max: [1, 1, 1] } });
  });
  levels.at(-1).to = Infinity;
  boxes.set(key, (mesh = new Mesh(levels)));
  mesh.stacks = levels.map(({ stacks }) => stacks);
  return mesh;
}

const GROW = wgsl(`var<private> grow_done: bool; var<private> grow_point: vec3f; var<private> grow_way: vec3f; var<private> grow_facts: vec4f;
fn grow_hash(p: vec3i, s: i32) -> f32 { var h = bitcast<u32>(p.x) * 374761393u + bitcast<u32>(p.y) * 668265263u + bitcast<u32>(p.z) * 1442695041u + bitcast<u32>(s) * 2246822519u; h = (h ^ (h >> 13u)) * 1274126177u; h = (h ^ (h >> 16u)) * 2654435761u; return f32((h ^ (h >> 15u)) >> 8u) / 16777216.0; }
fn grow_drift(p: vec2i, z: i32, size: f32, s: i32) -> f32 { let q = (vec2f(p) + 0.5) / size; let i = vec2i(floor(q)); let f = fract(q); let e = f * f * (3.0 - 2.0 * f); return mix(mix(grow_hash(vec3i(i, z), s), grow_hash(vec3i(i + vec2i(1, 0), z), s), e.x), mix(grow_hash(vec3i(i + vec2i(0, 1), z), s), grow_hash(vec3i(i + vec2i(1, 1), z), s), e.x), e.y); }
fn grow_stack(at: vec3f, n: vec3f, stack: vec4f, blocks: texture_2d<f32>) {
  if (grow_done) { return; }
  grow_done = true;
  let its = things[thing_at]; let way = i32(its.tint.w); let m = i32(its.facts.z); let dark = its.facts.w;
  let sheet = textureLoad(blocks, vec2i(${GROW_AT}, m), 0); let side = i32(sheet.y); let cell = sheet.z / sheet.y;
  var out_ = vec3f(0.0, 1.0, 0.0); var right = vec3f(1.0, 0.0, 0.0); var up = vec3f(0.0, 0.0, 1.0);
  if (way == 0) { out_ = vec3f(1.0, 0.0, 0.0); right = vec3f(0.0, 0.0, 1.0); up = vec3f(0.0, 1.0, 0.0); } else if (way == 1) { out_ = vec3f(-1.0, 0.0, 0.0); right = vec3f(0.0, 0.0, 1.0); up = vec3f(0.0, 1.0, 0.0); } else if (way == 3) { out_ = vec3f(0.0, -1.0, 0.0); } else if (way == 4) { out_ = vec3f(0.0, 0.0, 1.0); up = vec3f(0.0, 1.0, 0.0); } else if (way == 5) { out_ = vec3f(0.0, 0.0, -1.0); up = vec3f(0.0, 1.0, 0.0); }
  let origin = its.tint.xyz; grow_point = origin; grow_way = out_; grow_facts = vec4f(0.0);
  let home = vec2i(round(vec2f(dot(origin, right), dot(origin, up)) / cell)); let plane = i32(round(dot(origin, out_) / cell)) * 8 + way;
  let shift = vec2i(vec2f(grow_hash(vec3i(home, plane), 1), grow_hash(vec3i(home, plane), 2)) * f32(side)); let own = (vec2i(stack.xy) + shift) % vec2i(side); let spot = home + own;
  let where_ = (vec2f(own) + 0.5) / f32(side); let corner = vec4f(f32(dark & 3u), f32((dark >> 2u) & 3u), f32((dark >> 6u) & 3u), f32((dark >> 4u) & 3u)) / 3.0;
  let light = mix(mix(corner.x, corner.y, where_.x), mix(corner.z, corner.w, where_.x), where_.y);
  let group = select(select(1.0, 2.0, way == 3), 0.0, way == 2); var u = stack.z; var rule = -1; var from_ = 0;
  for (var r = 0; r < i32(sheet.x); r++) {
    let base = ${GROW_AT + 1} + r * ${RULE_WIDE}; let a = textureLoad(blocks, vec2i(base, m), 0); if (a.x != group) { continue; }
    let c = textureLoad(blocks, vec2i(base + 2, m), 0); let take = select(1.0, mix(1.0, select(light, 1.0 - light, c.y > 0.0), abs(c.y)), c.y != 0.0);
    let edge = 0.5 + (a.z - 0.5) * 0.62; let isIn = a.z >= 1.0 || (a.z > 0.0 && grow_drift(spot, plane, a.y, 31 + r) < edge);
    if (u < a.w) { if (isIn && grow_hash(vec3i(spot, plane), 41 + r) < take) { rule = r; from_ = base; break; } u = u / max(a.w, 1e-4); } else { u = (u - a.w) / max(1.0 - a.w, 1e-4); }
  }
  if (rule < 0) { return; }
  let b = textureLoad(blocks, vec2i(from_ + 1, m), 0); let c = textureLoad(blocks, vec2i(from_ + 2, m), 0); let key = vec3i(spot, plane);
  let foot = origin + (right * (f32(own.x) + 0.5) + up * (f32(own.y) + 0.5)) * cell; let away = distance(foot, scene.more[7].xyz) * camera.ahead.w; let near = ${NEAR}.0 / max(away, 1e-3); let keep = min(1.0, near * near);
  var size = clamp((keep * 1.15 - stack.z) / (0.15 * keep), 0.0, 1.0) * (1.0 - smoothstep(${REACH * 0.8}, ${REACH}.0, away)); if (size <= 0.0) { return; }
  let tall = min(b.x + floor(grow_hash(key, 51) * (b.y - b.x + 1.0)), b.y); let isBent = tall > 1.0 && grow_hash(key, 52) < b.w; let bend = select(0.0, max(1.0, floor(tall / 3.0)), isBent); let part = i32(stack.w);
  let turn = i32(grow_hash(key, 53) * 4.0); let aside = select(select(vec2f(1.0, 0.0), vec2f(-1.0, 0.0), turn == 1), select(vec2f(0.0, 1.0), vec2f(0.0, -1.0), turn == 3), turn > 1);
  var wide = b.z; var low = 0.0; var high = tall - bend; var move_ = vec2f(0.0);
  if (part == 1) { if (!isBent) { return; } low = tall - bend; high = tall; move_ = aside; }
  if (part == 2) { if (c.x <= 0.0) { return; } low = tall; high = tall + c.x; wide = b.z + 1.0; move_ = select(vec2f(0.0), aside, isBent); }
  let spread = min(2.0, 1.0 / sqrt(max(keep, 1e-3))); let flat_ = ((at.xz - 0.5) * wide * spread + move_) * cell * size; let rise = mix(low, high, at.y);
  grow_point = foot + right * flat_.x + up * flat_.y + out_ * rise * cell * size;
  grow_way = normalize(right * n.x + up * n.z + out_ * (n.y + 0.35));
  grow_facts = vec4f(rise, tall, f32(rule) + 1.0, select(0.0, 1.0, part == 2));
}
`);
const grown = (name, type, words) => wgslFn("fn " + name + "(at: vec3<f32>, n: vec3<f32>, stack: vec4<f32>, blocks: texture_2d<f32>) -> " + type + " { grow_stack(at, n, stack, blocks); return " + words + "; }", [GROW]);
const GROWN = { point: grown("grow_point_", "vec3<f32>", "grow_point"), way: grown("grow_way_", "vec3<f32>", "grow_way"), facts: grown("grow_facts_", "vec4<f32>", "grow_facts") };
const painted = wgslFn(`fn grow_colour(facts: vec4<f32>, blocks: texture_2d<f32>) -> vec3<f32> {
  let m = i32(things[thing_at].facts.z); let rule = i32(round(facts.z)) - 1; if (rule < 0) { return vec3f(0.0); }
  let base = ${GROW_AT + 1} + rule * ${RULE_WIDE}; let c = textureLoad(blocks, vec2i(base + 2, m), 0); let d = textureLoad(blocks, vec2i(base + 3, m), 0); let cube = max(0.0, ceil(facts.x - 0.001) - 1.0);
  if (facts.w > 0.5 && d.y > 0.0) { return textureLoad(blocks, vec2i(base + 8 + i32(min(d.y - 1.0, max(0.0, cube - facts.y))), m), 0).rgb; }
  let share = clamp(cube / max(facts.y - 1.0, 1.0), 0.0, 1.0);
  if (d.x > 0.0) { return textureLoad(blocks, vec2i(base + 4 + i32(round(share * (d.x - 1.0))), m), 0).rgb; }
  let many = textureLoad(blocks, vec2i(11, m), 0).w; return textureLoad(blocks, vec2i(12 + i32(clamp(round(mix(c.z, c.w, share) * (many - 1.0)), 0.0, many - 1.0)), m), 0).rgb;
}`);
const inView = wgslFn("fn grow_in_view(n: vec3<f32>) -> vec3<f32> { return (camera.view * vec4f(n, 0.0)).xyz; }");
let kind = null;
export function growKind() {
  if (kind) return kind;
  const m = new Painted(), args = [positionGeometry, normalGeometry, attribute("stack", "vec4"), seen("blocks")];
  m.positionNode = GROWN.point(...args); m.normalNode = inView(varying(GROWN.way(...args))); m.colorNode = painted(varying(GROWN.facts(...args)), seen("blocks")); m.roughnessNode = TSL.float(0.95);
  return (kind = new Kind("growth", { material: m, shades: false, where: "terrain growth" }));
}

let look = null;
export class Grown {
  constructor(faces, { plan, row, size, place, isShown, hidden }) {
    const { split } = plan, step = size / split, parcels = new Map(), IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
    for (const face of faces) { const key = face.slice(1, 4).map((v) => Math.floor(v / PARCEL)).join(); let list = parcels.get(key); if (!list) parcels.set(key, (list = [])); list.push(face); }
    this.count = faces.length * split * split; this.things = new Things(this.count);
    let n = 0, b = 0;
    for (const list of parcels.values()) {
      const first = n, low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity];
      for (const [way, x, y, z, dark] of list) for (let j = 0; j < split; j++) for (let i = 0; i < split; i++) {
        const at = [x, y, z], u = way < 2 ? 2 : 0, v = way === 2 || way === 3 ? 2 : 1;
        at[u] += i * step; at[v] += j * step;
        this.things.matrix(n, IDENTITY); this.things.tint(n, at[0], at[1], at[2], way); this.things.fact(n, 2, row); this.things.fact(n, 3, dark & 255); n++;
        for (let c = 0; c < 3; c++) { low[c] = Math.min(low[c], at[c]); high[c] = Math.max(high[c], at[c] + step); }
      }
      this.things.block(b, first, n - first);
      this.things.ball(b, (low[0] + high[0]) / 2, (low[1] + high[1]) / 2, (low[2] + high[2]) / 2, Math.hypot(high[0] - low[0], high[1] - low[1], high[2] - low[2]) / 2 + plan.high);
      this.things.span(b++, 0, REACH);
    }
    look ??= new Look(growKind());
    this.things.wear(stackMesh(plan), look, { place }); this.things.flag(SHADES, false); this.things.flag(hidden, !isShown);
  }
  flag(which, on) { this.things.flag(which, on); }
  drop() { this.things.drop(); }
}
