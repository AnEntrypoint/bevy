import assert from 'node:assert/strict';
import test from 'node:test';
import { glbBytes, values } from './hero-rig.mjs';
import { slimmed } from './slim-model.mjs';

const FLOAT = 5126;

function crowded() {
  const chunks = [];
  const bufferViews = [];
  const add = (bytes, extra = {}) => {
    const byteOffset = chunks.reduce((sum, chunk) => sum + chunk.length, 0);
    chunks.push(bytes);
    bufferViews.push({ buffer: 0, byteOffset, byteLength: bytes.length, ...extra });
    return bufferViews.length - 1;
  };
  const floats = (list) => Buffer.from(Float32Array.from(list).buffer);
  add(Buffer.alloc(4000, 7));
  const mixed = add(floats([0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0]), { byteStride: 24 });
  const uv = add(floats([0, 0, 1, 0, 0, 1]));
  const indices = add(Buffer.from(Uint16Array.of(0, 1, 2, 0).buffer));
  const [ignored, colour] = [add(Buffer.alloc(3000, 1)), add(Buffer.from('the colour picture'))];
  const times = add(floats([0, 1]));
  const turns = add(floats([0, 0, 0, 1, 0, 1, 0, 0]));
  const vec3 = { bufferView: mixed, componentType: FLOAT, type: 'VEC3', count: 3 };
  const gltf = {
    asset: { version: '2.0', extras: { fit: { min: [0, 0, 0], max: [1, 1, 1] } } },
    buffers: [{ byteLength: 0 }],
    bufferViews,
    accessors: [
      { ...vec3, min: [0, 0, 0], max: [1, 1, 0] },
      { ...vec3, byteOffset: 12 },
      { bufferView: uv, componentType: FLOAT, type: 'VEC2', count: 3 },
      { bufferView: indices, componentType: 5123, type: 'SCALAR', count: 3 },
      { bufferView: times, componentType: FLOAT, type: 'SCALAR', count: 2 },
      { bufferView: turns, componentType: FLOAT, type: 'VEC4', count: 2 },
    ],
    images: [{ bufferView: ignored, mimeType: 'image/ktx2' }, { bufferView: colour, mimeType: 'image/ktx2' }],
    textures: [{ source: 0 }, { source: 1, sampler: 0 }],
    samplers: [{}],
    materials: [{ name: 'skin', doubleSided: true, normalTexture: { index: 0 }, pbrMetallicRoughness: { roughnessFactor: 0.5, baseColorTexture: { index: 1 }, metallicRoughnessTexture: { index: 0 } } }],
    meshes: [{ primitives: [{ attributes: { TANGENT: 1, POSITION: 0, NORMAL: 1, TEXCOORD_0: 2 }, indices: 3, material: 0 }] }],
    nodes: [{ mesh: 0 }],
    animations: [{ name: 'walk', samplers: [{ input: 4, output: 5 }], channels: [{ sampler: 0, target: { node: 0, path: 'rotation' } }] }],
  };
  const bin = Buffer.concat(chunks);
  gltf.buffers[0].byteLength = bin.length;
  return { gltf, bin };
}

test('a slimmed model keeps every number that is drawn and drops the rest', () => {
  const full = crowded();
  const slim = slimmed(full);
  const [before, after] = [full, slim].map((glb) => {
    const [primitive] = glb.gltf.meshes[0].primitives;
    const [sampler] = glb.gltf.animations[0].samplers;
    return [primitive.attributes.POSITION, primitive.attributes.NORMAL, primitive.attributes.TEXCOORD_0, primitive.indices, sampler.input, sampler.output].map((index) => [...values(glb, index)]);
  });
  assert.deepEqual(after, before);
  const { gltf, bin } = slim;
  const surface = gltf.materials[0].pbrMetallicRoughness;
  const image = gltf.images[gltf.textures[surface.baseColorTexture.index].source];
  const view = gltf.bufferViews[image.bufferView];
  assert.equal(bin.toString('utf8', view.byteOffset, view.byteOffset + view.byteLength), 'the colour picture');
  assert.deepEqual([gltf.images.length, gltf.textures.length, gltf.materials[0].normalTexture, surface.metallicRoughnessTexture, surface.roughnessFactor], [1, 1, undefined, undefined, 0.5]);
  assert.deepEqual(gltf.asset.extras, full.gltf.asset.extras);
  assert.equal(gltf.buffers[0].byteLength, bin.length);
  assert.ok(bin.length < 300, bin.length + ' bytes left of ' + full.bin.length);
  assert.ok(gltf.bufferViews.every((held) => held.byteOffset % 4 === 0));
  assert.equal(glbBytes(slim).readUInt32LE(8), glbBytes(slim).length);
  assert.equal(full.gltf.images.length, 2);
});

test('a model whose data runs past its buffer is refused', () => {
  const broken = crowded();
  broken.gltf.accessors[2].count = 100000;
  assert.throws(() => slimmed(broken), /past its buffer/);
});
