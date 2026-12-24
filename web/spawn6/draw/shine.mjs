import * as THREE from "./three.mjs";
import { looks, looked, wired, Kind, Look } from "./materials.mjs";
import { lightingBy } from "./nodes.mjs";

const { TSL } = THREE;
const { wgslFn, vec2, vec3, vec4, float, uv, texture, normalMap, bumpMap, positionWorld, positionLocal, normalLocal, normalWorld, normalWorldGeometry, screenUV, output } = TSL;
const ONE = "f32", THREE_ = "vec3<f32>", FOUR = "vec4<f32>";

const filmLight = wgslFn(`fn film_light(cos1: f32, film_ior: f32, thick: f32, f0: vec3<f32>) -> vec3<f32> {
  let iri = mix(1.0, film_ior, smoothstep(0.0, 0.03, thick)); let sin2 = (1.0 - cos1 * cos1) / (iri * iri); let under = 1.0 - sin2; if (under < 0.0) { return vec3f(1.0); }
  let cos2 = sqrt(under); let first = pow((iri - 1.0) / (iri + 1.0), 2.0); let top = first + (1.0 - first) * pow(1.0 - cos1, 5.0); let into = 1.0 - top; let edge = sqrt(clamp(f0, vec3f(0.0), vec3f(0.9999))); let base = (1.0 + edge) / (1.0 - edge);
  let q = (base - iri) / (base + iri); let low = q * q; let deep_ = low + (1.0 - low) * pow(1.0 - cos2, 5.0); let turn = 3.14159265 + select(vec3f(0.0), vec3f(3.14159265), base < vec3f(iri));
  let both = clamp(top * deep_, vec3f(1e-5), vec3f(0.9999)); let step_ = sqrt(both); let rest = into * into * deep_ / (1.0 - both); let path = 2.0 * iri * thick * cos2; var sum = top + rest; var part = rest - into;
  for (var m = 1; m <= 2; m++) {
    part *= step_; let phase = 6.2831853 * f32(m) * path * 1e-9; let lean = f32(m) * turn; let p2 = phase * phase;
    var xyz = vec3f(5.4856e-13, 4.4201e-13, 5.2481e-13) * sqrt(6.2831853 * vec3f(4.3278e9, 9.3046e9, 6.6121e9)) * cos(vec3f(1.6810e6, 1.7953e6, 2.2084e6) * phase + lean) * exp(-p2 * vec3f(4.3278e9, 9.3046e9, 6.6121e9));
    xyz.x += 9.7470e-14 * sqrt(6.2831853 * 4.5282e9) * cos(2.2399e6 * phase + lean.x) * exp(-4.5282e9 * p2); xyz /= 1.0685e-7;
    sum += part * 2.0 * (mat3x3f(3.2404542, -0.9692660, 0.0556434, -1.5371385, 1.8760108, -0.2040259, -0.4985314, 0.0415560, 1.0572252) * xyz);
  }
  return max(sum, vec3f(0.0));
}`);
const fuzzShare = wgslFn("fn fuzz_share(nv: f32, r: f32) -> f32 { let r2 = r * r; let a = select(-8.48 * r2 + 14.3 * r - 9.95, -339.2 * r2 + 161.4 * r - 25.9, r < 0.25); let b = select(1.97 * r2 - 3.27 * r + 0.72, 44.0 * r2 - 23.7 * r + 3.26, r < 0.25); return clamp(exp(a * nv + b) + select(0.1 * (r - 0.25), 0.0, r < 0.25), 0.0, 1.0); }");
const seenAt = wgslFn("fn seen_at(p: vec3<f32>, way: vec3<f32>, blur: f32) -> vec3<f32> { let from_ = camera.clip * vec4f(p, 1.0); let straight = vec2f(from_.x, -from_.y) / from_.w * 0.5 + 0.5; let to = camera.clip * vec4f(p + way, 1.0); var at = vec2f(to.x, -to.y) / to.w * 0.5 + 0.5; let size = vec2f(textureDimensions(deep)); if (textureLoad(deep, vec2i(clamp(at, vec2f(0.0), vec2f(0.99999)) * size), 0) > from_.z / from_.w) { at = straight; } if (blur < 0.002) { return textureSampleLevel(behind, smooth_clamp, at, 0.0).rgb; } var sum = vec3f(0.0); for (var k = 0; k < 12; k++) { let turn = f32(k) * 2.3999632; let wide = sqrt((f32(k) + 0.5) / 12.0) * blur; sum += textureSampleLevel(behind, smooth_clamp, at + vec2f(cos(turn) * camera.size.y / camera.size.x, sin(turn)) * wide, 0.0).rgb; } return sum / 12.0; }");
const seenThrough = wgslFn("fn seen_through(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, rough: f32, ior: f32, thick: f32, tint: vec4<f32>, spread: f32) -> vec3<f32> { let far = thick * length(world_of(thing_at)[0].xyz); let r = rough * clamp(ior * 2.0 - 2.0, 0.0, 1.0); let blur = r * r * 0.15; let mid = refract(-v, n, 1.0 / max(ior, 1.0)) * far; var c = vec3f(0.0); if (spread > 0.0) { let half_ = (ior - 1.0) * 0.025 * spread; c = vec3f(seen_at(p, refract(-v, n, 1.0 / max(ior - half_, 1.0)) * far, blur).r, seen_at(p, mid, blur).g, seen_at(p, refract(-v, n, 1.0 / (ior + half_)) * far, blur).b); } else { c = seen_at(p, mid, blur); } if (tint.w > 0.0) { c *= pow(max(tint.rgb, vec3f(1e-4)), vec3f(far / tint.w)); } return c; }", [seenAt]);

