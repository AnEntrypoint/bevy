import { desk } from "./desk.mjs";
import { Buffer, Texture, drawPass, screenProgram, makeGroup, bufferRow, viewRow, plain } from "./gpu.mjs";
import { shared, DEEP_FORMAT } from "./materials.mjs";
import { CASCADES, SPOT_SHADES, MOST_LAMPS, TILES, SLICES, CLUSTER_AT, ENV_MIPS, ENV_SIZE, SCENE_VECS, SCENE_AT as AT, COMMON, SCENE, LIGHTS } from "./words.mjs";
import { View, main, Matrix4, Vector3, Quaternion } from "./view.mjs";

export const sun = { to: [0.35, 0.82, 0.45], colour: [0, 0, 0], shadow: 1, soft: 1, far: 140 };
export const air = { sky: [0, 0, 0], ground: [0, 0, 0], ambient: [0, 0, 0], surround: 1, fog: [0, 0, 0], near: 0, far: 0, density: 0, share: 1, kind: 0 };
export const more = new Float32Array(104), heaven = more.subarray(64);
export const lamps = new Set();
export const scene = new Float32Array(SCENE_VECS * 4), last = new Float32Array(SCENE_VECS * 4);

const words = new Uint32Array((CLUSTER_AT + TILES[0] * TILES[1] + SLICES + 1) * 4), floats = new Float32Array(words.buffer);
const turned = new Vector3(), at = new Vector3(), side = new Vector3(), up = new Vector3(), spun = new Quaternion(), basis = new Matrix4();
export const cascades = [], spots = [];
let sized = 0, hadLamps = -1;

export function readyLight() {
  shared.scene = new Buffer(scene.byteLength, scene); shared.lamps = new Buffer(words.byteLength, words);
  for (let k = 0; k < CASCADES; k++) { const view = new View(); view.isFlat = true; view.near = 0; cascades.push(view); }
  for (let k = 0; k < SPOT_SHADES; k++) spots.push(new View());
  shared.surround = new Texture({ wide: ENV_SIZE, high: ENV_SIZE, layers: 2, mips: ENV_MIPS, format: "rgba16float" });
  shared.gen++;
}
export function sizeShades(size) { if (size === sized) return; sized = size; if (shared.shades === shared.blankShades) shared.shades = new Texture({ wide: size, high: size, layers: CASCADES + SPOT_SHADES, format: DEEP_FORMAT }); else shared.shades.make({ wide: size, high: size }); shared.gen++; }

function fitSun(view, k, near, far, place) {
  const its = cascades[k], tall = view.isFlat ? 1 / view.projection.elements[5] : 0, wide = view.isFlat ? 1 / view.projection.elements[0] : 0, ty = view.isFlat ? 0 : 1 / view.projection.elements[5], tx = view.isFlat ? 0 : 1 / view.projection.elements[0];
  const k2 = tx * tx + ty * ty;
  let mid = view.isFlat ? (near + far) / 2 : Math.min(far, ((near + far) / 2) * (1 + k2)), radius = view.isFlat ? Math.hypot(wide, tall, (far - near) / 2) : Math.sqrt((far - mid) ** 2 + k2 * far * far);
  radius = Math.ceil(radius * 16) / 16;
  turned.set(sun.to[0], sun.to[1], sun.to[2]).normalize();
  side.set(0, 1, 0); if (Math.abs(turned.y) > 0.99) side.set(0, 0, 1);
  side.cross(turned).normalize(); up.crossVectors(turned, side);
  at.set(view.eye[0] + view.ahead[0] * mid, view.eye[1] + view.ahead[1] * mid, view.eye[2] + view.ahead[2] * mid);
  const texel = (2 * radius) / sized, x = Math.round(at.dot(side) / texel) * texel, y = Math.round(at.dot(up) / texel) * texel, z = Math.round(at.dot(turned)), back = Math.max(200, radius * 2), deep = back + radius + 1;
  at.set(0, 0, 0).addScaledVector(side, x).addScaledVector(up, y).addScaledVector(turned, z + back);
  const now = its.last;
  if (now[0] === at.x && now[1] === at.y && now[2] === at.z && now[3] === radius && now[4] === sized && now[5] === turned.x && now[6] === turned.y && its.place === place) return texel;
  now[0] = at.x; now[1] = at.y; now[2] = at.z; now[3] = radius; now[4] = sized; now[5] = turned.x; now[6] = turned.y;
  its.version++; its.place = place; its.wide = its.high = sized;
  basis.makeBasis(side, up, turned).setPosition(at); its.world.copy(basis); its.view.copy(basis).invert();
  const p = its.projection.elements; p.fill(0); p[0] = p[5] = 1 / radius; p[10] = -1 / deep; p[15] = 1;
  its.settle(at); its.eye[0] = view.eye[0]; its.eye[1] = view.eye[1]; its.eye[2] = view.eye[2]; its.texel = texel;
  its.planes[16] = turned.x; its.planes[17] = turned.y; its.planes[18] = turned.z; its.planes[19] = deep - turned.dot(at);
  its.write();
  return texel;
}

