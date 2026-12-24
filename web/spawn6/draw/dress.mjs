import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Painted } from "./painted.mjs";
import { Kind, Look, BASE_AT, looked, wired, shared, readColour } from "./materials.mjs";
import { isColour } from "./colour.mjs";
import { pictureOf, moduleOf, deviceNow, runTexture } from "./pictures.mjs";
import { lightingBy, hearing } from "./nodes.mjs";
import { paint } from "./frame.mjs";
import { waterKind, noteSheet } from "./water.mjs";
import { viewPicture, viewKind } from "./views.mjs";
import { viewNode, portalNode, doorSpec, SEAT } from "./portals.mjs";
import { terrainNodes } from "./ground.mjs";
import { fieldNodes } from "./fields.mjs";
import { writeInk } from "./ink.mjs";
import { noting, storesNamed, fillStore } from "./compute.mjs";
import { physicalOf, richLight, partsOf, lightOf, matcapOf, mapsOf } from "./shine.mjs";
import { Mesh } from "./meshes.mjs";
import { dotShape } from "./shapes.mjs";

const { TSL } = THREE;
const { uv, vec2, vec3, vec4, float, texture, attribute, normalMap, positionLocal, normalWorld, positionWorld, mx_noise_float, vertexColor, wgslFn } = TSL;
const SIDES = { front: THREE.FrontSide, back: THREE.BackSide, double: THREE.DoubleSide }, BLENDS = ["", "normal", "additive", "subtractive", "multiply", "custom"];
const FACTORS = { zero: "zero", one: "one", src: "src", "one-minus-src": "one-minus-src", "src-alpha": "src-alpha", "one-minus-src-alpha": "one-minus-src-alpha", dst: "dst", "one-minus-dst": "one-minus-dst", "dst-alpha": "dst-alpha", "one-minus-dst-alpha": "one-minus-dst-alpha", "src-alpha-saturated": "src-alpha-saturated" };
const THREE_FACTORS = { 200: "zero", 201: "one", 202: "src", 203: "one-minus-src", 204: "src-alpha", 205: "one-minus-src-alpha", 206: "dst-alpha", 207: "one-minus-dst-alpha", 208: "dst", 209: "one-minus-dst", 210: "src-alpha-saturated" }, THREE_OPS = { 100: "add", 101: "subtract", 102: "reverse-subtract", 103: "min", 104: "max" };
const MAPS = ["texture", "normalMap", "roughnessMap", "metalnessMap", "alphaMap", "emissiveMap"];
const FIRST = 8, ROOM = 16;

const standards = new Map(), dressings = new Set();
let lighting = null;
export function useLighting(module, params = {}) { lighting = module?.lighting ? { script: module.lighting, params } : null; }
const globalLighting = () => { if (!lighting) return null; lighting.fn ??= lightingBy(lighting.script, { param: (name, value) => TSL.float(lighting.params[name] ?? value), params: lighting.params, device: deviceNow(), quality: desk.quality }); return lighting.fn; };

export const makeSampled = (slot, { wrap = "repeat", filter = "linear" } = {}) => { const its = new THREE.Texture(); its.wrapS = its.wrapT = wrap === "clamp" ? THREE.ClampToEdgeWrapping : THREE.RepeatWrapping; if (filter === "pixel" || filter === "nearest") its.minFilter = its.magFilter = THREE.NearestFilter; its.colorSpace = THREE.NoColorSpace; return (at) => { const node = texture(its, at ?? uv()); node.slot = slot; return node; }; };
const inMetres = wgslFn("fn in_metres(at_uv: vec2<f32>, along: vec3<f32>, up: vec3<f32>, tile: f32) -> vec2<f32> { let m = world_of(thing_at); return at_uv * vec2f(length((m * vec4f(along, 0.0)).xyz), length((m * vec4f(up, 0.0)).xyz)) / max(tile, 1e-3); }");

const blendOf = (spec) => {
  if (spec.blending === "custom" || (spec.blending === undefined && (spec.blendSrc || spec.blendDst))) { const src = FACTORS[spec.blendSrc ?? "src-alpha"], dst = FACTORS[spec.blendDst ?? "one-minus-src-alpha"]; return [spec.blendEquation ?? "add", src, dst, spec.blendEquationAlpha ?? spec.blendEquation ?? "add", FACTORS[spec.blendSrcAlpha] ?? "one", FACTORS[spec.blendDstAlpha] ?? "one-minus-src-alpha"].join(" "); }
  if (spec.premultipliedAlpha) return "premultiplied";
  return spec.blending ?? "normal";
};
export const isSee = (spec) => spec.transparent === true || (typeof spec.opacity === "number" && spec.opacity < 1) || (spec.blending !== undefined && spec.blending !== "normal" && spec.blending !== "none");

