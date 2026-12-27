import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const [bundleDir, siteDir] = process.argv.slice(2);
if (!bundleDir || !siteDir) {
  console.error('usage: assemble-game-site.mjs <bundle-dir> <site-dir>');
  process.exit(2);
}
const fail = (message) => { console.error('assemble-game-site: ' + message); process.exit(1); };
const sha = (file) => crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');

const { game, gameWitness, version, files, planetSwitch, planetFiles } = JSON.parse(fs.readFileSync(path.join(bundleDir, 'manifest.json'), 'utf8'));
if (game !== 'bevy' || gameWitness !== 'PASS') fail('the bundle is not a witnessed bevy game');
if (!planetSwitch?.off || !planetFiles?.length) fail('the bundle names no planet switch and planet files');
for (const [name, expected] of Object.entries(files)) {
  if (path.relative(bundleDir, path.join(bundleDir, name)).startsWith('..')) fail('a listed path leaves the bundle: ' + name);
  if (sha(path.join(bundleDir, name)) !== expected) fail('changed since it was bundled: ' + name);
}
const missing = [planetSwitch.file, ...planetFiles].filter((name) => !files[name]);
if (missing.length) fail('the bundle lacks ' + missing.join(', '));

const leftOut = new Set(planetFiles);
const kept = Object.keys(files).filter((name) => !leftOut.has(name));
fs.rmSync(siteDir, { recursive: true, force: true });
for (const name of kept) {
  fs.mkdirSync(path.dirname(path.join(siteDir, name)), { recursive: true });
  fs.copyFileSync(path.join(bundleDir, name), path.join(siteDir, name));
}
fs.writeFileSync(path.join(siteDir, planetSwitch.file), planetSwitch.off);
fs.writeFileSync(path.join(siteDir, 'index.html'), '<!doctype html><html lang="en"><meta charset="utf-8"><title>bevy-jayzee game</title><link rel="icon" href="data:,"><a href="game/index.html">Play</a><script>location.replace((new URLSearchParams(location.search).has("room") ? "game/net.html" : "game/index.html") + location.search + location.hash)</script></html>\n');
fs.writeFileSync(path.join(siteDir, 'version.json'), JSON.stringify({ game, version, files: kept.length }) + '\n');
console.log('site: ' + kept.length + ' files without ' + planetFiles.length + ' planet files, version ' + version);
