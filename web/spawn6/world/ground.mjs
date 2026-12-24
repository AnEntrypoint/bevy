import * as noise from "../builtin/noise.mjs";
import { createPath } from "../builtin/path.mjs";
import { hashOf } from "./value.mjs";
import { Cells } from "./cells.mjs";
import { Tiles } from "./tiles.mjs";

export const GRID = Object.freeze({ cellSize: 0.5, chunkCells: 32, quant: 0.001 });
const smooth = (t) => { const c = t <= 0 ? 0 : t >= 1 ? 1 : t; return c * c * (3 - 2 * c); };
const flat = (points) => points.map((p) => (Array.isArray(p) ? [p[0], p[1]] : [p.x, p.z]));
const KINDS = new Set(["off", "heightmap", "voxel", "tilemap", "3d-rooms"]);
const NEED = { sea: ["level"], lake: ["at", "radius"], river: ["points", "width"], path: ["points", "width"], road: ["width"], flatten: ["center", "height", "shape"], "clear-scatter": ["center", "shape"], hole: ["points"] };

function inPolygon(points, x, z) {
  let inside = false;
  for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
    const [ax, az] = points[i], [bx, bz] = points[j];
    if (az > z !== bz > z && x < ((bx - ax) * (z - az)) / (bz - az) + ax) inside = !inside;
  }
  return inside;
}

function outside(shape, cx, cz) {
  if (shape === "circle" || shape.kind === "circle") { const r = shape.radius; return (x, z) => Math.hypot(x - cx, z - cz) - r; }
  if (shape.kind === "ellipse") return (x, z) => { const k = Math.hypot((x - cx) / shape.radiusX, (z - cz) / shape.radiusZ); return (k - 1) * Math.min(shape.radiusX, shape.radiusZ); };
  if (shape.kind === "rectangle") {
    const a = ((shape.rotation ?? 0) * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a);
    return (x, z) => {
      const dx = x - cx, dz = z - cz, u = Math.abs(dx * c - dz * s) - shape.width / 2, v = Math.abs(dx * s + dz * c) - shape.depth / 2;
      return Math.hypot(Math.max(u, 0), Math.max(v, 0)) + Math.min(Math.max(u, v), 0);
    };
  }
  if (shape.kind === "path") { const line = createPath(flat(shape.points).map(([x, z]) => [x + cx, z + cz])), half = shape.width / 2; return (x, z) => line.distance(x, z) - half; }
  throw new Error(`terrain mark: no shape ${JSON.stringify(shape)}`);
}

export class Ground {
  constructor(world, place) {
    this.world = world;
    this.place = place;
    this.version = 0;
    this.changed = [];
    this.spacing = 0.5;
    this.built = null;
    this.cells = null;
    this.tiles = null;
    this.ctx = { x: 0, z: 0, y: 0, worldHeight: 0, slope: 0, height01: 0, normal: { x: 0, y: 1, z: 0 }, noise, seed: 0, seedOffset: (n) => (this.seed + Math.imul(n + 1, 0x9e3779b1)) | 0, params: {}, place: place.id, room: "" };
    this.strokes = new Map();
  }

  get kind() { return this.place.data.terrain?.kind ?? "off"; }

  ready() {
    const terrain = this.place.data.terrain;
    if (this.built !== null && this.built.terrain === terrain) return this.built;
    const kind = terrain?.kind ?? "off", seed = terrain?.seed ?? 0;
    this.seed = typeof seed === "string" ? hashOf(seed) : seed | 0;
    this.ctx.seed = this.seed;
    this.ctx.params = terrain?.params ?? {};
    this.ctx.room = this.world.roomId;
    this.built = { terrain, module: kind === "off" || !terrain.generator ? null : this.world.moduleOf(terrain.generator), marks: [] };
    if (kind === "heightmap") {
      for (const [key, mark] of Object.entries(terrain.marks ?? {})) {
        if (mark === null) continue;
        try { this.built.marks.push(this.mark(key, mark)); } catch (error) { this.world.fault(error, { script: `places/${this.place.id}/config.yaml`, hook: `terrain.marks.${key}` }); }
      }
    } else if (kind === "voxel" && this.cells === null) this.cells = new Cells(this);
    else if (kind === "tilemap" && this.tiles === null) this.tiles = new Tiles(this);
    else if (!KINDS.has(kind)) this.world.fault(new Error(`no ground of kind ${kind}`), { script: `places/${this.place.id}/config.yaml`, hook: "terrain.kind" });
    return this.built;
  }