const clipSign = (spec) => (spec?.clippingPlanes?.length ? JSON.stringify(spec.clippingPlanes) + (spec.clipIntersection === true ? "every" : "any") + (spec.clipShadows === true ? " shadows" : "") : "");
function clipBy(m, spec, where) {
  if (spec?.drawsOver) tell(new Error("'drawsOver' is not drawn: the part keeps its ordinary depth"), where);
  if (!spec?.clippingPlanes?.length) return;
  const sides = spec.clippingPlanes.map(({ normal, constant = 0 }) => positionWorld.dot(vec3(normal[0], normal[1], normal[2])).add(constant).greaterThanEqual(0)), keeps = sides.reduce((all, one) => (spec.clipIntersection === true ? all.or(one) : all.and(one)));
  if (spec.clipShadows === true) { m.maskNode = m.maskNode ? keeps.and(m.maskNode) : keeps; m.cuts = true; } else m.clipNode = keeps;
}
const wearsOf = ({ wears, surface }) => (!surface ? "" : (wears?.roughness ?? true ? "r" : "") + (wears?.metalness ?? true ? "m" : ""));
function standardKind(spec, facts) {
  const maps = MAPS.filter((name) => spec[name]), see = isSee(spec), blend = see ? blendOf(spec) : "";
  const sign = [maps.join(), see, blend, spec.side ?? facts.side ?? "front", spec.unlit === true, spec.alphaTest > 0, spec.wrap ?? "", spec.filter ?? "", spec.depthWrite ?? "", spec.depthTest ?? "", spec.renderOrder ?? 0, spec.dissolve !== undefined, spec.colorWrite ?? "", spec.polygonOffset ? (spec.polygonOffsetFactor ?? 0) + "," + (spec.polygonOffsetUnits ?? 0) : "", facts.colours, facts.surface, facts.glow, facts.sways, facts.shows ?? "", facts.picture ?? "", facts.still ? "still" : "", facts.bend?.name ?? "", wearsOf(facts), clipSign(spec)].join("|");
  let kind = standards.get(sign);
  if (kind) return kind;
  const m = new Painted(), base = looked(0, 4), more = looked(1, 4), glow = looked(2, 4), lay = looked(3, 4), clamps = spec.wrap === "clamp" || facts.picture === "clamp", sampled = (name) => makeSampled(name, { wrap: clamps ? "clamp" : "repeat", filter: spec.filter })(at);
  let at = uv().mul(lay.xy).add(lay.zw), colour = base.rgb, alpha = base.a;
  if (spec.wrap === "repeat") at = inMetres(uv(), attribute("along", "vec3"), attribute("upward", "vec3"), looked(4, 1)).mul(lay.xy).add(lay.zw);
  if (facts.colours) { const own = attribute("color", "vec4"); colour = colour.mul(own.rgb); alpha = alpha.mul(own.a); }
  if (maps.includes("texture") || facts.picture) { const got = sampled("texture"); colour = colour.mul(got.rgb); if (see || spec.alphaTest > 0 || facts.picture) alpha = alpha.mul(got.a); }
  if (maps.includes("alphaMap")) alpha = alpha.mul(sampled("alphaMap").g);
  if (maps.includes("normalMap")) m.normalNode = normalMap(sampled("normalMap"), vec2(more.z));
  let roughness = more.x, metalness = more.y;
  if (facts.surface) { const own = attribute("surface", "vec4"); const has = wearsOf(facts); if (has.includes("r")) roughness = own.x; if (has.includes("m")) metalness = own.y; m.occlusionNode = own.z; }
  if (maps.includes("roughnessMap")) roughness = roughness.mul(sampled("roughnessMap").g);
  if (maps.includes("metalnessMap")) metalness = metalness.mul(sampled("metalnessMap").b);
  let light = glow.rgb;
  if (maps.includes("emissiveMap")) light = light.mul(sampled("emissiveMap").rgb);
  if (facts.glow) light = light.add(attribute("glow", "vec3"));
  if (spec.dissolve !== undefined) { const left = mx_noise_float(positionLocal.mul(7)).mul(0.5).add(0.5).sub(glow.w.mul(1.02)); alpha = alpha.mul(left.step(0).oneMinus()); light = light.add(vec3(1, 0.45, 0.12).mul(left.smoothstep(0.06, 0)).mul(glow.w.greaterThan(0).select(3, 0))); }
  m.colorNode = colour; m.opacityNode = alpha; m.roughnessNode = roughness; m.metalnessNode = metalness; m.emissiveNode = light;
  m.cuts = spec.alphaTest > 0 || spec.dissolve !== undefined || Boolean(facts.picture);
  if (m.cuts) m.alphaTestNode = spec.alphaTest > 0 || !facts.picture ? wired("float", "max(looks[look_at + 1u].w, 0.004)") : float(0.5);
  m.transparent = see; m.unlit = spec.unlit === true; m.side = SIDES[spec.side ?? facts.side] ?? THREE.FrontSide; m.sways = facts.sways === true && !facts.still; m.additive = blend === "additive"; m.lightingFn = m.unlit ? null : globalLighting();
  clipBy(m, spec, facts.where ?? "a material");
  facts.bend?.(m, null);
  kind = new Kind("standard " + sign, { material: m, phase: see ? "glass" : "solid", shades: !see && !facts.bend?.isInk, blend, write: spec.depthWrite ?? !see, test: spec.depthTest ?? true, order: spec.renderOrder ?? 0, mask: spec.colorWrite === false ? 0 : 15, bias: spec.polygonOffset ? [spec.polygonOffsetUnits ?? 0, spec.polygonOffsetFactor ?? 0] : [0, 0], where: facts.where ?? "a material" });
  standards.set(sign, kind);
  return kind;
}

