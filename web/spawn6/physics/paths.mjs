const KEEPS = 900, STILL = 1e-4, FITS = 0.06, MOST = 600;

export class Path {
  constructor() { this.ticks = new Float64Array(KEEPS); this.feet = new Float64Array(KEEPS * 3); this.count = 0; }

  add(tick, x, y, z) {
    const o = (this.count % KEEPS) * 3;
    this.ticks[this.count % KEEPS] = tick;
    this.feet[o] = x; this.feet[o + 1] = y; this.feet[o + 2] = z;
    this.count += 1;
  }

  get from() { return this.ticks[this.count > KEEPS ? this.count % KEEPS : 0]; }

  series(from, to) {
    const out = new Float64Array((to - from + 1) * 3), first = Math.max(0, this.count - KEEPS);
    let k = first;
    for (let tick = from; tick <= to; tick++) {
      while (k + 1 < this.count && this.ticks[(k + 1) % KEEPS] <= tick) k += 1;
      const o = (k % KEEPS) * 3, p = (tick - from) * 3;
      out[p] = this.feet[o]; out[p + 1] = this.feet[o + 1]; out[p + 2] = this.feet[o + 2];
    }
    return out;
  }
}

function cycleOf(lists, count) {
  let wide = 0;
  for (const list of lists) for (let k = 0; k < 3; k++) { let low = Infinity, high = -Infinity; for (let i = k; i < list.length; i += 3) { low = Math.min(low, list[i]); high = Math.max(high, list[i]); } wide = Math.max(wide, high - low); }
  if (wide < STILL) return null;
  const apart = (lag) => {
    const step = Math.max(1, Math.floor((count - lag) / 120));
    let sum = 0, n = 0;
    for (let i = count - 1; i >= lag; i -= step, n++) { let far = 0; for (const list of lists) for (let k = 0; k < 3; k++) far += (list[i * 3 + k] - list[(i - lag) * 3 + k]) ** 2; sum += Math.sqrt(far); }
    return sum / n / wide;
  };
  let left = false, best = null;
  for (let lag = 2; lag <= Math.floor(count / 1.5); lag++) {
    const off = apart(lag);
    if (off > FITS * 2) { if (best !== null) break; left = true; continue; }
    if (left && off <= FITS && (best === null || off < best.off)) best = { lag, off };
  }
  return best;
}

export function moverOf({ from, to, tick, seconds, run, rise, floors, judge }) {
  const isBoth = from !== null && to !== null && from.row === to.row, owners = isBoth ? [from] : [from, to].filter((one) => one !== null);
  const start = Math.max(tick - MOST, ...owners.map((one) => one.path.from)), count = tick - start + 1;
  if (count < 2) return undefined;
  const lists = owners.map((one) => one.path.series(start, tick)), cycle = cycleOf(lists, count), span = cycle?.lag ?? count, now = count - 1;
  const shiftOf = (owner, i) => { if (owner === null) return [0, 0, 0]; const list = lists[owners.indexOf(isBoth ? from : owner)]; return [0, 1, 2].map((k) => list[i * 3 + k] - list[now * 3 + k]); };
  const windows = [];
  let works = 0, open = -1, closest = null, least = Infinity;
  for (let s = 0; s < span; s++) {
    const i = cycle === null ? now - s : now - span + s + (s === 0 ? span : 0), a = shiftOf(from, i), b = shiftOf(to, i), up = rise + b[1] - a[1], far = Math.hypot(floors.to[0] + b[0] - floors.from[0] - a[0], floors.to[2] + b[2] - floors.from[2] - a[2]), got = judge(up, far);
    if (got.reachable) { works += 1; if (open < 0) open = s; } else {
      if (open >= 0) { windows.push([open * seconds, s * seconds]); open = -1; }
      if (got.short < least) { least = got.short; closest = { rise: up, run: far, ...(got.maxRun === undefined ? {} : { maxRun: got.maxRun }), reason: got.reason, in: s * seconds }; }
    }
  }
  if (open >= 0) windows.push([open * seconds, span * seconds]);
  const out = { id: owners.length > 1 ? to.row.name : owners[0].row.name, side: isBoth || owners.length > 1 ? "both" : from !== null ? "from" : "to", period: cycle === null ? null : cycle.lag * seconds, sampledSeconds: (count - 1) * seconds, share: works / span, windows: cycle === null ? [] : windows };
  if (cycle !== null) out.periodFit = 1 - cycle.off;
  if (works === 0 && closest !== null) { if (cycle === null) closest.in = 0; out.closest = closest; }
  return out;
}
