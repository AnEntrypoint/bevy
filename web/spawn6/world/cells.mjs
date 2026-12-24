import { hashOf, mixed } from "./value.mjs";

const N = 16, HELD = 4096;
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
    cells = new Int16Array(N * N * N);
    const { module } = this.ground.ready(), ctx = this.ground.ctx, s = this.size;
    if (module?.materialAt) for (let y = 0; y < N; y++) for (let z = 0; z < N; z++) for (let x = 0; x < N; x++) {
      ctx.x = (cx * N + x + 0.5) * s; ctx.y = (cy * N + y + 0.5) * s; ctx.z = (cz * N + z + 0.5) * s;
      const id = module.materialAt(ctx);
      cells[(y * N + z) * N + x] = id === "air" || id === null || id === undefined ? 0 : this.idOf(id);
    }
    for (const [x, y, z, name] of this.stamped(cx, cy, cz)) cells[((y - cy * N) * N + (z - cz * N)) * N + (x - cx * N)] = name === null ? 0 : this.idOf(name);
    const edits = this.edits?.[key];
    if (edits) for (const at in edits) { const [name, state] = edits[at]; cells[at] = name === null ? 0 : this.idOf(name); if (state) this.states.set(`${key}:${at}`, state); }
    if (this.chunks.size >= HELD) this.chunks.delete(this.chunks.keys().next().value);
    this.chunks.set(key, cells);
    return cells;
  }

  stamped(cx, cy, cz) {
    if (this.structures === null) {
      this.structures = new Map();
      const all = [...(this.ground.place.data.terrain.structures ?? [])].sort((a, b) => (a.priority ?? 0) - (b.priority ?? 0));
      for (const one of all) {
        const t = one.template, source = t?.kind === "serialized" ? t.data : t?.kind === "builder" ? this.ground.world.moduleOf(t.source)?.build?.() : null, data = source?.serialize?.() ?? source, spots = one.placement?.positions ?? (one.placement?.position ? [one.placement.position] : one.placement?.at ? [one.placement.at] : null);
        if (!data || !spots) { this.ground.world.fault(new Error(`terrain structure ${one.id}: only a serialized or builder template placed at a cell is known`), { script: `places/${this.ground.place.id}/config.yaml`, hook: "terrain.structures" }); continue; }
        for (const p of spots) for (const [x, y, z, i] of data.voxels) this.lay(x + (p.x ?? p[0]), y + (p.y ?? p[1]), z + (p.z ?? p[2]), i < 0 ? null : data.palette[i]);
      }
    }
    return this.structures.get(`${cx},${cy},${cz}`) ?? [];
  }

  lay(x, y, z, name) {
    const key = `${chunkOf(x)},${chunkOf(y)},${chunkOf(z)}`;
    let list = this.structures.get(key);
    if (!list) this.structures.set(key, (list = []));
    list.push([x, y, z, name]);
  }

  get(x, y, z) {
    const { min, max } = this.range, wy = y * this.size;
    if (wy < min || wy >= max) return null;
    const cx = chunkOf(x), cy = chunkOf(y), cz = chunkOf(z);
    return this.palette[this.chunk(cx, cy, cz)[((y - cy * N) * N + (z - cz * N)) * N + (x - cx * N)]];
  }

  state(x, y, z) {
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
    for (let cx = chunkOf(lo[0]); cx <= chunkOf(hi[0]); cx++) for (let cy = chunkOf(lo[1]); cy <= chunkOf(hi[1]); cy++) for (let cz = chunkOf(lo[2]); cz <= chunkOf(hi[2]); cz++) {
      const key = `${cx},${cy},${cz}`, next = { ...(this.edits?.[key] ?? {}) };
      for (let y = Math.max(lo[1], cy * N); y <= Math.min(hi[1], cy * N + N - 1); y++) for (let z = Math.max(lo[2], cz * N); z <= Math.min(hi[2], cz * N + N - 1); z++) for (let x = Math.max(lo[0], cx * N); x <= Math.min(hi[0], cx * N + N - 1); x++) next[((y - cy * N) * N + (z - cz * N)) * N + (x - cx * N)] = [name, state];
      this.ground.world.setPath(this.ground.place, `~cells.${key}`, next);
    }
    if (hooks) this.neighbours(lo[0], lo[1], lo[2], name);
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
      this.chunks.delete(key);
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
    if (this.scheduled.length === 0) return;
    const now = this.scheduled.filter((s) => s[0] <= this.ground.world.tick);
    if (now.length === 0) return;
    this.scheduled = this.scheduled.filter((s) => s[0] > this.ground.world.tick);
    for (const [, x, y, z] of now) { const id = this.get(x, y, z); if (id !== null) this.behave(id, "onScheduledTick", x, y, z); }
  }

  surfaceAt(wx, wz) {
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
