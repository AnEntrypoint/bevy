import { Strewn, markOf } from "./strewn.mjs";
import { hashOf, mixed } from "./value.mjs";

const N = 16, HELD = 4096, AWAKE = 3, SAMPLES = 3, SCHEDULED = 128;
const ORDER = ["flatten", "clear", "pond", "river", "path", "structure"];
const isAir = (id) => id === "air" || id === null || id === undefined;
const POSE = new Float64Array(10);
const chunkOf = (v) => Math.floor(v / N);

export class Cells {
  constructor(ground) {
    this.ground = ground;
    this.size = ground.place.data.terrain.cellSize ?? 1;
    this.palette = [null];
    this.index = new Map([[null, 0]]);
    this.chunks = new Map();
    this.states = new Map();
    this.version = 0;
    this.changed = [];
    this.scheduled = [];
    this.structures = null;
    this.strewn = null;
    this.marked = null;
    this.rung = 0;
    this.tickers = null;
    this.awake = { sign: "", list: [] };
  }

  get slice() {
    const { mode, terrain } = this.ground.place.data;
    if (mode === "2d-side") return { axis: 2, cell: Math.floor((terrain.defaultSlices?.sideZ ?? 0) / this.size) };
    if (mode === "2d-top") return { axis: 1, cell: Math.floor((terrain.defaultSlices?.topY ?? 0) / this.size) };
    return null;
  }

  reset() {
    this.chunks.clear();
    this.states.clear();
    this.structures = this.strewn = this.marked = this.tickers = null;
    this.awake.sign = "";
    this.version++;
    this.changed.push(null);
  }

  born(x, y, z) {
    const { module } = this.ground.ready(), { ctx } = this.ground, s = this.size;
    if (!module?.materialAt) return null;
    ctx.x = (x + 0.5) * s; ctx.y = (y + 0.5) * s; ctx.z = (z + 0.5) * s;
    const id = module.materialAt(ctx);
    return isAir(id) ? null : id;
  }

  isFirm(id) { const m = id === null ? null : this.material(id); return id !== null && m?.solid !== false && m?.collision !== "none"; }

  topNear(wx, wz, hint) {
    const s = this.size, x = Math.floor(wx / s), z = Math.floor(wz / s), from = Math.floor(hint / s), { min, max } = this.range, most = Math.ceil((max - min) / s);
    for (let d = 0; d <= most; d++) for (const y of d === 0 ? [from] : [from - d, from + d]) if (y * s >= min && y * s < max && this.isFirm(this.born(x, y, z)) && !this.isFirm(this.born(x, y + 1, z))) return (y + 1) * s;
    return null;
  }

  marks() {
    if (this.marked !== null) return this.marked;
    const { world, place } = this.ground, { terrain } = place.data, its = { size: this.size, range: this.range, baseOf: (x, y, z) => this.born(x, y, z), topNear: (x, z, y) => this.topNear(x, z, y), dataOf: (template) => this.dataOf(template), liquid: (mark) => {
      const wet = mark.liquid ?? mark.material ?? this.materialIds().find((id) => this.material(id)?.liquidKind);
      if (wet === undefined || !this.material(wet)) throw new Error(`the ${mark.kind} mark needs a liquid among the materials`);
      return wet;
    } };
    this.marked = [];
    for (const [key, mark] of Object.entries(terrain.marks ?? {})) if (mark !== null) world.guarded(null, `terrain.marks.${key}`, () => this.marked.push(markOf(mark, its)));
    this.marked.sort((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind));
    return this.marked;
  }

  materialIds() { const all = this.ground.place.data.terrain.materials; return Array.isArray(all) ? all.map((m) => m.id) : Object.keys(all ?? {}); }

  dataOf(template) {
    const source = template?.kind === "serialized" ? template.data : template?.kind === "builder" ? this.ground.world.moduleOf(template.source)?.build?.() : null, data = source?.serialize?.() ?? source;
    if (!data?.voxels) throw new Error("a structure needs a template: { kind: \"builder\", source } with a build(), or { kind: \"serialized\", data }");
    return data;
  }

