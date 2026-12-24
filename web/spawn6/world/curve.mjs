const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (v) => { const n = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / n, v[1] / n, v[2] / n]; };
const vec = (v) => ({ x: v[0], y: v[1], z: v[2] });

function catmull(p, closed, steps) {
  const n = p.length, spans = closed ? n : n - 1, out = [];
  const at = (i) => (closed ? p[(i + n) % n] : p[Math.max(0, Math.min(n - 1, i))]);
  for (let i = 0; i < spans; i++) {
    const a = at(i - 1), b = at(i), c = at(i + 1), d = at(i + 2);
    const ab = Math.sqrt(Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2])) || 1e-3, bc = Math.sqrt(Math.hypot(c[0] - b[0], c[1] - b[1], c[2] - b[2])) || 1e-3, cd = Math.sqrt(Math.hypot(d[0] - c[0], d[1] - c[1], d[2] - c[2])) || 1e-3;
    const m = [0, 0, 0], q = [0, 0, 0];
    for (let k = 0; k < 3; k++) {
      m[k] = bc * ((b[k] - a[k]) / ab - (c[k] - a[k]) / (ab + bc) + (c[k] - b[k]) / bc);
      q[k] = bc * ((c[k] - b[k]) / bc - (d[k] - b[k]) / (bc + cd) + (d[k] - c[k]) / cd);
    }
    for (let j = 0; j < steps; j++) {
      const t = j / steps, t2 = t * t, t3 = t2 * t;
      out.push([0, 1, 2].map((k) => (2 * t3 - 3 * t2 + 1) * b[k] + (t3 - 2 * t2 + t) * m[k] + (3 * t2 - 2 * t3) * c[k] + (t3 - t2) * q[k]));
    }
  }
  if (!closed) out.push(p[n - 1]);
  return out;
}

const bezier = ({ from, c1, c2, to }, steps) => Array.from({ length: steps + 1 }, (_, i) => {
  const t = i / steps, r = 1 - t;
  return [0, 1, 2].map((k) => r * r * r * from[k] + 3 * r * r * t * c1[k] + 3 * r * t * t * c2[k] + t * t * t * to[k]);
});

export class Line {
  constructor({ points = [], beziers = null, closed = false, corners = "smooth", samples = "auto", up = [0, 1, 0], tangentAxis = "z", bends = corners !== "hard" }) {
    const steps = samples === "auto" ? 16 : Math.max(1, Math.round(samples / Math.max(1, points.length - 1)));
    let line = beziers?.length ? beziers.flatMap((b, i) => (i === 0 ? bezier(b, steps) : bezier(b, steps).slice(1))) : corners === "hard" || points.length < 3 ? [...points] : catmull(points, closed, steps);
    if (closed && line.length > 1) line.push(line[0]);
    line = line.filter((p, i) => i === 0 || Math.hypot(p[0] - line[i - 1][0], p[1] - line[i - 1][1], p[2] - line[i - 1][2]) > 1e-9);
    this.points = line;
    this.closed = closed;
    this.bends = bends;
    this.up = unit(up);
    this.axis = tangentAxis;
    this.far = new Float64Array(line.length);
    for (let i = 1; i < line.length; i++) this.far[i] = this.far[i - 1] + Math.hypot(line[i][0] - line[i - 1][0], line[i][1] - line[i - 1][1], line[i][2] - line[i - 1][2]);
    this.length = line.length > 0 ? this.far[line.length - 1] : 0;
  }

  spanAt(s) {
    let low = 0, high = this.points.length - 2;
    while (low < high) {
      const mid = (low + high + 1) >> 1;
      if (this.far[mid] <= s) low = mid; else high = mid - 1;
    }
    return low;
  }

  way(i) {
    const last = this.points.length - 1, a = this.points[Math.max(0, i - 1)], b = this.points[Math.min(last, i + 1)];
    if (this.closed && (i === 0 || i === last)) {
      const p = this.points[last - 1], q = this.points[1];
      return unit([q[0] - p[0], q[1] - p[1], q[2] - p[2]]);
    }
    return unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
  }

  sample(at, axis = this.axis) {
    if (this.points.length < 2) return null;
    const s = this.closed ? ((at % this.length) + this.length) % this.length : Math.max(0, Math.min(this.length, at)), i = this.spanAt(s);
    const t = (s - this.far[i]) / (this.far[i + 1] - this.far[i] || 1), a = this.points[i], b = this.points[i + 1];
    const u = this.bends ? this.way(i) : unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]), v = this.bends ? this.way(i + 1) : u;
    const tangent = unit([u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t, u[2] + (v[2] - u[2]) * t]);
    let lateral = cross(tangent, this.up);
    lateral = Math.hypot(...lateral) < 1e-6 ? [1, 0, 0] : unit(lateral);
    const normal = unit(cross(lateral, tangent));
    const [x, y, z] = axis === "x" ? [tangent, normal, cross(tangent, normal)] : [lateral, normal, [-tangent[0], -tangent[1], -tangent[2]]];
    return {
      position: { x: a[0] + (b[0] - a[0]) * t, y: a[1] + (b[1] - a[1]) * t, z: a[2] + (b[2] - a[2]) * t },
      tangent: vec(tangent), normal: vec(normal), lateral: vec(lateral), rotation: basis(x, y, z), distance: s, progress: this.length > 0 ? s / this.length : 0,
    };
  }

  project(x, y, z, axis) {
    if (this.points.length < 2) return null;
    let best = Infinity, at = 0;
    for (let i = 0; i < this.points.length - 1; i++) {
      const a = this.points[i], b = this.points[i + 1], u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], n = u[0] * u[0] + u[1] * u[1] + u[2] * u[2];
      const t = Math.max(0, Math.min(1, ((x - a[0]) * u[0] + (y - a[1]) * u[1] + (z - a[2]) * u[2]) / n));
      const d = (a[0] + u[0] * t - x) ** 2 + (a[1] + u[1] * t - y) ** 2 + (a[2] + u[2] * t - z) ** 2;
      if (d < best) { best = d; at = this.far[i] + Math.sqrt(n) * t; }
    }
    return this.sample(at, axis);
  }
}

export function basis(x, y, z) {
  const trace = x[0] + y[1] + z[2];
  if (trace > 0) { const s = 0.5 / Math.sqrt(trace + 1); return { x: (y[2] - z[1]) * s, y: (z[0] - x[2]) * s, z: (x[1] - y[0]) * s, w: 0.25 / s }; }
  if (x[0] > y[1] && x[0] > z[2]) { const s = 2 * Math.sqrt(1 + x[0] - y[1] - z[2]); return { x: 0.25 * s, y: (y[0] + x[1]) / s, z: (z[0] + x[2]) / s, w: (y[2] - z[1]) / s }; }
  if (y[1] > z[2]) { const s = 2 * Math.sqrt(1 + y[1] - x[0] - z[2]); return { x: (y[0] + x[1]) / s, y: 0.25 * s, z: (z[1] + y[2]) / s, w: (z[0] - x[2]) / s }; }
  const s = 2 * Math.sqrt(1 + z[2] - x[0] - y[1]);
  return { x: (z[0] + x[2]) / s, y: (z[1] + y[2]) / s, z: 0.25 * s, w: (x[1] - y[0]) / s };
}
