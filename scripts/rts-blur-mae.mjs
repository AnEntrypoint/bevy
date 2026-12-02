import { decodePng } from '/workspace/oscraft/scripts/reference/png.mjs';
const [refPath, candPath] = process.argv.slice(2);
const a = decodePng(refPath), b = decodePng(candPath);
const y0 = Math.round(a.h * 0.55), y1 = a.h, x0 = 0, x1 = a.w;
const W = x1 - x0, H = y1 - y0;
const grab = (im) => { const out = new Float32Array(W * H * 3); for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) for (let c = 0; c < 3; c++) out[(y * W + x) * 3 + c] = im.rows[y0 + y][(x0 + x) * im.ch + c]; return out; };
const blur = (src, r) => { if (r === 0) return src; const k = []; const s = r / 2; let sum = 0; for (let i = -Math.ceil(3 * s); i <= Math.ceil(3 * s); i++) { const v = Math.exp(-(i * i) / (2 * s * s)); k.push(v); sum += v; } const K = k.map((v) => v / sum); const h = K.length >> 1; const tmp = new Float32Array(src.length); const out = new Float32Array(src.length);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) for (let c = 0; c < 3; c++) { let acc = 0; for (let i = -h; i <= h; i++) { const xx = Math.min(W - 1, Math.max(0, x + i)); acc += K[i + h] * src[(y * W + xx) * 3 + c]; } tmp[(y * W + x) * 3 + c] = acc; }
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) for (let c = 0; c < 3; c++) { let acc = 0; for (let i = -h; i <= h; i++) { const yy = Math.min(H - 1, Math.max(0, y + i)); acc += K[i + h] * tmp[(yy * W + x) * 3 + c]; } out[(y * W + x) * 3 + c] = acc; }
  return out; };
const ra = grab(a), rb = grab(b);
for (const r of [0, 2, 4, 8, 16]) { const A = blur(ra, r), B = blur(rb, r); let s = 0; for (let i = 0; i < A.length; i++) s += Math.abs(A[i] - B[i]); console.log(`blur radius ${r} MAE ${(s / A.length).toFixed(2)}`); }
