import * as THREE from "./three.mjs";
import { desk } from "./desk.mjs";
import { readColour } from "./colour.mjs";
import { looked, wired } from "./materials.mjs";
import { shown } from "./rows.mjs";

const { TSL, Matrix4, Vector3 } = THREE;
const { wgslFn, screenUV, vec4, float, uniform, attribute, Fn, Loop, vec3, normalWorld, normalWorldGeometry, positionWorld, cameraPosition, diffuseColor } = TSL;
const tag = (node, name) => { node[name] = true; return node; };

const depthAt = wgslFn("fn scene_metres(at_uv: vec2<f32>) -> f32 { let size = vec2f(textureDimensions(deep)); let d = textureLoad(deep, vec2i(clamp(at_uv, vec2f(0.0), vec2f(0.99999)) * size), 0); if (camera.flags.w > 0.0) { return camera.range.x + (1.0 - d) * (camera.range.y - camera.range.x); } return camera.projection[3].z / max(d + camera.projection[2].z, 1e-7); }");
const sceneAt = wgslFn("fn scene_colour(at_uv: vec2<f32>) -> vec4<f32> { return textureSampleLevel(behind, smooth_clamp, at_uv, 0.0); }");
const nearness = wgslFn("fn metres_ahead(p: vec3<f32>) -> f32 { return dot(p - camera.eye.xyz, camera.ahead.xyz); }");
export const sceneDepthAt = (uv) => tag(depthAt(uv), "readsScene");
export const sceneDepth = sceneDepthAt(screenUV);
export const viewportSharedTexture = (uv = screenUV) => tag(sceneAt(uv), "readsScene");
export const depthFade = (metres = 1) => tag(sceneDepth.sub(nearness(positionWorld)).div(metres).clamp(0, 1), "readsScene");

export const hearing = { users: 0 };
export const audioLevel = tag(wired("float", "scene.sound.x"), "hears");
const spectrumAt = wgslFn("fn sound_at(x: f32) -> f32 { let at = clamp(x, 0.0, 1.0) * 127.0; let i = u32(at); let j = min(i + 1u, 127u); return mix(scene.spectrum[i / 4u][i % 4u], scene.spectrum[j / 4u][j % 4u], fract(at)); }");
export const audioSpectrum = (x) => tag(spectrumAt(float(x)), "hears");

const NOTHING = new Matrix4().makeScale(0, 0, 0);
const matrixOf = (id) => { const row = desk.world?.named?.(id, desk.place); return (row && shown[row.num]?.matrix) || NOTHING; };
export const objectWorldMatrix = (id) => uniform(new Matrix4()).onRenderUpdate((_, self) => { self.value.copy(matrixOf(id)); });
export const objectPosition = (id) => uniform(new Vector3()).onRenderUpdate((_, self) => { self.value.setFromMatrixPosition(matrixOf(id)); });
export const objectScale = (id) => uniform(new Vector3()).onRenderUpdate((_, self) => { self.value.setFromMatrixScale(matrixOf(id)); });
export const objectDirection = (id) => uniform(new Vector3()).onRenderUpdate((_, self) => { const e = matrixOf(id).elements; self.value.set(-e[8], -e[9], -e[10]).normalize(); });

export const materialColor = looked(0, 3), materialOpacity = wired("float", "looks[look_at].w"), materialEmissive = looked(2, 3);
export const color = (...given) => { if (given.length === 1 && typeof given[0] === "string") { const [r, g, b] = readColour(given[0]); return vec3(r, g, b); } if (given.length === 1 && typeof given[0] === "number" && given[0] > 1) { const [r, g, b] = readColour(given[0]); return vec3(r, g, b); } return TSL.color(...given); };
export const vertexColor = (index = 0) => TSL.vertexColor(index);

