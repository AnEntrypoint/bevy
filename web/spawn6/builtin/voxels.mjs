import { hashOf, mixed } from "../world/value.mjs";
import { simplex3 } from "./noise.mjs";

const xyz = (p) => (Array.isArray(p) ? p : [p.x, p.y, p.z]).map(Math.round);
const free = (p) => (Array.isArray(p) ? p : [p.x, p.y, p.z]);
const weighted = (ids, weights) => {
  const all = ids.map((_, i) => weights?.[i] ?? 1), sum = all.reduce((a, b) => a + b, 0);
  return (t) => {
    let left = t * sum;
    for (let i = 0; i < ids.length; i++) if ((left -= all[i]) < 0) return ids[i];
    return ids[ids.length - 1];
  };
};

export const material = (id) => ({ pick: () => id });
export const checker = (a, b) => ({ pick: (x, y, z) => ((x + y + z) & 1 ? b : a) });
export const random = (ids, weights) => { const from = weighted(ids, weights); return { pick: (x, y, z) => from(mixed(x, y, z) / 4294967296) }; };
export const noise = (ids, { scale = 8, seed = 0, weights } = {}) => {
  const from = weighted(ids, weights), s = typeof seed === "string" ? hashOf(seed) : seed;
  return { pick: (x, y, z) => from(Math.min(0.999999, Math.max(0, simplex3({ x, y, z, frequency: 1 / scale, seed: s }) * 0.5 + 0.5))) };
};

const SPIN = { x: (a, h, b) => [h, a, b], y: (a, h, b) => [a, h, b], z: (a, h, b) => [a, b, h] };
const KEY = 4096, HALF = 2048;
const keyOf = (x, y, z) => ((x + HALF) * KEY + (y + HALF)) * KEY + (z + HALF);
const cellOf = (key) => [Math.floor(key / (KEY * KEY)) - HALF, (Math.floor(key / KEY) % KEY) - HALF, (key % KEY) - HALF];

class VoxelPart {
  constructor() { this.cells = new Map(); }

  put(x, y, z, m) {
    if (Math.max(Math.abs(x), Math.abs(y), Math.abs(z)) >= HALF) throw new Error(`a voxel part ends at ${HALF} cells from its origin`);
    const id = typeof m === "string" || m === null ? m : m.pick(x, y, z);
    this.cells.set(keyOf(x, y, z), id);
  }

  each(from, to, inside, m) {
    const a = from.map(Math.floor), b = to.map(Math.ceil);
    for (let x = Math.min(a[0], b[0]); x <= Math.max(a[0], b[0]); x++) for (let y = Math.min(a[1], b[1]); y <= Math.max(a[1], b[1]); y++) for (let z = Math.min(a[2], b[2]); z <= Math.max(a[2], b[2]); z++) if (inside(x, y, z)) this.put(x, y, z, m);
    return this;
  }

  set({ x, y, z, material: m }) { this.put(Math.round(x), Math.round(y), Math.round(z), m); return this; }
  fill({ from, to, material: m }) { return this.each(xyz(from), xyz(to), () => true, m); }

  hollowBox({ from, to, material: m }) {
    const a = xyz(from), b = xyz(to), edge = (v, i) => v === a[i] || v === b[i];
    return this.each(a, b, (x, y, z) => edge(x, 0) || edge(y, 1) || edge(z, 2), m);
  }

  sphere({ center, radius, material: m, filled = true }) {
    const c = free(center), r = radius + 0.001;
    return this.each(c.map((v) => v - radius), c.map((v) => v + radius), (x, y, z) => { const d = Math.hypot(x - c[0], y - c[1], z - c[2]); return d <= r && (filled || d > radius - 1); }, m);
  }

  round(base, height, axis, reach, m, inside) {
    const c = free(base), turn = SPIN[axis];
    if (!turn) throw new Error(`no axis ${axis}`);
    const R = Math.ceil(reach);
    for (let h = 0; h < Math.round(height); h++) for (let a = -R; a <= R; a++) for (let b = -R; b <= R; b++) {
      if (!inside(a, h, b)) continue;
      const [x, y, z] = turn(a, h, b);
      this.put(Math.round(c[0]) + x, Math.round(c[1]) + y, Math.round(c[2]) + z, m);
    }
    return this;
  }

  cylinder({ base, radius, height, axis = "y", material: m, filled = true }) {
    return this.round(base, height, axis, radius, m, (a, h, b) => { const d = Math.hypot(a, b); return d <= radius + 0.001 && (filled || d > radius - 1); });
  }

  cone({ base, radius, height, axis = "y", material: m, filled = true }) {
    return this.round(base, height, axis, radius, m, (a, h, b) => { const d = Math.hypot(a, b), r = radius * (1 - h / height); return d <= r + 0.001 && (filled || d > r - 1); });
  }

  pyramid({ base, size, height = Math.ceil(size / 2), material: m, filled = true }) {
    return this.round(base, height, "y", size / 2, m, (a, h, b) => { const d = Math.max(Math.abs(a), Math.abs(b)), r = (size / 2) * (1 - h / height); return d <= r && (filled || d > r - 1); });
  }

  torus({ center, majorRadius, minorRadius, axis = "y", material: m, filled = true }) {
    const c = free(center).map(Math.round), R = Math.ceil(majorRadius + minorRadius), H = Math.ceil(minorRadius), turn = SPIN[axis];
    if (!turn) throw new Error(`no axis ${axis}`);
    for (let h = -H; h <= H; h++) for (let a = -R; a <= R; a++) for (let b = -R; b <= R; b++) {
      const d = Math.hypot(Math.hypot(a, b) - majorRadius, h);
      if (d > minorRadius + 0.001 || (!filled && d <= minorRadius - 1)) continue;
      const [x, y, z] = turn(a, h, b);
      this.put(c[0] + x, c[1] + y, c[2] + z, m);
    }
    return this;
  }

  line({ from, to, material: m, thickness = 1 }) {
    const a = free(from), b = free(to), n = Math.max(1, Math.ceil(Math.max(Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1]), Math.abs(b[2] - a[2])))), r = (thickness - 1) / 2;
    for (let i = 0; i <= n; i++) {
      const c = a.map((v, k) => v + ((b[k] - v) * i) / n);
      if (r <= 0) this.put(...c.map(Math.round), m);
      else this.sphere({ center: c, radius: r, material: m });
    }
    return this;
  }

  add(source, { at = [0, 0, 0] } = {}) {
    const [dx, dy, dz] = xyz(at);
    if (source instanceof VoxelPart) {
      for (const [key, id] of source.cells) { const [x, y, z] = cellOf(key); this.put(x + dx, y + dy, z + dz, id); }
      return this;
    }
    for (const [x, y, z, i] of source.voxels) this.put(x + dx, y + dy, z + dz, i < 0 ? null : source.palette[i]);
    return this;
  }

  bounds() {
    if (this.cells.size === 0) return null;
    const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
    for (const key of this.cells.keys()) {
      const c = cellOf(key);
      for (let i = 0; i < 3; i++) { min[i] = Math.min(min[i], c[i]); max[i] = Math.max(max[i], c[i]); }
    }
    return [min, max];
  }

  serialize() {
    const palette = [], index = new Map(), voxels = [];
    for (const key of [...this.cells.keys()].sort((a, b) => a - b)) {
      const id = this.cells.get(key);
      if (id !== null && !index.has(id)) { index.set(id, palette.length); palette.push(id); }
      voxels.push([...cellOf(key), id === null ? -1 : index.get(id)]);
    }
    return { version: 1, bounds: this.bounds(), palette, voxels };
  }
}

export const part = () => new VoxelPart();