const PARTS = {
  coat: { needs: { coat: ONE, coat_rough: ONE, coat_normal: THREE_ }, begins: "let c_n = normalize(coat_normal); let c_r = clamp(coat_rough, 0.04, 1.0); let c_a = max(c_r * c_r, 0.002); let c_v = max(dot(c_n, v), 1e-3); var varnish = (around(reflect(-v, c_n), c_r) + sky) * mirror_share(vec3f(0.04), c_r, c_v) * occlusion;", lit: "let c_l = max(dot(c_n, way), 0.0); if (c_l > 0.0) { let c_h = max(dot(c_n, h), 0.0); let c_2 = c_a * c_a; let c_d = c_h * c_h * (c_2 - 1.0) + 1.0; let c_g = 0.5 / max(c_l * sqrt(c_v * c_v * (1.0 - c_2) + c_2) + c_v * sqrt(c_l * c_l * (1.0 - c_2) + c_2), 1e-5); varnish += power * lamp_now.specular * c_l * min(c_2 / (3.14159265 * c_d * c_d) * c_g, 64.0) * (0.04 + 0.96 * bend); }", ends: "let veil = clamp(coat, 0.0, 1.0); out_ = out_ * (1.0 - veil * (0.04 + 0.96 * pow(1.0 - c_v, 5.0))) + varnish * veil;" },
  sheen: { needs: { sheen: THREE_, sheen_rough: ONE }, uses: [fuzzShare], begins: "let s_r = clamp(sheen_rough, 0.07, 1.0); let s_i = 1.0 / (s_r * s_r); var fuzz = sheen * irradiance(n) * fuzz_share(nv, s_r) * occlusion;", lit: "fuzz += power * nl * sheen * (2.0 + s_i) * pow(max(1.0 - nh * nh, 0.0078125), s_i * 0.5) / 6.2831853 / (4.0 * (nl + nv - nl * nv));", ends: "out_ = out_ * (1.0 - 0.157 * max(sheen.r, max(sheen.g, sheen.b))) + fuzz;" },
  film: { needs: { film: ONE, film_ior: ONE, film_thick: ONE }, uses: [filmLight], base: "if (film > 0.0 && film_thick > 0.0) { let x = pow(1.0 - nv, 5.0); f0 = mix(f0, clamp((film_light(nv, film_ior, film_thick, f0) - vec3f(f90 * x)) / (1.0 - x), vec3f(0.0), vec3f(1.0)), clamp(film, 0.0, 1.0)); }" },
  brushed: { needs: { brushed: THREE_ }, base: "let pull = min(length(brushed), 1.0); let along = select(normalize(cross(n, select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(n.y) > 0.9))), brushed / max(pull, 1e-5), pull > 1e-4); let across = cross(n, along); let a_t = mix(a, 1.0, pull * pull); let bowed = normalize(cross(cross(across, v), across)); mirror_n = normalize(mix(bowed, n, pow(1.0 - pull * (1.0 - rough), 4.0)));", spot: "let t_h = dot(along, h); let b_h = dot(across, h); let w = vec3f(a * t_h, a_t * b_h, a_t * a * nh); let w2 = a_t * a / max(dot(w, w), 1e-9); spot = a_t * a * w2 * w2 / 3.14159265 * 0.5 / max(nl * length(vec3f(a_t * dot(along, v), a * dot(across, v), nv)) + nv * length(vec3f(a_t * dot(along, way), a * dot(across, way), nl)), 1e-5);" },
  through: { needs: { through: ONE, through_tint: THREE_ }, begins: "var back = irradiance(-n) * occlusion;", any: "back += power * max(-turn, 0.0) / 3.14159265;", matte: "under = mix(under, through_tint * (1.0 - metal) * back, clamp(through, 0.0, 1.0));" },
  flesh: { needs: { flesh_tint: THREE_, flesh: FOUR, flesh_scale: ONE }, begins: "var inner = vec3f(0.0);", any: "inner += power * (pow(clamp(dot(v, -(way + n * flesh.x)), 0.0, 1.0), flesh.w) * flesh_scale + flesh.y) * flesh.z;", matte: "under += inner * flesh_tint;" },
  clear: { needs: { clear: ONE, thick: ONE, thick_tint: FOUR, spread: ONE }, uses: [seenThrough], matte: "under = mix(under, seen_through(position, n, v, rough, ior, thick, thick_tint, spread) * albedo * (1.0 - metal) * (1.0 - share), clamp(clear, 0.0, 1.0));" },
};
const BASE = { albedo: THREE_, normal: THREE_, position: THREE_, roughness: ONE, metalness: ONE, occlusion: ONE, receives: ONE, ior: ONE, gloss_tint: THREE_, gloss_share: ONE }, made = new Map();
function richFor(names) {
  const key = names.join("_");
  let its = made.get(key);
  if (its) return its;
  const parts = names.map((name) => PARTS[name]), needs = Object.assign({}, BASE, ...parts.map((part) => part.needs)), say = (which) => parts.map((part) => part[which] ?? "").join("\n  ");
  its = wgslFn(`fn rich_${key || "plain"}(${Object.entries(needs).map(([name, type]) => name + ": " + type).join(", ")}) -> vec3<f32> {
  let n = normalize(normal); let v = select(normalize(camera.eye.xyz - position), -camera.ahead.xyz, camera.flags.w > 0.0); let rough = clamp(roughness, 0.04, 1.0); let metal = clamp(metalness, 0.0, 1.0); let a = max(rough * rough, 0.002); let nv = max(dot(n, v), 1e-3); var mirror_n = n;
  let f90 = mix(gloss_share, 1.0, metal); var f0 = mix(min(pow((ior - 1.0) / (ior + 1.0), 2.0) * gloss_tint, vec3f(1.0)) * gloss_share, albedo, metal); let sky = scene.sky.rgb * 0.5 + scene.ambient.rgb;
  ${say("base")}
  let low = mirror_share(vec3f(0.0), rough, nv); let share = f0 * (mirror_share(vec3f(1.0), rough, nv) - low) + f90 * low;
  var bright = (around(reflect(-v, mirror_n), rough) + sky) * share * occlusion; var matte = irradiance(n) * occlusion;
  ${say("begins")}
  let count = lamp_many(position);
  for (var i = 0; i < count; i++) {
    _ = lamp_next(i, position, n, receives); let way = lamp_now.direction; let power = lamp_now.radiance * lamp_now.shadow; let turn = dot(n, way); let nl = max(turn, 0.0); let h = normalize(way + v); let nh = max(dot(n, h), 0.0); let bend = pow(1.0 - max(dot(v, h), 0.0), 5.0);
    ${say("any")}
    if (nl > 0.0) {
      let a2 = a * a; let d = nh * nh * (a2 - 1.0) + 1.0; var spot = a2 / (3.14159265 * d * d) * 0.5 / max(nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2), 1e-5);
      ${say("spot")}
      bright += power * nl * lamp_now.specular * min(spot, 64.0) * (f0 + (vec3f(f90) - f0) * bend); matte += power * nl / 3.14159265;
      ${say("lit")}
    }
  }
  var under = albedo * (1.0 - metal) * matte;
  ${say("matte")}
  var out_ = under + bright;
  ${parts.map((part) => part.ends ?? "").reverse().join("\n  ")}
  return out_;
}`, parts.flatMap((part) => part.uses ?? []));
  made.set(key, its);
  return its;
}
const PARTS_BY_NEED = Object.keys(PARTS), DEFAULTS = { ior: () => float(1.5), gloss_tint: () => vec3(1), gloss_share: () => float(1), coat_rough: () => float(0), coat_normal: () => normalWorldGeometry, sheen_rough: () => float(1), film_ior: () => float(1.3), film_thick: () => float(400), thick: () => float(0), thick_tint: () => vec4(1, 1, 1, 0), spread: () => float(0), through_tint: () => vec3(1), flesh: () => vec4(0.1, 0, 0.1, 2), flesh_scale: () => float(10) };
const LEADS = { coat: "coat", sheen: "sheen", film: "film", brushed: "brushed", through: "through", flesh: "flesh_tint", clear: "clear" };
export const partsOf = (rich) => PARTS_BY_NEED.filter((name) => rich[LEADS[name]]);
export function richLight(rich, facts) {
  const names = partsOf(rich), given = { ...facts };
  for (const name of ["ior", "gloss_tint", "gloss_share", ...names.flatMap((one) => Object.keys(PARTS[one].needs))]) given[name] = rich[name] ?? DEFAULTS[name]();
  return richFor(names)(given);
}

