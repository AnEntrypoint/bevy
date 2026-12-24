import { TSL, passes, sceneDepthAt } from "../draw/nodes.mjs";
import { readColour } from "../draw/colour.mjs";

const { wgslFn, vec2, vec3, float, screenUV, screenSize, screenCoordinate, time, mix } = TSL;
const LUMA = vec3(0.2126, 0.7152, 0.0722);
const rgb = (c) => vec3(c?.isNode ? (c.rgb ?? c) : colour(c));
const colour = (given) => { if (given?.isNode) return vec3(given); const [r, g, b] = readColour(given); return vec3(r, g, b); };
const three = (given) => (given?.isNode ? vec3(given) : typeof given === "number" ? vec3(given) : vec3(...(Array.isArray(given) ? given : [given.r ?? given.x, given.g ?? given.y, given.b ?? given.z])));
const sampledOf = (c) => { if (!passes.sampled) throw new Error("this effect reads other pixels: it belongs in a look"); return passes.sampled(c); };
const texel = () => vec2(1).div(screenSize);
const noise = wgslFn("fn film_noise(p: vec2<f32>, t: f32) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031 + fract(t * 7.13) * 3.7); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }");
const curved = wgslFn("fn film_curve(c: vec3<f32>, contrast: f32) -> vec3<f32> { return 0.18 * pow(max(c, vec3f(0.0)) / 0.18, vec3f(contrast)); }");

export function grade(given, { exposure, saturation, contrast, brightness, lift, gamma, gain, temperature, tint: green, haze, hazeColor } = {}) {
  let c = rgb(given);
  if (exposure !== undefined) c = c.mul(exposure);
  if (temperature !== undefined || green !== undefined) { const warm = float(temperature ?? 0), magenta = float(green ?? 0), turn = vec3(warm.mul(0.14).add(magenta.mul(0.05)).add(1), float(1).sub(magenta.mul(0.1)), float(1).sub(warm.mul(0.18)).add(magenta.mul(0.05))); c = c.mul(turn.div(turn.dot(LUMA))); }
  if (gain !== undefined) c = c.mul(three(gain));
  if (lift !== undefined) { const up = three(lift); c = c.add(up.mul(vec3(1).sub(c.clamp(0, 1)))); }
  if (gamma !== undefined) c = c.max(0).pow(vec3(1).div(three(gamma).max(0.01)));
  if (contrast !== undefined) c = curved(c, float(contrast));
  if (brightness !== undefined) c = c.add(brightness);
  if (saturation !== undefined) c = mix(vec3(c.dot(LUMA)), c, saturation);
  if (haze !== undefined) { const thick = float(haze).clamp(0, 1); c = mix(c, colour(hazeColor ?? [0.62, 0.7, 0.78]), thick.mul(float(1).sub(c.dot(LUMA).clamp(0, 1).mul(0.6)))); }
  return c.max(0);
}
export function vignette(given, intensity = 0.3, { color = [0, 0, 0], roundness = 2, feather = 0.45 } = {}) {
  const c = rgb(given), at = screenUV.sub(0.5).abs().mul(2), away = at.x.pow(roundness).add(at.y.pow(roundness)).pow(float(1).div(roundness)).div(1.35);
  return mix(c, colour(color), away.smoothstep(float(1).sub(feather).mul(0.8), 1).mul(intensity).clamp(0, 1));
}
const grainOf = (given, intensity, size) => { const c = rgb(given), light = c.dot(LUMA).clamp(0, 1), n = noise(screenCoordinate.xy.div(size).floor(), time.mul(24).floor().div(24)).sub(0.5); return c.add(n.mul(intensity).mul(light.sqrt().mul(0.8).add(0.2))).max(0); };
export const grain = (given, intensity = 0.05) => grainOf(given, intensity, 1);
export function film(given, intensity = 0.5) { const c = rgb(given), soft = mix(vec3(c.dot(LUMA)), curved(c, float(1.12)), 0.88).mul(vec3(1.04, 1, 0.94)); return grainOf(mix(c, soft, intensity), float(intensity).mul(0.12), 1.5); }
export const tint = (given, color, amount = 0.5) => { const c = rgb(given), to = colour(color); return mix(c, to.mul(c.dot(LUMA)).div(to.dot(LUMA).max(0.05)), amount); };
export const scanlines = (given, intensity = 0.3, count = 240) => { const wave = screenUV.y.mul(count).mul(Math.PI * 2).cos().mul(0.5).add(0.5); return rgb(given).mul(float(1).sub(wave.mul(intensity))); };
export function dotScreen(given, angle = 1.57, scale = 1) {
  const c = rgb(given), a = float(angle), p = screenCoordinate.xy.mul(scale).mul(0.9), s = a.sin(), k = a.cos(), dots = k.mul(p.x).sub(s.mul(p.y)).sin().mul(s.mul(p.x).add(k.mul(p.y)).sin()).mul(4), light = c.dot(LUMA).max(0).sqrt();
  return c.mul(light.mul(10).sub(5).add(dots).clamp(0, 1).mul(0.9).add(0.1));
}
export function chromaticAberration(given, strength = 0.003) {
  const from = sampledOf(given), way = screenUV.sub(0.5).mul(2).mul(strength);
  return vec3(from.sample(screenUV.add(way)).r, from.sample(screenUV).g, from.sample(screenUV.sub(way)).b);
}
export function pixelate(given, size = 4) { const from = sampledOf(given), cell = vec2(float(size).max(1)); return rgb(from.sample(screenCoordinate.xy.div(cell).floor().add(0.5).mul(cell).div(screenSize))); }
const along = (from, way) => { let sum = vec3(0), whole = 0; for (let k = -6; k <= 6; k++) { const weight = Math.exp(-k * k * 0.08); whole += weight; sum = sum.add(rgb(from.sample(screenUV.add(way.mul(k)))).mul(weight)); } return sum.div(whole); };
export function blur(given, amount = 0.5) { const reach = texel().mul(float(amount).clamp(0, 1).mul(4)), across = along(sampledOf(given), vec2(reach.x, 0)); return along(sampledOf(across), vec2(0, reach.y)); }
export function dof(given, viewZ, focusDistance = 10, focusRange = 5, bokehScale = 1) {
  const from = sampledOf(given), spread = (metres) => metres.sub(focusDistance).abs().sub(float(focusRange).mul(0.5)).div(float(focusRange).max(0.01)).clamp(0, 1).mul(bokehScale).mul(8), here = float(viewZ).abs(), own = spread(here).toVar(), one = texel();
  let sum = rgb(from.sample(screenUV)), whole = float(1);
  for (let k = 1; k <= 24; k++) {
    const turn = k * 2.399963, far = Math.sqrt(k / 24), at = screenUV.add(vec2(Math.cos(turn) * far, Math.sin(turn) * far).mul(one).mul(float(bokehScale).mul(8))), its = sceneDepthAt(at), reach = its.greaterThan(here).select(spread(its).min(own), spread(its)), weight = reach.smoothstep(float(bokehScale).mul(8 * far).sub(1.5), float(bokehScale).mul(8 * far)).max(0);
    sum = sum.add(rgb(from.sample(at)).mul(weight)); whole = whole.add(weight);
  }
  return sum.div(whole);
}
export const bloom = (given) => given;