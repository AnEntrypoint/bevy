import * as THREE from "./three.mjs";
import { tell } from "./desk.mjs";
import { looked } from "./materials.mjs";
import { engineScripts } from "./pictures.mjs";
import { TSL } from "./nodes.mjs";
import { readLink } from "../world/travel.mjs";

const { vec2, vec3, vec4, float, uniformArray, positionLocal, screenUV, texture, wgslFn, code, mix } = TSL;
export const SEAT = 20, SEATS = 64, ROOM = 8, HITS = 4, WAKING = 0, OPEN = 1, CLOSED = 2;
export const cells = Array.from({ length: SEATS * ROOM }, () => new THREE.Vector4());
for (let k = 0; k < SEATS; k++) cells[k * ROOM].x = CLOSED;
const spare = Array.from({ length: SEATS - 1 }, (_, k) => SEATS - 1 - k), facts = uniformArray(cells, "vec4"), seat = looked(SEAT / 4, 1).toInt().mul(ROOM), cell = (k) => facts.element(seat.add(k));
export function takeSeat(where) { const at = spare.pop(); if (at === undefined) { tell(new Error("more than " + (SEATS - 1) + " scripted glasses at once: this one stays shut"), where); return 0; } return at; }
export function giveSeat(at) { if (!at) return; for (let k = 0; k < ROOM; k++) cells[at * ROOM + k].set(k ? 0 : CLOSED, 0, 0, 0); spare.push(at); }

export function doorSpec(spec, row) {
  const view = spec?.view;
  if (view === null || !row) return spec ?? {};
  if (view?.link !== undefined || view?.camera !== undefined) return spec;
  const { state, physics } = row.data, link = physics?.trigger === true ? state?.link : undefined;
  if (typeof link !== "string" || !readLink(link)) return spec ?? {};
  return { ...spec, view: { ...view, link } };
}
export function filledArch({ width = 2, height = width / 2, depth = 0.4, segments = 32 }) {
  const half = width / 2, rise = Math.min(half, height), spring = height - rise, shape = spring > 0 ? [[-half, 0], [half, 0]] : [];
  for (let k = 0; k <= segments; k++) { const a = (k / segments) * Math.PI; shape.push([Math.cos(a) * half, spring + Math.sin(a) * rise]); }
  return { kind: "extrude", shape, depth };
}
const EASE = 0.6, FIRST_HIT = 0.35;
export function writeSeat(its, dt) {
  const { seat: at, face, side, mode } = its;
  if (!at) return;
  const cell = (k) => cells[at * ROOM + k], head = cell(0), isShut = its.isShut, isOpen = !isShut && its.texture !== null, by = dt / EASE;
  head.set(isShut ? CLOSED : isOpen ? OPEN : WAKING, Math.min(1, Math.max(0, head.y + (isOpen ? by : -by))), mode === "door" ? 0 : mode === "mirror" ? 1 : 2, isOpen ? 1 : 0);
  if (!face) return;
  const { thin, low, top, spans, shape, axes } = face, u = thin === 0 ? 2 : 0, v = thin === 1 ? 2 : 1, flip = thin === 0 ? side < 0 : side > 0, turned = thin === 1;
  cell(1).set(spans[u], spans[v], 0, thin); cell(2).set(axes[0], axes[1], axes[2], shape);
  const du = Math.max(1e-6, top[u] - low[u]), dv = Math.max(1e-6, top[v] - low[v]);
  const wasFlipped = cell(3).z;
  cell(3).set(flip ? top[u] : low[u], turned ? top[v] : low[v], (flip ? -1 : 1) / du, (turned ? -1 : 1) / dv);
  const isTurned = wasFlipped * cell(3).z < 0;
  for (let k = 0; k < HITS; k++) { const hit = cell(4 + k); if (isTurned) hit.x = 1 - hit.x; if (hit.w > 0) { hit.z += dt; if (hit.z > 4) hit.w = 0; } }
}
export function strikeSeat(at, u = 0.5, v = FIRST_HIT, strength = 1) {
  if (!at) return;
  let old = cells[at * ROOM + 4];
  for (let k = 0; k < HITS; k++) { const hit = cells[at * ROOM + 4 + k]; if (hit.w <= 0) { old = hit; break; } if (hit.z > old.z) old = hit; }
  old.set(u, v, 0, strength);
}
const within = (value) => Math.min(1, Math.max(0, value));
export function strikeAt(at, point, strength = 1) { const fit = cells[at * ROOM + 3], { w: thin } = cells[at * ROOM + 1]; strikeSeat(at, within(((thin === 0 ? point.z : point.x) - fit.x) * fit.z), within(((thin === 1 ? point.z : point.y) - fit.y) * fit.w), strength); }
const seen = { id: null };
export function crossingsSince(world, fn) {
  const { crossings } = world;
  if (!crossings?.length) return;
  const last = crossings[crossings.length - 1].id;
  if (seen.id === last) return;
  let k = crossings.length - 1;
  while (k >= 0 && crossings[k].id !== seen.id) k--;
  if (seen.id !== null || k >= 0) for (k++; k < crossings.length; k++) fn(crossings[k]);
  else fn(crossings[crossings.length - 1]);
  seen.id = last;
}

