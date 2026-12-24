export const clamp = (value, min, max) => Math.min(max, Math.max(min, value));
export const clamp01 = (value) => (value < 0 ? 0 : value > 1 ? 1 : value);
export const degToRad = (deg) => (deg * Math.PI) / 180;
export const radToDeg = (rad) => (rad * 180) / Math.PI;

const OKLCH = /^\s*oklch\(\s*([\d.+-]+)(%?)\s+([\d.+-]+)\s+([\d.+-]+)(?:deg)?\s*(?:\/\s*([\d.]+)(%?)\s*)?\)\s*$/i;

export function readOklch(text) {
  const m = OKLCH.exec(text);
  if (!m) return null;
  return [m[2] ? m[1] / 100 : +m[1], +m[3], +m[4], m[5] === undefined ? 1 : m[6] ? m[5] / 100 : +m[5]];
}

const short = (v) => String(+v.toFixed(5));

export function lerp(a, b, t) {
  if (typeof a !== "string") return a + (b - a) * t;
  const p = readOklch(a), q = readOklch(b);
  if (!p || !q) throw new Error(`lerp mixes numbers or oklch() colours, not ${a} and ${b}`);
  const hue = p[1] < 1e-4 ? q[2] : q[1] < 1e-4 ? p[2] : p[2] + shortestArc(p[2], q[2]) * t;
  const alpha = p[3] + (q[3] - p[3]) * t;
  return `oklch(${short(p[0] + (q[0] - p[0]) * t)} ${short(p[1] + (q[1] - p[1]) * t)} ${short(((hue % 360) + 360) % 360)}${alpha < 1 ? ` / ${short(alpha)}` : ""})`;
}

export function smoothstep(edge0, edge1, x) {
  const t = clamp01((x - edge0) / (edge1 - edge0 || 1e-9));
  return t * t * (3 - 2 * t);
}

export const inverseLerp = (a, b, value) => (a === b ? 0 : (value - a) / (b - a));
export const remap = (inMin, inMax, outMin, outMax, value) => outMin + (outMax - outMin) * inverseLerp(inMin, inMax, value);

export function shortestArc(fromDeg, toDeg) {
  const d = (((toDeg - fromDeg) % 360) + 360) % 360;
  return d > 180 ? d - 360 : d;
}

export function stepAngle(currentDeg, targetDeg, dt, { smoothing = 0.06, maxDegPerSec = Infinity } = {}) {
  const arc = shortestArc(currentDeg, targetDeg);
  const step = smoothing > 0 ? arc * (1 - Math.exp(-dt / smoothing)) : arc;
  const most = maxDegPerSec * dt;
  return currentDeg + (Math.abs(step) > most ? Math.sign(step) * most : step);
}
