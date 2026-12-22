import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { moved, multiply, readGlb, glbBytes, rigged, values, walksLikeAHuman, worldsOf } from './hero-rig.mjs';

const root = path.join(import.meta.dirname, '../..');
const MARKS = { hips: [0, 0.5], neck: [0, 0.8], head: [0, 0.84], shoulder: [0.18, 0.74], elbow: [0.25, 0.6], wrist: [0.31, 0.48], fingers: [0.35, 0.4], hip: [0.07, 0.46], knee: [0.07, 0.27], ankle: [0.07, 0.08] };
const SKELETON = {
  root: [null, [0, 0, 0]], Hips: ['root', [0, 0.8, 0]], Spine: ['Hips', [0, 0.95, 0]], Spine1: ['Spine', [0, 1.1, 0]], Spine2: ['Spine1', [0, 1.25, 0]], Neck: ['Spine2', [0, 1.4, 0]], Head: ['Neck', [0, 1.5, 0]], Head_end: ['Head', [0, 1.7, 0]],
};
for (const [side, sign] of [['Left', 1], ['Right', -1]]) {
  const row = (bone, parent, at) => { SKELETON[side + bone] = [parent === 'Spine2' || parent === 'Hips' ? parent : side + parent, [at[0] * sign, at[1], at[2]]]; };
  row('Shoulder', 'Spine2', [0.08, 1.35, 0]);
  row('Arm', 'Shoulder', [0.2, 1.35, 0]);
  row('ForeArm', 'Arm', [0.5, 1.33, 0]);
  row('Hand', 'ForeArm', [0.75, 1.3, 0]);
  row('Hand_end', 'Hand', [0.95, 1.28, 0]);
  row('UpLeg', 'Hips', [0.12, 0.75, 0]);
  row('Leg', 'UpLeg', [0.12, 0.42, 0]);
  row('Foot', 'Leg', [0.12, 0.12, 0]);
  row('ToeBase', 'Foot', [0.12, 0.03, 0.15]);
  row('ToeBase_end', 'ToeBase', [0.12, 0.03, 0.25]);
}
const NAMES = Object.keys(SKELETON);

function mannequin() {
  const positions = [];
  const normals = [];
  const triangles = [];
  const parts = [];
  const block = (part, from, to, half, cuts = 8) => {
    const corner = (u, v, w) => from.map((start, i) => start + (to[i] - start) * v + [u * half[0], 0, w * half[1]][i]);
    const face = (spot, normal) => {
      const first = positions.length / 3;
      for (let i = 0; i <= cuts; i++) for (let j = 0; j <= cuts; j++) { positions.push(...spot(i / cuts, j / cuts)); normals.push(...normal); parts.push(part); }
      for (let i = 0; i < cuts; i++) for (let j = 0; j < cuts; j++) { const a = first + i * (cuts + 1) + j; triangles.push(a, a + 1, a + cuts + 1, a + 1, a + cuts + 2, a + cuts + 1); }
    };
    for (const side of [-1, 1]) {
      face((a, b) => corner(side, a, b * 2 - 1), [side, 0, 0]);
      face((a, b) => corner(a * 2 - 1, b, side), [0, 0, side]);
      face((a, b) => corner(a * 2 - 1, side < 0 ? 0 : 1, b * 2 - 1), [0, side, 0]);
    }
  };
  block('trunk', [0, 0.45, 0], [0, 0.8, 0], [0.15, 0.08]);
  block('head', [0, 0.78, 0], [0, 1, 0], [0.09, 0.09]);
  for (const sign of [1, -1]) {
    block('arm', [0.18 * sign, 0.77, 0], [0.36 * sign, 0.38, 0], [0.04, 0.035]);
    block('leg', [0.07 * sign, 0, 0], [0.07 * sign, 0.5, 0], [0.055, 0.055]);
    block('foot', [0.07 * sign, 0, 0.06], [0.07 * sign, 0.06, 0.06], [0.05, 0.1]);
  }
  const count = positions.length / 3;
  const buffers = [
    Buffer.from(Float32Array.from(positions).buffer), Buffer.from(Float32Array.from(normals).buffer), Buffer.from(Uint32Array.from(triangles).buffer),
    Buffer.from(new Uint16Array(count * 4).buffer), Buffer.from(Float32Array.from({ length: count * 4 }, (_, i) => (i % 4 === 0 ? 1 : 0)).buffer),
    Buffer.from(Float32Array.from(NAMES.flatMap(() => [40, 0, 0, 0, 0, 90, 0, 0, 0, 0, 40, 0, 1, -2, 1, 1])).buffer),
  ];
  let offset = 0;
  const bufferViews = buffers.map((bytes) => { const view = { buffer: 0, byteOffset: offset, byteLength: bytes.length }; offset += bytes.length; return view; });
  const shape = [['VEC3', 5126, count], ['VEC3', 5126, count], ['SCALAR', 5125, triangles.length], ['VEC4', 5123, count], ['VEC4', 5126, count], ['MAT4', 5126, NAMES.length]];
  const nodes = [{ name: 'body', mesh: 0, skin: 0 }, ...NAMES.map((name) => {
    const [parent, at] = SKELETON[name];
    const children = NAMES.flatMap((other, k) => (SKELETON[other][0] === name ? [k + 1] : []));
    const translation = parent ? at.map((v, i) => (v - SKELETON[parent][1][i]) * 100) : [0, 0, 0];
    return { name, translation, ...(parent ? {} : { scale: [0.01, 0.01, 0.01] }), ...(children.length > 0 ? { children } : {}) };
  })];
  const gltf = {
    asset: { version: '2.0' }, scene: 0, scenes: [{ nodes: [0, 1] }], nodes,
    skins: [{ joints: NAMES.map((_, k) => k + 1), inverseBindMatrices: 5 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0, NORMAL: 1, JOINTS_0: 3, WEIGHTS_0: 4 }, indices: 2 }] }],
    accessors: shape.map(([type, componentType, total], bufferView) => ({ bufferView, type, componentType, count: total })),
    bufferViews, buffers: [{ byteLength: offset }],
  };
  return { glb: { gltf, bin: Buffer.concat(buffers) }, parts };
}

