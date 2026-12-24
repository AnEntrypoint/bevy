import { Color } from "./three.mjs";

const read = new Map(), probe = new Color();
const number = (word, whole) => (word === "none" ? 0 : word.endsWith("%") ? (parseFloat(word) / 100) * whole : parseFloat(word));
const degrees = (word) => (word.endsWith("turn") ? parseFloat(word) * 360 : word.endsWith("rad") ? (parseFloat(word) * 180) / Math.PI : number(word, 360));

export function fromOklab(l, a, b) {
  const x = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3, y = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3, z = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z, -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z, -0.0041960863 * x - 0.7034186147 * y + 1.707614701 * z];
}
export function toOklab(r, g, b) {
  const x = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), y = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), z = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * x + 0.793617785 * y - 0.0040720468 * z, 1.9779984951 * x - 2.428592205 * y + 0.4505937099 * z, 0.0259040371 * x + 0.7827717662 * y - 0.808675766 * z];
}
export function fromOklch(l, c, h) {
  const turn = (h * Math.PI) / 180, cos = Math.cos(turn), sin = Math.sin(turn), fits = ([r, g, b]) => r >= -1e-4 && g >= -1e-4 && b >= -1e-4 && r <= 1.0001 && g <= 1.0001 && b <= 1.0001;
  let got = fromOklab(l, c * cos, c * sin);
  if (!fits(got) && l > 0 && l < 1) { let low = 0, high = c; for (let i = 0; i < 18; i++) { const mid = (low + high) / 2; got = fromOklab(l, mid * cos, mid * sin); if (fits(got)) low = mid; else high = mid; } got = fromOklab(l, low * cos, low * sin); }
  return got.map((v) => Math.min(1, Math.max(0, v)));
}

export function readColour(given) {
  if (Array.isArray(given)) return given.length > 3 ? given : [given[0], given[1], given[2], 1];
  if (given === null || given === undefined) return [1, 1, 1, 1];
  if (typeof given === "number") { probe.setHex(given); return [probe.r, probe.g, probe.b, 1]; }
  if (given.isColor) return [given.r, given.g, given.b, 1];
  if (typeof given === "object" && "r" in given) return [given.r, given.g, given.b, given.a ?? 1];
  const had = read.get(given);
  if (had) return had;
  const text = String(given).trim(), call = /^(oklch|oklab)\(\s*([^)]*)\)$/i.exec(text);
  let out;
  if (call) {
    const [main, alpha] = call[2].split("/"), [a, b, c] = main.trim().split(/[\s,]+/), solid = alpha === undefined ? 1 : number(alpha.trim(), 1);
    if (c === undefined) throw new Error("'" + given + "' is no colour");
    out = call[1].toLowerCase() === "oklch" ? fromOklch(number(a, 1), number(b, 0.4), degrees(c)) : fromOklab(number(a, 1), number(b, 0.4), number(c, 0.4)).map((v) => Math.min(1, Math.max(0, v)));
    out.push(solid);
  } else {
    const hex = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(text), faint = /^(rgb|hsl)a?\(([^)]*)\)$/i.exec(text);
    let solid = 1, plain = text;
    if (text === "transparent") return [0, 0, 0, 0];
    if (hex && (hex[1].length === 4 || hex[1].length === 8)) { const n = hex[1].length / 4; solid = parseInt(hex[1].slice(3 * n), 16) / (n === 1 ? 15 : 255); plain = "#" + hex[1].slice(0, 3 * n); }
    else if (faint) { const words = faint[2].split(/[\s,/]+/).filter(Boolean); if (words[3] !== undefined) solid = number(words[3], 1); plain = faint[1] + "(" + words.slice(0, 3).join(", ") + ")"; }
    else if (!hex && !(text.toLowerCase() in Color.NAMES)) throw new Error("'" + given + "' is no colour");
    probe.set(plain);
    out = [probe.r, probe.g, probe.b, solid];
  }
  if (read.size > 4096) read.clear();
  read.set(given, out);
  return out;
}
export const isColour = (value) => { if (typeof value !== "string") return false; try { readColour(value); return true; } catch { return false; } };
export const encode = (v) => (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055);
export const decode = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