const strength = (lamp, view) => { const dx = lamp.position[0] - view.eye[0], dy = lamp.position[1] - view.eye[1], dz = lamp.position[2] - view.eye[2]; return Math.max(...lamp.colour) / Math.max(1, dx * dx + dy * dy + dz * dz); };
const chosen = [];
function clusters(view, place) {
  chosen.length = 0;
  for (const lamp of lamps) if (!lamp.hidden && (lamp.place === null || lamp.place === place)) chosen.push(lamp);
  if (chosen.length > MOST_LAMPS) { for (const lamp of chosen) lamp.weight = strength(lamp, view); chosen.sort((a, b) => b.weight - a.weight); chosen.length = MOST_LAMPS; }
  const count = chosen.length;
  if (!count && !hadLamps) return 0;
  hadLamps = count;
  words.fill(0, CLUSTER_AT * 4);
  const v = view.view.elements, p = view.projection.elements, [across, down] = TILES, scale = SLICES / Math.log2(1 + view.far), whole = (CLUSTER_AT + across * down + SLICES) * 4;
  let shades = 0;
  chosen.forEach((lamp, i) => {
    const n = i * 16, [x, y, z] = lamp.position, bit = 1 << (i & 31), word = i >> 5, r = lamp.range > 0 ? lamp.range : Infinity;
    let shade = 0;
    if (lamp.shades && lamp.kind === 1 && shades < SPOT_SHADES && sized) { shade = ++shades; const its = spots[shade - 1]; spun.setFromUnitVectors(FORWARD, turned.fromArray(lamp.direction)); aim(its, lamp, r, place); }
    floats[n] = x; floats[n + 1] = y; floats[n + 2] = z; floats[n + 3] = lamp.range; floats[n + 4] = lamp.colour[0]; floats[n + 5] = lamp.colour[1]; floats[n + 6] = lamp.colour[2]; floats[n + 7] = lamp.specular ?? 1;
    floats[n + 8] = lamp.direction[0]; floats[n + 9] = lamp.direction[1]; floats[n + 10] = lamp.direction[2]; floats[n + 11] = 0; floats[n + 12] = lamp.a ?? 0; floats[n + 13] = lamp.b ?? 0; floats[n + 14] = lamp.decay ?? 2; words[n + 15] = lamp.kind | (shade << 4);
    words[whole + word] |= bit;
    const vx = v[0] * x + v[4] * y + v[8] * z + v[12], vy = v[1] * x + v[5] * y + v[9] * z + v[13], d = -(v[2] * x + v[6] * y + v[10] * z + v[14]);
    if (d + r < 0 && lamp.kind !== 3) return;
    let x0 = 0, x1 = across - 1, y0 = 0, y1 = down - 1, z0 = 0, z1 = SLICES - 1;
    if (lamp.kind !== 3 && Number.isFinite(r)) {
      z0 = Math.min(SLICES - 1, Math.floor(Math.log2(1 + Math.max(0, d - r)) * scale)); z1 = Math.min(SLICES - 1, Math.floor(Math.log2(1 + d + r) * scale));
      const near = view.isFlat ? 1 : d - r, wide = view.isFlat ? 1 : d + r;
      if (near > view.near) {
        const lo = Math.min((vx - r) / near, (vx - r) / wide) * p[0], hi = Math.max((vx + r) / near, (vx + r) / wide) * p[0], low = Math.min((vy - r) / near, (vy - r) / wide) * p[5], top = Math.max((vy + r) / near, (vy + r) / wide) * p[5];
        if (hi < -1 || lo > 1 || top < -1 || low > 1) return;
        x0 = Math.max(0, Math.floor((lo * 0.5 + 0.5) * across)); x1 = Math.min(across - 1, Math.floor((hi * 0.5 + 0.5) * across)); y0 = Math.max(0, Math.floor((0.5 - top * 0.5) * down)); y1 = Math.min(down - 1, Math.floor((0.5 - low * 0.5) * down));
      }
    }
    for (let ty = y0; ty <= y1; ty++) for (let tx = x0; tx <= x1; tx++) words[(CLUSTER_AT + ty * across + tx) * 4 + word] |= bit;
    for (let k = z0; k <= z1; k++) words[(CLUSTER_AT + across * down + k) * 4 + word] |= bit;
  });
  spotCount = shades;
  shared.lamps.write(0, words);
  return count;
}
const FORWARD = new Vector3(0, 0, -1);
export let spotCount = 0;
function aim(its, lamp, range, place) {
  at.fromArray(lamp.position);
  const angle = Math.acos(Math.max(-1, Math.min(1, lamp.a ?? 0.7))), far = Number.isFinite(range) ? range : 60, near = Math.max(0.05, far / 400), f = 1 / Math.tan(Math.min(1.5, angle + 0.02));
  its.world.compose(at, spun, side.set(1, 1, 1)); its.view.copy(its.world).invert();
  const p = its.projection.elements; p.fill(0); p[0] = p[5] = f; p[10] = far / (near - far); p[14] = (far * near) / (near - far); p[11] = -1;
  its.settle(at); its.place = place; its.wide = its.high = sized; its.far = far; its.planes[16] = -its.ahead[0]; its.planes[17] = -its.ahead[1]; its.planes[18] = -its.ahead[2]; its.planes[19] = its.ahead[0] * at.x + its.ahead[1] * at.y + its.ahead[2] * at.z + far;
  its.write();
}

