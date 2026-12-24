import { desk, List, Budget, newId } from "./desk.mjs";
import { Buffer, batched } from "./gpu.mjs";
import { shared, looks, refresh, groupOf, counts } from "./materials.mjs";

const WORDS = 20;
export const rows = new List(Float32Array, 1024, WORDS);
let facts = new Uint32Array(rows.data.buffer);
const factsNow = () => (facts.buffer === rows.data.buffer ? facts : (facts = new Uint32Array(rows.data.buffer)));

export const SHADES = 1, HIDDEN = 2, UNCULLED = 4, RECEIVES = 8, UNSEEN = 16;
const spheres = new List(Float32Array, 1024, 4), spans = new List(Uint32Array, 1024, 4), reach = new List(Float32Array, 1024, 4), sets = new Map();
let owner = new Array(1024).fill(null), layerOf = new Uint32Array(1024), nextSet = 1;
export const moved = { shade: 1, main: 1 };
export const ordered = [];
let isOrdered = true;

class SetOf {
  constructor(key, mesh, look, slot, place, order) { Object.assign(this, { id: nextSet++, key, mesh, look, slot, place, order, entries: {}, blocks: new Uint32Array(8), count: 0, seen: null, phase: look.kind.phase }); }
  add(block) { if (this.count === this.blocks.length) { const more = new Uint32Array(this.count * 2); more.set(this.blocks); this.blocks = more; } spans.data[4 * block + 2] = this.count; this.blocks[this.count++] = block; }
  take(block) { const at = spans.data[4 * block + 2], last = this.blocks[--this.count]; this.blocks[at] = last; spans.data[4 * last + 2] = at; if (!this.count) { sets.delete(this.key); ordered.splice(ordered.indexOf(this), 1); } }
}
function setFor(mesh, look, slot, place, order) {
  const key = mesh.id + "|" + place + "|" + order + "|" + slot + "|" + look.kind.id + "|" + look.sign;
  let its = sets.get(key);
  if (!its) { sets.set(key, (its = new SetOf(key, mesh, look, slot, place, order))); ordered.push(its); isOrdered = false; }
  return its;
}

const hold = (block) => { if (block >= owner.length) { const more = new Uint32Array(owner.length * 2); more.set(layerOf); layerOf = more; owner.length *= 2; } };
export class Things {
  constructor(count = 1) { this.count = count; this.at = count === 1 ? rows.take() : lay(count); this.blocks = []; this.set = null; this.look = -1; }
  matrix(k, m) {
    const at = (this.at + k) * WORDS, { data } = rows;
    data[at] = m[0]; data[at + 1] = m[4]; data[at + 2] = m[8]; data[at + 3] = m[12]; data[at + 4] = m[1]; data[at + 5] = m[5]; data[at + 6] = m[9]; data[at + 7] = m[13]; data[at + 8] = m[2]; data[at + 9] = m[6]; data[at + 10] = m[10]; data[at + 11] = m[14];
    rows.touch(this.at + k);
    this.stir();
  }
  tint(k, r, g, b, a = 1) { const at = (this.at + k) * WORDS + 12, { data } = rows; data[at] = r; data[at + 1] = g; data[at + 2] = b; data[at + 3] = a; rows.touch(this.at + k); moved.main++; }
  fact(k, which, value) { factsNow()[(this.at + k) * WORDS + 16 + which] = value; rows.touch(this.at + k); }
  wear(mesh, look, { place = null, order = look?.kind.order ?? 0, slot = -1 } = {}) {
    const its = mesh && look ? setFor(mesh, look, slot, place, order) : null;
    if (its !== this.set) { for (const block of this.blocks) { this.set?.take(block); its?.add(block); owner[block] = its; } this.set = its; this.stir(); }
    if (look && this.look !== look.from) { this.look = look.from; for (let k = 0; k < this.count; k++) this.fact(k, 0, look.from); }
  }
  block(k, first, count) {
    let block = this.blocks[k];
    if (block === undefined) { block = spheres.take(); while (spans.count <= block) spans.take(); while (reach.count <= block) reach.take(); hold(block); this.blocks[k] = block; owner[block] = this.set; layerOf[block] = 1; this.set?.add(block); spans.data[4 * block + 3] = SHADES; reach.data[4 * block] = 0; reach.data[4 * block + 1] = Infinity; }
    spans.data[4 * block] = this.at + first; spans.data[4 * block + 1] = count;
    return block;
  }
  ball(k, x, y, z, r) { const at = 4 * this.blocks[k], { data } = spheres; data[at] = x; data[at + 1] = y; data[at + 2] = z; data[at + 3] = r; this.stir(); }
  span(k, near, far) { const at = 4 * this.blocks[k]; reach.data[at] = near; reach.data[at + 1] = far; }
  flag(which, on) { for (const block of this.blocks) { const at = 4 * block + 3, had = spans.data[at]; spans.data[at] = on ? had | which : had & ~which; } moved.shade++; moved.main++; }
  layers(mask) { for (const block of this.blocks) layerOf[block] = mask; moved.main++; }
  stir() { moved.shade++; moved.main++; }
  drop() {
    for (const block of this.blocks) { this.set?.take(block); owner[block] = null; spheres.give(block); }
    this.blocks.length = 0; this.set = null;
    if (this.count === 1) rows.give(this.at); else free(this.at, this.count);
    this.stir();
  }
}
const runs = [];
function lay(count) {
  let best = -1;
  for (let i = 0; i < runs.length; i++) if (runs[i].count >= count && (best < 0 || runs[i].count < runs[best].count)) best = i;
  if (best >= 0) { const run = runs[best], { at } = run; run.at += count; run.count -= count; if (!run.count) runs.splice(best, 1); return at; }
  const at = rows.count;
  rows.count += count;
  if (rows.count * WORDS > rows.data.length) rows.grow(rows.count);
  return at;
}
function free(at, count) {
  let i = 0;
  while (i < runs.length && runs[i].at < at) i++;
  runs.splice(i, 0, { at, count });
  for (const k of [i, i - 1]) if (k >= 0 && k + 1 < runs.length && runs[k].at + runs[k].count === runs[k + 1].at) { runs[k].count += runs[k + 1].count; runs.splice(k + 1, 1); }
}

