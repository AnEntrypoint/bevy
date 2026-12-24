import { Reader, Writer } from './bytes.mjs';
import { Pace } from './pace.mjs';

export const PACKET = 0xd5;
const PACKET_MAX = 1120;
const RECORD_MAX = 900;
const CHUNK = 760;
const BIG_CELL = 180;
const ACK_WINDOW = 32;
const FAST_MS = 50;
const SLOW_MS = 100;
const SLOW_BELOW = 14000;
const ACK_AFTER_MS = 100;
const NUDGE_MS = 250;
const ALIVE_MS = 1000;
const VIEW_MS = 300;
const CHUNK_SHARE = 0.35;
const HAS_VIEW = 1;
const HAS_ECHO = 2;
const HAS_ACK = 4;
const LEVELS = 24;

export const NEW = 1;
export const GONE = 2;
export const HOLD = 4;
export const REST = 8;
export const ACT = 16;
export const ASK = 32;
export const SHAPE = 64;
const AWAY = 3;
const LACK = 4;
const STREAM_STALE_MS = 120000;

const grown = (Kind, old, size) => {
  const out = new Kind(size);
  if (old) out.set(old);
  return out;
};

export class Link {
  constructor(replica, { to, epoch, now, limit, host }) {
    Object.assign(this, { replica, to, epoch, host });
    this.pace = new Pace(now, limit);
    this.states = replica.props.map(() => null);
    this.propWords = Math.ceil(replica.props.length / 32);
    this.size = 0;
    this.known = null;
    this.tops = null;
    this.topFly = null;
    this.topSeq = null;
    this.queued = null;
    this.since = null;
    this.rowProps = null;
    this.fit(replica.size);
    this.queue = [];
    this.levels = Array.from({ length: LEVELS }, () => []);
    this.seq = 0;
    this.heardSeq = 0;
    this.heardBits = 0;
    this.owesAck = false;
    this.packets = new Map();
    this.gones = new Map();
    this.names = new Map();
    this.nameSure = [];
    this.nameList = [];
    this.namesHeard = [];
    this.newNames = [];
    this.streams = [];
    this.nextStream = 1;
    this.incoming = new Map();
    this.finished = new Set();
    this.noteOut = 0;
    this.noteIn = 0;
    this.notesWaiting = new Map();
    this.carried = new Map();
    this.offered = new Set();
    this.listed = false;
    this.view = null;
    this.viewAt = -Infinity;
    this.sentAt = -Infinity;
    this.heardAt = now;
    this.echo = null;
    this.shift = null;
    this.shiftRtt = Infinity;
    this.shiftAt = 0;
    this.delay = 6;
    this.writer = new Writer();
    this.body = new Writer();
    this.scratch = new Writer();
    this.stats = { packets: 0, lost: 0, records: 0, bytes: 0, bytesIn: 0 };
  }

  fit(size) {
    if (size <= this.size) return;
    this.size = size;
    this.known = grown(Uint8Array, this.known, size);
    this.tops = grown(Uint8Array, this.tops, size);
    this.topFly = grown(Uint8Array, this.topFly, size);
    this.topSeq = grown(Float64Array, this.topSeq, size);
    this.queued = grown(Uint8Array, this.queued, size);
    this.since = grown(Float64Array, this.since, size);
    this.rowProps = grown(Uint32Array, this.rowProps, size * this.propWords);
    for (const state of this.states) if (state) this.fitState(state);
  }

  fitState(state) {
    const { words } = state;
    state.dirty = grown(Uint32Array, state.dirty, this.size * words);
    state.fly = grown(Uint32Array, state.fly, this.size * words);
    state.sets = grown(Uint32Array, state.sets, this.size * words);
    state.seq = grown(Float64Array, state.seq, this.size);
    state.rough = grown(Uint8Array, state.rough, this.size);
    if (!this.host) state.cellSeq = grown(Uint32Array, state.cellSeq, this.size * state.bits);
  }

