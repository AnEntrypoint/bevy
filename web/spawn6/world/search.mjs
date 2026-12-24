const AROUND = [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]];

export class Search {
  constructor(probe, from, to, { radius, height, step, slope, maxDrop }) {
    this.probe = probe;
    this.from = from;
    this.to = to;
    this.size = Math.max(0.35, Math.min(1, radius * 1.25));
    this.step = step;
    this.steep = Math.tan((slope * Math.PI) / 180);
    this.drop = maxDrop;
    this.radius = radius;
    this.height = height;
    this.nodes = [];
    this.open = [];
    this.at = new Map();
    this.done = false;
    this.goal = null;
    this.best = null;
    const y = probe.stand(from.x, from.z, from.y + step, step + maxDrop);
    if (y === null) { this.done = true; return; }
    this.push(0, 0, y, null, 0);
  }

  xOf(n) { return this.from.x + n.i * this.size; }
  zOf(n) { return this.from.z + n.k * this.size; }

  push(i, k, y, back, cost) {
    const key = `${i},${k},${Math.round(y / Math.max(0.5, this.step))}`, seen = this.at.get(key);
    if (seen !== undefined && seen.cost <= cost) return;
    const x = this.from.x + i * this.size, z = this.from.z + k * this.size, left = Math.hypot(x - this.to.x, z - this.to.z, (y - this.to.y) * 0.5);
    const n = { i, k, y, back, cost, left, rank: cost + left * 1.001, shut: false };
    if (seen !== undefined) seen.shut = true;
    this.at.set(key, n);
    if (this.best === null || left < this.best.left - 1e-9) this.best = n;
    const heap = this.open;
    let at = heap.length;
    heap.push(n);
    while (at > 0) { const up = (at - 1) >> 1; if (heap[up].rank <= n.rank) break; heap[at] = heap[up]; at = up; }
    heap[at] = n;
  }

  pop() {
    const heap = this.open, first = heap[0], last = heap.pop();
    if (heap.length > 0) {
      let at = 0;
      for (;;) {
        let next = 2 * at + 1;
        if (next >= heap.length) break;
        if (next + 1 < heap.length && heap[next + 1].rank < heap[next].rank) next++;
        if (heap[next].rank >= last.rank) break;
        heap[at] = heap[next];
        at = next;
      }
      heap[at] = last;
    }
    return first;
  }

  run(budget) {
    let left = budget;
    while (!this.done && left-- > 0) {
      if (this.open.length === 0) { this.done = true; break; }
      const n = this.pop();
      if (n.shut) continue;
      n.shut = true;
      if (n.left <= this.size * 0.8 + 1e-6 || (Math.hypot(this.xOf(n) - this.to.x, this.zOf(n) - this.to.z) <= this.size && Math.abs(n.y - this.to.y) <= this.step + 0.3)) { this.goal = n; this.done = true; break; }
      if (this.at.size > 60000) { this.done = true; break; }
      const x = this.xOf(n), z = this.zOf(n);
      for (const [a, b] of AROUND) {
        const nx = x + a * this.size, nz = z + b * this.size, run = Math.hypot(a, b) * this.size;
        const y = this.probe.stand(nx, nz, n.y + this.step + 0.05, this.step + this.drop + 0.1);
        if (y === null || y - n.y > Math.max(this.step, run * this.steep) || n.y - y > this.drop) continue;
        if (!this.probe.clear(x, n.y, z, nx, y, nz)) continue;
        this.push(n.i + a, n.k + b, y, n, n.cost + run + Math.abs(y - n.y) * 0.5);
      }
    }
    return this.done;
  }

  straight(a, b) {
    const length = Math.hypot(b.x - a.x, b.z - a.z), parts = Math.max(1, Math.ceil(length / this.size));
    let y = a.y, px = a.x, pz = a.z;
    for (let i = 1; i <= parts; i++) {
      const x = a.x + ((b.x - a.x) * i) / parts, z = a.z + ((b.z - a.z) * i) / parts, next = this.probe.stand(x, z, y + this.step + 0.05, this.step + this.drop + 0.1);
      if (next === null || next - y > Math.max(this.step, (length / parts) * this.steep) || y - next > this.step || !this.probe.clear(px, y, pz, x, next, z)) return false;
      y = next; px = x; pz = z;
    }
    return Math.abs(y - b.y) <= this.step + 0.05;
  }

  answer() {
    if (!this.done) return { points: this.line(this.best), ok: false, partial: true };
    if (this.goal === null) return { points: this.best === null || this.best.back === null ? [] : this.line(this.best), ok: false };
    const points = this.line(this.goal), last = points[points.length - 1];
    const y = this.probe.stand(this.to.x, this.to.z, last.y + this.step + 0.05, this.step + this.drop + 0.1);
    if (y !== null && Math.hypot(last.x - this.to.x, last.z - this.to.z) > 1e-3) points.push({ x: this.to.x, y, z: this.to.z });
    return { points, ok: true };
  }

  line(end) {
    if (end === null) return [];
    const all = [];
    for (let n = end; n !== null; n = n.back) all.push({ x: this.xOf(n), y: n.y, z: this.zOf(n) });
    all.reverse();
    const out = [all[0]];
    let at = 0;
    while (at < all.length - 1) {
      let to = Math.min(all.length - 1, at + 24);
      while (to > at + 1 && !this.straight(all[at], all[to])) to--;
      out.push(all[to]);
      at = to;
    }
    return out;
  }
}
