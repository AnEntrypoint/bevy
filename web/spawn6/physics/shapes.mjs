import { turned, eulerToQuat } from "../world/turn.mjs";
import { sizeOf } from "../world/size.mjs";
import * as noise from "../builtin/noise.mjs";
import { boxOf, ballOf, capsuleOf, shapeOf, hullOf, meshOf, fieldShape } from "./engine.mjs";

const AROUND = 16, THIN = 0.02, SAME = 1e-4;
const NO_TURN = [0, 0, 0, 1];
const three = (v, other = 0) => (Array.isArray(v) || ArrayBuffer.isView(v) ? [v[0] ?? other, v[1] ?? other, v[2] ?? other] : [v?.x ?? other, v?.y ?? other, v?.z ?? other]);
export const HOLLOW = new Set(["torus", "torusKnot", "tube", "lathe", "extrude", "hollowCylinder", "arch", "archway", "squareArch", "wall", "custom"]);
const FLAT = new Set(["plane", "circle", "ring"]), DRAWN_ONLY = new Set(["line", "points"]);
const COLLIDERS = new Set(["auto", "box", "sphere", "capsule", "cylinder", "mesh", "hull", "none"]);

export function bodySpec(row) {
  const { data } = row, p = data.physics;
  if (p === undefined || p === null || p === false) return data.spline !== undefined && data.spline !== null && data.spline.kind !== "data-only" ? { body: "static", collider: "mesh", own: true } : null;
  if (typeof p === "string") return p === "none" ? null : { body: p };
  if (p === true) return { body: "static" };
  const body = p.body ?? (p.trigger ? "static" : "none");
  return body === "none" && !p.trigger ? null : { ...p, body: body === "none" ? "static" : body };
}

export function turnOf(r) {
  if (r === undefined || r === null) return NO_TURN;
  if (Array.isArray(r)) return r.length === 4 ? r : eulerToQuat(r[1] ?? 0, r[0] ?? 0, r[2] ?? 0, [0, 0, 0, 1]);
  if (typeof r === "number") return eulerToQuat(r, 0, 0, [0, 0, 0, 1]);
  if (r.w !== undefined) return [r.x ?? 0, r.y ?? 0, r.z ?? 0, r.w];
  return eulerToQuat(r.yaw ?? 0, r.pitch ?? 0, r.roll ?? 0, [0, 0, 0, 1]);
}

function ringed(out, radius, y) {
  for (let i = 0; i < AROUND; i++) { const a = (i * 2 * Math.PI) / AROUND; out.push(Math.cos(a) * radius, y, Math.sin(a) * radius); }
}

function pointsOf(piece) {
  const out = [];
  if (piece.kind === "box") { const [x, y, z] = piece.half; for (const i of [-1, 1]) for (const j of [-1, 1]) for (const k of [-1, 1]) out.push(i * x, j * y, k * z); }
  else if (piece.kind === "sphere" || piece.kind === "capsule") {
    const half = piece.half ?? 0;
    for (let i = 0; i <= 8; i++) { const a = (i / 8 - 0.5) * Math.PI, r = Math.cos(a) * piece.radius, y = Math.sin(a) * piece.radius; if (i === 0 || i === 8) out.push(0, y + Math.sign(y) * half, 0); else { ringed(out, r, y + Math.sign(y) * half); if (i === 4 && half > 0) ringed(out, r, -half); } }
  } else { for (const [r, y] of [[piece.top, piece.half], [piece.bottom, -piece.half]]) if (r > 0) ringed(out, r, y); else out.push(0, y, 0); }
  return out;
}

const near = (a, b) => Math.abs(a - b) <= SAME * Math.max(Math.abs(a), Math.abs(b));

