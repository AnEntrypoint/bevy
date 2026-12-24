import * as THREE from "./three.mjs";
import { normalsOf, boxOf } from "./meshes.mjs";
import { readColour } from "./colour.mjs";
import { Line } from "../world/curve.mjs";
import { eulerToQuat, turned as spun } from "../world/turn.mjs";
import { simplex3 } from "../builtin/noise.mjs";

const { PI, sin, cos, hypot, abs, max, min, round, ceil, floor, sqrt } = Math, RAD = PI / 180, UP = [0, 1, 0];
const add = (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k], sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], times = (a, k) => [a[0] * k, a[1] * k, a[2] * k], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], unit = (a, other = UP) => { const long = hypot(a[0], a[1], a[2]); return long > 1e-9 ? [a[0] / long, a[1] / long, a[2] / long] : other; }, mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
const carried = (v, a, b) => { const c = 1 + dot(a, b); return c < 1e-6 ? v : unit(add(v, add(a, b), -dot(v, b) / c), v); };
const AXES = [[1, 0, 0], [0, 1, 0], [0, 0, 1]], SQUARE = [[0, 0], [1, 0], [1, 1], [0, 1]];
export const pointOf = (p) => (Array.isArray(p) ? [p[0], p[1] ?? 0, p[2] ?? 0] : [p.x ?? 0, typeof p.y === "number" ? p.y : 0, p.z ?? 0]);

export class Mould {
  constructor() { this.positions = []; this.normals = []; this.uvs = []; this.indices = []; this.colours = []; this.surface = []; this.glow = []; this.runs = [{ first: 0, look: 0 }]; this.shines = false; this.paint("#ffffff"); }
  wears(look) { const last = this.runs.at(-1), at = this.indices.length; if (last.look === look) return this; if (last.first === at) last.look = look; else this.runs.push({ first: at, look }); return this; }
  paint(colour, roughness = 0.9, metalness = 0, glow = 0) { const ink = (this.ink = readColour(colour)); this.finish = [roughness, metalness]; this.light = [ink[0] * glow, ink[1] * glow, ink[2] * glow]; if (glow) this.shines = true; return this; }
  corner(p, n, u, v, tone = 1) {
    this.positions.push(p[0], p[1], p[2]); this.normals.push(n[0], n[1], n[2]); this.uvs.push(u, v);
    this.colours.push(this.ink[0] * tone, this.ink[1] * tone, this.ink[2] * tone, this.ink[3]); this.surface.push(this.finish[0], this.finish[1], 1, 0); this.glow.push(this.light[0], this.light[1], this.light[2]);
    return this.positions.length / 3 - 1;
  }
  face(a, b, c, d, uvs = SQUARE) {
    const n = unit(cross(sub(c, a), sub(d, b))), i = this.corner(a, n, uvs[0][0], uvs[0][1]);
    this.corner(b, n, uvs[1][0], uvs[1][1]); this.corner(c, n, uvs[2][0], uvs[2][1]); this.corner(d, n, uvs[3][0], uvs[3][1]);
    this.indices.push(i, i + 1, i + 2, i, i + 2, i + 3);
    return this;
  }
  tri(a, b, c) { const n = unit(cross(sub(b, a), sub(c, a))), i = this.corner(a, n, 0, 0); this.corner(b, n, 1, 0); this.corner(c, n, 0.5, 1); this.indices.push(i, i + 1, i + 2); return this; }
  box(centre, size, axes = AXES) {
    for (let k = 0; k < 3; k++) for (const s of [1, -1]) {
      const n = times(axes[k], (s * size[k]) / 2), u = times(axes[(k + 1) % 3], (s * size[(k + 1) % 3]) / 2), v = times(axes[(k + 2) % 3], size[(k + 2) % 3] / 2), c = add(centre, n);
      if (k === 1) this.face(add(add(c, v, -1), u, 1), add(add(c, v, 1), u, 1), add(add(c, v, 1), u, -1), add(add(c, v, -1), u, -1), [[0, 0], [1, 0], [1, 1], [0, 1]].map(([a, b]) => (s > 0 ? [a, b] : [b, a])));
      else this.face(add(add(c, u, -1), v, -1), add(add(c, u, 1), v, -1), add(add(c, u, 1), v, 1), add(add(c, u, -1), v, 1), k === 0 ? [[0, 0], [0, 1], [1, 1], [1, 0]].map(([a, b]) => (s > 0 ? [1 - a, b] : [a, 1 - b])) : s > 0 ? SQUARE : [[1, 0], [0, 0], [0, 1], [1, 1]]);
    }
    return this;
  }
  beam(a, b, wide, high = wide, up = UP) { const way = sub(b, a), long = hypot(...way); if (long < 1e-6) return this; const z = times(way, 1 / long), x = unit(cross(abs(dot(z, up)) > 0.999 ? [1, 0, 0] : up, z)); return this.box(mix(a, b, 0.5), [wide, high, long], [x, cross(z, x), z]); }
  tip(centre, wide, deep, high, axes = AXES) {
    const top = add(centre, axes[1], high), at = (x, z) => add(add(centre, axes[0], (x * wide) / 2), axes[2], (z * deep) / 2), c = [at(-1, 1), at(1, 1), at(1, -1), at(-1, -1)];
    for (let k = 0; k < 4; k++) this.tri(c[k], c[(k + 1) % 4], top);
    return this;
  }
  tube(points, radius, sides = 8, { closed = false, caps = !closed } = {}) {
    const n = points.length, count = closed ? n + 1 : n, wide = typeof radius === "function" ? radius : () => radius, start = this.positions.length / 3;
    if (n < 2) return this;
    const far = [0], way = (i) => unit(sub(points[(i + 1) % n], points[i % n]), [0, 0, 1]);
    for (let i = 1; i < count; i++) far.push(far[i - 1] + hypot(...sub(points[i % n], points[i - 1])));
    let side = null, was = null;
    const whole = far.at(-1) || 1;
    for (let i = 0; i < count; i++) {
      const isIn = closed || i > 0, isOut = closed || i < n - 1, before = isIn ? way((i - 1 + n) % n) : way(i), after = isOut ? way(i) : before, t = unit(add(before, after), before), turn = min(3, 1 / max(0.2, dot(t, before))), bend = turn > 1.0001 ? unit(sub(after, before)) : null;
      side = side ? carried(carried(side, was, before), before, t) : unit(cross(t, abs(t[1]) > 0.95 ? [1, 0, 0] : UP));
      was = t;
      const other = cross(t, side), r = wide(far[i] / whole, i);
      for (let k = 0; k <= sides; k++) { const a = (k / sides) * 2 * PI, n0 = add(times(side, cos(a)), other, sin(a)), out = bend ? add(n0, bend, dot(n0, bend) * (turn - 1)) : n0; this.corner(add(points[i % n], out, r), n0, k / sides, far[i] / whole); }
    }
    for (let i = 0; i < count - 1; i++) for (let k = 0; k < sides; k++) { const a = start + i * (sides + 1) + k, b = a + sides + 1; this.indices.push(a, a + 1, b + 1, a, b + 1, b); }
    if (caps) for (const end of [0, count - 1]) {
      const t = end ? way(n - 2) : times(way(0), -1), r = wide(far[end] / whole, end);
      if (r < 1e-5) continue;
      const mid = this.corner(points[end], t, 0.5, 0.5), base = start + end * (sides + 1), rim = [];
      for (let k = 0; k <= sides; k++) { const p = this.positions.slice(3 * (base + k), 3 * (base + k) + 3), a = (k / sides) * 2 * PI; rim.push(this.corner(p, t, 0.5 + cos(a) / 2, 0.5 + sin(a) / 2)); }
      for (let k = 0; k < sides; k++) if (end) this.indices.push(mid, rim[k], rim[k + 1]); else this.indices.push(mid, rim[k + 1], rim[k]);
    }
    return this;
  }
  round(foot, radius, high, { top = radius, sides = 10, axes = AXES } = {}) { return this.tube([foot, add(foot, axes[1], high)], (t) => (t < 0.5 ? radius : top), sides); }
  ball(centre, radius, { wide = 8, high = 5, squash = 1 } = {}) {
    const start = this.positions.length / 3;
    for (let j = 0; j <= high; j++) for (let i = 0; i <= wide; i++) { const a = (i / wide) * 2 * PI, b = (j / high) * PI, n = [sin(b) * cos(a), cos(b), sin(b) * sin(a)]; this.corner([centre[0] + n[0] * radius, centre[1] + n[1] * radius * squash, centre[2] + n[2] * radius], n, i / wide, 1 - j / high); }
    for (let j = 0; j < high; j++) for (let i = 0; i < wide; i++) { const a = start + j * (wide + 1) + i, b = a + wide + 1; if (j) this.indices.push(a, a + 1, b); if (j < high - 1) this.indices.push(a + 1, b + 1, b); }
    return this;
  }
  done({ box = null } = {}) {
    const { runs } = this, whole = this.indices.length, names = [...new Set(runs.map((run) => run.look))].sort((a, b) => a - b), indices = new Uint32Array(whole), parts = [];
    let at = 0;
    for (const look of names) { const first = at; runs.forEach((run, k) => { if (run.look !== look) return; const end = runs[k + 1]?.first ?? whole; for (let i = run.first; i < end; i++) indices[at++] = this.indices[i]; }); if (at > first) parts.push({ first, count: at - first, look }); }
    const positions = Float32Array.from(this.positions);
    return { positions, normals: Float32Array.from(this.normals), uvs: Float32Array.from(this.uvs), colours: Float32Array.from(this.colours), surface: Float32Array.from(this.surface), ...(this.shines ? { glow: Float32Array.from(this.glow) } : {}), indices, parts, sways: false, box: box ?? boxOf(positions) };
  }
}

function plain(geometry, { centre = false, flat = false } = {}) {
  const its = flat && geometry.index ? geometry.toNonIndexed() : geometry;
  if (flat) its.computeVertexNormals();
  const { position, normal, uv } = its.attributes, positions = Float32Array.from(position.array), shape = { positions, normals: Float32Array.from(normal.array), uvs: Float32Array.from(uv.array), indices: its.index ? Uint32Array.from(its.index.array) : Uint32Array.from({ length: position.count }, (_, i) => i) };
  return centre ? { ...shape, box: boxOf(positions) } : footed(shape);
}
function footed(shape, across = false) {
  const { positions } = shape, { min: low, max: high } = boxOf(positions), x = across ? (low[0] + high[0]) / 2 : 0, z = across ? (low[2] + high[2]) / 2 : 0;
  for (let i = 0; i < positions.length; i += 3) { positions[i] -= x; positions[i + 1] -= low[1]; positions[i + 2] -= z; }
  return { ...shape, box: boxOf(positions) };
}
function bent(shape, change) { const { positions, normals } = shape; for (let i = 0; i < positions.length; i += 3) { const [p, n] = change([positions[i], positions[i + 1], positions[i + 2]], [normals[i], normals[i + 1], normals[i + 2]]); positions.set(p, i); normals.set(unit(n), i); } return { ...shape, box: boxOf(positions) }; }
const bare = (mould) => { const { positions, normals, uvs, indices, box } = mould.done(); return { positions, normals, uvs, indices, box }; };

const TURNS = { "+z": ([x, y, z]) => [-x, y, -z], "+x": ([x, y, z]) => [z, y, -x], "-x": ([x, y, z]) => [-z, y, x], "+y": ([x, y, z]) => [x, z, -y], "-y": ([x, y, z]) => [x, -z, y] };
export const turner = (forward) => TURNS[String(forward ?? "-z").replace(/^([xyz])$/, "+$1")] ?? null;
export function turned(shape, forward) {
  const turn = turner(forward);
  if (!turn) return shape;
  for (const [name, step] of [["positions", 3], ["normals", 3], ["tangents", 4]]) { const list = shape[name]; if (list) for (let i = 0; i < list.length; i += step) { const [x, y, z] = turn([list[i], list[i + 1], list[i + 2]]); list[i] = x; list[i + 1] = y; list[i + 2] = z; } }
  if (shape.box) { const a = turn(shape.box.min), b = turn(shape.box.max); shape.box = { min: a.map((v, k) => min(v, b[k])), max: a.map((v, k) => max(v, b[k])) }; }
  for (const bone of shape.skeleton ?? []) bone.pivot = turn(bone.pivot);
  return shape;
}

