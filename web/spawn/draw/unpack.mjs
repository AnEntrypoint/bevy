import { brings } from "../device/lasting.mjs";
import { again } from "../device/again.mjs";

const PLACES = { draco: "../../vendor/gltf/draco.wasm", basis: "../../vendor/gltf/basis.wasm" };
const BC7 = 6, RGBA = 13;
export const reads = { async bytes(url) { const { answer, bytes } = await brings(url); if (bytes === null) throw new Error(url.pathname + ": HTTP " + answer.status); return bytes; } };

const once = (make) => { let held = null; return () => (held ??= make().catch((error) => { held = null; throw error; })); };
const binary = (name) => reads.bytes(new URL(PLACES[name], import.meta.url));
const meshoptOf = once(async () => { const { MeshoptDecoder } = await again(() => import("../../vendor/gltf/meshopt.mjs")); await MeshoptDecoder.ready; return MeshoptDecoder; });
const dracoOf = once(async () => { const [{ default: make }, wasmBinary] = await Promise.all([again(() => import("../../vendor/gltf/draco.mjs")), binary("draco")]); return make({ wasmBinary }); });
const basisOf = once(async () => { const [{ default: make }, wasmBinary] = await Promise.all([again(() => import("../../vendor/gltf/basis.mjs")), binary("basis")]), kit = await make({ wasmBinary }); kit.initializeBasis(); return kit; });

export const PACKED_VIEWS = ["EXT_meshopt_compression", "KHR_meshopt_compression"], PACKED_FACES = "KHR_draco_mesh_compression";
export const packedView = (view) => { for (const name of PACKED_VIEWS) if (view.extensions?.[name]) return view.extensions[name]; return null; };
export async function unpackAll({ views, faces }) {
  const [meshopt, draco] = await Promise.all([views.length ? meshoptOf() : null, faces.length ? dracoOf() : null]), open = new Map(views.map(([i, its, from]) => [i, unpackView(meshopt, its, from)]));
  return { views: open, faces: faces.map(({ view, bytes, wanted }) => unpackFaces(draco, bytes ?? open.get(view), wanted)) };
}

export function unpackView(meshopt, its, from) {
  const out = new Uint8Array(its.count * its.byteStride); meshopt.decodeGltfBuffer(out, its.count, its.byteStride, from, its.mode, its.filter ?? "NONE"); return out;
}

export function unpackFaces(draco, bytes, wanted) {
  const buffer = new draco.DecoderBuffer(), decoder = new draco.Decoder(), mesh = new draco.Mesh(), values = new draco.DracoFloat32Array(); buffer.Init(bytes, bytes.length);
  try {
    if (decoder.GetEncodedGeometryType(buffer) !== draco.TRIANGULAR_MESH) throw new Error("its draco data hold no triangles");
    const status = decoder.DecodeBufferToMesh(buffer, mesh); if (!status.ok() || mesh.ptr === 0) throw new Error("draco refused its triangles: " + status.error_msg());
    const corners = 3 * mesh.num_faces(), size = 4 * corners, at = draco._malloc(size); let index;
    try { if (!decoder.GetTrianglesUInt32Array(mesh, size, at)) throw new Error("draco gave no triangles"); index = new Uint32Array(draco.HEAPU8.buffer, at, corners).slice(); } finally { draco._free(at); }
    const out = {};
    for (const [name, { id, full }] of Object.entries(wanted)) {
      const its = decoder.GetAttributeByUniqueId(mesh, id); if (!its || its.ptr === 0) throw new Error("its draco data lack " + name);
      if (!decoder.GetAttributeFloatForAllPoints(mesh, its, values)) throw new Error("draco could not read " + name); const many = values.size(), got = (out[name] = new Float32Array(many)), by = full && !its.normalized() ? 1 / full : 1; for (let i = 0; i < many; i++) got[i] = values.GetValue(i) * by;
    }
    return { index, attributes: out };
  } finally { draco.destroy(values); draco.destroy(mesh); draco.destroy(decoder); draco.destroy(buffer); }
}

export async function unpackPicture(bytes, isColor, hasBlocks) {
  const basis = await basisOf(), picture = new basis.KTX2File(bytes);
  try {
    if (!picture.isValid()) throw new Error("the basis transcoder refused one of its pictures"); if (!picture.startTranscoding()) throw new Error("one of its pictures could not be transcoded");
    const w = picture.getWidth(), h = picture.getHeight(), count = Math.max(1, picture.getLevels()), isBlocks = hasBlocks && count > 1 && w % 4 === 0 && h % 4 === 0;
    const take = (level, kind) => { const out = new Uint8Array(picture.getImageTranscodedSizeInBytes(level, 0, 0, kind)); if (!picture.transcodeImage(out, level, 0, 0, kind, 0, -1, -1)) throw new Error("level " + level + " of one of its pictures could not be transcoded"); return out; };
    const levels = Array.from({ length: count }, (_, k) => take(k, isBlocks ? BC7 : RGBA)), mean = isBlocks ? take(count - 1, RGBA) : levels[count - 1];
    return { format: (isBlocks ? "bc7-rgba-unorm" : "rgba8unorm") + (isColor ? "-srgb" : ""), w, h, levels, mean, isBlocks };
  } finally { picture.close(); picture.delete(); }
}
