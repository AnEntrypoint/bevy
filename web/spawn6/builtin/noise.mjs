import { hashOf, mixed } from "../world/value.mjs";

const seedOf = (seed) => (typeof seed === "string" ? hashOf(seed) : Math.floor((seed ?? 0) * 1) | 0);
const G2 = (3 - Math.sqrt(3)) / 6, F2 = (Math.sqrt(3) - 1) / 2;

function corner2(i, j, x, y, seed) {
  const fall = 0.5 - x * x - y * y;
  if (fall <= 0) return 0;
  const angle = mixed(i, j, seed) * (Math.PI * 2 / 4294967296);
  return fall * fall * fall * fall * (Math.cos(angle) * x + Math.sin(angle) * y);
}

function plain2(x, y, seed) {
  const s = (x + y) * F2, i = Math.floor(x + s), j = Math.floor(y + s), t = (i + j) * G2;
  const x0 = x - i + t, y0 = y - j + t, a = x0 > y0 ? 1 : 0, b = 1 - a;
  return 99.2 * (corner2(i, j, x0, y0, seed) + corner2(i + a, j + b, x0 - a + G2, y0 - b + G2, seed) + corner2(i + 1, j + 1, x0 - 1 + 2 * G2, y0 - 1 + 2 * G2, seed));
}

function corner3(i, j, k, x, y, z, seed) {
  const fall = 0.6 - x * x - y * y - z * z;
  if (fall <= 0) return 0;
  const h = mixed(i, mixed(j, k, 1), seed) & 15;
  const u = h < 8 ? x : y, v = h < 4 ? y : h === 12 || h === 14 ? x : z;
  return fall * fall * fall * fall * ((h & 1 ? -u : u) + (h & 2 ? -v : v));
}

function plain3(x, y, z, seed) {
  const s = (x + y + z) / 3, i = Math.floor(x + s), j = Math.floor(y + s), k = Math.floor(z + s), t = (i + j + k) / 6;
  const a = x - i + t, b = y - j + t, c = z - k + t;
  let i1, j1, k1, i2, j2, k2;
  if (a >= b) {
    if (b >= c) { i1 = 1; j1 = 0; k1 = 0; i2 = 1; j2 = 1; k2 = 0; }
    else if (a >= c) { i1 = 1; j1 = 0; k1 = 0; i2 = 1; j2 = 0; k2 = 1; }
    else { i1 = 0; j1 = 0; k1 = 1; i2 = 1; j2 = 0; k2 = 1; }
  } else if (b < c) { i1 = 0; j1 = 0; k1 = 1; i2 = 0; j2 = 1; k2 = 1; }
  else if (a < c) { i1 = 0; j1 = 1; k1 = 0; i2 = 0; j2 = 1; k2 = 1; }
  else { i1 = 0; j1 = 1; k1 = 0; i2 = 1; j2 = 1; k2 = 0; }
  return 32 * (corner3(i, j, k, a, b, c, seed)
    + corner3(i + i1, j + j1, k + k1, a - i1 + 1 / 6, b - j1 + 1 / 6, c - k1 + 1 / 6, seed)
    + corner3(i + i2, j + j2, k + k2, a - i2 + 1 / 3, b - j2 + 1 / 3, c - k2 + 1 / 3, seed)
    + corner3(i + 1, j + 1, k + 1, a - 0.5, b - 0.5, c - 0.5, seed));
}

export const simplex2 = ({ x, z, frequency = 1, amplitude = 1, seed = 0 }) => amplitude * plain2(x * frequency, z * frequency, seedOf(seed));
export const simplex3 = ({ x, y, z, frequency = 1, amplitude = 1, seed = 0 }) => amplitude * plain3(x * frequency, y * frequency, z * frequency, seedOf(seed));

