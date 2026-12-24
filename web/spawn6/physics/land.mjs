import { desk, room as numbers, meshOf } from "./engine.mjs";

export const GROUND = 31;
const CELLS = 32, CHUNK = 16, KEPT = 900, SWEEP = 64, DEEP = 8, FACES = [0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5];

export class Land {
  constructor(yard, ground) {
    this.yard = yard;
    this.ground = ground;
    this.tiles = new Map();
    this.parts = new Set();
    this.body = -1;
    this.version = -1;
    this.seen = 0;
    this.seenCells = 0;
    this.tick = 0;
    this.kind = "off";
    this.wet = false;
    this.epoch = 0;
    this.ox = this.oz = 0;
    this.isSide = false;
    this.seenPlates = -1;
  }

  refresh() {
    const { ground } = this;
    this.tick += 1;
    if (ground === null) return;
    const kind = ground.kind;
    if (kind !== this.kind) { this.clear(); this.kind = kind; this.version = -1; }
    if (kind === "off" || (this.version === ground.version && (kind !== "voxel" || this.seenCells === ground.cells?.version) && (kind !== "tilemap" || this.seenPlates === ground.tiles?.version))) return;
    if (kind === "tilemap") { this.refreshPlates(); return; }
    this.ox = this.oz = 0; this.isSide = false;
    const { changed } = ground;
    if (this.version >= 0 && kind === "heightmap") {
      if (changed.length < this.seen) this.clear();
      else for (let i = this.seen; i < changed.length; i++) this.forget(changed[i]);
    } else if (this.version >= 0 && kind === "voxel") {
      if (this.version !== ground.version) this.clear();
      else for (const one of ground.cells.changed.slice(this.cellsAt ?? 0)) { if (one === null) this.clear(); else for (const y of [-1, 0, 1]) for (const z of [-1, 0, 1]) for (const x of [-1, 0, 1]) this.lose(`${Math.floor(one.min[0] / CHUNK) + x},${Math.floor(one.min[1] / CHUNK) + y},${Math.floor(one.min[2] / CHUNK) + z}`); }
    }
    this.seen = changed.length;
    this.version = ground.version;
    this.epoch += 1;
    const ready = ground.ready?.();
    this.cellsAt = ground.cells?.changed.length ?? 0;
    this.seenCells = ground.cells?.version;
    this.wet = kind === "heightmap" && ((ready?.marks.some((m) => m.water !== null) ?? true) || Object.keys(ground.place?.data.fields ?? {}).some((name) => name.startsWith("terrain:water")));
  }

  refreshPlates() {
    const { ground } = this;
    if (this.version !== ground.version) this.clear();
    ground.ready();
    const { tiles } = ground, { changed } = tiles;
    if (this.version === ground.version) { for (let i = this.platesAt; i < changed.length; i++) if (changed[i] === null) this.clear(); else this.lose(changed[i]); }
    this.ox = tiles.isBounded ? tiles.def.width / 2 / tiles.wide : 0;
    this.oz = tiles.isBounded ? tiles.def.height / 2 / tiles.wide : 0;
    this.isSide = tiles.isSide;
    this.platesAt = changed.length;
    this.seenPlates = tiles.version;
    this.version = ground.version;
    this.wet = false;
    this.epoch += 1;
  }

  plates(x, z) {
    const key = `${x},${z}`;
    let tile = this.tiles.get(key);
    if (tile !== undefined) { tile.used = this.tick; return tile; }
    const boxes = this.ground.tiles.solids(x, z), deep = this.isSide ? 2 : 1;
    tile = { x, z, part: 0, used: this.tick };
    this.tiles.set(key, tile);
    if (boxes.length === 0) return tile;
    const from = boxes[0].min, n = numbers(boxes.length * (24 + FACES.length));
    let o = 0;
    for (const { min, max } of boxes) for (let c = 0; c < 8; c++) for (let k = 0; k < 3; k++) n[o++] = k === deep ? (c & (1 << k) ? DEEP : -DEEP) : (c & (1 << k) ? max : min)[k] - from[k];
    for (let b = 0; b < boxes.length; b++) for (const c of FACES) n[o++] = b * 8 + c;
    const shape = desk.engine.yard_mesh(boxes.length * 8, (boxes.length * FACES.length) / 3);
    if (shape > 0) { tile.part = this.part(shape, from[0], this.isSide ? from[1] : 0, this.isSide ? 0 : from[2]); desk.engine.yard_shape_drop(shape); }
    return tile;
  }

  get isBlocky() { return this.kind === "voxel" || this.kind === "tilemap"; }

  along(from, way, most, reach) {
    const pace = this.wide / 2, count = Math.ceil(most / pace);
    for (let i = 0; i <= count; i++) { const t = Math.min(most, i * pace); this.need(from[0] + way[0] * t, from[1] + way[1] * t, from[2] + way[2] * t, reach + 0.1); }
  }

