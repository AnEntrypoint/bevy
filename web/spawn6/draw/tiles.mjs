import { Texture } from "./gpu.mjs";
import { simplex2 } from "../builtin/noise.mjs";

export const LEVELS = 7, WIDE = 256, STEP = 16, ACROSS = WIDE / STEP, CELL = 0.5, REACH = 36, COVER_LEVELS = 4, MOST_SHARED = 32, MOST_MATERIALS = 16, STOREYS = 2, STOREY_LEVELS = 2;
const LOWEST = -1e9, CHANNELS = 4, HALF = ACROSS / 2;
export const cellAt = (level) => CELL * 2 ** level;
export const tileWide = (level) => STEP * cellAt(level);
export const storeyLayer = (level, storey) => (storey ? 3 + (storey - 1) * STOREY_LEVELS + level : level);
export const coverLayer = (level, storey) => (storey ? COVER_LEVELS + (storey - 1) * STOREY_LEVELS + level : level);
const wrap = (value, size) => ((value % size) + size) % size;
const slotOf = (ix, iz) => wrap(iz, ACROSS) * ACROSS + wrap(ix, ACROSS);

const CURVE = new Uint8Array(4097);
for (let i = 0; i <= 4096; i++) { const v = i / 4096; CURVE[i] = Math.round(255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055)); }
export const byteOf = (v) => CURVE[v <= 0 ? 0 : v >= 1 ? 4096 : Math.round(v * 4096)];

export function drifted(colour, x, z, macro, seed, out) {
  const { scale, hue, value } = macro;
  let [r, g, b] = colour;
  if (value) { const k = 1 + value * simplex2({ x, z, frequency: 1 / scale, seed: seed + 11 }); r *= k; g *= k; b *= k; }
  if (hue) {
    const turn = (hue * Math.PI / 180) * simplex2({ x, z, frequency: 1 / scale, seed: seed + 23 }), c = Math.cos(turn), s = Math.sin(turn) * 0.57735, m = (1 - c) / 3, r0 = r, g0 = g, b0 = b;
    r = r0 * (c + m) + g0 * (m - s) + b0 * (m + s); g = r0 * (m + s) + g0 * (c + m) + b0 * (m - s); b = r0 * (m - s) + g0 * (m + s) + b0 * (c + m);
  }
  out[0] = r; out[1] = g; out[2] = b;
  return out;
}

export class Field {
  constructor(source) {
    this.source = source; this.version = 0; this.jobs = null; this.levels = [];
    const isPicked = source.materials > MOST_SHARED, groups = isPicked ? 2 : Math.max(1, Math.ceil(source.materials / CHANNELS)), sheets = Math.ceil(source.covers / CHANNELS), storeys = sheets ? source.storeys ?? 0 : 0;
    this.groups = groups; this.sheets = sheets; this.isPicked = isPicked; this.storeys = storeys; this.isBare = source.isBare === true; this.first = source.first ?? 0; this.many = source.levels ?? LEVELS; this.covered = Math.min(COVER_LEVELS, this.many);
    this.tall = new Texture({ wide: WIDE, high: WIDE, layers: source.layers ?? LEVELS, format: "r32float" });
    this.shares = this.isBare ? null : new Texture({ wide: WIDE, high: WIDE, layers: Math.max(2, LEVELS * groups) });
    this.tint = this.isBare ? null : new Texture({ wide: WIDE, high: WIDE, layers: LEVELS, format: "rgba8unorm-srgb" });
    this.cover = sheets ? new Texture({ wide: WIDE, high: WIDE, layers: Math.max(2, (COVER_LEVELS + storeys * STOREY_LEVELS) * sheets) }) : null;
    for (let k = 0; k < this.many; k++) this.levels.push({
      level: k, box: null, want: null, strip: null, dirty: new Map(), heights: new Float32Array(WIDE * WIDE), floors: k < STOREY_LEVELS ? 1 + storeys : 1,
      low: new Float32Array(ACROSS * ACROSS * (1 + storeys)), high: new Float32Array(ACROSS * ACROSS * (1 + storeys)), most: k < this.covered ? new Uint8Array(ACROSS * ACROSS * Math.max(1, source.covers) * (1 + storeys)) : null,
    });
    this.scratch = { tall: Array.from({ length: 1 + storeys }, () => new Float32Array(STEP * STEP)), shares: Array.from({ length: groups }, () => new Uint8Array(STEP * STEP * 4)), tint: new Uint8Array(STEP * STEP * 4), cover: Array.from({ length: sheets * (1 + storeys) }, () => new Uint8Array(STEP * STEP * 4)) };
    this.now = { height: 0, hole: false, shares: new Float32Array(Math.max(1, source.materials)), heights: new Float32Array(1 + storeys), covers: new Float32Array(Math.max(1, source.covers) * (1 + storeys)), tint: [1, 1, 1] };
  }