  state(prop) {
    let state = this.states[prop.index];
    if (!state) {
      state = { words: prop.words, bits: prop.cells.length + 1, cellSeq: null, dirty: null, fly: null, sets: null, seq: null, rough: null, roughs: [] };
      this.fitState(state);
      this.states[prop.index] = state;
    }
    return state;
  }

  wake(row) {
    if (this.queued[row]) return;
    this.queued[row] = 1;
    if (this.since[row] === 0) this.since[row] = this.replica.tick;
    this.queue.push(row);
  }

  sees(row, prop = null) {
    const { replica } = this;
    if (replica.secret[row] && !(replica.tellsHost && (!this.host || this.number === replica.ida[row]))) return false;
    return prop === null || prop.source.secret !== true || replica.ownerOf(row) === (this.host ? this.number : replica.number);
  }

  mark(prop, row, mask, asSet) {
    if (!this.sees(row, prop)) return;
    const state = this.state(prop);
    const at = row * prop.words;
    for (let w = 0; w < prop.words; w += 1) {
      state.dirty[at + w] |= mask[w];
      if (asSet) state.sets[at + w] |= mask[w];
    }
    this.rowProps[row * this.propWords + (prop.index >>> 5)] |= 1 << (prop.index & 31);
    this.wake(row);
  }

  markTop(row, bits) {
    if (!this.sees(row)) return;
    this.tops[row] |= bits;
    this.wake(row);
  }

  markWhole(row) {
    for (const prop of this.replica.props) if (prop.has !== null && prop.has[row]) this.mark(prop, row, prop.every, true);
    this.markTop(row, HOLD | SHAPE);
  }

  pending(prop, row, word) {
    const state = this.states[prop.index];
    if (!state) return 0;
    const at = row * prop.words + word;
    return state.dirty[at] | state.fly[at];
  }

  setPending(prop, row, word) {
    const state = this.states[prop.index];
    if (!state) return 0;
    const at = row * prop.words + word;
    return (state.dirty[at] | state.fly[at]) & state.sets[at];
  }

  topPending(row, bits) {
    return ((this.tops[row] | this.topFly[row]) & bits) !== 0;
  }

  dropSets(row) {
    let some = 0;
    for (const prop of this.replica.props) {
      const state = this.states[prop.index];
      if (!state) continue;
      const at = row * prop.words;
      for (let w = 0; w < prop.words; w += 1) {
        some |= state.sets[at + w] & (state.dirty[at + w] | state.fly[at + w]);
        const carried = this.carriedWord(prop, row, w);
        const keep = ~state.sets[at + w] | carried;
        state.dirty[at + w] &= keep;
        state.fly[at + w] &= keep;
        state.sets[at + w] &= carried;
      }
    }
    return some !== 0;
  }

  carriedWord(prop, row, word) {
    let bits = 0;
    for (const load of this.carried.get(row) ?? []) for (const part of load.parts) if (part.prop === prop) bits |= part.mask[word];
    return bits;
  }

  isIdle(row) {
    if (this.queued[row] || this.topFly[row] || this.tops[row]) return false;
    for (const prop of this.replica.props) {
      const state = this.states[prop.index];
      if (!state) continue;
      for (let w = 0; w < prop.words; w += 1) if (state.dirty[row * prop.words + w] | state.fly[row * prop.words + w]) return false;
    }
    return true;
  }

  forget(row) {
    for (const state of this.states) {
      if (!state) continue;
      const at = row * state.words;
      for (let w = 0; w < state.words; w += 1) state.dirty[at + w] = state.fly[at + w] = state.sets[at + w] = 0;
      state.seq[row] = 0;
      state.rough[row] = 0;
    }
    const at = row * this.propWords;
    for (let w = 0; w < this.propWords; w += 1) this.rowProps[at + w] = 0;
    this.offered.delete(row);
    this.known[row] = this.tops[row] = this.topFly[row] = 0;
    this.topSeq[row] = this.since[row] = 0;
    for (const load of this.carried.get(row) ?? []) this.drop(load.stream);
    this.carried.delete(row);
  }

