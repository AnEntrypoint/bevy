import { desk, room as numbers, capsuleOf } from "./engine.mjs";
import { turned, unturned, multiplied } from "../world/turn.mjs";
import { arc, makeTie, drive } from "./ties.mjs";

const SHORT = 0.05, MOST = 20, DENSITY = 985, SLOW = 0.25, CALM = 0.4;
const back = (q) => [-q[0], -q[1], -q[2], q[3]];
const POSE = new Float64Array(7);

export class Ragdoll {
  constructor(room, entry, spec) {
    this.room = room;
    this.entry = entry;
    this.spec = spec;
    this.time = 0;
    this.calm = 0;
    this.releasing = -1;
    this.bones = [];
    this.out = { bones: [], blend: 1, settled: false, serial: 0 };
    this.lay();
  }

  lay() {
    const { room, entry } = this, { draw } = room.kit, bones = draw?.skeleton?.(entry.row)?.bones ?? [], poses = [], keeps = [];
    for (const bone of bones) poses.push(draw.socket(entry.row, bone.name, POSE) ? Float64Array.from(POSE) : null);
    const parentOf = (i) => { const p = bones[i].parent; return typeof p === "number" ? p : bones.findIndex((b) => b.name === p); };
    const kids = bones.map(() => []);
    bones.forEach((_, i) => { const p = parentOf(i); if (p >= 0) kids[p].push(i); });
    const reach = (i) => Math.max(0, ...kids[i].map((k) => (poses[k] && poses[i] ? Math.hypot(poses[k][0] - poses[i][0], poses[k][1] - poses[i][1], poses[k][2] - poses[i][2]) : 0)));
    const order = bones.map((_, i) => i).filter((i) => poses[i] !== null && reach(i) > SHORT).sort((a, b) => reach(b) - reach(a)).slice(0, MOST), chosen = new Set(order), seat = new Map();
    for (let i = 0; i < bones.length; i++) if (chosen.has(i)) keeps.push(i);
    const row = entry.row, v = room.world.columns.velocity, o = row.num * 3;
    for (const i of keeps) {
      const pose = poses[i], far = kids[i].reduce((best, k) => (best === -1 || distance(poses[k], pose) > distance(poses[best], pose) ? k : best), -1), to = poses[far], long = distance(to, pose), radius = Math.min(0.14, Math.max(0.03, long * 0.28)), n = numbers();
      n.set(pose, 0);
      const body = desk.engine.yard_body(room.yard, 2), way = [0, 1, 2].map((k) => (to[k] - pose[k]) / long), own = unturned(pose, 3, ...way, [0, 0, 0]);
      const m = numbers();
      m.set(own.map((k) => (k * long) / 2), 0); m.set(arc([0, 1, 0], own), 3); m[7] = 0.8; m[8] = 0; m[9] = m[10] = 0;
      const part = desk.engine.yard_part(room.yard, body, capsuleOf(Math.max(0, long / 2 - radius), radius), entry.layer, false);
      room.partOwner[part - 1] = entry;
      room.bodyOwner[body] = this;
      desk.engine.yard_weigh(room.yard, body, 0, DENSITY, false);
      const f = numbers();
      f.fill(0, 0, 7); f[0] = 0.1; f[1] = 0.6; f[2] = 1;
      desk.engine.yard_body_facts(room.yard, body, 0);
      const s = numbers();
      s.fill(0, 0, 6); s[0] = v[o]; s[1] = v[o + 1]; s[2] = v[o + 2];
      desk.engine.yard_speed(room.yard, body);
      let up = parentOf(i);
      while (up >= 0 && !chosen.has(up)) up = parentOf(up);
      const bone = { name: bones[i].name, body, part, tie: 0, held: {}, long, radius, pose: Float64Array.from(pose), first: pose, v: 0 };
      seat.set(i, bone);
      if (up >= 0) {
        const parent = seat.get(up), at = unturned(parent.first, 3, pose[0] - parent.first[0], pose[1] - parent.first[1], pose[2] - parent.first[2], [0, 0, 0]), apart = multiplied(back(parent.first.subarray(3)), 0, pose, 3, [0, 0, 0, 1], 0), axis = turned(apart, 0, ...own, [0, 0, 0]);
        bone.spec = { type: "spherical", anchor: at, axis, limits: { cone: 0.9, twist: [-0.5, 0.5] } };
        bone.tie = makeTie(room.yard, { body: parent.body, turn: [...parent.first.subarray(3)], scale: [1, 1, 1] }, { body, turn: [...pose.subarray(3)], scale: [1, 1, 1] }, bone.spec, bone.held);
      }
      this.bones.push(bone);
      this.out.bones.push({ name: bone.name, feet: [pose[0], pose[1], pose[2]], turn: [pose[3], pose[4], pose[5], pose[6]] });
    }
    this.byBody = new Map(this.bones.map((bone, i) => [bone.body, i]));
    this.pull();
    const { impulse, position } = this.spec;
    if (impulse) this.push(impulse, position ?? null);
    this.out.serial += 1;
  }

