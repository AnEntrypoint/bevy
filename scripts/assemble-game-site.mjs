import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const [bundleDir, planetDir, siteDir] = process.argv.slice(2);
if (!bundleDir || !planetDir || !siteDir) {
  console.error('usage: assemble-game-site.mjs <bundle-dir> <planet-build-dir> <site-dir>');
  process.exit(2);
}
const fail = (message) => { console.error('assemble-game-site: ' + message); process.exit(1); };
const sha = (file) => crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');

const { game, gameWitness, version, files } = JSON.parse(fs.readFileSync(path.join(bundleDir, 'manifest.json'), 'utf8'));
if (game !== 'bevy' || gameWitness !== 'PASS') fail('the bundle is not a witnessed bevy game');
for (const [name, expected] of Object.entries(files)) {
  if (path.relative(bundleDir, path.join(bundleDir, name)).startsWith('..')) fail('a listed path leaves the bundle: ' + name);
  if (sha(path.join(bundleDir, name)) !== expected) fail('changed since it was bundled: ' + name);
}
for (const needed of ['index.html', 'wasm-boot.js', 'planet-room.mjs', 'bevy-jayzee-wasm.js', 'bevy-jayzee-wasm_bg.wasm']) {
  if (!fs.existsSync(path.join(planetDir, needed))) fail('the planet build lacks ' + needed);
}

fs.rmSync(siteDir, { recursive: true, force: true });
fs.cpSync(planetDir, siteDir, { recursive: true, filter: (from) => !/\.(names|complete)$|(^|\/)built$/.test(from) });
for (const name of Object.keys(files).filter((name) => name !== 'index.html')) {
  fs.mkdirSync(path.dirname(path.join(siteDir, name)), { recursive: true });
  fs.copyFileSync(path.join(bundleDir, name), path.join(siteDir, name));
}

const front = fs.readFileSync(path.join(siteDir, 'index.html'), 'utf8');
const links = '<nav style="display:flex;gap:16px;font-size:14px">' + [['?play=1', 'Walk the beach'], ['game/net.html', 'Play MOBA and BOTA']].map(([href, label]) => '<a style="color:#7fc8ff" href="' + href + '">' + label + '</a>').join('') + '</nav>';
if (!front.includes('</h1>')) fail('the front page has no heading to put the links beside');
fs.writeFileSync(path.join(siteDir, 'index.html'), front.replace('</h1>', () => '</h1>' + links));
fs.writeFileSync(path.join(siteDir, 'version.json'), JSON.stringify({ game, version, planet: process.env.PLANET_COMMIT ?? '' }) + '\n');
console.log('site: the planet page at the root and the game under game/, version ' + version);