const NOTHING = new THREE.Texture();
Object.assign(NOTHING, { colorSpace: THREE.NoColorSpace, wrapS: THREE.ClampToEdgeWrapping, wrapT: THREE.ClampToEdgeWrapping, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter });
const pane = texture(NOTHING, screenUV);
pane.slot = "view";
const seenAt = wgslFn("fn pane_at(from_: texture_2d<f32>, at: vec2<f32>) -> vec4<f32> { return textureSampleLevel(from_, smooth_clamp, at, 0.0); }");
export const picturedAt = (at) => seenAt(pane, at);
const uvOf = wgslFn("fn portal_uv(p: vec3<f32>, fit: vec4<f32>, thin: f32) -> vec2<f32> { let at = vec2f(select(p.x, p.z, thin < 0.5), select(p.y, p.z, thin > 0.5 && thin < 1.5)); return clamp((at - fit.xy) * fit.zw, vec2f(0.0), vec2f(1.0)); }");
const paneUv = wgslFn("fn pane_uv(at: vec2<f32>, face: vec2<f32>, mode: f32, offset: vec2<f32>) -> vec2<f32> { if (mode > 1.5) { return vec2f(face.x, 1.0 - face.y) + offset; } if (mode > 0.5) { return vec2f(1.0 - at.x - offset.x, at.y + offset.y); } return at + offset; }");
const edgeOf = wgslFn(`fn portal_edge(at: vec2<f32>, size: vec2<f32>, shape: f32) -> vec3<f32> {
  let p = at * size; let r = max(size * 0.5, vec2f(1e-4)); let q = p - r;
  if (shape > 1.5) { let k = q / r; let l = max(length(k), 1e-5); return vec3f((1.0 - l) * min(r.x, r.y), k / l); }
  var best = vec3f(p.x, -1.0, 0.0); if (size.x - p.x < best.x) { best = vec3f(size.x - p.x, 1.0, 0.0); } if (p.y < best.x) { best = vec3f(p.y, 0.0, -1.0); }
  if (shape > 0.5) { let rise = min(r.x, size.y); let spring = size.y - rise; if (p.y > spring) { let k = vec2f(q.x / r.x, (p.y - spring) / rise); let l = max(length(k), 1e-5); let d = (1.0 - l) * min(r.x, rise); if (d < best.x) { best = vec3f(d, k / l); } } return best; }
  if (size.y - p.y < best.x) { best = vec3f(size.y - p.y, 0.0, 1.0); } return best;
}`);
const ripplesOf = wgslFn(`fn portal_ripples(at: vec2<f32>, size: vec2<f32>, a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32>) -> f32 {
  var hits = array<vec4f, 4>(a, b, c, d); var sum = 0.0;
  for (var i = 0; i < 4; i++) { let hit = hits[i]; if (hit.w <= 0.0) { continue; } let r = distance(at * size, hit.xy * size); let front = hit.z * 2.4; sum += hit.w * exp(-hit.z * 1.6 - r * 0.8) * sin((r - front) * 9.0) * (1.0 - smoothstep(0.0, 0.35, r - front)); }
  return sum;
}`);