export function fbm2({ x, z, frequency = 1, amplitude = 1, octaves = 4, gain = 0.5, lacunarity = 2, seed = 0 }) {
  const s = seedOf(seed);
  let sum = 0, high = 1, total = 0, f = frequency;
  for (let i = 0; i < octaves; i++) {
    sum += plain2(x * f, z * f, s + i * 101) * high;
    total += high;
    high *= gain;
    f *= lacunarity;
  }
  return total > 0 ? (amplitude * sum) / total : 0;
}

export function ridged({ x, z, frequency = 1, amplitude = 1, octaves = 4, gain = 0.5, lacunarity = 2, ridgeGain = 1, seed = 0 }) {
  const s = seedOf(seed);
  let sum = 0, high = 1, weight = 1, f = frequency;
  for (let i = 0; i < octaves; i++) {
    let n = 1 - Math.abs(plain2(x * f, z * f, s + i * 101));
    n *= n * weight;
    weight = Math.min(1, Math.max(0, n * ridgeGain));
    sum += n * high;
    high *= gain;
    f *= lacunarity;
  }
  return amplitude * sum;
}

export function billowed2({ x, z, frequency = 1, amplitude = 1, octaves = 4, gain = 0.5, lacunarity = 2, seed = 0 }) {
  const s = seedOf(seed);
  let sum = 0, high = 1, f = frequency;
  for (let i = 0; i < octaves; i++) {
    sum += Math.abs(plain2(x * f, z * f, s + i * 101)) * high;
    high *= gain;
    f *= lacunarity;
  }
  return amplitude * sum;
}

export function gradient2({ x, z, frequency = 1, seed = 0, delta = 0.01 }) {
  const s = seedOf(seed), at = (a, b) => plain2(a * frequency, b * frequency, s);
  const gx = (at(x + delta, z) - at(x - delta, z)) / (2 * delta), gz = (at(x, z + delta) - at(x, z - delta)) / (2 * delta);
  return { x: gx, z: gz, magnitude: Math.hypot(gx, gz) };
}

export function domainWarp2({ x, z, warpAmp = 1, warpFrequency = 1, seed = 0, ...rest }) {
  const s = seedOf(seed);
  const dx = plain2(x * warpFrequency, z * warpFrequency, s + 7919), dz = plain2(x * warpFrequency + 31.7, z * warpFrequency - 17.3, s + 104729);
  return fbm2({ ...rest, x: x + dx * warpAmp, z: z + dz * warpAmp, seed: s });
}

const METRICS = {
  euclidean: Math.hypot,
  manhattan: (a, b) => Math.abs(a) + Math.abs(b),
  chebyshev: (a, b) => Math.max(Math.abs(a), Math.abs(b)),
};

export function voronoi2({ x, z, frequency = 1, seed = 0, metric = "euclidean" }) {
  const s = seedOf(seed), far = METRICS[metric];
  if (!far) throw new Error(`voronoi2: no metric ${metric}`);
  const px = x * frequency, pz = z * frequency, i = Math.floor(px), j = Math.floor(pz);
  let f1 = Infinity, f2 = Infinity, cell = 0;
  for (let a = i - 1; a <= i + 1; a++) for (let b = j - 1; b <= j + 1; b++) {
    const h = mixed(a, b, s), d = far(a + (h & 0xffff) / 65536 - px, b + (h >>> 16) / 65536 - pz);
    if (d < f1) { f2 = f1; f1 = d; cell = mixed(b, a, s + 1) / 4294967296; } else if (d < f2) f2 = d;
  }
  return { f1, f2, cell };
}

export const white2 = ({ x, z, seed = 0 }) => mixed(Math.floor(x * 1000) | 0, Math.floor(z * 1000) | 0, seedOf(seed)) / 4294967296;

export function makeSeededRng(seed) {
  let a = seedOf(seed) >>> 0;
  const uint32 = () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), a | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return (t ^ (t >>> 14)) >>> 0;
  };
  const next = () => uint32() / 4294967296;
  return { next, uint32, int32: () => uint32() | 0, double: () => (uint32() * 2097152 + (uint32() >>> 11)) / 9007199254740992, range: (min, max) => min + (max - min) * next() };
}
