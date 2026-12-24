const MOVES = new Set(["dynamic", "character", "kinematic"]);
const bodyOf = (row) => (typeof row.data.physics === "string" ? row.data.physics : row.data.physics?.body);

export class Fall {
  constructor(world) {
    this.world = world;
    this.movers = new Set();
  }

  step(dt, lot) {
    const { world } = this, c = world.columns;
    for (const row of world.asked.velocity) { row.asked = 0; if (MOVES.has(bodyOf(row))) this.movers.add(row); }
    for (const row of world.asked.pose) { row.asked = 0; if (bodyOf(row) === "dynamic") this.movers.add(row); }
    world.asked.velocity.length = world.asked.pose.length = 0;
    const g = lot.row.data.gravity?.y ?? -9.81;
    for (const row of this.movers) {
      if (!row.alive) { this.movers.delete(row); continue; }
      if (world.lotOf(row) !== lot || !row.runs || row.parent !== null) continue;
      const o = row.num * 3, kind = bodyOf(row), v = c.velocity;
      if (kind === "dynamic") v[o + 1] += g * dt;
      let x = c.feet[o] + v[o] * dt, y = c.feet[o + 1] + v[o + 1] * dt, z = c.feet[o + 2] + v[o + 2] * dt;
      const ground = kind === "kinematic" ? null : lot.ground.heightAt(x, z), stands = ground !== null && y <= ground + (v[o + 1] <= 0 ? 0.05 : 0);
      if (stands) { y = ground; if (v[o + 1] < 0) v[o + 1] = 0; if (kind === "dynamic") { v[o] = v[o + 2] = 0; } }
      if ((row.touch?.grounded ?? false) !== stands) world.touching(row, { grounded: stands, ceiling: false, wallLeft: false, wallRight: false, normal: stands ? [0, 1, 0] : null, on: null });
      if (x !== c.feet[o] || y !== c.feet[o + 1] || z !== c.feet[o + 2]) { const t = row.num * 4; world.moved(row, x, y, z, c.turn[t], c.turn[t + 1], c.turn[t + 2], c.turn[t + 3]); }
      if (v[o] === 0 && v[o + 1] === 0 && v[o + 2] === 0 && (kind !== "dynamic" || stands)) this.movers.delete(row);
    }
  }
}