const wayOut = wgslFn("fn way_out(n: vec3<f32>) -> vec3<f32> { return (camera.world * vec4f(n, 0.0)).xyz; }");
export const inWorld = (node) => wayOut(vec3(node));
const brushedAt = wgslFn("fn brushed_at(p: vec3<f32>, at: vec2<f32>, n: vec3<f32>, lean: vec2<f32>) -> vec3<f32> { let p1 = dpdx(p); let p2 = dpdy(p); let u1 = dpdx(at); let u2 = dpdy(at); let side = select(-1.0, 1.0, u1.x * u2.y - u2.x * u1.y >= 0.0); let t = normalize((p1 * u2.y - p2 * u1.y) * side + vec3f(1e-12, 0.0, 0.0)); let b = normalize((p2 * u1.x - p1 * u2.x) * side + vec3f(0.0, 1e-12, 0.0)); var way = t * lean.x + b * lean.y; way -= n * dot(way, n); let long = length(way); return select(vec3f(0.0), way / long * length(lean), long > 1e-5); }");
export const brushedBy = (lean, at = uv()) => brushedAt(positionWorld, at, normalWorld, lean);

const sampled = (material, name, at) => { const its = material[name]; return !its ? null : its.isNode ? its : texture(its, at ?? uv()); };
const plain = (colour) => (colour?.isColor ? vec3(colour.r, colour.g, colour.b) : null), timesOf = (a, b) => (a && b ? a.mul(b) : a ?? b);
const number = (node, value, picture, channel) => (node ? float(node) : timesOf(float(value), picture?.[channel]));
export function mapsOf(material, m, facts) {
  const { roughnessMap, metalnessMap, emissiveMap, alphaMap, aoMap, lightMap } = Object.fromEntries(["roughnessMap", "metalnessMap", "emissiveMap", "alphaMap", "aoMap", "lightMap"].map((name) => [name, sampled(material, name)]));
  if (roughnessMap && !material.roughnessNode) m.roughnessNode = m.roughnessNode.mul(roughnessMap.g);
  if (metalnessMap && !material.metalnessNode) m.metalnessNode = m.metalnessNode.mul(metalnessMap.b);
  if (emissiveMap && m.emissiveNode && !material.emissiveNode) m.emissiveNode = m.emissiveNode.mul(emissiveMap.rgb);
  if (alphaMap && !material.opacityNode) m.opacityNode = m.opacityNode.mul(alphaMap.g);
  if (aoMap && !material.aoNode) { const shade = aoMap.r.sub(1).mul(material.aoMapIntensity ?? 1).add(1); m.occlusionNode = m.occlusionNode ? m.occlusionNode.mul(shade) : shade; }
  if (lightMap) m.emissiveNode = (m.emissiveNode ?? vec3(0)).add(vec3(m.colorNode.rgb ?? m.colorNode).mul(lightMap.rgb).mul((material.lightMapIntensity ?? 1) / Math.PI));
  if (!m.normalNode && material.normalMap) m.normalNode = normalMap(sampled(material, "normalMap"), vec2(material.normalScale?.x ?? 1, material.normalScale?.y ?? 1)); else if (!m.normalNode && material.bumpMap) m.normalNode = bumpMap(sampled(material, "bumpMap"), float(material.bumpScale ?? 1));
  if (material.displacementMap && !m.positionNode) m.positionNode = positionLocal.add(normalLocal.normalize().mul(texture(material.displacementMap, uv()).level(0).x.mul(material.displacementScale ?? 1).add(material.displacementBias ?? 0)));
  if (material.flatShading === true) m.flatShading = true;
}