const scripts = new Map();
const numbersOf = (value) => (typeof value === "string" ? readColour(value).slice(0, 3) : value === true ? [1] : value === false ? [0] : typeof value === "number" ? [value] : Array.isArray(value) ? value : value?.isColor ? [value.r, value.g, value.b] : value && "x" in value ? [value.x, value.y, value.z, value.w].filter((v) => v !== undefined) : null);
const TYPES = [null, "float", "vec2", "vec3", "vec4"], SWIZZLE = "xyzw";

export function paramBook(given, { first = FIRST, room = ROOM } = {}) {
  const book = { given, seats: new Map(), reads: new Map(), pictures: new Map(), used: 0 };
  book.read = (name) => { const value = given[name]; book.reads.set(name, JSON.stringify(value)); return value; };
  book.params = new Proxy({}, { get: (_, name) => (typeof name === "string" ? book.read(name) : undefined), has: (_, name) => { book.read(name); return name in given; }, ownKeys: () => { for (const name in given) book.read(name); return Reflect.ownKeys(given); }, getOwnPropertyDescriptor: (_, name) => (name in given ? { value: book.read(name), enumerable: true, configurable: true } : undefined) });
  book.param = (name, fallback) => {
    if (fallback?.isPicture || (typeof given[name] === "string" && !isColour(given[name]))) { const value = book.read(name); return value === undefined ? fallback : fallback?.isPicture ? book.texture(value, fallback.options) : value; }
    const had = book.seats.get(name);
    if (had) return had.node;
    const value = given[name] ?? fallback ?? 0;
    if (typeof value === "string" && !isColour(value)) return book.read(name) ?? value;
    const numbers = numbersOf(value);
    if (!numbers) throw new Error("the parameter '" + name + "' is no number, colour or vector");
    const isList = numbers.length > 4, count = isList ? 4 * Math.ceil(numbers.length / 4) : numbers.length;
    let at = book.used;
    if ((at % 4) + count > 4) at = 4 * Math.ceil(at / 4);
    if (at + count > room * 4) throw new Error("the parameters of this script need more than " + room * 4 + " numbers");
    book.used = at + count;
    const word = first + (at >> 2);
    if (isList) { const list = { length: numbers.length, element: (i) => TSL.wgslFn("fn list_" + word + "(i: i32) -> f32 { return looks[look_at + " + word + "u + u32(i) / 4u][u32(i) % 4u]; }")(TSL.int(i)) }; book.seats.set(name, { at, count: numbers.length, fallback, node: list }); return list; }
    const node = wired(TYPES[count], "looks[look_at + " + word + "u]" + (count === 4 ? "" : "." + SWIZZLE.slice(at % 4, (at % 4) + count)));
    Object.defineProperty(node, "valueOf", { value: () => { book.read(name); return typeof value === "string" ? value : numbers[0]; }, configurable: true });
    book.seats.set(name, { at, count, fallback, node });
    return node;
  };
  book.texture = (name, options = {}) => {
    const facts = { wrap: options.wrap ?? (first === FIRST ? "repeat" : "clamp"), filter: options.filter }, key = Array.isArray(name) ? name.join() : name, slot = "own:" + key + ":" + (facts.wrap ?? "");
    const make = makeSampled(slot, facts), node = make();
    node.isPicture = true; node.options = options;
    book.pictures.set(slot, { name, get srgb() { return node.value.colorSpace === THREE.SRGBColorSpace || (node.colorSpace ?? "") === THREE.SRGBColorSpace || (node.value.colorSpace === THREE.NoColorSpace && node.colorSpace === undefined); } });
    const sample = node.sample.bind(node);
    node.sample = (at) => { const its = sample(at); its.slot = slot; return its; };
    return node;
  };
  return book;
}
export function writeParams(look, book, given, first = FIRST) {
  for (const [name, { at, count, fallback }] of book.seats) { const numbers = numbersOf(given[name] ?? fallback ?? 0); if (numbers) for (let k = 0; k < count; k++) look.put(4 * first + at + k, numbers[k] ?? 0); }
}

