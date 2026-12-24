import { desk, room as numbers, boxOf } from "./engine.mjs";

const PACE = 0.5, STRAIGHT = Math.cos((1.5 * Math.PI) / 180), THICK = 0.1, OVER = 0.004;

function spansOf(line) {
  const out = [], count = Math.max(1, Math.ceil(line.length / PACE)), at = (i) => line.sample(Math.min(line.length - (line.closed ? 1e-6 : 0), (line.length * i) / count));
  let from = at(0), last = from;
  for (let i = 1; i <= count; i++) {
    const next = at(i), a = from.tangent, b = next.tangent;
    if (last !== from && a.x * b.x + a.y * b.y + a.z * b.z < STRAIGHT) { out.push([from, last]); from = last; }
    last = next;
  }
  out.push([from, last]);
  return out;
}

export function dropBelts(room, entry) {
  for (const { body, part } of entry.belts ?? []) { room.partOwner[part - 1] = undefined; desk.engine.yard_body_drop(room.yard, body); }
  entry.belts = null;
}

export function layBelts(room, entry) {
  dropBelts(room, entry);
  const { row, spec } = entry, spline = row.data.spline, speed = spline?.beltSpeed ?? 0;
  if (speed === 0) return;
  if (spline.kind !== "conveyor") throw new Error(`beltSpeed belongs to a spline of kind "conveyor", not ${JSON.stringify(spline.kind)}`);
  const line = room.world.lineOf(row.id, row.place);
  if (line === null || line.length < 1e-6) return;
  const { engine } = desk, half = (Array.isArray(spline.width) ? spline.width[0] : spline.width ?? 1) / 2, first = line.sample(0).position, low = room.land.ground?.heightAt?.(first.x, first.z) ?? 0, lift = (first.y - low < 0.2 ? spline.height ?? 0.8 : 0) + OVER - THICK / 2;
  entry.belts = [];
  for (const [a, b] of spansOf(line)) {
    const p = a.position, q = b.position, way = [q.x - p.x, q.y - p.y, q.z - p.z], long = Math.hypot(...way);
    if (long < 1e-6) continue;
    const { rotation: r, normal: u } = line.sample((a.distance + (b.distance < a.distance ? line.length : b.distance)) / 2), n = numbers();
    n[0] = (p.x + q.x) / 2 + u.x * lift; n[1] = (p.y + q.y) / 2 + u.y * lift; n[2] = (p.z + q.z) / 2 + u.z * lift; n[3] = r.x; n[4] = r.y; n[5] = r.z; n[6] = r.w;
    const body = engine.yard_body(room.yard, 0), m = numbers();
    m.fill(0, 0, 11); m[6] = 1; m[7] = spec.friction ?? 0.8;
    const part = engine.yard_part(room.yard, body, boxOf(half, THICK / 2, long / 2), entry.layer, false), f = numbers();
    room.partOwner[part - 1] = entry;
    f.fill(0, 0, 7); f[2] = 1; f[6] = -speed;
    engine.yard_body_facts(room.yard, body, 0);
    entry.belts.push({ body, part });
  }
}
