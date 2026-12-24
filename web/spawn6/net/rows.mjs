import { Glide, POSE_WIDTH } from './glide.mjs';
import { RowLink } from './link.mjs';

const RESTS_AFTER_MS = 200;
const LET_GO_MS = 750;
const GRANT_MS = 660;
const HOLD_MS = 300;
const FORGET_MS = 1000;
const POSED = new Set(['feetPosition', 'rotation', 'velocity', 'angularVelocity', 'place', 'parent']);
const JUDGED = new Set(['controller', 'parent', 'audience']);
const PLAYER = 'player/';
const SENT_FIRST = 80;
const PUT = '~pose';
const CLOCK_MS = 1000;
const CLOCK_OFF_MS = 100;

export const clientOf = (number) => number.toString(36);
export const numberOf = (client) => Number.parseInt(client, 36) || 0;
export const keyOf = (row) => (row.kind === 'world' ? '@world' : row.kind === 'place' ? `@place/${row.id}` : row.id);
const isShared = (row) => !row.local && row.audience !== 'local' && row.kind !== 'camera';

const valueAt = (data, path) => {
  let at = data;
  for (const part of path.split('.')) {
    if (at === null || typeof at !== 'object') return undefined;
    at = at[part];
  }
  return at;
};

export class Rows {
  constructor(world, { number, memory, clock }) {
    Object.assign(this, { world, number, memory, clock });
    this.fingerprint = 6;
    this.links = new Set();
    this.up = null;
    this.isHost = true;
    this.yielding = false;
    this.here = new Set([number]);
    this.shift = 0;
    this.tick = 0;
    this.debt = 0;
    this.onNote = () => {};
    this.onTables = () => {};
    this.traffic = { netInBytes: 0, netOutBytes: 0, netInMessages: 0, netOutMessages: 0 };
    this.began = false;
    this.later = [];
    this.untold = new Set();
    this.changes = 0;
    this.holders = new Map();
    this.granted = new Map();
    this.claimed = new Map();
    this.movers = new Map();
    this.glides = new Map();
    this.joined = new Map();
    this.infos = new Map();
    this.eyes = new Map();
    this.clocks = new Map();
    this.clockedAt = -Infinity;
    this.muted = false;
    this.serial = 0;
    this.records = [];
    this.pool = [];
    this.fresh = new Set();
    this.hung = new Set();
    this.paths = new Set();
    this.me = null;
    world.subscribe((batch) => this.take(batch));
  }

  get shared() {
    return this.clock() + this.shift;
  }

  begin() {
    this.began = true;
    for (const [link, ops] of this.later.splice(0)) if (this.links.has(link)) this.hearAll(link, ops);
    for (const link of this.untold) if (this.links.has(link)) this.tellAll(link);
    this.untold.clear();
  }

  runner(row) {
    for (let at = row; at; at = at.parent) {
      const named = at.kind === 'player' ? at.id : at.data?.controller;
      if (typeof named !== 'string' || !named.startsWith(PLAYER)) continue;
      const number = numberOf(named.slice(PLAYER.length));
      if (this.here.has(number)) return number;
    }
    const holder = this.holders.get(row.id);
    return holder !== undefined && this.here.has(holder) ? holder : 0;
  }

  runs(row) {
    if (!isShared(row)) return true;
    const runner = this.runner(row);
    return runner === 0 ? this.isHost : runner === this.number;
  }

  makeLink(options) {
    return new RowLink(this, options);
  }

  resume(link) {
    this.tellAll(link);
  }

  tellAll(link) {
    if (!this.began) {
      this.untold.add(link);
      return;
    }
    this.world.flush();
    link.say('["b"]');
    for (const [number, raw] of this.joined) if (number !== link.number) link.say(this.bodyOf(number) ?? raw);
    const own = this.bodyOf(this.number);
    if (own) link.say(own);
    for (const record of this.world.snapshot()) link.say(JSON.stringify(['r', record]));
    link.say('["z"]');
    for (const [id, number] of this.holders) link.say(JSON.stringify(['h', id, number]));
    for (const [place, { off }] of this.clocks) link.say(JSON.stringify(['c', place, Math.round(off)]));
    link.ready = true;
  }

