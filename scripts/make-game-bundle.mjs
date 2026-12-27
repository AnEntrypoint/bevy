import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import planet from './lib/planet-files.cjs';

const [out, witness, version] = process.argv.slice(2);
if (!out || witness !== 'PASS' || !version) {
  console.error('usage: make-game-bundle.mjs <out-dir> PASS <version>');
  process.exit(2);
}
const web = path.join(import.meta.dirname, '..', 'web');
const sha = (buf) => crypto.createHash('sha256').update(buf).digest('hex');
const files = new Map();
const addTree = (sub) => {
  const base = path.join(web, sub);
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const abs = path.join(dir, entry.name);
      if (entry.name.startsWith('.')) continue;
      if (entry.isDirectory()) walk(abs);
      else files.set(path.posix.join(sub, path.relative(base, abs).split(path.sep).join('/')), abs);
    }
  };
  walk(base);
};
addTree('game');
addTree('vendor');
addTree('shell');
const planetFiles = planet.PLANET_FILES.map((name) => 'game/' + name);
const planetSwitch = { file: 'game/' + planet.SWITCH, on: planet.ALLOWED, off: planet.REFUSED };
const unpacked = [...planetFiles, planetSwitch.file, 'game/boot.mjs', 'game/whole-wasm.mjs', 'game/sizes.json', 'game/bevy-game-bare.js', 'game/bevy-game-bare_bg.wasm'].concat(['moba', 'bota'].flatMap((game) => ['game/packs/' + game + '/' + game + '.osdt', 'game/packs/' + game + '/attr_rules.txt'])).filter((name) => !files.has(name));
if (unpacked.length) {
  console.error('make-game-bundle: the build lacks ' + unpacked.join(', ') + '; run scripts/game-wasm-build.sh');
  process.exit(1);
}

const indexText = '<!doctype html><meta charset="utf-8"><title>bevy-jayzee game</title><a href="game/net.html">Play</a><script>location.replace("game/net.html" + location.search)</script>\n';

fs.rmSync(out, { recursive: true, force: true });
const manifestFiles = {};
for (const [rel, src] of files) {
  const to = path.join(out, rel);
  fs.mkdirSync(path.dirname(to), { recursive: true });
  fs.copyFileSync(src, to);
  manifestFiles[rel] = sha(fs.readFileSync(src));
}
fs.writeFileSync(path.join(out, 'index.html'), indexText);
manifestFiles['index.html'] = sha(Buffer.from(indexText));

const missing = [];
for (const rel of Object.keys(manifestFiles)) {
  if (!/\.(html|js|mjs)$/.test(rel) || rel.startsWith('vendor/xstate/')) continue;
  const text = fs.readFileSync(path.join(out, rel), 'utf8');
  const refs = [...text.matchAll(/(?:from\s+|import\(\s*|src=|href=)["'](\.{1,2}\/[^"']+)["']/g)].map((m) => m[1]);
  for (const ref of refs) {
    const target = path.normalize(path.join(path.dirname(path.join(out, rel)), ref));
    if (!fs.existsSync(target)) missing.push(rel + ' -> ' + ref);
  }
}
if (missing.length) {
  console.error('make-game-bundle: unresolved relative references: ' + missing.join('; '));
  process.exit(1);
}

const manifest = { game: 'bevy', version, gameWitness: witness, entry: 'index.html', planetSwitch, planetFiles, files: manifestFiles };
fs.writeFileSync(path.join(out, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log('bundle ' + out + ': ' + Object.keys(manifestFiles).length + ' files, version ' + version);