  aim(x, z) {
    for (const its of this.levels) {
      const size = tileWide(its.level), cx = Math.round(x / size), cz = Math.round(z / size), had = its.want;
      if (had && had[0] === cx - HALF && had[1] === cz - HALF) continue;
      its.want = [cx - HALF, cz - HALF, cx + HALF, cz + HALF];
      const { box, want } = its;
      if (box) { const next = [Math.max(box[0], want[0]), Math.max(box[1], want[1]), Math.min(box[2], want[2]), Math.min(box[3], want[3])]; its.box = next[2] > next[0] && next[3] > next[1] ? next : null; }
      if (this.job?.its === its) this.job = null;
      for (const [key, [ix, iz]] of its.dirty) if (!this.holds(its, ix, iz)) its.dirty.delete(key);
      this.version++;
    }
  }
  holds({ box }, ix, iz) { return box !== null && ix >= box[0] && ix < box[2] && iz >= box[1] && iz < box[3]; }
  usable(level, ix, iz) { const box = this.levels[level]?.box; return Boolean(box) && ix > box[0] && iz > box[1] && ix + 2 <= box[2] && iz + 2 <= box[3]; }

  spoil({ minX, minZ, maxX, maxZ }) {
    for (const its of this.levels) {
      if (this.job?.its === its) this.job = null;
      if (!its.box) continue;
      const size = tileWide(its.level), more = cellAt(its.level), x0 = Math.max(its.box[0], Math.floor((minX - more) / size)), x1 = Math.min(its.box[2] - 1, Math.floor((maxX + more) / size)), z0 = Math.max(its.box[1], Math.floor((minZ - more) / size)), z1 = Math.min(its.box[3] - 1, Math.floor((maxZ + more) / size));
      for (let iz = z0; iz <= z1; iz++) for (let ix = x0; ix <= x1; ix++) its.dirty.set(ix + "," + iz, [ix, iz]);
    }
  }

  next() {
    let best = null, least = Infinity;
    for (const its of this.levels) if (its.dirty.size) {
      const middle = (its.want[0] + its.want[2]) / 2, across = (its.want[1] + its.want[3]) / 2;
      for (const [key, [ix, iz]] of its.dirty) { const far = Math.hypot(ix + 0.5 - middle, iz + 0.5 - across) * tileWide(its.level); if (far < least) { least = far; best = { its, key, tiles: [[ix, iz]], after: null }; } }
    }
    if (best) { best.its.dirty.delete(best.key); return best; }
    let grow = null; least = Infinity;
    for (let k = this.levels.length - 1; k >= 0; k--) {
      const its = this.levels[k], { want } = its, cx = want[0] + HALF, cz = want[1] + HALF, box = its.box ?? [cx, cz, cx, cz];
      const sides = [[cx - box[0], box[0] > want[0], 0], [cz - box[1], box[1] > want[1], 1], [box[2] - cx, box[2] < want[2], 2], [box[3] - cz, box[3] < want[3], 3]];
      for (const [out, isOpen, side] of sides) if (isOpen && out < least) { least = out; grow = { its, box, side }; }
    }
    if (!grow) return null;
    const { its, box, side } = grow, after = box.slice(), tiles = [];
    after[side] += side < 2 ? -1 : 1;
    const at = side < 2 ? after[side] : box[side];
    if (side % 2 === 0) for (let iz = box[1]; iz < box[3]; iz++) tiles.push([at, iz]); else for (let ix = box[0]; ix < box[2]; ix++) tiles.push([ix, at]);
    return { its, tiles, after };
  }

  step(budget) {
    while (budget.has()) {
      this.job ??= this.next();
      const { job } = this;
      if (!job) return false;
      if (!job.tiles.length) { if (job.after) job.its.box = job.after; this.job = null; this.version++; continue; }
      job.turn ??= this.lay(job.its, ...job.tiles[0]);
      if (job.turn.next().done) { job.tiles.shift(); job.turn = null; }
    }
    return true;
  }
  get owes() { return this.job !== null && this.job !== undefined || this.levels.some((its) => its.dirty.size > 0 || !its.box || its.box.some((v, i) => v !== its.want[i])); }