  moved(box = null) {
    this.version++;
    this.built = null;
    this.changed.push(box ?? { minX: -Infinity, minZ: -Infinity, maxX: Infinity, maxZ: Infinity });
  }

  natural(x, z) {
    const module = this.ready().module;
    if (!module?.heightAt) return 0;
    this.ctx.x = x;
    this.ctx.z = z;
    const h = module.heightAt(this.ctx, x, z);
    return Number.isFinite(h) ? h : 0;
  }

  mark(key, mark) {
    const need = NEED[mark.kind];
    if (!need) throw new Error(`no terrain mark of kind ${mark.kind}`);
    for (const name of need) if (mark[name] === undefined) throw new Error(`the ${mark.kind} mark needs ${name}`);
    const out = { key, kind: mark.kind, mark, height: null, weight: null, water: null, hole: null, material: null, clear: mark.clearScatter ?? (mark.kind === "clear-scatter" || mark.kind === "path" || mark.kind === "road" || mark.kind === "river" || mark.kind === "lake") };
    if (mark.kind === "sea") {
      const reach = mark.reach;
      const within = !reach ? () => true : reach.shape === "rectangle" ? (x, z) => Math.abs(x - reach.center.x) <= reach.width / 2 && Math.abs(z - reach.center.z) <= reach.depth / 2
        : { north: (x, z) => z <= reach.offset, south: (x, z) => z >= reach.offset, west: (x, z) => x <= reach.offset, east: (x, z) => x >= reach.offset }[reach.edge];
      out.water = (x, z, h) => (h < mark.level && within(x, z) ? mark.level : null);
      if (mark.floorMaterial) out.material = (x, z, h) => (h < mark.level && within(x, z) ? [mark.floorMaterial, 1] : null);
      out.clear = false;
    } else if (mark.kind === "lake") {
      const { x: cx, z: cz } = mark.at, R = mark.radius, depth = mark.depth ?? 2;
      let level = mark.level;
      if (level === undefined) {
        level = Infinity;
        for (let i = 0; i < 32; i++) level = Math.min(level, this.natural(cx + Math.cos((i * Math.PI) / 16) * R, cz + Math.sin((i * Math.PI) / 16) * R));
      }
      if (depth > 0) out.height = (x, z, h) => { const r = Math.hypot(x - cx, z - cz) / R; return r < 1 ? Math.min(h, level - depth * (1 - r * r)) : h; };
      out.water = (x, z, h) => (h < level && Math.hypot(x - cx, z - cz) <= R * 1.05 ? level : null);
      out.weight = (x, z) => (Math.hypot(x - cx, z - cz) < R ? 1 : 0);
      if (mark.bedMaterial) out.material = (x, z, h) => (h < level && Math.hypot(x - cx, z - cz) <= R ? [mark.bedMaterial, 1] : null);
    } else if (mark.kind === "river") {
      let low = Infinity;
      const levels = mark.points.map((p) => { const y = p[2] ?? this.natural(p[0], p[1]) - 0.2; return (low = p[2] !== undefined ? y : Math.min(low, y)); });
      const line = createPath(mark.points.map((p, i) => [p[0], levels[i], p[1]]), { closed: mark.closed ?? false, smooth: mark.points.length > 2 }), half = mark.width / 2, depth = mark.depth ?? 1.2, bank = Math.max(1, half * 0.6);
      out.height = (x, z, h) => {
        const n = line.nearest(x, z, half + bank);
        if (n === null) return h;
        const bed = n.y - depth * (1 - (n.distance / half) ** 2);
        return n.distance < half ? Math.min(h, bed) : h + (Math.min(h, n.y + 0.1) - h) * (1 - smooth((n.distance - half) / bank));
      };
      out.water = (x, z, h) => { const n = line.nearest(x, z, half + bank); return n !== null && h < n.y ? n.y : null; };
      out.weight = (x, z) => (line.distance(x, z, half + 0.5) < half + 0.5 ? 1 : 0);
      if (mark.bedMaterial) out.material = (x, z, h) => { const n = line.nearest(x, z, half); return n === null ? null : [mark.bedMaterial, 1]; };
    } else if (mark.kind === "path" || mark.kind === "road") {
      const spline = mark.kind === "road" ? mark.spline : null, half = mark.width / 2, falloff = mark.falloff ?? (mark.kind === "road" ? 3 : 1.5), graded = spline || (mark.kind === "path" && mark.grade);
      let points;
      if (spline) points = spline.map((p) => (Array.isArray(p) ? p : [p.x, p.y, p.z]));
      else {
        if (!mark.points) throw new Error(`the ${mark.kind} mark needs points`);
        points = flat(mark.points).map(([x, z]) => [x, graded ? this.natural(x, z) : 0, z]);
        const most = mark.maxGrade ?? 0.12;
        if (graded) for (const way of [1, -1]) for (let i = way > 0 ? 1 : points.length - 2; i >= 0 && i < points.length; i += way) {
          const p = points[i], q = points[i - way], run = Math.hypot(p[0] - q[0], p[2] - q[2]) * most;
          p[1] = Math.max(q[1] - run, Math.min(q[1] + run, p[1]));
        }
      }
      const line = createPath(points, { closed: mark.closed ?? false, smooth: points.length > 2 });
      if (graded) out.height = (x, z, h) => { const n = line.nearest(x, z, half + falloff); return n === null ? h : h + (n.y - h) * (1 - smooth((n.distance - half) / falloff)); };
      out.weight = (x, z) => (line.distance(x, z, half + 0.5) <= half + 0.3 ? 1 : 0);
      const edge = mark.edgeWidth ?? falloff, rough = mark.noise ?? (mark.kind === "path" ? 0.3 : 0);
      if (mark.material || mark.edgeMaterial) out.material = (x, z) => {
        const n = line.nearest(x, z, half + edge + rough);
        if (n === null) return null;
        const d = n.distance + (rough ? noise.simplex2({ x, z, frequency: 0.7, seed: 5 }) * rough : 0);
        if (d <= half) return mark.material ? [mark.material, 1] : null;
        const w = 1 - smooth((d - half) / edge);
        return w > 0 ? [mark.edgeMaterial ?? mark.material, w] : null;
      };
    } else if (mark.kind === "flatten") {
      const { x: cx, z: cz } = mark.center, far = outside(mark.shape, cx, cz), falloff = Math.max(mark.falloff ?? 0, 1e-6);
      const height = typeof mark.height === "number" ? mark.height : this.natural(cx, cz) + (mark.height.terrain ?? 0);
      const ease = { smooth, linear: (t) => Math.max(0, Math.min(1, t)), cliff: (t) => smooth(t * 3 - 1) }[mark.falloffCurve ?? "smooth"];
      if (!ease) throw new Error(`no falloffCurve ${mark.falloffCurve}`);
      out.height = (x, z, h) => { const d = far(x, z); return d <= 0 ? height : d >= falloff ? h : height + (h - height) * ease(d / falloff); };
      out.weight = (x, z) => (far(x, z) <= 0 ? 1 : 0);
      if (mark.material || mark.edgeMaterial) out.material = (x, z) => { const d = far(x, z); if (d <= 0) return mark.material ? [mark.material, 1] : null; return d < falloff && (mark.edgeMaterial ?? mark.material) ? [mark.edgeMaterial ?? mark.material, 1 - ease(d / falloff)] : null; };
      out.clear = mark.clearScatter ?? false;
    } else if (mark.kind === "clear-scatter") {
      const far = outside(mark.shape, mark.center.x, mark.center.z);
      out.weight = (x, z) => (far(x, z) <= 0 ? 1 : 0);
    } else {
      const points = flat(mark.points);
      out.hole = (x, z) => inPolygon(points, x, z);
    }
    return out;
  }

