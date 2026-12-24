import * as THREE from "./three.mjs";

const { TSL, NodeMaterial } = THREE;
const { vec3, vec4, float, wgslFn, diffuseColor, positionLocal, normalLocal, positionWorld, normalWorld, attribute, output } = TSL;

const litSurface = wgslFn("fn lit_surface(albedo: vec3<f32>, normal: vec3<f32>, position: vec3<f32>, roughness: f32, metalness: f32, occlusion: f32, receives: f32) -> vec3<f32> { return shaded(Surface(albedo, normalize(normal), select(normalize(camera.eye.xyz - position), -camera.ahead.xyz, camera.flags.w > 0.0), position, clamp(roughness, 0.04, 1.0), clamp(metalness, 0.0, 1.0), occlusion), receives); }");
const inHaze = wgslFn("fn in_haze(color: vec3<f32>, position: vec3<f32>) -> vec3<f32> { return fogged(color, position); }");
const outOfHaze = wgslFn("fn out_of_haze(color: vec3<f32>, position: vec3<f32>) -> vec3<f32> { return color * (1.0 - haze(position)); }");
const skinnedAt = wgslFn("fn skinned_at(p: vec3<f32>, joints: vec4<u32>, weights: vec4<f32>) -> vec3<f32> { let from_ = things[thing_at].facts.y; var out_ = vec3f(0.0); for (var k = 0u; k < 4u; k++) { let w = weights[k]; if (w > 0.0) { let at = from_ + joints[k] * 3u; out_ += w * vec3f(dot(bones[at], vec4f(p, 1.0)), dot(bones[at + 1u], vec4f(p, 1.0)), dot(bones[at + 2u], vec4f(p, 1.0))); } } return out_; }");
const skinnedWay = wgslFn("fn skinned_way(n: vec3<f32>, joints: vec4<u32>, weights: vec4<f32>) -> vec3<f32> { let from_ = things[thing_at].facts.y; var out_ = vec3f(0.0); for (var k = 0u; k < 4u; k++) { let w = weights[k]; if (w > 0.0) { let at = from_ + joints[k] * 3u; out_ += w * vec3f(dot(bones[at].xyz, n), dot(bones[at + 1u].xyz, n), dot(bones[at + 2u].xyz, n)); } } return normalize(out_); }");
const swayed = wgslFn("fn swayed(p: vec3<f32>, weight: f32) -> vec3<f32> { if (weight <= 0.0 || camera.wind.z <= 0.0) { return p; } let base = world_of(thing_at); let at = (base * vec4f(p, 1.0)).xyz; let t = camera.eye.w; let along = dot(at.xz, camera.wind.xy); let gust = 0.6 + 0.4 * sin(t * 0.7 - along * 0.15) ; let quick = sin(t * 2.3 + along * 0.9 + base[3].x * 1.7) * 0.35 + sin(t * 4.1 + at.x * 1.3 + at.z) * 0.12; let push = vec3f(camera.wind.x, 0.0, camera.wind.y) * (gust + quick) * camera.wind.z * weight; let to = unworld_of(thing_at); return p + (to * vec4f(push, 0.0)).xyz; }");

export class Painted extends NodeMaterial {
  static get type() { return "PaintedNodeMaterial"; }
  constructor() {
    super();
    this.lights = false; this.fog = true; this.unlit = false; this.cuts = false; this.skinned = false; this.sways = false; this.receives = true; this.lightingFn = null; this.shape = null;
    this.roughnessNode = null; this.metalnessNode = null; this.normalNode = null; this.occlusionNode = null; this.additive = false; this.opening = null;
  }
  setupDiffuseColor(builder, geometry) {
    if (this.opening) { const now = TSL.getCurrentStack(); for (const node of this.opening) now.addToStack(node); }
    return super.setupDiffuseColor(builder, geometry);
  }
  setupPosition(builder) {
    const { geometry } = builder;
    if (geometry.hasAttribute("joints")) {
      const joints = attribute("joints", "uvec4"), weights = attribute("weights", "vec4");
      positionLocal.assign(skinnedAt(positionLocal, joints, weights));
      normalLocal.assign(skinnedWay(normalLocal, joints, weights));
    }
    if (this.sways && geometry.hasAttribute("surface")) positionLocal.assign(swayed(positionLocal, attribute("surface", "vec4").w));
    if (this.bendNode) positionLocal.assign(this.bendNode);
    if (this.positionNode !== null) positionLocal.assign(vec3(this.positionNode));
    return positionLocal;
  }
  setupLighting(builder) {
    if (builder.variant === "shade") return vec3(0);
    let out = diffuseColor.rgb;
    if (!this.unlit) {
      const facts = { albedo: diffuseColor.rgb, normal: normalWorld, position: positionWorld, roughness: float(this.roughnessNode ?? 1), metalness: float(this.metalnessNode ?? 0), occlusion: float(this.occlusionNode ?? 1), receives: float(this.receives ? 1 : 0) };
      out = this.lightingFn ? this.lightingFn(facts, builder) : litSurface(facts);
    }
    if (this.emissiveNode) out = out.add(vec3(this.emissiveNode));
    if (this.fog) out = (this.additive ? outOfHaze : inHaze)({ color: out, position: positionWorld });
    return out;
  }
  setupFog(builder, node) { return node; }
}
export { vec4, output };