  *lay(its, ix, iz) {
    const { source, scratch, now, groups, sheets, isPicked, isBare } = this, { level, floors } = its, cell = cellAt(level), seat = slotOf(ix, iz), x0 = wrap(ix, ACROSS) * STEP, z0 = wrap(iz, ACROSS) * STEP, { covers } = source, isCovered = level < this.covered && sheets > 0, room = Math.max(1, covers);
    const low = new Float32Array(floors).fill(Infinity), high = new Float32Array(floors).fill(-Infinity), most = isCovered ? new Uint8Array(room * floors) : null;
    for (let row = 0; row < STEP; row++) {
      for (let col = 0; col < STEP; col++) {
        const at = row * STEP + col;
        source.read((ix * STEP + col + this.first) * cell, (iz * STEP + row + this.first) * cell, now, isCovered);
        for (let s = 0; s < floors; s++) {
          const h = s ? now.heights[s] : now.height;
          scratch.tall[s][at] = h;
          if (h > LOWEST) { if (h < low[s]) low[s] = h; if (h > high[s]) high[s] = h; }
          if (isCovered) for (let c = 0; c < sheets * CHANNELS; c++) { const v = c < covers ? Math.round(255 * Math.min(1, Math.max(0, now.covers[s * covers + c]))) : 0; scratch.cover[s * sheets + (c >> 2)][4 * at + (c & 3)] = v; if (c < covers && v > most[s * room + c]) most[s * room + c] = v; }
        }
        if (isBare) continue;
        if (isPicked) this.pick(at); else for (let m = 0; m < groups * CHANNELS; m++) scratch.shares[m >> 2][4 * at + (m & 3)] = Math.round(255 * (now.shares[m] ?? 0));
        for (let c = 0; c < 3; c++) scratch.tint[4 * at + c] = byteOf(now.tint[c]);
        scratch.tint[4 * at + 3] = now.hole ? 0 : 255;
      }
      yield;
    }
    for (let row = 0; row < STEP; row++) its.heights.set(scratch.tall[0].subarray(row * STEP, (row + 1) * STEP), (z0 + row) * WIDE + x0);
    const area = { x: x0, y: z0, wide: STEP, high: STEP, rows: STEP, row: STEP * 4 };
    for (let s = 0; s < floors; s++) {
      const floor = s * ACROSS * ACROSS + seat;
      its.low[floor] = low[s]; its.high[floor] = high[s];
      if (isCovered) its.most.set(most.subarray(s * room, (s + 1) * room), floor * room);
      this.tall.write(scratch.tall[s], { ...area, z: storeyLayer(level, s) });
      if (isCovered) for (let g = 0; g < sheets; g++) this.cover.write(scratch.cover[s * sheets + g], { ...area, z: coverLayer(level, s) * sheets + g });
    }
    if (!isBare) { for (let g = 0; g < groups; g++) this.shares.write(scratch.shares[g], { ...area, z: level * groups + g }); this.tint.write(scratch.tint, { ...area, z: level }); }
    this.version++;
  }
  pick(at) {
    const { now, scratch } = this, [names, weights] = scratch.shares, from = 4 * at;
    let many = 0, upper = 0;
    for (let k = 0; k < 4; k++) names[from + k] = weights[from + k] = 0;
    for (let m = 0; m < now.shares.length && many < 3; m++) if (now.shares[m] > 0) { names[from + many] = m & 255; weights[from + many] = Math.round(255 * now.shares[m]); upper |= (m >> 8) << (2 * many); many++; }
    names[from + 3] = upper;
  }