  get wide() { if (this.kind === "tilemap") return this.ground.tiles.wide * this.ground.tiles.size; return this.kind === "voxel" ? CHUNK * this.ground.cells.size : CELLS * this.ground.spacing; }

  lose(key) {
    const tile = this.tiles.get(key);
    if (tile === undefined) return;
    if (tile.part > 0) { desk.engine.yard_part_drop(this.yard, tile.part); this.parts.delete(tile.part - 1); }
    this.tiles.delete(key);
    this.epoch += 1;
  }

  forget({ minX, minZ, maxX, maxZ }) {
    const { wide } = this;
    for (const [key, tile] of this.tiles) if (tile.x * wide <= maxX && (tile.x + 1) * wide >= minX && tile.z * wide <= maxZ && (tile.z + 1) * wide >= minZ) this.lose(key);
  }

  clear() { for (const key of [...this.tiles.keys()]) this.lose(key); }

  holds() {
    if (this.body < 0) { const n = numbers(); n.fill(0, 0, 7); n[6] = 1; this.body = desk.engine.yard_body(this.yard, 0); }
    return this.body;
  }

  part(shape, x, y, z) {
    const body = this.holds(), n = numbers();
    n[0] = x; n[1] = y; n[2] = z; n[3] = n[4] = n[5] = 0; n[6] = 1; n[7] = 0.5; n[8] = 0; n[9] = n[10] = 0;
    const part = desk.engine.yard_part(this.yard, body, shape, GROUND, false);
    if (part > 0) this.parts.add(part - 1);
    return part;
  }

  tile(x, z) {
    if (this.kind === "tilemap") return this.plates(x, z);
    const key = `${x},${z}`;
    let tile = this.tiles.get(key);
    if (tile !== undefined) { tile.used = this.tick; return tile; }
    const { ground, wide } = this, step = ground.spacing, side = CELLS + 1, heights = new Float64Array(side * side);
    let any = false;
    for (let j = 0; j < side; j++) for (let i = 0; i < side; i++) { const h = ground.heightAt(x * wide + j * step, z * wide + i * step); if (h === null) heights[i + j * side] = NaN; else { heights[i + j * side] = h; any = true; } }
    tile = { x, z, heights, part: 0, used: this.tick };
    this.tiles.set(key, tile);
    if (any) {
      numbers(heights.length).set(heights);
      const shape = desk.engine.yard_field(side, side, wide, wide);
      if (shape > 0) { tile.part = this.part(shape, (x + 0.5) * wide, 0, (z + 0.5) * wide); desk.engine.yard_shape_drop(shape); }
    }
    return tile;
  }

  chunk(x, y, z) {
    const key = `${x},${y},${z}`;
    let tile = this.tiles.get(key);
    if (tile !== undefined) { tile.used = this.tick; return tile; }
    const { cells } = this.ground, s = cells.size, points = [], corners = [], mask = new Uint8Array(CHUNK * CHUNK), at = [0, 0, 0], base = [x * CHUNK, y * CHUNK, z * CHUNK];
    for (let axis = 0; axis < 3; axis++) for (const way of [1, -1]) for (let k = 0; k < CHUNK; k++) {
      const u = (axis + 1) % 3, v = (axis + 2) % 3;
      for (let j = 0; j < CHUNK; j++) for (let i = 0; i < CHUNK; i++) {
        at[axis] = base[axis] + k; at[u] = base[u] + i; at[v] = base[v] + j;
        let open = cells.solid(at[0], at[1], at[2]);
        if (open) { at[axis] += way; open = !cells.solid(at[0], at[1], at[2]); }
        mask[i + j * CHUNK] = open ? 1 : 0;
      }
      for (let j = 0; j < CHUNK; j++) for (let i = 0; i < CHUNK; ) {
        if (mask[i + j * CHUNK] === 0) { i += 1; continue; }
        let w = 1, h = 1;
        while (i + w < CHUNK && mask[i + w + j * CHUNK] === 1) w += 1;
        grow: while (j + h < CHUNK) { for (let n = 0; n < w; n++) if (mask[i + n + (j + h) * CHUNK] === 0) break grow; h += 1; }
        for (let b = 0; b < h; b++) mask.fill(0, i + (j + b) * CHUNK, i + w + (j + b) * CHUNK);
        const first = points.length / 3;
        for (const [du, dv] of [[0, 0], [w, 0], [w, h], [0, h]]) { const p = [0, 0, 0]; p[axis] = k + (way > 0 ? 1 : 0); p[u] = i + du; p[v] = j + dv; points.push(p[0] * s, p[1] * s, p[2] * s); }
        corners.push(...(way > 0 ? [0, 1, 2, 0, 2, 3] : [0, 2, 1, 0, 3, 2]).map((n) => first + n));
        i += w;
      }
    }
    tile = { x, y, z, part: 0, used: this.tick };
    this.tiles.set(key, tile);
    if (corners.length > 0) {
      const n = numbers(points.length + corners.length);
      n.set(points); n.set(corners, points.length);
      const shape = desk.engine.yard_mesh(points.length / 3, corners.length / 3);
      if (shape > 0) { tile.part = this.part(shape, base[0] * s, base[1] * s, base[2] * s); desk.engine.yard_shape_drop(shape); }
    }
    return tile;
  }

