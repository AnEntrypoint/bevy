import { Reader, Writer } from '../../spawn/net/bytes.mjs';
import { Link, PACKET } from '../../spawn/net/link.mjs';
import { POSE_WIDTH } from './glide.mjs';

const WORDS = 0;
const BEAT = 1;
const MOTION = 2;
const FRAME_BYTES = 15000;
const WINDOW_BYTES = 98304;
const FLUSH_MS = 45;
const BEAT_MS = 250;
const MOTION_MS = 45;
const MOTION_BYTES = 1100;
const MOTION_PACKETS = 4;
const LEAST_ROOM = 0.1;
const CROWDED_MS = 120;
const ENTRY_BYTES = 48;
const FAR_M = 100;
const OUT_OF_SIGHT_M = 400;
const TURN_GRAIN = 32767;
const VELOCITY_GRAIN = 64;
const SPIN_GRAIN = 8;
const MOVES = 1;
const SPINS = 2;

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const under = (path, top) => path.length > top.length && path.startsWith(top) && path.charCodeAt(top.length) === 46;
const grain = (value, by) => Math.max(-32768, Math.min(32767, Math.round(value * by)));

export class RowLink {
  constructor(rows, { to, sure, epoch, now, host }) {
    Object.assign(this, { rows, replica: rows, to, sure, epoch, host });
    this.pace = { rtt: 0, rate: 0 };
    this.stats = { bytes: 0, bytesIn: 0, packets: 0, words: 0, moves: 0 };
    this.delay = 0;
    this.heardAt = now;
    this.heardSeq = 0;
    this.seq = 0;
    this.streams = [];
    this.ready = false;
    this.out = [];
    this.latest = new Map();
    this.open = new Map();
    this.flown = [];
    this.queue = [];
    this.flying = [];
    this.inFlight = 0;
    this.heardWindow = 0;
    this.parts = [];
    this.flushedAt = this.beatAt = this.motionAt = -Infinity;
    this.owes = false;
    this.echo = null;
    this.shift = null;
    this.shiftRtt = Infinity;
    this.shiftAt = -Infinity;
    this.worldNow = this.worldNowAt = 0;
    this.names = new Map();
    this.nameCount = 0;
    this.heardNames = new Map();
    this.told = new Map();
    this.turn = 0;
    this.gathering = null;
    this.room = 1;
    this.credit = 0;
    this.quickest = Infinity;
    this.writer = new Writer();
    this.pose = new Float64Array(POSE_WIDTH);
  }

  push(op) {
    this.out.push(op);
    return op;
  }

  say(raw) {
    this.push({ raw });
  }

  gone(id) {
    this.latest.delete(id);
    this.open.delete(id);
    this.names.delete(id);
    this.say(JSON.stringify(['d', id]));
  }

  born(id, raw) {
    this.latest.delete(id);
    this.say(raw);
  }

  write(id, path, raw, step) {
    let its = this.latest.get(id);
    if (!its) this.latest.set(id, its = new Map());
    const known = its.get(path);
    if (known && (known.step === undefined) === (step === undefined)) {
      if (step === undefined) known.value = raw;
      else known.step += step;
      return;
    }
    for (const other of its.keys()) if (other === path || under(other, path) || under(path, other)) its.delete(other);
    const op = this.push({ id, path, value: raw, step });
    its.set(path, op);
    let open = this.open.get(id);
    if (!open) this.open.set(id, open = []);
    open.push(op);
  }

  steps(id, path) {
    let sum = 0;
    for (const op of this.open.get(id) ?? []) if (op.path === path && op.step !== undefined) sum += op.step;
    return sum;
  }

  covers(id, path) {
    return this.open.get(id)?.some((op) => op.step === undefined && (op.path === path || under(path, op.path))) ?? false;
  }

  crosses(id, path) {
    return this.open.get(id)?.some((op) => op.path === path || under(op.path, path) || under(path, op.path)) ?? false;
  }

  below(id, path) {
    return this.open.get(id)?.filter((op) => under(op.path, path)) ?? [];
  }

  isPast(seq) {
    return !this.rows.untold.has(this) && (this.heardWindow >= seq || (this.heardWindow === this.seq && this.out.length === 0 && this.queue.length === 0));
  }

  note(kind, bytes) {
    this.say(JSON.stringify(['t', kind, decoder.decode(bytes)]));
  }

  text(op) {
    if (op.raw !== undefined) return op.raw;
    const head = `${JSON.stringify(op.id)},${JSON.stringify(op.path)}`;
    if (op.step !== undefined) return `["+",${head},${JSON.stringify(op.step)}]`;
    return op.value === undefined ? `["s",${head}]` : `["s",${head},${op.value}]`;
  }

