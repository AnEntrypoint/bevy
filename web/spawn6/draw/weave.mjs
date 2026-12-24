import * as THREE from "./three.mjs";
import { COMMON, SCENE, LIGHTS } from "./words.mjs";
import { makeProgram } from "./gpu.mjs";

const { TSL } = THREE;
const SIDES = { 0: "back", 1: "front", 2: "none" };
export const FORMATS = {
  float32x2: [8, Float32Array, 2, false], float32x3: [12, Float32Array, 3, false], float32x4: [16, Float32Array, 4, false], float32: [4, Float32Array, 1, false],
  snorm16x4: [8, Int16Array, 4, true], unorm16x4: [8, Uint16Array, 4, true], unorm8x4: [4, Uint8Array, 4, true], snorm8x4: [4, Int8Array, 4, true], uint8x4: [4, Uint8Array, 4, false], uint16x4: [8, Uint16Array, 4, false], uint32: [4, Uint32Array, 1, false], uint16x2: [4, Uint16Array, 2, false], unorm16x2: [4, Uint16Array, 2, true],
};

const TYPED = new Map([[THREE.FloatType, "32float"], [THREE.HalfFloatType, "16float"], [THREE.UnsignedByteType, "8unorm"], [THREE.ByteType, "8snorm"]]), CHANNELS = new Map([[THREE.RGBAFormat, "rgba"], [THREE.RGFormat, "rg"], [THREE.RedFormat, "r"]]);
export function storedFormat(texture) {
  const lanes = CHANNELS.get(texture.format), type = TYPED.get(texture.type), name = lanes + type;
  if (!lanes || !type || !/^(rgba(8|16|32)|r32|rg32)/.test(name)) throw new Error("a compute pass writes rgba8, rgba16f, rgba32f, rg32f or r32f, not " + name);
  return name;
}
const layouts = new Map();
export class Layout {
  constructor(list) {
    this.key = list.map(([name, format]) => name + ":" + format).join(" ");
    this.at = {}; this.stride = 0; this.attributes = {}; this.morphAttributes = {}; this.boundingSphere = null;
    for (const [name, format] of list) {
      const [bytes, Type, count, isNormal] = FORMATS[format];
      this.at[name] = { format, offset: this.stride };
      this.stride += bytes;
      this.attributes[name] = new THREE.BufferAttribute(new Type(count), count, isNormal);
    }
  }
  hasAttribute(name) { return this.attributes[name] !== undefined; }
  getAttribute(name) { return this.attributes[name]; }
}
export function layoutOf(list) { const key = list.map((one) => one.join(":")).join(" "); let its = layouts.get(key); if (!its) layouts.set(key, (its = new Layout(list))); return its; }

const NAMED = { cameraProjectionMatrix: "camera.projection", cameraViewMatrix: "camera.view", cameraWorldMatrix: "camera.world", cameraProjectionMatrixInverse: "camera.unprojection", cameraPosition: "camera.eye.xyz", cameraNear: "camera.range.x", cameraFar: "camera.range.y", cameraNormalMatrix: "mat3x3f(camera.world[0].xyz, camera.world[1].xyz, camera.world[2].xyz)" };
const PLACED = { worldMatrix: "world_of(thing_at)", position: "world_of(thing_at)[3].xyz", scale: "scale_of(thing_at)", viewPosition: "(camera.view * world_of(thing_at)[3]).xyz", direction: "normalize(world_of(thing_at)[2].xyz)", radius: "(length(scale_of(thing_at)) * 0.57735)" };
export const wires = new Map();
export const wire = (node, words) => { wires.set(node, words); return node; };
wire(TSL.time, "camera.eye.w"); wire(TSL.deltaTime, "camera.range.z"); wire(TSL.frameId, "u32(camera.range.w)");
wire(TSL.modelNormalMatrix, "normal_of(thing_at)"); wire(TSL.modelWorldMatrixInverse, "unworld_of(thing_at)");
for (const node of [TSL.modelWorldMatrix, TSL.modelPosition, TSL.modelScale, TSL.modelViewPosition, TSL.modelDirection, TSL.modelRadius]) wire(node.uniformNode, PLACED[node.scope]);