  need(x, y, z, reach) {
    if (this.kind === "off") return;
    const { wide, ox, oz } = this, f = (v) => Math.floor(v / wide), v = this.isSide ? -y : z, x1 = Math.floor((x + reach) / wide + ox), z1 = Math.floor((v + reach) / wide + oz);
    for (let i = Math.floor((x - reach) / wide + ox); i <= x1; i++) for (let k = Math.floor((v - reach) / wide + oz); k <= z1; k++) {
      if (this.kind === "voxel") for (let j = f(y - reach); j <= f(y + reach); j++) this.chunk(i, j, k);
      else this.tile(i, k);
    }
  }

  under(stand, x, y, z, reach) {
    const { wide, ox, oz } = this, f = Math.floor, v = this.isSide ? -y : z, x0 = f((x - reach) / wide + ox), x1 = f((x + reach) / wide + ox), z0 = f((v - reach) / wide + oz), z1 = f((v + reach) / wide + oz), isVoxel = this.kind === "voxel", y0 = isVoxel ? f((y - reach) / wide) : 0, y1 = isVoxel ? f((y + reach) / wide) : 0;
    if (stand.epoch === this.epoch && stand.x0 === x0 && stand.x1 === x1 && stand.z0 === z0 && stand.z1 === z1 && stand.y0 === y0 && stand.y1 === y1) return;
    stand.epoch = this.epoch; stand.x0 = x0; stand.x1 = x1; stand.y0 = y0; stand.y1 = y1; stand.z0 = z0; stand.z1 = z1;
    this.need(x, y, z, reach);
  }

  ahead(x, y, z, reach) {
    if (this.kind === "off") return false;
    const { wide } = this, n = Math.ceil(reach / wide), cx = Math.floor(x / wide + this.ox), cy = Math.floor(y / wide), cz = Math.floor((this.isSide ? -y : z) / wide + this.oz), tall = this.kind === "voxel" ? 1 : 0;
    for (let ring = 0; ring <= n; ring++) for (let i = -ring; i <= ring; i++) for (let k = -ring; k <= ring; k++) {
      if (Math.max(Math.abs(i), Math.abs(k)) !== ring) continue;
      for (let j = -tall; j <= tall; j++) {
        const tile = this.tiles.get(tall ? `${cx + i},${cy + j},${cz + k}` : `${cx + i},${cz + k}`);
        if (tile === undefined) { if (tall) this.chunk(cx + i, cy + j, cz + k); else this.tile(cx + i, cz + k); return true; }
        tile.used = this.tick;
      }
    }
    return false;
  }

  sweep(stamp) {
    if (this.tick % SWEEP !== 0 || this.tiles.size === 0) return;
    stamp();
    for (const [key, tile] of this.tiles) if (this.tick - tile.used > KEPT) this.lose(key);
  }

  heightAt(x, z) {
    if (this.kind === "off" || this.kind === "tilemap") return null;
    if (this.kind === "voxel") return this.ground.heightAt(x, z);
    const { wide } = this, side = CELLS + 1, i = Math.floor(x / wide), k = Math.floor(z / wide), { heights } = this.tile(i, k);
    const u = Math.min(CELLS - 1e-9, (x - i * wide) / this.ground.spacing), v = Math.min(CELLS - 1e-9, (z - k * wide) / this.ground.spacing), a = Math.floor(u), b = Math.floor(v), s = u - a, t = v - b;
    const h = (p, q) => heights[q + p * side], h00 = h(a, b), h11 = h(a + 1, b + 1), out = s > t ? h00 + (h(a + 1, b) - h00) * s + (h11 - h(a + 1, b)) * t : h00 + (h11 - h(a, b + 1)) * s + (h(a, b + 1) - h00) * t;
    return Number.isNaN(out) ? null : out;
  }

