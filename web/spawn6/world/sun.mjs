const RAD = Math.PI / 180;
const wrap24 = (hour) => ((hour % 24) + 24) % 24;

export function hourOf(at, now, seconds = 0, tick = 0, tickSeconds = 1 / 30) {
  const { cycle } = at;
  if (!cycle) return at.timeOfDay ?? null;
  if (cycle.frozen !== undefined) return cycle.frozen;
  if (cycle.lengthSeconds) { const past = cycle.anchorTick !== undefined ? (tick - cycle.anchorTick) * tickSeconds : seconds; return wrap24((cycle.anchorHour ?? cycle.startTime ?? at.timeOfDay ?? 12) + (past / cycle.lengthSeconds) * 24); }
  if (!cycle.periodMs) return at.timeOfDay ?? null;
  let share = ((now - (cycle.epoch ?? 0)) / cycle.periodMs) % 1;
  if (share < 0) share++;
  const bands = cycle.bands?.length ? [...cycle.bands].sort((a, b) => a[0] - b[0]) : null;
  if (!bands) return share * 24;
  const cuts = [[0, bands.at(-1)[1]], ...bands.filter(([hour]) => hour > 0)];
  if (bands[0][0] === 0) cuts[0] = bands[0];
  const longs = cuts.map(([hour, speed], i) => ((cuts[i + 1]?.[0] ?? 24) - hour) / Math.max(speed, 1e-3));
  let left = share * longs.reduce((a, b) => a + b, 0), i = 0;
  while (i < cuts.length - 1 && left > longs[i]) left -= longs[i++];
  return Math.min(23.99999, cuts[i][0] + left * Math.max(cuts[i][1], 1e-3));
}

export const isTurning = (at) => Boolean(at.cycle && at.cycle.frozen === undefined && (at.cycle.periodMs || at.cycle.lengthSeconds));
const wayOf = (yaw, pitch) => { const a = yaw * RAD, b = pitch * RAD; return [-Math.sin(a) * Math.cos(b), Math.sin(b), -Math.cos(a) * Math.cos(b)]; };

export function sunWay(at, hour) {
  const its = at.sun ?? {};
  if (its.rotation && !isTurning(at)) return wayOf(its.rotation.yaw ?? 180, its.rotation.pitch ?? 45);
  const yaw = its.orbit?.noonYaw ?? 190, top = its.orbit?.maxElevation ?? 65, turn = ((hour ?? 12) - 12) * 15 * RAD, noon = wayOf(yaw, top), side = wayOf(yaw - 90, 0), c = Math.cos(turn), s = Math.sin(turn);
  return [0, 1, 2].map((k) => noon[k] * c + side[k] * s);
}