  shaped(x, z) {
    const { marks } = this.ready();
    let h = this.natural(x, z);
    for (const m of marks) if (m.height !== null) h = m.height(x, z, h);
    return h + this.read("terrain:height", x, z);
  }

  heightAt(x, z) {
    const kind = this.kind;
    if (kind === "off") return null;
    if (kind === "voxel") { this.ready(); return this.cells.heightAt(x, z); }
    if (kind !== "heightmap") return null;
    for (const m of this.ready().marks) if (m.hole !== null && m.hole(x, z)) return null;
    return this.shaped(x, z);
  }

  normalAt(x, z, out = { x: 0, y: 1, z: 0 }) {
    const d = 0.25, a = this.heightAt(x - d, z), b = this.heightAt(x + d, z), c = this.heightAt(x, z - d), e = this.heightAt(x, z + d);
    if (a === null || b === null || c === null || e === null) { if (this.heightAt(x, z) === null) return null; out.x = 0; out.y = 1; out.z = 0; return out; }
    const nx = (a - b) / (2 * d), nz = (c - e) / (2 * d), n = 1 / Math.hypot(nx, 1, nz);
    out.x = nx * n; out.y = n; out.z = nz * n;
    return out;
  }

  materialAt(x, z) {
    if (this.kind !== "heightmap") return null;
    const { module, marks, terrain } = this.ready(), h = this.heightAt(x, z);
    if (h === null) return null;
    const ctx = this.ctx, list = terrain.materials, first = Array.isArray(list) ? list[0]?.id : Object.keys(list ?? {})[0];
    this.normalAt(x, z, ctx.normal);
    ctx.x = x; ctx.z = z; ctx.worldHeight = h; ctx.slope = 1 - ctx.normal.y;
    const v = terrain.verticalRange;
    ctx.height01 = v ? Math.max(0, Math.min(1, (h - v.min) / (v.max - v.min))) : 0;
    let weights = module?.materialAt ? module.materialAt(ctx, x, z) : first ? { [first]: 1 } : null;
    if (typeof weights === "string") weights = { [weights]: 1 };
    weights = { ...weights };
    for (const m of marks) {
      const own = m.material?.(x, z, h);
      if (!own) continue;
      for (const key in weights) weights[key] *= 1 - own[1];
      weights[own[0]] = (weights[own[0]] ?? 0) + own[1];
    }
    const fields = this.place.data.fields;
    if (fields !== undefined) {
      const mask = Math.min(1, Math.max(0, this.read("terrain:natural-mask", x, z)));
      if (mask > 0) for (const key in weights) weights[key] *= 1 - mask;
      for (const name in fields) if (name.startsWith("terrain:material:") || name.startsWith("terrain:mat:")) { const w = this.read(name, x, z); if (w > 0) { const id = name.slice(name.lastIndexOf(":") + 1); weights[id] = (weights[id] ?? 0) + w; } }
    }
    return weights;
  }