  flush(now) {
    if (this.out.length === 0 || this.queue.length > 0 || now - this.flushedAt < FLUSH_MS) return;
    this.flushedAt = now;
    this.seq += 1;
    let body = `[${this.heardSeq}`;
    for (const op of this.out) {
      body += `,${this.text(op)}`;
      op.seq = this.seq;
      this.flown.push(op);
    }
    body += ']';
    this.out.length = 0;
    this.latest.clear();
    const bytes = encoder.encode(body);
    this.stats.words += bytes.length;
    for (let from = 0; from < bytes.length; from += FRAME_BYTES) {
      const piece = bytes.subarray(from, from + FRAME_BYTES);
      const last = from + FRAME_BYTES >= bytes.length;
      const w = new Writer(piece.length + 16);
      w.u8(PACKET);
      w.u32(this.epoch);
      w.u8(WORDS);
      w.u8(last ? 1 : 0);
      w.uint(this.seq);
      w.raw(piece);
      this.queue.push({ seq: this.seq, last, bytes: w.done() });
    }
  }

  pour() {
    while (this.queue.length > 0 && this.inFlight < WINDOW_BYTES) {
      const [frame] = this.queue;
      if (!this.sure(frame.bytes)) return;
      this.queue.shift();
      this.count(frame.bytes);
      this.inFlight += frame.bytes.length;
      this.flying.push(frame);
    }
  }

  count(bytes) {
    const { traffic } = this.rows;
    this.stats.bytes += bytes.length;
    this.stats.packets += 1;
    traffic.netOutBytes += bytes.length;
    traffic.netOutMessages += 1;
  }

  send(now) {
    this.flush(now);
    this.pour();
    if (now - this.motionAt >= MOTION_MS) this.sendMotion(now);
    if (now - this.beatAt >= (this.owes ? FLUSH_MS : BEAT_MS)) this.sendBeat(now);
  }

  sendBeat(now) {
    const w = this.writer.reset();
    this.beatAt = now;
    this.owes = false;
    w.u8(PACKET);
    w.u32(this.epoch);
    w.u8(BEAT);
    w.f64(now + this.rows.shift);
    w.f64(this.rows.memory.now());
    w.uint(this.framesHeard ?? 0);
    w.uint(Math.round(now) % 65536);
    w.u8(this.echo ? 1 : 0);
    if (this.echo) {
      w.uint(this.echo.sent);
      w.uint(Math.max(0, Math.round(now - this.echo.at)));
    }
    const bytes = w.done();
    this.count(bytes);
    this.to(bytes);
  }

  nameOf(id) {
    let at = this.names.get(id);
    if (at === undefined) {
      this.nameCount += 1;
      at = this.nameCount;
      this.names.set(id, at);
      this.say(JSON.stringify(['n', at, id]));
    }
    return at;
  }

  sees(mover, eye) {
    const { row } = mover;
    if (row.audience === 'all' || row.kind === 'player' || eye === null || row.parent) return 1;
    if (row.place !== eye.row.place) return 0;
    const far = Math.hypot(mover.pose[0] - eye.pose[0], mover.pose[1] - eye.pose[1], mover.pose[2] - eye.pose[2]);
    return far > OUT_OF_SIGHT_M ? 0 : far > FAR_M ? 4 : 1;
  }

  sendMotion(now) {
    const { movers } = this.rows;
    if (movers.size === 0) return;
    this.motionAt = now;
    this.credit = Math.min(MOTION_PACKETS, this.credit + this.room);
    if (this.credit <= 0) return;
    this.turn += 1;
    const eye = this.host ? this.rows.eyeOf(this.number) : null;
    let w = null;
    for (const mover of movers.values()) {
      if (mover.from === this || this.told.get(mover) === mover.serial) continue;
      const every = this.sees(mover, eye);
      if (every === 0 || (this.turn + mover.row.num) % every !== 0) continue;
      if (w !== null && w.at + ENTRY_BYTES > MOTION_BYTES) {
        this.launch(w);
        w = null;
        if (this.credit <= 0) break;
      }
      if (w === null) w = this.motionHead(now);
      this.putMover(w, mover, now);
      this.told.delete(mover);
      this.told.set(mover, mover.serial);
    }
    if (w !== null) this.launch(w);
    if (this.credit <= 0) this.rows.rotate();
    if (this.told.size > movers.size * 2 + 64) for (const mover of this.told.keys()) if (movers.get(mover.row.id) !== mover) this.told.delete(mover);
  }

  motionHead(now) {
    const w = this.writer.reset();
    w.u8(PACKET);
    w.u32(this.epoch);
    w.u8(MOTION);
    w.f64(now + this.rows.shift);
    return w;
  }

