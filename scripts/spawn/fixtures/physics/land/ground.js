const POOL = { x: -20, z: 0, half: 6, deep: 4 };
export function column(x, z) {
  if (Math.abs(x - POOL.x) < POOL.half && Math.abs(z - POOL.z) < POOL.half) return -POOL.deep;
  return Math.min(6, Math.max(0, (x - 24) * .4));
}
export function land(x, y, z, column) { return column - y; }