  dominantAt(x, z) {
    if (this.kind === "voxel") { this.ready(); return this.cells.surfaceAt(x, z)?.id ?? null; }
    const weights = this.materialAt(x, z);
    let best = null, most = 0;
    for (const key in weights) if (weights[key] > most) { most = weights[key]; best = key; }
    return best;
  }

  waterAt(x, z) {
    if (this.kind !== "heightmap") return null;
    const marks = this.ready().marks;
    let level = null, h;
    for (const m of marks) if (m.water !== null) { h ??= this.shaped(x, z); const y = m.water(x, z, h); if (y !== null && (level === null || y > level)) level = y; }
    for (const name in this.place.data.fields) if (name.startsWith("terrain:water")) { const d = this.read(name, x, z); if (d > 0.001) { h ??= this.shaped(x, z); if (level === null || h + d > level) level = h + d; } }
    return level;
  }

  clearsScatter(x, z) {
    for (const m of this.ready().marks) if (m.clear && m.weight !== null && m.weight(x, z) > 0) return true;
    return false;
  }

  chunksSince(name, at) {
    const chunks = [];
    for (const [key, version] of this.strokes.get(name) ?? []) if (version > at) chunks.push(key);
    return { chunks, at: this.version };
  }

  colourAt(x, y, z) {
    const id = this.dominantAt(x, z), list = this.place.data.terrain?.materials, one = Array.isArray(list) ? list.find((m) => m.id === id) : list?.[id];
    return one?.color ?? one?.material?.color ?? null;
  }

