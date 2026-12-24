import { desk, room as numbers } from "./engine.mjs";
import { turned, unturned, multiplied } from "../world/turn.mjs";

const KINDS = { spherical: 0, revolute: 1, fixed: 2, spring: 4, prismatic: 6 }, NEVER = 1e30, FIRM = 1e6;
const v3 = (v, other = [0, 0, 0]) => (v === undefined || v === null ? other : Array.isArray(v) ? [v[0] ?? 0, v[1] ?? 0, v[2] ?? 0] : [v.x ?? 0, v.y ?? 0, v.z ?? 0]);
const unit = (v) => { const n = Math.hypot(...v); return n > 1e-9 ? v.map((k) => k / n) : [0, 1, 0]; };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const back = (q) => [-q[0], -q[1], -q[2], q[3]];
const times = (a, b) => multiplied(a, 0, b, 0, [0, 0, 0, 1], 0);
const turn = (q, v) => turned(q, 0, v[0], v[1], v[2], [0, 0, 0]);

export function arc(from, to) {
  const c = from[0] * to[0] + from[1] * to[1] + from[2] * to[2];
  if (c < -0.999999) { const side = unit(cross(from, Math.abs(from[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0])); return [...side, 0]; }
  const n = cross(from, to), w = 1 + c, k = 1 / Math.hypot(...n, w);
  return [n[0] * k, n[1] * k, n[2] * k, w * k];
}

const shapeText = (spec) => JSON.stringify([spec.to, spec.type, spec.anchor, spec.targetAnchor, spec.axis, spec.limits, spec.restLength, spec.stiffness, spec.damping, spec.contactsEnabled, spec.breakForce, spec.breakTorque, spec.bone, spec.targetBone]);

export function makeTie(yard, a, b, spec, held) {
  const kind = KINDS[spec.type ?? "fixed"];
  if (kind === undefined) throw new Error(`no joint of type ${JSON.stringify(spec.type)}`);
  const axis = unit(v3(spec.axis, [0, 1, 0])), n = numbers();
  const limits = Array.isArray(spec.limits) ? { min: spec.limits[0], max: spec.limits[1] } : spec.limits ?? {}, whole = JSON.stringify(spec.limits ?? null);
  if (held.apart === undefined || whole === "{}") held.apart = times(back(a.turn), b.turn);
  const apart = held.apart, axisB = unturned(apart, 0, ...axis, [0, 0, 0]), side = unit(cross(axis, Math.abs(axis[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0]));
  const sideB = kind === 1 ? turn(arc(axis, unit(axisB)), side) : unturned(apart, 0, ...side, [0, 0, 0]);
  n.fill(0, 0, 44);
  n.set(v3(spec.anchor).map((v, k) => v * a.scale[k]), 0);
  n.set(v3(spec.targetAnchor).map((v, k) => v * b.scale[k]), 3);
  n.set(axis, 6); n.set(axisB, 9); n.set(side, 12); n.set(sideB, 15); n.set(apart, 18);
  n[22] = 1; n[23] = -1; n[40] = 1; n[41] = -1;
  if (kind === 0) {
    n[22] = 0; n[23] = limits.cone === undefined || limits.cone >= Math.PI ? 0 : Math.max(limits.cone, 1e-4);
    if (limits.twist !== undefined) { n[40] = limits.twist[0]; n[41] = Math.max(limits.twist[1], limits.twist[0] + 1e-6); }
  } else if (kind === 4) {
    const rest = spec.restLength ?? 0;
    n[22] = n[23] = rest; n[26] = spec.stiffness ?? 0; n[27] = spec.damping ?? 0;
  } else if (limits.min !== undefined || limits.max !== undefined) { n[22] = limits.min ?? -NEVER; n[23] = Math.max(limits.max ?? NEVER, n[22] + 1e-6); }
  n[42] = spec.breakForce ?? Infinity; n[43] = spec.breakTorque ?? Infinity;
  return desk.engine.yard_tie(yard, a.body, b.body, kind, spec.contactsEnabled === true);
}

export function drive(yard, tie, spec, held) {
  const { target, motor } = spec, n = numbers();
  if (target !== undefined && target !== null && typeof target === "object") {
    n.set(times([target.x ?? 0, target.y ?? 0, target.z ?? 0, target.w ?? 1], held.apart), 0);
    desk.engine.yard_tie_drive(yard, tie, 2, spec.strength ?? 1, 0, 0);
  } else if (typeof target === "number") { n[0] = target; desk.engine.yard_tie_drive(yard, tie, 1, spec.strength ?? 1, 0, motor?.maxForce ?? FIRM); }
  else desk.engine.yard_tie_drive(yard, tie, 0, 0, motor?.velocity ?? 0, motor ? motor.maxForce ?? FIRM : 0);
}

export class Ties {
  constructor(room) { this.room = room; this.byTie = new Map(); this.owners = new Map(); this.waiting = new Set(); }

  update(entry) {
    const { room } = this, wants = entry.row.alive ? entry.row.data.joints ?? {} : {}, mine = entry.ties ??= new Map();
    this.waiting.delete(entry);
    for (const [id, held] of mine) if (wants[id] === undefined || wants[id] === null) { this.drop(held); mine.delete(id); }
    for (const id in wants) {
      const spec = wants[id];
      if (spec === null) continue;
      const text = shapeText(spec), pull = JSON.stringify([spec.motor, spec.target, spec.strength]);
      let held = mine.get(id);
      if (held === undefined) mine.set(id, (held = { id, entry, tie: 0, text: "", pull: "", apart: undefined, broken: false, type: spec.type ?? "fixed", other: null }));
      if (held.text !== text) {
        if (held.other !== null && held.to !== spec.to) held.apart = undefined;
        this.drop(held);
        held.broken = false; held.text = text; held.pull = ""; held.to = spec.to; held.type = spec.type ?? "fixed";
      }
      if (held.broken) continue;
      if (held.tie === 0) {
        const to = room.world.named(spec.to?.id ?? spec.to, entry.row.place), other = to ? room.holder(to) : null, a = room.end(entry, spec.bone), b = other === null ? null : room.end(other, spec.targetBone);
        if (a === null || b === null || a.body === b.body) { this.waiting.add(entry); continue; }
        try { held.tie = makeTie(room.yard, a, b, spec, held); } catch (error) { held.broken = true; room.fault(error, entry.row, `joints.${id}`); continue; }
        held.other = other;
        this.byTie.set(held.tie - 1, held);
        let owners = this.owners.get(other);
        if (owners === undefined) this.owners.set(other, (owners = new Set()));
        owners.add(entry);
      }
      if (held.pull !== pull) { held.pull = pull; drive(room.yard, held.tie, spec, held); }
    }
  }

  retry() { for (const entry of [...this.waiting]) this.update(entry); }

  drop(held) {
    if (held.tie === 0) return;
    if (this.byTie.delete(held.tie - 1)) desk.engine.yard_tie_drop(this.room.yard, held.tie);
    held.tie = 0;
  }

  loosen(entry) {
    for (const held of entry.ties?.values() ?? []) this.drop(held);
    this.waiting.delete(entry);
    const owners = this.owners.get(entry);
    this.owners.delete(entry);
    for (const owner of owners ?? []) if (owner !== entry && owner.row.alive) {
      for (const held of owner.ties.values()) if (held.other === entry) { this.drop(held); held.other = null; }
      this.waiting.add(owner);
    }
    if (entry.ties?.size > 0 && entry.row.alive) this.waiting.add(entry);
  }

  broke(tie, turning, force, torque) {
    const held = this.byTie.get(tie);
    if (held === undefined) return;
    this.byTie.delete(tie);
    held.tie = 0;
    held.broken = true;
    this.room.world.jointBroke?.(held.entry.row, { jointId: held.id, type: held.type, cause: turning ? "torque" : "force", force, torque });
  }
}