  normalAt(x, z) {
    const d = this.kind === "voxel" ? 0 : 0.1, a = this.heightAt(x - d, z), b = this.heightAt(x + d, z), c = this.heightAt(x, z - d), e = this.heightAt(x, z + d);
    if (d === 0 || a === null || b === null || c === null || e === null) return [0, 1, 0];
    const nx = (a - b) / (2 * d), nz = (c - e) / (2 * d), n = 1 / Math.hypot(nx, 1, nz);
    return [nx * n, n, nz * n];
  }

  ray(from, way, most, radius = 0) {
    if (this.kind === "off") return null;
    if (this.kind === "voxel") return this.throughCells(from, way, most);
    if (this.kind === "tilemap") return this.throughPlates(from, way, most);
    const { ground } = this, over = (t) => { const h = ground.heightAt(from[0] + way[0] * t, from[2] + way[2] * t); return h === null ? Infinity : from[1] + way[1] * t - radius - h; };
    const flat = Math.hypot(way[0], way[2]);
    if (flat < 1e-6) {
      const h = this.heightAt(from[0], from[2]);
      if (h === null || way[1] >= 0) return null;
      const t = from[1] - radius - h;
      return t < 0 || t > most ? null : { distance: t, normal: this.normalAt(from[0], from[2]) };
    }
    let last = 0, high = over(0);
    if (high < 0) return null;
    for (let t = 0; t < most; ) {
      const step = Math.min(most - t, Math.max(ground.spacing * 0.5 / Math.max(flat, 0.2), Number.isFinite(high) ? high * 0.4 : ground.spacing));
      t += step;
      const now = over(t);
      if (now < 0 && high >= 0) {
        let lo = last, hi = t;
        const exact = (s) => { const h = this.heightAt(from[0] + way[0] * s, from[2] + way[2] * s); return h === null ? Infinity : from[1] + way[1] * s - radius - h; };
        for (let k = 0; k < 24; k++) { const mid = (lo + hi) / 2; if (exact(mid) < 0) hi = mid; else lo = mid; }
        return { distance: hi, normal: this.normalAt(from[0] + way[0] * hi, from[2] + way[2] * hi) };
      }
      last = t; high = now;
      if (step <= 0) break;
    }
    return null;
  }

  throughCells(from, way, most) {
    const { cells } = this.ground, s = cells.size, at = from.map((v) => Math.floor(v / s)), step = way.map(Math.sign), next = [0, 1, 2].map((k) => (way[k] === 0 ? Infinity : ((at[k] + (way[k] > 0 ? 1 : 0)) * s - from[k]) / way[k])), wide = way.map((v) => (v === 0 ? Infinity : s / Math.abs(v)));
    if (cells.solid(at[0], at[1], at[2])) return { distance: 0, normal: way.map((v) => -v) };
    for (;;) {
      const k = next[0] < next[1] ? (next[0] < next[2] ? 0 : 2) : next[1] < next[2] ? 1 : 2, t = next[k];
      if (t > most) return null;
      at[k] += step[k]; next[k] += wide[k];
      if (cells.solid(at[0], at[1], at[2])) { const normal = [0, 0, 0]; normal[k] = -step[k]; return { distance: t, normal }; }
    }
  }

  throughPlates(from, way, most) {
    const { tiles } = this.ground, second = this.isSide ? 1 : 2, flip = this.isSide ? -1 : 1, c = tiles.cellAt({ x: from[0], y: from[1], z: from[2] }), at = [c.x, c.y], w = [way[0], way[second] * flip], o = tiles.corner(c.x, c.y), low = [o.x, (this.isSide ? o.y : o.z) * flip], p = [from[0], from[second] * flip], s = tiles.size;
    const next = w.map((v, k) => (v === 0 ? Infinity : (low[k] + (v > 0 ? s : 0) - p[k]) / v)), pace = w.map((v) => (v === 0 ? Infinity : s / Math.abs(v))), solid = () => tiles.isSolid(tiles.at(at[0], at[1]));
    if (solid()) return { distance: 0, normal: way.map((v) => -v) };
    for (;;) {
      const k = next[0] < next[1] ? 0 : 1, t = next[k];
      if (!(t <= most)) return null;
      at[k] += Math.sign(w[k]); next[k] += pace[k];
      if (solid()) { const normal = [0, 0, 0]; normal[k === 0 ? 0 : second] = -Math.sign(way[k === 0 ? 0 : second]); return { distance: t, normal }; }
    }
  }

  inside(x, y, z) {
    if (this.kind === "off") return false;
    if (this.kind === "tilemap") { const { tiles } = this.ground, c = tiles.cellAt({ x, y, z }); return tiles.isSolid(tiles.at(c.x, c.y)); }
    if (this.kind === "voxel") { const s = this.ground.cells.size; return this.ground.cells.solid(Math.floor(x / s), Math.floor(y / s), Math.floor(z / s)); }
    const h = this.heightAt(x, z);
    return h !== null && y < h;
  }
}