  drop(stream) {
    const at = this.streams.indexOf(stream);
    if (at >= 0) this.streams.splice(at, 1);
  }

  tellGone(a, n, away = false) {
    this.gones.set(`${a}:${n}`, { a, n, away, lack: false, state: 0 });
  }

  tellLack(a, n) {
    const key = `${a}:${n}`;
    if (!this.gones.has(key)) this.gones.set(key, { a, n, away: false, lack: true, state: 0 });
  }

  isPast(seq, tick) {
    const [oldest] = this.packets.keys();
    return this.seq >= seq && (oldest === undefined || oldest > seq) && this.queue.every((row) => this.since[row] > tick);
  }

  offer(row) {
    if (!this.sees(row)) return;
    if (this.known[row] === 2) this.known[row] = 0;
    this.offered.add(row);
    this.markTop(row, HOLD | SHAPE);
  }

  mayKnow(row) {
    return this.known[row] !== 0 || this.carried.has(row) || (this.tops[row] & SHAPE) !== 0;
  }

  isGoing(a, n) {
    return this.gones.size !== 0 && this.gones.get(`${a}:${n}`)?.lack === false;
  }

  author(number) {
    if (number === 0) return 0;
    let at = this.names.get(number);
    if (at === undefined) {
      at = this.nameList.length;
      this.names.set(number, at);
      this.nameList.push(number);
      this.nameSure.push(false);
    }
    if (!this.nameSure[at] && !this.newNames.includes(at)) this.newNames.push(at);
    return at + 1;
  }

  authorAt(at) {
    if (at === 0) return 0;
    const number = this.namesHeard[at - 1];
    if (number === undefined) throw new RangeError('a packet names an unknown maker');
    return number;
  }

  putThing(w, ref) {
    const row = this.replica.rowOfRef(ref);
    if (row < 0) {
      w.uint(0);
      w.uint(0);
      return;
    }
    this.putId(w, this.replica.ida[row], this.replica.idn[row]);
  }

  putId(w, a, n) {
    w.uint(this.author(a));
    w.uint(n >= 2147483648 ? (n - 2147483648) * 2 + 1 : n * 2);
  }

  takeThing(r) {
    const a = this.authorAt(r.uint());
    const half = r.uint();
    const n = half % 2 === 1 ? (half - 1) / 2 + 2147483648 : half / 2;
    return a === 0 && n === 0 ? null : { a, n };
  }

  note(kind, bytes) {
    this.noteOut += 1;
    const w = new Writer(bytes.length + 8);
    w.uint(this.noteOut);
    w.u8(kind);
    w.raw(bytes);
    this.stream(0, w.done(), true, null);
  }

  stream(type, bytes, first, done) {
    const count = Math.max(1, Math.ceil(bytes.length / CHUNK));
    const out = { id: this.nextStream, type, bytes, count, left: count, wants: Array.from({ length: count }, (_, i) => count - 1 - i), done };
    this.nextStream += 1;
    if (first) this.streams.splice(this.streams.findLastIndex((other) => other.type === 0) + 1, 0, out);
    else this.streams.push(out);
    return out;
  }

  carry(row, parts, bytes, whole) {
    const gen = this.replica.gen[row];
    const load = { gen, parts, whole, stream: null };
    this.carried.set(row, [...(this.carried.get(row) ?? []), load]);
    load.stream = this.stream(1, bytes, false, () => {
      if (this.replica.gen[row] !== gen) return;
      const rest = (this.carried.get(row) ?? []).filter((other) => other !== load);
      if (rest.length === 0) this.carried.delete(row);
      else this.carried.set(row, rest);
      for (const { prop, mask } of parts) {
        const state = this.state(prop);
        for (let w = 0; w < prop.words; w += 1) {
          state.fly[row * prop.words + w] &= ~mask[w];
          this.clearSets(state, row * prop.words + w);
        }
      }
      if (whole) this.known[row] = 2;
      this.wake(row);
    });
  }