  reaches(level, ix, iz, out, storey = 0) { const its = this.levels[level]; if (storey >= its.floors || !this.holds(its, ix, iz)) return false; const seat = storey * ACROSS * ACROSS + slotOf(ix, iz); out[0] = its.low[seat]; out[1] = its.high[seat]; return out[0] <= out[1]; }
  grows(level, ix, iz, cover, storey = 0) { const its = this.levels[level]; return storey < its.floors && this.holds(its, ix, iz) && its.most[(storey * ACROSS * ACROSS + slotOf(ix, iz)) * Math.max(1, this.source.covers) + cover] > 0; }
  heightAt(x, z) {
    for (const its of this.levels) {
      const { box, level } = its, size = tileWide(level), cell = cellAt(level);
      if (!box || x < box[0] * size || z < box[1] * size || x >= box[2] * size - cell || z >= box[3] * size - cell) continue;
      const read = (i, k) => its.heights[wrap(k, WIDE) * WIDE + wrap(i, WIDE)];
      if (this.first) { const h = read(Math.floor(x / cell), Math.floor(z / cell)); return h > LOWEST ? h : null; }
      const u = x / cell, v = z / cell, i = Math.floor(u), k = Math.floor(v), s = u - i, t = v - k;
      return (read(i, k) * (1 - s) + read(i + 1, k) * s) * (1 - t) + (read(i, k + 1) * (1 - s) + read(i + 1, k + 1) * s) * t;
    }
    return null;
  }
  windows(out, from) {
    for (let k = 0; k < LEVELS; k++) {
      const box = this.levels[k]?.box, size = tileWide(k), rim = 2 * cellAt(k), at = from + 4 * k;
      if (!box) { out[at] = out[at + 1] = 1; out[at + 2] = out[at + 3] = 0; continue; }
      out[at] = box[0] * size + rim; out[at + 1] = box[1] * size + rim; out[at + 2] = box[2] * size - rim; out[at + 3] = box[3] * size - rim;
    }
  }
  holdsAround(tiles) { return this.levels.every(({ box, want }) => box && want && [0, 1, 2, 3].every((side) => Math.abs(box[side] - (want[side % 2] + HALF)) >= tiles)); }
  drop() { this.tall.drop(); this.shares?.drop(); this.tint?.drop(); this.cover?.drop(); this.levels.length = 0; }
}
export { LOWEST };

export function gridShape() {
  const positions = [], indices = [], side = STEP + 1;
  for (let k = 0; k < side; k++) for (let i = 0; i < side; i++) positions.push(i / STEP, 0, k / STEP);
  for (let k = 0; k < STEP; k++) for (let i = 0; i < STEP; i++) { const a = k * side + i, b = a + 1, c = a + side, d = c + 1; if ((i + k) & 1) indices.push(a, c, b, b, c, d); else indices.push(a, c, d, a, d, b); }
  const edge = (from, step) => {
    for (let n = 0; n < side; n++) { const at = 3 * (from + n * step); positions.push(positions[at], 1, positions[at + 2]); }
    const under = positions.length / 3 - side;
    for (let n = 0; n < STEP; n++) { const a = from + n * step, b = a + step, c = under + n, d = c + 1; indices.push(a, b, c, b, d, c); }
  };
  edge(0, 1); edge(side * STEP + STEP, -1); edge(side * STEP, -side); edge(STEP, side);
  const normals = new Float32Array(positions.length);
  for (let i = 1; i < normals.length; i += 3) normals[i] = 1;
  return { positions: new Float32Array(positions), normals, indices: new Uint32Array(indices), box: { min: [0, 0, 0], max: [1, 1, 1] } };
}

export function selectTiles({ top, x, z, far, near = (level) => REACH * 2 ** level, size = tileWide, usable }, out) {
  const away = (level, ix, iz) => { const s = size(level), dx = Math.max(ix * s - x, 0, x - (ix + 1) * s), dz = Math.max(iz * s - z, 0, z - (iz + 1) * s); return Math.hypot(dx, dz); };
  const visit = (level, ix, iz) => {
    if (away(level, ix, iz) > far) return true;
    if (level > 0 && away(level, ix, iz) < near(level - 1)) {
      const from = out.length;
      let isWhole = true;
      for (let n = 0; n < 4; n++) isWhole = visit(level - 1, 2 * ix + (n & 1), 2 * iz + (n >> 1)) && isWhole;
      if (isWhole) return true;
      if (!usable(level, ix, iz)) return false;
      out.length = from;
    }
    if (!usable(level, ix, iz)) return false;
    out.push(level, ix, iz);
    return true;
  };
  out.length = 0;
  const s = size(top), x0 = Math.floor((x - far) / s), x1 = Math.floor((x + far) / s), z0 = Math.floor((z - far) / s), z1 = Math.floor((z + far) / s);
  let isWhole = true;
  for (let iz = z0; iz <= z1; iz++) for (let ix = x0; ix <= x1; ix++) isWhole = visit(top, ix, iz) && isWhole;
  return isWhole;
}