export function takeOver(made, facts) {
  const m = new Painted();
  for (const name of ["colorNode", "opacityNode", "emissiveNode", "normalNode", "positionNode", "vertexNode", "alphaTestNode", "maskNode", "outputNode", "fragmentNode", "depthNode", "receivedShadowPositionNode", "castShadowPositionNode", "maskShadowNode", "backdropNode", "backdropAlphaNode", "attributeNode", "dataNode"]) if (made[name] !== undefined && made[name] !== null) m[name] = made[name];
  const base = looked(0, 4);
  const plain = made.color?.isColor ? vec3(made.color.r, made.color.g, made.color.b) : vec3(1);
  m.colorNode ??= facts.colours ? plain.mul(base.rgb).mul(attribute("color", "vec4").rgb) : plain.mul(base.rgb);
  if (made.map) m.colorNode = vec4(m.colorNode.rgb ?? m.colorNode, 1).mul(made.map.isTextureNode ? made.map : texture(made.map));
  if (made.vertexColors && facts.colours && made.colorNode) m.colorNode = vec4(m.colorNode).mul(attribute("color", "vec4"));
  const solid = typeof made.opacity === "number" ? made.opacity : 1;
  m.opacityNode = made.opacityNode ? float(made.opacityNode).mul(solid) : base.a.mul(solid);
  m.unlit = made.isMeshBasicNodeMaterial === true || made.isLineBasicNodeMaterial === true || made.isPointsNodeMaterial === true || made.isSpriteNodeMaterial === true;
  const surface = facts.surface ? attribute("surface", "vec4") : null, has = wearsOf(facts);
  m.roughnessNode = made.roughnessNode ?? (has.includes("r") ? surface.x : null) ?? float(typeof made.roughness === "number" ? made.roughness : 1); m.metalnessNode = made.metalnessNode ?? (has.includes("m") ? surface.y : null) ?? float(typeof made.metalness === "number" ? made.metalness : 0); m.occlusionNode = made.aoNode ?? surface?.z ?? null;
  if (made.emissive?.isColor && !m.emissiveNode && made.emissive.r + made.emissive.g + made.emissive.b > 0) m.emissiveNode = vec3(made.emissive.r, made.emissive.g, made.emissive.b).mul(made.emissiveIntensity ?? 1);
  if (facts.glow && !made.emissiveNode) m.emissiveNode = (m.emissiveNode ?? vec3(0)).add(attribute("glow", "vec3"));
  m.alphaTest = made.alphaTest ?? 0; m.side = made.side ?? THREE.FrontSide; m.fog = made.fog !== false; m.sways = facts.sways === true && !made.positionNode;
  mapsOf(made, m);
  if (made.isMeshPhysicalNodeMaterial) { const rich = physicalOf(made); m.richFn = (its) => richLight(rich, its); m.isClear = partsOf(rich).includes("clear"); }
  if (made.isMeshMatcapNodeMaterial) { m.unlit = true; m.colorNode = matcapOf(made, m.colorNode); }
  if (made.wireframe === true) m.shape = "line-list";
  return m;
}
const markers = (material) => { const seen = { readsScene: false, hears: false }, been = new Set(); const walk = (node) => { if (!node?.isNode || been.has(node)) return; been.add(node); if (node.readsScene) seen.readsScene = true; if (node.hears) seen.hears = true; for (const { childNode } of node._getChildren?.() ?? node.getChildren?.() ?? []) walk(childNode ?? null); if (node.getChildren) for (const child of node.getChildren()) walk(child); }; for (const name in material) if (material[name]?.isNode) walk(material[name]); return seen; };

