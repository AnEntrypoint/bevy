import path from 'node:path';
import fs from 'node:fs';
import { decodePng } from '/workspace/oscraft/scripts/reference/png.mjs';
const [refDir, candDir, ticksArg] = process.argv.slice(2);
const ticks = ticksArg.split(',');
const horizonRow = 0.5;
for (const t of ticks) {
  const name = `tick-${t}.png`;
  const a = decodePng(path.join(refDir, name)); const b = decodePng(path.join(candDir, name));
  const band = { sky: [0, 0], ground: [0, 0] };
  const h = a.h;
  const skyEnd = Math.round(h * 0.37);
  let sky = 0, skyN = 0, ground = 0, groundN = 0, groundBias = 0, skyBias = 0;
  for (let y = 0; y < h; y++) for (let x = 0; x < a.w; x++) for (let c = 0; c < 3; c++) {
    const d = a.rows[y][x * a.ch + c] - b.rows[y][x * b.ch + c];
    if (y < skyEnd) { sky += Math.abs(d); skyN++; skyBias += d; } else { ground += Math.abs(d); groundN++; groundBias += d; }
  }
  console.log(`${t} sky MAE ${(sky/skyN).toFixed(2)} bias ${(skyBias/skyN).toFixed(2)} | ground MAE ${(ground/groundN).toFixed(2)} bias ${(groundBias/groundN).toFixed(2)}`);
}