  clearSets(state, at) {
    state.sets[at] &= state.dirty[at] | state.fly[at];
  }

  send(now, viewer) {
    const { pace } = this;
    pace.refill(now);
    const gap = pace.rate < SLOW_BELOW ? SLOW_MS : FAST_MS;
    if (now - this.sentAt < gap - 4) return;
    this.settleRough();
    const urgent = this.owesAck && now - this.sentAt >= ACK_AFTER_MS;
    const stale = now - this.sentAt >= (this.packets.size > 0 ? NUDGE_MS : ALIVE_MS);
    const work = this.queue.length > 0 || this.streams.length > 0 || this.gones.size > 0;
    let sent = false;
    if (work && pace.room > 200) {
      this.sortQueue();
      pace.hungry = true;
      for (let turn = 0; turn < 64 && pace.room > 200; turn += 1) {
        const outcome = this.packet(now, viewer, Math.min(PACKET_MAX, Math.max(400, pace.room)));
        if (outcome === 0) {
          pace.hungry = false;
          break;
        }
        sent = true;
        if (outcome < 0) break;
      }
      this.unsortQueue();
    }
    if (!sent && (urgent || stale)) this.packet(now, viewer, PACKET_MAX, true);
  }

  settleRough() {
    const { replica } = this;
    for (const prop of replica.gliders) {
      const state = this.states[prop.index];
      if (!state || state.roughs.length === 0) continue;
      let kept = 0;
      for (let i = 0; i < state.roughs.length; i += 1) {
        const row = state.roughs[i];
        if (!state.rough[row]) continue;
        if (replica.isStill(prop, row)) {
          state.rough[row] = 0;
          this.mark(prop, row, prop.cellsOnly, !this.host);
        } else {
          state.roughs[kept] = row;
          kept += 1;
        }
      }
      state.roughs.length = kept;
    }
  }

  sortQueue() {
    const { queue, levels, replica } = this;
    for (const level of levels) level.length = 0;
    for (let i = 0; i < queue.length; i += 1) {
      const row = queue[i];
      if (!replica.alive[row]) {
        this.queued[row] = 0;
        continue;
      }
      const waited = Math.max(1, replica.tick - this.since[row] + 1);
      const score = waited * replica.nearness(row, this.view) * (this.known[row] ? 1 : 0.7);
      const level = Math.max(0, Math.min(LEVELS - 1, 12 - Math.round(Math.log2(score) * 1.2)));
      levels[level].push(row);
    }
    queue.length = 0;
    this.level = 0;
    this.place = 0;
  }

  unsortQueue() {
    for (let level = this.level; level < LEVELS; level += 1) {
      const rows = this.levels[level];
      for (let i = level === this.level ? this.place : 0; i < rows.length; i += 1) this.queue.push(rows[i]);
    }
  }

