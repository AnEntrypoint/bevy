import { shown, everyShown } from "./rows.mjs";

const CELL = 0.5, MARGIN = 0.3, OVER = 0.35, UNDER = 0.75, TRIES = 240, CARES = /^(physics|primitive|model|scale|feetPosition|position|rotation|visible|parent)(\.|$)/;
const keyOf = (i, k) => (i + 1048576) * 2097152 + (k + 1048576);
const bodyOf = (row) => row.data.physics?.body ?? row.data.physics;

function near(px, pz, a, b, limit) { const dx = b[0] - a[0], dz = b[2] - a[2], t = Math.min(1, Math.max(0, ((px - a[0]) * dx + (pz - a[2]) * dz) / (dx * dx + dz * dz || 1))); return Math.hypot(px - a[0] - dx * t, pz - a[2] - dz * t) <= limit; }
function covers(px, pz, [a, b, c]) {
  const s = (b[0] - a[0]) * (pz - a[2]) - (b[2] - a[2]) * (px - a[0]), t = (c[0] - b[0]) * (pz - b[2]) - (c[2] - b[2]) * (px - b[0]), u = (a[0] - c[0]) * (pz - c[2]) - (a[2] - c[2]) * (px - c[0]);
  return (s > 0 && t > 0 && u > 0) || (s < 0 && t < 0 && u < 0) || near(px, pz, a, b, MARGIN) || near(px, pz, b, c, MARGIN) || near(px, pz, c, a, MARGIN);
}

export class Footing {
  constructor(place, heightAt, spoil) { Object.assign(this, { place, heightAt, spoil, marks: new Map(), rows: new Map(), waiting: new Map(), turn: null }); for (const its of everyShown()) this.ask(its.row); }
  ask(row) { if (row.place !== this.place) return; if (row.alive && row.kind === "object" && bodyOf(row) === "static" && row.data.scatter === undefined) this.waiting.set(row.num, { row, tries: 0 }); else if (this.rows.has(row.num)) this.lift(row.num); }
  batch({ spawned, destroyed, changed, moved }) {
    for (const row of destroyed) { this.waiting.delete(row.num); this.lift(row.num); }
    for (const row of spawned) this.ask(row);
    for (const { row, path } of changed) if (CARES.test(path)) this.ask(row);
    for (const row of moved) if (row.place === this.place && bodyOf(row) === "static") this.ask(row);
  }
  has(x, z) { return this.marks.has(keyOf(Math.round(x / CELL), Math.round(z / CELL))); }
  lift(num) {
    const had = this.rows.get(num);
    if (!had) return;
    this.rows.delete(num);
    for (const key of had.keys) { const many = this.marks.get(key) - 1; if (many > 0) this.marks.set(key, many); else this.marks.delete(key); }
    if (had.keys.size) this.spoil(had.box);
  }
  *stand(row, solid, { elements: e }) {
    const keys = new Set(), box = { minX: Infinity, minZ: Infinity, maxX: -Infinity, maxZ: -Infinity }, { positions, indices } = solid, corners = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
    for (let n = 0; n < indices.length; n += 3) {
      for (let c = 0; c < 3; c++) { const at = 3 * indices[n + c], x = positions[at], y = positions[at + 1], z = positions[at + 2], out = corners[c]; out[0] = e[0] * x + e[4] * y + e[8] * z + e[12]; out[1] = e[1] * x + e[5] * y + e[9] * z + e[13]; out[2] = e[2] * x + e[6] * y + e[10] * z + e[14]; }
      if (n % 192 === 189) yield;
      const [a, b, c] = corners, low = Math.min(a[1], b[1], c[1]), high = Math.max(a[1], b[1], c[1]), ground = this.heightAt((a[0] + b[0] + c[0]) / 3, (a[2] + b[2] + c[2]) / 3);
      if (ground === null || low > ground + OVER || high < ground - UNDER) continue;
      const i0 = Math.ceil((Math.min(a[0], b[0], c[0]) - MARGIN) / CELL), i1 = Math.floor((Math.max(a[0], b[0], c[0]) + MARGIN) / CELL), k0 = Math.ceil((Math.min(a[2], b[2], c[2]) - MARGIN) / CELL), k1 = Math.floor((Math.max(a[2], b[2], c[2]) + MARGIN) / CELL);
      for (let k = k0; k <= k1; k++) { for (let i = i0; i <= i1; i++) if (covers(i * CELL, k * CELL, corners)) { keys.add(keyOf(i, k)); box.minX = Math.min(box.minX, i * CELL); box.maxX = Math.max(box.maxX, i * CELL); box.minZ = Math.min(box.minZ, k * CELL); box.maxZ = Math.max(box.maxZ, k * CELL); } if (k % 32 === 0) yield; }
    }
    this.lift(row.num);
    if (!row.alive) return;
    for (const key of keys) this.marks.set(key, (this.marks.get(key) ?? 0) + 1);
    this.rows.set(row.num, { keys, box });
    if (keys.size) this.spoil(box);
  }
  step(budget) {
    if (!this.turn && this.waiting.size) for (const [num, its] of this.waiting) {
      const { row } = its, view = shown[num];
      let solid = null;
      if (view?.isUp && !view.isHidden) for (const part of view.parts.values()) if ((solid = part.triangles?.() ?? null)) break;
      if (!solid?.indices?.length) { if (++its.tries > TRIES || !row.alive) this.waiting.delete(num); continue; }
      this.waiting.delete(num); this.turn = this.stand(row, solid, view.matrix.clone());
      break;
    }
    while (this.turn && budget.has()) if (this.turn.next().done) this.turn = null;
  }
}