export const sunDirection = wired("vec3", "scene.sun_to.xyz"), sunRadiance = wired("vec3", "scene.sun.rgb"), ambientRadiance = wired("vec3", "((scene.sky.rgb * 0.5 + scene.ground.rgb * 0.5 + scene.ambient.rgb) * 3.14159265)");
export const wet = wired("float", "scene.sound.z"), rain = wired("float", "scene.sound.w"), windDirection = wired("vec2", "camera.wind.xy"), windSpeed = wired("float", "camera.wind.z"), windTravel = wired("vec2", "(camera.wind.xy * camera.wind.w)");
const fogTo = wgslFn("fn fog_toward(way: vec3<f32>) -> vec3<f32> { return fog_tint(way); }"), sunSeen = wgslFn("fn sun_seen(p: vec3<f32>) -> f32 { return sun_shade(p, scene.sun_to.xyz); }");
export const fogColor = (toward) => fogTo(toward), sunVisibility = (p) => sunSeen(p);
const allAt = wgslFn("fn lights_at(p: vec3<f32>, shadow: f32) -> vec3<f32> { var sum = scene.sun.rgb * select(1.0, sun_shade(p, scene.sun_to.xyz), shadow > 0.0); let n = lamp_many(p); for (var i = 1; i < n; i++) { _ = lamp_next(i, p, vec3f(0.0, 1.0, 0.0), shadow); sum += lamp_now.radiance * lamp_now.shadow; } return sum; }");
const manyAt = wgslFn("fn lights_many(p: vec3<f32>) -> i32 { return lamp_many(p) - 1; }"), oneAt = wgslFn("fn lights_one(p: vec3<f32>, which: i32) -> vec3<f32> { let n = lamp_many(p); for (var i = 1; i < n; i++) { _ = lamp_next(i, p, vec3f(0.0, 1.0, 0.0), 1.0); if (i - 1 == which) { return lamp_now.radiance * lamp_now.shadow; } } return vec3f(0.0); }"), placeAt = wgslFn("fn lights_place(p: vec3<f32>, which: i32) -> vec3<f32> { var left = lamp_mask(p); var i = 0; for (var w = 0u; w < 4u; w++) { while (left[w] != 0u) { let k = firstTrailingBit(left[w]); left[w] &= left[w] - 1u; if (i == which) { return bitcast<vec4f>(lamps[(w * 32u + k) * 4u]).xyz; } i++; } } return vec3f(0.0); }");
export const lightsAt = (p, { shadow = true } = {}) => allAt(p, float(shadow ? 1 : 0)), lightCount = (p) => manyAt(p), lightRadiance = (p, i) => oneAt(p, i), lightPosition = (p, i) => placeAt(p, i);

const LAMP = { direction: ["vec3<f32>", "lamp_now.direction"], color: ["vec3<f32>", "lamp_now.radiance"], shadow: ["f32", "lamp_now.shadow"], radiance: ["vec3<f32>", "(lamp_now.radiance * lamp_now.shadow)"], specular: ["f32", "lamp_now.specular"], isSun: ["bool", "(k == 0)"] };
const READ = Object.fromEntries(Object.entries(LAMP).map(([name, [type, words]]) => [name, wgslFn("fn lamp_" + name + "_(k: i32) -> " + type + " { return " + words + "; }")]));
const many = wgslFn("fn lamp_count_(p: vec3<f32>) -> i32 { return lamp_many(p); }"), nextLamp = wgslFn("fn lamp_step_(i: i32, p: vec3<f32>, n: vec3<f32>, receives: f32) -> i32 { return lamp_next(i, p, n, receives); }");
const meanSky = wgslFn("fn lamp_ambient_(n: vec3<f32>) -> vec3<f32> { return (mix(scene.ground.rgb, scene.sky.rgb, n.y * 0.5 + 0.5) + scene.ambient.rgb) * 3.14159265; }");
const roundSky = wgslFn("fn lamp_round_(albedo: vec3<f32>, n: vec3<f32>, v: vec3<f32>, roughness: f32, metalness: f32) -> vec3<f32> { let f0 = mix(vec3f(0.04), albedo, metalness); let bare = textureSampleLevel(surround, smooth_clamp, octa(n) * (31.0 / 32.0) + 0.5 / 32.0, 1, 2.0).rgb * scene.sky.w; return albedo * (1.0 - metalness) * bare + around(reflect(-v, n), roughness) * mirror_share(f0, roughness, max(dot(n, v), 1e-3)); }");
export function lightingBy(script, ctx) {
  return (facts, builder) => Fn(() => {
    const normal = normalWorld.toVar(), view = cameraPosition.sub(positionWorld).normalize().toVar(), receives = facts.receives;
    const kind = facts.attribute ? float(facts.attribute).round() : builder.geometry.hasAttribute("attribute") ? attribute("attribute", "float").round() : float(0);
    const surface = { albedo: diffuseColor.rgb, normal, geometryNormal: normalWorldGeometry, view, position: positionWorld, roughness: facts.roughness.clamp(0.04, 1), metalness: facts.metalness.clamp(0, 1), occlusion: facts.occlusion, attribute: kind };
    const lights = {
      ambient: meanSky(normal), environment: roundSky(surface.albedo, normal, view, surface.roughness, surface.metalness),
      each(fn) {
        const sum = vec3(0).toVar(), count = many(positionWorld).toVar();
        Loop({ start: 0, end: count, type: "int" }, ({ i }) => { const k = nextLamp(i, positionWorld, normal, receives).toVar(), light = {}; for (const name in READ) light[name] = READ[name](k); sum.addAssign(fn(light)); });
        return sum;
      },
    };
    return vec3(script(surface, lights, ctx));
  })();
}
export const passes = { sampled: null };
export const convertToTexture = (node) => { if (!passes.sampled) throw new Error("convertToTexture belongs in a look"); return passes.sampled(node); };
export const texture = (from, at, level) => (from?.isNode && !from.isTextureNode && passes.sampled ? passes.sampled(from).sample(at) : TSL.texture(from, at, level));
export { TSL, THREE, vec4, tag };