  packet(now, viewer, most, bare = false) {
    const { body, writer } = this;
    body.reset();
    this.newNames.length = 0;
    const log = { size: 0, items: [], tops: [], gones: [], names: null, chunks: [], at: 0, delivered: 0, deliveredAt: 0, hungry: false };
    const limit = most - 60;
    if (!bare) {
      this.putGones(body, log, limit);
      body.u8(255);
      this.putChunks(body, log, this.done() ? limit : this.seq % 2 === 0 || this.streams[0]?.type === 0 ? limit * CHUNK_SHARE : 0, limit);
      this.putRecords(body, log, limit);
      this.putChunks(body, log, limit, limit);
    } else {
      body.u8(255);
    }
    const some = log.items.length + log.tops.length + log.gones.length + log.chunks.length > 0;
    if (!some && !bare) return 0;
    this.seq += 1;
    log.names = this.newNames.slice();
    writer.reset();
    writer.u8(PACKET);
    writer.u32(this.epoch);
    const showsView = viewer !== null && !this.host && now - this.viewAt >= VIEW_MS;
    const flags = (showsView ? HAS_VIEW : 0) | (this.echo ? HAS_ECHO : 0) | (this.heardSeq ? HAS_ACK : 0);
    writer.u8(flags);
    writer.uint(this.seq);
    if (flags & HAS_ACK) {
      writer.uint(this.heardSeq);
      writer.u32(this.heardBits);
    }
    writer.f64(now + this.replica.shift);
    writer.f64(this.replica.memory.now());
    if (this.echo) {
      writer.uint(this.echo.sent);
      writer.uint(Math.max(0, Math.round(now - this.echo.at)));
    }
    writer.uint(Math.round(now) % 65536);
    if (showsView) {
      this.viewAt = now;
      writer.int(viewer[0]);
      for (let i = 1; i < 4; i += 1) writer.f32(viewer[i]);
    }
    writer.uint(log.names.length);
    for (const at of log.names) {
      writer.uint(at);
      writer.u32(this.nameList[at]);
    }
    writer.raw(body.bytes.subarray(0, body.at));
    log.size = writer.at + 40;
    this.owesAck = false;
    this.sentAt = now;
    this.pace.spend(log, now);
    this.packets.set(this.seq, log);
    this.stats.packets += 1;
    this.stats.bytes += writer.at;
    if (this.to(writer.done())) return 1;
    this.settlePacket(this.seq, false, now);
    return -1;
  }

  done() {
    for (let level = this.level ?? LEVELS; level < LEVELS; level += 1) if (this.levels[level].length > (level === this.level ? this.place : 0)) return false;
    return true;
  }

  putGones(w, log, limit) {
    for (const gone of this.gones.values()) {
      if (gone.state !== 0) continue;
      if (w.at > limit - 16) return;
      w.u8(gone.lack ? LACK : gone.away ? AWAY : GONE);
      this.putId(w, gone.a, gone.n);
      gone.state = 1;
      log.gones.push(gone);
    }
  }

  putChunks(w, log, until, limit) {
    for (const stream of this.streams) {
      while (stream.wants.length > 0) {
        const i = stream.wants[stream.wants.length - 1];
        const from = i * CHUNK;
        const part = stream.bytes.subarray(from, Math.min(stream.bytes.length, from + CHUNK));
        const fits = w.at + part.length + 12 <= limit || (w.at < 12 && limit > 300);
        if (w.at >= until || !fits) return;
        stream.wants.pop();
        w.u8(128 + stream.type);
        w.uint(stream.id);
        w.uint(i);
        w.uint(stream.count);
        w.blob(part);
        log.chunks.push(stream, i);
      }
    }
  }

  putRecords(w, log, limit) {
    while (this.level < LEVELS) {
      const rows = this.levels[this.level];
      while (this.place < rows.length) {
        const row = rows[this.place];
        const room = limit - w.at;
        if (room < 24) return;
        const outcome = this.replica.alive[row] ? this.record(w, log, row, room) : true;
        if (!outcome) return;
        this.place += 1;
        this.queued[row] = 0;
        this.since[row] = 0;
      }
      this.level += 1;
      this.place = 0;
    }
  }

  takes(prop, row, carried, out) {
    const state = this.states[prop.index];
    const at = row * prop.words;
    let some = 0;
    if (carried && !prop.has?.[row] && carried.some((load) => load.parts.some((part) => part.prop === prop))) return false;
    for (let w = 0; w < prop.words; w += 1) {
      out[w] = state === null || state === undefined ? 0 : state.dirty[at + w];
      if (carried) for (const load of carried) for (const part of load.parts) if (part.prop === prop) out[w] &= ~part.mask[w];
      some |= out[w];
    }
    return some !== 0;
  }