export function svgPath(text, curve = 12) {
  const words = text.match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [], paths = [], NEEDS = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0 };
  let i = 0, verb = "", x = 0, y = 0, sx = 0, sy = 0, cx = 0, cy = 0, last = "", now = null;
  const put = (a, b) => { now ??= begin(x, y); now.points.push([a, b]); x = a; y = b; }, begin = (a, b) => { const path = { points: [[a, b]], closed: false }; paths.push(path); sx = a; sy = b; return path; };
  while (i < words.length) {
    if (/[a-zA-Z]/.test(words[i])) verb = words[i++];
    const V = verb.toUpperCase(), need = NEEDS[V], isBy = verb !== V;
    if (need === undefined) throw new Error("the path data has no command '" + verb + "'");
    if (V === "Z") { if (now) now.closed = true; x = sx; y = sy; now = null; last = "Z"; verb = "M"; if (i < words.length && !/[a-zA-Z]/.test(words[i])) throw new Error("path data: a number after Z"); continue; }
    const a = [];
    for (let k = 0; k < need; k++) { if (V === "A" && (k === 3 || k === 4) && words[i]?.length > 1 && /^[01]/.test(words[i])) { a.push(+words[i][0]); words[i] = words[i].slice(1); continue; } const v = Number(words[i++]); if (!Number.isFinite(v)) throw new Error("path data: '" + verb + "' needs " + need + " numbers"); a.push(v); }
    const ox = isBy ? x : 0, oy = isBy ? y : 0, fx = x, fy = y;
    if (V === "M") { x = a[0] + ox; y = a[1] + oy; now = begin(x, y); verb = isBy ? "l" : "L"; }
    else if (V === "L") put(a[0] + ox, a[1] + oy);
    else if (V === "H") put(a[0] + ox, y);
    else if (V === "V") put(x, a[0] + oy);
    else if (V === "C" || V === "S") {
      const has = V === "C", x1 = has ? a[0] + ox : "CS".includes(last) && last ? 2 * x - cx : x, y1 = has ? a[1] + oy : "CS".includes(last) && last ? 2 * y - cy : y, o = has ? 2 : 0, x2 = a[o] + ox, y2 = a[o + 1] + oy, x3 = a[o + 2] + ox, y3 = a[o + 3] + oy;
      for (let k = 1; k <= curve; k++) { const t = k / curve, r = 1 - t; put(r * r * r * fx + 3 * r * r * t * x1 + 3 * r * t * t * x2 + t * t * t * x3, r * r * r * fy + 3 * r * r * t * y1 + 3 * r * t * t * y2 + t * t * t * y3); }
      cx = x2; cy = y2;
    } else if (V === "Q" || V === "T") {
      const has = V === "Q", x1 = has ? a[0] + ox : "QT".includes(last) && last ? 2 * x - cx : x, y1 = has ? a[1] + oy : "QT".includes(last) && last ? 2 * y - cy : y, o = has ? 2 : 0, x2 = a[o] + ox, y2 = a[o + 1] + oy;
      for (let k = 1; k <= curve; k++) { const t = k / curve, r = 1 - t; put(r * r * fx + 2 * r * t * x1 + t * t * x2, r * r * fy + 2 * r * t * y1 + t * t * y2); }
      cx = x1; cy = y1;
    } else {
      let [rx, ry, lean, big, turn, ex, ey] = a;
      ex += ox; ey += oy; rx = abs(rx); ry = abs(ry);
      if (!rx || !ry) put(ex, ey);
      else if (ex !== fx || ey !== fy) {
        const c = cos(lean * RAD), s = sin(lean * RAD), dx = (fx - ex) / 2, dy = (fy - ey) / 2, px = c * dx + s * dy, py = c * dy - s * dx, over = (px * px) / (rx * rx) + (py * py) / (ry * ry);
        if (over > 1) { rx *= sqrt(over); ry *= sqrt(over); }
        const q = sqrt(max(0, (rx * rx * ry * ry - rx * rx * py * py - ry * ry * px * px) / (rx * rx * py * py + ry * ry * px * px))) * (big === turn ? -1 : 1), ux = (q * rx * py) / ry, uy = (-q * ry * px) / rx, mx = c * ux - s * uy + (fx + ex) / 2, my = s * ux + c * uy + (fy + ey) / 2;
        const from = Math.atan2((py - uy) / ry, (px - ux) / rx);
        let sweep = Math.atan2((-py - uy) / ry, (-px - ux) / rx) - from;
        if (turn && sweep < 0) sweep += 2 * PI; if (!turn && sweep > 0) sweep -= 2 * PI;
        const n = max(2, ceil((abs(sweep) / (2 * PI)) * curve * 4));
        for (let k = 1; k < n; k++) { const t = from + (sweep * k) / n, u = rx * cos(t), v = ry * sin(t); put(mx + c * u - s * v, my + s * u + c * v); }
        put(ex, ey);
      }
    }
    last = V;
  }
  for (const path of paths) { const p = path.points, a = p[0], b = p.at(-1); if (p.length > 2 && hypot(a[0] - b[0], a[1] - b[1]) < 1e-9) { p.pop(); path.closed = true; } }
  return paths.filter((path) => path.points.length > 1);
}
const isInside = ([x, y], ring) => { let isIn = false; for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) { const [a, b] = ring[i], [c, d] = ring[j]; if (b > y !== d > y && x < ((c - a) * (y - b)) / (d - b) + a) isIn = !isIn; } return isIn; };
const areaOf = (ring) => ring.reduce((sum, [x, y], i) => { const [u, v] = ring[(i + 1) % ring.length]; return sum + x * v - u * y; }, 0) / 2;
export function outlinesOf(given, holes = [], curve = 12) {
  const notes = [];
  if (typeof given !== "string") {
    const ring = given.map((p) => (Array.isArray(p) ? [p[0], p[1]] : [p.x, p.y])), a = ring[0], b = ring.at(-1);
    if (ring.length > 3 && a[0] === b[0] && a[1] === b[1]) ring.pop();
    const kept = holes.map((hole) => hole.map((p) => (Array.isArray(p) ? [p[0], p[1]] : [p.x, p.y]))).filter((hole, k) => { const fits = hole.every((p) => isInside(p, ring)); if (!fits) notes.push("hole " + k + " has a point outside the outline and is left out"); return fits; });
    return { faces: [{ ring, holes: kept }], notes };
  }
  const rings = svgPath(given, curve).map(({ points }) => points.map(([x, y]) => [x, -y])).filter((ring) => ring.length > 2 && abs(areaOf(ring)) > 1e-12), depth = rings.map((ring, i) => rings.filter((other, j) => i !== j && abs(areaOf(other)) > abs(areaOf(ring)) && isInside(ring[0], other)).length), faces = [];
  rings.forEach((ring, i) => { if (depth[i] % 2 === 0) faces.push({ ring, holes: rings.filter((other, j) => depth[j] === depth[i] + 1 && isInside(other[0], ring)) }); });
  if (!faces.length) throw new Error("the path data draws no area");
  return { faces, notes };
}

function extrude({ shape, holes, depth = 1, bevelEnabled, bevelThickness, bevelSize, bevelSegments = 3, curveSegments = 12 }) {
  if (!shape?.length) throw new Error("an extrude needs its shape: points or path data");
  const { faces, notes } = outlinesOf(shape, holes, curveSegments), all = faces.flatMap((face) => face.ring), low = [0, 1].map((k) => min(...all.map((p) => p[k]))), size = [0, 1].map((k) => max(...all.map((p) => p[k])) - low[k] || 1), of = (list, i) => new THREE.Vector2((list[3 * i] - low[0]) / size[0], (list[3 * i + 1] - low[1]) / size[1]);
  const UVGenerator = { generateTopUV: (_, list, a, b, c) => [of(list, a), of(list, b), of(list, c)], generateSideWallUV: (_, list, a, b, c, d) => { const p = of(list, a), q = of(list, b), k = abs(p.x - q.x) * size[0] >= abs(p.y - q.y) * size[1] ? "x" : "y"; return [a, b, c, d].map((i) => new THREE.Vector2(of(list, i)[k], list[3 * i + 2] / (depth || 1))); } };
  const wound = (ring, sign) => (areaOf(ring) * sign < 0 ? [...ring].reverse() : ring), shapes = faces.map((face) => { const ring = wound(face.ring, 1), holes = face.holes.map((hole) => wound(hole, -1)); const its = new THREE.Shape(ring.map(([x, y]) => new THREE.Vector2(x, y))); its.holes = holes.map((hole) => new THREE.Path(hole.map(([x, y]) => new THREE.Vector2(x, y)))); return its; });
  const bevels = bevelEnabled ?? (bevelThickness !== undefined || bevelSize !== undefined), thick = bevelThickness ?? 0.05, out = footed(plain(new THREE.ExtrudeGeometry(shapes, { depth, bevelEnabled: bevels, bevelThickness: thick, bevelSize: bevelSize ?? thick, bevelSegments, curveSegments, UVGenerator }), { centre: true }), true);
  return notes.length ? { ...out, notes } : out;
}

function wall({ width = 4, height = 3, depth = 0.2, holes = [], facing = "z" }) {
  const cuts = holes.map(({ x, bottomY, y, w, h }) => { const low = bottomY ?? y ?? 0; return [max(-width / 2, x - w / 2), max(0, low), min(width / 2, x + w / 2), min(height, low + h)]; }).filter(([a, b, c, d]) => c > a && d > b);
  const lines = (k, low, high) => [...new Set([low, high, ...cuts.flatMap((cut) => [cut[k], cut[k + 2]])])].sort((a, b) => a - b), xs = lines(0, -width / 2, width / 2), ys = lines(1, 0, height), solid = (i, j) => { if (i < 0 || j < 0 || i >= xs.length - 1 || j >= ys.length - 1) return false; const x = (xs[i] + xs[i + 1]) / 2, y = (ys[j] + ys[j + 1]) / 2; return !cuts.some(([a, b, c, d]) => x > a && x < c && y > b && y < d); };
  const m = new Mould(), z = depth / 2, u = (x) => x / width + 0.5, v = (y) => y / height;
  for (let i = 0; i < xs.length - 1; i++) for (let j = 0; j < ys.length - 1; j++) {
    if (!solid(i, j)) continue;
    const a = xs[i], b = xs[i + 1], c = ys[j], d = ys[j + 1];
    m.face([a, c, z], [b, c, z], [b, d, z], [a, d, z], [[u(a), v(c)], [u(b), v(c)], [u(b), v(d)], [u(a), v(d)]]);
    m.face([b, c, -z], [a, c, -z], [a, d, -z], [b, d, -z], [[1 - u(b), v(c)], [1 - u(a), v(c)], [1 - u(a), v(d)], [1 - u(b), v(d)]]);
    if (!solid(i + 1, j)) m.face([b, c, z], [b, c, -z], [b, d, -z], [b, d, z], [[0, v(c)], [1, v(c)], [1, v(d)], [0, v(d)]]);
    if (!solid(i - 1, j)) m.face([a, c, -z], [a, c, z], [a, d, z], [a, d, -z], [[0, v(c)], [1, v(c)], [1, v(d)], [0, v(d)]]);
    if (!solid(i, j + 1)) m.face([a, d, z], [b, d, z], [b, d, -z], [a, d, -z], [[u(a), 0], [u(b), 0], [u(b), 1], [u(a), 1]]);
    if (!solid(i, j - 1)) m.face([a, c, -z], [b, c, -z], [b, c, z], [a, c, z], [[u(a), 0], [u(b), 0], [u(b), 1], [u(a), 1]]);
  }
  const shape = bare(m);
  if (facing === "x") return bent(shape, ([x, y, z], [a, b, c]) => [[-z, y, x], [-c, b, a]]);
  if (facing === "y") return footed(bent(shape, ([x, y, z], [a, b, c]) => [[x, -z, y - height / 2], [a, -c, b]]));
  return shape;
}

const archTop = (half, from, to, steps) => Array.from({ length: steps + 1 }, (_, k) => { const a = (k / steps) * PI; return [cos(a) * half, from + sin(a) * (to - from)]; });
function archway({ width = 2, height = 3, depth = 0.4, thickness = 0.3, segments = 24 }) {
  const spring = max(0, height - width / 2), inner = width / 2 - thickness;
  if (inner <= 0) throw new Error("an archway's thickness must be under half its width");
  return extrude({ shape: [[width / 2, 0], ...archTop(width / 2, spring, height, segments), [-width / 2, 0], [-inner, 0], ...archTop(inner, spring, height - thickness, segments).reverse(), [inner, 0]], depth });
}
function squareArch({ width = 6, height = 8, depth = 1, archWidth = width * 0.6, archHeight = archWidth / 2, segments = 16 }) {
  const half = min(archWidth, width * 0.999) / 2, high = min(archHeight, height * 0.999), spring = max(0, high - half);
  return extrude({ shape: [[width / 2, 0], [width / 2, height], [-width / 2, height], [-width / 2, 0], [-half, 0], ...archTop(half, spring, high, segments).reverse(), [half, 0]].filter((p, i, all) => i === 0 || hypot(p[0] - all[i - 1][0], p[1] - all[i - 1][1]) > 1e-9), depth });
}