export function light(view, place, count = CASCADES) {
  const isLit = sun.colour[0] + sun.colour[1] + sun.colour[2] > 0, isShaded = isLit && sun.shadow > 0 && sized > 0 && sun.to[1] > -0.05, d = Math.hypot(...sun.to) || 1;
  scene[AT.sun_to] = sun.to[0] / d; scene[AT.sun_to + 1] = sun.to[1] / d; scene[AT.sun_to + 2] = sun.to[2] / d; scene[AT.sun_to + 3] = sun.soft;
  scene.set(sun.colour, AT.sun); scene[AT.sun + 3] = isShaded ? sun.shadow : 0;
  scene.set(air.sky, AT.sky); scene[AT.sky + 3] = air.surround; scene.set(air.ground, AT.ground); scene.set(air.ambient, AT.ambient);
  scene.set(air.fog, AT.fog); scene[AT.fog + 3] = air.share; scene[AT.fogs] = air.near; scene[AT.fogs + 1] = air.far; scene[AT.fogs + 2] = air.density; scene[AT.fogs + 3] = air.kind;
  let many = 0;
  if (isShaded) {
    const far = Math.min(view.far, sun.far), near = Math.max(0.1, view.near);
    let from = view.isFlat ? view.near : near;
    for (let k = 0; k < count; k++) { const s = (k + 1) / count, to = view.isFlat ? view.near + (far - view.near) * s : 0.75 * near * (far / near) ** s + 0.25 * (near + (far - near) * s); scene[AT.texels + k] = fitSun(view, k, from, to, place); scene[AT.splits + k] = to; scene.set(cascades[k].clip.elements, AT.shade + 16 * k); from = to; }
    many = count;
  }
  scene[AT.counts] = clusters(view, place); scene[AT.counts + 1] = many; scene[AT.counts + 2] = CASCADES;
  for (let k = 0; k < spotCount; k++) scene.set(spots[k].clip.elements, AT.spots + 16 * k);
  scene[AT.slices] = SLICES / Math.log2(1 + view.far);
  scene.set(more, AT.more);
  let isNews = false;
  for (let k = 0; k < scene.length; k++) if (scene[k] !== last[k]) { last[k] = scene[k]; isNews = true; }
  if (isNews) shared.scene.write(0, scene);
  return many;
}