const ONE = { primarySamples: 1 };
const eyes = [new THREE.PerspectiveCamera(), new THREE.OrthographicCamera()];
const said = [];
const nobody = {
  backend: { capabilities: { getUniformBufferLimit: () => 65536 }, utils: { getTextureSampleData: () => ONE }, compatibilityMode: false, device: null },
  library: { fromMaterial: (material) => (material.isNodeMaterial ? material : null) }, lighting: { enabled: true }, contextNode: TSL.context({}), _currentRenderContext: null, depth: false, logarithmicDepthBuffer: false, reversedDepthBuffer: true, coordinateSystem: THREE.WebGPUCoordinateSystem, currentSamples: 0, shadowMap: { enabled: false }, toneMapping: 0, outputColorSpace: "srgb-linear", overrideNodes: {}, xr: { enabled: false },
  getRenderTarget: () => null, getMRT: () => null, hasFeature: (name) => name === "float32-filterable" && nobody.wide, hasCompatibility: () => true, getPixelRatio: () => nobody.ratio, getDrawingBufferSize: (out) => out.set(nobody.size[0], nobody.size[1]), getViewport: (out) => out.set(0, 0, nobody.size[0], nobody.size[1]), wide: false, ratio: 1, size: [1, 1],
};
export const shim = nobody;

const SIZES = { float: [4, 1], int: [4, 1], uint: [4, 1], bool: [4, 1], vec2: [8, 2], ivec2: [8, 2], uvec2: [8, 2], vec3: [16, 3], ivec3: [16, 3], uvec3: [16, 3], color: [16, 3], vec4: [16, 4], ivec4: [16, 4], uvec4: [16, 4], mat3: [16, 12], mat4: [16, 16], mat2: [8, 4] };
const isWhole = (type) => /^u|^bool/.test(type) ? 2 : /^i/.test(type) ? 1 : 0;