const { glb: source, parts } = mannequin();
const before = Buffer.from(source.bin);
const hero = rigged(source, MARKS);
const { worlds } = worldsOf(hero.gltf);
const spotOf = (name) => worlds[NAMES.indexOf(name) + 1].slice(12, 15);
const joints = values(hero, 3);
const weights = values(hero, 4);
const shareOf = (vertex, bones) => [0, 1, 2, 3].reduce((sum, k) => sum + (bones.test(NAMES[joints[vertex * 4 + k]]) ? weights[vertex * 4 + k] : 0), 0);

test('a body with junk binds fails the walk test and its rig passes it', () => {
  assert.equal(walksLikeAHuman(source), false);
  assert.equal(walksLikeAHuman(hero), true);
  assert.ok(source.bin.equals(before));
});

test('the rest pose draws the mesh where it stands', () => {
  const positions = values(hero, 0);
  const binds = values(hero, 5);
  const palette = NAMES.map((_, k) => multiply(worlds[k + 1], Array.from(binds.subarray(k * 16, k * 16 + 16))));
  for (let i = 0; i < positions.length / 3; i++) {
    const at = Array.from(positions.subarray(i * 3, i * 3 + 3));
    const drawn = [0, 0, 0];
    for (let k = 0; k < 4; k++) moved(palette[joints[i * 4 + k]], at).forEach((v, c) => { drawn[c] += v * weights[i * 4 + k]; });
    drawn.forEach((v, c) => assert.ok(Math.abs(v - at[c]) < 1e-4, 'vertex ' + i));
  }
});

test('hanging arms are raised level without changing their length', () => {
  for (const [side, sign] of [['Left', 1], ['Right', -1]]) {
    const [shoulder, elbow, wrist] = ['Arm', 'ForeArm', 'Hand'].map((bone) => spotOf(side + bone));
    assert.ok(Math.abs(shoulder[1] - wrist[1]) < 0.06);
    assert.ok((wrist[0] - shoulder[0]) * sign > 0.25);
    assert.ok(Math.abs(Math.hypot(...elbow.map((v, i) => v - shoulder[i])) - Math.hypot(0.07, 0.14)) < 0.01);
  }
});

test('the flanks stay with the trunk, the head with the head and each leg with its side', () => {
  const positions = values(source, 0);
  for (const [i, part] of parts.entries()) {
    const [x, y] = [positions[i * 3], positions[i * 3 + 1]];
    if (part === 'trunk' && y < 0.65) assert.ok(shareOf(i, /Arm|Hand/) < 0.1, 'flank ' + x + ' ' + y + ' ' + shareOf(i, /Arm|Hand/));
    if (part === 'head' && y > 0.93) assert.ok(shareOf(i, /^Head$/) > 0.9, 'head ' + y);
    if (part === 'leg' && y < 0.3) assert.ok(shareOf(i, x > 0 ? /^Left.*(Leg|Foot|Toe)/ : /^Right.*(Leg|Foot|Toe)/) > 0.9, 'leg ' + x + ' ' + y);
    if (part === 'arm' && y < 0.55) assert.ok(shareOf(i, x > 0 ? /^Left.*(Arm|Hand)/ : /^Right.*(Arm|Hand)/) > 0.9, 'arm ' + x + ' ' + y);
  }
});

