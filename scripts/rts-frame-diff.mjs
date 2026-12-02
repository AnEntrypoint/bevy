import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { decodePng } from '/workspace/oscraft/scripts/reference/png.mjs';
const [refDir, candDir, outDir, ticksArg] = process.argv.slice(2);
fs.mkdirSync(outDir, { recursive: true });
const want = new Set((ticksArg || '').split(',').filter(Boolean));
const crcTable = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const crc = (buf) => { let c = 0xffffffff; for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([len, td, c]); };
const encodeRgb = (w, h, rows) => { const raw = Buffer.alloc((w * 3 + 1) * h); for (let y = 0; y < h; y++) { raw[y * (w * 3 + 1)] = 0; Buffer.from(rows[y].buffer, rows[y].byteOffset, w * 3).copy(raw, y * (w * 3 + 1) + 1); } const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2; return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]); };
const names = fs.readdirSync(refDir).filter((f) => /^tick-\d{4}\.png$/.test(f)).sort();
const lines = [];
for (const name of names) {
  const tick = name.slice(5, 9);
  const cand = path.join(candDir, name);
  if (!fs.existsSync(cand)) { lines.push(`${tick} MISSING`); continue; }
  const a = decodePng(path.join(refDir, name)); const b = decodePng(cand);
  if (a.w !== b.w || a.h !== b.h) { lines.push(`${tick} SIZE ${a.w}x${a.h} vs ${b.w}x${b.h}`); continue; }
  let sum = 0;
  for (let y = 0; y < a.h; y++) for (let x = 0; x < a.w; x++) for (let c = 0; c < 3; c++) sum += Math.abs(a.rows[y][x * a.ch + c] - b.rows[y][x * b.ch + c]);
  const mae = sum / (a.w * a.h * 3);
  let meanRef = 0, meanCand = 0; for (let y = 0; y < a.h; y += 4) for (let x = 0; x < a.w; x++) { const oa = x * a.ch, ob = x * b.ch; meanRef += (a.rows[y][oa] + a.rows[y][oa+1] + a.rows[y][oa+2]) / 3; meanCand += (b.rows[y][ob] + b.rows[y][ob+1] + b.rows[y][ob+2]) / 3; }
  const n = (a.h / 4) * a.w; lines.push(`${tick} mae ${mae.toFixed(2)} meanRef ${(meanRef/n).toFixed(1)} meanCand ${(meanCand/n).toFixed(1)}`);
  if (want.has(tick) || want.has('all')) {
    const W = a.w * 2 + 8, H = a.h; const rows = [];
    if (a.ch !== 3 && a.ch !== 4) continue;
    for (let y = 0; y < H; y++) { const r = new Uint8Array(W * 3); r.fill(255); for (let x = 0; x < a.w; x++) for (let c = 0; c < 3; c++) r[x * 3 + c] = a.rows[y][x * a.ch + c]; const o = (a.w + 8) * 3; const src = b.rows[y]; for (let x = 0; x < a.w; x++) for (let c = 0; c < 3; c++) r[o + x * 3 + c] = src[x * b.ch + c]; rows.push(r); }
    fs.writeFileSync(path.join(outDir, `side-${tick}.png`), encodeRgb(W, H, rows));
  }
}
fs.writeFileSync(path.join(outDir, 'per-tick.txt'), lines.join('\n') + '\n');
console.log(lines.join('\n'));
