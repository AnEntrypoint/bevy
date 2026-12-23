const WIDTH = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT2: 4, MAT3: 9, MAT4: 16 };
const SIZE = { 5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4 };
const DRAWN = ['POSITION', 'NORMAL', 'TEXCOORD_0', 'JOINTS_0', 'WEIGHTS_0'];

function rowsOf({ gltf, bin }, accessor) {
  const size = WIDTH[accessor.type] * SIZE[accessor.componentType];
  if (accessor.sparse || accessor.bufferView === undefined || !(size > 0)) throw new Error('an accessor without plain data');
  const view = gltf.bufferViews[accessor.bufferView];
  const stride = view.byteStride || size;
  const from = (view.byteOffset || 0) + (accessor.byteOffset || 0);
  if (from + (accessor.count - 1) * stride + size > bin.length) throw new Error('an accessor past its buffer');
  const rows = Buffer.alloc(accessor.count * size);
  for (let row = 0; row < accessor.count; row++) bin.copy(rows, row * size, from + row * stride, from + row * stride + size);
  return rows;
}

function drawnMaterial(material, textureOf) {
  const { pbrMetallicRoughness: surface, normalTexture, occlusionTexture, emissiveTexture, extensions, ...kept } = material;
  if (!surface) return kept;
  const { baseColorTexture, metallicRoughnessTexture, ...factors } = surface;
  return { ...kept, pbrMetallicRoughness: baseColorTexture ? { ...factors, baseColorTexture: { ...baseColorTexture, index: textureOf(baseColorTexture.index) } } : factors };
}

export function slimmed(glb) {
  const { gltf } = glb;
  const chunks = [];
  let length = 0;
  const bufferViews = [];
  const place = (bytes) => {
    const padded = Buffer.concat([bytes, Buffer.alloc((4 - (bytes.length % 4)) % 4)]);
    bufferViews.push({ buffer: 0, byteOffset: length, byteLength: bytes.length });
    chunks.push(padded);
    length += padded.length;
    return bufferViews.length - 1;
  };
  const keeper = (list, make) => {
    const kept = [];
    const places = new Map();
    const of = (index) => {
      if (!places.has(index)) {
        places.set(index, kept.length);
        kept.push(null);
        kept[places.get(index)] = make(list[index]);
      }
      return places.get(index);
    };
    return { kept, of };
  };
  const accessors = keeper(gltf.accessors, ({ byteOffset, ...accessor }) => ({ ...accessor, bufferView: place(rowsOf(glb, { byteOffset, ...accessor })) }));
  const images = keeper(gltf.images, (image) => {
    if (image.bufferView === undefined) return image;
    const { byteOffset = 0, byteLength } = gltf.bufferViews[image.bufferView];
    return { ...image, bufferView: place(glb.bin.subarray(byteOffset, byteOffset + byteLength)) };
  });
  const textures = keeper(gltf.textures, ({ extensions, ...texture }) => ({ ...texture, source: images.of(texture.source) }));
  const meshes = gltf.meshes?.map(({ weights, ...mesh }) => ({
    ...mesh,
    primitives: mesh.primitives.map(({ targets, extensions, ...primitive }) => ({
      ...primitive,
      attributes: Object.fromEntries(DRAWN.filter((name) => primitive.attributes[name] !== undefined).map((name) => [name, accessors.of(primitive.attributes[name])])),
      ...(primitive.indices === undefined ? {} : { indices: accessors.of(primitive.indices) }),
    })),
  }));
  const skins = gltf.skins?.map((skin) => (skin.inverseBindMatrices === undefined ? skin : { ...skin, inverseBindMatrices: accessors.of(skin.inverseBindMatrices) }));
  const animations = gltf.animations?.map((animation) => ({ ...animation, samplers: animation.samplers.map((sampler) => ({ ...sampler, input: accessors.of(sampler.input), output: accessors.of(sampler.output) })) }));
  const materials = gltf.materials?.map((material) => drawnMaterial(material, textures.of));
  const given = Object.entries({ meshes, skins, animations, materials }).filter(([, list]) => list);
  const lists = Object.entries({ accessors: accessors.kept, bufferViews, images: images.kept, textures: textures.kept });
  const slim = { ...gltf, ...Object.fromEntries(given) };
  for (const [name, list] of lists) {
    if (list.length > 0) slim[name] = list;
    else delete slim[name];
  }
  slim.buffers = [{ byteLength: length }];
  return { gltf: slim, bin: Buffer.concat(chunks) };
}