const kept = {};
export function portalNode() {
  if (kept.portal) return kept.portal;
  const state = cell(0), frame = cell(1), at = uvOf(positionLocal, cell(3), frame.w), hits = [0, 1, 2, 3].map((k) => cell(4 + k)), border = edgeOf(at, frame.xy, frame.z);
  return (kept.portal = { state: state.x, open: state.y, uv: at, eye: cell(2).xyz, frame: frame.xy, ripples: ripplesOf(at, frame.xy, ...hits), impulses: { length: HITS, element: (i) => facts.element(seat.add(TSL.int(i).add(4))) }, edge: border.x, edgeDir: border.yz });
}
const looksAt = (offset) => picturedAt(paneUv(screenUV, portalNode().uv, cell(0).z, vec2(offset)));
export const viewNode = Object.assign((offset = vec2(0, 0)) => vec4(mix(looked(0, 4).rgb, looksAt(offset).rgb, cell(0).w), 1), { depth: (offset = vec2(0, 0)) => looksAt(offset).a.mul(cell(0).w) });

const LIBRARY = code(`fn portal_hash(p: vec2f) -> vec2f { let q = vec2f(dot(p, vec2f(127.1, 311.7)), dot(p, vec2f(269.5, 183.3))); return fract(sin(q) * 43758.5453); }
fn portal_noise(p: vec2f) -> f32 { let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f); return mix(mix(portal_hash(i).x, portal_hash(i + vec2f(1.0, 0.0)).x, u.x), mix(portal_hash(i + vec2f(0.0, 1.0)).x, portal_hash(i + vec2f(1.0, 1.0)).x, u.x), u.y); }
fn portal_cloud(p: vec2f) -> f32 { return portal_noise(p) * 0.5 + portal_noise(p * 2.03 + 7.1) * 0.25 + portal_noise(p * 4.1 + 3.7) * 0.125 + portal_noise(p * 8.3 + 1.9) * 0.0625; }
fn portal_cells(p: vec2f) -> vec4f { let i = floor(p); var near = 9.0; var next = 9.0; var id = vec2f(0.0); for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { let c = i + vec2f(f32(x), f32(y)); let d = distance(p, c + portal_hash(c)); if (d < near) { next = near; near = d; id = c; } else if (d < next) { next = d; } } } return vec4f(near, next, id); }
fn portal_hex(p: vec2f) -> vec3f { let s = vec2f(1.0, 1.7320508); let a = (fract(p / s) - 0.5) * s; let b = (fract(p / s + 0.5) - 0.5) * s; let q = select(b, a, dot(a, a) < dot(b, b)); let k = abs(q); return vec3f(0.5 - max(k.x, dot(k, vec2f(0.5, 0.8660254))), p - q); }
fn portal_hue(t: f32) -> vec3f { return 0.5 + 0.5 * cos(6.2831853 * (t + vec3f(0.0, 0.33, 0.67))); }`, [], "wgsl");
const NONE = "return vec2f(0.0);", WAVY = "return (vec2f(portal_noise(p * 3.0 + t * 0.4), portal_noise(p * 3.0 - t * 0.35 + 9.0)) - 0.5) * 0.05;";
export const STYLES = {
  glass: ["let s = portal_cloud(p * 1.4 + vec2f(t * 0.05, 0.0)); return vec4f(vec3f(0.62, 0.84, 1.0) * (0.35 + 0.8 * s), 0.25 + 0.45 * rim);", WAVY.replace("0.05", "0.02")],
  water: ["let c = portal_cells(p * 2.6 + vec2f(portal_noise(p + t * 0.3), t * 0.25)); let web = pow(1.0 - clamp(c.y - c.x, 0.0, 1.0), 5.0); return vec4f(vec3f(0.05, 0.32, 0.45) + vec3f(0.5, 0.9, 1.0) * web, 0.35 + 0.5 * max(rim, web * 0.6));", WAVY],
  ember: ["let f = portal_cloud(vec2f(p.x * 2.6, p.y * 1.6 - t * 0.9)); let heat = clamp(rim * 1.5 + f * 1.3 - 0.95, 0.0, 1.0); let s = portal_hash(floor(vec2f(p.x * 22.0, p.y * 22.0 - t * 9.0))); let spark = step(0.992, s.x) * (0.4 + 0.6 * s.y); return vec4f(mix(vec3f(0.5, 0.04, 0.01), vec3f(3.4, 1.5, 0.35), heat) + vec3f(5.0, 2.2, 0.6) * spark, max(heat, spark));", WAVY],
  ink: ["let f = portal_cloud(p * 2.2 + vec2f(portal_cloud(p * 1.3 + t * 0.07), -t * 0.06) * 2.0); let k = smoothstep(0.42, 0.56, f * 0.55 + rim * 0.55); return vec4f(vec3f(0.012, 0.01, 0.03) + vec3f(0.12, 0.08, 0.3) * smoothstep(0.42, 0.5, f) * (1.0 - k), k);", WAVY],
  veil: ["let fold = 0.5 + 0.5 * sin(p.x * 14.0 + 2.5 * portal_noise(vec2f(p.x * 2.0, p.y * 0.8 - t * 0.2)) + t * 0.5); return vec4f(mix(vec3f(0.36, 0.28, 0.55), vec3f(0.95, 0.86, 1.1), fold), 0.3 + 0.45 * rim);", WAVY],
  "mirror-break": ["let c = portal_cells(p * 3.0); let crack = 1.0 - smoothstep(0.0, 0.06, c.y - c.x); let s = portal_hash(c.zw); return vec4f(mix(vec3f(0.55, 0.62, 0.7) * (0.5 + 0.6 * s.x), vec3f(1.6), crack), max(crack, 0.25 + 0.3 * s.y));", "return (portal_hash(portal_cells(p * 3.0).zw) - 0.5) * 0.16;"],
  pixel: ["let c = floor(p * 9.0); let s = portal_hash(c + floor(t * 3.0) * 0.17); return vec4f(portal_hue(s.x) * 1.1, step(s.y, rim * 1.1));", "let c = p * 9.0; return (floor(c) + 0.5 - c) / 9.0 * 0.25;"],
  "stained-glass": ["let c = portal_cells(p * 2.4); let lead = 1.0 - smoothstep(0.04, 0.09, c.y - c.x); let s = portal_hash(c.zw); return vec4f(mix(portal_hue(s.x) * (0.55 + 0.5 * s.y), vec3f(0.02), lead), max(lead, 0.72));", NONE],
  static: ["let c = floor(p * 70.0); let s = portal_hash(c + floor(t * 24.0) * 1.7); let line_ = 0.75 + 0.25 * sin(p.y * 180.0 + t * 12.0); return vec4f(vec3f(s.x) * line_, 0.35 + 0.6 * s.y);", "return vec2f((portal_hash(vec2f(floor(p.y * 30.0), floor(t * 14.0))).x - 0.5) * 0.12, 0.0);"],
  starfield: ["let g = p * 9.0; let c = floor(g); let s = portal_hash(c); let d = distance(fract(g), 0.2 + 0.6 * s); let star = (1.0 - smoothstep(0.02, 0.11, d)) * step(0.45, s.x) * (0.6 + 0.4 * sin(t * (1.0 + 3.0 * s.y) + s.x * 40.0)); return vec4f(vec3f(0.01, 0.012, 0.04) + vec3f(0.1, 0.05, 0.2) * portal_cloud(p * 1.5) + vec3f(2.0, 2.1, 2.6) * star, 0.92);", NONE],
  aurora: ["let c = portal_cloud(vec2f(p.x * 1.8 + 0.4 * sin(p.y + t * 0.3), t * 0.12)); let band = pow(0.5 + 0.5 * sin(p.x * 5.0 + c * 9.0 + t * 0.4), 3.0); return vec4f(mix(vec3f(0.1, 1.5, 0.7), vec3f(0.6, 0.25, 1.4), clamp(p.y / max(size.y, 0.1), 0.0, 1.0)) * (0.25 + band), 0.3 + 0.6 * band);", WAVY],
  honeycomb: ["let h = portal_hex(p * 5.0); let wall = 1.0 - smoothstep(0.03, 0.08, h.x); let s = portal_hash(floor(h.yz * 4.0 + 0.5)); let glow = 0.4 + 0.6 * sin(t * 1.4 + s.x * 6.28); return vec4f(mix(vec3f(0.9, 0.5, 0.06) * (0.35 + 0.4 * glow), vec3f(1.9, 1.15, 0.25), wall), max(wall, 0.45 + 0.25 * s.y));", "let h = portal_hex(p * 5.0); return (h.yz - p * 5.0) * 0.02;"],
  "oil-slick": ["let f = portal_cloud(p * 1.6 + vec2f(portal_cloud(p * 2.0 - t * 0.05), t * 0.04) * 1.6); return vec4f(portal_hue(f * 2.6 + rim * 0.5 + t * 0.03) * 0.85, 0.3 + 0.5 * rim);", WAVY],
  rift: ["let q = p - size * 0.5; let turn = atan2(q.y, q.x); let f = portal_noise(vec2f(turn * 3.0, t * 1.3)); let glow = pow(clamp(rim + 0.35 * f, 0.0, 1.0), 2.0); return vec4f(vec3f(0.7, 0.35, 2.2) * (0.5 + 2.0 * glow), glow);", "let q = p - size * 0.5; return vec2f(-q.y, q.x) * 0.06;"],
};
const REACH = 0.2;
function presetOf(name) {
  const id = "portal_" + name.replace(/\W/g, "_"), [style, bend] = STYLES[name];
  const styled = wgslFn("fn " + id + "(p: vec2<f32>, size: vec2<f32>, rim: f32, t: f32) -> vec4<f32> { " + style + " }", [LIBRARY]), bent = wgslFn("fn " + id + "_bend(p: vec2<f32>, size: vec2<f32>, t: f32) -> vec2<f32> { " + bend + " }", [LIBRARY]);
  return {
    material(ctx) {
      const { portal } = ctx, m = new THREE.MeshBasicNodeMaterial({ side: THREE.DoubleSide, fog: false }), { time } = TSL, p = portal.uv.mul(portal.frame), warp = float(ctx.param("warp", 0)).clamp(0, 1), reach = portal.frame.x.min(portal.frame.y).mul(REACH).max(0.02);
      const rim = portal.edge.div(reach).clamp(0, 1).oneMinus().toVar(), share = rim.mul(rim).mul(float(3).sub(rim.mul(2))).max(warp).toVar(), look = vec4(styled(p, portal.frame, rim, time)).toVar();
      const far = ctx.view(bent(p, portal.frame, time).mul(share).add(portal.edgeDir.mul(portal.ripples).mul(0.03))).rgb, tint = vec3(ctx.param("tint", "#ffffff"));
      const shut = look.rgb.mul(0.25).add(0.01), inside = mix(shut, far, portal.open);
      m.colorNode = mix(inside, look.rgb.mul(tint), look.a.mul(share)).add(look.rgb.mul(tint).mul(portal.ripples.abs()).mul(0.25));
      if (name === "rift") { const torn = wgslFn("fn portal_torn(p: vec2<f32>, size: vec2<f32>, edge: f32, t: f32) -> f32 { let q = p - size * 0.5; return step(0.04 + 0.28 * portal_noise(vec2f(atan2(q.y, q.x) * 4.0, t * 0.8)) * min(size.x, size.y) * 0.5, edge); }", [LIBRARY]); m.opacityNode = torn(p, portal.frame, portal.edge, time); m.alphaTest = 0.5; }
      return m;
    },
  };
}
for (const name in STYLES) engineScripts.set("engine/portal-" + name, () => presetOf(name));