  layers(name) { return this.place.data.fields?.[name]; }

  cell(layers, i, k) {
    const n = GRID.chunkCells, kx = Math.floor(i / n), kz = Math.floor(k / n), key = `${kx},${kz}`, at = (k - kz * n) * n + (i - kx * n);
    return (layers.authored?.[key]?.cells[at] ?? 0) + (layers.runtime?.[key]?.cells[at] ?? 0);
  }

  read(name, x, z) {
    const layers = this.layers(name);
    if (layers === undefined) return 0;
    const u = x / GRID.cellSize - 0.5, v = z / GRID.cellSize - 0.5, i = Math.floor(u), k = Math.floor(v), s = u - i, t = v - k;
    return (this.cell(layers, i, k) * (1 - s) + this.cell(layers, i + 1, k) * s) * (1 - t) + (this.cell(layers, i, k + 1) * (1 - s) + this.cell(layers, i + 1, k + 1) * s) * t;
  }

  stroke(name, { center, radius, fn }) {
    if (this.world.quiet) return { changed: 0 };
    const size = GRID.cellSize, n = GRID.chunkCells, layers = this.layers(name) ?? {}, touched = new Map();
    const i0 = Math.ceil((center.x - radius) / size - 0.5), i1 = Math.floor((center.x + radius) / size - 0.5), k0 = Math.ceil((center.z - radius) / size - 0.5), k1 = Math.floor((center.z + radius) / size - 0.5);
    const p = { x: 0, z: 0 };
    for (let k = k0; k <= k1; k++) for (let i = i0; i <= i1; i++) {
      p.x = (i + 0.5) * size; p.z = (k + 0.5) * size;
      const inset = radius - Math.hypot(p.x - center.x, p.z - center.z);
      if (inset < 0) continue;
      const current = this.cell(layers, i, k), next = fn(p, inset, current);
      if (!Number.isFinite(next) || Math.abs(next - current) < GRID.quant / 2) continue;
      const kx = Math.floor(i / n), kz = Math.floor(k / n), key = `${kx},${kz}`, at = (k - kz * n) * n + (i - kx * n);
      let cells = touched.get(key);
      if (cells === undefined) touched.set(key, (cells = layers.runtime?.[key]?.cells.slice() ?? new Array(n * n).fill(0)));
      cells[at] = Math.round((next - (layers.authored?.[key]?.cells[at] ?? 0)) / GRID.quant) * GRID.quant;
    }
    for (const [key, cells] of touched) this.world.setPath(this.place, `fields.${name}.runtime.${key}`, { ...GRID, cells, version: (layers.runtime?.[key]?.version ?? 0) + 1 });
    return { changed: touched.size };
  }

  isBuilt(x, z) { if (this.kind !== "voxel") return false; this.ready(); return this.cells.isBuilt(x, z); }

  wrote(path) {
    if (path === "terrain" || path.startsWith("terrain.")) {
      this.moved();
      if (this.cells !== null) if (path.startsWith("terrain.materials")) this.cells.tickers = null; else this.cells.reset();
      this.tiles?.drop(null);
      return;
    }
    const m = /^fields\.([^.]+)\.\w+\.(-?\d+),(-?\d+)/.exec(path);
    if (!m) { if (path.startsWith("fields")) this.moved(); return; }
    const wide = GRID.cellSize * GRID.chunkCells;
    this.version++;
    let chunks = this.strokes.get(m[1]);
    if (chunks === undefined) this.strokes.set(m[1], (chunks = new Map()));
    chunks.set(`${m[2]},${m[3]}`, this.version);
    this.changed.push({ minX: m[2] * wide - 1, minZ: m[3] * wide - 1, maxX: (+m[2] + 1) * wide + 1, maxZ: (+m[3] + 1) * wide + 1 });
  }
}
