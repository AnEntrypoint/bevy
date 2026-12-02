import path from 'node:path';
import { decodePng } from '/workspace/oscraft/scripts/reference/png.mjs';
const [refDir, candDir, ticksArg] = process.argv.slice(2);
for (const t of ticksArg.split(',')) {
  const name = `tick-${t}.png`;
  const a = decodePng(path.join(refDir, name)); const b = decodePng(path.join(candDir, name));
  const skyEnd = Math.round(a.h * 0.37);
  const bias = [0, 0, 0], mae = [0, 0, 0], resid = [0, 0, 0], n = (a.h - skyEnd) * a.w;
  for (let y = skyEnd; y < a.h; y++) for (let x = 0; x < a.w; x++) for (let c = 0; c < 3; c++) {
    const d = a.rows[y][x * a.ch + c] - b.rows[y][x * b.ch + c]; bias[c] += d; mae[c] += Math.abs(d);
  }
  for (let c = 0; c < 3; c++) { bias[c] /= n; mae[c] /= n; }
  for (let y = skyEnd; y < a.h; y++) for (let x = 0; x < a.w; x++) for (let c = 0; c < 3; c++) {
    const d = a.rows[y][x * a.ch + c] - b.rows[y][x * b.ch + c]; resid[c] += Math.abs(d - bias[c]);
  }
  for (let c = 0; c < 3; c++) resid[c] /= n;
  const f = (v) => v.map((x) => x.toFixed(2)).join(' / ');
  console.log(`${t} ground bias R/G/B ${f(bias)} | MAE R/G/B ${f(mae)} | MAE after removing per-channel bias ${f(resid)}`);
}