function lathed(points, segments, start, long) {
  const list = points.map((p) => (Array.isArray(p) ? p : [p.x, p.y])), out = new THREE.LatheGeometry(list.map(([r, y]) => new THREE.Vector2(r, y)), segments, start, long);
  return plain(out);
}
function hollowCylinder({ innerRadius = 0.5, outerRadius = 1, height = 1, radialSegments = 32, openEnded = false }) {
  const m = new Mould(), ring = (k) => { const a = (k / radialSegments) * 2 * PI; return [sin(a), 0, cos(a)]; }, at = (n, r, y) => [n[0] * r, y, n[2] * r];
  for (const [r, s] of [[outerRadius, 1], [innerRadius, -1]]) {
    const start = m.positions.length / 3;
    for (let k = 0; k <= radialSegments; k++) { const n = ring(k), out = times(n, s), u = k / radialSegments; m.corner(at(n, r, 0), out, u, 0); m.corner(at(n, r, height), out, u, 1); }
    for (let k = 0; k < radialSegments; k++) { const a = start + 2 * k; if (s > 0) m.indices.push(a, a + 2, a + 3, a, a + 3, a + 1); else m.indices.push(a, a + 3, a + 2, a, a + 1, a + 3); }
  }
  if (!openEnded) for (const [y, s] of [[height, 1], [0, -1]]) {
    const start = m.positions.length / 3, q = innerRadius / outerRadius / 2;
    for (let k = 0; k <= radialSegments; k++) { const n = ring(k); m.corner(at(n, innerRadius, y), [0, s, 0], 0.5 + n[0] * q, 0.5 + n[2] * q); m.corner(at(n, outerRadius, y), [0, s, 0], 0.5 + n[0] / 2, 0.5 + n[2] / 2); }
    for (let k = 0; k < radialSegments; k++) { const a = start + 2 * k; if (s > 0) m.indices.push(a, a + 1, a + 3, a, a + 3, a + 2); else m.indices.push(a, a + 3, a + 1, a, a + 2, a + 3); }
  }
  return bare(m);
}
const power = (v, e) => Math.sign(v) * abs(v) ** e;
function superellipsoid({ a = 1, b = 1, c = 1, n1 = 0.5, n2 = 0.5, segments = 32 }) {
  const shape = plain(new THREE.SphereGeometry(1, segments, max(8, segments >> 1)), { centre: true }), { uvs } = shape;
  let i = 0;
  return footed(bent(shape, () => { const w = uvs[2 * i] * 2 * PI, e = (uvs[2 * i + 1] - 0.5) * PI; i++; const ce = cos(e), se = sin(e), cw = -cos(w), sw = sin(w), clean = (v) => (abs(v) < 1e-9 ? 0 : v); return [[a * power(clean(ce), n1) * power(clean(cw), n2), b * power(clean(se), n1), c * power(clean(ce), n1) * power(clean(sw), n2)], [(power(clean(ce), max(0.05, 2 - n1)) * power(clean(cw), max(0.05, 2 - n2))) / a, power(clean(se), max(0.05, 2 - n1)) / b, (power(clean(ce), max(0.05, 2 - n1)) * power(clean(sw), max(0.05, 2 - n2))) / c]]; }));
}
function hemisphere({ radius = 1, segments = 32, direction = "up" }) { const isUp = direction !== "down"; return footed(plain(new THREE.SphereGeometry(radius, segments, max(4, segments >> 2), 0, 2 * PI, isUp ? 0 : PI / 2, PI / 2), { centre: true })); }
function arch({ width = 2, height = width / 2, depth = 0.4, segments = 32 }) { const tube = min(depth, width * 0.49) / 2, radius = width / 2 - tube, k = height / (radius + tube); return footed(bent(plain(new THREE.TorusGeometry(radius, tube, 16, segments, PI), { centre: true }), ([x, y, z], [a, b, c]) => [[x, y * k, z], [a, b / k, c]])); }
function pyramid({ radius = 1, height = 1, segments = 4, width, depth, thetaStart }) {
  const isWide = width !== undefined || depth !== undefined, cone = plain(new THREE.ConeGeometry(isWide ? sqrt(0.5) : radius, height, segments, 1, false, thetaStart ?? (isWide ? PI / 4 : 0)), { flat: true });
  if (!isWide) return cone;
  const w = width ?? depth, d = depth ?? width;
  return bent(cone, ([x, y, z], [a, b, c]) => [[x * w, y, z * d], [a / w, b, c / d]]);
}
function tubeOf({ points, radius = 1, radialSegments = 8, tubularSegments = 64, closed = false, straight = false }) {
  if (!(points?.length > 1)) throw new Error("a tube needs two points or more");
  const list = points.map(pointOf), line = straight || list.length < 3 ? list : new THREE.CatmullRomCurve3(list.map((p) => new THREE.Vector3(...p)), closed).getSpacedPoints(tubularSegments).slice(0, closed ? -1 : undefined).map((p) => [p.x, p.y, p.z]);
  return bare(new Mould().tube(line, radius, radialSegments, { closed }));
}
function custom({ geometry, forward }) {
  const { positions, indices, normals, uvs, colors, emissive, metalness, roughness, textureRuns, instances, bounds } = geometry ?? {};
  if (!positions?.length || positions.length % 3) throw new Error("a custom geometry needs positions, three numbers a corner");
  const count = positions.length / 3, wide = (list, size, name) => { if (list && list.length !== count * size) throw new Error("a custom geometry has " + count + " corners and " + list.length + " numbers in " + name + ", " + size + " a corner"); return list ? Float32Array.from(list) : undefined; };
  const its = Float32Array.from(positions), index = indices ? Uint32Array.from(indices) : Uint32Array.from({ length: count - (count % 3) }, (_, i) => i), high = index.reduce((most, i) => max(most, i), 0);
  if (high >= count) throw new Error("a custom geometry names corner " + high + " of " + count);
  const shape = { positions: its, normals: wide(normals, 3, "normals") ?? normalsOf(its, index), indices: index, box: bounds ? boxFrom(bounds) : boxOf(its) };
  shape.uvs = wide(uvs, 2, "uvs") ?? new Float32Array(2 * count);
  if (colors) shape.colours = wide(colors, colors.length === 3 * count ? 3 : 4, "colors");
  if (emissive) shape.glow = wide(emissive, 3, "emissive");
  if (metalness || roughness) { const r = wide(roughness, 1, "roughness"), m = wide(metalness, 1, "metalness"); shape.sways = false; shape.surface = Float32Array.from({ length: 4 * count }, (_, i) => (i % 4 === 0 ? r?.[i >> 2] ?? 1 : i % 4 === 1 ? m?.[i >> 2] ?? 0 : i % 4 === 2 ? 1 : 0)); }
  if (textureRuns?.length) { const parts = []; let at = 0; for (const { texture, start, count: many } of [...textureRuns].sort((a, b) => a.start - b.start)) { if (start > at) parts.push({ first: at, count: start - at, albedo: null }); parts.push({ first: start, count: many, albedo: texture }); at = start + many; } if (at < index.length) parts.push({ first: at, count: index.length - at, albedo: null }); shape.parts = parts; }
  if (instances) shape.instances = instanceSet(instances);
  return turned(shape.instances ? copied(shape) : shape, forward);
}
export const boxFrom = ({ min: a, max: b }) => ({ min: pointOf(a), max: pointOf(b) });

const RESERVED = { offset: 3, yaw: 1, scale: 0, tint: 0 };
export function instanceSet({ layout = {}, data = null, count, lods = null, bounds = null }) {
  const fields = Object.entries(layout).map(([name, format]) => { const [, kind, bits, many] = /^(float|unorm|snorm|uint|sint)(\d+)(?:x(\d))?$/.exec(format) ?? []; if (!kind) throw new Error("the instance field '" + name + "' has no format '" + format + "'"); return { name, kind, size: +(many ?? 1), bits: +bits }; }), wide = fields.reduce((sum, field) => sum + field.size, 0);
  const all = wide ? floor((data?.length ?? 0) / wide) : count ?? 0;
  return { fields, wide, data: Float32Array.from(data ?? []), count: min(count ?? all, wide ? all : count ?? 0), lods, bounds: bounds ? boxFrom(bounds) : null };
}
const MOST_CORNERS = 3e6;
export function copied(shape, level = 0) {
  const { instances: set, ...base } = shape, { fields, wide, data, count, lods, bounds } = set, whole = base.indices ?? Uint32Array.from({ length: base.positions.length / 3 }, (_, i) => i), range = lods?.[level]?.indices, index = range ? whole.subarray(range[0], range[0] + range[1]) : whole;
  const names = new Map(), used = [];
  for (const i of index) if (!names.has(i)) { names.set(i, used.length); used.push(i); }
  const each = used.length, n = each * count;
  if (n > MOST_CORNERS) throw new Error("an instance set of " + count + " copies and " + each + " corners is more than one draw holds here");
  const out = { ...base, positions: new Float32Array(3 * n), normals: new Float32Array(3 * n), indices: new Uint32Array(index.length * count), extra: {}, copies: count };
  const lanes = [["uvs", 2], ["uvs1", 2], ["glow", 3], ["surface", 4], ["joints", 4], ["weights", 4]].filter(([name]) => base[name]);
  for (const [name, size] of lanes) out[name] = new base[name].constructor(size * n);
  const at = {}, own = [];
  let from = 0;
  for (const field of fields) { at[field.name] = { ...field, from }; if (!(field.name in RESERVED)) { own.push([field.name, field.size, from]); out.extra[field.name] = { data: new Float32Array(field.size * n), size: field.size }; } from += field.size; }
  out.extra.copy = { data: new Float32Array(n), size: 1 };
  for (const name in base.extra ?? {}) out.extra[name] = { data: new Float32Array(base.extra[name].size * n), size: base.extra[name].size };
  const { offset, yaw, scale, tint } = at, had = base.colours, step = had ? had.length / (base.positions.length / 3) : 0, colours = had || tint ? new Float32Array(4 * n) : null, turnBy = yaw ? (yaw.kind === "unorm" ? 360 : yaw.kind === "snorm" ? 180 : 1) * RAD : 0;
  for (let c = 0; c < count; c++) {
    const r = c * wide, a = yaw ? data[r + yaw.from] * turnBy : 0, co = cos(a), si = sin(a), sx = scale ? data[r + scale.from] : 1, sy = scale?.size > 1 ? data[r + scale.from + 1] : sx, sz = scale?.size > 1 ? data[r + scale.from + 2] : sx, ox = offset ? data[r + offset.from] : 0, oy = offset ? data[r + offset.from + 1] : 0, oz = offset ? data[r + offset.from + 2] : 0;
    for (let k = 0; k < each; k++) {
      const i = used[k], j = c * each + k, x = base.positions[3 * i] * sx, y = base.positions[3 * i + 1] * sy, z = base.positions[3 * i + 2] * sz, nx = base.normals[3 * i] / (sx || 1), ny = base.normals[3 * i + 1] / (sy || 1), nz = base.normals[3 * i + 2] / (sz || 1), long = hypot(nx, ny, nz) || 1;
      out.positions[3 * j] = x * co + z * si + ox; out.positions[3 * j + 1] = y + oy; out.positions[3 * j + 2] = z * co - x * si + oz;
      out.normals[3 * j] = (nx * co + nz * si) / long; out.normals[3 * j + 1] = ny / long; out.normals[3 * j + 2] = (nz * co - nx * si) / long;
      for (const [name, size] of lanes) for (let q = 0; q < size; q++) out[name][size * j + q] = base[name][size * i + q];
      for (const [name, size, begin] of own) for (let q = 0; q < size; q++) out.extra[name].data[size * j + q] = data[r + begin + q];
      for (const name in base.extra ?? {}) { const { size, data: from } = base.extra[name]; for (let q = 0; q < size; q++) out.extra[name].data[size * j + q] = from[size * i + q]; }
      if (colours) for (let q = 0; q < 4; q++) colours[4 * j + q] = (had ? (q < step ? had[step * i + q] : 1) : 1) * (tint && q < tint.size ? data[r + tint.from + q] : 1);
      out.extra.copy.data[j] = c;
    }
    for (let k = 0; k < index.length; k++) out.indices[c * index.length + k] = c * each + names.get(index[k]);
  }
  if (colours) out.colours = colours;
  if (base.parts && count) { if (new Set(base.parts.map((part) => part.albedo ?? null)).size === 1) out.parts = [{ ...base.parts[0], first: 0, count: out.indices.length }]; else throw new Error("an instance set wears one texture"); }
  out.box = bounds ?? (offset ? boxOf(out.positions) : base.box ?? boxOf(out.positions));
  return out;
}

