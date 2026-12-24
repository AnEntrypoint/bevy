import { createPath } from "../builtin/path.mjs";
import { hashOf, mixed } from "./value.mjs";

const REGION = 64;
const within = (list, cells) => list === undefined || list.includes(cells);

export function anchorsIn(one, rx, rz, topOf) {
  const { placement: how } = one, seed = hashOf(`${one.id}${how.seedOffset ?? ""}`), out = [];
  let drawn = 0;
  const roll = () => mixed(mixed(seed, rx, rz), drawn++, 0x51ed) / 4294967296, x0 = rx * REGION, z0 = rz * REGION;
  const near = how.minSpacing ?? 0;
  const put = (x, z) => {
    if (near > 0 && out.some((p) => Math.hypot(p[0] - x, p[2] - z) < near)) return;
    const top = topOf(x, z);
    if (top !== null && within(how.validSurfaceMaterials, top.id)) out.push([x, top.y + 1, z]);
  };
  if (how.kind === "scatter") {
    const inner = Math.max(1, REGION - near), want = how.density * REGION * REGION, count = Math.floor(want) + (roll() < want % 1 ? 1 : 0);
    for (let i = 0; i < count; i++) put(x0 + Math.floor(near / 2 + roll() * inner), z0 + Math.floor(near / 2 + roll() * inner));
  } else if (how.kind === "grid") {
    const wide = how.spacing, j = how.jitter ?? 0;
    for (let a = Math.ceil(x0 / wide); a * wide < x0 + REGION; a++) for (let b = Math.ceil(z0 / wide); b * wide < z0 + REGION; b++) {
      const dx = (roll() * 2 - 1) * j, dz = (roll() * 2 - 1) * j;
      if (roll() < (how.probability ?? 1)) put(Math.round(a * wide + dx), Math.round(b * wide + dz));
    }
  } else if (how.kind === "cluster") {
    const want = how.clustersPerRegion, count = Math.floor(want) + (roll() < want % 1 ? 1 : 0), its = how.itemsPerCluster, [low, high] = Array.isArray(its) ? its : [its, its];
    for (let c = 0; c < count; c++) {
      const cx = x0 + roll() * REGION, cz = z0 + roll() * REGION, items = low + Math.floor(roll() * (high - low + 1));
      for (let i = 0; i < items; i++) { const a = roll() * Math.PI * 2, r = Math.sqrt(roll()) * how.clusterRadius; put(Math.floor(cx + Math.cos(a) * r), Math.floor(cz + Math.sin(a) * r)); }
    }
  } else throw new Error(`no placement of kind ${how.kind}`);
  return out;
}

export class Strewn {
  constructor(list, topOf, lay) {
    this.list = list.map((one) => {
      let reach = 0;
      for (const [x, , z] of one.data.voxels) reach = Math.max(reach, Math.abs(x), Math.abs(z));
      return { ...one, reach: reach + (one.placement.kind === "cluster" ? one.placement.clusterRadius : one.placement.kind === "grid" ? one.placement.jitter ?? 0 : 0) + 1, made: new Set() };
    });
    this.topOf = topOf;
    this.lay = lay;
  }

  around(x0, z0, x1, z1) {
    for (const one of this.list) for (let rx = Math.floor((x0 - one.reach) / REGION); rx <= Math.floor((x1 + one.reach) / REGION); rx++) for (let rz = Math.floor((z0 - one.reach) / REGION); rz <= Math.floor((z1 + one.reach) / REGION); rz++) {
      const key = `${rx},${rz}`;
      if (one.made.has(key)) continue;
      one.made.add(key);
      for (const p of anchorsIn(one, rx, rz, this.topOf)) this.lay(one, p);
    }
  }
}

const NEED = { flatten: ["center"], clear: ["center"], pond: ["center"], river: ["points", "width"], path: ["points", "width"], structure: ["feetPosition"] };
const point = (p) => (Array.isArray(p) ? { x: p[0], y: p.length > 2 ? p[1] : undefined, z: p[p.length - 1] } : p);

function area(mark) {
  const { shape } = mark, c = point(mark.center), kind = shape?.shape ?? shape?.kind ?? (typeof shape === "string" ? shape : null), its = typeof shape === "object" && shape !== null ? shape : mark, w = its.width ?? its.size?.x, d = its.depth ?? its.size?.z ?? w, radius = its.radius ?? mark.radius;
  if (kind === "rectangle" || kind === "box" || (kind === null && radius === undefined && w !== undefined)) return { c, kind: "box", hx: w / 2, hz: d / 2, far: (x, z) => Math.max(Math.abs(x - c.x) - w / 2, Math.abs(z - c.z) - d / 2) };
  if (radius === undefined) throw new Error("the mark needs a radius, or a width and a depth");
  return { c, kind: kind === "sphere" ? "sphere" : "circle", radius, hx: radius, hz: radius, far: (x, z) => Math.hypot(x - c.x, z - c.z) - radius };
}

