const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const out = process.argv[2];
if (!out) { console.error('usage: ship-planet-files.cjs <built site dir>'); process.exit(2); }

const BROTLI = ['bevy-jayzee-wasm_bg.wasm', 'planet-trees.bin'];
const GZIP_ONLY = ['planet-terrain.bin'];
const sizes = {};
for (const name of [...BROTLI, ...GZIP_ONLY]) {
  const bytes = fs.readFileSync(path.join(out, name));
  sizes[name] = { raw: bytes.length, gzip: zlib.gzipSync(bytes, { level: 6 }).length };
  if (!BROTLI.includes(name)) continue;
  const small = zlib.brotliCompressSync(bytes, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_LGWIN]: 24, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: bytes.length } });
  fs.writeFileSync(path.join(out, name + '.br'), small);
  sizes[name].br = small.length;
}
fs.writeFileSync(path.join(out, 'load-sizes.json'), JSON.stringify(sizes) + '\n');
console.log(JSON.stringify({ kind: 'planet-ship', sizes }));