export const BRICK = 32;
const PAD = BRICK + 2, at3 = (x, y, z) => ((y + 1) * PAD + z + 1) * PAD + x + 1;
const WAYS = [[1, 0, 0, 2, 1], [-1, 0, 0, 2, 1], [0, 1, 0, 0, 2], [0, -1, 0, 0, 2], [0, 0, 1, 0, 1], [0, 0, -1, 0, 1]];

export function* readBrick(cells, bx, by, bz, step) {
  const out = new Int16Array(PAD * PAD * PAD), size = cells.size, { min, max } = cells.range, { module } = step > 1 ? cells.ground.ready() : {}, { ctx } = cells.ground, { slice } = cells, chunkWide = 16;
  const isCoarse = step > 1 && module?.materialAt;
  let any = false;
  for (let y = -1; y <= BRICK; y++) {
    const wy = (by * BRICK + y) * step;
    if (slice?.axis === 1 && wy !== slice.cell) continue;
    if ((wy + step) * size > min && wy * size < max) for (let z = -1; z <= BRICK; z++) {
      const wz = (bz * BRICK + z) * step;
      if (slice?.axis === 2 && wz !== slice.cell) continue;
      let held = null, heldAt = NaN;
      for (let x = -1; x <= BRICK; x++) {
        if (step > 1 && (x < 0 || z < 0 || x === BRICK || z === BRICK)) continue;
        const wx = (bx * BRICK + x) * step;
        let id = 0;
        if (isCoarse) {
          ctx.x = (wx + step / 2) * size; ctx.y = (wy + step / 2) * size; ctx.z = (wz + step / 2) * size;
          const name = module.materialAt(ctx);
          id = name === "air" || name === null || name === undefined ? 0 : cells.idOf(name);
          const cx = Math.floor(wx / chunkWide), cy = Math.floor(wy / chunkWide), cz = Math.floor(wz / chunkWide);
          if (cells.edits?.[cx + "," + cy + "," + cz]) id = cells.idOf(cells.get(wx, wy, wz));
        } else if (wy * size >= min && wy * size < max) {
          const cx = Math.floor(wx / chunkWide);
          if (cx !== heldAt) { held = cells.chunk(cx, Math.floor(wy / chunkWide), Math.floor(wz / chunkWide)); heldAt = cx; }
          id = held[(wrap(wy, chunkWide) * chunkWide + wrap(wz, chunkWide)) * chunkWide + wrap(wx, chunkWide)];
        }
        if (id) { out[at3(x, y, z)] = id; any = true; }
      }
    }
    if (y % 4 === 0) yield;
  }
  return any ? out : null;
}