export class Weaver extends THREE.WGSLNodeBuilder {
  constructor(object, { variant = "main", isFlat = false } = {}) {
    super(object, nobody);
    this.camera = eyes[isFlat ? 1 : 0]; this.variant = variant; this.scene = null; this.lightsNode = null;
    this.owns = []; this.pictures = []; this.stores = []; this.parts = {}; this.byNode = new Map(); this.libraries = new Set(); this.binding = 11; this.words = "";
  }
  getAttribute(name, type) {
    if (!this.geometry) return super.getAttribute(name, type);
    const its = super.getAttribute(name, type), { geometry } = this, says = (words) => Object.create(its, { name: { value: words } });
    if (name === "uv" && geometry.hasAttribute("belt_run")) return says("(" + its.name + " + vec2f(0.0, " + super.getAttribute("belt_run", "float").name + " * camera.eye.w))");
    if (name === "position" && geometry.hasAttribute("belt_next")) return says("mix(" + its.name + ", " + super.getAttribute("belt_next", "vec3").name + ", fract(" + super.getAttribute("belt_beat", "float").name + " * camera.eye.w))");
    return its;
  }
  getInstanceIndex() { return this.variant === "count" ? "instanceIndex" : this.geometry.hasAttribute("copy") ? "u32(" + this.getAttribute("copy", "float").name + ")" : "(thing_at - u32(looks[look_at + 4u].w))"; }
  getVertexIndex() { return this.geometry.hasAttribute("knot") ? "u32(" + this.getAttribute("knot", "vec2").name + (this.context.knot ? ".y" : ".x") + ")" : this.getBuiltin("vertex_index", "vertexIndex", "u32", "attribute"); }
  getUniformFromNode(node, type, stage = this.shaderStage, name = null) {
    const its = THREE.NodeBuilder.prototype.getUniformFromNode.call(this, node, type, stage, name);
    if (its.wired) return its;
    its.wired = true;
    const words = node.words ?? (node === TSL.screenSize._output ? "camera.size.xy" : node === TSL.viewport._output ? "vec4f(0.0, 0.0, camera.size.xy)" : undefined) ?? wires.get(node) ?? (node.groupNode?.name === "render" ? NAMED[node.name] : undefined);
    if (words !== undefined) { its.words = words; return its; }
    const had = this.byNode.get(node);
    if (had) { its.name = had.name; its.kind = had.kind; return its; }
    its.name = (/^nodeUniform/.test(its.name) ? "its" : its.name.replace(/\W/g, "_")) + "_" + this.byNode.size;
    const row = { name: its.name, node, type, kind: /texture/i.test(type) ? "picture" : /buffer/i.test(type) ? "store" : "own" };
    its.kind = row.kind;
    this.byNode.set(node, row);
    (row.kind === "picture" ? this.pictures : row.kind === "store" ? this.stores : this.owns).push(row);
    return its;
  }
  getPropertyName(node, stage = this.shaderStage) {
    if (node.isNodeUniform === true) return node.words ?? (node.kind === "picture" ? node.name : node.kind === "store" ? node.name + ".value" : "own." + node.name);
    return super.getPropertyName(node, stage);
  }
  isCustomStruct() { return false; }
  getUniforms() { return ""; }
  getAttributes(stage) { return stage === "vertex" ? [super.getAttributes(stage), "@builtin(instance_index) seen_index: u32"].filter(Boolean).join(",\n") : super.getAttributes(stage); }
  getVaryings(stage) {
    const words = super.getVaryings(stage), at = words.split("@location(").length - 1, more = "@location( " + at + " ) @interpolate(flat, either) thing_in : u32";
    if (stage === "vertex") return words.replace(/\n};\s*$/, ",\n\t" + more + "\n};");
    return words ? words + ",\n\t" + more : more;
  }
  _getWGSLVertexCode(data) { this.parts.vertex = data; return ""; }
  _getWGSLFragmentCode(data) { this.parts.fragment = data; return ""; }
  _getWGSLComputeCode(data, size) { this.parts.count = data; this.workgroup = size; return ""; }

  ownWords() {
    let at = 0;
    const lines = [];
    for (const row of [...this.owns].sort((a, b) => SIZES[b.type]?.[0] - SIZES[a.type]?.[0])) {
      const size = SIZES[row.type];
      if (!size) throw new Error("a uniform of the type '" + row.type + "' cannot be sent");
      at = Math.ceil(at / size[0]) * size[0];
      row.at = at / 4; row.whole = isWhole(row.type); row.count = size[1];
      at += size[1] * 4;
      lines.push(row.name + ": " + (row.type === "bool" ? "u32" : this.getType(row.type)));
    }
    this.ownBytes = Math.ceil(at / 16) * 16;
    return lines.length ? "struct Owns_ { " + lines.join(", ") + " }\n@group(1) @binding(10) var<uniform> own: Owns_;\n" : "";
  }

  pictureWords() {
    const lines = [];
    for (const row of this.pictures) {
      const { node } = row, texture = node.value, isDeep = texture.isDepthTexture === true;
      row.binding = this.binding++;
      row.dimension = texture.is3DTexture || texture.isData3DTexture ? "3d" : texture.isArrayTexture || texture.isDataArrayTexture ? "2d-array" : "2d";
      if (texture.isCubeTexture) throw new Error("cube pictures are not drawn: give the surroundings as one wide picture");
      if (node.isStorageTextureNode) {
        if (this.variant !== "count") throw new Error("a picture is written by a compute pass (m.computeNode), not by a material");
        if (node.access !== "writeOnly") throw new Error("a compute pass writes a picture or reads it, not both: read it with textureLoad(texture, at)");
        row.isWritten = true; row.sample = storedFormat(texture);
        lines.push("@group(1) @binding(" + row.binding + ") var " + row.name + ": texture_storage_" + row.dimension.replace("-", "_") + "<" + row.sample + ", write>;");
        continue;
      }
      row.sample = isDeep ? "depth" : this.isUnfilterable(texture) && texture.type === THREE.FloatType ? "loaded" : "f32";
      const kind = row.dimension.replace("-", "_");
      lines.push("@group(1) @binding(" + row.binding + ") var " + row.name + ": " + (isDeep ? "texture_depth_" + kind : "texture_" + kind + "<f32>") + ";");
      row.sampler = isDeep && texture.compareFunction ? "shade_compare" : texture.minFilter === THREE.NearestFilter && texture.magFilter === THREE.NearestFilter ? "sharp_clamp" : texture.wrapS === THREE.ClampToEdgeWrapping && texture.wrapT === THREE.ClampToEdgeWrapping ? "smooth_clamp" : "smooth_repeat";
    }
    return lines.join("\n") + "\n";
  }

  storeWords() {
    const lines = [];
    for (const row of this.stores) {
      const { node } = row, count = node.bufferCount, isUniform = row.type === "buffer";
      const own = this.getType(node.getNodeType(this)), isCount = this.variant === "count", access = isUniform ? "uniform" : "storage, " + (isCount ? this.getStorageAccess(node, "compute") : "read");
      row.binding = this.binding++; row.isUniform = isUniform; row.isWritten = /write/.test(access);
      lines.push("struct " + row.name + "_ { value: array<" + (isCount && node.isAtomic ? "atomic<" + own + ">" : own) + (count > 0 && isUniform ? ", " + count : "") + "> }\n@group(1) @binding(" + row.binding + ") var<" + access + "> " + row.name + ": " + row.name + "_;");
    }
    return lines.join("\n") + "\n";
  }

  compose() {
    const { vertex, fragment } = this.parts, isBare = this.variant === "shade" && !this.material.cuts;
    const rows = [COMMON, SCENE, LIGHTS, ...this.libraries, this.ownWords(), this.pictureWords(), this.storeWords()];
    const V = [vertex.structs, vertex.varyings, "var<private> varyings : VaryingsStruct;", vertex.vars, vertex.codes, "@vertex fn vertex_( " + vertex.attributes + " ) -> VaryingsStruct {\n thing_at = seen[seen_index]; look_at = things[thing_at].facts.x; varyings.thing_in = thing_at;\n" + vertex.flow + "\n return varyings;\n}\n"].join("\n");
    rows.push(V);
    if (!isBare) {
      const F = [fragment.structs, fragment.vars, fragment.codes, "@fragment fn fragment_( " + fragment.varyings + " ) -> " + fragment.returnType + " {\n thing_at = thing_in; look_at = things[thing_at].facts.x;\n" + fragment.flow + "\n}\n"].join("\n");
      const names = new Set([...[fragment.structs, fragment.vars, fragment.codes].join("\n").matchAll(/^(?:\s*(?:fn|struct)|const|alias|var(?:<[^>]*>)?)\s+(\w+)/gm)].map((m) => m[1]));
      rows.push(names.size ? F.replace(/(\.?)\b([A-Za-z_]\w*)\b/g, (whole, dot, name) => (dot === "" && names.has(name) ? name + "_f" : whole)) : F);
    }
    let words = rows.join("\n");
    for (const row of this.pictures) words = words.replaceAll(new RegExp("\\b" + row.name + "_sampler(?:_f)?\\b", "g"), row.sampler);
    this.words = words;
    return words;
  }

  composeCount() {
    const { count } = this.parts, [x, y, z] = this.workgroup;
    let words = [COMMON, SCENE, LIGHTS, ...this.libraries, this.ownWords(), this.pictureWords(), this.storeWords(), "var<private> instanceIndex : u32;", count.scopedArrays, count.structs, count.vars, count.codes, "@compute @workgroup_size(" + x + ", " + y + ", " + z + ") fn count_( " + count.attributes + " ) {\n thing_at = own.its_thing; look_at = own.its_look; instanceIndex = globalId.x + globalId.y * (" + x + "u * numWorkgroups.x) + globalId.z * (" + x + "u * numWorkgroups.x) * (" + y + "u * numWorkgroups.y);\n" + count.flow + "\n}\n"].join("\n");
    for (const row of this.pictures) if (row.sampler) words = words.replaceAll(new RegExp("\\b" + row.name + "_sampler\\b", "g"), row.sampler);
    return words;
  }
  countWords() {
    const binds = ["0 4 read", "2 4 read", "4 4 uniform", "10 4 uniform"];
    for (const row of this.pictures) binds.push(row.binding + (row.isWritten ? " 4 storage " : " 4 texture ") + row.sample + " " + row.dimension);
    for (const row of this.stores) binds.push(row.binding + " 4 " + (row.isUniform ? "uniform" : row.isWritten ? "write" : "read"));
    return [...binds.map((bind) => "bind 1 " + bind), "compute count_"].join("\n");
  }

  stateWords(targets, depth) {
    const binds = ["0 3 read", "1 1 read", "2 3 read", "3 1 read", "4 3 uniform", "5 2 read", "6 2 texture depth 2d-array", "7 2 texture f32 2d-array", "8 2 texture f32 2d", "9 2 texture depth 2d"];
    if (this.owns.length) binds.push("10 3 uniform");
    for (const row of this.pictures) binds.push(row.binding + " 3 texture " + row.sample + " " + row.dimension);
    for (const row of this.stores) binds.push(row.binding + " 3 " + (row.isUniform ? "uniform" : "read"));
    const { at, stride } = this.geometry, m = this.material, isBare = this.variant === "shade" && !m.cuts, isShade = this.variant === "shade";
    const lane = this.getAttributesArray().map((one, i) => { const its = at[one.name]; if (!its) throw new Error("the mesh has no attribute '" + one.name + "'"); return i + ":" + its.format + ":" + its.offset; });
    const cull = isShade && m.side !== THREE.DoubleSide ? "none" : SIDES[m.side];
    return [...binds.map((bind) => "bind 1 " + bind), "lane " + stride + " vertex " + lane.join(" "), ...(isShade ? [] : targets), depth, "shape " + (m.shape ?? "triangle-list") + " 0 ccw " + (m.shape ? "none" : cull), "vertex vertex_", ...(isBare ? [] : ["fragment fragment_"])].join("\n");
  }
}

