import { readLink } from "../world/travel.mjs";
import { sizeOf } from "../world/size.mjs";
import { turned, unturned } from "../world/turn.mjs";

const POSE = new Float64Array(7), CLOSE = 1e-6;

export function linkOf(row) {
  const { material, state, physics } = row.data, view = material?.view, link = view?.link ?? (physics?.trigger === true ? state?.link : undefined);
  return typeof link === "string" && readLink(link) !== null ? link : null;
}

export const isDoorPath = (path) => path === "state" || path === "state.link" || path === "material" || path.startsWith("material.view") || path === "physics" || path === "physics.trigger";

export function carried(p, from, to, isWay = false) {
  const at = unturned(from, 3, p[0] - (isWay ? 0 : from[0]), p[1] - (isWay ? 0 : from[1]), p[2] - (isWay ? 0 : from[2]), [0, 0, 0]), out = turned(to, 3, -at[0], at[1], -at[2], [0, 0, 0]);
  if (!isWay) for (let k = 0; k < 3; k++) out[k] += to[k];
  return out;
}

export function firstDoor(world, doors, from, way, most, skip) {
  let best = null;
  for (const row of doors) {
    if (!row.alive || row === skip || row.data.visible === false) continue;
    const box = sizeOf(world, row);
    if (box === null) continue;
    world.poseOf(row, POSE);
    const s = world.scaleOf(row), p = unturned(POSE, 3, from[0] - POSE[0], from[1] - POSE[1], from[2] - POSE[2], [0, 0, 0]), w = unturned(POSE, 3, way[0], way[1], way[2], [0, 0, 0]);
    if (Math.abs(w[2]) < 1e-9 || (row.data.material?.view?.oneWay === true && w[2] < 0)) continue;
    const t = (((box.min[2] + box.max[2]) / 2) * s.z - p[2]) / w[2], x = p[0] + w[0] * t, y = p[1] + w[1] * t;
    if (t < CLOSE || t > (best?.distance ?? most) || x < box.min[0] * s.x || x > box.max[0] * s.x || y < box.min[1] * s.y || y > box.max[1] * s.y) continue;
    best = { row, distance: t, normal: turned(POSE, 3, 0, 0, w[2] > 0 ? -1 : 1, [0, 0, 0]) };
  }
  return best;
}

export function beyond(world, gate, link, depth) {
  const to = readLink(link), stop = (verdict, message) => ({ verdict, message });
  if (to.world !== null && to.world !== world.site.id) return stop("unheld", `the door leads to ${to.world}, a world that is not held here`);
  const place = to.place ?? gate.place;
  if (!world.hasPlace(place)) return stop("unheld", `there is no place called ${place}`);
  if (depth <= 0) return stop("through-spent", "the ray has gone through as many doors as it may");
  world.layPlace(place);
  const name = world.travel.exitOf(gate, place), found = name === null ? null : world.named(name, place), exit = found !== null && found.place === place ? found : null;
  if (exit === null) return stop("no-exit", to.exit === null ? `no gate in ${place} leads back to ${gate.name}` : `there is no gate ${to.exit} in ${place}`);
  const near = new Float64Array(7), far = new Float64Array(7);
  world.poseOf(gate, near); world.poseOf(exit, far);
  return { place, exit, near, far };
}