export function physicalOf(material) {
  const its = material, map = (name) => sampled(its, name), rich = { ior: float(its.iorNode ?? its.ior ?? 1.5) };
  const { specularColorMap, specularIntensityMap, clearcoatMap, clearcoatRoughnessMap, sheenColorMap, sheenRoughnessMap, iridescenceMap, iridescenceThicknessMap, transmissionMap, thicknessMap, anisotropyMap } = Object.fromEntries(["specularColorMap", "specularIntensityMap", "clearcoatMap", "clearcoatRoughnessMap", "sheenColorMap", "sheenRoughnessMap", "iridescenceMap", "iridescenceThicknessMap", "transmissionMap", "thicknessMap", "anisotropyMap"].map((name) => [name, map(name)]));
  rich.gloss_tint = its.specularColorNode ? vec3(its.specularColorNode) : timesOf(plain(its.specularColor) ?? vec3(1), specularColorMap?.rgb); rich.gloss_share = number(its.specularIntensityNode, its.specularIntensity ?? 1, specularIntensityMap, "a");
  if (its.clearcoatNode || its.clearcoat > 0) { rich.coat = number(its.clearcoatNode, its.clearcoat ?? 1, clearcoatMap, "r"); rich.coat_rough = number(its.clearcoatRoughnessNode, its.clearcoatRoughness ?? 0, clearcoatRoughnessMap, "g"); rich.coat_normal = its.clearcoatNormalNode ? inWorld(its.clearcoatNormalNode) : its.clearcoatNormalMap ? inWorld(normalMap(map("clearcoatNormalMap"), vec2(its.clearcoatNormalScale?.x ?? 1, its.clearcoatNormalScale?.y ?? 1))) : normalWorldGeometry; }
  if (its.sheenNode || its.sheen > 0) { rich.sheen = its.sheenNode ? vec3(its.sheenNode) : timesOf((plain(its.sheenColor) ?? vec3(0)).mul(its.sheen), sheenColorMap?.rgb); rich.sheen_rough = number(its.sheenRoughnessNode, its.sheenRoughness ?? 1, sheenRoughnessMap, "a"); }
  if (its.iridescenceNode || its.iridescence > 0) { const [thin, thick] = its.iridescenceThicknessRange ?? [100, 400]; rich.film = number(its.iridescenceNode, its.iridescence ?? 1, iridescenceMap, "r"); rich.film_ior = float(its.iridescenceIORNode ?? its.iridescenceIOR ?? 1.3); rich.film_thick = its.iridescenceThicknessNode ? float(its.iridescenceThicknessNode) : iridescenceThicknessMap ? iridescenceThicknessMap.g.mul(thick - thin).add(thin) : float(thick); }
  if (its.anisotropyNode || its.anisotropy > 0) { const turn = its.anisotropyRotation ?? 0, lean = vec2(Math.cos(turn), Math.sin(turn)).mul(its.anisotropy ?? 1); let own = lean; if (anisotropyMap) { const way = anisotropyMap.rg.mul(2).sub(1).normalize().mul(anisotropyMap.b); own = vec2(lean.x.mul(way.x).sub(lean.y.mul(way.y)), lean.y.mul(way.x).add(lean.x.mul(way.y))); } rich.brushed = brushedBy(its.anisotropyNode ? vec2(its.anisotropyNode) : own); }
  if (its.transmissionNode || its.transmission > 0) { const far = its.attenuationDistanceNode ? float(its.attenuationDistanceNode) : float(Number.isFinite(its.attenuationDistance) ? its.attenuationDistance : 0); rich.clear = number(its.transmissionNode, its.transmission ?? 1, transmissionMap, "r"); rich.thick = number(its.thicknessNode, its.thickness ?? 0, thicknessMap, "g"); rich.thick_tint = vec4(its.attenuationColorNode ? vec3(its.attenuationColorNode) : plain(its.attenuationColor) ?? vec3(1), far); rich.spread = float(its.dispersionNode ?? its.dispersion ?? 0); }
  if (its.thicknessColorNode) { rich.flesh_tint = vec3(its.thicknessColorNode); rich.flesh = vec4(float(its.thicknessDistortionNode ?? 0.1), float(its.thicknessAmbientNode ?? 0), float(its.thicknessAttenuationNode ?? 0.1), float(its.thicknessPowerNode ?? 2)); rich.flesh_scale = float(its.thicknessScaleNode ?? 10); }
  return rich;
}