function lay(out, piece, at, turn, scale) {
  const sx = Math.abs(scale[0]), sy = Math.abs(scale[1]), sz = Math.abs(scale[2]);
  const place = [at[0] * scale[0], at[1] * scale[1], at[2] * scale[2]], even = near(sx, sy) && near(sy, sz), straight = Math.abs(turn[3]) > 1 - 1e-9;
  let shape = 0;
  if (even || straight) {
    if (piece.kind === "box") { const s = straight ? [sx, sy, sz] : [sx, sx, sx]; shape = boxOf(piece.half[0] * s[0], piece.half[1] * s[1], piece.half[2] * s[2]); }
    else if (near(sx, sz)) {
      if (piece.kind === "sphere" && even) shape = ballOf(piece.radius * sx);
      else if (piece.kind === "capsule" && even) shape = capsuleOf(piece.half * sx, piece.radius * sx);
      else if (piece.kind === "round" && near(piece.top, piece.bottom)) shape = shapeOf(`3,${piece.half * sy},${piece.top * sx}`, (e) => e.yard_shape(3, piece.half * sy, piece.top * sx, 0));
      else if (piece.kind === "round" && piece.top === 0) shape = shapeOf(`4,${piece.half * sy},${piece.bottom * sx}`, (e) => e.yard_shape(4, piece.half * sy, piece.bottom * sx, 0));
    }
    if (shape > 0) { out.push({ shape, at: place, turn }); return; }
  }
  const points = pointsOf(piece), spot = [0, 0, 0];
  for (let i = 0; i < points.length; i += 3) { turned(turn, 0, points[i], points[i + 1], points[i + 2], spot); for (let k = 0; k < 3; k++) points[i + k] = spot[k] * scale[k]; }
  shape = hullOf(`${JSON.stringify(piece)},${turn},${scale}`, points);
  if (shape > 0) out.push({ shape, at: place, turn: NO_TURN });
}

const box = (w, h, d) => ({ kind: "box", half: [w / 2, h / 2, d / 2] });
const round = (top, bottom, height) => ({ kind: "round", top, bottom, half: height / 2 });

function known(p) {
  const n = (name, other) => (p[name] === undefined || p[name] === null ? other : +p[name]), whole = p.thetaLength === undefined && p.phiLength === undefined;
  switch (p.kind) {
    case "cube": { const s = n("size", 1); return [box(s, s, s), s / 2]; }
    case "box": { const s = p.size === undefined ? null : three(p.size, 1), h = n("height", s?.[1] ?? 1); return [box(n("width", s?.[0] ?? 1), h, n("depth", s?.[2] ?? 1)), h / 2]; }
    case "wall": return p.holes?.length > 0 || (p.facing ?? "z") !== "z" ? null : [box(n("width", 4), n("height", 3), n("depth", 0.2)), n("height", 3) / 2];
    case "sphere": { const r = n("radius", 1); return whole ? [{ kind: "sphere", radius: r }, r] : null; }
    case "capsule": { const r = n("radius", 1), half = n("halfHeight", p.height !== undefined ? Math.max(0, p.height / 2 - r) : 0.5); return [{ kind: "capsule", half, radius: r }, half + r]; }
    case "cylinder": case "frustum": { const r = n("radius", 1), h = n("height", 1); return whole ? [round(n("radiusTop", p.kind === "frustum" ? 0.5 : r), n("radiusBottom", r), h), h / 2] : null; }
    case "cone": { const h = n("height", 1); return whole ? [round(0, n("radius", 1), h), h / 2] : null; }
    default: return null;
  }
}

export const isDrawnShape = ({ model, spline, geometry, primitive }) => Boolean(model || spline || geometry || (primitive && known(primitive) === null));

function boundsOf(points) {
  const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < points.length; i++) { const k = i % 3, v = points[i]; if (v < min[k]) min[k] = v; if (v > max[k]) max[k] = v; }
  return { min, max };
}

function fitted(kind, b) {
  const size = [0, 1, 2].map((k) => Math.max(b.max[k] - b.min[k], THIN)), mid = [0, 1, 2].map((k) => (b.max[k] + b.min[k]) / 2), wide = Math.max(size[0], size[2]);
  if (kind === "sphere") return [{ kind: "sphere", radius: Math.max(...size) / 2 }, mid];
  if (kind === "cylinder") return [round(wide / 2, wide / 2, size[1]), mid];
  if (kind === "capsule") { const r = Math.min(wide / 2, size[1] / 2); return [{ kind: "capsule", radius: r, half: size[1] / 2 - r }, mid]; }
  return [box(...size), mid];
}

