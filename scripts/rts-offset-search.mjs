import { decodePng } from '/workspace/oscraft/scripts/reference/png.mjs';
const [refPath, candPath, rangeArg, stepArg] = process.argv.slice(2);
const R = Number(rangeArg || 60), STEP = Number(stepArg || 2);
const a = decodePng(refPath), b = decodePng(candPath);
const y0 = Math.round(a.h * 0.55), y1 = a.h - R, x0 = R, x1 = a.w - R;
const at = (im, x, y, c) => im.rows[y][x * im.ch + c];
const mae = (dx, dy) => { let s = 0, n = 0; for (let y = y0; y < y1; y += 4) for (let x = x0; x < x1; x += 4) for (let c = 0; c < 3; c++) { s += Math.abs(at(a, x, y, c) - at(b, x + dx, y + dy, c)); n++; } return s / n; };
let best = { mae: Infinity };
const zero = mae(0, 0);
for (let dy = -R; dy <= R; dy += STEP) for (let dx = -R; dx <= R; dx += STEP) { const m = mae(dx, dy); if (m < best.mae) best = { dx, dy, mae: m }; }
console.log(`zero-shift MAE ${zero.toFixed(2)}`);
console.log(`best shift dx ${best.dx} dy ${best.dy} MAE ${best.mae.toFixed(2)}`);
