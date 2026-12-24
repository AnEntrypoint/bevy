const N = 32, HELD = 1024;
const chunkOf = (v) => Math.floor(v / N);

export class Tiles {
  constructor(ground) {
    this.ground = ground;
    this.chunks = new Map();
    this.boxes = new Map();
    this.read = new Set();
    this.version = 0;
    this.changed = [];
    const { root } = ground.world;
    this.seen = { state: new Proxy({}, { get: (t, key) => { this.read.add(key); return root.data.state?.[key]; }, has: (t, key) => { this.read.add(key); return key in (root.data.state ?? {}); }, ownKeys: () => { this.read.add("*"); return Object.keys(root.data.state ?? {}); }, getOwnPropertyDescriptor: (t, key) => (key in (root.data.state ?? {}) ? { value: root.data.state[key], enumerable: true, configurable: true } : undefined), set() { throw new Error("tileAt only reads world.state"); } }) };
  }

  get def() { return this.ground.place.data.terrain; }
  get size() { return this.def.tileSize ?? 1; }
  get isSide() { return this.ground.place.data.mode === "2d-side"; }
  get isBounded() { return this.def.width !== undefined && this.def.height !== undefined; }
  get wide() { return N; }

  within(x, y) { return !this.isBounded || (x >= 0 && y >= 0 && x < this.def.width && y < this.def.height); }

  chunk(cx, cy) {
    const key = `${cx},${cy}`;
    let ids = this.chunks.get(key);
    if (ids !== undefined) return ids;
    ids = new Int32Array(N * N);
    const { module } = this.ground.ready(), own = this.ground.place.data["~tiles"], cell = { x: 0, y: 0, world: this.seen };
    for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) {
      cell.x = cx * N + i; cell.y = cy * N + j;
      ids[j * N + i] = own?.[`${cell.x},${cell.y}`] ?? (this.within(cell.x, cell.y) ? module?.tileAt?.(cell) ?? 0 : 0);
    }
    if (this.chunks.size >= HELD) this.chunks.delete(this.chunks.keys().next().value);
    this.chunks.set(key, ids);
    return ids;
  }

  at(x, y) { const cx = chunkOf(x), cy = chunkOf(y); return this.chunk(cx, cy)[(y - cy * N) * N + (x - cx * N)]; }
  isSolid(id) { return id !== 0 && (this.def.solidTiles?.includes(id) ?? false); }

  corner(x, y, out = { x: 0, y: 0, z: 0 }) {
    const s = this.size, u = (x - (this.isBounded ? this.def.width / 2 : 0)) * s, v = (y - (this.isBounded ? this.def.height / 2 : 0)) * s;
    out.x = u; out.y = this.isSide ? -v : 0; out.z = this.isSide ? 0 : v;
    return out;
  }

  cellAt(p) {
    const s = this.size, w = this.isBounded ? this.def.width / 2 : 0, h = this.isBounded ? this.def.height / 2 : 0;
    return { x: Math.floor(p.x / s + w), y: Math.floor((this.isSide ? -p.y : p.z) / s + h) };
  }

  solids(cx, cy) {
    const key = `${cx},${cy}`;
    let list = this.boxes.get(key);
    if (list !== undefined) return list;
    const ids = this.chunk(cx, cy), left = new Uint8Array(N * N);
    list = [];
    for (let i = 0; i < left.length; i++) left[i] = this.isSolid(ids[i]) ? 1 : 0;
    for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) {
      if (left[j * N + i] === 0) continue;
      let w = 1, h = 1;
      while (i + w < N && left[j * N + i + w] === 1) w++;
      for (let isWhole = true; j + h < N; h++) { for (let k = 0; k < w; k++) if (left[(j + h) * N + i + k] === 0) { isWhole = false; break; } if (!isWhole) break; }
      for (let b = 0; b < h; b++) left.fill(0, (j + b) * N + i, (j + b) * N + i + w);
      const a = this.corner(cx * N + i, cy * N + j), b = this.corner(cx * N + i + w, cy * N + j + h);
      list.push({ min: [a.x, Math.min(a.y, b.y), Math.min(a.z, b.z)], max: [b.x, Math.max(a.y, b.y), Math.max(a.z, b.z)] });
    }
    this.boxes.set(key, list);
    return list;
  }

  drop(key) {
    if (key === null) { this.chunks.clear(); this.boxes.clear(); this.read.clear(); } else { this.chunks.delete(key); this.boxes.delete(key); }
    this.version++;
    this.changed.push(key);
  }

  wrote(path) {
    const cell = path.split(".")[1];
    if (cell === undefined) { this.drop(null); return; }
    const [x, y] = cell.split(",").map(Number);
    this.drop(`${chunkOf(x)},${chunkOf(y)}`);
  }

  stated(key) { if (this.read.size > 0 && (key === undefined || this.read.has(key) || this.read.has("*"))) this.drop(null); }
}