  isBuilt(wx, wz) { return this.marks().some((m) => m.isBuilt && wx >= m.box[0] && wz >= m.box[2] && wx < m.box[3] && wz < m.box[5]); }

  topOf(x, z) {
    const { min, max } = this.range, s = this.size, wx = (x + 0.5) * s, wz = (z + 0.5) * s, over = this.marks().filter((m) => !m.isBuilt && wx >= m.box[0] && wz >= m.box[2] && wx < m.box[3] && wz < m.box[5]);
    for (let y = Math.ceil(max / s) - 1; y >= Math.floor(min / s); y--) {
      let id = this.born(x, y, z);
      for (const m of over) id = m.at(wx, (y + 0.5) * s, wz, id, x, y, z);
      if (id === null) continue;
      if (this.isFirm(id) && this.material(id)?.countsAsTerrainSurface !== false) return { y, id };
      if (this.material(id)?.liquidKind) return null;
    }
    return null;
  }

  get range() { return this.ground.place.data.terrain.verticalRange ?? { min: -32, max: 256 }; }
  get edits() { return this.ground.place.data["~cells"]; }

  idOf(name) {
    let i = this.index.get(name);
    if (i === undefined) { i = this.palette.length; this.palette.push(name); this.index.set(name, i); }
    return i;
  }

  material(id) {
    const all = this.ground.place.data.terrain.materials;
    return Array.isArray(all) ? all.find((m) => m.id === id) : all?.[id];
  }

  chunk(cx, cy, cz) {
    const key = `${cx},${cy},${cz}`;
    let cells = this.chunks.get(key);
    if (cells !== undefined) return cells;
    const { slice } = this;
    if (slice === null) cells = this.build(cx, cy, cz);
    else {
      const its = chunkOf(slice.cell), at = slice.cell - its * N, isDeep = slice.axis === 2, from = isDeep ? this.build(cx, cy, its) : this.build(cx, its, cz);
      cells = new Int16Array(N * N * N);
      for (let y = 0; y < N; y++) for (let z = 0; z < N; z++) for (let x = 0; x < N; x++) cells[(y * N + z) * N + x] = from[((isDeep ? y : at) * N + (isDeep ? at : z)) * N + x];
    }
    if (this.chunks.size >= HELD) this.chunks.delete(this.chunks.keys().next().value);
    this.chunks.set(key, cells);
    return cells;
  }

  build(cx, cy, cz) {
    const cells = new Int16Array(N * N * N), s = this.size, key = `${cx},${cy},${cz}`, lo = [cx * N * s, cy * N * s, cz * N * s], wide = N * s;
    const over = this.marks().filter(({ box }) => box[0] < lo[0] + wide && box[3] > lo[0] && box[1] < lo[1] + wide && box[4] > lo[1] && box[2] < lo[2] + wide && box[5] > lo[2]);
    if (over.length > 0 || this.ground.ready().module?.materialAt) for (let y = 0; y < N; y++) for (let z = 0; z < N; z++) for (let x = 0; x < N; x++) {
      const i = cx * N + x, j = cy * N + y, k = cz * N + z;
      let id = this.born(i, j, k);
      for (const m of over) id = m.at((i + 0.5) * s, (j + 0.5) * s, (k + 0.5) * s, id, i, j, k);
      if (id !== null) cells[(y * N + z) * N + x] = this.idOf(id);
    }
    for (const [x, y, z, name] of this.stamped(cx, cy, cz)) cells[((y - cy * N) * N + (z - cz * N)) * N + (x - cx * N)] = name === null ? 0 : this.idOf(name);
    const edits = this.edits?.[key];
    if (edits) for (const at in edits) { const [name, state] = edits[at]; cells[at] = name === null ? 0 : this.idOf(name); if (state) this.states.set(`${key}:${at}`, state); }
    return cells;
  }

