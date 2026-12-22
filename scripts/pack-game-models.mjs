import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const root = path.join(import.meta.dirname, '..');
const source = path.join(root, process.env.GAME_MODELS_SOURCE || 'web/wasm-rts/assets/rts/models');
const dest = path.join(root, 'web/game/assets/rts/models');
const level = process.env.GAME_MODELS_ZSTD_LEVEL || '19';
const packs = ['testdata/moba/moba.osdt', 'testdata/bota/bota.osdt'];
const SECTIONS = 27;
const UNIT_MODEL_AT = 76;

function unitModels(file) {
  const bytes = fs.readFileSync(path.join(root, file));
  const sections = new Map();
  for (let at = 16; at < 16 + SECTIONS * 16; at += 16) {
    sections.set(bytes.toString('latin1', at, at + 4), { offset: bytes.readUInt32LE(at + 4), count: bytes.readUInt32LE(at + 8), size: bytes.readUInt32LE(at + 12) });
  }
  const units = sections.get('UNIT');
  const strings = sections.get('STRS');
  if (!units || !strings) throw new Error(file + ' has no UNIT or STRS section');
  const names = new Set();
  for (let i = 0; i < units.count; i++) {
    const at = units.offset + i * units.size + UNIT_MODEL_AT;
    const from = strings.offset + bytes.readUInt32LE(at);
    const name = bytes.toString('utf8', from, from + bytes.readUInt16LE(at + 4));
    if (name) names.add(name);
  }
  return names;
}

function propModels() {
  const rules = fs.readFileSync(path.join(root, 'src/shell/scene_math.rs'), 'utf8');
  const table = /const PROP_MODELS[^=]*= \[([\s\S]*?)\n\];/.exec(rules);
  const names = table ? [...table[1].matchAll(/\("[^"]+", "([^"]+)"\)/g)].map((row) => row[1]) : [];
  if (names.length === 0) throw new Error('src/shell/scene_math.rs lists no prop models');
  return names;
}

function externalTextures(file) {
  const bytes = fs.readFileSync(file);
  if (bytes.toString('latin1', 0, 4) !== 'glTF') throw new Error(file + ' is not a glb');
  const gltf = JSON.parse(bytes.toString('utf8', 20, 20 + bytes.readUInt32LE(12)));
  return (gltf.images || []).flatMap((image) => (image.uri ? [image.uri.replace('.ktx2', '.png')] : []));
}

const names = [...new Set([...packs.flatMap((file) => [...unitModels(file)]), ...propModels()])].sort();
const absent = names.filter((name) => !fs.existsSync(path.join(source, name + '.glb')));
if (absent.length > 0) throw new Error('no model for ' + absent.join(', ') + ' in ' + source);
const files = names.map((name) => path.join(source, name + '.glb'));
const textures = [...new Set(files.flatMap(externalTextures))].sort();
const lost = textures.filter((uri) => uri.includes('..') || !fs.existsSync(path.join(source, uri)));
if (lost.length > 0) throw new Error('no texture ' + lost.join(', ') + ' in ' + source);

fs.rmSync(dest, { recursive: true, force: true });
fs.mkdirSync(dest, { recursive: true });
execFileSync('zstd', ['-q', '-f', '-T0', '-' + level, '--output-dir-flat', dest, ...files], { stdio: 'inherit' });
for (const uri of textures) {
  fs.mkdirSync(path.dirname(path.join(dest, uri)), { recursive: true });
  fs.copyFileSync(path.join(source, uri), path.join(dest, uri));
}
const packed = names.map((name) => fs.statSync(path.join(dest, name + '.glb.zst')).size);
const total = packed.reduce((sum, size) => sum + size, 0);
console.log('GAME_MODELS_PACKED ' + names.length + ' models ' + textures.length + ' textures ' + (total / 1048576).toFixed(1) + ' MB');
