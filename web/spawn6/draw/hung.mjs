import * as THREE from "./three.mjs";
import { shared } from "./materials.mjs";

const { TSL } = THREE;
const held = (its, { loose = false, sharp = loose } = {}) => { its.minFilter = its.magFilter = sharp ? THREE.NearestFilter : THREE.LinearFilter; its.wrapS = its.wrapT = THREE.RepeatWrapping; its.colorSpace = THREE.NoColorSpace; if (loose) its.type = THREE.FloatType; return its; };
export const sheet = (options) => held(new THREE.DataArrayTexture(new Uint8Array(4), 1, 1, 1), options), page = () => held(new THREE.DataTexture(new Float32Array(4), 1, 1), { loose: true }), card = () => held(new THREE.DataTexture(new Uint8Array(4), 1, 1), { sharp: true });
export const pictures = { tall: sheet({ loose: true }), shares: sheet(), tint: sheet(), cover: sheet(), albedo: sheet(), normals: sheet(), roughs: sheet(), table: page(), covers: page(), blocks: page(), faces: sheet(), ids: page(), atlas: card() };
export const seen = (name) => TSL.texture(pictures[name], TSL.vec2(0));
export const hangOn = (holder, texture) => { if (holder.userData.gpu === (texture ?? undefined)) return; holder.userData.gpu = texture ?? undefined; shared.gen++; };
export const hang = (name, texture) => hangOn(pictures[name], texture);