  stamped(cx, cy, cz) {
    if (this.structures === null) {
      this.structures = new Map();
      const { place, world } = this.ground, all = [...(place.data.terrain.structures ?? [])].sort((a, b) => (a.priority ?? 0) - (b.priority ?? 0)), strewn = [];
      for (const [order, one] of all.entries()) world.guarded(null, `terrain.structures.${one.id}`, () => {
        const data = this.dataOf(one.template), how = one.placement ?? {}, spots = how.positions ?? (how.position ? [how.position] : how.at ? [how.at] : null);
        if (spots === null) strewn.push({ ...one, data, order }); else for (const p of spots) this.stand({ data, order }, [p.x ?? p[0], p.y ?? p[1], p.z ?? p[2]]);
      });
      this.strewn = strewn.length === 0 ? null : new Strewn(strewn, (x, z) => this.topOf(x, z), (one, p) => this.stand(one, p));
    }
    this.strewn?.around(cx * N, cz * N, cx * N + N - 1, cz * N + N - 1);
    const list = this.structures.get(`${cx},${cy},${cz}`);
    return list === undefined ? [] : list.sort((a, b) => a[4] - b[4]);
  }

  stand({ data, order }, p) { for (const [x, y, z, i] of data.voxels) this.lay(x + p[0], y + p[1], z + p[2], i < 0 ? null : data.palette[i], order); }

  lay(x, y, z, name, order) {
    const key = `${chunkOf(x)},${chunkOf(y)},${chunkOf(z)}`;
    let list = this.structures.get(key);
    if (!list) this.structures.set(key, (list = []));
    list.push([x, y, z, name, order]);
  }

  get(x, y, z) {
    const { slice } = this;
    if (slice !== null) { if (slice.axis === 1) y = slice.cell; else z = slice.cell; }
    const { min, max } = this.range, wy = y * this.size;
    if (wy < min || wy >= max) return null;
    const cx = chunkOf(x), cy = chunkOf(y), cz = chunkOf(z);
    return this.palette[this.chunk(cx, cy, cz)[((y - cy * N) * N + (z - cz * N)) * N + (x - cx * N)]];
  }

  state(x, y, z) {
    const { slice } = this;
    if (slice !== null) { if (slice.axis === 1) y = slice.cell; else z = slice.cell; }
    const cx = chunkOf(x), cy = chunkOf(y), cz = chunkOf(z);
    this.chunk(cx, cy, cz);
    return this.states.get(`${cx},${cy},${cz}:${((y - cy * N) * N + (z - cz * N)) * N + (x - cx * N)}`) ?? 0;
  }

  solid(x, y, z) {
    const id = this.get(x, y, z);
    if (id === null) return false;
    const m = this.material(id);
    return m?.solid !== false && m?.collision !== "none";
  }

  fill(min, max, name, state = 0, hooks = false) {
    if (name !== null && !this.material(name)) return false;
    const lo = [Math.min(min.x, max.x), Math.min(min.y, max.y), Math.min(min.z, max.z)], hi = [Math.max(min.x, max.x), Math.max(min.y, max.y), Math.max(min.z, max.z)];
    const { slice } = this;
    if (slice !== null) lo[slice.axis] = hi[slice.axis] = slice.cell;
    for (let cx = chunkOf(lo[0]); cx <= chunkOf(hi[0]); cx++) for (let cy = chunkOf(lo[1]); cy <= chunkOf(hi[1]); cy++) for (let cz = chunkOf(lo[2]); cz <= chunkOf(hi[2]); cz++) {
      const key = `${cx},${cy},${cz}`, next = { ...(this.edits?.[key] ?? {}) };
      for (let y = Math.max(lo[1], cy * N); y <= Math.min(hi[1], cy * N + N - 1); y++) for (let z = Math.max(lo[2], cz * N); z <= Math.min(hi[2], cz * N + N - 1); z++) for (let x = Math.max(lo[0], cx * N); x <= Math.min(hi[0], cx * N + N - 1); x++) next[((y - cy * N) * N + (z - cz * N)) * N + (x - cx * N)] = [name, state];
      this.ground.world.setPath(this.ground.place, `~cells.${key}`, next);
    }
    if (hooks) this.neighbours(lo[0], lo[1], lo[2], name);
    return true;
  }