export const bends = { points: null };
const wiresOf = (source) => { const { positions } = source, from = source.indices ?? Uint32Array.from({ length: positions.length / 3 }, (_, i) => i), indices = new Uint32Array(2 * from.length); for (let i = 0; i < from.length; i += 3) for (let k = 0; k < 3; k++) { indices[2 * (i + k)] = from[i + k]; indices[2 * (i + k) + 1] = from[i + ((k + 1) % 3)]; } return { ...source, indices, parts: source.parts?.map((part) => ({ ...part, first: 2 * part.first, count: 2 * part.count })) }; };
const formOf = (mesh, kind) => (kind?.isWires && mesh?.source ? (mesh.wires ??= new Mesh(wiresOf(mesh.source))) : kind?.isDots && mesh?.source && mesh.source.topology !== "points" ? (mesh.dots ??= new Mesh(dotShape(mesh.source))) : mesh);
export function scriptedKind(module, path, given, facts) {
  const key = path + "|" + [facts.colours, facts.surface, facts.glow, facts.sways, facts.sprite ?? "", facts.scatter ? facts.scatter.id ?? "scatter" : "", facts.bend?.name ?? "", wearsOf(facts), clipSign(facts.spec), facts.spec?.buffers ? "of " + facts.row?.num : "", desk.quality].join("|");
  let list = scripts.get(key);
  if (!list) scripts.set(key, (list = []));
  for (const its of list) { let fits = true; for (const [name, value] of its.book.reads) if (JSON.stringify(given[name]) !== value) { fits = false; break; } if (fits) return its; }
  const book = paramBook({ ...given }), device = deviceNow();
  let isGlass = false;
  const ctx = { params: book.params, param: book.param, texture: book.texture, constants: given, device, quality: desk.quality, scatter: facts.scatter, fx: facts.fx, sprite: facts.spriteNodes, tile: facts.tile, get terrain() { return facts.terrain ?? terrainNodes(facts); }, get view() { isGlass = true; return facts.view ?? viewNode; }, get portal() { isGlass = true; return portalNode(); }, field: facts.field ?? ((name) => fieldNodes(name)), attribute: facts.attribute ? attribute("attribute", "float") : float(0) };
  const make = module.material ?? module.default;
  if (typeof make !== "function") throw new Error(path + " exports no material(ctx)");
  const outer = TSL.getCurrentStack(), opening = TSL.stack();
  let made, born;
  TSL.setCurrentStack(opening);
  try { [made, born] = noting(() => make(ctx)); } finally { TSL.setCurrentStack(outer); }
  if (!made?.isMaterial) throw new Error(path + ": material(ctx) gave back no material");
  const m = takeOver(made, { ...facts, where: path });
  const isDots = made.isPointsNodeMaterial === true;
  (isDots ? bends.points ?? facts.bend : facts.bend)?.(m, made);
  facts.face?.finish(m, made);
  const says = opening.nodes.some((node) => !node.isVarNode), see = facts.face ? !facts.face.isCut : made.transparent === true || (made.blending ?? 1) > THREE.NormalBlending || made.opacity < 1, seen = markers(m), isClear = m.isClear === true;
  if (isClear) seen.readsScene = true;
  const glass = see || seen.readsScene;
  const blend = !see ? "" : facts.face ? facts.face.blend : made.blending === THREE.CustomBlending ? [THREE_OPS[made.blendEquation] ?? "add", THREE_FACTORS[made.blendSrc] ?? "src-alpha", THREE_FACTORS[made.blendDst] ?? "one-minus-src-alpha", THREE_OPS[made.blendEquationAlpha ?? made.blendEquation] ?? "add", THREE_FACTORS[made.blendSrcAlpha ?? made.blendSrc] ?? "one", THREE_FACTORS[made.blendDstAlpha ?? made.blendDst] ?? "one-minus-src-alpha"].join(" ") : made.premultipliedAlpha ? "premultiplied" : BLENDS[made.blending ?? 1];
  m.opening = says ? opening.nodes : null;
  m.transparent = see; m.cuts = !see && (m.alphaTest > 0 || Boolean(m.alphaTestNode) || Boolean(m.maskNode)) || facts.face !== undefined; m.additive = blend === "additive";
  clipBy(m, facts.spec, path);
  m.lightingFn = m.unlit ? null : module.lighting ? lightingBy(module.lighting, ctx) : globalLighting() ?? lightOf(made);
  if (seen.readsScene) paint.reads++;
  if (seen.hears) hearing.users++;
  const its = { book, isGlass, kind: new Kind(path, { material: m, phase: glass ? "glass" : "solid", shades: (!glass || (isClear && !see)) && !isDots && !facts.bend?.isInk, blend, write: made.depthWrite ?? !see, test: made.depthTest ?? true, order: facts.order ?? 0, bias: made.polygonOffset ? [made.polygonOffsetUnits ?? 0, made.polygonOffsetFactor ?? 0] : [0, 0], where: path, ...facts.face?.kind }), isHidden: made.visible === false };
  its.kind.isDots = isDots; its.kind.isWires = m.shape === "line-list";
  if (made.computeNode) { its.kind.passes = [made.computeNode].flat(); for (const pass of its.kind.passes) if (!pass?.isComputeNode) throw new Error(path + ": m.computeNode is a pass, Fn(() => { ... })().compute(count)"); }
  its.stores = facts.spec?.buffers ? storesNamed(born) : null;
  list.push(its);
  return its;
}

