import fs from 'node:fs';
import zlib from 'node:zlib';
import { decodePng } from '/workspace/oscraft/scripts/reference/png.mjs';
const [refPath, candPath, outPath, xArg, yArg, sizeArg] = process.argv.slice(2);
const x0 = Number(xArg), y0 = Number(yArg), S = Number(sizeArg || 256);
const a = decodePng(refPath), b = decodePng(candPath);
const crcT = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const crc = (buf) => { let c = 0xffffffff; for (const v of buf) c = crcT[(c ^ v) & 0xff] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
const chunk = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); };
const W = S * 2 + 8, H = S;
const raw = Buffer.alloc((W * 3 + 1) * H);
for (let y = 0; y < H; y++) {
  raw[y * (W * 3 + 1)] = 0;
  for (let x = 0; x < S; x++) for (let c = 0; c < 3; c++) {
    raw[y * (W * 3 + 1) + 1 + x * 3 + c] = a.rows[y0 + y][(x0 + x) * a.ch + c];
    raw[y * (W * 3 + 1) + 1 + (S + 8 + x) * 3 + c] = b.rows[y0 + y][(x0 + x) * b.ch + c];
  }
}
const ih = Buffer.alloc(13); ih.writeUInt32BE(W, 0); ih.writeUInt32BE(H, 4); ih[8] = 8; ih[9] = 2;
fs.writeFileSync(outPath, Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]), chunk('IHDR', ih), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]));
const mean = (im, x0_, y0_) => { const s = [0,0,0]; for (let y = y0_; y < y0_ + S; y++) for (let x = x0_; x < x0_ + S; x++) for (let c = 0; c < 3; c++) s[c] += im.rows[y][x * im.ch + c]; return s.map((v) => (v / (S * S)).toFixed(2)).join(' / '); };
console.log('crop', x0, y0, S, 'ref mean R/G/B', mean(a, x0, y0), '| bevy mean R/G/B', mean(b, x0, y0));