const MAKES = {
  cube: ({ size = 1, segments = 1 }) => plain(new THREE.BoxGeometry(size, size, size, segments, segments, segments)),
  box: ({ width = 1, height = 1, depth = 1, widthSegments = 1, heightSegments = 1, depthSegments = 1 }) => plain(new THREE.BoxGeometry(width, height, depth, widthSegments, heightSegments, depthSegments)),
  sphere: ({ radius = 1, widthSegments = 32, heightSegments = 16, phiStart = 0, phiLength = 2 * PI, thetaStart = 0, thetaLength = PI }) => plain(new THREE.SphereGeometry(radius, widthSegments, heightSegments, phiStart, phiLength, thetaStart, thetaLength)),
  cylinder: ({ radius = 1, radiusTop = radius, radiusBottom = radius, height = 1, radialSegments = 32, heightSegments = 1, openEnded = false, thetaStart = 0, thetaLength = 2 * PI }) => plain(new THREE.CylinderGeometry(radiusTop, radiusBottom, height, radialSegments, heightSegments, openEnded, thetaStart, thetaLength)),
  capsule: ({ radius = 1, halfHeight = 0.5, capSegments = 8, radialSegments = 24 }) => plain(new THREE.CapsuleGeometry(radius, 2 * halfHeight, capSegments, radialSegments)),
  plane: ({ width = 1, height = 1, segments = 1, widthSegments = segments, heightSegments = segments }) => plain(new THREE.PlaneGeometry(width, height, widthSegments, heightSegments), { centre: true }),
  circle: ({ radius = 1, segments = 32, thetaStart = 0, thetaLength = 2 * PI }) => plain(new THREE.CircleGeometry(radius, segments, thetaStart, thetaLength), { centre: true }),
  ring: ({ innerRadius = 0.5, outerRadius = 1, thetaSegments = 32, phiSegments = 1, thetaStart = 0, thetaLength = 2 * PI }) => plain(new THREE.RingGeometry(innerRadius, outerRadius, thetaSegments, phiSegments, thetaStart, thetaLength), { centre: true }),
  torus: ({ radius = 1, tube = 0.4, radialSegments = 12, tubularSegments = 48, arc = 2 * PI }) => plain(new THREE.TorusGeometry(radius, tube, radialSegments, tubularSegments, arc)),
  torusKnot: ({ radius = 1, tube = 0.4, radialSegments = 8, tubularSegments = 64, p = 2, q = 3 }) => plain(new THREE.TorusKnotGeometry(radius, tube, tubularSegments, radialSegments, p, q)),
  octahedron: ({ radius = 1, detail = 0 }) => plain(new THREE.OctahedronGeometry(radius, detail)), tetrahedron: ({ radius = 1, detail = 0 }) => plain(new THREE.TetrahedronGeometry(radius, detail)),
  icosahedron: ({ radius = 1, detail = 0 }) => plain(new THREE.IcosahedronGeometry(radius, detail)), dodecahedron: ({ radius = 1, detail = 0 }) => plain(new THREE.DodecahedronGeometry(radius, detail)),
  cone: ({ radius = 1, height = 1, radialSegments = 32, heightSegments = 1, openEnded = false, thetaStart = 0, thetaLength = 2 * PI }) => plain(new THREE.ConeGeometry(radius, height, radialSegments, heightSegments, openEnded, thetaStart, thetaLength)),
  frustum: ({ radiusTop = 0.5, radiusBottom = 1, height = 1, segments = 32 }) => plain(new THREE.CylinderGeometry(radiusTop, radiusBottom, height, segments), { flat: segments <= 8 }),
  ellipsoid: ({ radiusX = 1, radiusY = 1, radiusZ = 1, widthSegments = 32, heightSegments = 16 }) => footed(bent(plain(new THREE.SphereGeometry(1, widthSegments, heightSegments), { centre: true }), ([x, y, z], [a, b, c]) => [[x * radiusX, y * radiusY, z * radiusZ], [a / radiusX, b / radiusY, c / radiusZ]])),
  lathe: ({ points, segments = 32, phiStart = 0, phiLength = 2 * PI }) => { if (!(points?.length > 1)) throw new Error("a lathe needs two points or more"); return lathed(points, segments, phiStart, phiLength); },
  line: lineShape, points: pointShape, extrude, wall, archway, squareArch, hollowCylinder, superellipsoid, hemisphere, arch, pyramid, tube: tubeOf, custom,
};
export const KINDS = Object.keys(MAKES);
export function shapeOf(primitive, params = primitive) {
  const kind = typeof primitive === "string" ? primitive : primitive?.kind, make = MAKES[kind];
  if (!make) throw new Error(kind === "scripted" ? "a scripted primitive is built by buildGeometry" : "there is no primitive of the kind '" + kind + "'");
  return make(typeof params === "string" ? {} : params ?? {});
}

const grown = (box, by) => ({ min: box.min.map((v) => v - by), max: box.max.map((v) => v + by) });
export function lineShape({ points, segments = false, count, bounds }) {
  const list = points?.map(pointOf), many = list ? list.length : count ?? 0, spans = segments ? many >> 1 : max(0, many - 1), n = 4 * spans, positions = new Float32Array(3 * n), tail = new Float32Array(3 * n), corner = new Float32Array(2 * n), knot = new Float32Array(2 * n), copy = new Float32Array(n), uvs = new Float32Array(2 * n), indices = new Uint32Array(6 * spans);
  if (!spans) throw new Error("a line needs two points or more, or a count of them");
  for (let s = 0; s < spans; s++) {
    const a = segments ? 2 * s : s, ends = [a, a + 1];
    for (let k = 0; k < 4; k++) { const i = 4 * s + k, e = k >> 1; if (list) { positions.set(list[ends[e]], 3 * i); tail.set(list[ends[1 - e]], 3 * i); } corner[2 * i] = e ? 1 : -1; corner[2 * i + 1] = k & 1 ? 1 : -1; knot[2 * i] = ends[e]; knot[2 * i + 1] = ends[1 - e]; copy[i] = s; uvs[2 * i] = e; uvs[2 * i + 1] = k & 1; }
    indices.set([4 * s, 4 * s + 2, 4 * s + 1, 4 * s + 1, 4 * s + 2, 4 * s + 3], 6 * s);
  }
  return { topology: "line", positions, normals: new Float32Array(3 * n).fill(0).map((_, i) => (i % 3 === 1 ? 1 : 0)), uvs, indices, extra: { tail: { data: tail, size: 3 }, corner: { data: corner, size: 2 }, knot: { data: knot, size: 2 }, copy: { data: copy, size: 1 } }, box: grown(bounds ? boxFrom(bounds) : list ? boxOf(positions) : { min: [-1, -1, -1], max: [1, 1, 1] }, 0.05), ends: { count: many, at: list, bounds } };
}
const DOT = [[-1, -1], [1, -1], [-1, 1], [1, 1]], LANES = [["positions", 3], ["normals", 3], ["uvs", 2], ["uvs1", 2], ["surface", 4], ["glow", 3], ["joints", 4], ["weights", 4]];
export function dotShape(shape) {
  if (shape.topology === "points") return shape;
  if (shape.ends) return pointShape(shape.ends);
  const whole = shape.positions.length / 3, index = shape.indices ?? Uint32Array.from({ length: whole }, (_, i) => i), dots = [], parts = [], seen = new Int32Array(whole).fill(-1);
  (shape.parts?.length ? shape.parts : [{ first: 0, count: index.length }]).forEach((part, k) => { const first = 6 * dots.length; for (let i = part.first; i < part.first + part.count; i++) if (seen[index[i]] !== k) { seen[index[i]] = k; dots.push(index[i]); } parts.push({ ...part, first, count: 6 * dots.length - first }); });
  const n = 4 * dots.length, laid = (data, size) => { const out = new data.constructor(size * n); for (let i = 0; i < n; i++) for (let k = 0; k < size; k++) out[size * i + k] = data[size * dots[i >> 2] + k]; return out; }, out = { topology: "points", box: shape.box ?? boxOf(shape.positions), extra: {}, indices: new Uint32Array(6 * dots.length), parts: shape.parts?.length ? parts : undefined, sways: shape.sways, wears: shape.wears };
  for (const [name, size] of LANES) if (shape[name]) out[name] = laid(shape[name], size);
  if (shape.colours) out.colours = laid(shape.colours, shape.colours.length / whole);
  for (const name in shape.extra ?? {}) out.extra[name] = { data: laid(shape.extra[name].data, shape.extra[name].size), size: shape.extra[name].size };
  out.extra.corner = { data: Float32Array.from({ length: 2 * n }, (_, i) => DOT[(i >> 1) & 3][i & 1]), size: 2 };
  out.extra.knot = { data: Float32Array.from({ length: 2 * n }, (_, i) => dots[i >> 3]), size: 2 };
  out.extra.copy ??= { data: Float32Array.from({ length: n }, (_, i) => dots[i >> 2]), size: 1 };
  dots.forEach((_, s) => out.indices.set([4 * s, 4 * s + 1, 4 * s + 2, 4 * s + 2, 4 * s + 1, 4 * s + 3], 6 * s));
  return out;
}
export function pointShape({ count = 0, bounds, at = null }) {
  if (!(count > 0)) throw new Error("points need a count");
  const n = 4 * count, corner = new Float32Array(2 * n), copy = new Float32Array(n), uvs = new Float32Array(2 * n), indices = new Uint32Array(6 * count);
  for (let s = 0; s < count; s++) { for (let k = 0; k < 4; k++) { const i = 4 * s + k; corner[2 * i] = k & 1 ? 1 : -1; corner[2 * i + 1] = k >> 1 ? 1 : -1; uvs[2 * i] = k & 1; uvs[2 * i + 1] = k >> 1; copy[i] = s; } indices.set([4 * s, 4 * s + 1, 4 * s + 2, 4 * s + 2, 4 * s + 1, 4 * s + 3], 6 * s); }
  const spots = at ? Float32Array.from({ length: 3 * n }, (_, i) => at[floor(i / 12)][i % 3]) : new Float32Array(3 * n), knot = Float32Array.from({ length: 2 * n }, (_, i) => i >> 3);
  return { topology: "points", positions: spots, normals: new Float32Array(3 * n).map((_, i) => (i % 3 === 1 ? 1 : 0)), uvs, indices, extra: { corner: { data: corner, size: 2 }, knot: { data: knot, size: 2 }, copy: { data: copy, size: 1 } }, box: bounds ? boxFrom(bounds) : at ? grown(boxOf(spots), 0.05) : { min: [-1, -1, -1], max: [1, 1, 1] } };
}

export function roomBoxes({ width, depth, height = 4, wallThickness: t = 0.5, floorThickness: f = 0.2, ceiling = false, openings = [] }) {
  if (!(width > 0) || !(depth > 0)) throw new Error("a room needs its width and depth");
  const boxes = [{ look: 1, centre: [0, -f / 2, 0], size: [width + 2 * t, f, depth + 2 * t] }];
  for (const side of ["north", "south", "east", "west"]) {
    const isAcross = side === "north" || side === "south", s = side === "north" || side === "west" ? -1 : 1, long = isAcross ? width + 2 * t : depth, off = s * ((isAcross ? depth : width) / 2 + t / 2);
    const cuts = openings.filter((one) => one.side === side).map(({ width: w, offset = 0 }) => [offset - w / 2, offset + w / 2]).sort((a, b) => a[0] - b[0]);
    let at = -long / 2;
    for (const [a, b] of [...cuts, [long / 2, long / 2]]) { const end = min(a, long / 2), wide = end - at; if (wide > 1e-4) { const mid = (at + end) / 2; boxes.push({ look: 0, side, centre: isAcross ? [mid, height / 2, off] : [off, height / 2, mid], size: isAcross ? [wide, height, t] : [t, height, wide] }); } at = max(at, b); }
  }
  for (const { side } of openings) if (!["north", "south", "east", "west"].includes(side)) throw new Error("a room has no side '" + side + "'");
  if (ceiling) boxes.push({ look: 2, centre: [0, height + f / 2, 0], size: [width + 2 * t, f, depth + 2 * t] });
  return boxes;
}
export function room(spec) { const m = new Mould(); for (const { look, centre, size } of roomBoxes(spec)) m.wears(look).box(centre, size); const { colours, surface, ...shape } = m.done(); return shape; }

export function pathShape({ mode = "tube", points = [], beziers, radius = 0.1, closed = false, samples = "auto", up }) {
  if (mode !== "tube") throw new Error("a path has no mode '" + mode + "'");
  const line = new Line({ points: points.map(pointOf), beziers: beziers?.map((b) => bezierOf(b)), closed, samples, up });
  if (line.points.length < 2) throw new Error("a path needs two points or more");
  return bare(new Mould().tube(closed ? line.points.slice(0, -1) : line.points, radius, 10, { closed }));
}
const bezierOf = (b, put = pointOf) => ({ from: put(b.from ?? b.start ?? b.p0), c1: put(b.c1 ?? b.control1 ?? b.p1), c2: put(b.c2 ?? b.control2 ?? b.p2), to: put(b.to ?? b.end ?? b.p3) });

