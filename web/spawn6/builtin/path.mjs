const BLOCK = 16;
const point = (p) => (Array.isArray(p) ? (p.length > 2 ? [p[0], p[1], p[2]] : [p[0], 0, p[1]]) : [p.x, p.y ?? 0, p.z]);

function smoothed(points, closed) {
  const out = [], n = points.length, last = closed ? n : n - 1;
  const at = (i) => (closed ? points[(i + n) % n] : points[Math.max(0, Math.min(n - 1, i))]);
  for (let i = 0; i < last; i++) {
    const a = at(i - 1), b = at(i), c = at(i + 1), d = at(i + 2), steps = 12;
    for (let k = 0; k < steps; k++) {
      const t = k / steps, t2 = t * t, t3 = t2 * t;
      out.push([0, 1, 2].map((m) => 0.5 * (2 * b[m] + (c[m] - a[m]) * t + (2 * a[m] - 5 * b[m] + 4 * c[m] - d[m]) * t2 + (3 * b[m] - a[m] - 3 * c[m] + d[m]) * t3)));
    }
  }
  if (!closed) out.push(points[n - 1]);
  return out;
}

export function createPath(points, { closed = false, smooth = false, spacing = 2 } = {}) {
  let line = points.map(point);
  if (line.length === 0) throw new Error("createPath needs at least one point");
  if (smooth && line.length > 2) line = smoothed(line, closed);
  if (closed && line.length > 1) line = [...line, line[0]];
  const far = [0];
  for (let i = 1; i < line.length; i++) far.push(far[i - 1] + Math.hypot(line[i][0] - line[i - 1][0], line[i][2] - line[i - 1][2]));
  const length = far[far.length - 1];
  if (smooth && spacing > 0 && length > spacing) {
    const n = Math.max(1, Math.round(length / spacing)), even = [];
    let i = 0;
    for (let k = 0; k <= n; k++) {
      const s = (length * k) / n;
      while (i < far.length - 2 && far[i + 1] < s) i++;
      const t = (s - far[i]) / (far[i + 1] - far[i] || 1), a = line[i], b = line[i + 1];
      even.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
    }
    if (closed) even[n] = even[0];
    line = even;
  }
  const arc = new Float64Array(line.length);
  for (let i = 1; i < line.length; i++) arc[i] = arc[i - 1] + Math.hypot(line[i][0] - line[i - 1][0], line[i][2] - line[i - 1][2]);
  const total = arc[line.length - 1], segments = line.length - 1, blocks = [];
  for (let from = 0; from < Math.max(1, segments); from += BLOCK) {
    const to = Math.min(segments, from + BLOCK), box = [Infinity, Infinity, -Infinity, -Infinity];
    for (let i = from; i <= to; i++) {
      box[0] = Math.min(box[0], line[i][0]); box[1] = Math.min(box[1], line[i][2]); box[2] = Math.max(box[2], line[i][0]); box[3] = Math.max(box[3], line[i][2]);
    }
    blocks.push({ from, to, box });
  }
  const best = { d: Infinity, i: 0, t: 0 };
  const seek = (x, z, within) => {
    best.d = within * within;
    best.i = -1;
    if (segments === 0) {
      const d = (line[0][0] - x) ** 2 + (line[0][2] - z) ** 2;
      if (d <= best.d) { best.d = d; best.i = 0; best.t = 0; }
    }
    for (const { from, to, box } of blocks) {
      const bx = Math.max(box[0] - x, 0, x - box[2]), bz = Math.max(box[1] - z, 0, z - box[3]);
      if (bx * bx + bz * bz > best.d) continue;
      for (let i = from; i < to; i++) {
        const a = line[i], b = line[i + 1], ux = b[0] - a[0], uz = b[2] - a[2];
        const t = Math.max(0, Math.min(1, ((x - a[0]) * ux + (z - a[2]) * uz) / (ux * ux + uz * uz || 1)));
        const d = (a[0] + ux * t - x) ** 2 + (a[2] + uz * t - z) ** 2;
        if (d < best.d || (d === best.d && best.i < 0)) { best.d = d; best.i = i; best.t = t; }
      }
    }
    return best.i >= 0;
  };
  const tangent = (i) => {
    if (segments === 0) return [0, 0];
    const a = line[i], b = line[i + 1], n = Math.hypot(b[0] - a[0], b[2] - a[2]) || 1;
    return [(b[0] - a[0]) / n, (b[2] - a[2]) / n];
  };
  const spot = (i, t) => {
    const a = line[i], b = line[Math.min(segments, i + 1)], [tx, tz] = tangent(Math.min(i, Math.max(0, segments - 1)));
    return { x: a[0] + (b[0] - a[0]) * t, y: a[1] + (b[1] - a[1]) * t, z: a[2] + (b[2] - a[2]) * t, tx, tz };
  };
  return Object.freeze({
    points: Object.freeze(line.map((p) => Object.freeze([p[0], p[2]]))),
    closed,
    length: total,
    distance: (x, z, within = Infinity) => (seek(x, z, within) ? Math.sqrt(best.d) : Infinity),
    nearest(x, z, within = Infinity) {
      if (!seek(x, z, within)) return null;
      const { i, t, d } = best, { tx, tz, ...at } = spot(i, t), arcLength = segments === 0 ? 0 : arc[i] + (arc[i + 1] - arc[i]) * t;
      return { ...at, distance: Math.sqrt(d), arcLength, t: total > 0 ? arcLength / total : 0, segmentIndex: i, tx, tz };
    },
    at(arcLength) {
      if (segments === 0) return spot(0, 0);
      const s = closed ? ((arcLength % total) + total) % total : Math.max(0, Math.min(total, arcLength));
      let low = 0, high = segments - 1;
      while (low < high) {
        const mid = (low + high + 1) >> 1;
        if (arc[mid] <= s) low = mid; else high = mid - 1;
      }
      return spot(low, (s - arc[low]) / (arc[low + 1] - arc[low] || 1));
    },
  });
}