const ROUND = COMMON + SCENE + LIGHTS;
const SPREAD = `fn hammer(i: u32, n: u32) -> vec2f { return vec2f(f32(i) / f32(n), f32(reverseBits(i)) * 2.3283064365386963e-10); }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = pass_.a.x; let n = unocta(clamp((p.xy - 0.5) / (size - 1.0), vec2f(0.0), vec2f(1.0))); let a = pass_.a.y * pass_.a.y;
  let x = normalize(cross(select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(n.y) > 0.9), n)); let y = cross(n, x); var sum = vec4f(0.0);
  for (var i = 0u; i < 48u; i++) { let u = hammer(i, 48u); let turn = 6.2831853 * u.x; let c = sqrt((1.0 - u.y) / (1.0 + (a * a - 1.0) * u.y)); let s = sqrt(1.0 - c * c); let h = x * cos(turn) * s + y * sin(turn) * s + n * c; let l = reflect(-n, h); let nl = dot(n, l); if (nl > 0.0) { let from_ = textureDimensions(source_).x; let e = 1.0 / f32(from_); sum += vec4f(min(textureSampleLevel(source_, smooth_clamp, octa(l) * (1.0 - e) + e * 0.5, 0.0).rgb, vec3f(64.0)) * nl, nl); } }
  return vec4f(sum.rgb / max(sum.a, 1e-4), 1.0);
}`;
const GATHER = `@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let n = unocta(clamp((p.xy - 0.5) / 31.0, vec2f(0.0), vec2f(1.0))); var sum = vec4f(0.0); let size = textureDimensions(source_).x;
  for (var j = 0u; j < size; j++) { for (var i = 0u; i < size; i++) { let l = unocta(vec2f(f32(i), f32(j)) / f32(size - 1u)); let e = abs(l.x) + abs(l.y) + abs(l.z); let weight = max(dot(n, l), 0.0) * e * e * e; sum += vec4f(textureLoad(source_, vec2u(i, j), 0).rgb * weight, weight); } }
  return vec4f(sum.rgb / max(sum.a, 1e-4), 1.0);
}`;
let spread = null, gather = null, groups = null;
export let roundStep = 0;
export const needRound = () => { roundStep = 1; };
export function gatherRound(slotOf) {
  const state = "bind 1 0 2 texture f32 2d\ntarget rgba16float 15", from = "@group(1) @binding(0) var source_: texture_2d<f32>;\n";
  const own = ROUND.replace(/@group\(1\)[^\n]*\n/g, "").split("struct Thing")[0] + /fn octa[^\n]*\nfn unocta[^\n]*\n/.exec(LIGHTS)[0];
  spread ??= screenProgram(state, own + from + SPREAD, "the surroundings"); gather ??= screenProgram(state, own + from + GATHER, "the surroundings");
  if (!spread.ready || !gather.ready) return false;
  const { surround } = shared;
  groups ??= [...Array(ENV_MIPS - 1)].map((_, k) => makeGroup(spread, [viewRow(0, surround, "2d", k, 1, 0, 1)]));
  groups.last ??= makeGroup(gather, [viewRow(0, surround, "2d", 2, 1, 0, 1)]);
  for (let mip = 1; mip < ENV_MIPS; mip++) drawPass({ own: slotOf([ENV_SIZE >> mip, mip / (ENV_MIPS - 1)]), colours: [{ id: surround.id, layer: 0, mip }], items: [plain(spread, groups[mip - 1])] });
  drawPass({ colours: [{ id: surround.id, layer: 1, mip: 2 }], items: [plain(gather, groups.last)] });
  roundStep = 0;
  return true;
}
export { main, bufferRow, CASCADES };