  record(w, log, row, room) {
    const { replica } = this;
    const carried = this.carried.get(row);
    if (carried?.some((load) => load.whole)) return true;
    const fresh = this.known[row] === 0;
    if (fresh) {
      for (const prop of replica.props) if (prop.has !== null && prop.has[row]) this.mark(prop, row, prop.every, true);
      this.tops[row] |= HOLD;
    }
    const parts = [];
    for (let word = 0; word < this.propWords; word += 1) {
      let bits = this.rowProps[row * this.propWords + word];
      while (bits !== 0) {
        const bit = 31 - Math.clz32(bits & -bits);
        bits &= bits - 1;
        const prop = replica.props[word * 32 + bit];
        const mask = new Uint32Array(prop.words);
        if (this.takes(prop, row, carried, mask)) parts.push({ prop, mask });
      }
    }
    const top = this.tops[row] | (fresh ? NEW : 0);
    if (parts.length === 0 && top === 0) return true;
    const { scratch } = this;
    scratch.reset();
    const sizes = [];
    replica.putRecord(scratch, this, row, top, parts, sizes);
    if (scratch.at > RECORD_MAX) return this.split(w, log, row, room, { top, parts, sizes, fresh });
    if (scratch.at > room) return false;
    w.raw(scratch.bytes.subarray(0, scratch.at));
    this.stats.records += 1;
    for (const { prop, mask } of parts) {
      this.launch(prop, row, mask, this.seq + 1);
      log.items.push(row, replica.gen[row], prop.index, ...mask);
    }
    this.clearRowProps(row);
    if (top !== 0) {
      this.tops[row] = 0;
      this.topFly[row] = top;
      this.topSeq[row] = this.seq + 1;
      if (fresh) this.known[row] = 1;
      log.tops.push(row, replica.gen[row], top);
    }
    return true;
  }

  launch(prop, row, mask, seq) {
    const state = this.state(prop);
    const at = row * prop.words;
    for (let w = 0; w < prop.words; w += 1) {
      state.dirty[at + w] &= ~mask[w];
      state.fly[at + w] |= mask[w];
    }
    state.seq[row] = seq;
    if (state.cellSeq === null) return;
    for (let bit = 0; bit < state.bits; bit += 1) if ((mask[bit >>> 5] >>> (bit & 31)) & 1) state.cellSeq[row * state.bits + bit] = seq === Infinity ? 0 : seq;
  }

  landed(prop, state, row, seq, mask, from, w) {
    if (state.cellSeq === null) return state.seq[row] === seq ? -1 : 0;
    let done = 0;
    let bits = mask[from + w];
    while (bits !== 0) {
      const bit = 31 - Math.clz32(bits & -bits);
      bits &= bits - 1;
      if (state.cellSeq[row * state.bits + w * 32 + bit] === seq) done |= 1 << bit;
    }
    return done;
  }

  clearRowProps(row) {
    for (let word = 0; word < this.propWords; word += 1) {
      let bits = this.rowProps[row * this.propWords + word];
      while (bits !== 0) {
        const bit = 31 - Math.clz32(bits & -bits);
        bits &= bits - 1;
        const prop = this.replica.props[word * 32 + bit];
        const state = this.states[prop.index];
        let some = 0;
        for (let w = 0; w < prop.words; w += 1) some |= state.dirty[row * prop.words + w];
        if (some === 0) this.rowProps[row * this.propWords + word] &= ~(1 << bit);
      }
    }
  }

  split(w, log, row, room, { top, parts, sizes, fresh }) {
    const { replica, scratch } = this;
    const heavy = [];
    let light = scratch.at;
    for (const { prop, cell, size } of sizes) {
      if (size < BIG_CELL) continue;
      let part = heavy.find((other) => other.prop === prop);
      if (!part) heavy.push(part = { prop, mask: new Uint32Array(prop.words) });
      part.mask[cell.bit >>> 5] |= 1 << (cell.bit & 31);
      light -= size;
    }
    const whole = light > RECORD_MAX || heavy.length === 0;
    const sent = whole ? parts : heavy;
    scratch.reset();
    this.withNames(() => replica.putRecord(scratch, this, row, whole ? top : 0, sent, []));
    for (const { prop, mask } of sent) this.launch(prop, row, mask, Infinity);
    this.carry(row, sent, scratch.done(), whole && fresh);
    if (whole) {
      this.tops[row] = 0;
      this.clearRowProps(row);
      return true;
    }
    return this.record(w, log, row, room);
  }

