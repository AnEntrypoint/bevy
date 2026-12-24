const KEEP = 8;
const WIDE = 13;
const FEET = 3;
const TURN = 7;
const LEAST_DELAY_MS = 40;
const MOST_DELAY_MS = 500;
const AHEAD_MS = 120;
const SNAP_M = 6;
const SNAP_SPEED = 120;

export const POSE_WIDTH = WIDE;

export class Glide {
  constructor() {
    this.times = new Float64Array(KEEP);
    this.poses = new Float64Array(KEEP * WIDE);
    this.count = 0;
    this.delay = 90;
    this.gap = 50;
    this.shows = -Infinity;
    this.settled = false;
    this.heldUntil = -Infinity;
  }

  hear(time, pose, now, settled) {
    const last = this.count - 1;
    if (last >= 0 && time < this.times[last]) {
      if (!settled) return;
      this.count = 0;
    }
    this.settled = settled;
    if (last >= 0 && time === this.times[last]) {
      this.poses.set(pose, last * WIDE);
      return;
    }
    if (this.count > 0 && this.jumps(time, pose)) this.count = 0;
    else if (this.count > 0) this.gap += (Math.min(400, time - this.times[last]) - this.gap) * 0.1;
    if (this.count === KEEP) {
      this.times.copyWithin(0, 1);
      this.poses.copyWithin(0, WIDE);
      this.count -= 1;
    }
    this.times[this.count] = time;
    this.poses.set(pose, this.count * WIDE);
    this.count += 1;
    const late = now - time + this.gap * 1.4;
    this.delay = Math.max(LEAST_DELAY_MS, Math.min(MOST_DELAY_MS, late > this.delay ? this.delay + Math.min(30, late - this.delay) : this.delay + (late - this.delay) * 0.02));
  }

  jumps(time, pose) {
    const from = (this.count - 1) * WIDE;
    const far = Math.hypot(pose[0] - this.poses[from], pose[1] - this.poses[from + 1], pose[2] - this.poses[from + 2]);
    return far > Math.max(SNAP_M, ((time - this.times[this.count - 1]) * SNAP_SPEED) / 1000);
  }

  show(now, out) {
    const { times, poses } = this;
    const last = this.count - 1;
    const time = this.shows = Math.max(this.shows, now - this.delay);
    if (time >= times[last]) {
      const from = last * WIDE;
      for (let i = 0; i < WIDE; i += 1) out[i] = poses[from + i];
      if (this.settled) return true;
      const ahead = Math.min(AHEAD_MS, time - times[last]) / 1000;
      for (let i = 0; i < FEET; i += 1) out[i] += poses[from + TURN + i] * ahead;
      return false;
    }
    let next = last;
    while (next > 0 && times[next - 1] > time) next -= 1;
    if (next === 0) {
      for (let i = 0; i < WIDE; i += 1) out[i] = poses[i];
      return false;
    }
    this.blend((next - 1) * WIDE, next * WIDE, (time - times[next - 1]) / (times[next] - times[next - 1]), out);
    return false;
  }

  blend(a, b, share, out) {
    const { poses } = this;
    for (let i = 0; i < WIDE; i += 1) out[i] = poses[a + i] + (poses[b + i] - poses[a + i]) * share;
    let same = 0;
    for (let i = FEET; i < TURN; i += 1) same += poses[a + i] * poses[b + i];
    const towards = same < 0 ? -share : share;
    let long = 0;
    for (let i = FEET; i < TURN; i += 1) {
      out[i] = poses[a + i] * (1 - share) + poses[b + i] * towards;
      long += out[i] * out[i];
    }
    long = Math.sqrt(long) || 1;
    for (let i = FEET; i < TURN; i += 1) out[i] /= long;
  }
}