let seen = new Uint32Array(4096), many = 0, seenBuffer = null, rowBuffer = null, lookBuffer = null;
const room = (more) => { if (many + more > seen.length) { const next = new Uint32Array(Math.max(seen.length * 2, many + more)); next.set(seen); seen = next; } };
let lines = new Uint32Array(1024), made = 0;
export const tally = { triangles: 0, instances: 0, draws: 0 };

let far = new Float32Array(1024), farAt = new Uint32Array(1024), farSet = new Array(1024), farOrder = [];
const farLevel = [];
let levelAt = new Uint8Array(64);
export function begin() { many = 0; made = 0; rounds++; used.clear(); tally.triangles = tally.instances = tally.draws = 0; if (!isOrdered) { ordered.sort((a, b) => a.order - b.order || a.id - b.id); isOrdered = true; } }

export const used = new Set();
function entryOf(its, variant, isFlat, budget) {
  const key = variant + isFlat;
  let held = its.entries[key];
  if (!held) held = its.entries[key] = { entry: null, seen: -1, id: 0, kind: its.look.kind };
  held.entry ??= its.look.kind.entry(its.mesh.layout, variant, isFlat, budget);
  return held;
}

function lineFor(program, group, mesh, first, count, base, from, instances) {
  if (made + 10 > lines.length) { const more = new Uint32Array(lines.length * 2); more.set(lines); lines = more; }
  lines[made++] = program; lines[made++] = group; lines[made++] = mesh.vertices.id; lines[made++] = mesh.index.id; lines[made++] = first; lines[made++] = count; lines[made++] = base; lines[made++] = from; lines[made++] = instances; lines[made++] = 0;
}
let rounds = 0;
function put(its, held, level, from, instances, phase) {
  if (!held.entry?.program?.ready) return;
  const now = its.mesh.levels[Math.min(level, its.mesh.levels.length - 1)];
  if (held.seen !== rounds) { held.seen = rounds; held.look = its.look; held.id = groupOf(held.entry, its.look, phase); used.add(held); }
  for (let p = 0; p < now.parts.length; p++) {
    const part = now.parts[p];
    if (its.slot >= 0 && (part.look ?? p) !== its.slot) continue;
    lineFor(held.entry.program.id, held.id, its.mesh, part.first, part.count, now.base, from, instances);
    tally.triangles += (part.count / 3) * instances; tally.instances += instances; tally.draws++;
  }
}
export function freshen() { for (const held of used) refresh(held.entry, held.kind); }