  stamp(data, cell, { author = false, id } = {}) {
    if (this.ground.world.quiet) return false;
    const { world, place } = this.ground, list = data.voxels, at = [cell.x ?? cell[0], cell.y ?? cell[1], cell.z ?? cell[2]];
    if (data.palette.some((name) => !isAir(name) && !this.material(name))) return false;
    if (author) {
      world.setPath(place, "terrain.structures", [...(place.data.terrain.structures ?? []).filter((one) => one.id !== id), { id: id ?? world.newId(), placement: { kind: "at", positions: [at] }, template: { kind: "serialized", data: world.plain({ version: 1, bounds: data.bounds, palette: data.palette, voxels: list }) } }]);
      return true;
    }
    const chunks = new Map(), { slice } = this;
    for (const [dx, dy, dz, i, state = 0] of list) {
      const p = [at[0] + dx, at[1] + dy, at[2] + dz];
      if (slice !== null && p[slice.axis] !== slice.cell) continue;
      const c = p.map(chunkOf), key = c.join();
      if (!chunks.has(key)) chunks.set(key, { ...(this.edits?.[key] ?? {}) });
      chunks.get(key)[((p[1] - c[1] * N) * N + (p[2] - c[2] * N)) * N + (p[0] - c[0] * N)] = [i < 0 || isAir(data.palette[i]) ? null : data.palette[i], state];
    }
    for (const [key, next] of chunks) world.setPath(place, `~cells.${key}`, next);
    return true;
  }

  put(x, y, z, name, state = 0) {
    if (this.ground.world.quiet) return false;
    const before = this.get(x, y, z);
    if (name === null && before !== null) this.behave(before, "onBreak", x, y, z);
    return this.fill({ x, y, z }, { x, y, z }, name, state, true);
  }

  wrote(path) {
    const key = path.split(".")[1];
    if (key === undefined) { this.chunks.clear(); this.states.clear(); this.changed.push(null); } else {
      const { slice } = this, [cx, cy, cz] = key.split(",");
      if (slice === null) this.chunks.delete(key);
      else for (const held of [...this.chunks.keys()]) {
        const [hx, hy, hz] = held.split(",");
        if (hx !== cx || (slice.axis === 1 ? hz !== cz : hy !== cy)) continue;
        this.chunks.delete(held);
        if (held !== key) this.changed.push({ min: [hx * N, hy * N, hz * N], max: [hx * N + N - 1, hy * N + N - 1, hz * N + N - 1] });
      }
      for (const at of this.states.keys()) if (at.startsWith(`${key}:`)) this.states.delete(at);
      const [x, y, z] = key.split(",").map((v) => v * N);
      this.changed.push({ min: [x, y, z], max: [x + N - 1, y + N - 1, z + N - 1] });
    }
    this.version++;
  }

  behave(id, hook, x, y, z, more) {
    const b = this.material(id)?.blockBehavior, module = b?.script ? this.ground.world.moduleOf(b.script) : null;
    if (module?.[hook]) this.ground.world.guarded(b.script, hook, () => module[hook](this.block(x, y, z, id), more));
  }

