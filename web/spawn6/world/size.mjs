import { shapeOf } from "../draw/shapes.mjs";
import { turned } from "./turn.mjs";

const BOXES = new Map(), HELD = 512, POSE = new Float64Array(7), AT = new Float64Array(3);
const box = (w, h, d) => ({ min: [-w / 2, 0, -d / 2], max: [w / 2, h, d / 2] });

export function shapeBox(p) {
  if (!p) return null;
  const s = p.size;
  if (Array.isArray(s)) return box(s[0], s[1], s[2] ?? s[0]);
  if (s && typeof s === "object") return box(s.x ?? s.width ?? 1, s.y ?? s.height ?? 1, s.z ?? s.depth ?? 1);
  if (p.kind === undefined || p.kind === "scripted" || p.kind === "custom") return box(p.width ?? 1, p.height ?? 1, p.depth ?? p.width ?? 1);
  const key = JSON.stringify(p);
  let known = BOXES.get(key);
  if (known === undefined) {
    if (BOXES.size >= HELD) BOXES.delete(BOXES.keys().next().value);
    BOXES.set(key, (known = shapeOf(p)?.box ?? box(1, 1, 1)));
  }
  return known;
}

export function sizeOf(world, row) {
  const drawn = world.ports.draw?.bounds?.(row);
  if (drawn) return drawn;
  const { data } = row, model = data.model && world.asset(typeof data.model === "string" ? data.model : data.model.url ?? data.model.ref)?.bounds, laid = data.layout?.box;
  if (laid) return Array.isArray(laid) ? box(laid[0], laid[1], laid[2]) : box(laid.width ?? laid.x ?? 1, laid.height ?? laid.y ?? 1, laid.depth ?? laid.z ?? 1);
  if (model) { const y = model.min[1], cx = (model.min[0] + model.max[0]) / 2, cz = (model.min[2] + model.max[2]) / 2; return { min: [model.min[0] - cx, 0, model.min[2] - cz], max: [model.max[0] - cx, model.max[1] - y, model.max[2] - cz] }; }
  if (data.primitive) return shapeBox(data.primitive);
  const p = data.physics;
  if (p && typeof p === "object" && (p.height !== undefined || p.radius !== undefined)) return box(2 * (p.radius ?? 0.3), p.height ?? 1.8, 2 * (p.radius ?? 0.3));
  return row.kind === "player" ? box(0.6, 1.8, 0.6) : null;
}

export function boundsOf(world, row) {
  const own = sizeOf(world, row);
  if (own === null) return null;
  world.poseOf(row, POSE, world.drawnMode);
  const s = world.scaleOf(row), scale = [s.x, s.y, s.z], half = [0, 1, 2].map((i) => ((own.max[i] - own.min[i]) / 2) * Math.abs(scale[i])), mid = [0, 1, 2].map((i) => ((own.max[i] + own.min[i]) / 2) * scale[i]);
  turned(POSE, 3, mid[0], mid[1], mid[2], AT);
  const c = [POSE[0] + AT[0], POSE[1] + AT[1], POSE[2] + AT[2]], reach = [0, 0, 0];
  for (let i = 0; i < 3; i++) { turned(POSE, 3, i === 0 ? half[0] : 0, i === 1 ? half[1] : 0, i === 2 ? half[2] : 0, AT); for (let k = 0; k < 3; k++) reach[k] += Math.abs(AT[k]); }
  const v = (a) => ({ x: a[0], y: a[1], z: a[2] });
  const out = { min: v(c.map((x, i) => x - reach[i])), max: v(c.map((x, i) => x + reach[i])), size: v(reach.map((x) => 2 * x)), center: v(c), obb: { center: v(c), halfExtents: v(half), rotation: { x: POSE[3], y: POSE[4], z: POSE[5], w: POSE[6] } } };
  if (world.ports.draw?.bounds && row.data.model && !world.ports.draw.bounds(row)) out.geometryPending = true;
  return out;
}