const pivotShift = (pivot, b) => {
  if (pivot === undefined || pivot === null || pivot === "feet") return null;
  if (pivot === "center") return [0, 1, 2].map((k) => -(b.min[k] + b.max[k]) / 2);
  if (pivot === "top") return [0, -b.max[1], 0];
  if (Array.isArray(pivot)) return [0, 1, 2].map((k) => -(b.min[k] + (b.max[k] - b.min[k]) * pivot[k]));
  if (typeof pivot === "object") return [-(pivot.x ?? 0), -(pivot.y ?? 0), -(pivot.z ?? 0)];
  throw new Error(`no pivot ${JSON.stringify(pivot)}`);
};

function seeded(seed) {
  let a = (typeof seed === "number" ? seed : [...String(seed)].reduce((n, c) => (Math.imul(n, 31) + c.charCodeAt(0)) | 0, 7)) >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), a | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}

function meshPiece(out, key, positions, indices, scale, hull) {
  const points = new Float64Array(positions.length);
  for (let i = 0; i < points.length; i++) points[i] = positions[i] * scale[i % 3];
  const corners = indices ?? Uint32Array.from({ length: positions.length / 3 }, (_, i) => i), shape = hull ? hullOf(`${key},${scale}`, points) : meshOf(`${key},${scale}`, points, corners);
  if (shape > 0) out.push({ shape, at: [0, 0, 0], turn: NO_TURN });
  return shape > 0;
}

export function scriptedPieces(answer, scale, where, out = []) {
  for (const one of Array.isArray(answer) ? answer : [answer]) {
    if (one === null || one === undefined) continue;
    const at = three(one.center ?? one.position ?? [0, 0, 0]), turn = turnOf(one.rotation);
    if (one.kind === "heightfield") {
      const rows = one.heights ?? one.rows, count = rows.length, wide = rows[0].length, heights = new Float64Array(count * wide), w = (one.width ?? (wide - 1) * (one.cellSize ?? one.spacing ?? 1)) * Math.abs(scale[0]), d = (one.depth ?? (count - 1) * (one.cellSize ?? one.spacing ?? 1)) * Math.abs(scale[2]);
      for (let j = 0; j < wide; j++) for (let i = 0; i < count; i++) { const h = rows[i][j]; heights[i + j * count] = h === null || h === undefined ? NaN : h * scale[1]; }
      const shape = fieldShape(heights, count, wide, w, d);
      if (shape > 0) out.push({ shape, at: at.map((v, k) => v * scale[k]), turn, own: true });
    } else if (one.kind === "mesh" || one.kind === "hull" || one.positions !== undefined || one.vertices !== undefined) {
      const flat = (one.positions ?? one.vertices ?? one.points ?? []).flat(), points = new Float64Array(flat.length), spot = [0, 0, 0];
      for (let i = 0; i < flat.length; i += 3) { turned(turn, 0, flat[i], flat[i + 1], flat[i + 2], spot); for (let k = 0; k < 3; k++) points[i + k] = spot[k] + at[k]; }
      const corners = (one.indices ?? one.faces)?.flat();
      meshPiece(out, `${where}${points},${corners ?? ""}`, points, corners ? Uint32Array.from(corners) : null, scale, one.kind === "hull");
    } else {
      const piece = known(one);
      if (piece === null) throw new Error(`${where}: a collider of kind ${JSON.stringify(one.kind)} is not known`);
      lay(out, piece[0], at, turn, scale);
    }
  }
  return out;
}