  neighbours(x, y, z, name) {
    for (const [dx, dy, dz] of [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]]) {
      const id = this.get(x + dx, y + dy, z + dz);
      if (id !== null && this.material(id)?.blockBehavior?.neighborChanged) this.behave(id, "onNeighborChanged", x + dx, y + dy, z + dz, { dx: -dx, dy: -dy, dz: -dz, materialId: name });
    }
  }

  block(x, y, z, id) {
    const world = this.ground.world;
    return {
      x, y, z, materialId: id, state: this.state(x, y, z),
      get: (dx = 0, dy = 0, dz = 0) => { const m = this.get(x + dx, y + dy, z + dz); return m === null ? null : { materialId: m, state: this.state(x + dx, y + dy, z + dz) }; },
      set: (materialId, state = 0, dx = 0, dy = 0, dz = 0) => this.put(x + dx, y + dy, z + dz, materialId, state),
      break: (dx = 0, dy = 0, dz = 0) => this.put(x + dx, y + dy, z + dz, null),
      isSolid: (dx = 0, dy = 0, dz = 0) => this.solid(x + dx, y + dy, z + dz),
      schedule: (delay, dx = 0, dy = 0, dz = 0) => { this.scheduled.push([world.tick + Math.max(1, delay), x + dx, y + dy, z + dz]); },
      random: () => mixed(hashOf(`${x},${y},${z}`), world.tick, world.randomCount++) / 4294967296,
      spawn: (def) => world.spawn({ feetPosition: { x: (x + 0.5) * this.size, y: y * this.size, z: (z + 0.5) * this.size }, material: this.material(id)?.color ? { color: this.material(id).color } : undefined, ...def }, null, this.ground.place),
    };
  }

  step() {
    this.ring();
    this.sample();
    if (this.scheduled.length === 0) return;
    const { tick } = this.ground.world, most = this.ground.place.data.terrain?.blockTicks?.maxScheduledTicksPerTick ?? SCHEDULED, now = this.scheduled.filter((s) => s[0] <= tick).sort((a, b) => a[0] - b[0]).slice(0, most);
    if (now.length === 0) return;
    const done = new Set(now);
    this.scheduled = this.scheduled.filter((s) => !done.has(s));
    for (const [, x, y, z] of now) { const id = this.get(x, y, z); if (id !== null && this.material(id)?.blockBehavior?.scheduledTick) this.behave(id, "onScheduledTick", x, y, z); }
  }

  ring() {
    if (this.rung === this.changed.length) return;
    const boxes = this.changed.slice(this.rung).filter((box) => box !== null), { world, place } = this.ground;
    this.rung = this.changed.length;
    if (boxes.length > 0) for (const mount of [...world.programs.list]) if (mount.row === place && mount.kinds.has("sim") && world.programs.ready(mount) && mount.module.onVoxelsChanged) world.life.call(mount, "onVoxelsChanged", boxes);
  }

  sample() {
    const { world, place } = this.ground;
    if (this.tickers === null) this.tickers = new Set(this.materialIds().filter((id) => this.material(id)?.blockBehavior?.randomTick));
    if (this.tickers.size === 0 || !place.runs) return;
    const often = place.data.terrain.blockTicks?.randomTicksPerChunk ?? SAMPLES;
    let sign = `${this.chunks.size}`;
    const middles = [];
    for (const row of world.lots.get(place.id).players) { world.poseOf(row, POSE); const c = [chunkOf(POSE[0] / this.size), chunkOf(POSE[1] / this.size), chunkOf(POSE[2] / this.size)]; middles.push(c); sign += `;${c}`; }
    if (sign !== this.awake.sign) {
      const keys = new Set();
      for (const [cx, cy, cz] of middles) for (let y = -AWAKE; y <= AWAKE; y++) for (let z = -AWAKE; z <= AWAKE; z++) for (let x = -AWAKE; x <= AWAKE; x++) { const key = `${cx + x},${cy + y},${cz + z}`; if (this.chunks.has(key)) keys.add(key); }
      this.awake = { sign, list: [...keys].map((key) => ({ key, at: key.split(",").map((v) => v * N), seed: hashOf(key) })) };
    }
    for (const { key, at, seed } of this.awake.list) for (let n = 0; n < often; n++) {
      const i = mixed(seed, world.tick, n) % (N * N * N), id = this.palette[this.chunks.get(key)?.[i] ?? 0];
      if (id !== null && this.tickers.has(id)) this.behave(id, "onRandomTick", at[0] + (i % N), at[1] + Math.floor(i / (N * N)), at[2] + (Math.floor(i / N) % N));
    }
  }

  surfaceAt(wx, wz) {
    if (this.slice?.axis === 1) return null;
    const x = Math.floor(wx / this.size), z = Math.floor(wz / this.size), { min, max } = this.range;
    for (let y = Math.ceil(max / this.size) - 1; y >= Math.floor(min / this.size); y--) {
      const id = this.get(x, y, z);
      if (id !== null && this.material(id)?.countsAsTerrainSurface !== false && this.solid(x, y, z)) return { y: (y + 1) * this.size, id };
    }
    return null;
  }

  heightAt(wx, wz) { return this.surfaceAt(wx, wz)?.y ?? null; }

  raycast(origin, direction, { distance = 64, includeLiquids = false } = {}) {
    const s = this.size, n = Math.hypot(direction.x, direction.y, direction.z) || 1, d = [direction.x / n, direction.y / n, direction.z / n], o = [origin.x / s, origin.y / s, origin.z / s];
    const c = o.map(Math.floor), step = d.map(Math.sign), wide = d.map((v) => (v === 0 ? Infinity : Math.abs(1 / v))), next = d.map((v, i) => (v === 0 ? Infinity : (v > 0 ? c[i] + 1 - o[i] : o[i] - c[i]) * wide[i]));
    let t = 0, side = -1;
    while (t * s <= distance) {
      const id = this.get(c[0], c[1], c[2]);
      if (id !== null && (includeLiquids || !this.material(id)?.liquidKind)) {
        const normal = { x: 0, y: 0, z: 0 };
        if (side >= 0) normal["xyz"[side]] = -step[side];
        const voxel = { x: c[0], y: c[1], z: c[2] };
        return { position: { x: (o[0] + d[0] * t) * s, y: (o[1] + d[1] * t) * s, z: (o[2] + d[2] * t) * s }, normal, distance: t * s, voxel, adjacentVoxel: side < 0 ? null : { x: c[0] + normal.x, y: c[1] + normal.y, z: c[2] + normal.z }, materialId: id, state: this.state(c[0], c[1], c[2]) };
      }
      side = next[0] < next[1] ? (next[0] < next[2] ? 0 : 2) : next[1] < next[2] ? 1 : 2;
      t = next[side];
      next[side] += wide[side];
      c[side] += step[side];
    }
    return null;
  }

  query({ tag, radius, center }) {
    const out = [], s = this.size, r = Math.ceil(radius / s), c = [center.x, center.y, center.z].map((v) => Math.floor(v / s));
    for (let y = c[1] - r; y <= c[1] + r; y++) for (let z = c[2] - r; z <= c[2] + r; z++) for (let x = c[0] - r; x <= c[0] + r; x++) {
      if (Math.hypot(x - c[0], y - c[1], z - c[2]) * s > radius) continue;
      const id = this.get(x, y, z);
      if (id !== null && (id === tag || this.material(id)?.tags?.includes(tag))) out.push({ x, y, z, material: id, state: this.state(x, y, z) });
    }
    return out;
  }

  read(min, max) {
    const a = Array.isArray(min) ? min : [min.x, min.y, min.z], b = Array.isArray(max) ? max : [max.x, max.y, max.z], size = b.map((v, i) => v - a[i] + 1), cells = new Int16Array(size[0] * size[1] * size[2]), states = new Uint16Array(cells.length), palette = [null], seen = new Map([[null, 0]]);
    let i = 0;
    for (let y = a[1]; y <= b[1]; y++) for (let z = a[2]; z <= b[2]; z++) for (let x = a[0]; x <= b[0]; x++, i++) {
      const id = this.get(x, y, z);
      if (!seen.has(id)) { seen.set(id, palette.length); palette.push(id); }
      cells[i] = seen.get(id);
      states[i] = this.state(x, y, z);
    }
    return { min: [...a], size, palette, cells, states };
  }
}
