const WEIGHTS = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64], TURNS = 4;
const mean = new Float64Array(4), axis = new Float64Array(4), next = new Float64Array(4), spread = new Float64Array(16), ends = [new Uint8Array(4), new Uint8Array(4)], parity = [0, 0], full = [new Float64Array(4), new Float64Array(4)], picks = new Uint8Array(16), spot = new Float64Array(4), texels = new Uint8Array(64);
let words = null, at = 0, bit = 0;

function put(value, count) { const k = at + (bit >> 3), all = value << (bit & 7); words[k] |= all & 255; if (all > 255) words[k + 1] |= all >> 8; bit += count; }
const near = (v, p) => { const n = ((v - p) * 0.5 + 0.5) | 0; return n > 127 ? 127 : n; };
function settleEnd(k, along) {
  for (let c = 0; c < 4; c++) { const v = mean[c] + along * axis[c]; spot[c] = v < 0 ? 0 : v > 255 ? 255 : v; }
  let even = 0, odd = 0; for (let c = 0; c < 4; c++) { const a = 2 * near(spot[c], 0) - spot[c], b = 2 * near(spot[c], 1) + 1 - spot[c], heavy = c === 3 && spot[3] > 254.5 ? 64 : 1; even += a * a * heavy; odd += b * b * heavy; }
  const p = odd < even ? 1 : 0, end = ends[k], its = full[k]; parity[k] = p; for (let c = 0; c < 4; c++) { end[c] = near(spot[c], p); its[c] = 2 * end[c] + p; }
}
function squeezeBlock() {
  mean.fill(0); spread.fill(0); for (let i = 0; i < 64; i++) mean[i & 3] += texels[i] / 16;
  for (let i = 0; i < 64; i += 4) for (let a = 0; a < 4; a++) for (let b = a; b < 4; b++) spread[4 * a + b] += (texels[i + a] - mean[a]) * (texels[i + b] - mean[b]);
  let widest = 0; for (let a = 0; a < 4; a++) { for (let b = 0; b < a; b++) spread[4 * a + b] = spread[4 * b + a]; if (spread[5 * a] > spread[5 * widest]) widest = a; }
  let low = 0, high = 0;
  if (spread[5 * widest] > 0) {
    for (let c = 0; c < 4; c++) axis[c] = spread[4 * widest + c];
    for (let n = 0; n < TURNS; n++) { let long = 0; for (let a = 0; a < 4; a++) { let sum = 0; for (let b = 0; b < 4; b++) sum += spread[4 * a + b] * axis[b]; next[a] = sum; long += sum * sum; } long = Math.sqrt(long) || 1; for (let c = 0; c < 4; c++) axis[c] = next[c] / long; }
    low = Infinity; high = -Infinity; for (let i = 0; i < 64; i += 4) { let along = 0; for (let c = 0; c < 4; c++) along += (texels[i + c] - mean[c]) * axis[c]; if (along < low) low = along; if (along > high) high = along; }
  } else axis.fill(0);
  settleEnd(0, low); settleEnd(1, high);
  let long = 0; for (let c = 0; c < 4; c++) { next[c] = full[1][c] - full[0][c]; long += next[c] * next[c]; }
  for (let i = 0; i < 16; i++) { let along = 0; for (let c = 0; c < 4; c++) along += (texels[4 * i + c] - full[0][c]) * next[c]; const w = long > 0 ? (64 * along) / long : 0; let k = Math.min(15, Math.max(0, Math.round(w / 4.267))); while (k < 15 && Math.abs(WEIGHTS[k + 1] - w) < Math.abs(WEIGHTS[k] - w)) k++; while (k > 0 && Math.abs(WEIGHTS[k - 1] - w) < Math.abs(WEIGHTS[k] - w)) k--; picks[i] = k; }
  const first = picks[0] > 7 ? 1 : 0; if (first) for (let i = 0; i < 16; i++) picks[i] = 15 - picks[i];
  bit = 0; put(64, 7); for (let c = 0; c < 4; c++) { put(ends[first][c], 7); put(ends[1 - first][c], 7); } put(parity[first], 1); put(parity[1 - first], 1); put(picks[0], 3); for (let i = 1; i < 16; i++) put(picks[i], 4);
}
export function squeeze(rgba, w, h) {
  const across = Math.ceil(w / 4), down = Math.ceil(h / 4), out = new Uint8Array(16 * across * down), whole = new Uint32Array(rgba.buffer, rgba.byteOffset, w * h), its = new Uint32Array(texels.buffer); let same = null, held = null; words = out; at = 0;
  for (let y = 0; y < down; y++) for (let x = 0; x < across; x++, at += 16) {
    let isFlat = true; for (let j = 0; j < 4; j++) { const row = Math.min(h - 1, 4 * y + j) * w; for (let i = 0; i < 4; i++) { its[4 * j + i] = whole[row + Math.min(w - 1, 4 * x + i)]; isFlat &&= its[4 * j + i] === its[0]; } }
    if (isFlat && same === its[0]) { out.set(held, at); continue; } squeezeBlock(); if (isFlat) { same = its[0]; held = out.slice(at, at + 16); }
  }
  return out;
}
export function halved(rgba, w, h) {
  const wide = Math.max(1, w >> 1), high = Math.max(1, h >> 1), out = new Uint8Array(4 * wide * high);
  for (let y = 0; y < high; y++) { const a = 4 * w * Math.min(h - 1, 2 * y), b = 4 * w * Math.min(h - 1, 2 * y + 1); for (let x = 0; x < wide; x++) { const l = 4 * Math.min(w - 1, 2 * x), r = 4 * Math.min(w - 1, 2 * x + 1); for (let c = 0; c < 4; c++) out[4 * (y * wide + x) + c] = (rgba[a + l + c] + rgba[a + r + c] + rgba[b + l + c] + rgba[b + r + c] + 2) >> 2; } }
  return [out, wide, high];
}
export function squeezed(rgba, w, h, isDeep) {
  const levels = [squeeze(rgba, w, h)]; for (let its = [rgba, w, h]; isDeep && (its[1] > 1 || its[2] > 1); ) { its = halved(...its); levels.push(squeeze(...its)); } return levels;
}
async function texelsOf(bytes, type) {
  const decoder = new ImageDecoder({ data: bytes, type, premultiplyAlpha: "none", colorSpaceConversion: "none" });
  try { const { image } = await decoder.decode(); const { displayWidth: w, displayHeight: h } = image, rgba = new Uint8Array(4 * w * h); try { await image.copyTo(rgba, { format: "RGBA", layout: [{ offset: 0, stride: 4 * w }] }); } finally { image.close(); } return { rgba, w, h }; } finally { decoder.close(); }
}

if (globalThis.WorkerGlobalScope !== undefined && globalThis.name === "spawn-squeeze") {
  let turn = Promise.resolve();
  globalThis.onmessage = ({ data: { id, bytes, type, isDeep } }) => { turn = turn.then(async () => {
    try { const { rgba, w, h } = await texelsOf(bytes, type); if (w % 4 !== 0 || h % 4 !== 0) { globalThis.postMessage({ id, fault: "its sides are no multiples of 4" }); return; } const levels = squeezed(rgba, w, h, isDeep); globalThis.postMessage({ id, w, h, levels }, levels.map((l) => l.buffer)); }
    catch (error) { globalThis.postMessage({ id, fault: String(error?.message ?? error) }); }
  }); };
}