export function piecesOf(kit, row, spec, scale) {
  const out = [], { data } = row, asked = typeof spec.collider === "object" && spec.collider !== null ? spec.collider.kind ?? "auto" : spec.collider ?? (spec.body === "character" ? "capsule-default" : "auto");
  if (asked === "none") return { pieces: out, pending: false };
  if (asked !== "capsule-default" && !COLLIDERS.has(asked)) throw new Error(`no collider ${JSON.stringify(asked)}`);
  const walks = spec.body === "character";
  if (walks && (asked === "capsule-default" || spec.capsule !== undefined)) {
    const radius = spec.capsule?.radius ?? 0.35, half = Math.max(0, (spec.capsule?.height ?? 1.9) / 2 - radius);
    lay(out, { kind: "capsule", radius, half }, [0, half + radius, 0], NO_TURN, scale);
    return { pieces: out, pending: false };
  }
  const outline = data.collider2d?.outline;
  if (outline !== undefined) {
    const points = outline.flatMap(([x, y]) => [x * scale[0], y * scale[1], -0.5, x * scale[0], y * scale[1], 0.5]), shape = hullOf(`2d${points}`, points);
    if (shape > 0) out.push({ shape, at: [0, 0, 0], turn: NO_TURN });
    return { pieces: out, pending: false };
  }
  const { draw, world } = kit, p = data.primitive;
  if (p?.kind === "scripted" && asked === "auto") {
    const module = world.moduleOf(p.script);
    if (typeof module?.collider === "function") {
      const seed = p.seed ?? 0, name = "collider", ctx = kit.contextOf?.(module, name, { params: p.params, seed }) ?? { params: p.params ?? {}, seed, random: seeded(seed), noise, forward: p.forward ?? "-z" };
      return { pieces: scriptedPieces(module.collider(ctx), scale, p.script), pending: false };
    }
  }
  if (p !== undefined && p !== null && DRAWN_ONLY.has(p.kind)) return { pieces: out, pending: false };
  const simple = p ? known(p) : null;
  let bounds = null;
  if (simple !== null) {
    const [piece, high] = simple, half = piece.kind === "box" ? piece.half : [0, 1, 2].map((k) => (k === 1 ? high : piece.radius ?? Math.max(piece.top, piece.bottom)));
    bounds = { min: [-half[0], 0, -half[2]], max: [half[0], 2 * high, half[2]] };
    const shift = pivotShift(data.pivot, bounds) ?? [0, 0, 0];
    if (asked === "auto" || asked === "mesh" || asked === "hull" || asked === piece.kind) { lay(out, piece, [shift[0], high + shift[1], shift[2]], NO_TURN, scale); return { pieces: out, pending: false }; }
    bounds = { min: bounds.min.map((v, k) => v + shift[k]), max: bounds.max.map((v, k) => v + shift[k]) };
  }
  const sprite = data.sprite;
  if (bounds === null && sprite) {
    const [w, h] = Array.isArray(sprite.size) ? sprite.size : typeof sprite.size === "number" ? [sprite.size, sprite.size] : [sprite.size?.x ?? 1, sprite.size?.y ?? 1], [ax, ay] = sprite.anchor ?? [0.5, 0];
    const deep = world.modeOf?.(row.place) === "2d-side" ? 1 : THIN;
    bounds = { min: [-w * ax, -h * ay, -deep / 2], max: [w * (1 - ax), h * (1 - ay), deep / 2] };
  }
  const whole = asked === "mesh" || asked === "hull" || asked === "auto";
  if (bounds === null && whole && !FLAT.has(p?.kind)) {
    const drawn = draw?.triangles?.(row) ?? null;
    if (drawn?.isEmpty) return { pieces: out, pending: false };
    if (drawn !== null && drawn.positions.length >= 9) {
      const concave = (asked === "mesh" || (asked === "auto" && (HOLLOW.has(p?.kind) || data.spline))) && spec.body !== "dynamic" && !walks;
      const key = `${drawn.key ?? (data.model ? JSON.stringify(data.model) : p ? JSON.stringify(p) : `${row.id}/${row.serial}`)}/${JSON.stringify(data.layout?.box ?? 0)}/${drawn.version ?? 0}`;
      if (meshPiece(out, key, drawn.positions, drawn.indices, scale, !concave)) return { pieces: out, pending: false };
      bounds = boundsOf(drawn.positions);
    }
  }
  const pending = bounds === null && (data.model !== undefined || p !== undefined || data.spline !== undefined || data.geometry !== undefined);
  if (bounds === null) bounds = sizeOf(world, row);
  if (bounds === null) return { pieces: out, pending };
  const [piece, mid] = fitted(whole ? "box" : asked, bounds);
  lay(out, piece, mid, NO_TURN, scale);
  return { pieces: out, pending: pending && whole };
}
