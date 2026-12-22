const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const dir = process.argv[2] || 'web/wasm';
const budget = JSON.parse(fs.readFileSync(path.join(__dirname, 'wasm-size-budget.json'), 'utf8'));
let failed = false;
let total = 0;
for (const [name, limit] of Object.entries(budget.gzippedBytes)) {
  const file = path.join(dir, name);
  if (!fs.existsSync(file)) {
    console.log(`WASM-SIZE FAIL ${name} is missing`);
    failed = true;
    continue;
  }
  const bytes = fs.readFileSync(file);
  const gzipped = zlib.gzipSync(bytes, { level: 6 }).length;
  total += gzipped;
  const over = gzipped > limit;
  failed = failed || over;
  console.log(`WASM-SIZE ${over ? 'FAIL' : 'PASS'} ${name} ${bytes.length} bytes, gzipped ${gzipped} of at most ${limit}`);
}
console.log(`WASM-SIZE TOTAL gzipped ${total}`);
process.exit(failed ? 1 : 0);