export function weave(material, layout, { variant = "main", isFlat = false, targets = [], depth = "", where = "a material" }) {
  const weaver = new Weaver({ material, geometry: layout, isMesh: true, matrixWorld: new THREE.Matrix4() }, { variant, isFlat });
  said.length = 0;
  weaver.build();
  const words = weaver.compose(), state = weaver.stateWords(targets, depth);
  const before = weaver.updateBeforeNodes.find((node) => node.isPassNode || node.isViewportTextureNode || node.constructor.type?.startsWith("Viewport"));
  if (before) throw new Error(where + ": '" + before.constructor.type + "' needs three's own renderer; read ctx.scene or the scene helpers of builtin/tsl");
  return { program: makeProgram(state, words, where), owns: weaver.owns, ownBytes: weaver.ownBytes, pictures: weaver.pictures, stores: weaver.stores, updates: weaver.updateNodes.filter((node) => !(node instanceof THREE.Object3DNode) && !wires.has(node) && !(node.isUniformNode && NAMED[node.name])), words, state };
}

export function weaveCount(pass, { where = "a compute pass" } = {}) {
  const weaver = new Weaver(pass, { variant: "count" }), lookAt = { value: 0 }, thingAt = { value: 0 };
  weaver.owns.push({ name: "its_look", type: "uint", node: lookAt }, { name: "its_thing", type: "uint", node: thingAt });
  weaver.build();
  const words = weaver.composeCount(), state = weaver.countWords();
  return { program: makeProgram(state, words, where), owns: weaver.owns, ownBytes: weaver.ownBytes, pictures: weaver.pictures, stores: weaver.stores, updates: weaver.updateNodes.filter((node) => !(node instanceof THREE.Object3DNode) && !wires.has(node) && !(node.isUniformNode && NAMED[node.name])), words, state, lookAt, thingAt };
}
