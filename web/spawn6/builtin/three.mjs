import * as THREE from "../../vendor/three/three.webgpu.min.js";
import { readColour } from "../draw/colour.mjs";
import { note } from "../draw/compute.mjs";

export class Color extends THREE.Color {
  constructor(r, g, b) { super(); if (r !== undefined) this.set(r, g, b); }
  set(r, g, b) { if (g === undefined && typeof r === "string") { const [x, y, z] = readColour(r); return this.setRGB(x, y, z); } return super.set(r, g, b); }
  setStyle(text) { const [x, y, z] = readColour(text); return this.setRGB(x, y, z); }
}
const paints = (Type) => class extends Type {
  static get type() { return Type.type; }
  constructor(given = {}) { const { color, emissive, ...rest } = given; super(rest); if (color !== undefined) this.color = new Color(color); if (emissive !== undefined) this.emissive = new Color(emissive); }
};
export const MeshStandardNodeMaterial = paints(THREE.MeshStandardNodeMaterial), MeshPhysicalNodeMaterial = paints(THREE.MeshPhysicalNodeMaterial), MeshSSSNodeMaterial = paints(THREE.MeshSSSNodeMaterial), MeshBasicNodeMaterial = paints(THREE.MeshBasicNodeMaterial), MeshPhongNodeMaterial = paints(THREE.MeshPhongNodeMaterial), MeshLambertNodeMaterial = paints(THREE.MeshLambertNodeMaterial), MeshToonNodeMaterial = paints(THREE.MeshToonNodeMaterial), MeshMatcapNodeMaterial = paints(THREE.MeshMatcapNodeMaterial), LineBasicNodeMaterial = paints(THREE.LineBasicNodeMaterial), Line2NodeMaterial = paints(THREE.Line2NodeMaterial), SpriteNodeMaterial = paints(THREE.SpriteNodeMaterial), PointsNodeMaterial = paints(THREE.PointsNodeMaterial);
export const {
  FrontSide, BackSide, DoubleSide, NoBlending, NormalBlending, AdditiveBlending, SubtractiveBlending, MultiplyBlending, CustomBlending, AddEquation, SubtractEquation, ReverseSubtractEquation, MinEquation, MaxEquation, ZeroFactor, OneFactor, SrcColorFactor, OneMinusSrcColorFactor, SrcAlphaFactor, OneMinusSrcAlphaFactor, DstColorFactor, OneMinusDstColorFactor, DstAlphaFactor, OneMinusDstAlphaFactor, SrcAlphaSaturateFactor, Plane, RepeatWrapping, ClampToEdgeWrapping, MirroredRepeatWrapping, NearestFilter, LinearFilter, NearestMipmapNearestFilter, NearestMipmapLinearFilter, LinearMipmapNearestFilter, LinearMipmapLinearFilter, NoColorSpace, SRGBColorSpace, RGBAFormat, RGFormat, RedFormat, RGBAIntegerFormat, RGIntegerFormat, RedIntegerFormat, UnsignedByteType, HalfFloatType, FloatType, UnsignedIntType, Vector2, Vector3, Vector4, Matrix3, Matrix4, Quaternion, Euler,
} = THREE;
const noted = (Type) => class extends Type { constructor(...given) { super(...given); note(this); } };
export const StorageTexture = noted(THREE.StorageTexture), Storage3DTexture = noted(THREE.Storage3DTexture), DataTexture = noted(THREE.DataTexture), Data3DTexture = noted(THREE.Data3DTexture);