  withNames(work) {
    const waiting = this.newNames;
    this.newNames = [];
    work();
    for (const at of this.newNames) if (!waiting.includes(at)) waiting.push(at);
    const w = new Writer();
    const named = this.newNames.map((at) => [at, this.nameList[at]]);
    this.newNames = waiting;
    w.uint(named.length);
    for (const [at, number] of named) {
      w.uint(at);
      w.u32(number);
    }
    w.raw(this.scratch.bytes.subarray(0, this.scratch.at));
    this.scratch.reset();
    this.scratch.raw(w.bytes.subarray(0, w.at));
  }

  settlePacket(seq, heard, now) {
    const log = this.packets.get(seq);
    if (!log) return;
    this.packets.delete(seq);
    if (heard) this.pace.heard(log, now);
    else {
      this.pace.missed(log);
      this.stats.lost += 1;
    }
    const { items, tops, chunks } = log;
    const { gen, alive } = this.replica;
    for (let i = 0; i < items.length;) {
      const [row, born, index] = [items[i], items[i + 1], items[i + 2]];
      const prop = this.replica.props[index];
      const state = this.states[index];
      if (alive[row] && gen[row] === born && state) {
        const at = row * prop.words;
        for (let w = 0; w < prop.words; w += 1) {
          const done = this.landed(prop, state, row, seq, items, i + 3, w);
          if (!heard) state.dirty[at + w] |= state.cellSeq === null ? items[i + 3 + w] : done & state.fly[at + w];
          state.fly[at + w] &= this.carried.size === 0 ? ~done : ~done | this.carriedWord(prop, row, w);
          this.clearSets(state, at + w);
        }
        if (!heard) {
          this.rowProps[row * this.propWords + (index >>> 5)] |= 1 << (index & 31);
          this.wake(row);
        }
      }
      i += 3 + prop.words;
    }
    for (let i = 0; i < tops.length; i += 3) {
      const [row, born, bits] = [tops[i], tops[i + 1], tops[i + 2]];
      if (!alive[row] || gen[row] !== born) continue;
      if (this.topSeq[row] === seq) this.topFly[row] = 0;
      if (heard) {
        if (bits & NEW) this.known[row] = 2;
      } else {
        this.tops[row] |= bits & ~NEW;
        if (bits & NEW && this.known[row] === 1) this.known[row] = 0;
        this.wake(row);
      }
    }
    for (const gone of log.gones) {
      if (!heard) gone.state = 0;
      else if (this.gones.get(`${gone.a}:${gone.n}`) === gone) this.gones.delete(`${gone.a}:${gone.n}`);
    }
    if (heard) for (const at of log.names) this.nameSure[at] = true;
    for (let i = 0; i < chunks.length; i += 2) {
      const [stream, part] = [chunks[i], chunks[i + 1]];
      if (!heard) stream.wants.push(part);
      else {
        stream.left -= 1;
        if (stream.left === 0) {
          this.drop(stream);
          stream.done?.();
        }
      }
    }
  }

