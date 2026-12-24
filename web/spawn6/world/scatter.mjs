import { hashOf, mixed } from "./value.mjs";
import { createPath } from "../builtin/path.mjs";

function areaOf(bounds, ground) {
  const b = bounds ?? { shape: "circle", radius: 10 };
  if (b.shape === "circle") return { half: [b.radius, b.radius], edge: (x, z) => b.radius - Math.hypot(x, z) };
  if (b.shape === "rectangle") return { half: [b.width / 2, b.depth / 2], edge: (x, z) => Math.min(b.width / 2 - Math.abs(x), b.depth / 2 - Math.abs(z)) };
  if (b.shape === "ring") return { half: [b.outerRadius, b.outerRadius], edge: (x, z) => { const r = Math.hypot(x, z); return Math.min(r - b.innerRadius, b.outerRadius - r); } };
  const reach = (points, more) => [Math.max(...points.map((p) => Math.abs(p[0]))) + more, Math.max(...points.map((p) => Math.abs(p[1]))) + more];
  if (b.shape === "path") { const line = createPath(b.points); return { half: reach(b.points, b.width / 2), edge: (x, z) => b.width / 2 - line.distance(x, z) }; }
  if (b.shape === "polygon") {
    const line = createPath(b.points, { closed: true });
    return { half: reach(b.points, 0), edge: (x, z) => {
      let inside = false;
      for (let i = 0, j = b.points.length - 1; i < b.points.length; j = i++) {
        const [ax, az] = b.points[i], [bx, bz] = b.points[j];
        if (az > z !== bz > z && x < ((bx - ax) * (z - az)) / (bz - az) + ax) inside = !inside;
      }
      return inside ? line.distance(x, z) : -1;
    } };
  }
  if (b.shape === "field") return { half: [100, 100], edge: (x, z, wx, wz) => ground.read(b.field, wx, wz) - (b.threshold ?? 0.5) };
  throw new Error(`scatter: no bounds of shape ${b.shape}`);
}

export function scatterOf(spec, ground, pose) {
  const seed = typeof spec.seed === "string" ? hashOf(spec.seed) : (spec.seed ?? 0) | 0, area = areaOf(spec.bounds, ground), how = spec.sampling ?? { strategy: "random" };
  let drawn = 0;
  const roll = () => mixed(seed, drawn++, 0x5ca7) / 4294967296;
  const templates = spec.templates ?? [], total = templates.reduce((sum, t) => sum + (t.weight ?? 1), 0), want = Math.max(0, spec.count ?? 0);
  const c = Math.cos(pose.yaw), s = Math.sin(pose.yaw), out = { count: 0, which: new Uint16Array(want), pose: new Float32Array(want * 5) };
  if (templates.length === 0) return out;
  const [hx, hz] = area.half, size = spec.variation?.scale ?? [1, 1], turn = spec.variation?.yaw ?? [0, 360], filter = spec.filter, level = typeof spec.surface === "object" && spec.surface !== null && spec.surface.y !== undefined ? spec.surface.y : null;
  const near = how.strategy === "poisson" ? how.minDistance : 0, taken = new Map(), normal = { x: 0, y: 1, z: 0 };
  const tooNear = (x, z) => {
    const i = Math.floor(x / near), k = Math.floor(z / near);
    for (let a = i - 1; a <= i + 1; a++) for (let b = k - 1; b <= k + 1; b++) for (const p of taken.get(`${a},${b}`) ?? []) if (Math.hypot(p[0] - x, p[1] - z) < near) return true;
    const key = `${i},${k}`;
    if (!taken.has(key)) taken.set(key, []);
    taken.get(key).push([x, z]);
    return false;
  };
  const middles = how.strategy === "clustered" ? Array.from({ length: how.clusters }, () => [(roll() * 2 - 1) * hx, (roll() * 2 - 1) * hz]) : null;
  const wide = how.strategy === "grid" ? Math.max(1, Math.floor((2 * hx) / how.spacing) + 1) : 0;
  const tries = how.strategy === "grid" ? wide * (Math.floor((2 * hz) / how.spacing) + 1) : want * 12;
  for (let n = 0; n < tries && out.count < want; n++) {
    let x, z;
    if (how.strategy === "grid") {
      const j = (how.jitter ?? 0) * how.spacing;
      x = -hx + (n % wide) * how.spacing + (roll() - 0.5) * j; z = -hz + Math.floor(n / wide) * how.spacing + (roll() - 0.5) * j;
    } else if (middles !== null) {
      const m = middles[Math.floor(roll() * middles.length)], a = roll() * Math.PI * 2, r = Math.sqrt(roll()) * how.radius;
      x = m[0] + Math.cos(a) * r; z = m[1] + Math.sin(a) * r;
    } else { x = (roll() * 2 - 1) * hx; z = (roll() * 2 - 1) * hz; }
    const wx = pose.x + x * c + z * s, wz = pose.z - x * s + z * c, edge = area.edge(x, z, wx, wz);
    const pick = roll() * total, yaw = turn[0] + (turn[1] - turn[0]) * roll(), scale = size[0] + (size[1] - size[0]) * roll();
    if (edge < 0 || (how.strategy === "edge" && edge > (how.band ?? 2)) || (near > 0 && tooNear(x, z))) continue;
    const h = level === null ? ground.heightAt(wx, wz) : level;
    if (h === null && ground.kind !== "off") continue;
    if (level === null && ground.kind !== "off") {
      if (ground.kind === "heightmap" && ground.clearsScatter(wx, wz)) continue;
      if (filter?.avoidStructures !== false && ground.isBuilt?.(wx, wz)) continue;
      if (filter) {
        const up = Math.min(1, ground.normalAt(wx, wz, normal)?.y ?? 1), slope = Math.max(filter.maxSlope ?? 0, filter.minSlope ?? 0) <= 1 ? 1 - up : (Math.acos(up) * 180) / Math.PI;
        if (slope > (filter.maxSlope ?? 90) || slope < (filter.minSlope ?? 0)) continue;
        if (filter.materials && !filter.materials.includes(ground.dominantAt(wx, wz))) continue;
      }
    }
    let left = pick, which = 0;
    while (which < templates.length - 1 && (left -= templates[which].weight ?? 1) >= 0) which++;
    const at = out.count * 5;
    out.which[out.count] = which;
    out.pose[at] = x; out.pose[at + 1] = (h ?? pose.y) - pose.y; out.pose[at + 2] = z; out.pose[at + 3] = yaw; out.pose[at + 4] = scale;
    out.count++;
  }
  return out;
}