test('a stand under the feet is cut off and the body stands on the ground', () => {
  const lifted = rigged(source, { ...MARKS, stand: 0.03 });
  const heights = values(lifted, 0).filter((_, i) => i % 3 === 1);
  assert.ok(Math.abs(Math.min(...heights)) < 1e-6);
  assert.ok(Math.abs(Math.max(...heights) - 0.97) < 1e-3);
  assert.equal(walksLikeAHuman(lifted), true);
});

test('a rigged body is sized by the pose it was drawn in, not by its raised arms', () => {
  const spanOf = (list, axis) => { const row = list.filter((_, i) => i % 3 === axis); return [Math.min(...row), Math.max(...row)]; };
  const drawn = values(source, 0);
  const shipped = values(hero, 0);
  const { min, max } = hero.gltf.asset.extras.fit;
  for (const axis of [0, 1, 2]) assert.deepEqual([min[axis], max[axis]], spanOf(drawn, axis));
  const [left, right] = spanOf(shipped, 0);
  assert.ok(right - left > (max[0] - min[0]) * 1.2);
  assert.equal(source.gltf.asset.extras, undefined);
  const cut = rigged(source, { ...MARKS, stand: 0.03 }).gltf.asset.extras.fit;
  assert.deepEqual([cut.min[0], cut.max[0]], [min[0], max[0]]);
  assert.ok(Math.abs(cut.max[1] - 0.97) < 1e-3 && Math.abs(cut.min[1]) < 1e-6);
});

test('a worn prop cut from the body is rigid on its bone, moved by its slide and joined to nothing else', () => {
  const slide = [0, 0.05, 0];
  const worn = [{ bone: 'Spine2', path: [[-0.07, 0.35, 0.055], [-0.07, 0.2, 0.055]], radius: 0.05, slide, cut: true }];
  const dressed = rigged(source, { ...MARKS, worn });
  const [before, after] = [values(source, 0), values(dressed, 0)];
  const [slots, shares] = [values(dressed, 3), values(dressed, 4)];
  const order = values(dressed, 2);
  const near = (i) => { const y = Math.min(0.35, Math.max(0.2, before[i * 3 + 1])); return Math.hypot(before[i * 3] + 0.07, before[i * 3 + 1] - y, before[i * 3 + 2] - 0.055) <= 0.05; };
  const held = parts.map((_, i) => near(i));
  assert.ok(held.filter(Boolean).length > 10);
  held.forEach((own, i) => {
    if (!own) return;
    assert.equal(NAMES[slots[i * 4]], 'Spine2');
    assert.ok(Math.abs(shares[i * 4] - 1) < 1e-6);
    slide.forEach((v, c) => assert.ok(Math.abs(after[i * 3 + c] - before[i * 3 + c] - v) < 1e-5));
  });
  for (let t = 0; t < order.length; t += 3) {
    const [a, b, c] = order.subarray(t, t + 3);
    if (a !== b && b !== c) assert.ok(held[a] === held[b] && held[b] === held[c], 'triangle ' + t / 3);
  }
});

test('a rigged body survives being written and read', () => {
  const folder = fs.mkdtempSync(path.join(process.env.RUNNER_TEMP || '/tmp', 'hero-rig-'));
  try {
    const file = path.join(folder, 'hero.glb');
    fs.writeFileSync(file, glbBytes(hero));
    const read = readGlb(file);
    assert.deepEqual(read.gltf, hero.gltf);
    assert.ok(read.bin.subarray(0, hero.bin.length).equals(hero.bin));
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test('the packer and the game share one walk test', () => {
  const game = fs.readFileSync(path.join(root, 'wasm-game/src/models/rig.rs'), 'utf8');
  const packer = fs.readFileSync(path.join(root, 'scripts/lib/hero-rig.mjs'), 'utf8');
  for (const name of ['BIND_SLACK', 'HIGHEST_ANKLE', 'WIDEST_LEG']) {
    const theirs = new RegExp('const ' + name + ': f32 = ([0-9.]+);').exec(game);
    const ours = new RegExp('const ' + name + ' = ([0-9.]+);').exec(packer);
    assert.ok(theirs && ours, name);
    assert.equal(Number(ours[1]), Number(theirs[1]), name);
  }
});

test('every marked hero has every mark', () => {
  const heroes = JSON.parse(fs.readFileSync(path.join(root, 'scripts/hero-joints.json'), 'utf8'));
  assert.equal(Object.keys(heroes).length, 24);
  for (const [name, marks] of Object.entries(heroes)) {
    for (const mark of ['hips', 'neck', 'head', 'hip', 'knee', 'ankle']) assert.ok(marks[mark]?.length >= 2, name + ' ' + mark);
    assert.ok(['shoulder', 'elbow', 'wrist', 'fingers'].every((mark) => marks[mark]) || !marks.shoulder, name + ' arms');
  }
});
