import { blended } from "./turn.mjs";
import { easingOf } from "./tweens.mjs";

const BACK_MS = 10000, LONG_MS = 30000, VIEW = 8, CATCH_UP = 4;
const share = (a, b, ms, step) => { if (a === b) return 0; const long = Math.min(step, b.ms - a.ms); return long > 0 ? Math.min(1, Math.max(0, (ms - b.ms + long) / long)) : 1; };

export class Replay {
  constructor(world) {
    this.world = world;
    this.step = world.tickSeconds * 1000;
    this.most = Math.ceil(BACK_MS / this.step) + 1;
    this.slots = [];
    this.on = null;
  }

  slot() {
    const { world } = this, at = world.tick % this.most;
    let slot = this.slots[at];
    if (slot === undefined) slot = this.slots[at] = { tick: -1, ms: 0, count: 0, rows: [], poses: new Float32Array(7 * 16), view: new Float64Array(VIEW) };
    if (slot.tick !== world.tick) {
      const { view } = world;
      slot.tick = world.tick;
      slot.ms = world.clockMs;
      slot.count = slot.rows.length = 0;
      slot.view.set(view.position, 0);
      slot.view.set(view.quaternion, 3);
      slot.view[7] = view.fov;
      this.on?.views.push({ ms: slot.ms, at: slot.view.slice() });
    }
    return slot;
  }

  keep(moved) {
    const slot = this.slot(), { on, world } = this, { feet, turn, fromFeet, fromTurn } = world.columns, room = (slot.count + moved.length) * 7;
    if (room > slot.poses.length) { const wide = new Float32Array(Math.max(slot.poses.length * 2, room)); wide.set(slot.poses); slot.poses = wide; }
    for (const row of moved) {
      if (row.kind === "camera") continue;
      const p = slot.count++ * 7;
      slot.rows.push(row);
      put(slot.poses, p, feet, turn, row.num);
      if (on === null || slot.ms > on.to) continue;
      let track = on.tracks.get(row);
      if (track === undefined) { track = { poses: [{ ms: slot.ms - this.step, at: put(new Float32Array(7), 0, fromFeet, fromTurn, row.num) }], seat: 0 }; on.tracks.set(row, track); }
      const last = track.poses[track.poses.length - 1];
      if (last.ms === slot.ms) last.at = slot.poses.slice(p, p + 7); else track.poses.push({ ms: slot.ms, at: slot.poses.slice(p, p + 7) });
    }
  }

  begin(from, to, more) {
    this.stop();
    const past = this.slots.filter((slot) => slot !== undefined && slot.tick >= 0).sort((a, b) => a.tick - b.tick), tracks = new Map(), views = [];
    for (const slot of past) {
      if (slot.ms <= from) views.length = 0;
      if (slot.ms <= to) views.push({ ms: slot.ms, at: slot.view.slice() });
      for (let i = 0; i < slot.count; i++) {
        const row = slot.rows[i], track = tracks.get(row);
        if (track !== undefined && slot.ms > to) continue;
        const pose = { ms: slot.ms, at: slot.poses.slice(i * 7, i * 7 + 7) };
        if (track === undefined) { tracks.set(row, { poses: [pose], seat: 0 }); continue; }
        if (slot.ms <= from) track.poses.length = 0;
        track.poses.push(pose);
      }
    }
    if (views.length === 0) return;
    this.on = { ms: Math.max(from, past[0].ms), to, tracks, views, seat: 0, ...more };
  }

  replay({ from, to, camera = null, scale = 1, cue = true, hud = false }) {
    const now = this.world.clockMs;
    if (!(to > from) || !(scale >= 0)) throw new Error("replay needs from before to, in ms of ctx.now(), and a scale of 0 or more");
    const first = Math.max(from, now - BACK_MS);
    if (first > now) throw new Error("replay: from is still to come");
    this.begin(first, Math.min(to, first + LONG_MS), { shown: { cue: cue !== false, hud: hud === true }, camera, scale });
  }

  slow({ scale, duration, easing = false, grade = true }) {
    if (!(scale >= 0 && scale <= 1) || !(duration > 0)) throw new Error("slowMo needs a scale from 0 to 1 and a duration in seconds");
    if (this.on?.shown) return;
    const its = { slowed: { grade: grade !== false }, camera: null, scale, lasts: duration, age: 0, ease: easing === false ? null : easingOf(easing === true ? "easeOut" : easing) };
    if (this.on !== null) Object.assign(this.on, its); else this.begin(this.world.clockMs - this.step, Infinity, its);
  }

  paceOf(on, dt) {
    if (!on.slowed) return on.scale;
    on.age += dt;
    if (on.age >= on.lasts) return CATCH_UP;
    return on.ease === null ? on.scale : 1 + (on.scale - 1) * on.ease(Math.min(1, on.age / (on.lasts / 4)));
  }

  frame(dt) {
    const { on, world } = this;
    if (on === null) return;
    on.ms = Math.min(on.ms + dt * 1000 * this.paceOf(on, dt), world.clockMs);
    if (on.ms >= on.to || (on.slowed && on.age >= on.lasts && on.ms >= world.clockMs - this.step)) { this.stop(); return; }
    const { drawnFeet, drawnTurn } = world.columns;
    for (const [row, track] of on.tracks) {
      if (!row.alive) continue;
      const { a, b, t } = this.between(track, track.poses), o = row.num * 3;
      for (let i = 0; i < 3; i++) drawnFeet[o + i] = a.at[i] + (b.at[i] - a.at[i]) * t;
      blended(a.at, 3, b.at, 3, t, drawnTurn, row.num * 4);
      world.gliding.add(row);
    }
  }

  between(holder, list) {
    const { ms } = this.on;
    while (holder.seat + 1 < list.length && list[holder.seat + 1].ms <= ms) holder.seat += 1;
    const a = list[holder.seat], b = list[holder.seat + 1] ?? a;
    return { a, b, t: share(a, b, ms, this.step) };
  }

  look() {
    const { on, world } = this;
    if (on === null) return;
    if (on.camera !== null) { world.rig.film(on.camera); return; }
    const { a, b, t } = this.between(on, on.views), { view } = world;
    for (let i = 0; i < 3; i++) view.position[i] = a.at[i] + (b.at[i] - a.at[i]) * t;
    blended(a.at, 3, b.at, 3, t, view.quaternion, 0);
    view.fov = a.at[7];
  }

  stop() {
    const { on, world } = this;
    if (on === null) return;
    this.on = null;
    for (const row of on.tracks.keys()) if (row.alive) { world.jump(row); row.glideAt = world.tick; world.gliding.add(row); }
  }
}

function put(out, p, feet, turn, num) {
  const o = num * 3, q = num * 4;
  for (let i = 0; i < 3; i++) out[p + i] = feet[o + i];
  for (let i = 0; i < 4; i++) out[p + 3 + i] = turn[q + i];
  return out;
}
