const TURN = 0.37, REACH = 1.4142, FLAT_LAYER = 7, UNSIGNED_ZERO = 0;

function lattice(x, y, z) {
  let h = Math.imul(x, 668265261) ^ Math.imul(y, 374761393) ^ Math.imul(z, 461845907);
  h = Math.imul(h ^ (h >>> 15), 739982445);
  return h >>> 28;
}

const ease = (t) => t * t * t * (t * (t * 6 - 15) + 10);
const blend = (a, b, t) => a * (1 - t) + b * t;
const mix = (a, b, t) => a + (b - a) * t;

function corner2(i, j, x, y) {
  const angle = ((lattice(i, j, FLAT_LAYER) + TURN) / 16) * 2 * Math.PI;
  return Math.fround(Math.cos(angle) * REACH) * x + Math.fround(Math.sin(angle) * REACH) * y + UNSIGNED_ZERO;
}

function corner3(i, j, k, x, y, z) {
  const pick = lattice(i, j, k);
  let edge = pick;
  if (pick === 12) edge = 0;
  if (pick === 13) edge = 1;
  if (pick === 14) edge = 9;
  if (pick === 15) edge = 11;
  const first = edge & 1 ? -1 : 1, second = edge & 2 ? -1 : 1;
  if (edge < 4) return first * x + second * y + UNSIGNED_ZERO;
  if (edge < 8) return first * x + second * z + UNSIGNED_ZERO;
  return first * y + second * z + UNSIGNED_ZERO;
}

export function noise2(x, y) {
  const i = Math.floor(x), j = Math.floor(y), a = x - i, b = y - j, u = ease(a);
  return mix(blend(corner2(i, j, a, b), corner2(i + 1, j, a - 1, b), u), blend(corner2(i, j + 1, a, b - 1), corner2(i + 1, j + 1, a - 1, b - 1), u), ease(b));
}

function face(i, j, k, a, b, d, u, v) {
  return mix(mix(corner3(i, j, k, a, b, d), corner3(i + 1, j, k, a - 1, b, d), u), mix(corner3(i, j + 1, k, a, b - 1, d), corner3(i + 1, j + 1, k, a - 1, b - 1, d), u), v);
}

export function noise3(x, y, z) {
  const i = Math.floor(x), j = Math.floor(y), k = Math.floor(z), a = x - i, b = y - j, c = z - k, u = ease(a), v = ease(b);
  return mix(face(i, j, k, a, b, c, u, v), face(i, j, k + 1, a, b, c - 1, u, v), ease(c));
}
