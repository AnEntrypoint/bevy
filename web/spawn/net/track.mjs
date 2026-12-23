const KEEP = 8;
const TAU = Math.PI * 2;
const JUMP_PER_TICK = 2.5;
const JUMP_LEAST = 6;
const AHEAD_TICKS = 9;
const LONGEST_DELAY = 45;
const BIG_TURN = 0.7;

const q0 = new Float64Array(4);
const q1 = new Float64Array(4);

const quat = (out, x, y, z) => {
  const [cx, sx, cy, sy, cz, sz] = [Math.cos(x / 2), Math.sin(x / 2), Math.cos(y / 2), Math.sin(y / 2), Math.cos(z / 2), Math.sin(z / 2)];
  out[0] = sx * cy * cz + cx * sy * sz;
  out[1] = cx * sy * cz - sx * cy * sz;
  out[2] = cx * cy * sz - sx * sy * cz;
  out[3] = cx * cy * cz + sx * sy * sz;
};

const between = (out, from, a, b, share) => {
  quat(q0, from[a], from[a + 1], from[a + 2]);
  quat(q1, from[b], from[b + 1], from[b + 2]);
  const same = q0[0] * q1[0] + q0[1] * q1[1] + q0[2] * q1[2] + q0[3] * q1[3];
  const far = same < 0 ? -share : share;
  let length = 0;
  for (let i = 0; i < 4; i += 1) {
    q0[i] = q0[i] * (1 - share) + q1[i] * far;
    length += q0[i] * q0[i];
  }
  length = Math.sqrt(length) || 1;
  const [x, y, z, w] = [q0[0] / length, q0[1] / length, q0[2] / length, q0[3] / length];
  const sine = 2 * (w * x - y * z);
  out[0] = Math.asin(Math.max(-1, Math.min(1, sine)));
  out[1] = Math.atan2(2 * (x * z + w * y), 1 - 2 * (x * x + y * y));
  out[2] = Math.atan2(2 * (x * y + w * z), 1 - 2 * (x * x + z * z));
};

export class Track {
  constructor(cell, delay) {
    this.n = cell.n;
    this.at = cell.glide === 'at';
    this.first = this.at ? 2 : 0;
    this.ticks = new Float64Array(KEEP);
    this.values = new Float64Array(KEEP * cell.n);
    this.count = 0;
    this.delay = delay;
    this.gap = 3;
    this.settled = false;
    this.shown = new Float64Array(cell.n);
    this.read = new Float64Array(cell.n);
    this.shows = -Infinity;
  }

  start(tick, values) {
    this.count = 0;
    this.put(tick, values);
    this.shown.set(values);
  }

  put(tick, values) {
    if (this.count === KEEP) {
      this.ticks.copyWithin(0, 1);
      this.values.copyWithin(0, this.n);
      this.count -= 1;
    }
    this.ticks[this.count] = tick;
    this.values.set(values, this.count * this.n);
    this.count += 1;
  }

  jumps(tick, values) {
    if (this.count === 0) return true;
    const last = (this.count - 1) * this.n;
    if (!this.at) return false;
    if (this.values[last] !== values[0] || this.values[last + 1] !== values[1]) return true;
    let far = 0;
    for (let i = 2; i < this.n; i += 1) far += (this.values[last + i] - values[i]) ** 2;
    return Math.sqrt(far) > Math.max(JUMP_LEAST, JUMP_PER_TICK * (tick - this.ticks[this.count - 1]));
  }

  hear(tick, values, now, final) {
    const last = this.count === 0 ? -Infinity : this.ticks[this.count - 1];
    this.settled = final;
    if (tick <= last) {
      this.values.set(values, (this.count - 1) * this.n);
      return true;
    }
    const jumped = this.jumps(tick, values);
    if (jumped) this.count = 0;
    else this.gap += (Math.min(20, tick - last) - this.gap) * 0.1;
    this.put(tick, values);
    const late = now - tick + this.gap * 1.6 + 1;
    this.delay = Math.min(LONGEST_DELAY, late > this.delay ? this.delay + Math.min(2, late - this.delay) : this.delay + (late - this.delay) * 0.02);
    return jumped;
  }

  show(now) {
    const { ticks, values, n, shown } = this;
    const time = Math.max(this.shows, now - this.delay);
    this.shows = time;
    const last = this.count - 1;
    if (last < 0) return true;
    if (time >= ticks[last]) {
      const ended = this.settled || time - ticks[last] > AHEAD_TICKS * 4;
      if (ended || last === 0 || !this.at) {
        for (let i = 0; i < n; i += 1) shown[i] = values[last * n + i];
        return ended;
      }
      const share = Math.min(AHEAD_TICKS, time - ticks[last]) / Math.max(1, ticks[last] - ticks[last - 1]);
      for (let i = 0; i < n; i += 1) {
        const end = values[last * n + i];
        shown[i] = i < this.first ? end : end + (end - values[(last - 1) * n + i]) * share;
      }
      return false;
    }
    let next = last;
    while (next > 0 && ticks[next - 1] > time) next -= 1;
    if (next === 0) {
      for (let i = 0; i < n; i += 1) shown[i] = values[i];
      return false;
    }
    const share = (time - ticks[next - 1]) / (ticks[next] - ticks[next - 1]);
    this.blend((next - 1) * n, next * n, share);
    return false;
  }

  blend(a, b, share) {
    const { values, n, shown } = this;
    if (this.at) {
      shown[0] = values[a];
      shown[1] = values[a + 1];
      for (let i = 2; i < n; i += 1) shown[i] = values[a + i] + (values[b + i] - values[a + i]) * share;
      return;
    }
    let turns = 0;
    for (let i = 0; i < n; i += 1) turns += Math.abs(values[b + i] - values[a + i]) > BIG_TURN ? 1 : 0;
    if (turns > 1 && n === 3) {
      between(shown, values, a, b, share);
      return;
    }
    for (let i = 0; i < n; i += 1) {
      const turn = values[b + i] - values[a + i];
      shown[i] = values[a + i] + (turn - TAU * Math.round(turn / TAU)) * share;
    }
  }
}
