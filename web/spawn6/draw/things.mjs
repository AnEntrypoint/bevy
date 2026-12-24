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
const OUT = 0xffffffff, NEVER = 1e9, CLUMP = 16, CLUMP_BITS = 4, CLUMP_WORDS = 8, CLUMPED = 48;
export const moved = { shade: 1, main: 1, bones: 1, all: 1 };
export const ordered = [];
let isOrdered = true;

class SetOf {
  constructor(key, mesh, look, slot, place, order) { Object.assign(this, { id: nextSet++, key, mesh, look, slot, place, order, entries: {}, members: 0, blocks: new Uint32Array(8), shading: 0, count: 0, clumps: null, stale: null, phase: look.kind.phase }); }
  add(block) { this.members++; spans.data[4 * block + 2] = OUT; this.seat(block); }
  take(block) { this.leave(block); if (!--this.members) { sets.delete(this.key); ordered.splice(ordered.indexOf(this), 1); } }
  lay(at, block) { this.blocks[at] = block; spans.data[4 * block + 2] = at; if (this.stale) this.stale[at >> CLUMP_BITS] = 1; }
  seat(block) {
    const at = 4 * block, flags = spans.data[at + 3], isOut = Boolean(flags & HIDDEN) || reach.data[at] >= NEVER || !spans.data[at + 1], shades = Boolean(flags & SHADES);
    let slot = spans.data[at + 2];
    if (isOut) { if (slot !== OUT) this.leave(block); return; }
    if (slot !== OUT) {
      if (slot < this.shading === shades) return;
      const edge = shades ? this.shading++ : --this.shading, other = this.blocks[edge];
      this.lay(slot, other); this.lay(edge, block);
      return;
    }
    if (this.count === this.blocks.length) { const more = new Uint32Array(this.count * 2); more.set(this.blocks); this.blocks = more; this.clumps = this.stale = null; }
    slot = this.count++;
    if (shades) { const edge = this.shading++; if (edge < slot) this.lay(slot, this.blocks[edge]); slot = edge; }
    this.lay(slot, block);
  }
  leave(block) {
    let slot = spans.data[4 * block + 2];
    if (slot === OUT) return;
    if (slot < this.shading) { const edge = --this.shading; if (edge !== slot) this.lay(slot, this.blocks[edge]); slot = edge; }
    const last = --this.count;
    if (last !== slot) this.lay(slot, this.blocks[last]); else if (this.stale) this.stale[slot >> CLUMP_BITS] = 1;
    spans.data[4 * block + 2] = OUT;
  }
  gather() {
    if (!this.clumps) { const many = Math.ceil(this.blocks.length / CLUMP); this.clumps = new Float32Array(many * CLUMP_WORDS); this.stale = new Uint8Array(many).fill(1); }
    const { clumps, stale, blocks, count } = this, s = spheres.data, re = reach.data, sp = spans.data, many = Math.ceil(count / CLUMP);
    for (let c = 0; c < many; c++) {
      if (!stale[c]) continue;
      stale[c] = 0;
      const from = c * CLUMP, end = Math.min(count, from + CLUMP);
      let ax = Infinity, ay = Infinity, az = Infinity, bx = -Infinity, by = -Infinity, bz = -Infinity, most = 0, near = Infinity, far = -Infinity, isFree = 0;
      for (let i = from; i < end; i++) { const b = 4 * blocks[i], x = s[b], y = s[b + 1], z = s[b + 2]; if (x < ax) ax = x; if (x > bx) bx = x; if (y < ay) ay = y; if (y > by) by = y; if (z < az) az = z; if (z > bz) bz = z; if (s[b + 3] > most) most = s[b + 3]; if (re[b] < near) near = re[b]; if (re[b + 1] > far) far = re[b + 1]; if (sp[b + 3] & UNCULLED) isFree = 1; }
      const x = (ax + bx) / 2, y = (ay + by) / 2, z = (az + bz) / 2;
      let wide = 0;
      for (let i = from; i < end; i++) { const b = 4 * blocks[i], dx = s[b] - x, dy = s[b + 1] - y, dz = s[b + 2] - z, w = Math.sqrt(dx * dx + dy * dy + dz * dz) + s[b + 3]; if (!(w <= wide)) wide = w; }
      const o = c * CLUMP_WORDS;
      clumps[o] = x; clumps[o + 1] = y; clumps[o + 2] = z; clumps[o + 3] = wide * 1.00001 + (Math.abs(x) + Math.abs(y) + Math.abs(z)) * 1e-6 + 1e-4; clumps[o + 4] = most; clumps[o + 5] = near; clumps[o + 6] = far; clumps[o + 7] = isFree;
    }
    return clumps;
  }
}
const soil = (block) => { const its = owner[block]; if (its?.stale) { const at = spans.data[4 * block + 2]; if (at !== OUT) its.stale[at >> CLUMP_BITS] = 1; } };
function setFor(mesh, look, slot, place, order) {
  const key = mesh.id + "|" + place + "|" + order + "|" + slot + "|" + look.kind.id + "|" + look.sign;
  let its = sets.get(key);
  if (!its) { sets.set(key, (its = new SetOf(key, mesh, look, slot, place, order))); ordered.push(its); isOrdered = false; }
  return its;
}

