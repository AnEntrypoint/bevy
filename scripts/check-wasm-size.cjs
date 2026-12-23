const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const dir = process.argv[2] || 'web/wasm';
const section = process.argv[3] || 'viewer';
const budget = JSON.parse(fs.readFileSync(path.join(__dirname, 'wasm-size-budget.json'), 'utf8'));
const MARK_BYTES = 64;
const pages = { viewer: { viewer: budget.gzippedBytes }, game: budget.gameGzippedBytes }[section];
if (!pages) {
  console.error('usage: check-wasm-size.cjs <dir> [viewer|game]');
  process.exit(2);
}
let failed = false;
const weigh = (label, files) => {
  let total = 0;
  for (const [name, limit] of Object.entries(files)) {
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
  console.log(`WASM-SIZE TOTAL ${label} gzipped ${total}`);
  return total;
};
const markOf = (image) => {
  for (let at = 0; at + MARK_BYTES <= image.length; at += 1) {
    const mark = image.subarray(at, at + MARK_BYTES);
    const zeroRun = mark.some((byte, i) => i > 0 && byte === 0 && mark[i - 1] === 0);
    if (!zeroRun && new Set(mark).size >= MARK_BYTES / 2 && mark.some((byte) => byte >= 128)) return mark;
  }
  throw new Error('the image has no stretch that would show it inside another file');
};
const totals = Object.fromEntries(Object.entries(pages).map(([page, files]) => [page, weigh(page, files)]));
if (section === 'game') {
  const builds = Object.values(pages).flatMap((files) => Object.keys(files)).filter((name) => name.endsWith('.wasm') && fs.existsSync(path.join(dir, name)));
  for (const [game, files] of Object.entries(budget.gamePackGzippedBytes)) {
    const own = weigh(game + ' files', files);
    for (const [page, total] of Object.entries(totals)) console.log(`WASM-SIZE TOTAL ${game} player on ${page} gzipped ${total + own}`);
    const mark = markOf(fs.readFileSync(path.join(__dirname, '..', 'testdata', game, game + '.osdt')));
    for (const name of builds.filter((name) => fs.readFileSync(path.join(dir, name)).includes(mark))) {
      console.log(`WASM-SIZE FAIL ${name} carries the ${game} image, which every player would download`);
      failed = true;
    }
  }
}
process.exit(failed ? 1 : 0);