export function* meshBrick(brick, size, facts, { only = null, grown = null } = {}) {
  const slots = new Map(), mask = new Int32Array(BRICK * BRICK), shade = new Int32Array(BRICK * BRICK), pos = [0, 0, 0];
  const slotFor = (key) => { let its = slots.get(key); if (!its) slots.set(key, (its = { positions: [], normals: [], uvs: [], what: [], indices: [], force: 0 })); return its; };
  const blocks = (id) => id !== 0 && !facts[id].isClear, hides = (id) => blocks(id) && !facts[id].inset, above = PAD * PAD;
  for (let way = 0; way < 6; way++) {
    const [dx, dy, dz, u, v] = WAYS[way], axis = dx ? 0 : dy ? 1 : 2, sign = dx + dy + dz, step = [1, PAD * PAD, PAD], du = step[u], dv = step[v], out = sign * step[axis];
    for (let layer = 0; layer < BRICK; layer++) {
      let any = false;
      pos[axis] = layer;
      for (let b = 0; b < BRICK; b++) for (let a = 0; a < BRICK; a++) {
        pos[u] = a; pos[v] = b;
        const here = at3(pos[0], pos[1], pos[2]), id = brick[here], over = brick[here + out], n = b * BRICK + a;
        mask[n] = 0;
        if (!id) continue;
        const its = facts[id];
        if (its.isShaped || (only && !only(its))) continue;
        if (hides(over) && !(its.inset && way === 2) || (over === id && !its.isCut) || (its.isLiquid && facts[over]?.isLiquid)) continue;
        const front = here + out, ao = (s, t) => { const p = blocks(brick[front + s * du]) ? 1 : 0, q = blocks(brick[front + t * dv]) ? 1 : 0; return p && q ? 0 : 3 - p - q - (blocks(brick[front + s * du + t * dv]) ? 1 : 0); };
        const isLow = its.inset > 0 && way !== 3 && brick[here + above] !== id && !(its.isLiquid && facts[brick[here + above]]?.isLiquid), dark = its.isClear ? 255 : ao(-1, -1) | (ao(1, -1) << 2) | (ao(1, 1) << 4) | (ao(-1, 1) << 6);
        mask[n] = id; shade[n] = dark | (isLow ? 256 : 0); any = true;
        if (grown && its.growsOn?.[way]) grown(id, way, pos[0], pos[1], pos[2], dark);
      }
      if (!any) continue;
      for (let b = 0; b < BRICK; b++) for (let a = 0; a < BRICK; a++) {
        const n = b * BRICK + a, id = mask[n], dark = shade[n];
        if (!id) continue;
        let wide = 1, high = 1;
        const flat = dark & 255, isEven = flat === 255 || flat === 0 || flat === 0x55 || flat === 0xaa;
        if (isEven && !facts[id].isAlone) {
          while (a + wide < BRICK && mask[n + wide] === id && shade[n + wide] === dark) wide++;
          grow: while (b + high < BRICK) { for (let k = 0; k < wide; k++) { const m = n + high * BRICK + k; if (mask[m] !== id || shade[m] !== dark) break grow; } high++; }
        }
        for (let y = 0; y < high; y++) mask.fill(0, n + y * BRICK, n + y * BRICK + wide);
        const its = facts[id], to = slotFor(its.slot), base = to.positions.length / 3, plane = layer + (sign > 0 ? 1 - (way === 2 ? its.inset : 0) : 0), ao = [dark & 3, (dark >> 2) & 3, (dark >> 4) & 3, (dark >> 6) & 3];
        if (its.force > to.force) to.force = its.force;
        for (let c = 0; c < 4; c++) {
          const p = [0, 0, 0], s = a + (c === 1 || c === 2 ? wide : 0), t = b + (c > 1 ? high - (axis !== 1 && dark & 256 ? its.inset : 0) : 0);
          p[axis] = plane; p[u] = s; p[v] = t;
          to.positions.push(p[0] * size, p[1] * size, p[2] * size); to.normals.push(dx, dy, dz); to.uvs.push(s * size, t * size); to.what.push(id, ao[c] / 3);
        }
        const isTurned = ao[0] + ao[2] < ao[1] + ao[3], ways = isTurned ? [1, 2, 3, 1, 3, 0] : [0, 1, 2, 0, 2, 3], flips = way === 5 || (sign > 0 && way !== 4);
        for (let k = 0; k < 6; k += 3) to.indices.push(base + ways[k], base + ways[k + (flips ? 2 : 1)], base + ways[k + (flips ? 1 : 2)]);
      }
      if (layer % 8 === 7) yield;
    }
    yield;
  }
  return slots;
}