const hold = (block) => { if (block >= owner.length) { const more = new Uint32Array(owner.length * 2); more.set(layerOf); layerOf = more; owner.length *= 2; } };
export class Things {
  constructor(count = 1) { this.count = count; this.at = count === 1 ? rows.take() : lay(count); this.blocks = []; this.set = null; this.look = -1; this.isShading = true; }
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
    if (block === undefined) { block = spheres.take(); while (spans.count <= block) spans.take(); while (reach.count <= block) reach.take(); hold(block); this.blocks[k] = block; owner[block] = this.set; layerOf[block] = 1; spans.data[4 * block + 1] = count; spans.data[4 * block + 3] = SHADES; reach.data[4 * block] = 0; reach.data[4 * block + 1] = Infinity; this.set?.add(block); }
    const at = 4 * block, had = spans.data[at + 1];
    spans.data[at] = this.at + first; spans.data[at + 1] = count;
    if (!had !== !count) this.set?.seat(block);
    return block;
  }
  ball(k, x, y, z, r) { const at = 4 * this.blocks[k], { data } = spheres; data[at] = x; data[at + 1] = y; data[at + 2] = z; data[at + 3] = r; soil(this.blocks[k]); this.stir(); }
  span(k, near, far) {
    const block = this.blocks[k], at = 4 * block, { data } = reach, was = data[at];
    if (was === near && data[at + 1] === far) return;
    data[at] = near; data[at + 1] = far;
    if (was >= NEVER !== near >= NEVER) this.set?.seat(block); else soil(block);
    moved.main++;
  }
  flag(which, on) {
    for (const block of this.blocks) { const at = 4 * block + 3, had = spans.data[at], now = on ? had | which : had & ~which; if (now === had) continue; spans.data[at] = now; if ((had ^ now) & (HIDDEN | SHADES)) this.set?.seat(block); soil(block); }
    moved.shade++; moved.main++;
    if (which & SHADES) this.isShading = on;
  }
  layers(mask) { for (const block of this.blocks) layerOf[block] = mask; moved.main++; }
  stir() { if (this.isShading) moved.shade++; moved.main++; }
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
let levelAt = new Uint8Array(64), kept = new Uint32Array(64), aways = new Float64Array(64);
const roomFor = (count) => { if (kept.length < count) { kept = new Uint32Array(count * 2); aways = new Float64Array(count * 2); } if (levelAt.length < count) levelAt = new Uint8Array(count * 2); };
function cull(its, count, view, isShade, unseen) {
  const { planes, layers = 0xffffffff, eye, small = 0 } = view, { blocks } = its, s = spheres.data, sp = spans.data, re = reach.data, n = planes.length, ex = eye[0], ey = eye[1], ez = eye[2];
  roomFor(count);
  const clumps = count >= CLUMPED ? its.gather() : null, out = kept, off = aways;
  let many = 0;
  for (let from = 0; from < count; from += CLUMP) {
    const end = Math.min(count, from + CLUMP);
    let isInside = false;
    if (clumps) {
      const o = (from >> CLUMP_BITS) * CLUMP_WORDS, x = clumps[o], y = clumps[o + 1], z = clumps[o + 2], r = clumps[o + 3];
      if (!clumps[o + 7]) {
        let k = 0;
        isInside = true;
        for (; k < n; k += 4) { const d = planes[k] * x + planes[k + 1] * y + planes[k + 2] * z + planes[k + 3]; if (d < -r) break; if (!(d >= r)) isInside = false; }
        if (k < n) continue;
      }
      const dx = x - ex, dy = y - ey, dz = z - ez, away = Math.sqrt(dx * dx + dy * dy + dz * dz);
      if (away - r > clumps[o + 6] || away + r < clumps[o + 5] || (small > 0 && clumps[o + 4] < small * (away - r))) continue;
    }
    for (let i = from; i < end; i++) {
      const block = blocks[i], b = 4 * block, flags = sp[b + 3];
      if (flags & unseen || !(layerOf[block] & layers)) continue;
      const x = s[b], y = s[b + 1], z = s[b + 2], r = s[b + 3];
      if (!isInside && !(flags & UNCULLED)) {
        let k = 0;
        for (; k < n; k += 4) if (planes[k] * x + planes[k + 1] * y + planes[k + 2] * z + planes[k + 3] < -r) break;
        if (k < n) continue;
      }
      const dx = x - ex, dy = y - ey, dz = z - ez, away = Math.sqrt(dx * dx + dy * dy + dz * dz);
      if (away + r < re[b] || away - r > re[b + 1] || (small > 0 && r < small * away)) continue;
      out[many] = block; off[many++] = away;
    }
  }
  return many;
}
const STEPS = 64, heads = new Uint32Array(STEPS + 1), FEW = 8;
let spareBlocks = new Uint32Array(64), spareAways = new Float64Array(64);
function nearFirst(count) {
  if (count < FEW) return;
  if (spareBlocks.length < count) { spareBlocks = new Uint32Array(kept.length); spareAways = new Float64Array(kept.length); }
  heads.fill(0);
  let isSorted = true, last = 0;
  for (let i = 0; i < count; i++) { const k = Math.min(STEPS - 1, (Math.sqrt(aways[i]) * 4) | 0); if (k < last) isSorted = false; last = k; heads[k + 1]++; }
  if (isSorted) return;
  for (let k = 0; k < STEPS; k++) heads[k + 1] += heads[k];
  for (let i = 0; i < count; i++) { const at = heads[Math.min(STEPS - 1, (Math.sqrt(aways[i]) * 4) | 0)]++; spareBlocks[at] = kept[i]; spareAways[at] = aways[i]; }
  const blocks = kept, off = aways;
  kept = spareBlocks; aways = spareAways; spareBlocks = blocks; spareAways = off;
}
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
  if (phase === "shade") { cast.isSkinned ||= its.mesh.layout.at.joints !== undefined; cast.isAlive ||= (held.entry.isAlive ??= isAlive(held.entry)); if (held.entry.own || held.entry.stores?.length) cast.made.add(held.entry); }
  for (let p = 0; p < now.parts.length; p++) {
    const part = now.parts[p];
    if (its.slot >= 0 && (part.look ?? p) !== its.slot) continue;
    lineFor(held.entry.program.id, held.id, its.mesh, part.first, part.count, now.base, from, instances);
    if (phase === "shade") cast.shape = Math.imul(cast.shape ^ its.mesh.vertices.turn, 0x01000193) ^ its.mesh.index.turn;
    tally.triangles += (part.count / 3) * instances; tally.instances += instances; tally.draws++;
  }
}
const cast = { shape: 0, isSkinned: false, isAlive: false, made: new Set() };
const isAlive = (entry) => entry.stores?.some((row) => row.shared) || /\bcamera\.(wind|eye\.w)\b/.test(entry.program.words);
export function turnOf(made) { let turn = 0; for (const entry of made) { turn += entry.own?.turn ?? 0; for (const row of entry.stores ?? []) turn += row.buffer.turn; } return turn; }
function wordOf(first) {
  const turns = rows.turns === null || rows.turns.length * WORDS < rows.data.length ? rows.follow() : rows.turns; let word = 0x811c9dc5 ^ cast.shape;
  for (let at = first; at < made; at += 10) {
    for (let k = 0; k < 9; k++) if (k !== 7) word = Math.imul(word ^ lines[at + k], 0x01000193);
    for (let n = lines[at + 7], end = n + lines[at + 8]; n < end; n++) { const row = seen[n]; word = Math.imul(Math.imul(word ^ row, 0x01000193) ^ turns[row], 0x5bd1e995); word ^= word >>> 15; }
  }
  return word;
}
export function freshen() { for (const held of used) refresh(held.entry, held.kind); }