const WIRES = new Set(["powerline", "stringlight", "bannerline", "zipline", "streetlight"]), STANDS = new Set(["fence", "wall", "guardrail", "handrail", "barrier", "conveyor", "pipe", "coaster", "aqueduct", ...WIRES]), POLE = { powerline: 8, stringlight: 4, bannerline: 4, zipline: 6, streetlight: 5 };
const REACH = 12, STRETCH = 64;
export class Rail {
  constructor(spec, ground = null) {
    const { kind, shape } = spec, over = (x, z) => ground?.(x, z) ?? null, isWire = WIRES.has(kind), high = spec.poleHeight ?? spec.wireHeight ?? POLE[kind] ?? 0, stands = STANDS.has(kind);
    let { points = [], closed = false } = spec, corners = spec.cornerMode ?? "smooth";
    if (shape) { if (shape.kind !== "rectangle") throw new Error("a spline has no shape '" + shape.kind + "'"); const { center, width, depth, yaw = 0 } = shape, [cx, cy, cz] = pointOf(center), c = cos(yaw * RAD), s = sin(yaw * RAD); points = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([a, b]) => [cx + (a * width * c) / 2 + (b * depth * s) / 2, cy, cz - (a * width * s) / 2 + (b * depth * c) / 2]); closed = true; corners = spec.cornerMode ?? "hard"; }
    const some = points[0] ?? spec.beziers?.[0]?.from ?? [0, 0, 0], [fx, , fz] = pointOf(some), snaps = (this.snaps = spec.snapToTerrain === true && over(fx, fz) !== null);
    const knot = (p) => {
      const at = pointOf(p), said = Array.isArray(p) ? p[1] : p.y, lift = said !== null && typeof said === "object" ? said.terrain ?? 0 : null, g = over(at[0], at[2]);
      if (snaps) { at[1] = stands && lift !== null ? lift : 0; if (isWire && at[1] < 0.5) at[1] = high; }
      else { if (lift !== null || said === "surface") at[1] = (g ?? 0) + (lift ?? 0); if (isWire && at[1] - (g ?? 0) < 0.5) at[1] += high; }
      return at;
    };
    this.knots = points.map(knot);
    let line = new Line({ points: this.knots, beziers: spec.beziers?.map((b) => bezierOf(b, knot)), closed, corners, samples: spec.samples, up: spec.up, tangentAxis: spec.tangentAxis });
    if (line.points.length < 2) throw new Error("a spline needs two points or more");
    const lift = spec.yOffset ?? 0;
    if (snaps || lift !== 0) {
      const n = max(2, ceil(line.length)), out = [];
      for (let i = 0; i <= n; i++) { const { position: p } = line.sample(closed && i === n ? 0 : (line.length * i) / n); out.push([p.x, (snaps ? (over(p.x, p.z) ?? 0) + p.y : p.y) + lift, p.z]); }
      if (closed) out.pop();
      line = new Line({ points: out, closed, corners: "hard", bends: line.bends, up: spec.up, tangentAxis: spec.tangentAxis });
    }
    Object.assign(this, { line, overlap: max(0, spec.overlap ?? 0), closed, length: line.length, ground: over, rolls: spec.rolls ?? null, isUpright: !spec.up && kind !== "pipe" && kind !== "coaster" && kind !== "scripted", drapes: snaps && !stands });
    if (this.rolls || Array.isArray(spec.width)) this.marks = this.knots.length ? this.knots.map((p, i) => (i === 0 ? 0 : i === this.knots.length - 1 && !closed ? line.length : line.project(p[0], snaps ? (over(p[0], p[2]) ?? 0) + p[1] : p[1], p[2])?.distance ?? 0)) : [0];
  }
  along(list, d) { const { marks } = this; let i = 0; while (i < marks.length - 1 && marks[i + 1] < d) i++; const j = min(i + 1, marks.length - 1), t = marks[j] > marks[i] ? min(1, max(0, (d - marks[i]) / (marks[j] - marks[i]))) : 0, a = list[i] ?? list.at(-1), b = list[j] ?? list.at(-1); return a + (b - a) * t; }
  lean(k) { const { points } = this.line, last = points.length - 1, way = (i) => unit(sub(points[i + 1], points[i])); if (k > 0 && k < last) return unit(add(way(k - 1), way(k)), way(k)); return this.closed ? unit(add(way(last - 1), way(0)), way(0)) : way(k ? last - 1 : 0); }
  side(k) { return ((this.sides ??= [])[k] ??= unit(cross(this.lean(k), this.line.up), [1, 0, 0])); }
  turns(k) { const all = (this.bent ??= []); if (all[k] === undefined) { const { points } = this.line, last = points.length - 1, isEnd = k === 0 || k === last, way = (i) => unit(sub(points[i + 1], points[i])); all[k] = !(isEnd && !this.closed) && dot(isEnd ? way(last - 1) : way(k - 1), isEnd ? way(0) : way(k)) < 0.99999; } return all[k]; }
  free(p, across, i, knot, d) {
    const { line, closed } = this, last = line.points.length - 1, out = [Infinity, Infinity];
    const meet = (k) => { const q = line.points[k], b = this.side(k), det = dot(cross(across, b), line.up); if (abs(det) < 1e-6) return; const way = sub(q, p), u = dot(cross(way, b), line.up) / det, v = dot(cross(way, across), line.up) / det; if (u > 0 && v > 0) out[1] = min(out[1], u); else if (u < 0 && v < 0) out[0] = min(out[0], -u); };
    for (const step of [-1, 1]) for (let n = 0, k = knot >= 0 ? knot + step : step < 0 ? i : i + 1; n <= last; n++, k += step) {
      if (k < 0 || k > last) { if (!closed) break; k = k < 0 ? last - 1 : 1; }
      const away = abs(line.far[k] - d);
      if (min(away, closed ? line.length - away : away) > REACH && n > 0) break;
      if (this.turns(k) || (n === 0 && knot >= 0)) meet(k);
    }
    return out;
  }
  at(d) {
    const { line } = this, s = line.sample(d), i = line.spanAt(min(line.length, max(0, d))), seg = unit(sub(line.points[i + 1], line.points[i])), last = line.points.length - 1, knot = d - line.far[i] < 1e-6 ? i : line.far[i + 1] - d < 1e-6 ? i + 1 : -1;
    let t = [s.tangent.x, s.tangent.y, s.tangent.z], across = [s.lateral.x, s.lateral.y, s.lateral.z], up = this.isUpright ? UP : [s.normal.x, s.normal.y, s.normal.z];
    if (knot >= 0) { t = this.lean(knot); across = unit(cross(t, line.up), across); if (!this.isUpright) up = cross(across, t); }
    const p = [s.position.x, s.position.y, s.position.z], [left, right] = this.free(p, across, i, knot, d);
    if (this.rolls) { const r = this.along(this.rolls, d) * RAD, c = cos(r), q = sin(r), x = add(times(across, c), up, q); up = add(times(up, c), across, -q); across = x; }
    return { p, t, across, up, stretch: min(2.5, 1 / max(0.3, dot(t, seg))), left, right, d };
  }
  put(f, u, v) { const p = add(add(f.p, f.across, max(-f.left, min(f.right, u * f.stretch))), f.up, v); if (this.drapes) { const g = this.ground(p[0], p[2]); if (g !== null) p[1] = g + v; } return p; }
  marksIn(from, to, most = 8) { const out = [from]; for (const d of this.line.far) if (d > from + 1e-3 && d < to - 1e-3) out.push(d); out.push(to); const all = [out[0]]; for (let i = 1; i < out.length; i++) { const n = ceil((out[i] - out[i - 1]) / most); for (let k = 1; k <= n; k++) all.push(out[i - 1] + ((out[i] - out[i - 1]) * k) / n); } return all; }
  stops(spacing, inset = 0) { const long = this.length - 2 * inset, n = max(1, round(long / spacing)); return Array.from({ length: this.closed ? n : n + 1 }, (_, i) => inset + (long * i) / n); }
  spans(stops) { const out = []; for (let i = 0; i < stops.length - 1; i++) out.push([stops[i], stops[i + 1]]); if (this.closed) out.push([stops.at(-1), this.length]); return out; }
  floorAt(p, below = 0) { const g = this.ground(p[0], p[2]); return g === null ? p[1] - below : min(g, p[1]); }
}

function* sweep(m, rail, profile, { from = 0, to = rail.length, closed = false, caps = closed && !(rail.closed && to - from >= rail.length - 1e-6), wide = null, styles = null, tone = null, holes = [], most } = {}) {
  const at = typeof profile === "function" ? profile : () => profile, ds = rail.marksIn(from, to, most), frames = [], spots = [], first = at(from), n = first.length, strips = closed ? n : n - 1, isWhole = rail.closed && to - from >= rail.length - 1e-6;
  for (const [i, d] of ds.entries()) { frames.push(rail.at(d)); if (i % STRETCH === STRETCH - 1) yield; }
  if (isWhole) frames[frames.length - 1] = { ...frames[0], d: to };
  const rows = frames.map((f, i) => { const k = wide ? wide(ds[i]) : 1; return at(ds[i]).map(([u, v]) => [u * k, v]); }), away = [0];
  for (let j = 1; j <= strips; j++) away.push(away[j - 1] + hypot(first[j % n][0] - first[j - 1][0], first[j % n][1] - first[j - 1][1]));
  const round = away.at(-1) || 1, ways = rows.map((row) => Array.from({ length: strips }, (_, j) => { const a = row[j], b = row[(j + 1) % n], x = b[1] - a[1], y = a[0] - b[0], long = hypot(x, y) || 1; return [x / long, y / long]; }));
  for (const [i, row] of rows.entries()) { spots.push(row.map(([u, v]) => rail.put(frames[i], u, v))); if (i % STRETCH === STRETCH - 1) yield; }
  const normal = (i, j, k) => { const w = ways[i], own = w[j], next = k ? w[closed ? (j + 1) % strips : j + 1] : w[closed ? (j - 1 + strips) % strips : j - 1]; let [x, y] = own; if (next && own[0] * next[0] + own[1] * next[1] > 0.75) { x += next[0]; y += next[1]; } return unit(add(times(frames[i].across, x), frames[i].up, y)); };
  for (let j = 0; j < strips; j++) {
    const style = styles?.[j];
    if (style !== undefined) { if (style === null) m.wears(0).paint("#ffffff"); else { m.wears(1).paint(style.color ?? "#ffffff", style.roughness ?? 0.9, style.metalness ?? 0, 0); if (style.emissive) { m.light = readColour(style.emissive).slice(0, 3); m.shines = true; } } }
    const start = m.positions.length / 3;
    for (let i = 0; i < frames.length; i++) { if (i % STRETCH === STRETCH - 1) yield; for (const k of [0, 1]) m.corner(spots[i][(j + k) % n], normal(i, j, k), away[j + k] / round, ds[i] / round, tone ? tone(ds[i], (j + k) % n) : 1); }
    for (let i = 0; i < frames.length - 1; i++) { const a = start + 2 * i; m.indices.push(a, a + 2, a + 3, a, a + 3, a + 1); }
  }
  if (closed && caps) for (const end of [0, frames.length - 1]) {
    const f = frames[end], ring = [rows[end], ...holes], all = ring.flat(), list = ring.map((one) => one.map(([u, v]) => new THREE.Vector2(u, v))), n = times(f.t, end ? 1 : -1), start = m.positions.length / 3;
    for (const [u, v] of all) m.corner(rail.put(f, u, v), n, u / round + 0.5, v / round + 0.5);
    for (const [a, b, c] of THREE.ShapeUtils.triangulateShape(list[0], list.slice(1))) { const p = all[a], q = all[b], r = all[c], isLeft = (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]) > 0; if (isLeft === (end === 0)) m.indices.push(start + a, start + b, start + c); else m.indices.push(start + a, start + c, start + b); }
  }
  return m;
}
const slab = (a, b, low, high) => [[a, low], [b, low], [b, high], [a, high]];
function* strip(m, rail, a, b, v, from, to) { yield* sweep(m, rail, [[b, v], [a, v]], { from, to }); yield; }

const WOOD = "#8a6a48", DARK_WOOD = "#5b4531", STEEL = "#9aa0a6", IRON = "#24262a", STONE = "#a39c90", CONCRETE = "#b4b1a9", ASPHALT = "#35363a", LEAF = "#3f6b35", WARM = "#ffd9a0";
const upright = (f) => { const side = unit([f.across[0], 0, f.across[2]], [1, 0, 0]); return [side, UP, cross(side, UP)]; };
const post = (m, rail, f, wide, high, { deep = wide, sink = 0.05, tip = 0, side = 0 } = {}) => { const axes = upright(f), top = add(add(f.p, axes[0], side), UP, high), low = rail.floorAt(add(f.p, axes[0], side)) - sink, long = top[1] - low; m.box([top[0], low + long / 2, top[2]], [wide, long, deep], axes); if (tip) m.tip(top, wide, deep, tip, axes); return top; };
const sagged = (a, b, droop, n = 12) => Array.from({ length: n + 1 }, (_, i) => { const t = i / n, p = mix(a, b, t); p[1] -= droop * 4 * t * (1 - t); return p; });