export class Dress {
  constructor(spec, facts = {}) { this.facts = facts; this.given = spec; this.spec = doorSpec(spec, facts.row); this.picture = null; this.look = null; this.kind = null; this.worn = []; this.held = new Map(); this.offs = []; this.isOver = false; dressings.add(this); this.resolve(); }
  resolve() {
    const { spec, facts } = this;
    this.hasFailed = false;
    try {
      if (spec.kind === "scripted") {
        const its = moduleOf(spec.script);
        if (!its.module) { its.ready.then(() => { if (!this.isOver) this.resolve(); }, (error) => { this.hasFailed = true; tell(error, facts.where ?? spec.script); }); return; }
        const own = scriptedKind(its.module, spec.script, spec.params ?? {}, { ...facts, spec, order: spec.renderOrder });
        this.book = own.book; this.stores = own.stores;
        this.take(own.kind);
        this.writeStandard(); writeParams(this.look, own.book, spec.params ?? {}); this.fill();
        this.picture = spec.view && own.isGlass ? viewPicture(spec, facts.row) : null; this.look.put(SEAT, this.picture?.seat ?? 0); if (facts.row) noteSheet(facts.row, spec);
        this.pictures({ ...Object.fromEntries(own.book.pictures), ...(this.picture ? { view: { held: this.picture } } : {}) });
        return;
      }
      if (spec.kind === "water") { const made = waterKind(spec, facts); this.book = null; this.take(made.kind); this.writeStandard(); made.write?.(this.look, spec); this.water = made; this.pictures(made.pictures ?? {}); return; }
      if (spec.view) { const made = viewKind(spec, facts); this.book = null; this.take(made.kind); this.writeStandard(); made.write(this.look, spec); this.water = made; this.pictures(made.pictures); return; }
      this.book = null;
      this.take(standardKind(spec, facts));
      this.writeStandard();
      const wants = {};
      for (const name of MAPS) if (spec[name]) wants[name] = { name: spec[name], srgb: name === "texture" || name === "emissiveMap" };
      if (facts.picture && !spec.texture) wants.texture = { name: facts.pictureName, srgb: true };
      this.pictures(wants);
    } catch (error) { this.hasFailed = true; tell(error, facts.where ?? spec.script ?? "a material"); }
  }
  take(kind) { if (this.kind === kind) return; const old = this.look; this.kind = kind; this.look = new Look(kind, old?.pictures ?? {}); this.rewear(); old?.drop(); }
  writeStandard() {
    const { spec, look } = this, [r, g, b, a] = readColour(spec.color ?? null), glow = readColour(spec.emissive ?? [0, 0, 0]), power = spec.emissiveIntensity ?? 1;
    if (this.facts.ink) writeInk(look, this.facts.ink);
    look.write(0, [r, g, b, a * (spec.opacity ?? 1), spec.roughness ?? 1, spec.metalness ?? 0, spec.normalScale ?? 1, spec.alphaTest ?? 0, glow[0] * power, glow[1] * power, glow[2] * power, spec.dissolve ?? 0, spec.repeat?.[0] ?? 1, spec.repeat?.[1] ?? 1, spec.offset?.[0] ?? 0, spec.offset?.[1] ?? 0, spec.textureScale ?? 1]);
  }
  pictures(wants) {
    for (const off of this.offs) off();
    this.offs.length = 0;
    const next = new Map(), { facts } = this;
    for (const slot in wants) { const { name, srgb, held } = wants[slot]; next.set(slot, held ?? pictureOf(name, { srgb, flip: facts.flip, where: facts.where })); }
    for (const old of this.held.values()) old.drop?.();
    this.held = next;
    const news = () => { if (this.isOver) return; const got = {}; for (const [slot, picture] of next) if (picture.texture) got[slot] = picture.texture; this.look.wear(got); this.rewear(); };
    for (const picture of next.values()) this.offs.push(picture.onReady(news));
    if (!next.size) news();
  }
  fill() {
    const { buffers } = this.spec;
    for (const name in buffers ?? {}) {
      if (this.filled?.[name] === buffers[name]) continue;
      const target = this.stores?.get(name);
      if (!target) throw new Error("this material names no buffer '" + name + "'; it names " + ([...(this.stores?.keys() ?? [])].join(", ") || "none"));
      fillStore(target, buffers[name]);
    }
    this.filled = { ...buffers };
  }
  wear(things, mesh, options = {}) { let worn = this.worn.find((one) => one.things === things); if (!worn) this.worn.push((worn = { things })); worn.mesh = mesh; worn.options = options; if (this.look) this.put(things, mesh, options); }
  put(things, mesh, options) { this.look.put(BASE_AT, things.at); things.wear(formOf(mesh, this.look.kind), this.look, options); }
  unwear(things) { this.worn = this.worn.filter((one) => one.things !== things); }
  rewear() { for (const { things, mesh, options } of this.worn) this.put(things, mesh, options); }
  relink() { const next = doorSpec(this.given, this.facts.row); if (JSON.stringify(next.view) !== JSON.stringify(this.spec.view)) { this.spec = next; this.resolve(); } }
  change(rest, value, spec = this.given) {
    const was = this.spec;
    this.given = spec; this.spec = doorSpec(spec, this.facts.row);
    if (was.kind !== this.spec.kind || was.script !== this.spec.script || Boolean(was.view) !== Boolean(this.spec.view) || !this.look) { this.resolve(); return true; }
    if (this.spec.kind === "scripted" && this.book) {
      const params = this.spec.params ?? {};
      for (const [name, had] of this.book.reads) if (JSON.stringify(params[name]) !== had) { this.resolve(); return true; }
      writeParams(this.look, this.book, params); this.writeStandard(); this.fill();
      if (this.facts.row) noteSheet(this.facts.row, this.spec);
      if (this.picture) try { this.picture.set(this.spec); } catch (error) { tell(error, this.facts.where ?? this.spec.script); }
      return true;
    }
    if (this.spec.kind === "water" || this.spec.view) { this.writeStandard(); this.water?.write?.(this.look, this.spec); return true; }
    if (standardKind(this.spec, this.facts) !== this.kind || MAPS.includes(rest) || rest === "") { this.resolve(); return true; }
    this.writeStandard();
    return true;
  }
  drop() { this.isOver = true; dressings.delete(this); for (const off of this.offs) off(); for (const picture of this.held.values()) picture.drop?.(); this.look?.drop(); this.look = null; this.worn.length = 0; }
}
export const dressOf = (spec, facts) => new Dress(spec, facts);
export function redress() { standards.clear(); scripts.clear(); for (const dress of dressings) { dress.kind = null; dress.resolve(); } }
export { FIRST, runTexture, shared, normalWorld, positionWorld, vertexColor };