const daylight = wgslFn("fn daylight(n: vec3<f32>) -> vec3<f32> { return irradiance(n); }");
const matte = (surface) => surface.albedo.mul(daylight(surface.normal)).mul(surface.occlusion), falls = (surface, light) => surface.normal.dot(light.direction);
function toonBy(material) {
  const ramp = material.gradientMap;
  const step = (turn) => (ramp ? (ramp.isNode ? ramp.sample(vec2(turn.mul(0.5).add(0.5), 0)) : texture(ramp, vec2(turn.mul(0.5).add(0.5), 0))).level(0).rgb : vec3(turn.lessThan(0.7).select(0.7, 1)));
  return (surface, lights) => matte(surface).add(lights.each((light) => surface.albedo.mul(light.radiance).mul(step(falls(surface, light))).div(Math.PI)));
}
const lambert = (surface, lights) => matte(surface).add(lights.each((light) => surface.albedo.mul(light.radiance).mul(falls(surface, light).max(0)).div(Math.PI)));
function phongBy(material) {
  const share = sampled(material, "specularMap"), gloss = timesOf(material.specularNode ? vec3(material.specularNode) : plain(material.specular) ?? vec3(0.067), share?.r), sharp = float(material.shininessNode ?? material.shininess ?? 30).max(1e-4);
  return (surface, lights) => matte(surface).add(lights.each((light) => {
    const h = light.direction.add(surface.view).normalize(), bend = surface.view.dot(h).clamp(0, 1).oneMinus().pow(5), bright = gloss.add(gloss.oneMinus().mul(bend)).mul(sharp.mul(0.5).add(1).mul(0.25 / Math.PI)).mul(surface.normal.dot(h).max(1e-5).pow(sharp)).mul(light.specular);
    return surface.albedo.div(Math.PI).add(bright).mul(light.radiance).mul(falls(surface, light).max(0));
  }));
}
export function lightOf(material) {
  const by = material.isMeshToonNodeMaterial ? toonBy(material) : material.isMeshPhongNodeMaterial ? phongBy(material) : material.isMeshLambertNodeMaterial ? lambert : null;
  return by && lightingBy(by, {});
}
const matcapAt = wgslFn("fn matcap_at(n_: vec3<f32>, p: vec3<f32>) -> vec2<f32> { let turn = transpose(mat3x3f(camera.world[0].xyz, camera.world[1].xyz, camera.world[2].xyz)); let v = turn * select(normalize(camera.eye.xyz - p), -camera.ahead.xyz, camera.flags.w > 0.0); let n = turn * normalize(n_); let x = normalize(vec3f(v.z, 0.0, -v.x)); let y = cross(v, x); return vec2f(dot(x, n), dot(y, n)) * 0.495 + 0.5; }");
export function matcapOf(material, colour) {
  const at = matcapAt(normalWorld, positionWorld), its = material.matcap, shade = its ? (its.isNode ? its.sample(at) : texture(its, at)).rgb : vec3(at.y.mix(0.2, 0.8));
  return vec4(vec3(colour.rgb ?? colour).mul(shade), colour.a ?? 1);
}