const LAMPS = {
  classic: ["globe", 0, IRON], curved: ["bell", 1.2, "#3a3f44", 1], lantern: ["lantern", 0, IRON], double: ["globe", 0.7, IRON, 0, 2], globe: ["globe", 0, "#4a4d52"], modern: ["panel", 1.4, "#c9ccd0"], pendant: ["bell", 0.9, "#2f3236"], industrial: ["bell", 1, "#6b6f73"], victorian: ["lantern", 0.45, "#1d2b22", 1, 2], "art-deco": ["tube", 0, "#8c7440"], harbor: ["bell", 0.7, "#31506b", 1], park: ["globe", 0, "#2f4a36"], neon: ["tube", 0, "#202228", 0, 1, "#59e3ff"], rustic: ["lantern", 0.6, DARK_WOOD], campus: ["disc", 0, "#3d4147"], gaslamp: ["lantern", 0, "#1f2321"], boulevard: ["panel", 1.6, "#4b5057", 1, 2], solar: ["panel", 1, "#d6d9dc"], transit: ["panel", 1.8, "#8f959b"], pagoda: ["pagoda", 0, "#7a2f26"],
};
export const LAMP_STYLES = Object.keys(LAMPS).map((name) => "streetlight-" + name);
function lampPost(m, foot, high, toward, style = "streetlight-classic") {
  const its = LAMPS[String(style).replace(/^streetlight-/, "")];
  if (!its) throw new Error("there is no street light '" + style + "'");
  const [head, reach, colour, isBent = 0, arms = 1, light = WARM] = its, top = add(foot, UP, high), isWood = colour === DARK_WOOD, ink = () => m.paint(colour, isWood ? 0.9 : 0.45, isWood ? 0 : 0.6), glow = () => m.paint(light, 0.3, 0, 4), axes = [cross(UP, toward), UP, toward];
  ink().round(foot, 0.14, 0.3, { top: 0.09 }).round(add(foot, UP, 0.3), 0.06, high - 0.3, { top: 0.045 });
  for (let k = 0; k < arms; k++) {
    const way = times(toward, k ? -1 : 1), end = reach ? add(top, way, reach) : top;
    if (reach) ink().tube(isBent ? Array.from({ length: 7 }, (_, i) => add(add(top, way, reach * sin((i / 6) * PI / 2)), UP, 0.35 * sin((i / 6) * PI))) : [top, end], 0.035, 6);
    if (head === "globe") glow().ball(add(end, UP, 0.2), 0.2, { wide: 12, high: 8 });
    else if (head === "bell") { ink().tube([end, add(end, UP, -0.22)], (t) => 0.05 + 0.2 * t, 12); glow().ball(add(end, UP, -0.24), 0.11); }
    else if (head === "panel") { ink().box(end, [0.28, 0.07, 0.6], axes); glow().box(add(end, UP, -0.045), [0.22, 0.02, 0.5], axes); if (style.endsWith("solar")) m.paint("#17233f", 0.2, 0.5).box(add(top, UP, 0.25), [0.7, 0.03, 0.5], axes); }
    else if (head === "tube") { glow().round(add(end, UP, -high * 0.35), 0.075, high * 0.35, {}); ink().round(end, 0.1, 0.08); }
    else if (head === "disc") { glow().round(end, 0.24, 0.08, { sides: 16 }); ink().round(add(end, UP, 0.08), 0.32, 0.05, { sides: 16 }); }
    else { glow().round(add(end, UP, 0.03), 0.1, 0.3, { top: 0.15, sides: 6 }); ink().round(end, 0.12, 0.04, { sides: 6 }).tube([add(end, UP, 0.33), add(end, UP, 0.52)], (t) => 0.2 * (1 - t) + 0.01, 6); if (head === "pagoda") m.tube([add(end, UP, 0.5), add(end, UP, 0.66)], (t) => 0.3 * (1 - t) + 0.01, 4); }
  }
}
const sidesOf = (sides = "both") => (sides === "left" ? [-1] : sides === "right" ? [1] : [-1, 1]), told = (value) => (value === true ? {} : value || null);
const leafy = (style, wide, high) => { const wild = style === "wild", steps = 12, big = wild ? 0.22 : 0.05; return (offset) => (d) => Array.from({ length: steps }, (_, k) => { const a = (k / (steps - 1)) * PI, c = cos(a), s = sin(a), r = wild ? 1 : 1 / max(abs(c), s) ** 0.8, n = 1 + big * simplex3({ x: d * 1.3, y: k * 0.7, z: offset, seed: 5 }); return [offset + (c * wide * r * n) / 2, k === 0 || k === steps - 1 ? 0 : min(1.1, s * r) * high * n]; }); };
function* hedge(m, rail, wide, high, style, offset, from, to) { yield* sweep(m.paint(LEAF, 0.95), rail, leafy(style, wide, high)(offset), { from, to, most: 0.5, tone: (d, k) => 0.8 + 0.35 * simplex3({ x: d * 2.3, y: k, z: offset, seed: 9 }) }); }

const FENCES = {
  picket: [1.1, 2, (m, a, b, high) => { for (const k of [0.25, 0.75]) m.beam(add(a, UP, high * k), add(b, UP, high * k), 0.03, 0.07); rowOf(a, b, 0.14, (p, axes) => m.box(add(add(p, UP, high * 0.5), axes[0], 0.03), [0.02, high * 0.88, 0.08], axes).tip(add(add(p, UP, high * 0.94), axes[0], 0.03), 0.02, 0.08, 0.06, axes)); }, "#eceae4"],
  privacy: [1.8, 2.4, (m, a, b, high) => { rowOf(a, b, 0.15, (p, axes) => m.box(add(p, UP, high * 0.5), [0.022, high * 0.96, 0.145], axes)); for (const k of [0.2, 0.8]) m.beam(add(a, UP, high * k), add(b, UP, high * k), 0.08, 0.06); }, WOOD],
  "post-and-rail": [1.2, 2.4, (m, a, b, high) => { for (const k of [0.3, 0.6, 0.9]) m.beam(add(a, UP, high * k), add(b, UP, high * k), 0.04, 0.12); }, WOOD],
  "split-rail": [1.1, 3, (m, a, b, high) => { for (const k of [0.4, 0.85]) m.tube([add(a, UP, high * k), add(mix(a, b, 0.5), UP, high * k - 0.03), add(b, UP, high * k)], (t) => 0.055 + 0.012 * sin(9 * t + k), 5); }, DARK_WOOD],
  iron: [1.4, 2.2, (m, a, b, high) => { for (const k of [0.1, 0.88]) m.beam(add(a, UP, high * k), add(b, UP, high * k), 0.03, 0.03); rowOf(a, b, 0.13, (p, axes) => m.box(add(p, UP, high * 0.5), [0.016, high, 0.016], axes).tip(add(p, UP, high), 0.03, 0.03, 0.08, axes)); }, IRON],
  "chain-link": [1.8, 2.5, (m, a, b, high) => { m.tube([add(a, UP, high), add(b, UP, high)], 0.022, 6); const long = hypot(...sub(b, a)), way = times(sub(b, a), 1 / long), gap = 0.2; for (const s of [1, -1]) for (let x = -high; x < long; x += gap) { const from = max(0, x), to = min(long, x + high); if (to - from < 0.02) continue; const at = (d) => add(add(a, way, d), UP, s > 0 ? d - x : high - (d - x)); m.beam(at(from), at(to), 0.006); } }, STEEL],
};
const rowOf = (a, b, gap, put) => { const way = sub(b, a), long = hypot(way[0], way[2]), n = max(1, floor(long / gap)), z = unit([way[0], 0, way[2]], [0, 0, 1]), axes = [cross(UP, z), UP, z]; for (let k = 0; k < n; k++) put(mix(a, b, (k + 0.5) / n), axes); };

