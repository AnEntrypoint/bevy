import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const dir = process.argv[2];
if (!dir) {
  console.error('usage: game-sizes.mjs <built web/game>');
  process.exit(2);
}
const packs = fs.readdirSync(path.join(dir, 'packs')).flatMap((game) => fs.readdirSync(path.join(dir, 'packs', game)).map((name) => path.join('packs', game, name)));
const files = fs.readdirSync(dir).filter((name) => name.endsWith('_bg.wasm')).concat(packs.filter((name) => name.endsWith('.osdt')));
const sizes = Object.fromEntries(files.map((name) => {
  const bytes = fs.readFileSync(path.join(dir, name));
  return [path.basename(name), [bytes.length, zlib.gzipSync(bytes, { level: 6 }).length]];
}));
fs.writeFileSync(path.join(dir, 'sizes.json'), JSON.stringify(sizes) + '\n');
console.log('GAME-SIZES ' + JSON.stringify(sizes));
