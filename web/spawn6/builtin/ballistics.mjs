export function elevation(speed, g, distance, rise) {
  if (!(g > 0)) return distance === 0 && rise === 0 ? 0 : Math.atan2(rise, distance);
  const s2 = speed * speed;
  if (distance < 1e-9) return rise <= s2 / (2 * g) ? (rise >= 0 ? Math.PI / 2 : -Math.PI / 2) : null;
  const under = s2 * s2 - g * (g * distance * distance + 2 * rise * s2);
  return under < 0 ? null : Math.atan2(s2 - Math.sqrt(under), g * distance);
}

function timeTo(x, y, z, speed, g) {
  const d2 = x * x + y * y + z * z;
  if (!(g > 0)) return speed > 0 ? Math.sqrt(d2) / speed : null;
  const a = (g * g) / 4, b = g * y - speed * speed, under = b * b - 4 * a * d2;
  if (under < 0 || b > 0) return null;
  return Math.sqrt((2 * d2) / (-b + Math.sqrt(under)));
}

export function solveShot(from, to, speed, g, lead = null) {
  const x = to.x - from.x, y = to.y - from.y, z = to.z - from.z, lx = lead?.x ?? 0, ly = lead?.y ?? 0, lz = lead?.z ?? 0;
  let time = timeTo(x, y, z, speed, g);
  if (time === null) return null;
  if (lx || ly || lz) {
    let settled = false;
    for (let i = 0; i < 40 && !settled; i++) {
      const next = timeTo(x + lx * time, y + ly * time, z + lz * time, speed, g);
      if (next === null) return null;
      settled = Math.abs(next - time) < 1e-7;
      time = next;
    }
    if (!settled) return null;
  }
  if (time < 1e-9) return { vel: { x: 0, y: 0, z: 0 }, time: 0 };
  return { vel: { x: x / time + lx, y: y / time + ly + (g * time) / 2, z: z / time + lz }, time };
}