const STYLES = { fence: Object.keys(FENCES), hedge: ["trimmed", "wild"], powerline: ["wood-distribution", "steel-transmission"], handrail: ["metal", "old-wood"], streetlight: LAMP_STYLES };
const own = (m, isOwned, colour, roughness, metalness) => m.wears(0).paint(isOwned ? "#ffffff" : colour, roughness, metalness);
const LAY = {
  *pipe(m, rail, { radius = 0.15 }, isOwned) { own(m, isOwned, STEEL, 0.4, 0.8).tube(rail.closed ? rail.line.points.slice(0, -1) : rail.line.points, radius, 12, { closed: rail.closed }); },
  *road(m, rail, { width = 6, thickness = 0.2, roadside = {} }, isOwned) {
    const wide = Array.isArray(width) ? (d) => rail.along(width, d) : () => width, widest = Array.isArray(width) ? max(...width) : width, n = max(2, ceil(widest / 1.5)), top = 0.04, all = rail.length;
    own(m, isOwned, ASPHALT, 0.95);
    yield* sweep(m, rail, [[0.5, -thickness], ...Array.from({ length: n + 1 }, (_, k) => [0.5 - k / n, top]), [-0.5, -thickness]], { wide });
    m.wears(1);
    const marks = told(roadside.markings), walks = told(roadside.sidewalks), hedges = told(roadside.hedges), lamps = told(roadside.lampPosts), edge = (s, near, far, d) => { const h = wide(d) / 2; return s > 0 ? [h + near, h + far] : [-h - far, -h - near]; };
    if (marks) {
      const { centerLine = true, edgeLines = true, dashLength = 2, gapLength = 2, width: w = 0.12, color = "#f2f0e6" } = marks;
      m.paint(color, 0.7);
      if (centerLine) for (let d = gapLength > 0 ? gapLength / 2 : 0; d < all; d += dashLength + gapLength) { yield* strip(m, rail, -w / 2, w / 2, top + 0.012, d, min(all, d + dashLength)); if (gapLength <= 0 && dashLength <= 0) break; }
      if (edgeLines) for (const s of [-1, 1]) yield* sweep(m, rail, (d) => { const [a, b] = edge(s, -0.2 - w, -0.2, d); return [[b, top + 0.012], [a, top + 0.012]]; });
    }
    if (walks) { const { sides, width: w = 1.5, height = 0.15, gap = 0 } = walks; m.paint(CONCRETE, 0.95); for (const s of sidesOf(sides)) yield* sweep(m, rail, (d) => { const [a, b] = edge(s, gap, gap + w, d); return slab(a, b, -thickness, top + height); }, { closed: true }); }
    const past = walks ? (walks.gap ?? 0) + (walks.width ?? 1.5) : 0;
    if (hedges) { const { sides, width: w = 0.7, height = 1, gap = 0.3, style } = hedges; for (const s of sidesOf(sides)) yield* hedge(m, { __proto__: rail, put: (f, u, v) => rail.put(f, u + s * (wide(f.d) / 2 + past + gap + w / 2), v) }, w, height, style, 0, 0, all); }
    if (lamps) { const { sides, spacing = 18, offset = 0.5, poleHeight = 5, style } = lamps; for (const s of sidesOf(sides)) for (const d of rail.stops(spacing, min(spacing / 2, all / 4))) { yield; const f = rail.at(d), foot = rail.put(f, s * (wide(d) / 2 + offset), top); lampPost(m, foot, poleHeight, times(upright(f)[0], -s), style); } }
  },
  *fence(m, rail, { style = "picket", height, spacing }, isOwned) { const [high, gap, panel, colour] = FENCES[style], h = height ?? high, metal = colour === IRON || colour === STEEL; own(m, isOwned, colour, metal ? 0.5 : 0.9, metal ? 0.6 : 0); const stops = rail.stops(spacing ?? gap); for (const d of stops) post(m, rail, rail.at(d), metal ? 0.06 : 0.1, h + 0.04, { tip: metal ? 0 : 0.05 }); for (const [a, b] of rail.spans(stops)) { yield; const p = rail.at(a).p, q = rail.at(b).p, over = times(unit(sub(q, p)), rail.overlap / 2); panel(m, sub(p, over), add(q, over), h); } },
  *hedge(m, rail, { width = 0.8, height = 1.2, style = "trimmed" }, isOwned) { if (isOwned) yield* sweep(own(m, true), rail, leafy(style, width, height)(0), { most: 0.5 }); else yield* hedge(m.wears(0), rail, width, height, style, 0, 0, rail.length); },
  *wall(m, rail, { height = 2.5, thickness, width }, isOwned) { const t = thickness ?? width ?? 0.3; own(m, isOwned, STONE, 0.95); yield* sweep(m, rail, slab(-t / 2, t / 2, -0.3, height - 0.08), { closed: true }); yield* sweep(m, rail, slab(-t / 2 - 0.05, t / 2 + 0.05, height - 0.08, height), { closed: true }); },
  *guardrail(m, rail, { height = 0.75, spacing = 2 }, isOwned) { own(m, isOwned, STEEL, 0.45, 0.8); yield* sweep(m, rail, [[-0.05, height - 0.3], [0.02, height - 0.3], [0.07, height - 0.24], [0.02, height - 0.17], [0.02, height - 0.13], [0.07, height - 0.06], [0.02, height], [-0.05, height]], { closed: true }); for (const d of rail.stops(spacing)) post(m, rail, rail.at(d), 0.08, height - 0.02, { deep: 0.12, side: -0.1 }); },
  *handrail(m, rail, { height = 1, spacing = 1.5, radius = 0.025, style = "metal" }, isOwned) {
    const isWood = style === "old-wood", lifted = (k) => { const out = rail.line.points.map((p) => add(p, UP, height * k)); return rail.closed ? out.slice(0, -1) : out; };
    own(m, isOwned, isWood ? DARK_WOOD : STEEL, isWood ? 0.9 : 0.35, isWood ? 0 : 0.8);
    for (const k of [1, 0.5]) if (isWood) yield* sweep(m, rail, slab(-0.035, 0.035, height * k - 0.05, height * k), { closed: true }); else m.tube(lifted(k), k === 1 ? radius : radius * 0.6, 8, { closed: rail.closed });
    for (const d of rail.stops(spacing)) if (isWood) post(m, rail, rail.at(d), 0.08, height - 0.05); else { const { p } = rail.at(d), low = rail.floorAt(p); m.round([p[0], low, p[2]], radius * 0.9, p[1] + height - low, { sides: 8 }); }
  },
  *railway(m, rail, { width = 1.435, spacing = 0.6 }, isOwned) {
    const half = width / 2 + 0.035;
    yield* sweep(own(m, isOwned, "#7d766c", 1), rail, [[width / 2 + 1, -0.1], [width / 2 + 0.55, 0.12], [-width / 2 - 0.55, 0.12], [-width / 2 - 1, -0.1]]);
    m.wears(1).paint(DARK_WOOD, 0.95);
    for (const d of rail.stops(spacing)) { const f = rail.at(d), p = rail.put(f, 0, 0.14); m.box(p, [width + 1, 0.12, 0.24], [f.across, cross(f.t, times(f.across, -1)), times(f.t, -1)]); }
    m.paint("#8b8178", 0.35, 0.9);
    for (const s of [-half, half]) yield* sweep(m, rail, [[s - 0.07, 0.2], [s + 0.07, 0.2], [s + 0.07, 0.22], [s + 0.035, 0.25], [s + 0.035, 0.35], [s - 0.035, 0.35], [s - 0.035, 0.25], [s - 0.07, 0.22]], { closed: true });
  },
  *curb(m, rail, { width = 0.18, height = 0.15 }, isOwned) { const h = width / 2, c = min(h, height) * 0.25; yield* sweep(own(m, isOwned, CONCRETE, 0.95), rail, [[-h, -0.15], [h, -0.15], [h, height - c], [h - c, height], [-h + c, height], [-h, height - c]], { closed: true }); },
  *stairs(m, rail, { width = 1.5, height = 0.18, spacing = 0.28, thickness = 0.25 }, isOwned) {
    own(m, isOwned, STONE, 0.95);
    const rise = abs(rail.at(rail.length).p[1] - rail.at(0).p[1]), n = max(1, rise > height * 0.5 ? round(rise / height) : round(rail.length / spacing));
    for (let k = 0; k < n; k++) { const a = rail.at((rail.length * k) / n), b = rail.at((rail.length * (k + 1)) / n), top = max(a.p[1], b.p[1]), low = min(a.p[1], b.p[1]) - thickness, z = unit([b.p[0] - a.p[0], 0, b.p[2] - a.p[2]], [0, 0, 1]), long = hypot(b.p[0] - a.p[0], b.p[2] - a.p[2]), mid = mix(a.p, b.p, 0.5); m.box([mid[0], (top + low) / 2, mid[2]], [width, top - low, long + 0.004 + rail.overlap], [cross(UP, z), UP, z]); }
  },
  *boardwalk(m, rail, { width = 2, thickness = 0.05, spacing = 2.5 }, isOwned) {
    const lift = 0.12, n = max(1, round(rail.length / 0.16));
    own(m, isOwned, WOOD, 0.9);
    for (let k = 0; k < n; k++) { if (k % 32 === 0) yield; const f = rail.at((rail.length * (k + 0.5)) / n), a = rail.put(f, -width / 2, lift), b = rail.put(f, width / 2, lift), x = unit(sub(b, a), f.across), z = unit(cross(x, UP)); m.box(add(mix(a, b, 0.5), UP, -thickness / 2), [hypot(...sub(b, a)), thickness, rail.length / n - 0.012 + rail.overlap], [x, cross(z, x), z]); }
    m.wears(1).paint(DARK_WOOD, 0.95);
    for (const u of [-width * 0.4, width * 0.4]) yield* sweep(m, rail, slab(u - 0.04, u + 0.04, lift - thickness - 0.12, lift - thickness - 0.004), { closed: true });
    for (const d of rail.stops(spacing)) for (const u of [-width * 0.4, width * 0.4]) { const top = rail.put(rail.at(d), u, lift - thickness - 0.02), low = rail.floorAt(top) - 0.2; m.box([top[0], (top[1] + low) / 2, top[2]], [0.12, max(0.02, top[1] - low), 0.12]); }
  },
  *bollard(m, rail, { spacing = 1.5, height = 0.9, radius = 0.09, lightStrips }, isOwned) {
    const light = told(lightStrips), stops = rail.stops(spacing);
    own(m, isOwned, "#3a3d42", 0.5, 0.5);
    for (const d of stops) { const { p } = rail.at(d), low = rail.floorAt(p) - 0.05; m.round([p[0], low, p[2]], radius, p[1] + height - low, { sides: 14 }).tube([add(p, UP, height), add(p, UP, height + radius * 0.5)], (t) => radius * (1 - 0.6 * t), 14); }
    m.wears(1).paint(light?.color ?? "#e8e4d8", 0.4, 0, light ? light.intensity ?? 3 : 0);
    for (const d of stops) m.round(add(rail.at(d).p, UP, height * 0.82), radius * 1.04, light?.width ?? 0.06, { sides: 14 });
  },
  *barrier(m, rail, { height = 0.8, width = 0.6 }, isOwned) { const h = width / 2, s = height / 0.8; yield* sweep(own(m, isOwned, CONCRETE, 0.95), rail, [[-h, 0], [h, 0], [h, 0.075 * s], [h * 0.6, 0.33 * s], [h * 0.36, height], [-h * 0.36, height], [-h * 0.6, 0.33 * s], [-h, 0.075 * s]], { closed: true }); },
  *conveyor(m, rail, { width = 1, height = 0.8, spacing = 2, lightStrips, beltSpeed = 0 }, isOwned) {
    const first = rail.at(0).p, g = rail.ground(first[0], first[2]), lift = first[1] - (g ?? 0) < 0.2 ? height : 0, h = width / 2, light = told(lightStrips), cleats = max(1, round(rail.length / 0.5)), gap = rail.length / cleats, run = -beltSpeed / (2 * width + 0.24), motion = (m.motion = beltSpeed ? { runs: [], steps: [] } : null);
    yield* sweep(own(m, isOwned, "#26282c", 0.8), rail, slab(-h, h, lift - 0.12, lift), { closed: true });
    if (motion) { const each = 2 * rail.marksIn(0, rail.length).length; motion.runs.push([0, each, -run], [each, 4 * each, run]); }
    m.wears(1).paint("#3b3e44", 0.8);
    const cleat = (d) => { const a = rail.at(rail.closed ? d % rail.length : min(rail.length, d)), b = rail.at(rail.closed ? (d + 0.06) % rail.length : min(rail.length, d + 0.06)), w = h * 0.94, v = lift + 0.004; return [rail.put(a, -w, v), rail.put(a, w, v), rail.put(b, w, v), rail.put(b, -w, v)]; };
    for (let k = 0; k < cleats; k++) { if (k % STRETCH === STRETCH - 1) yield; const d = (motion ? k : k + 0.5) * gap; if (motion) motion.steps.push([m.positions.length / 3, cleat(d + gap)]); m.face(...cleat(d)); }
    if (motion) motion.beat = beltSpeed / gap;
    m.paint("#c99a2e", 0.5, 0.3);
    for (const s of [-1, 1]) yield* sweep(m, rail, s > 0 ? slab(h, h + 0.06, lift - 0.16, lift + 0.08) : slab(-h - 0.06, -h, lift - 0.16, lift + 0.08), { closed: true });
    if (light) { m.paint(light.color ?? "#59e3ff", 0.3, 0, light.intensity ?? 3); const w = light.width ?? 0.04; for (const s of [-1, 1]) yield* sweep(m, rail, s > 0 ? slab(h + 0.06, h + 0.07, lift - w, lift) : slab(-h - 0.07, -h - 0.06, lift - w, lift), { closed: true }); }
    m.paint(STEEL, 0.5, 0.7);
    for (const d of rail.stops(spacing)) for (const s of [-1, 1]) post(m, rail, rail.at(d), 0.07, lift - 0.12, { side: s * (h - 0.05), sink: 0 });
  },
  *canal(m, rail, { width = 4, height = 1.2, thickness = 0.3 }, isOwned) {
    const h = width / 2, t = thickness, rim = 0.1;
    yield* sweep(own(m, isOwned, CONCRETE, 0.95), rail, [[-h - t, -height - t], [h + t, -height - t], [h + t, rim], [h, rim], [h, -height], [-h, -height], [-h, rim], [-h - t, rim]], { closed: true });
    yield* strip(m.wears(1).paint("#2f6f86", 0.06), rail, -h, h, -0.2, 0, rail.length);
  },
  *powerline(m, rail, { style = "wood-distribution", poles = true, wireCount = 3, wireSag, wireRadius = 0.015, spacing = 25 }, isOwned) {
    const isSteel = style === "steel-transmission", wide = isSteel ? 5 : 2.2, offsets = Array.from({ length: wireCount }, (_, k) => (wireCount > 1 ? (k / (wireCount - 1) - 0.5) * wide : 0)), stops = poles ? rail.stops(spacing) : null, spans = stops ? rail.spans(stops) : rail.spans(hangs(rail));
    if (stops) {
      own(m, isOwned, isSteel ? STEEL : DARK_WOOD, isSteel ? 0.5 : 0.95, isSteel ? 0.7 : 0);
      for (const d of stops) {
        yield;
        const f = rail.at(d), top = add(f.p, UP, -0.15), low = rail.floorAt(f.p, 8), axes = upright(f), foot = [top[0], low, top[2]];
        if (!isSteel) { m.round(add(foot, UP, -0.3), 0.16, top[1] - low + 0.7, { top: 0.11 }).box(top, [wide + 0.3, 0.12, 0.1], axes); for (const u of offsets) m.round(add(top, axes[0], u), 0.04, 0.15, { sides: 6 }); continue; }
        const high = top[1] + 1 - low, at = (k, t) => { const [x, z] = [[-1, -1], [1, -1], [1, 1], [-1, 1]][k % 4], w = 1.3 * (1 - t) + 0.25 * t; return add(add(add(foot, UP, high * t), axes[0], x * w), axes[2], z * w); }, tiers = max(3, round(high / 2.5));
        for (let k = 0; k < 4; k++) { m.beam(at(k, 0), at(k, 1), 0.1); for (let j = 0; j < tiers; j++) { const a = j / tiers, b = (j + 1) / tiers; m.beam(at(k, a), at(k + 1, b), 0.05).beam(at(k + 1, a), at(k, b), 0.05).beam(at(k, b), at(k + 1, b), 0.05); } }
        m.box(top, [wide + 0.6, 0.18, 0.18], axes);
      }
    }
    m.wears(1).paint("#17181a", 0.6, 0.3);
    for (const [a, b] of spans) for (const u of offsets) { const p = rail.at(a), q = rail.at(b), from = add(p.p, upright(p)[0], u), to = add(q.p, upright(q)[0], u); m.tube(sagged(from, to, droopOf(from, to, stops, wireSag, 0.35)), wireRadius, 5); }
  },
  *stringlight(m, rail, spec, isOwned) { const { bulbSpacing = 0.4, lightStrips } = spec, light = told(lightStrips), curves = strung(m, rail, spec, isOwned, 0.012); m.wears(1).paint(light?.color ?? WARM, 0.3, 0, light?.intensity ?? 5); for (const line of curves) each(line, bulbSpacing, (p) => m.ball(add(p, UP, -0.055), 0.035, { wide: 6, high: 4, squash: 1.25 })); },
  *bannerline(m, rail, spec, isOwned) { const curves = strung(m, rail, spec, isOwned, 0.008), INKS = ["#d9483b", "#f2b632", "#3a7bd0", "#3c9d5d", "#f4efe3"]; let k = 0; m.wears(1); for (const line of curves) each(line, 0.36, (p, way) => { const a = add(p, way, -0.14), b = add(p, way, 0.14), tip = add(p, UP, -0.36); m.paint(INKS[k++ % INKS.length], 0.9).tri(a, tip, b); }); },
  *zipline(m, rail, { wireSag, wireRadius = 0.018 }, isOwned) {
    own(m, isOwned, DARK_WOOD, 0.95);
    const stops = hangs(rail);
    for (const d of stops) { const f = rail.at(d), low = rail.floorAt(f.p, 6); m.round([f.p[0], low - 0.3, f.p[2]], 0.17, f.p[1] - low + 0.5, { top: 0.13 }).box(f.p, [0.9, 0.12, 0.12], upright(f)); }
    m.wears(1).paint("#3c4046", 0.4, 0.8);
    for (const [a, b] of rail.spans(stops)) { const p = rail.at(a).p, q = rail.at(b).p; m.tube(sagged(p, q, wireSag ?? 0.18, 20), wireRadius, 6); }
  },
  *streetlight(m, rail, { style = "streetlight-classic", spacing = 15 }) { m.wears(1); for (const d of rail.stops(spacing)) { yield; const f = rail.at(d), low = rail.floorAt(f.p, 5); lampPost(m, [f.p[0], low, f.p[2]], max(1, f.p[1] - low), times(upright(f)[0], -1), style); } },
  *aqueduct(m, rail, { width = 2, height = 6, spacing = 6, thickness = 0.4 }, isOwned) {
    const first = rail.at(0).p, g = rail.ground(first[0], first[2]), lift = first[1] - (g ?? 0) < 1 ? height : 0, h = width / 2, t = thickness, deck = lift - 1, stops = rail.stops(spacing);
    own(m, isOwned, STONE, 0.95);
    yield* sweep(m, rail, [[-h - t, deck], [h + t, deck], [h + t, lift], [h, lift], [h, lift - 0.6], [-h, lift - 0.6], [-h, lift], [-h - t, lift]], { closed: true });
    for (const d of stops) { const f = rail.at(d), top = add(f.p, UP, deck), low = rail.floorAt(f.p, 0) - 0.4; m.box([top[0], (top[1] + low) / 2, top[2]], [width + 2 * t, max(0.1, top[1] - low), 1], upright(f)); }
    for (const [from, to] of rail.spans(stops)) {
      yield;
      const a = rail.at(from), b = rail.at(to), z = unit(sub(b.p, a.p)), long = hypot(...sub(b.p, a.p)) - 1, side = unit(cross(z, UP)), r = long / 2, start = add(a.p, z, 0.5);
      if (long <= 0.2) continue;
      const at = (k, u, isTop) => { const x = (k / 12) * long, y = isTop ? deck : deck - 0.2 - r + sqrt(max(0, r * r - (x - r) ** 2)); return add(add(add(start, z, x), UP, y), side, u); }, e = h + t;
      for (let k = 0; k < 12; k++) m.face(at(k, e, false), at(k, e, true), at(k + 1, e, true), at(k + 1, e, false)).face(at(k + 1, -e, false), at(k + 1, -e, true), at(k, -e, true), at(k, -e, false)).face(at(k, -e, false), at(k, e, false), at(k + 1, e, false), at(k + 1, -e, false));
    }
    yield* strip(m.wears(1).paint("#2f6f86", 0.06), rail, -h, h, lift - 0.25, 0, rail.length);
  },
  *coaster(m, rail, { width = 1, spacing = 6, radius = 0.07 }, isOwned) {
    const line = (u, v) => { const ds = rail.marksIn(0, rail.length, 1), out = ds.map((d) => rail.put(rail.at(d), u, v)); return rail.closed ? out.slice(0, -1) : out; }, closed = rail.closed, h = width / 2;
    own(m, isOwned, "#c23b32", 0.4, 0.5);
    m.tube(line(-h, 0), radius, 8, { closed }).tube(line(h, 0), radius, 8, { closed }).tube(line(0, -0.45), radius * 2, 10, { closed });
    m.wears(1).paint("#d8dade", 0.45, 0.6);
    for (const d of rail.stops(1)) { const f = rail.at(d), low = rail.put(f, 0, -0.45); m.beam(rail.put(f, -h, 0), low, 0.06).beam(low, rail.put(f, h, 0), 0.06).beam(rail.put(f, -h, 0), rail.put(f, h, 0), 0.05); }
    for (const d of rail.stops(spacing)) { const top = rail.put(rail.at(d), 0, -0.45), low = rail.floorAt(top); if (top[1] - low > 0.3) m.round([top[0], low, top[2]], 0.16, top[1] - low, { sides: 10 }); }
  },
};
const hangs = (rail) => { const { line, knots, closed } = rail, all = knots.length > 1 ? knots.map((p, i) => (i === 0 ? 0 : i === knots.length - 1 && !closed ? line.length : line.project(p[0], rail.snaps ? (rail.ground(p[0], p[2]) ?? 0) + p[1] : p[1], p[2]).distance)) : [0, line.length]; return all.filter((d, i) => i === 0 || d > all[i - 1] + 1e-3); };
const droopOf = (a, b, stops, sag, withPoles) => (stops ? sag ?? withPoles : ((sag ?? 0.8) * hypot(...sub(b, a))) / 10);
function strung(m, rail, { poles = false, spacing = 6, wireSag, wireRadius }, isOwned, radius) {
  const stops = poles ? rail.stops(spacing) : null, out = [];
  if (stops) { own(m, isOwned, DARK_WOOD, 0.95); for (const d of stops) { const { p } = rail.at(d), low = rail.floorAt(p, 4); m.round([p[0], low - 0.1, p[2]], 0.05, p[1] - low + 0.15, { top: 0.04 }); } }
  m.wears(1).paint("#1b1c1e", 0.7);
  for (const [a, b] of rail.spans(stops ?? hangs(rail))) { const p = rail.at(a).p, q = rail.at(b).p, line = sagged(p, q, droopOf(p, q, stops, wireSag, 0.45), 16); m.tube(line, wireRadius ?? radius, 5); out.push(line); }
  return out;
}
function each(line, gap, put) { let left = gap / 2; for (let i = 1; i < line.length; i++) { const a = line[i - 1], way = sub(line[i], a), long = hypot(...way), u = unit(way); while (left < long) { put(add(a, u, left), u); left += gap; } left -= long; } }

