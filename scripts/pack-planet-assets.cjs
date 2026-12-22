const fs = require('fs');
const path = require('path');

const [root, out] = process.argv.slice(2);
if (!root || !out) { console.error('usage: pack-planet-assets.cjs <assets/planet> <out dir>'); process.exit(2); }

const packs = {
  'planet-trees.bin': (key) => key === 'vegetation/tree_layers.bin' || (key.startsWith('vegetation/') && key.endsWith('.veg')),
  'planet-terrain.bin': (key) => key.startsWith('textures/'),
};

const collect = (dir) => fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? collect(path.join(dir, entry.name)) : [path.join(dir, entry.name)]));
const u32 = (value) => { const bytes = Buffer.alloc(4); bytes.writeUInt32LE(value); return bytes; };

const files = collect(root).sort();
for (const [name, takes] of Object.entries(packs)) {
  const entries = files.map((file) => [path.relative(root, file).split(path.sep).join('/'), file]).filter(([key]) => takes(key));
  if (!entries.length) throw new Error('no files for ' + name);
  const parts = [Buffer.from('PKG1'), u32(entries.length)];
  for (const [key, file] of entries) {
    const text = Buffer.from(key);
    const content = fs.readFileSync(file);
    parts.push(u32(text.length), text, u32(content.length), content);
  }
  const packed = Buffer.concat(parts);
  fs.writeFileSync(path.join(out, name), packed);
  console.log(JSON.stringify({ kind: 'planet-pack', name, files: entries.length, bytes: packed.length }));
}