  putMover(w, mover, now) {
    const { pose } = mover;
    this.stats.moves += 1;
    w.uint(this.nameOf(mover.row.id));
    w.uint(Math.max(0, Math.round(now + this.rows.shift - mover.time)));
    const moves = pose[7] !== 0 || pose[8] !== 0 || pose[9] !== 0;
    const spins = pose[10] !== 0 || pose[11] !== 0 || pose[12] !== 0;
    w.u8((moves ? MOVES : 0) | (spins ? SPINS : 0));
    for (let i = 0; i < 3; i += 1) w.f32(pose[i]);
    for (let i = 3; i < 7; i += 1) w.int(grain(pose[i], TURN_GRAIN));
    if (moves) for (let i = 7; i < 10; i += 1) w.int(grain(pose[i], VELOCITY_GRAIN));
    if (spins) for (let i = 10; i < 13; i += 1) w.int(grain(pose[i], SPIN_GRAIN));
  }

  launch(w) {
    const bytes = w.done();
    this.credit -= bytes.length / MOTION_BYTES;
    this.count(bytes);
    this.to(bytes);
  }

  hear(bytes, now) {
    const r = new Reader(bytes);
    r.u8();
    r.u32();
    this.heardAt = now;
    this.stats.bytesIn += bytes.length;
    this.rows.traffic.netInBytes += bytes.length;
    this.rows.traffic.netInMessages += 1;
    const kind = r.u8();
    if (kind === WORDS) this.hearWords(r);
    else if (kind === BEAT) this.hearBeat(r, now);
    else if (kind === MOTION) this.hearMotion(r, now);
    else throw new RangeError(`a packet of kind ${kind}`);
  }

  hearWords(r) {
    const last = r.u8() === 1;
    const seq = r.uint();
    this.framesHeard = (this.framesHeard ?? 0) + 1;
    this.owes = true;
    this.parts.push(r.raw(r.left).slice());
    if (!last) return;
    const w = new Writer(this.parts.reduce((sum, part) => sum + part.length, 0));
    for (const part of this.parts) w.raw(part);
    this.parts.length = 0;
    const [ack, ...ops] = JSON.parse(decoder.decode(w.bytes.subarray(0, w.at)));
    this.heardSeq = seq;
    this.rows.hear(this, ack, ops);
  }

  landed(ack) {
    while (this.flown.length > 0 && this.flown[0].seq <= ack) {
      const op = this.flown.shift();
      const open = this.open.get(op.id);
      const at = open ? open.indexOf(op) : -1;
      if (at < 0) continue;
      open.splice(at, 1);
      if (open.length === 0) this.open.delete(op.id);
    }
  }

  hearBeat(r, now) {
    const theirTime = r.f64();
    const theirNow = r.f64();
    const frames = r.uint();
    const sent = r.uint();
    if (r.u8() === 1) {
      const mine = r.uint();
      const held = r.uint();
      const rtt = ((Math.round(now) - mine + 131072) % 65536) - held;
      if (rtt >= 0 && rtt < 20000) {
        this.pace.rtt = this.pace.rtt === 0 ? rtt : this.pace.rtt * 0.9 + rtt * 0.1;
        this.learnShift(theirTime, theirNow, rtt, now);
        this.quickest = Math.min(rtt, this.quickest + 0.5);
        this.room = rtt > this.quickest + CROWDED_MS ? Math.max(LEAST_ROOM, this.room * 0.8) : Math.min(MOTION_PACKETS, this.room + 0.1);
      }
    } else if (this.shift === null) {
      this.learnShift(theirTime, theirNow, 0, now);
      this.shiftRtt = Infinity;
    }
    this.echo = { sent, at: now };
    this.framesLanded ??= 0;
    while (this.framesLanded < frames && this.flying.length > 0) {
      const frame = this.flying.shift();
      this.framesLanded += 1;
      this.inFlight -= frame.bytes.length;
      if (frame.last) this.heardWindow = frame.seq;
    }
  }

  hearMotion(r, now) {
    const theirTime = r.f64();
    const { pose } = this;
    while (r.left > 0) {
      const id = this.heardNames.get(r.uint());
      const time = theirTime - r.uint();
      const flags = r.u8();
      for (let i = 0; i < 3; i += 1) pose[i] = r.f32();
      for (let i = 3; i < 7; i += 1) pose[i] = r.int() / TURN_GRAIN;
      for (let i = 7; i < 10; i += 1) pose[i] = flags & MOVES ? r.int() / VELOCITY_GRAIN : 0;
      for (let i = 10; i < 13; i += 1) pose[i] = flags & SPINS ? r.int() / SPIN_GRAIN : 0;
      if (id !== undefined) this.rows.hearPose(this, id, time, pose, now, false);
    }
  }

  unheard() {
    return [...this.flown, ...this.out];
  }
}

RowLink.prototype.learnShift = Link.prototype.learnShift;
