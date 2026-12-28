const TURN = 0.37, REACH = 1.4142;

function lattice(x, y, z) {
  let h = Math.imul(x, 0x27d4eb2d) ^ Math.imul(y, 0x165667b1) ^ Math.imul(z, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return (h ^ (h >>> 16)) >>> 0;
}

const ease = (t) => t * t * t * (t * (t * 6 - 15) + 10);
const mix = (a, b, t) => a + (b - a) * t;

function corner2(i, j, x, y) {
  const angle = (((lattice(i, j, 0) & 15) + TURN) / 16) * 2 * Math.PI;
  return (Math.cos(angle) * x + Math.sin(angle) * y) * REACH;
}

function corner3(i, j, k, x, y, z) {
  const edge = lattice(i, j, k) % 12, first = edge & 1 ? -1 : 1, second = edge & 2 ? -1 : 1;
  if (edge < 4) return first * x + second * y;
  if (edge < 8) return first * x + second * z;
  return first * y + second * z;
}

export function noise2(x, y) {
  const i = Math.floor(x), j = Math.floor(y), a = x - i, b = y - j, u = ease(a);
  return mix(mix(corner2(i, j, a, b), corner2(i + 1, j, a - 1, b), u), mix(corner2(i, j + 1, a, b - 1), corner2(i + 1, j + 1, a - 1, b - 1), u), ease(b));
}

function face(i, j, k, a, b, d, u, v) {
  return mix(mix(corner3(i, j, k, a, b, d), corner3(i + 1, j, k, a - 1, b, d), u), mix(corner3(i, j + 1, k, a, b - 1, d), corner3(i + 1, j + 1, k, a - 1, b - 1, d), u), v);
}

export function noise3(x, y, z) {
  const i = Math.floor(x), j = Math.floor(y), k = Math.floor(z), a = x - i, b = y - j, c = z - k, u = ease(a), v = ease(b);
  return mix(face(i, j, k, a, b, c, u, v), face(i, j, k + 1, a, b, c - 1, u, v), ease(c));
}