export const SPLINES = [...Object.keys(LAY), "data-only", "scripted"];
export function splineShape(spec, options) { const steps = splineSteps(spec, options); for (;;) { const { done, value } = steps.next(); if (done) return value; } }
export function* splineSteps(spec, { ground = null, isOwned = false, script = null } = {}) {
  const { kind = "road", style } = spec;
  if (kind === "data-only") return null;
  if (!SPLINES.includes(kind)) throw new Error("there is no spline of the kind '" + kind + "'");
  if (style !== undefined && !STYLES[kind]?.includes(style)) throw new Error("a " + kind + " has no style '" + style + "'" + (STYLES[kind] ? "; it has " + STYLES[kind].join(", ") : ""));
  const rail = new Rail({ ...spec, kind }, ground), m = new Mould();
  if (kind === "scripted") {
    if (!script) throw new Error("a scripted spline needs its script");
    let section = script(rail);
    for (; section === null; section = script(rail)) yield;
    if (section?.positions) return { ...section, isBuilt: true };
    const { points, closed = true, holes = [], edges = null, capEnds = true } = section ?? {}, path = typeof points === "string" ? svgPath(points)[0] : null, ring = path ? path.points.map(([x, y]) => [x, -y]) : points?.map((p) => (Array.isArray(p) ? p : [p.x ?? p.u, p.y ?? p.v]));
    if (!(ring?.length > 1)) throw new Error("profile(ctx) gave back no points");
    const isRing = path ? path.closed || closed : closed, isBack = isRing && areaOf(ring) < 0, turnedRing = isBack ? [...ring].reverse() : ring, strips = isRing ? ring.length : ring.length - 1, styles = edges ? Array.from({ length: strips }, (_, j) => edges[isBack ? (2 * ring.length - 2 - j) % ring.length : j] ?? null) : null;
    yield* sweep(m.wears(0).paint("#ffffff", 0.9), rail, turnedRing, { closed: isRing, caps: isRing && capEnds && !rail.closed, styles, holes });
    for (const hole of holes) { const its = hole.map((p) => (Array.isArray(p) ? p : [p.x, p.y])); yield* sweep(m.wears(0).paint("#ffffff", 0.9), rail, areaOf(its) > 0 ? its.reverse() : its, { closed: true, caps: false }); }
  } else yield* LAY[kind](m, rail, spec, isOwned);
  yield;
  const shape = m.done(), { motion } = m;
  if (motion) {
    const n = shape.positions.length / 3, run = new Float32Array(n), next = Float32Array.from(shape.positions), beat = new Float32Array(n);
    for (const [from, to, by] of motion.runs) run.fill(by, from, to);
    for (const [from, corners] of motion.steps) { next.set(corners.flat(), 3 * from); beat.fill(motion.beat, from, from + 4); }
    shape.extra = { belt_run: { data: run, size: 1 }, belt_next: { data: next, size: 3 }, belt_beat: { data: beat, size: 1 } };
  }
  shape.reach = rail.line.points;
  return shape;
}

export function hullOf(points) {
  const many = floor(points.length / 3), p = (i) => [points[3 * i], points[3 * i + 1], points[3 * i + 2]], all = Array.from({ length: many }, (_, i) => p(i)), { min: low, max: high } = boxOf(points), slack = 1e-6 * (hypot(...sub(high, low)) || 1);
  const farthest = (measure) => all.reduce((best, point, i) => { const far = measure(point); return far > best[0] ? [far, i] : best; }, [slack, -1])[1], a = all.reduce((best, point, i) => (point[0] < all[best][0] ? i : best), 0), b = farthest((q) => hypot(...sub(q, all[a]))), way = b < 0 ? null : unit(sub(all[b], all[a])), c = b < 0 ? -1 : farthest((q) => hypot(...cross(sub(q, all[a]), way))), flat = c < 0 ? null : unit(cross(way, sub(all[c], all[a]))), d = c < 0 ? -1 : farthest((q) => abs(dot(sub(q, all[a]), flat)));
  if (d < 0) throw new Error("the points of a hull lie in one plane");
  const facet = (i, j, k) => { const n = unit(cross(sub(all[j], all[i]), sub(all[k], all[i]))); return { corners: [i, j, k], n, at: dot(n, all[i]) }; };
  let facets = dot(sub(all[d], all[a]), flat) < 0 ? [facet(a, b, c), facet(a, d, b), facet(b, d, c), facet(c, d, a)] : [facet(a, c, b), facet(a, b, d), facet(b, c, d), facet(c, a, d)];
  for (let i = 0; i < many; i++) {
    const seen = facets.filter(({ n, at }) => dot(n, all[i]) - at > slack);
    if (!seen.length) continue;
    const edges = new Set(seen.flatMap(({ corners: [x, y, z] }) => [x + " " + y, y + " " + z, z + " " + x]));
    facets = facets.filter((one) => !seen.includes(one));
    for (const edge of edges) { const [x, y] = edge.split(" ").map(Number); if (!edges.has(y + " " + x)) facets.push(facet(x, y, i)); }
  }
  return Uint32Array.from(facets.flatMap(({ corners }) => corners));
}
const turnFrom = (r) => (r === undefined || r === null ? [0, 0, 0, 1] : Array.isArray(r) ? (r.length === 4 ? r : eulerToQuat(r[1] ?? 0, r[0] ?? 0, r[2] ?? 0, [0, 0, 0, 1])) : typeof r === "number" ? eulerToQuat(r, 0, 0, [0, 0, 0, 1]) : r.w !== undefined ? [r.x ?? 0, r.y ?? 0, r.z ?? 0, r.w] : eulerToQuat(r.yaw ?? 0, r.pitch ?? 0, r.roll ?? 0, [0, 0, 0, 1]));
function pieceShape(one) {
  const given = one.positions ?? one.vertices ?? (one.kind === "hull" ? one.points : undefined);
  if (given) {
    const list = Array.from(given), positions = Float32Array.from(typeof list[0] === "number" ? list : list.flatMap(pointOf)), faces = one.indices ?? one.faces, indices = faces && Array.from(faces).flat();
    return { positions, indices: one.kind === "hull" ? hullOf(positions) : indices ? Uint32Array.from(indices) : Uint32Array.from({ length: positions.length / 3 }, (_, i) => i) };
  }
  if (one.kind === "heightfield") {
    const rows = one.heights ?? one.rows, count = rows.length, wide = rows[0].length, step = one.cellSize ?? one.spacing ?? 1, w = one.width ?? (wide - 1) * step, d = one.depth ?? (count - 1) * step, positions = new Float32Array(3 * count * wide), indices = [];
    for (let i = 0; i < count; i++) for (let j = 0; j < wide; j++) positions.set([(j / (wide - 1) - 0.5) * w, rows[i][j] ?? 0, (i / (count - 1) - 0.5) * d], 3 * (i * wide + j));
    for (let i = 0; i < count - 1; i++) for (let j = 0; j < wide - 1; j++) { const a = i * wide + j, corners = [a, a + 1, a + wide, a + wide + 1]; if (corners.some((k) => (rows[floor(k / wide)][k % wide] ?? null) === null)) continue; indices.push(a, a + wide, a + 1, a + 1, a + wide, a + wide + 1); }
    return { positions, indices: Uint32Array.from(indices) };
  }
  const shape = shapeOf(one), { box } = shape, mid = (box.min[1] + box.max[1]) / 2, positions = Float32Array.from(shape.positions);
  for (let i = 1; i < positions.length; i += 3) positions[i] -= mid;
  return { positions, indices: shape.indices };
}
export function solidOf(answer) {
  const positions = [], indices = [], spot = [0, 0, 0];
  for (const one of Array.isArray(answer) ? answer : [answer]) {
    if (one === null || one === undefined) continue;
    const its = pieceShape(one), at = pointOf(one.center ?? one.position ?? [0, 0, 0]), turn = turnFrom(one.rotation), first = positions.length / 3;
    for (let i = 0; i < its.positions.length; i += 3) { spun(turn, 0, its.positions[i], its.positions[i + 1], its.positions[i + 2], spot); positions.push(spot[0] + at[0], spot[1] + at[1], spot[2] + at[2]); }
    for (const k of its.indices) indices.push(first + k);
  }
  return { positions: Float32Array.from(positions), indices: Uint32Array.from(indices), isEmpty: indices.length === 0 };
}