const twins = new Map(), ghostShare = wgslFn("fn ghost_share(at: vec2<f32>) -> f32 { let its = things[thing_at].facts; let mark = textureLoad(behind, vec2i(clamp(at, vec2f(0.0), vec2f(0.99999)) * vec2f(textureDimensions(behind))), 0).a; let k = looks[its.w]; let way = looks[its.w + 1u]; var ahead = way.xyz; if (way.w >= 0.0) { let j = its.y + u32(way.w) * 3u; ahead = vec3f(dot(bones[j].xyz, way.xyz), dot(bones[j + 1u].xyz, way.xyz), dot(bones[j + 2u].xyz, way.xyz)); } ahead = normalize(normal_of(thing_at) * ahead); let spot = (world_of(thing_at) * vec4f(looks[its.w + 2u].xyz, 1.0)).xyz; let to = select(normalize(camera.eye.xyz - spot), -camera.ahead.xyz, camera.flags.w > 0.0); if (abs(mark - f32(its.z)) > 0.25 || dot(ahead, to) < k.y) { return 0.0; } return k.x; }");
function twinOf(kind, name, given, dress) {
  const key = name + kind.id;
  let its = twins.get(key);
  if (!its) { const material = Object.create(kind.material); dress(material); twins.set(key, (its = new Kind(kind.name + " " + name, { phase: kind.phase, shades: kind.shades, blend: kind.blend, write: kind.write, test: kind.test, bias: kind.bias, order: kind.order, mask: kind.mask, slots: kind.slots, where: kind.where, ...given, material }))); }
  return its;
}
const wornAs = (look, kind) => Object.create(look, { kind: { value: kind } });
export const marked = (look) => (look.kind.phase !== "solid" ? look : wornAs(look, twinOf(look.kind, "marked", {}, (m) => { m.outputNode = vec4((look.kind.material.outputNode ?? output).rgb, wired("float", "f32(things[thing_at].facts.z)")); })));
export const ghosted = (look) => wornAs(look, twinOf(look.kind, "ghost", { phase: "glass", shades: false, blend: "normal", write: false, test: false, order: look.kind.order + 1 }, (m) => { m.transparent = true; m.outputNode = vec4((look.kind.material.outputNode ?? output).rgb, ghostShare(screenUV)); }));
export { looks, Look, looked };
