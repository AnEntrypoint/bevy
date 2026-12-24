import * as THREE from "./three.mjs";
import { Kind, looked } from "./materials.mjs";
import { Painted } from "./painted.mjs";
import { readColour } from "./colour.mjs";
import { normalsOf } from "./meshes.mjs";

const { TSL } = THREE, { wgslFn, vec3, positionLocal, normalLocal, normalViewGeometry } = TSL;
const PLAIN = 2, LIGHTNESS = 0.58, MOST = 0.9, BROWN = [0.035, 0.052];
export const INK_AT = 17;
const pushed = wgslFn("fn ink_pushed(p: vec3<f32>, n: vec3<f32>, px: f32) -> vec3<f32> { let at = (world_of(thing_at) * vec4f(p, 1.0)).xyz; let way = normalize(normal_of(thing_at) * n); let far = select(clamp(dot(at - camera.eye.xyz, camera.ahead.xyz), 0.05, 8.0), 1.0, camera.flags.w > 0.0); let wide = min(px, 63.0 * 1080.0 / camera.size.y) * 2.0 / (1080.0 * camera.projection[1].y) * far; return p + (unworld_of(thing_at) * vec4f(way * wide, 0.0)).xyz; }");
const shaded = wgslFn("fn ink_shade(c: vec3<f32>, share: f32, warm: f32) -> vec3<f32> { let lms = pow(max(mat3x3f(0.4122214708, 0.2119034982, 0.0883024619, 0.5363325363, 0.6806995451, 0.2817188376, 0.0514459929, 0.1073969566, 0.6299787005) * c, vec3f(0.0)), vec3f(1.0 / 3.0)); var lab = mat3x3f(0.2104542553, 1.9779984951, 0.0259040371, 0.7936177850, -2.4285922050, 0.7827717662, -0.0040720468, 0.4505937099, -0.8086757660) * lms * share; lab = vec3f(lab.x, mix(lab.yz, vec2f(" + BROWN.join(", ") + "), warm)); let r = mat3x3f(1.0, 1.0, 1.0, 0.3963377774, -0.1055613458, -0.0894841775, 0.2158037573, -0.0638541728, -1.2914855480) * lab; return max(mat3x3f(4.0767416621, -1.2684380046, -0.0041960863, -3.3077115913, 2.6097574011, -0.7034186147, 0.2309699292, -0.3413193965, 1.7076147010) * (r * r * r), vec3f(0.0)); }");

export function inkBend(m) {
  const share = looked(4, 4);
  if (m.positionNode) m.positionNode = pushed(vec3(m.positionNode), normalLocal, share.y); else m.bendNode = pushed(m.bendNode ?? positionLocal, normalLocal, share.y);
  m.colorNode = shaded(vec3(m.colorNode.rgb ?? m.colorNode), share.z.mod(2), share.z.mul(0.5).floor().div(100));
  if (m.emissiveNode) m.emissiveNode = vec3(m.emissiveNode).mul(share.z.mod(2));
  m.normalNode = normalViewGeometry.normalize(); m.side = THREE.BackSide;
}
inkBend.isInk = true;
let flat = null;
export function flatInk() {
  if (flat) return flat;
  const m = new Painted();
  m.unlit = true; m.side = THREE.BackSide; m.colorNode = looked(0, 3); m.bendNode = pushed(positionLocal, normalLocal, looked(4, 4).y);
  return (flat = new Kind("ink", { material: m, shades: false, where: "outline" }));
}
export const inkOf = (outline) => {
  if (!outline) return null;
  const its = outline === true ? {} : outline;
  return { colour: its.color === undefined ? null : readColour(its.color).slice(0, 3).map((v) => Math.min(MOST, v)), words: [Math.min(63, Math.max(0, its.width ?? PLAIN)), Math.min(1.99, Math.max(0, its.lightness ?? LIGHTNESS)) + 2 * Math.round(100 * Math.min(1, Math.max(0, its.warm ?? 0)))] };
};
export function writeInk(look, ink) { ink.words.forEach((word, k) => look.put(INK_AT + k, word)); if (ink.colour) look.write(0, [...ink.colour, 1]); }
export function hullOf(shape) {
  const { positions, indices } = shape, normals = shape.normals ?? normalsOf(positions, indices), many = positions.length / 3, seats = new Map(), sums = [], of = new Uint32Array(many), out = new Float32Array(positions.length);
  for (let i = 0; i < many; i++) {
    const key = Math.round(positions[3 * i] * 2048) + "," + Math.round(positions[3 * i + 1] * 2048) + "," + Math.round(positions[3 * i + 2] * 2048), x = normals[3 * i], y = normals[3 * i + 1], z = normals[3 * i + 2];
    let seat = seats.get(key);
    if (seat === undefined) { seats.set(key, (seat = sums.length)); sums.push([]); }
    const ways = sums[seat];
    if (!ways.some((way) => way[0] * x + way[1] * y + way[2] * z > 0.98)) ways.push([x, y, z]);
    of[i] = seat;
  }
  for (const ways of sums) { let x = 0, y = 0, z = 0; for (const way of ways) { x += way[0]; y += way[1]; z += way[2]; } const long = Math.hypot(x, y, z); ways.whole = long > 1e-4 ? [x / long, y / long, z / long] : ways[0]; }
  for (let i = 0; i < many; i++) out.set(sums[of[i]].whole, 3 * i);
  return { ...shape, normals: out };
}