export function* smoothBrick(brick, size, facts) {
  const slots = new Map(), side = BRICK + 1, seats = new Int32Array(side * side * side).fill(-1), points = [], ways = [], ids = [], full = (x, y, z) => { const id = brick[at3(x, y, z)]; return id !== 0 && !facts[id].isClear ? id : 0; };
  for (let y = -1; y < BRICK; y++) {
    for (let z = -1; z < BRICK; z++) for (let x = -1; x < BRICK; x++) {
      let many = 0, sx = 0, sy = 0, sz = 0, nx = 0, ny = 0, nz = 0, top = 0, crossings = 0;
      for (let c = 0; c < 8; c++) { const i = c & 1, j = (c >> 1) & 1, k = c >> 2, id = full(x + i, y + j, z + k); if (id) { many++; nx -= i - 0.5; ny -= j - 0.5; nz -= k - 0.5; if (!top || j) top = id; } }
      if (many === 0 || many === 8) continue;
      for (let c = 0; c < 8; c++) for (let axis = 0; axis < 3; axis++) if (!((c >> axis) & 1)) {
        const d = c | (1 << axis), p = full(x + (c & 1), y + ((c >> 1) & 1), z + (c >> 2)) !== 0, q = full(x + (d & 1), y + ((d >> 1) & 1), z + (d >> 2)) !== 0;
        if (p !== q) { crossings++; sx += ((c & 1) + (d & 1)) / 2; sy += (((c >> 1) & 1) + ((d >> 1) & 1)) / 2; sz += ((c >> 2) + (d >> 2)) / 2; }
      }
      const long = Math.hypot(nx, ny, nz) || 1;
      seats[((y + 1) * side + z + 1) * side + x + 1] = points.length / 3;
      points.push((x + 0.5 + sx / crossings) * size, (y + 0.5 + sy / crossings) * size, (z + 0.5 + sz / crossings) * size); ways.push(nx / long, ny / long, nz / long); ids.push(top);
    }
    if (y % 4 === 0) yield;
  }
  const seat = (x, y, z) => seats[((y + 1) * side + z + 1) * side + x + 1], steps = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
  for (let y = 0; y < BRICK; y++) {
    for (let z = 0; z < BRICK; z++) for (let x = 0; x < BRICK; x++) for (let axis = 0; axis < 3; axis++) {
      const [ax, ay, az] = steps[axis], here = full(x, y, z), before = full(x - ax, y - ay, z - az);
      if (Boolean(here) === Boolean(before)) continue;
      const [bx, by, bz] = steps[(axis + 1) % 3], [cx, cy, cz] = steps[(axis + 2) % 3], ring = [seat(x - 1, y - 1, z - 1)], id = here || before, key = facts[id].slot;
      const ox = x - 1, oy = y - 1, oz = z - 1, put = (s, t) => seat(ox + bx * s + cx * t, oy + by * s + cy * t, oz + bz * s + cz * t);
      ring[1] = put(1, 0); ring[2] = put(1, 1); ring[3] = put(0, 1);
      if (ring.some((v) => v < 0)) continue;
      let its = slots.get(key);
      if (!its) slots.set(key, (its = { positions: [], normals: [], uvs: [], what: [], indices: [], seen: new Map() }));
      const own = ring.map((v) => { const name = v * 1024 + id; let n = its.seen.get(name); if (n === undefined) { n = its.positions.length / 3; its.seen.set(name, n); for (let c = 0; c < 3; c++) { its.positions.push(points[3 * v + c]); its.normals.push(ways[3 * v + c]); } its.uvs.push(points[3 * v], points[3 * v + 2]); its.what.push(id, 1); } return n; });
      if (before) its.indices.push(own[0], own[1], own[2], own[0], own[2], own[3]); else its.indices.push(own[0], own[2], own[1], own[0], own[3], own[2]);
    }
    if (y % 4 === 0) yield;
  }
  return slots;
}

export function joinSlots(a, b) {
  for (const [slot, its] of b) {
    const had = a.get(slot);
    if (!had) { a.set(slot, its); continue; }
    const base = had.positions.length / 3;
    for (const name of ["positions", "normals", "uvs", "what"]) for (const v of its[name]) had[name].push(v);
    for (const i of its.indices) had.indices.push(base + i);
    had.force = Math.max(had.force ?? 0, its.force ?? 0);
  }
  return a;
}

export function shapesOf(slots, colourOf = null) {
  const order = [...slots.keys()].sort((a, b) => a - b), total = { positions: 0, indices: 0 };
  for (const its of slots.values()) { total.positions += its.positions.length; total.indices += its.indices.length; }
  if (!total.indices) return null;
  const many = total.positions / 3, shape = { positions: new Float32Array(total.positions), normals: new Float32Array(total.positions), uvs: new Float32Array(2 * many), extra: { what: { data: new Float32Array(2 * many), size: 2 } }, indices: new Uint32Array(total.indices), parts: [] };
  if (colourOf) shape.colours = new Float32Array(4 * many);
  let v = 0, n = 0;
  for (const slot of order) {
    const its = slots.get(slot);
    shape.positions.set(its.positions, 3 * v); shape.normals.set(its.normals, 3 * v); shape.uvs.set(its.uvs, 2 * v); shape.extra.what.data.set(its.what, 2 * v);
    if (colourOf) for (let i = 0; i < its.what.length; i += 2) shape.colours.set(colourOf(its.what[i]), 4 * v + 2 * i);
    for (let i = 0; i < its.indices.length; i++) shape.indices[n + i] = its.indices[i] + v;
    shape.parts.push({ first: n, count: its.indices.length, look: slot, force: its.force ?? 0 });
    v += its.positions.length / 3; n += its.indices.length;
  }
  return shape;
}