export function look(view, { variant = "main", isFlat = false, budget = null, only = null, least = 0, coarser = 1 } = {}) {
  const { place, eye, detail = 1 } = view, isShade = variant === "shade", unseen = (view.isMain || view.hides) && !isShade ? HIDDEN | UNSEEN : HIDDEN, out = isShade ? "shade" : "solid";
  const first = made, items = { [out]: null, glass: null };
  let glass = 0;
  const s = spheres.data, sp = spans.data;
  cast.shape = 0; cast.made.clear(); cast.isSkinned = cast.isAlive = false;
  for (const its of ordered) {
    const live = isShade ? its.shading : its.count;
    if (!live || (its.place !== null && its.place !== place)) continue;
    if (isShade && !its.look.kind.shades) continue;
    if (only && !only(its.look.kind)) continue;
    const { mesh } = its, levels = mesh.levels, isDeep = !isShade && its.phase !== "solid", several = levels.length > 1, count = cull(its, live, view, isShade, unseen);
    if (!count) continue;
    if (!isShade && !isDeep) nearFirst(count);
    let begun = many, held = null, left = 0;
    for (let i = 0; i < count; i++) {
      const block = kept[i], b = 4 * block, away = aways[i], r = s[b + 3];
      levelAt[i] = 0;
      let level = 0;
        if (several) { const at = Math.max(least, away - r) * detail * coarser; while (level < levels.length - 1 && at > levels[level].to) level++; if (level && !isDeep) { levelAt[i] = level; left++; continue; } }
      const from = sp[b], wide = sp[b + 1];
      if (isDeep) {
        if (glass === far.length) { const a = new Float32Array(glass * 2), c = new Uint32Array(glass * 2); a.set(far); c.set(farAt); far = a; farAt = c; }
        far[glass] = view.isFlat ? (s[b] - eye[0]) * view.ahead[0] + (s[b + 1] - eye[1]) * view.ahead[1] + (s[b + 2] - eye[2]) * view.ahead[2] : away; farAt[glass] = block; farSet[glass] = its; farLevel[glass] = level; farOrder[glass] = glass; glass++;
        continue;
      }
      room(wide);
      for (let k = 0; k < wide; k++) seen[many++] = from + k;
    }
    for (let turn = 0; ; turn++) {
      if (many > begun) { held ??= entryOf(its, variant, isFlat, budget); put(its, held, turn, begun, many - begun, isShade ? "shade" : "solid"); }
      if (!left) break;
      begun = many;
      for (let i = 0; i < count; i++) {
        if (levelAt[i] !== turn + 1) continue;
        const b = 4 * kept[i], from = sp[b], wide = sp[b + 1];
        room(wide);
        for (let k = 0; k < wide; k++) seen[many++] = from + k;
        left--;
      }
    }
  }
  items[out] = [first / 10, (made - first) / 10];
  if (isShade) { items.word = wordOf(first); items.isSkinned = cast.isSkinned; items.isAlive = cast.isAlive; items.made = [...cast.made]; }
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
export function eachBlock(its, visit) {
  for (let k = 0; k < its.count; k++) { const block = its.blocks[k], b = 4 * block; visit({ flags: spans.data[b + 3], layers: layerOf[block], first: spans.data[b], count: spans.data[b + 1], ball: spheres.data.slice(b, b + 4), near: reach.data[b], far: reach.data[b + 1] }); }
}
export const setCount = () => sets.size;
export { Budget, counts };