  hear(bytes, now) {
    const r = new Reader(bytes);
    r.u8();
    r.u32();
    const flags = r.u8();
    const seq = r.uint();
    if (seq <= this.heardSeq) return;
    const jump = seq - this.heardSeq;
    this.heardBits = jump > ACK_WINDOW ? 0 : ((jump === ACK_WINDOW ? 0 : this.heardBits << jump) | (this.heardSeq === 0 ? 0 : 1 << (jump - 1))) >>> 0;
    this.heardSeq = seq;
    this.heardAt = now;
    this.owesAck = true;
    this.stats.bytesIn += bytes.length;
    if (flags & HAS_ACK) this.acked(r.uint(), r.u32(), now);
    const theirTime = r.f64();
    const theirNow = r.f64();
    if (flags & HAS_ECHO) {
      const sent = r.uint();
      const held = r.uint();
      const rtt = ((Math.round(now) - sent + 65536 * 2) % 65536) - held;
      if (rtt >= 0 && rtt < 20000) this.learnShift(theirTime, theirNow, rtt, now);
    } else if (this.shift === null) {
      this.learnShift(theirTime, theirNow, 0, now);
      this.shiftRtt = Infinity;
    }
    this.echo = { sent: r.uint(), at: now };
    if (flags & HAS_VIEW) this.view = [r.int(), r.f32(), r.f32(), r.f32()];
    this.hearNames(r);
    const tick = (theirTime * 60) / 1000;
    this.hearBody(r, tick, theirNow);
  }

  learnShift(theirTime, theirNow, rtt, now) {
    if (rtt > this.shiftRtt * 1.1 + 5 && now - this.shiftAt < 8000) return;
    this.shiftRtt = Math.min(rtt, now - this.shiftAt < 8000 ? this.shiftRtt : rtt);
    this.shiftAt = now;
    this.shift = theirTime + rtt / 2 - now;
    this.worldNow = theirNow + rtt / 2000;
    this.worldNowAt = now;
  }

  hearNames(r) {
    for (let left = r.uint(); left > 0; left -= 1) {
      const at = r.uint();
      this.namesHeard[at] = r.u32();
    }
  }

  acked(newest, bits, now) {
    for (const seq of this.packets.keys()) {
      if (seq > newest) break;
      const back = newest - seq;
      this.settlePacket(seq, back === 0 || (back <= ACK_WINDOW && ((bits >>> (back - 1)) & 1) === 1), now);
    }
  }

  hearBody(r, tick, theirNow) {
    for (;;) {
      const kind = r.u8();
      if (kind === 255) break;
      const id = this.takeThing(r);
      if (!id) continue;
      if (kind === LACK) this.replica.hearLack(this, id);
      else this.replica.hearGone(this, id, kind === AWAY);
    }
    while (r.left > 0) {
      if (r.bytes[r.at] >= 128) this.hearChunk(r, tick, theirNow);
      else this.replica.hearRecord(this, r, tick, theirNow);
    }
  }

  hearChunk(r, tick, theirNow) {
    const type = r.u8() - 128;
    const id = r.uint();
    const at = r.uint();
    const count = r.uint();
    const part = r.blob();
    if (this.finished.has(id) || at >= count || count > 100000) return;
    let stream = this.incoming.get(id);
    if (!stream) {
      for (const [old, other] of this.incoming) if (this.heardAt - other.at > STREAM_STALE_MS) this.incoming.delete(old);
      this.incoming.set(id, stream = { type, parts: new Array(count), left: count, tick, theirNow, at: 0 });
    }
    stream.at = this.heardAt;
    if (stream.parts[at]) return;
    stream.parts[at] = part.slice();
    stream.left -= 1;
    stream.tick = Math.min(stream.tick, tick);
    if (stream.left > 0) return;
    this.incoming.delete(id);
    this.finished.add(id);
    if (this.finished.size > 512) this.finished.delete(this.finished.values().next().value);
    const w = new Writer(count * CHUNK);
    for (const piece of stream.parts) w.raw(piece);
    this.hearStream(stream, w.done());
  }

  hearStream(stream, bytes) {
    const r = new Reader(bytes);
    if (stream.type === 1) {
      this.hearNames(r);
      this.replica.hearRecord(this, r, stream.tick, stream.theirNow);
      return;
    }
    this.notesWaiting.set(r.uint(), bytes.subarray(r.at));
    while (this.notesWaiting.has(this.noteIn + 1)) {
      this.noteIn += 1;
      const note = this.notesWaiting.get(this.noteIn);
      this.notesWaiting.delete(this.noteIn);
      this.replica.hearNote(this, note[0], note.subarray(1));
    }
  }
}
