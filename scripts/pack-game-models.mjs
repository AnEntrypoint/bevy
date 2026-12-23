import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { glbBytes, readGlb, rigged, walksLikeAHuman } from './lib/hero-rig.mjs';
import { slimmed } from './lib/slim-model.mjs';

const root = path.join(import.meta.dirname, '..');
const source = path.join(root, process.env.GAME_MODELS_SOURCE || 'web/wasm-rts/assets/rts/models');
const dest = path.join(root, 'web/game/assets/rts/models');
const level = process.env.GAME_MODELS_ZSTD_LEVEL || '19';
const packs = ['testdata/moba/moba.osdt', 'testdata/bota/bota.osdt'];
const SECTIONS = 27;
const UNIT_MODEL_AT = 76;
const MAX_JOINTS = 256;
const CLIP_RATE = 24;
const CLIPS = ['idle', 'walk', 'run', 'attack', 'cast', 'death'];
const CLIP_FILE = path.join(root, 'wasm-game/src/models/humanoid_clips.bin');

function sampled(channel, time) {
  const { times, values, width } = channel;
  let hi = times.findIndex((at) => at >= time - 1e-4);
  if (hi < 0) hi = times.length - 1;
  const lo = Math.max(0, hi - 1);
  const span = times[hi] - times[lo];
  const share = span > 0 ? Math.min(1, Math.max(0, (time - times[lo]) / span)) : 0;
  const from = values.slice(lo * width, lo * width + width);
  const to = values.slice(hi * width, hi * width + width);
  const turned = width === 4 && from.reduce((sum, v, i) => sum + v * to[i], 0) < 0 ? -1 : 1;
  const mixed = from.map((v, i) => v * (1 - share) + turned * to[i] * share);
  if (width !== 4) return mixed;
  const length = Math.hypot(...mixed);
  return mixed.map((v) => v / length);
}

function packClips(libraryFile, mapFile) {
  const library = JSON.parse(fs.readFileSync(libraryFile, 'utf8'));
  const { bones } = JSON.parse(fs.readFileSync(mapFile, 'utf8'));
  const order = Object.keys(library.rest).filter((bone) => bones[bone]);
  const out = [];
  const u8 = (v) => out.push(Buffer.from([v]));
  const u32 = (v) => { const b = Buffer.alloc(4); b.writeUInt32LE(v); out.push(b); };
  const f32 = (values) => { const b = Buffer.alloc(values.length * 4); values.forEach((v, i) => b.writeFloatLE(v, i * 4)); out.push(b); };
  const i16 = (values) => { const b = Buffer.alloc(values.length * 2); values.forEach((v, i) => b.writeInt16LE(Math.round(v * 32767), i * 2)); out.push(b); };
  out.push(Buffer.from('HUM1', 'latin1'));
  f32([library.hipsHeight, library.hipsParentScale]);
  u32(order.length);
  for (const bone of order) {
    const name = Buffer.from(bones[bone], 'utf8');
    u8(name.length);
    out.push(name);
    const { translation, rotation, parentWorld } = library.rest[bone];
    f32([...translation, ...rotation, ...parentWorld]);
  }
  u32(CLIPS.length);
  for (const name of CLIPS) {
    const clip = library.clips.find((row) => row.name === name);
    if (!clip) throw new Error('the library has no ' + name + ' clip');
    const frames = Math.round(clip.duration * CLIP_RATE) + 1;
    const channel = (bone, kind) => {
      const found = clip.channels.find((row) => row.bone === bone && row.path === kind);
      if (!found) throw new Error(name + ' has no ' + kind + ' of ' + bone);
      return found;
    };
    u32(frames);
    for (let frame = 0; frame < frames; frame++) {
      for (const bone of order) i16(sampled(channel(bone, 'rotation'), frame / CLIP_RATE));
    }
    for (let frame = 0; frame < frames; frame++) f32(sampled(channel('hips', 'translation'), frame / CLIP_RATE));
  }
  const packed = Buffer.concat(out);
  fs.writeFileSync(CLIP_FILE, packed);
  console.log('HUMANOID_CLIPS_PACKED ' + CLIPS.length + ' clips ' + order.length + ' bones ' + packed.length + ' bytes');
}

const clipsAt = process.argv.indexOf('--clips');
if (clipsAt > 0) {
  const [libraryFile, mapFile] = process.argv.slice(clipsAt + 1);
  if (!libraryFile || !mapFile) throw new Error('usage: pack-game-models.mjs --clips <library.json> <humanoid.json>');
  packClips(libraryFile, mapFile);
  process.exit(0);
}

function motionOf(file, glb) {
  const { gltf } = glb;
  const joints = new Set((gltf.skins || []).flatMap((skin) => skin.joints));
  if (joints.size > MAX_JOINTS) throw new Error(file + ' has ' + joints.size + ' joints, more than the ' + MAX_JOINTS + ' a WebGL2 uniform buffer holds');
  const named = new Set([...joints].map((joint) => gltf.nodes[joint].name));
  if (named.has('Hips') && named.has('LeftToeBase') && named.has('RightToeBase')) return walksLikeAHuman(glb) ? 'humanoid' : 'wholeBody';
  return (gltf.animations || []).length > 0 ? 'ownClips' : 'still';
}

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

const heroMarks = JSON.parse(fs.readFileSync(path.join(root, 'scripts/hero-joints.json'), 'utf8'));
const props = new Set(propModels());
const motions = {};
const unrigged = [];
let heroesRigged = 0;
const staging = fs.mkdtempSync(path.join(os.tmpdir(), 'game-models-'));
try {
  const shipped = files.map((file, at) => {
    const glb = readGlb(file);
    let motion = motionOf(file, glb);
    let drawn = glb;
    if (motion === 'wholeBody' && heroMarks[names[at]]) {
      const hero = rigged(glb, heroMarks[names[at]]);
      if (walksLikeAHuman(hero)) {
        drawn = hero;
        motion = 'humanoid';
        heroesRigged++;
      } else unrigged.push(names[at]);
    }
    if (motion !== 'still' && props.has(names[at])) throw new Error(names[at] + ' is a prop with a moving skeleton: scene.rs places props without joints');
    motions[motion] = (motions[motion] || 0) + 1;
    const slim = path.join(staging, names[at] + '.glb');
    fs.writeFileSync(slim, glbBytes(slimmed(drawn)));
    return slim;
  });
  fs.rmSync(dest, { recursive: true, force: true });
  fs.mkdirSync(dest, { recursive: true });
  execFileSync('zstd', ['-q', '-f', '-T0', '-' + level, '--output-dir-flat', dest, ...shipped], { stdio: 'inherit' });
} finally {
  fs.rmSync(staging, { recursive: true, force: true });
}
for (const uri of textures) {
  fs.mkdirSync(path.dirname(path.join(dest, uri)), { recursive: true });
  fs.copyFileSync(path.join(source, uri), path.join(dest, uri));
}
const packed = names.map((name) => fs.statSync(path.join(dest, name + '.glb.zst')).size);
const total = packed.reduce((sum, size) => sum + size, 0);
if (unrigged.length > 0) console.log('HEROES_NOT_RIGGED ' + unrigged.join(' '));
console.log('GAME_MODELS_PACKED ' + names.length + ' models ' + textures.length + ' textures ' + (total / 1048576).toFixed(1) + ' MB ' + JSON.stringify(motions) + ' heroesRigged ' + heroesRigged);