  get empty() { return this.bones.length === 0; }

  pull() {
    const joints = this.spec.joints ?? this.entry.row.data.ragdoll?.joints ?? {};
    for (const bone of this.bones) if (bone.tie > 0) {
      const strength = joints[bone.name]?.strength ?? this.spec.strength ?? 0;
      if (strength === bone.strength) continue;
      bone.strength = strength;
      drive(this.room.yard, bone.tie, strength > 0 ? { target: { x: 0, y: 0, z: 0, w: 1 }, strength } : {}, bone.held);
    }
  }

  push(impulse, position) {
    let best = this.bones[0];
    if (best === undefined) return;
    if (position) for (const bone of this.bones) if (Math.hypot(bone.pose[0] - position.x, bone.pose[1] - position.y, bone.pose[2] - position.z) < Math.hypot(best.pose[0] - position.x, best.pose[1] - position.y, best.pose[2] - position.z)) best = bone;
    const n = numbers();
    n.fill(0, 0, 9);
    if (Array.isArray(impulse)) n.set(impulse.slice(0, 3), 0); else { n[0] = impulse.x ?? 0; n[1] = impulse.y ?? 0; n[2] = impulse.z ?? 0; }
    if (position) { n[3] = position.x; n[4] = position.y; n[5] = position.z; }
    desk.engine.yard_push(this.room.yard, best.body, Boolean(position));
  }

  read(body, n, at) {
    const i = this.byBody.get(body), bone = this.bones[i], out = this.out.bones[i];
    for (let k = 0; k < 7; k++) bone.pose[k] = n[at + 1 + k];
    for (let k = 0; k < 3; k++) out.feet[k] = n[at + 1 + k];
    for (let k = 0; k < 4; k++) out.turn[k] = n[at + 4 + k];
    bone.v = Math.hypot(n[at + 8], n[at + 9], n[at + 10]);
  }

  after(dt) {
    this.time += dt;
    this.out.serial += 1;
    if (this.releasing >= 0) {
      this.releasing += dt;
      const over = this.spec.blendSeconds ?? 0.25;
      this.out.blend = over > 0 ? Math.max(0, 1 - this.releasing / over) : 0;
      return this.out.blend > 0;
    }
    this.pull();
    if (this.out.settled) return true;
    this.calm = this.bones.every((bone) => bone.v < SLOW) ? this.calm + dt : 0;
    if (this.spec.settleFreeze !== false && this.calm >= Math.max(CALM, this.spec.settleSeconds ?? 3)) {
      this.out.settled = true;
      for (const bone of this.bones) desk.engine.yard_body_kind(this.room.yard, bone.body, 0);
    }
    const hips = this.bones[0].pose;
    let low = Infinity;
    for (const bone of this.bones) low = Math.min(low, bone.pose[1] - bone.radius);
    const { world } = this.room, { row } = this.entry, t = row.num * 4, q = world.columns.turn;
    world.moved(row, hips[0], low, hips[2], q[t], q[t + 1], q[t + 2], q[t + 3]);
    return true;
  }

  release() { if (this.releasing < 0) { this.releasing = 0; this.drop(); } }

  drop() {
    for (const bone of this.bones) {
      if (bone.body < 0) continue;
      this.room.partOwner[bone.part - 1] = undefined;
      this.room.bodyOwner[bone.body] = undefined;
      desk.engine.yard_body_drop(this.room.yard, bone.body);
      bone.body = -1;
    }
  }
}

const distance = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