export function look(view, { variant = "main", isFlat = false, budget = null, only = null } = {}) {
  const { planes, place, layers = 0xffffffff, eye, detail = 1, small = 0 } = view, isShade = variant === "shade", unseen = (view.isMain || view.hides) && !isShade ? HIDDEN | UNSEEN : HIDDEN, out = isShade ? "shade" : "solid";
  const first = made, items = { [out]: null, glass: null };
  let glass = 0;
  const s = spheres.data, sp = spans.data, re = reach.data, n = planes.length;
  for (const its of ordered) {
    if (its.place !== null && its.place !== place) continue;
    if (isShade && !its.look.kind.shades) continue;
    if (only && !only(its.look.kind)) continue;
    const { blocks, count, mesh } = its, levels = mesh.levels, isDeep = !isShade && its.phase !== "solid", several = levels.length > 1;
    let begun = many, held = null, left = 0;
    if (several && levelAt.length < count) levelAt = new Uint8Array(count * 2);
    const passes = several ? levels.length : 1;
    for (let turn = 0; turn < passes; turn++) {
      begun = many;
      for (let i = 0; i < count; i++) {
        const block = blocks[i], b = 4 * block;
        if (turn) {
          if (levelAt[i] !== turn) continue;
          const from = sp[b], wide = sp[b + 1];
          room(wide);
          for (let k = 0; k < wide; k++) seen[many++] = from + k;
          left--;
          continue;
        }
        if (several) levelAt[i] = 0;
        const flags = sp[b + 3];
        if (flags & unseen || (isShade && !(flags & SHADES)) || !(layerOf[block] & layers)) continue;
        const x = s[b], y = s[b + 1], z = s[b + 2], r = s[b + 3];
        let away = 0;
        if (!(flags & UNCULLED)) {
          let k = 0;
          for (; k < n; k += 4) if (planes[k] * x + planes[k + 1] * y + planes[k + 2] * z + planes[k + 3] < -r) break;
          if (k < n) continue;
        }
        const dx = x - eye[0], dy = y - eye[1], dz = z - eye[2];
        away = Math.sqrt(dx * dx + dy * dy + dz * dz);
        if (away + r < re[b] || away - r > re[b + 1] || (small > 0 && r < small * away)) continue;
        let level = 0;
        if (several) { const at = Math.max(0, away - r) * detail; while (level < levels.length - 1 && at > levels[level].to) level++; if (level && !isDeep) { levelAt[i] = level; left++; continue; } }
        const from = sp[b], wide = sp[b + 1];
        if (isDeep) {
          if (glass === far.length) { const a = new Float32Array(glass * 2), c = new Uint32Array(glass * 2); a.set(far); c.set(farAt); far = a; farAt = c; }
          far[glass] = view.isFlat ? dx * view.ahead[0] + dy * view.ahead[1] + dz * view.ahead[2] : away; farAt[glass] = block; farSet[glass] = its; farLevel[glass] = level; farOrder[glass] = glass; glass++;
          continue;
        }
        room(wide);
        for (let k = 0; k < wide; k++) seen[many++] = from + k;
      }
      if (many > begun) { held ??= entryOf(its, variant, isFlat, budget); put(its, held, turn, begun, many - begun, isShade ? "shade" : "solid"); }
      if (!left) break;
    }
  }
  items[out] = [first / 10, (made - first) / 10];
  const start = made;
  if (glass) {
    farOrder.length = glass;
    farOrder.sort((a, b) => farSet[a].order - farSet[b].order || far[b] - far[a]);
    let i = 0;
    while (i < glass) {
      const its = farSet[farOrder[i]], level = farLevel[farOrder[i]], begun = many;
      while (i < glass && farSet[farOrder[i]] === its && farLevel[farOrder[i]] === level) { const b = 4 * farAt[farOrder[i++]], from = sp[b], wide = sp[b + 1]; room(wide); for (let k = 0; k < wide; k++) seen[many++] = from + k; }
      put(its, entryOf(its, variant, isFlat, budget), level, begun, many - begun, "glass");
    }
  }
  items.glass = [start / 10, (made - start) / 10];
  return items;
}

let batch = 0;
export function send() {
  shared.things ??= (rowBuffer = new Buffer(rows.data.byteLength));
  shared.looks ??= (lookBuffer = new Buffer(looks.data.byteLength));
  shared.seen ??= (seenBuffer = new Buffer(seen.byteLength));
  const before = shared.things.gen + shared.looks.gen + shared.seen.gen;
  shared.things.sync(rows); shared.looks.sync(looks);
  shared.seen.room(seen.byteLength);
  if (many) shared.seen.write(0, seen.subarray(0, many));
  if (shared.things.gen + shared.looks.gen + shared.seen.gen !== before) shared.gen++;
}
export function sendLines() {
  batch ||= newId("batch");
  if (made) desk.engine.draw_batch(batch, lines.subarray(0, made));
}
export const items = ([first, count]) => (count ? [batched(batch, first, count)] : []);
export const setCount = () => sets.size;
export { Budget, counts };