  bodyOf(number) {
    const row = this.world.row(PLAYER + clientOf(number));
    const info = number === this.number ? this.me : this.infos.get(number);
    return row && info ? JSON.stringify(['j', number, info, this.world.recordOf(row).spec]) : null;
  }

  sendDigest() {}

  restart() {}

  join(link, old, resume) {
    if (!this.began) return;
    const own = this.bodyOf(this.number);
    if (own) {
      link.say(own);
      this.tellHeld(link, this.world.row(PLAYER + clientOf(this.number)));
    }
    if (!old || !resume) return;
    for (const op of old.unheard()) {
      if (op.raw !== undefined) {
        if (!/^\["[njptc]"/.test(op.raw)) link.say(op.raw);
      } else link.write(op.id, op.path, op.value, op.step);
    }
  }

  tellHeld(link, holder) {
    for (const row of holder.children) {
      if (!isShared(row)) continue;
      link.born(row.id, JSON.stringify(['m', this.world.recordOf(row)]));
      this.tellHeld(link, row);
    }
  }

  judgeAll() {}

  rule() {
    for (const [id, number] of this.holders) if (number === this.number || !this.here.has(number)) this.holders.delete(id);
    this.claimed.clear();
  }

  rejudged() {
    if (this.began) this.world.reassigned(null);
  }

  away(number) {
    for (const [id, holder] of this.holders) if (holder === number) this.hold(id, 0, null);
    this.leave(number);
  }

  leave(number) {
    if (!this.joined.delete(number)) return;
    this.infos.delete(number);
    this.eyes.delete(number);
    for (const [id, mover] of this.movers) if (mover.from?.number === number) this.movers.delete(id);
    this.world.flush();
    this.muted = !this.isHost;
    this.world.leave(clientOf(number));
    this.world.flush();
    this.muted = false;
  }

  seen(numbers) {
    for (const number of [...this.joined.keys()]) if (!numbers.has(number)) this.leave(number);
  }

  tell(raw, but = null) {
    for (const link of this.links) if (link !== but) link.say(raw);
  }

  take(batch) {
    if (batch.remote) return;
    if (this.muted) {
      for (const row of batch.destroyed) this.forget(row.id);
      return;
    }
    const { fresh, hung } = this;
    for (const row of batch.destroyed) {
      if (!isShared(row) || row.kind !== 'object') continue;
      this.forget(row.id);
      for (const link of this.links) link.gone(row.id);
      this.changes += 1;
    }
    for (const row of batch.spawned) {
      if (!isShared(row) || !row.alive || row.laid) continue;
      fresh.add(row);
      if (row.kind === 'player') {
        const own = row.id === PLAYER + clientOf(this.number) ? this.bodyOf(this.number) : null;
        if (own) this.tell(own);
        continue;
      }
      if (row.kind !== 'object') continue;
      if (this.links.size > 0) {
        const raw = JSON.stringify(['m', this.world.recordOf(row)]);
        for (const link of this.links) link.born(row.id, raw);
      }
      this.changes += 1;
    }
    const { paths } = this;
    let last = null;
    for (const change of batch.changed) {
      const { row, path } = change;
      if (row !== last) paths.clear();
      last = row;
      if (fresh.has(row) || row.alive === false || !isShared(row) || this.isTold(path)) continue;
      if (change.value !== null && typeof change.value === 'object') paths.add(path);
      this.wrote(change);
    }
    paths.clear();
    for (const row of batch.moved) if (row.alive !== false && isShared(row)) this.moved(row);
    for (const row of hung) this.settle(row);
    hung.clear();
    fresh.clear();
  }

  isTold(path) {
    if (this.paths.size === 0) return false;
    for (let at = path.lastIndexOf('.'); at > 0; at = path.lastIndexOf('.', at - 1)) if (this.paths.has(path.slice(0, at))) return true;
    return false;
  }

  forget(id) {
    this.holders.delete(id);
    this.claimed.delete(id);
    this.granted.delete(id);
    this.movers.delete(id);
    this.glides.delete(id);
  }

  wrote({ row, path, value, delta }) {
    this.changes += 1;
    if (JUDGED.has(path)) this.world.reassigned(row);
    if (this.links.size === 0) return;
    const id = keyOf(row);
    if (POSED.has(path)) {
      this.holdGlide(id);
      if (this.runs(row)) this.hung.add(row);
    }
    const raw = JSON.stringify(value);
    const runner = this.runner(row);
    for (const link of this.links) {
      const steps = delta !== undefined && (link.host ? link.number === runner : true);
      link.write(id, path, raw, steps ? delta : undefined);
    }
  }

  holdGlide(id) {
    const glide = this.glides.get(id);
    if (!glide) return;
    glide.count = 0;
    glide.heldUntil = this.shared + HOLD_MS + (this.up?.pace.rtt ?? 0);
  }

  moved(row) {
    if (this.links.size === 0) return;
    if (!this.runs(row)) {
      this.put(row);
      return;
    }
    let mover = this.movers.get(row.id);
    if (!mover || mover.row !== row) this.movers.set(row.id, mover = { row, pose: new Float64Array(POSE_WIDTH), time: 0, serial: 0, from: null, movedAt: 0 });
    this.readPose(row, mover.pose);
    this.serial += 1;
    mover.serial = this.serial;
    mover.from = null;
    mover.time = mover.movedAt = this.shared;
    if (this.claimed.has(row.id)) this.claimed.set(row.id, mover.time);
  }

  readPose(row, pose) {
    const { feet, turn, velocity, spin } = this.world.columns;
    const [three, four] = [row.num * 3, row.num * 4];
    for (let i = 0; i < 3; i += 1) {
      pose[i] = feet[three + i];
      pose[7 + i] = velocity[three + i];
      pose[10 + i] = spin[three + i];
    }
    for (let i = 0; i < 4; i += 1) pose[3 + i] = turn[four + i];
    return pose;
  }

  settle(row) {
    if (this.links.size === 0 || !row.alive) return;
    this.tell(JSON.stringify(['p', row.id, this.shared, this.readPose(row, new Array(POSE_WIDTH))]));
  }

  put(row) {
    this.holdGlide(row.id);
    const raw = JSON.stringify(this.readPose(row, new Array(POSE_WIDTH)));
    const runner = this.runner(row);
    for (const link of this.links) if (link.host ? link.number === runner : true) link.write(row.id, PUT, raw, undefined);
  }

  hearPut(id, pose) {
    const row = this.world.row(id);
    if (!row) return;
    if (this.runs(row)) {
      const [x, y, z, qx, qy, qz, qw, vx, vy, vz, wx, wy, wz] = pose;
      this.world.putFeet(row, { x, y, z });
      this.world.putTurn(row, { x: qx, y: qy, z: qz, w: qw });
      this.world.askVelocity(row, { x: vx, y: vy, z: vz });
      this.world.askSpin(row, { x: wx, y: wy, z: wz });
      return;
    }
    const runner = this.runner(row);
    if (this.isHost) for (const link of this.links) if (link.number === runner) link.write(id, PUT, JSON.stringify(pose), undefined);
  }

  keepClocks() {
    const now = this.shared;
    if (now - this.clockedAt < CLOCK_MS) return;
    this.clockedAt = now;
    const room = this.memory.now() * 1000;
    for (const [place, lot] of this.world.lots) {
      const its = this.clocks.get(place);
      if (this.isHost) {
        const off = lot.clock * 1000 - room;
        if (Math.abs(off - (its?.off ?? 0)) <= CLOCK_OFF_MS) continue;
        this.clocks.set(place, { off, at: now });
        this.tell(JSON.stringify(['c', place, Math.round(off)]));
        continue;
      }
      const due = room + (its ? its.off + (lot.pace - 1) * (now - its.at) : 0);
      if (Math.abs(lot.clock * 1000 - due) > CLOCK_OFF_MS) lot.clock = due / 1000;
    }
  }

  rotate() {
    let left = SENT_FIRST;
    for (const [id, mover] of this.movers) {
      if (left === 0) break;
      left -= 1;
      this.movers.delete(id);
      this.movers.set(id, mover);
    }
  }

  rest() {
    const now = this.shared;
    this.keepClocks();
    for (const [id, mover] of this.movers) {
      if (now - mover.movedAt < RESTS_AFTER_MS) continue;
      this.movers.delete(id);
      if (mover.from === null) this.tell(JSON.stringify(['p', id, mover.time, [...mover.pose]]));
    }
    for (const [id, at] of this.claimed) {
      if (now - at < LET_GO_MS) continue;
      this.claimed.delete(id);
      if (this.holders.get(id) !== this.number) continue;
      this.holders.delete(id);
      this.up?.say(JSON.stringify(['h', id, 0]));
      const row = this.world.row(id);
      if (row) this.world.reassigned(row);
    }
  }

  claim(row) {
    if (!isShared(row) || row.kind !== 'object' || this.runs(row) || this.shared - (this.granted.get(row.id) ?? -Infinity) < GRANT_MS) return;
    if (this.runner(row) !== (this.holders.get(row.id) ?? 0)) return;
    this.glides.delete(row.id);
    if (this.isHost) {
      this.hold(row.id, 0, null);
      return;
    }
    this.claimed.set(row.id, this.shared);
    this.holders.set(row.id, this.number);
    this.granted.set(row.id, this.shared);
    this.up?.say(JSON.stringify(['h', row.id, this.number]));
    this.world.reassigned(row);
  }

  hold(id, number, but) {
    if (number === 0) this.holders.delete(id);
    else this.holders.set(id, number);
    if (number !== this.number) this.claimed.delete(id);
    this.granted.set(id, this.shared);
    if (this.isHost) this.tell(JSON.stringify(['h', id, number]), but);
    const row = this.world.row(id);
    if (row) this.world.reassigned(row);
  }

  hearHold(link, id, number) {
    if (!this.isHost) {
      this.hold(id, number, null);
      return;
    }
    const holder = this.holders.get(id) ?? 0;
    if (number === 0) {
      if (holder === link.number) this.hold(id, 0, link);
      return;
    }
    if (holder !== link.number && this.shared - (this.granted.get(id) ?? -Infinity) < GRANT_MS) link.say(JSON.stringify(['h', id, holder]));
    else this.hold(id, link.number, link);
  }

  event(event) {
    if (this.links.size > 0) this.route(event, null);
  }

  route(event, from) {
    const raw = JSON.stringify(['e', event]);
    if (!this.isHost) {
      if (from === null) this.up?.say(raw);
      return false;
    }
    const to = this.aimOf(event);
    if (to === 0) return true;
    if (to === null) {
      this.tell(raw, from);
      return true;
    }
    for (const link of this.links) if (link.number === to && link !== from) link.say(raw);
    return false;
  }

  aimOf({ to, audience }) {
    if (typeof to === 'string' && to !== '') {
      const row = this.world.row(to);
      const runner = row ? this.runner(row) : 0;
      return runner === this.number ? 0 : runner;
    }
    const player = audience?.kind === 'player' ? audience.id : audience?.player;
    if (typeof player !== 'string') return null;
    const number = numberOf(player.startsWith(PLAYER) ? player.slice(PLAYER.length) : player);
    return number === this.number ? 0 : number;
  }

  hear(link, ack, ops) {
    link.landed(ack);
    if (this.began) this.hearAll(link, ops);
    else this.later.push([link, ops]);
  }

  hearAll(link, ops) {
    for (const op of ops) this.hearOne(link, op);
  }

  hearOne(link, op) {
    const [tag, id] = op;
    if (tag === 's') this.hearSet(link, id, op[2], op[3]);
    else if (tag === '+') this.hearStep(link, id, op[2], op[3]);
    else if (tag === 'n') link.heardNames.set(id, op[2]);
    else if (tag === 'm') this.hearBorn(link, id);
    else if (tag === 'd') this.hearGone(link, id);
    else if (tag === 'e') {
      if (this.isHost) id.from = PLAYER + clientOf(link.number);
      if (this.route(id, link) || !this.isHost) this.world.hear(id);
    } else if (tag === 'p') this.hearPose(link, id, op[2], op[3], this.clock(), true);
    else if (tag === 'h') this.hearHold(link, id, op[2]);
    else if (tag === 'j') this.hearBody(link, op);
    else if (tag === 'c') this.clocks.set(id, { off: op[2], at: this.shared });
    else if (tag === 'q') {
      if (!this.isHost) this.onTables(id, op[2], op[3]);
    } else if (tag === 't') this.onNote(link, id, new TextEncoder().encode(op[2]));
    else if (tag === 'b') link.gathering = { bodies: [], records: [] };
    else if (tag === 'r') link.gathering.records.push(id);
    else if (tag === 'z') this.hearWhole(link);
    else throw new RangeError(`a message of kind ${tag}`);
  }

  apply(record) {
    this.records[0] = record;
    this.records.length = 1;
    this.world.apply(this.records);
    this.changes += 1;
  }

  hearWhole(link) {
    const { bodies, records } = link.gathering;
    link.gathering = null;
    for (const number of [...this.joined.keys()]) this.leave(number);
    this.holders.clear();
    this.claimed.clear();
    this.glides.clear();
    this.movers.clear();
    this.clocks.clear();
    this.clockedAt = -Infinity;
    this.world.apply([{ op: 'reset' }, ...records.filter((record) => record.id === '@world')]);
    for (const body of bodies) this.hearBody(link, body);
    this.world.apply(records.filter((record) => record.id !== '@world'));
    for (const [, number, , data] of bodies) this.seat(number, data);
    this.changes += 1;
    for (const ops of link.open.values()) for (const op of ops) this.again(op);
    this.rejudged();
  }

  again(op) {
    if (op.path === PUT) {
      const pose = JSON.parse(op.value);
      this.apply({ op: 'pose', id: op.id, feet: pose.slice(0, 3), turn: pose.slice(3, 7), velocity: pose.slice(7, 10), spin: pose.slice(10, 13) });
    } else if (op.step !== undefined) this.step(op.id, op.path, op.step);
    else this.apply({ op: 'set', id: op.id, path: op.path, value: op.value === undefined ? undefined : JSON.parse(op.value) });
  }

  step(id, path, by) {
    const row = this.world.row(id);
    if (!row) return null;
    const before = valueAt(row.data, path);
    this.apply({ op: 'set', id, path, value: (typeof before === 'number' ? before : 0) + by });
    return row;
  }

  hearSet(link, id, path, told) {
    if (path === PUT) {
      this.hearPut(id, told);
      return;
    }
    if (!this.isHost && link.covers(id, path)) return;
    const value = typeof told === 'number' ? told + link.steps(id, path) : told;
    if (POSED.has(path)) this.glides.delete(id);
    this.apply({ op: 'set', id, path, value });
    for (const op of link.below(id, path)) if (!this.isHost || op.step !== undefined) this.again(op);
    if (JUDGED.has(path)) this.judged(id);
    if (!this.isHost) return;
    const raw = JSON.stringify(value);
    for (const other of this.links) if (other !== link || link.crosses(id, path)) other.write(id, path, raw, undefined);
  }

  hearStep(link, id, path, delta) {
    const row = this.step(id, path, delta);
    if (!row || !this.isHost) return;
    const runner = this.runner(row);
    const raw = JSON.stringify(valueAt(row.data, path));
    for (const other of this.links) other.write(id, path, raw, other !== link && other.number === runner ? delta : undefined);
  }

  judged(id) {
    const row = this.world.row(id);
    if (row) this.world.reassigned(row);
  }

  hearBorn(link, record) {
    this.apply(record);
    if (!this.isHost) return;
    const raw = JSON.stringify(['m', record]);
    for (const other of this.links) if (other !== link) other.born(record.id, raw);
  }

  hearGone(link, id) {
    this.forget(id);
    this.apply({ op: 'destroy', id });
    if (this.isHost) for (const other of this.links) if (other !== link) other.gone(id);
  }

  hearBody(link, op) {
    const [, number, info, data] = op;
    if (number === this.number) return;
    if (link.gathering) {
      link.gathering.bodies.push(op);
      return;
    }
    const raw = JSON.stringify(op);
    this.here.add(number);
    this.joined.set(number, raw);
    this.infos.set(number, info);
    this.world.join({ ...info, isLocal: false, state: data.state, at: null, data });
    this.seat(number, data);
    if (this.isHost) this.tell(raw, link);
  }

  seat(number, { parent }) {
    const row = this.world.row(PLAYER + clientOf(number));
    if (!row || typeof parent !== 'string') return;
    const seat = this.world.named(parent, row.place);
    if (seat && row.parent !== seat) this.apply({ op: 'set', id: row.id, path: 'parent', value: parent });
  }

  hearPose(link, id, time, pose, now, final) {
    const row = this.began ? this.world.row(id) : null;
    if (!row || this.runs(row) || (this.isHost && this.runner(row) !== link.number)) return;
    let glide = this.glides.get(id);
    if (!glide) this.glides.set(id, glide = new Glide());
    const shared = now + this.shift;
    if (shared < glide.heldUntil && !final) return;
    if (glide.count > 0 && !final && time <= glide.times[glide.count - 1]) return;
    glide.hear(time, pose, shared, final);
    glide.heardAt = shared;
    if (!this.isHost) return;
    if (final) {
      this.movers.delete(id);
      this.tell(JSON.stringify(['p', id, time, pose]), link);
      return;
    }
    let mover = this.movers.get(id);
    if (!mover) this.movers.set(id, mover = { row, pose: new Float64Array(POSE_WIDTH), time: 0, serial: 0, from: link, movedAt: 0 });
    mover.pose.set(pose);
    this.serial += 1;
    mover.serial = this.serial;
    mover.from = link;
    mover.time = time;
    mover.movedAt = shared;
  }

  show() {
    if (this.glides.size === 0) return;
    const now = this.shared;
    const { pool, records } = this;
    let count = 0;
    for (const [id, glide] of this.glides) {
      if (glide.count === 0) {
        if (now > glide.heldUntil + FORGET_MS) this.glides.delete(id);
        continue;
      }
      if (glide.shown) {
        if (now - glide.heardAt > FORGET_MS) this.glides.delete(id);
        if (glide.settled) continue;
      }
      const record = pool[count] ??= { op: 'pose', id: '', all: new Float64Array(POSE_WIDTH) };
      if (!record.feet) Object.assign(record, { feet: record.all.subarray(0, 3), turn: record.all.subarray(3, 7), velocity: record.all.subarray(7, 10), spin: record.all.subarray(10, 13) });
      record.id = id;
      glide.shown = glide.show(now, record.all);
      records[count] = record;
      count += 1;
    }
    records.length = count;
    if (count > 0) this.world.apply(records);
  }

  eyeOf(number) {
    const row = this.world.row(PLAYER + clientOf(number));
    if (!row) return null;
    let eye = this.eyes.get(number);
    if (!eye) this.eyes.set(number, eye = { row, pose: new Float64Array(3) });
    eye.row = row;
    const { feet } = this.world.columns;
    for (let i = 0; i < 3; i += 1) eye.pose[i] = feet[row.num * 3 + i];
    return eye;
  }
}