export function markOf(mark, { size, baseOf, topNear, liquid, dataOf, range }) {
  const need = NEED[mark.kind];
  if (!need) throw new Error(`no voxel mark of kind ${mark.kind}`);
  for (const name of need) if (mark[name] === undefined) throw new Error(`the ${mark.kind} mark needs ${name}`);
  const box = (x0, z0, x1, z1, at, y0 = range.min, y1 = range.max) => ({ kind: mark.kind, box: [x0, y0, z0, x1, y1, z1], at });
  if (mark.kind === "structure") {
    const feet = point(mark.feetPosition), data = dataOf(mark.generator ? { kind: "builder", source: mark.generator } : mark.template), foot = [Math.floor(feet.x / size), Math.round((topNear(feet.x, feet.z, feet.y ?? 0) ?? feet.y ?? 0) / size), Math.floor(feet.z / size)], cells = new Map(), lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    for (const [x, y, z, i] of data.voxels) { const p = [foot[0] + x, foot[1] + y, foot[2] + z]; cells.set(p.join(), i < 0 ? null : data.palette[i]); for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], p[k]); hi[k] = Math.max(hi[k], p[k]); } }
    const fill = mark.flattenBelow ? baseOf(foot[0], foot[1] - 1, foot[2]) : null;
    return { ...box(lo[0] * size, lo[2] * size, (hi[0] + 1) * size, (hi[2] + 1) * size, (x, y, z, id, i, j, k) => { const own = cells.get(`${i},${j},${k}`); return own !== undefined ? own : fill !== null && j < foot[1] && id === null ? fill : id; }, fill === null ? lo[1] * size : range.min, (hi[1] + 1) * size), isBuilt: true };
  }
  if (mark.kind === "path" || mark.kind === "river") {
    const points = mark.points.map(point), flat = points.map((p) => [p.x, topNear(p.x, p.z, p.y ?? 0) ?? p.y ?? 0, p.z]), line = createPath(flat, { closed: mark.closed ?? false, smooth: points.length > 2 }), half = mark.width / 2, xs = flat.map((p) => p[0]), zs = flat.map((p) => p[2]), more = half * 2 + 2;
    const edge = [Math.min(...xs) - more, Math.min(...zs) - more, Math.max(...xs) + more, Math.max(...zs) + more], depth = mark.depth ?? 2;
    if (mark.kind === "path") return box(...edge, (x, y, z, id, i, j, k) => (id !== null && line.distance(x, z, half) <= half && baseOf(i, j + 1, k) === null ? mark.material ?? id : id));
    let low = Infinity;
    for (const p of flat) p[1] = low = Math.min(low, p[1]);
    const run = createPath(flat, { closed: mark.closed ?? false, smooth: points.length > 2 }), wet = liquid(mark);
    return box(...edge, (x, y, z, id) => { const n = run.nearest(x, z, half); if (n === null) return id; const level = n.y - size * 0.5; return y > level + 3 ? id : y > level ? null : y > level - Math.max(size, depth * (1 - (n.distance / half) ** 2)) ? wet : id; });
  }
  const its = area(mark), level = topNear(its.c.x, its.c.z, its.c.y ?? 0) ?? its.c.y ?? 0, edge = [its.c.x - its.hx, its.c.z - its.hz, its.c.x + its.hx, its.c.z + its.hz];
  if (mark.kind === "clear") {
    if (its.kind === "sphere") return box(...edge, (x, y, z, id) => (Math.hypot(x - its.c.x, y - (its.c.y ?? level), z - its.c.z) <= its.radius ? null : id));
    const high = mark.height ?? mark.shape?.height ?? 8;
    return box(...edge, (x, y, z, id) => (y > level && y < level + high && its.far(x, z) <= 0 ? null : id));
  }
  if (mark.kind === "flatten") {
    const own = mark.material ?? baseOf(Math.floor(its.c.x / size), Math.round(level / size) - 1, Math.floor(its.c.z / size));
    return box(...edge, (x, y, z, id) => (its.far(x, z) > 0 ? id : y > level ? null : y > level - size ? own : id ?? own));
  }
  const depth = mark.depth ?? 3, wet = liquid(mark);
  return box(...edge, (x, y, z, id) => { const d = -its.far(x, z); if (d < 0) return id; if (y > level) return y < level + 4 ? null : id; return y > level - Math.max(size, depth * Math.min(1, d / Math.max(1, Math.min(its.hx, its.hz) * 0.6))) ? wet : id; });
}
